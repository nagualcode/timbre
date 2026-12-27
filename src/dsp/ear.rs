//! Follows the player: every few milliseconds a pitch, or none, and a
//! loudness. It answers a little late, and always equally late, so that the
//! host can move everything back to where it belongs.

use super::loud::Weight;
use super::path::Path;
use super::pitch::{Finder, GUESSES, Guess, Round};
use super::quick::{db_power, dot};

/// Pitches that a player may have, in Hz.
const LOWEST: f32 = 52.0;
const HIGHEST: f32 = 2600.0;
/// Below this the slower of the two finders is asked, above it the other.
const SEAM: f32 = 700.0;
const TAPS: usize = 47;

/// What there was to hear at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Heard {
    pub hz: Option<f32>,
    /// Loudness in dB, weighted.
    pub loud: f32,
}

/// The last so many samples in one piece, the newest at the end.
struct Tail {
    x: Vec<f32>,
    keep: usize,
    at: usize,
}

impl Tail {
    fn new(keep: usize) -> Self {
        Self { x: vec![0.0; keep + keep.max(4096)], keep, at: keep }
    }
    #[inline]
    fn push(&mut self, v: f32) {
        if self.at == self.x.len() {
            self.x.copy_within(self.at - self.keep.., 0);
            self.at = self.keep;
        }
        self.x[self.at] = v;
        self.at += 1;
    }
    fn get(&self) -> &[f32] {
        &self.x[self.at - self.keep..self.at]
    }
    fn clear(&mut self) {
        self.x.fill(0.0);
        self.at = self.keep;
    }
}

fn low_pass(cut: f32) -> [f32; TAPS] {
    use std::f32::consts::{PI, TAU};
    let m = (TAPS / 2) as f32;
    let h: [f32; TAPS] = std::array::from_fn(|i| {
        let x = i as f32 - m;
        let s = if x == 0.0 { 2.0 * cut } else { (TAU * cut * x).sin() / (PI * x) };
        s * (0.42 + 0.5 * (PI * x / (m + 1.0)).cos() + 0.08 * (TAU * x / (m + 1.0)).cos())
    });
    let sum: f32 = h.iter().sum();
    h.map(|v| v / sum)
}

/// One sample out of so many.
struct Thin {
    by: usize,
    taps: [f32; TAPS],
    tail: Tail,
    at: usize,
}

impl Thin {
    fn new(by: usize) -> Self {
        Self { by, taps: low_pass(0.45 / by as f32), tail: Tail::new(TAPS), at: 0 }
    }
    #[inline]
    fn push(&mut self, v: f32) -> Option<f32> {
        self.tail.push(v);
        self.at += 1;
        if self.at < self.by {
            return None;
        }
        self.at = 0;
        Some(dot(self.tail.get(), &self.taps))
    }
    fn clear(&mut self) {
        self.tail.clear();
        self.at = 0;
    }
}

pub struct Ear {
    fs: f32,
    /// Samples between two answers.
    hop: usize,
    first: Option<Thin>,
    second: Thin,
    fine: f32,
    round: [Round; 2],
    full: Tail,
    half: Tail,
    high: Finder,
    low: Finder,
    weight: Weight,
    power: Tail,
    path: Path,
    period: f32,
    open: bool,
}

impl Ear {
    /// `latest`: the longest delay it will ever be asked for, in samples.
    pub fn new(fs: f32, hop: usize, latest: usize) -> Self {
        let by = ((fs / 48_000.0).round() as usize).max(1);
        let fine = fs / by as f32;
        let (high, low) = (Finder::new(fine, SEAM * 0.9, HIGHEST), Finder::new(0.5 * fine, LOWEST, SEAM * 1.1));
        Self {
            fs,
            hop,
            first: (by > 1).then(|| Thin::new(by)),
            second: Thin::new(2),
            fine,
            round: [Round::default(); 2],
            full: Tail::new(high.span()),
            half: Tail::new(low.span()),
            high,
            low,
            weight: Weight::new(fs),
            power: Tail::new(2 * latest + (0.05 * fs) as usize),
            path: Path::default(),
            period: 0.005 * fs,
            open: false,
        }
    }

    pub fn clear(&mut self) {
        if let Some(f) = &mut self.first {
            f.clear();
        }
        self.second.clear();
        self.round = [Round::default(); 2];
        self.full.clear();
        self.half.clear();
        self.weight.clear();
        self.power.clear();
        self.path.clear();
        self.open = false;
    }

    #[inline]
    pub fn feed(&mut self, x: f32) {
        self.power.push(self.weight.run(x).powi(2));
        let x = match &mut self.first {
            Some(f) => match f.push(x) {
                Some(x) => x,
                None => return,
            },
            None => x,
        };
        self.full.push(self.round[0].run(x));
        if let Some(x) = self.second.push(x) {
            self.half.push(self.round[1].run(x));
        }
    }

    /// Mean power around the sample `back` before the last.
    fn power_at(&self, back: usize, half: f32) -> f32 {
        let p = self.power.get();
        let h = half.max(1.0).min(back.max(1) as f32) as usize;
        let mid = p.len() - back.max(1);
        let s = &p[mid - h..(mid + h).min(p.len())];
        s.iter().sum::<f32>() / s.len() as f32
    }

