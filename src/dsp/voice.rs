//! What comes out: up to 160 harmonics, each with its own strength, and noise
//! in twenty bands. The model says how much of what, and this file does the
//! adding up.

use super::gesture::GESTURE;
use super::loud::Curve;
use super::quick::{Rng, amp, exp2, sine};
use crate::learn::hear::{band_of, band_width};
use crate::model::{BAND_AT, BANDS, Between, HARMS, Model, NODES, OUT, PHASES, between};
use rustfft::{Fft, FftPlanner, num_complex::Complex32};
use std::sync::Arc;

/// Samples that are done in one go; within them the pitch stands still.
const STRIDE: usize = 32;
/// Harmonics fade away between these two, in Hz.
const FADE: (f32, f32) = (17_500.0, 20_500.0);
/// How long a harmonic remembers where it has wandered, in seconds.
const MEMORY: f32 = 0.05;

/// What the voice is to do until the next one of these.
#[derive(Clone, Copy, Debug)]
pub struct Order {
    pub hz: f32,
    /// 1 = a note, 0 = none.
    pub voiced: f32,
    /// How loud all of it together, as a factor, note or no note.
    pub power: f32,
    pub force: f32,
    pub gesture: [f32; GESTURE],
    /// How much of what has no pitch becomes noise, 0 to 1.
    pub breath: f32,
    /// More or less noise, in dB.
    pub air: f32,
    /// Tilt of the spectrum, in dB per octave.
    pub tone: f32,
    /// The body so many octaves larger (down) or smaller (up).
    pub size: f32,
    /// How much of the wandering, 1 as heard.
    pub life: f32,
    /// How much of the net, 0 to 1.
    pub refine: f32,
}

impl Default for Order {
    fn default() -> Self {
        Self { hz: 220.0, voiced: 0.0, power: 0.0, force: 0.5, gesture: [0.0; GESTURE], breath: 0.0, air: 0.0, tone: 0.0, size: 0.0, life: 1.0, refine: 1.0 }
    }
}

pub struct Voice {
    fs: f32,
    hop: usize,
    model: Arc<Model>,
    near: [Between; HARMS],
    octaves: [f32; HARMS],
    curve: Curve,
    phase: f64,
    hz: f32,
    now: [f32; HARMS],
    next: [f32; HARMS],
    /// Harmonics in use.
    pub count: usize,
    wander: [f32; NODES],
    dice: Rng,
    hiss: Hiss,
    sum: Vec<f32>,
    /// Of the last order, in dB: for the picture.
    pub shown: [f32; OUT],
}

impl Voice {
    pub fn new(fs: f32, hop: usize) -> Self {
        Self {
            fs,
            hop,
            model: Arc::default(),
            near: between(),
            octaves: std::array::from_fn(|i| ((i + 1) as f32).log2()),
            curve: Curve::default(),
            phase: 0.0,
            hz: 220.0,
            now: [0.0; HARMS],
            next: [0.0; HARMS],
            count: 0,
            wander: [0.0; NODES],
            dice: Rng::new(1),
            hiss: Hiss::new(fs, hop),
            sum: vec![0.0; hop],
            shown: [-120.0; OUT],
        }
    }

    /// Another sound. Returns the one it had, so that somebody else can throw
    /// it away.
    pub fn learn(&mut self, m: Arc<Model>) -> Arc<Model> {
        std::mem::replace(&mut self.model, m)
    }

    pub fn model(&self) -> &Model {
        &self.model
    }

    pub fn clear(&mut self) {
        self.now = [0.0; HARMS];
        self.next = [0.0; HARMS];
        self.count = 0;
        self.phase = 0.0;
        self.wander = [0.0; NODES];
        self.dice = Rng::new(1);
        self.hiss.clear();
    }

