//! Everything in its order: listen, decide, play. Work is done in hops of
//! under three milliseconds, whatever the size of the host's blocks.

use super::ear::Ear;
use super::gesture::Gesture;
use super::quick::{amp, exp2, smoothstep};
use super::voice::{Order, Voice};
use crate::model::{Model, OUT};
use std::sync::Arc;

/// How late it may be.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Pace {
    /// For singing into it: 11 ms.
    #[default]
    Live,
    /// For what is recorded already: 27 ms, and beginnings are cleaner.
    Studio,
}

/// Octaves to move the player's pitch by.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Shift {
    /// To where the learned sound is at home.
    #[default]
    Auto,
    By(i8),
}

/// The knobs.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Settings {
    pub pace: Pace,
    pub shift: Shift,
    /// Toward the nearest semitone, 0 to 1.
    pub snap: f32,
    /// More or less than the player's own, −1 to 1.
    pub force: f32,
    /// dB; what is softer is not a note.
    pub gate: f32,
    /// Noise, dB.
    pub air: f32,
    /// Consonants and breath, 0 to 1.
    pub breath: f32,
    /// dB per octave.
    pub tone: f32,
    /// Octaves; above 0 a smaller body.
    pub size: f32,
    pub life: f32,
    pub width: f32,
    pub refine: bool,
    pub mix: f32,
    pub gain: f32,
    /// The player as he is, whatever the mix: while it learns.
    pub open: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { pace: Pace::Live, shift: Shift::Auto, snap: 0.0, force: 0.0, gate: -55.0, air: 0.0, breath: 0.35, tone: 0.0, size: 0.0, life: 1.0, width: 0.5, refine: true, mix: 1.0, gain: 1.0, open: false }
    }
}

/// For the picture.
#[derive(Clone, Copy, Debug)]
pub struct Show {
    /// Pitch that is played (log2 of Hz), and 0 to 1 whether there is any.
    pub oct: f32,
    pub voiced: f32,
    pub force: f32,
    /// The player's, in dB.
    pub loud: f32,
    pub shift: f32,
    pub sound: [f32; OUT],
}

pub struct Engine {
    fs: f32,
    hop: usize,
    pace: Pace,
    ear: Ear,
    voice: Voice,
    gesture: Gesture,
    /// Samples collected for the next hop, and what the last one gave.
    left: Vec<f32>,
    right: Vec<f32>,
    at: usize,
    /// The player, waiting for the instrument.
    dry: [Vec<f32>; 2],
    dry_at: usize,
    // How the player usually is.
    usual_loud: f32,
    usual_oct: f32,
    known: bool,
    moved: f32,
    silence: f32,
    /// Of the present note, slowly: what snapping is measured from.
    centre: f32,
    note: f32,
    oct: f32,
    voiced: f32,
    /// Glides of the outer knobs.
    mix: f32,
    gain: f32,
    show: Show,
    /// Hops since anything was heard, in or out.
    rest: u32,
}

impl Engine {
    pub fn new(fs: f64) -> Self {
        let fs = fs as f32;
        let hop = 128 * ((fs / 48_000.0).round() as usize).max(1);
        let most = late(Pace::Studio, hop);
        Self {
            fs,
            hop,
            pace: Pace::Live,
            ear: Ear::new(fs, hop, most),
            voice: Voice::new(fs, hop),
            gesture: Gesture::new(hop as f32 / fs),
            left: vec![0.0; hop],
            right: vec![0.0; hop],
            at: 0,
            dry: [vec![0.0; most + hop], vec![0.0; most + hop]],
            dry_at: 0,
            usual_loud: -22.0,
            usual_oct: 0.0,
            known: false,
            moved: 0.0,
            silence: 9.0,
            centre: 0.0,
            note: 0.0,
            oct: 8.0,
            voiced: 0.0,
            mix: -1.0,
            gain: 1.0,
            show: Show { oct: 8.0, voiced: 0.0, force: 0.0, loud: -90.0, shift: 0.0, sound: [-120.0; OUT] },
            rest: 0,
        }
    }