    /// To be called after every `hop` samples: what was there `late` samples
    /// ago. What is softer than `gate` (dB) was not there.
    pub fn listen(&mut self, late: usize, gate: f32) -> Heard {
        // How loud is it just now? Only to know whether to look for a pitch.
        let now = db_power(self.power_at((0.006 * self.fs) as usize, 0.006 * self.fs));
        self.open = now > if self.open { gate - 4.0 } else { gate };
        let (mut a, mut b) = ([Guess::default(); GUESSES], [Guess::default(); GUESSES]);
        if self.open {
            self.low.look(self.half.get(), &mut a);
            self.high.look(self.full.get(), &mut b);
            a.iter_mut().filter(|g| g.hz > SEAM * 1.03).for_each(|g| *g = Guess::default());
            b.iter_mut().filter(|g| g.hz < SEAM * 0.97).for_each(|g| *g = Guess::default());
        }
        self.path.push(&crate::dsp::pitch::best_of(&a, &b), !self.open);

        // Back along the path to the moment in question.
        let (fs, fine, hop) = (self.fs, self.fine, self.hop as f32);
        let filters = (TAPS / 2 + 4) as f32 * fs / fine + if fine < fs { (TAPS / 2) as f32 } else { 0.0 };
        let want = late as f32;
        let mut newer: Option<(f32, f32)> = None;
        let mut hz = None;
        self.path.back(|age, g| {
            let Some(g) = g else {
                // Nothing there. But if a note begins right after, it has
                // begun already: a period has to pass before one can tell.
                if let Some((at, f)) = newer {
                    if at - want > -1.6 * fs / f {
                        hz = Some(f);
                    }
                    return true;
                }
                return age as f32 * hop + 0.012 * fs > want;
            };
            let at = age as f32 * hop + crate::dsp::pitch::middle(g.hz, fine) * fs / fine + filters;
            if at >= want {
                hz = Some(match newer {
                    Some((n, f)) if at - n > 1.0 && (f / g.hz).log2().abs() < 0.08 => {
                        let u = ((want - n) / (at - n)).clamp(0.0, 1.0);
                        f * (g.hz / f).powf(u)
                    }
                    _ => g.hz,
                });
                return true;
            }
            newer = Some((at, g.hz));
            hz = Some(g.hz);
            false
        });
        if let Some(h) = hz {
            self.period = fs / h;
        }
        // Whole periods, so that the loudness does not tremble with the wave.
        let half = if hz.is_none() {
            0.005 * fs
        } else if self.period <= want {
            self.period
        } else {
            0.5 * self.period
        };
        let loud = db_power(self.power_at(late, half));
        Heard { hz: hz.filter(|_| loud > gate - 6.0), loud }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A voice, more or less: a buzz through three formants.
    pub fn voice(fs: f32, secs: f32, hz: impl Fn(f32) -> f32) -> Vec<f32> {
        let mut ph = 0.0f64;
        (0..(secs * fs) as usize)
            .map(|i| {
                let f = hz(i as f32 / fs);
                ph += f64::from(f / fs);
                if f <= 0.0 {
                    return 0.0;
                }
                (1..=((5000.0 / f) as usize))
                    .map(|k| {
                        let kf = k as f32 * f;
                        let a: f32 = [(650.0, 90.0, 1.0), (1100.0, 110.0, 0.5), (2600.0, 160.0, 0.25)].iter().map(|(c, b, g): &(f32, f32, f32)| g / (1.0 + ((kf - c) / b).powi(2)).sqrt()).sum();
                        0.25 * a / (k as f32).sqrt() * (std::f64::consts::TAU * (k as f64 * ph).fract()).sin() as f32
                    })
                    .sum()
            })
            .collect()
    }

    #[test]
    fn it_follows_a_voice_and_is_on_time() {
        for (fs, hop) in [(44_100.0f32, 128usize), (48_000.0, 128), (96_000.0, 256)] {
            for base in [98.0f32, 196.0, 440.0, 900.0] {
                let pitch = |t: f32| if t < 0.2 { 0.0 } else { base * (0.5 * (t - 0.2) / 12.0 * 4.0 + 0.03 * (std::f32::consts::TAU * 5.0 * t).sin()).exp2() };
                let x = voice(fs, 1.6, pitch);
                for ms in [8.0f32, 24.0] {
                    let late = (ms * 0.001 * fs) as usize;
                    let mut ear = Ear::new(fs, hop, late);
                    let (mut worst, mut lost, mut n, mut sum) = (0.0f32, 0, 0, 0.0);
                    for (i, v) in x.iter().enumerate() {
                        ear.feed(*v);
                        if (i + 1) % hop != 0 {
                            continue;
                        }
                        let h = ear.listen(late, -60.0);
                        let t = (i as f32 - late as f32) / fs;
                        if t > 0.26 {
                            n += 1;
                            match h.hz {
                                Some(f) => {
                                    let c = 1200.0 * (f / pitch(t)).log2();
                                    worst = worst.max(c.abs());
                                    sum += c.abs();
                                }
                                None => lost += 1,
                            }
                        } else if t < 0.18 {
                            assert_eq!(h.hz, None, "a note at {t} s, before it began");
                        }
                    }
                    assert!(lost == 0 && sum / (n as f32) < 9.0 && worst < 60.0, "{fs} Hz, {base} Hz, {ms} ms late: {lost} of {n} lost, {} cents, {worst} at worst", sum / n as f32);
                }
            }
        }
    }
}