    /// The next `hop` samples, *added* to `left` and `right`.
    pub fn play(&mut self, o: &Order, width: f32, left: &mut [f32], right: &mut [f32]) {
        let oct = o.hz.max(20.0).log2();
        let mut y = [0.0f32; OUT];
        let m = &self.model;
        m.look(oct, o.force, &o.gesture, o.refine, &mut y);
        self.shown = y;
        // Nothing alive stands still.
        let dt = self.hop as f32 / self.fs;
        let (keep, push) = ((-dt / MEMORY).exp(), (1.0 - (-2.0 * dt / MEMORY).exp()).sqrt());
        for (i, w) in self.wander.iter_mut().enumerate() {
            *w = keep * *w + push * self.dice.bell();
            y[i] += o.life * m.life[i] * *w;
        }
        let top = (0.46 * self.fs).min(FADE.1);
        let count = ((top / o.hz.max(20.0)) as usize).min(HARMS);
        let mut power = 1e-12f32;
        let bright = oct - 9.97;
        self.next = [0.0; HARMS];
        if o.voiced > 0.0 {
            for k in 0..count {
                let up = self.octaves[k];
                let n = self.near[k];
                let (a, b) = (y[usize::from(n.node)], y[usize::from(n.node) + 1]);
                let f = o.hz * (k + 1) as f32;
                let fade = ((top - f) / (FADE.1 - FADE.0)).min(1.0);
                let db = a + (b - a) * n.part + m.body_at(oct + up - o.size) + (o.tone * (bright + up)).clamp(-40.0, 24.0);
                let v = amp(db) * fade;
                self.next[k] = v;
                power += v * v * self.curve.at(oct + up);
            }
        }
        let mut density = [0.0f32; BANDS];
        let mut noise = 1e-12f32;
        for i in 0..BANDS {
            let d = exp2((y[NODES + i] + o.air + o.tone * (BAND_AT[i] / 1000.0).log2().clamp(-3.0, 4.0)) * (std::f32::consts::LOG2_10 / 10.0));
            density[i] = d;
            noise += d * band_width(i) * self.curve.at(BAND_AT[i].log2());
        }
        // Together they are as loud as asked for.
        let scale = o.voiced * o.power / (power + noise);
        let a = (2.0 * scale).sqrt();
        for v in &mut self.next[..count] {
            *v *= a;
        }
        let open = (1.0 - o.voiced) * o.breath * o.power;
        for (i, d) in density.iter_mut().enumerate() {
            *d = *d * scale + open * exp2((m.breath[i] + 0.5 * o.air) * (std::f32::consts::LOG2_10 / 10.0));
        }
        let was = self.count;
        self.count = if scale > 0.0 { count } else { 0 };
        self.harmonics(o.hz, was.max(self.count));
        self.now = self.next;
        for ((l, r), s) in left.iter_mut().zip(right.iter_mut()).zip(&self.sum) {
            *l += s;
            *r += s;
        }
        self.hiss.play(&density, 0.5 * o.hz * o.voiced, width, left, right);
    }

    fn harmonics(&mut self, hz: f32, count: usize) {
        self.sum.fill(0.0);
        let from = self.hz;
        self.hz = hz;
        if count == 0 {
            return;
        }
        let per = 1.0 / self.hop as f32;
        let mut done = 0;
        while done < self.hop {
            let n = STRIDE.min(self.hop - done);
            let f = from + (hz - from) * ((done as f32 + 0.5 * n as f32) * per);
            let turn = f64::from(f / self.fs);
            let out: &mut [f32] = &mut self.sum[done..done + n];
            for k in 0..count {
                let (a, b) = (self.now[k], self.next[k]);
                if a.max(b) < 1e-7 {
                    continue;
                }
                let d = (b - a) * per;
                let a = a + d * done as f32;
                let times = (k + 1) as f64;
                let own = if k < PHASES { self.model.phase[k] } else { 0.618 * k as f32 };
                let turns = times * self.phase;
                let start = (turns - (turns as i64) as f64) as f32 + own;
                let step = (times * turn) as f32;
                for (i, o) in out.iter_mut().enumerate() {
                    let i = i as f32;
                    *o += (a + d * i) * sine(start + step * i);
                }
            }
            self.phase += turn * n as f64;
            self.phase -= (self.phase as i64) as f64;
            done += n;
        }
    }
}

/// Noise of any colour, on two sides.
struct Hiss {
    fs: f32,
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    spectrum: Vec<Complex32>,
    scratch: Vec<Complex32>,
    /// Two halves that overlap.
    sound: Vec<Complex32>,
    at: usize,
    hop: usize,
    /// Between which bands every line lies, and whether anybody would hear it.
    lines: Vec<(u8, f32, f32)>,
    gain: f32,
    dice: Rng,
    idle: bool,
    curve: [f32; BANDS],
}

impl Hiss {
    fn new(fs: f32, hop: usize) -> Self {
        let n = 4 * hop;
        let fft = FftPlanner::new().plan_fft_inverse(n);
        let scratch = vec![Complex32::default(); fft.get_inplace_scratch_len()];
        let lines = (0..=n / 2)
            .map(|b| {
                let f = b as f32 * fs / n as f32;
                let (i, u) = band_of(f);
                (i.min(BANDS - 2) as u8, if i > BANDS - 2 { 1.0 } else { u }, ((21_500.0 - f) / 2000.0).clamp(0.0, 1.0) * (f / 110.0).min(1.0))
            })
            .collect();
        let c = Curve::default();
        Self {
            fs,
            fft,
            window: (0..n).map(|i| (std::f32::consts::PI * (i as f32 + 0.5) / n as f32).sin()).collect(),
            spectrum: vec![Complex32::default(); n],
            scratch,
            sound: vec![Complex32::default(); n],
            at: 0,
            hop,
            lines,
            gain: 0.0,
            dice: Rng::new(2),
            idle: true,
            curve: std::array::from_fn(|i| band_width(i) * c.at(BAND_AT[i].log2())),
        }
    }