    pub fn rate(&self) -> f32 {
        self.fs
    }

    /// Samples by which what comes out is behind what goes in.
    pub fn latency(&self) -> usize {
        late(self.pace, self.hop) + self.hop
    }

    /// Before the first sample, so that the host hears of it in time.
    pub fn pace(&mut self, p: Pace) {
        self.pace = p;
    }

    pub fn show(&self) -> &Show {
        &self.show
    }

    pub fn learn(&mut self, m: Arc<Model>) -> Arc<Model> {
        self.voice.learn(m)
    }

    pub fn model(&self) -> &Model {
        self.voice.model()
    }

    pub fn clear(&mut self) {
        self.ear.clear();
        self.voice.clear();
        self.gesture = Gesture::new(self.hop as f32 / self.fs);
        self.left.fill(0.0);
        self.right.fill(0.0);
        self.dry.iter_mut().for_each(|d| d.fill(0.0));
        (self.at, self.dry_at) = (0, 0);
        (self.usual_loud, self.known, self.moved, self.silence) = (-22.0, false, 0.0, 9.0);
        (self.voiced, self.mix, self.rest) = (0.0, -1.0, 0);
    }

    /// In place.
    pub fn process(&mut self, s: &Settings, left: &mut [f32], right: &mut [f32]) {
        if s.pace != self.pace {
            self.pace = s.pace;
        }
        let glide = 1.0 - (-1.0 / (0.02 * self.fs)).exp();
        let mix = if s.open { 0.0 } else { s.mix };
        if self.mix < 0.0 {
            (self.mix, self.gain) = (mix, s.gain);
        }
        let n = self.dry[0].len();
        let back = self.latency();
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            // Nothing a host may send can stay in here for ever.
            let (a, b) = (if l.is_finite() { l.clamp(-8.0, 8.0) } else { 0.0 }, if r.is_finite() { r.clamp(-8.0, 8.0) } else { 0.0 });
            self.ear.feed(0.5 * (a + b));
            let old = (self.dry_at + n - back) % n;
            let (da, db) = if back == n { (self.dry[0][self.dry_at], self.dry[1][self.dry_at]) } else { (self.dry[0][old], self.dry[1][old]) };
            (self.dry[0][self.dry_at], self.dry[1][self.dry_at]) = (a, b);
            self.dry_at = (self.dry_at + 1) % n;
            step(&mut self.mix, mix, glide);
            step(&mut self.gain, s.gain, glide);
            // Both at their full height in the middle: they are not alike.
            let (wet, dry) = ((2.0 * self.mix).min(1.0) * self.gain, (2.0 - 2.0 * self.mix).min(1.0));
            let dry = if s.open { 1.0 } else { dry * self.gain };
            *l = wet * self.left[self.at] + dry * da;
            *r = wet * self.right[self.at] + dry * db;
            self.at += 1;
            if self.at == self.hop {
                self.at = 0;
                self.next(s);
            }
        }
    }

    /// One hop.
    fn next(&mut self, s: &Settings) {
        let dt = self.hop as f32 / self.fs;
        let toward = |t: f32| 1.0 - (-dt / t).exp();
        let h = self.ear.listen(late(self.pace, self.hop), s.gate);
        self.left.fill(0.0);
        self.right.fill(0.0);
        self.rest = if h.loud > s.gate - 12.0 { 0 } else { self.rest.saturating_add(1) };
        if self.rest as f32 * dt > 0.6 {
            // Nobody plays: nobody works.
            if self.voiced != 0.0 || self.show.voiced != 0.0 {
                self.voice.clear();
                self.voiced = 0.0;
            }
            self.silence += dt;
            self.gesture.step(false, 0.0, h.loud);
            self.show = Show { voiced: 0.0, loud: h.loud, force: 0.0, ..self.show };
            return;
        }

        if let Some(hz) = h.hz {
            let oct = hz.log2();
            if !self.known {
                (self.usual_oct, self.known) = (oct, true);
                self.moved = self.home(s.shift);
            }
            if self.silence > 0.12 {
                self.moved = self.home(s.shift);
            }
            if self.silence > 0.0 {
                (self.centre, self.note) = (oct, (12.0 * oct).round() / 12.0);
            }
            self.silence = 0.0;
            self.usual_oct += (oct - self.usual_oct) * toward(3.0);
            // Loud is learned at once and forgotten slowly.
            let up = h.loud > self.usual_loud;
            self.usual_loud = (self.usual_loud + (h.loud - self.usual_loud) * toward(if up { 0.35 } else { 14.0 })).clamp(-48.0, 0.0);

            // Which semitone is meant?
            self.centre += (oct - self.centre) * toward(if (oct - self.centre).abs() > 0.06 { 0.012 } else { 0.07 });
            // A6 is 440 Hz: semitones counted from there.
            let a = 440.0f32.log2();
            let near = a + (12.0 * (self.centre - a)).round() / 12.0;
            if (self.centre - self.note).abs() > 0.62 / 12.0 || (self.note - a).mul_add(12.0, 0.0).fract().abs() > 1e-3 {
                self.note = near;
            }
            self.oct = oct + s.snap * (self.note - self.centre) + self.moved;
            self.voiced += (1.0 - self.voiced) * toward(0.0025);
            if self.voiced > 0.995 {
                self.voiced = 1.0;
            }
        } else {
            self.silence += dt;
            self.voiced *= 1.0 - toward(0.006);
            if self.voiced < 0.003 {
                self.voiced = 0.0;
            }
        }
        if let Shift::By(n) = s.shift {
            // Said by hand: at once.
            let d = f32::from(n) - self.moved;
            self.oct += d;
            self.moved = f32::from(n);
        }
        let m = self.voice.model();
        let span = (m.hard - m.soft).clamp(18.0, 40.0);
        let force = m.usual + (h.loud - self.usual_loud) / span + 0.5 * s.force;
        let gesture = self.gesture.step(h.hz.is_some(), self.oct, h.loud);
        let quiet = smoothstep(s.gate - 6.0, s.gate, h.loud);
        let order = Order {
            hz: exp2(self.oct).clamp(20.0, 12_000.0),
            voiced: self.voiced,
            power: amp(2.0 * h.loud) * quiet,
            force: force.clamp(-0.1, 1.15),
            gesture,
            breath: s.breath * s.breath,
            air: s.air,
            tone: s.tone,
            size: s.size,
            life: s.life,
            refine: f32::from(u8::from(s.refine)),
        };
        self.voice.play(&order, s.width, &mut self.left, &mut self.right);
        self.show = Show { oct: self.oct, voiced: self.voiced, force, loud: h.loud, shift: self.moved, sound: self.voice.shown };
    }

    /// By how many octaves the player has to move to be where the learned
    /// sound is at home.
    fn home(&self, shift: Shift) -> f32 {
        let m = self.voice.model();
        match shift {
            Shift::By(n) => f32::from(n),
            Shift::Auto => (-3..=3)
                .map(|n| n as f32)
                .min_by(|a, b| {
                    let cost = |n: f32| {
                        let o = self.usual_oct + n;
                        let out = (m.low + 0.1 - o).max(o - m.high + 0.1).max(0.0);
                        // Better a little outside than an octave away.
                        out + 0.35 * n.abs() + 0.05 * (o - m.mid).abs()
                    };
                    cost(*a).total_cmp(&cost(*b))
                })
                .unwrap_or(0.0),
        }
    }
}

fn late(p: Pace, hop: usize) -> usize {
    match p {
        Pace::Live => 3 * hop,
        Pace::Studio => 9 * hop,
    }
}

#[inline(always)]
fn step(x: &mut f32, to: f32, by: f32) {
    let d = to - *x;
    *x = if d.abs() < 1e-5 { to } else { *x + d * by };
}