    fn clear(&mut self) {
        self.sound.fill(Complex32::default());
        self.at = 0;
        self.gain = 0.0;
        self.idle = true;
        self.dice = Rng::new(2);
    }

    /// Every other time a new piece begins; how loud it is, is decided every
    /// time. A note has little below it: from `low` (Hz) down it gets less.
    fn play(&mut self, density: &[f32; BANDS], low: f32, width: f32, left: &mut [f32], right: &mut [f32]) {
        let n = self.spectrum.len();
        let all: f32 = density.iter().zip(&self.curve).map(|(d, c)| d * c).sum();
        let gain = all.sqrt();
        if self.at == 0 {
            self.sound.copy_within(n / 2.., 0);
            self.sound[n / 2..].fill(Complex32::default());
            self.idle = gain < 1e-7 && self.gain < 1e-7;
            if !self.idle {
                let d = density.map(|d| (d / all.max(1e-20) * self.fs / n as f32).sqrt());
                for (b, (i, u, fade)) in self.lines.iter().enumerate() {
                    let i = usize::from(*i);
                    let hz = b as f32 * self.fs / n as f32;
                    let a = fade * (hz / low.max(1.0)).min(1.0) * (d[i] + (d[i + 1] - d[i]) * u);
                    for b in [b, (n - b) % n] {
                        let p = self.dice.part();
                        self.spectrum[b] = Complex32::new(a * sine(p), a * sine(p + 0.25));
                    }
                }
                self.spectrum[0] = Complex32::default();
                self.fft.process_with_scratch(&mut self.spectrum, &mut self.scratch);
                for ((s, x), w) in self.sound.iter_mut().zip(&self.spectrum).zip(&self.window) {
                    *s += x * *w;
                }
            }
        }
        let piece = &self.sound[self.at..self.at + self.hop];
        let d = (gain - self.gain) / self.hop as f32;
        let (mid, side) = ((1.0 - 0.5 * width * width).sqrt(), width * std::f32::consts::FRAC_1_SQRT_2);
        for (i, ((l, r), s)) in left.iter_mut().zip(right.iter_mut()).zip(piece).enumerate() {
            let g = self.gain + d * i as f32;
            *l += g * (mid * s.re + side * s.im);
            *r += g * (mid * s.re - side * s.im);
        }
        self.gain = gain;
        self.at = (self.at + self.hop) % (n / 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::loud::Weight;

    /// As loud as asked for, whatever the note and the sound.
    #[test]
    fn it_is_as_loud_as_it_is_told() {
        for (fs, hop) in [(44_100.0f32, 128usize), (48_000.0, 128), (96_000.0, 256)] {
            for (hz, voiced, air) in [(110.0f32, 1.0f32, -60.0f32), (440.0, 1.0, 0.0), (1500.0, 1.0, 50.0), (300.0, 0.0, 0.0)] {
                let mut v = Voice::new(fs, hop);
                let mut m = Model::default();
                for c in m.map.chunks_exact_mut(OUT) {
                    c[NODES..].fill(-50.0);
                }
                level(&mut m.breath);
                v.learn(Arc::new(m));
                let mut w = Weight::new(fs);
                let (mut p, mut n) = (0.0f64, 0);
                let (mut l, mut r) = (vec![0.0; hop], vec![0.0; hop]);
                for i in 0..(fs as usize / hop) {
                    l.fill(0.0);
                    r.fill(0.0);
                    v.play(&Order { hz, voiced, power: 0.01, breath: 1.0, air, life: 0.0, ..Order::default() }, 0.0, &mut l, &mut r);
                    for x in &l {
                        let y = w.run(*x);
                        if i > 40 {
                            p += f64::from(y * y);
                            n += 1;
                        }
                    }
                }
                let db = 10.0 * (p / f64::from(n)).log10();
                assert!((db + 20.0).abs() < if voiced > 0.0 && air < 0.0 { 0.2 } else { 1.6 }, "{fs} {hz} {voiced} {air}: {db} dB");
            }
        }
    }

    fn level(b: &mut [f32; BANDS]) {
        let c = Curve::default();
        let p: f32 = b.iter().enumerate().map(|(i, d)| 10f32.powf(0.1 * d) * band_width(i) * c.at(BAND_AT[i].log2())).sum();
        b.iter_mut().for_each(|b| *b -= 10.0 * p.log10());
    }
}
