//! Takes a recording apart. Every five milliseconds a few periods of it are
//! stretched until one period has a round number of samples; then all
//! harmonics fall exactly on lines of the spectrum, and whatever is between
//! the lines is noise. No fitting, no guessing, and vibrato does not blur it.

use crate::dsp::gesture::{GESTURE, Gesture};
use crate::dsp::loud::{Curve, Weight};
use crate::dsp::path::{DEEP, Path};
use crate::dsp::pitch::{Finder, GUESSES, Guess, Round, best_of, middle};
use crate::dsp::quick::{db_power, dot};
use crate::model::{BAND_AT, BANDS, BODY, BODY_FROM, BODY_STEPS, HARMS, PHASES};
use rustfft::{Fft, FftPlanner, num_complex::Complex32};
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

/// Everything is heard at this rate; [`crate::file::resample`] sees to it.
pub const RATE: f32 = 48_000.0;
pub const HOP: usize = 256;
pub const HOP_SECS: f32 = HOP as f32 / RATE;
/// Before the first sample that counts there should be this many that do not.
pub const LEAD: usize = 28_800;
/// … and this many after the last.
pub const TRAIL: usize = 5120;

/// What is this far below the loudest is not listened to, in dB.
const DEPTH: f32 = 48.0;
/// Harmonics this high tell more about the recording than about the sound.
const TOP: f32 = 19_000.0;

/// A moment with a pitch.
#[derive(Clone)]
pub struct Frame {
    pub oct: f32,
    pub loud: f32,
    pub sure: f32,
    /// How much of its power is in harmonics, 0 to 1.
    pub pure: f32,
    pub gesture: [f32; GESTURE],
    /// Power of every harmonic, in dB against the loudness of the moment.
    pub harm: Box<[f32]>,
    /// Noise per Hz, likewise.
    pub noise: [f32; BANDS],
    /// Where every harmonic is when the first one starts, in turns.
    pub phase: [f32; PHASES],
    /// Moments that belong together have the same number.
    pub block: u32,
}

/// A moment, whatever it was: the outline of its spectrum.
#[derive(Clone)]
pub struct Colour {
    pub loud: f32,
    /// Power per Hz in dB against the loudness, by the steps of the body.
    pub outline: Box<[f32; BODY]>,
    /// 0 = hiss, 1 = tones.
    pub tonal: f32,
}

/// Everything heard so far.
#[derive(Default, Clone)]
pub struct Lesson {
    pub frames: Vec<Frame>,
    pub colours: Vec<Colour>,
    breath: [f64; BANDS],
    breaths: f64,
    /// Seconds in which there was something to hear.
    pub sounding: f32,
}

impl Lesson {
    /// Seconds with a pitch that could be followed.
    pub fn voiced(&self) -> f32 {
        self.frames.len() as f32 * HOP_SECS
    }
    /// … and that were notes and little else.
    pub fn clean(&self) -> f32 {
        self.frames.iter().filter(|f| f.pure > 0.85).count() as f32 * HOP_SECS
    }
    /// Is this somebody playing one note after the other?
    pub fn notes(&self) -> bool {
        let c = self.clean();
        c > 0.35 && (c > 0.25 * self.sounding || c > 5.0 && c > 0.1 * self.sounding)
    }
    /// Noise without a note, in dB per Hz against its loudness.
    pub fn breath(&self) -> Option<[f32; BANDS]> {
        (self.breaths > 3.0).then(|| self.breath.map(|b| db_power((b / self.breaths) as f32)))
    }
}

/// A table of the sinc function, for reading between samples.
struct Between {
    table: Vec<[f32; TAPS]>,
}
const TAPS: usize = 16;
const STEPS: usize = 512;

impl Between {
    fn new() -> Self {
        let bessel = |x: f64| (1..24).fold((1.0, 1.0), |(s, t): (f64, f64), k| (s + t * (x / 2.0 / f64::from(k)).powi(2), t * (x / 2.0 / f64::from(k)).powi(2))).0;
        let table = (0..=STEPS)
            .map(|p| {
                let f = p as f64 / STEPS as f64;
                std::array::from_fn(|i| {
                    let x = i as f64 - (TAPS / 2 - 1) as f64 - f;
                    let w = 1.0 - (x / (TAPS / 2) as f64).powi(2);
                    let s = if x.abs() < 1e-9 { 1.0 } else { (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x) };
                    (if w > 0.0 { s * bessel(7.0 * w.sqrt()) / bessel(7.0) } else { 0.0 }) as f32
                })
            })
            .collect();
        Self { table }
    }
    #[inline]
    fn read(&self, x: &[f32], at: f64) -> f32 {
        let i = at as isize;
        let first = i - (TAPS / 2 - 1) as isize;
        if first >= 0 && first as usize + TAPS <= x.len() {
            let row = &self.table[((at - i as f64) * STEPS as f64 + 0.5) as usize];
            dot(&x[first as usize..first as usize + TAPS], row)
        } else {
            0.0
        }
    }
}

fn hann(n: usize) -> Vec<f32> {
    (0..n).map(|i| 0.5 - 0.5 * (TAU * i as f32 / n as f32).cos()).collect()
}

fn blackman(n: usize) -> Vec<f32> {
    (0..n).map(|i| TAU * i as f32 / n as f32).map(|x| 0.42 - 0.5 * x.cos() + 0.08 * (2.0 * x).cos()).collect()
}

pub struct Hearing {
    low: Finder,
    high: Finder,
    between: Between,
    curve: Curve,
    fft: [(Arc<dyn Fft<f32>>, Vec<f32>); 3],
    /// For the noise: twice as long, and a window that keeps to itself.
    long: [(Arc<dyn Fft<f32>>, Vec<f32>); 3],
    scratch: Vec<Complex32>,
    far: Vec<Complex32>,
    half: Vec<f32>,
    /// The loudest it has heard.
    pub loudest: f32,
    blocks: u32,
}

impl Default for Hearing {
    fn default() -> Self {
        let mut p = FftPlanner::new();
        let mut plan = |n: usize, long: bool| (p.plan_fft_forward(n), if long { blackman(n) } else { hann(n) });
        let half: Vec<f32> = (0..47)
            .map(|i| {
                let x = i as f32 - 23.0;
                let s = if x == 0.0 { 0.5 } else { (0.5 * PI * x).sin() / (PI * x) };
                s * (0.42 + 0.5 * (PI * x / 24.0).cos() + 0.08 * (TAU * x / 24.0).cos())
            })
            .collect();
        Self {
            low: Finder::new(0.5 * RATE, 36.0, 1000.0),
            high: Finder::new(RATE, 850.0, 4300.0),
            between: Between::new(),
            curve: Curve::default(),
            long: [plan(2048, true), plan(4096, true), plan(8192, true)],
            fft: [plan(1024, false), plan(2048, false), plan(4096, false)],
            scratch: vec![Complex32::default(); 4096],
            far: vec![Complex32::default(); 8192],
            half,
            loudest: -90.0,
            blocks: 0,
        }
    }
}

impl Hearing {
    /// Listens to `x` (48 kHz, one channel) from sample `from` to `to`; what
    /// is before and after only helps to find the way. Calls `on` with how
    /// far it has come and stops when that returns false.
    pub fn hear(&mut self, x: &[f32], from: usize, to: usize, lesson: &mut Lesson, mut on: impl FnMut(f32) -> bool) -> bool {
        let n = x.len();
        // How loud, all along.
        let mut w = Weight::new(RATE);
        let mut sum = vec![0.0f64; n + 1];
        for (i, v) in x.iter().enumerate() {
            sum[i + 1] = sum[i] + f64::from(w.run(*v).powi(2));
        }
        let loud = |t: usize, r: usize| {
            let (a, b) = (t.saturating_sub(r), (t + r).min(n));
            db_power(((sum[b] - sum[a]) / (b - a).max(1) as f64) as f32)
        };
        for t in (from..to.min(n)).step_by(HOP) {
            self.loudest = self.loudest.max(loud(t, 480));
        }
        let floor = (self.loudest - DEPTH).max(-75.0);

        // The way through all pitches.
        let half: Vec<f32> = (0..n / 2).map(|i| (0..47).map(|k| (2 * i + k).checked_sub(23).and_then(|j| x.get(j)).map_or(0.0, |v| v * self.half[k])).sum()).collect();
        let pad = |x: &[f32], span: usize| {
            let mut round = Round::default();
            vec![0.0; span].into_iter().chain(x.iter().copied()).map(|v| round.run(v)).collect::<Vec<f32>>()
        };
        let (sl, sh) = (self.low.span(), self.high.span());
        let (low, high) = (pad(&half, sl), pad(x, sh));
        let mut path = Path::default();
        let mut track: Vec<(f32, Option<Guess>)> = Vec::with_capacity(n / HOP + 1);
        const AGE: usize = DEEP / 2;
        let ends = n / HOP;
        for i in 0..=ends {
            let e = i * HOP;
            let (mut a, mut b) = ([Guess::default(); GUESSES], [Guess::default(); GUESSES]);
            let quiet = loud(e.saturating_sub(300), 480) < floor;
            if !quiet {
                self.low.look(&low[..sl + e / 2], &mut a);
                self.high.look(&high[..sh + e], &mut b);
            }
            path.push(&best_of(&a, &b), quiet);
            let last = i == ends;
            path.back(|age, g| {
                if last && age < AGE || age == AGE {
                    let e = (i - age) * HOP;
                    track.push((e as f32 - g.map_or(300.0, |g| middle(g.hz, RATE)), g));
                }
                age >= AGE
            });
            if i % 64 == 0 && !on(0.45 * i as f32 / ends.max(1) as f32) {
                return false;
            }
        }
        track.sort_by(|a, b| a.0.total_cmp(&b.0));

        // And now one moment after the other.
        let mut gesture = Gesture::new(HOP_SECS);
        let mut j = 0;
        let mut was = false;
        for (i, t) in (0..n).step_by(HOP).enumerate() {
            while j + 1 < track.len() && track[j + 1].0 <= t as f32 {
                j += 1;
            }
            let here = match (track.get(j), track.get(j + 1)) {
                (Some((ta, Some(a))), Some((tb, Some(b)))) if (a.hz / b.hz).log2().abs() < 0.08 && tb - ta < 4.0 * HOP as f32 => {
                    let u = ((t as f32 - ta) / (tb - ta).max(1.0)).clamp(0.0, 1.0);
                    Some((a.hz + (b.hz - a.hz) * u, (b.hz - a.hz) / (tb - ta).max(64.0) * RATE, a.sure.min(b.sure)))
                }
                _ => None,
            };
            let level = loud(t, 480);
            let counts = t >= from && t < to && level > floor;
            if counts {
                lesson.sounding += HOP_SECS;
            }
            let g = gesture.step(here.is_some(), here.map_or(0.0, |h| h.0.log2()), level);
            if let Some((hz, slope, sure)) = here {
                if !was {
                    self.blocks += 1;
                }
                if counts
                    && sure > 0.7
                    && let Some(mut f) = self.moment(x, t as f64, hz, slope)
                {
                    f.sure = sure;
                    f.gesture = g;
                    // A long note is several blocks.
                    f.block = self.blocks * 64 + (i / 60 % 64) as u32;
                    lesson.frames.push(f);
                }
            } else if counts && level > floor + 12.0 {
                self.breath(x, t, lesson);
            }
            was = here.is_some();
            if counts && i % 4 == 0 {
                self.colour(x, t, level, lesson);
            }
            if i % 64 == 0 && !on(0.45 + 0.55 * i as f32 / ends.max(1) as f32) {
                return false;
            }
        }
        true
    }

    /// `n` samples around `at`, a period of them `per` samples long.
    fn stretch(&self, x: &[f32], at: f64, hz: f64, slope: f64, per: usize, n: usize, put: impl Fn(&mut Complex32, f32), out: &mut [Complex32]) {
        let bend = 0.5 * slope / (hz * hz * hz);
        for (i, o) in out[..n].iter_mut().enumerate() {
            let u = (i as f64 - 0.5 * n as f64) / per as f64;
            put(o, self.between.read(x, at + f64::from(RATE) * (u / hz - bend * u * u)));
        }
    }

    fn moment(&mut self, x: &[f32], at: f64, hz: f32, slope: f32) -> Option<Frame> {
        // Samples in a period: enough for all that the recording has.
        let per = ((46_000.0 / hz).ceil() as usize).next_power_of_two().max(16);
        let which = if per >= 1024 {
            2
        } else if per == 512 {
            1
        } else {
            0
        };
        let n = self.fft[which].1.len();
        let m = n / per;
        let (mut hz, slope) = (f64::from(hz), f64::from(slope));
        let mut buf = std::mem::take(&mut self.scratch);
        let (fft, win) = (self.fft[which].0.clone(), std::mem::take(&mut self.fft[which].1));
        // Two looks, one period apart: does every harmonic come round to
        // where it was? If not, the pitch was a little off.
        for _ in 0..2 {
            let t = 0.5 * f64::from(RATE) / hz;
            self.stretch(x, at - t, hz, slope, per, n, |o, v| o.re = v, &mut buf);
            self.stretch(x, at + t, hz, slope, per, n, |o, v| o.im = v, &mut buf);
            buf[..n].iter_mut().zip(&win).for_each(|(b, w)| *b *= w);
            fft.process(&mut buf[..n]);
            let (mut num, mut den) = (0.0f64, 1e-20f64);
            for k in 1..=10usize.min(per / 2 - 1) {
                let (p, q) = (buf[k * m], buf[n - k * m].conj());
                let (a, b) = ((p + q) * 0.5, (p - q) * Complex32::new(0.0, -0.5));
                let turn = f64::from((b * a.conj()).arg()) / std::f64::consts::TAU;
                let weight = f64::from(a.norm() * b.norm());
                if turn.abs() * 1.0 < 0.25 {
                    num += weight * turn * k as f64;
                    den += weight * (k * k) as f64;
                }
            }
            hz *= 1.0 + (num / den).clamp(-0.02, 0.02);
        }
        self.stretch(x, at, hz, slope, per, n, |o, v| *o = Complex32::new(v, 0.0), &mut buf);
        buf[..n].iter_mut().zip(&win).for_each(|(b, w)| *b *= w);
        fft.process(&mut buf[..n]);

        let oct = hz.log2() as f32;
        let (sw, sww): (f32, f32) = (win.iter().sum(), win.iter().map(|w| w * w).sum());
        let count = ((TOP / hz as f32) as usize).min(HARMS).min(per / 2 - 1);
        if count == 0 {
            self.scratch = buf;
            self.fft[which].1 = win;
            return None;
        }
        // Between the lines. The middle one of three in every gap: what a
        // tremble spills over from the harmonics does not fall on all of them.
        let (long, wide) = (self.long[which].0.clone(), std::mem::take(&mut self.long[which].1));
        let mut far = std::mem::take(&mut self.far);
        self.stretch(x, at, hz, slope, per, 2 * n, |o, v| *o = Complex32::new(v, 0.0), &mut far);
        far[..2 * n].iter_mut().zip(&wide).for_each(|(b, w)| *b *= w);
        long.process(&mut far[..2 * n]);
        let all: f32 = wide.iter().map(|w| w * w).sum();
        self.long[which].1 = wide;
        let density = 2.0 / (all * per as f32 * hz as f32);
        let mut gap = vec![0.0f32; count + 2];
        let (mut band, mut bands) = ([0.0f64; BANDS], [1e-9f64; BANDS]);
        for (k, gap) in gap.iter_mut().enumerate() {
            let mid = (2 * k + 1) * m;
            // A quarter of the gap to either side, one line at least.
            let r = (m / 4).max(1);
            let mut three = [0.0f32; 3];
            for (i, t) in three.iter_mut().enumerate() {
                let c = mid - r + i * r;
                let w = r / 2;
                *t = far[c - w..=c + w].iter().map(|b| b.norm_sqr()).sum::<f32>() / (2 * w + 1) as f32;
            }
            three.sort_unstable_by(f32::total_cmp);
            // The middle of three such numbers is a little less than their mean.
            let e = three[1] * if r < 2 { 1.2 } else { 1.05 };
            *gap = e * sww / all;
            if k == 0 {
                // Below the first harmonic every line counts for itself.
                for (b, x) in far.iter().enumerate().take(2 * m - 2).skip(2) {
                    let (i, u) = band_of(b as f32 * hz as f32 / (2 * m) as f32);
                    for (i, u) in [(i, 1.0 - u), (i + 1, u)] {
                        if i < BANDS && u > 0.0 {
                            band[i] += f64::from(u * x.norm_sqr());
                            bands[i] += f64::from(u);
                        }
                    }
                }
                continue;
            }
            let (i, u) = band_of((k as f32 + 0.5) * hz as f32);
            for (i, u) in [(i, 1.0 - u), (i + 1, u)] {
                if i < BANDS && u > 0.0 {
                    band[i] += f64::from(u * e);
                    bands[i] += f64::from(u);
                }
            }
        }
        self.far = far;
        // On the lines, less the noise that is there as well.
        let mut harm = vec![0.0f32; count].into_boxed_slice();
        let mut phase = [f32::NAN; PHASES];
        let first = buf[m].arg();
        let mut power = 0.0f32;
        for k in 1..=count {
            let e = buf[k * m].norm_sqr();
            let hiss = 0.5 * (gap[k - 1] + gap[k]);
            let e = (e - hiss).max(0.03 * hiss + 1e-20);
            let p = 2.0 * e / (sw * sw);
            harm[k - 1] = p;
            power += p * self.curve.at(oct + (k as f32).log2());
            if k <= PHASES && e > 8.0 * hiss {
                phase[k - 1] = ((buf[k * m].arg() - k as f32 * first) / TAU).rem_euclid(1.0);
            }
        }
        let mut noise = [0.0f32; BANDS];
        for i in (0..BANDS).rev() {
            // Where there is nothing to look at it goes down, to either side.
            noise[i] = if bands[i] > 0.2 {
                density * (band[i] / bands[i]) as f32
            } else if i + 1 < BANDS {
                0.4 * noise[i + 1]
            } else {
                0.0
            };
        }
        let pure = power;
        power += noise_power(&noise, &self.curve);
        let pure = pure / power.max(1e-20);
        self.scratch = buf;
        self.fft[which].1 = win;
        let loud = db_power(power);
        harm.iter_mut().for_each(|p| *p = (db_power(*p) - loud).max(-110.0));
        let noise = noise.map(|p| (10.0 * p.max(1e-20).log10() - loud).max(-150.0));
        Some(Frame { oct, loud, pure, sure: 0.0, gesture: [0.0; GESTURE], harm, noise, phase, block: 0 })
    }

    fn spectrum(&mut self, x: &[f32], t: usize, which: usize) -> (Vec<f32>, f32) {
        let n = self.fft[which].1.len();
        let mut buf = std::mem::take(&mut self.scratch);
        for i in 0..n {
            let v = (t + i).checked_sub(n / 2).and_then(|j| x.get(j)).copied().unwrap_or(0.0);
            buf[i] = Complex32::new(v * self.fft[which].1[i], 0.0);
        }
        self.fft[which].0.process(&mut buf[..n]);
        let sww: f32 = self.fft[which].1.iter().map(|w| w * w).sum();
        let p = buf[..n / 2].iter().map(|b| 2.0 * b.norm_sqr() / (sww * RATE)).collect();
        self.scratch = buf;
        (p, RATE / n as f32)
    }

    fn breath(&mut self, x: &[f32], t: usize, lesson: &mut Lesson) {
        let (p, line) = self.spectrum(x, t, 0);
        let (mut band, mut bands) = ([0.0f32; BANDS], [1e-9f32; BANDS]);
        for (b, p) in p.iter().enumerate().skip(2) {
            let (i, u) = band_of(b as f32 * line);
            for (i, u) in [(i, 1.0 - u), (i + 1, u)] {
                if i < BANDS {
                    band[i] += u * p;
                    bands[i] += u;
                }
            }
        }
        let d: [f32; BANDS] = std::array::from_fn(|i| band[i] / bands[i]);
        let all = noise_power(&d, &self.curve);
        if all > 1e-9 {
            lesson.breath.iter_mut().zip(d).for_each(|(b, d)| *b += f64::from(d / all));
            lesson.breaths += 1.0;
        }
    }

    fn colour(&mut self, x: &[f32], t: usize, loud: f32, lesson: &mut Lesson) {
        let (p, line) = self.spectrum(x, t, 1);
        let mut outline = Box::new([0.0f32; BODY]);
        for (i, o) in outline.iter_mut().enumerate() {
            // A sixth of an octave to either side, four lines at least.
            let f = (BODY_FROM + i as f32 / BODY_STEPS).exp2();
            let (a, b) = ((f * 0.89 / line).min(f / line - 2.0).max(1.0) as usize, ((f * 1.122 / line).max(f / line + 2.0) as usize).min(p.len() - 1));
            let a = a.min(b);
            *o = 10.0 * (p[a..=b].iter().sum::<f32>() / (b + 1 - a) as f32).max(1e-20).log10() - loud;
        }
        // Tones stand out from their neighbours; hiss does not.
        let mut flat = 0.0;
        let mut blocks = 0.0;
        for c in p[(150.0 / line) as usize..(6000.0 / line) as usize].chunks_exact(12) {
            let mean = c.iter().sum::<f32>() / 12.0;
            if mean > 1e-16 {
                let w = mean.sqrt();
                flat += w * (c.iter().map(|v| v.max(1e-20).ln()).sum::<f32>() / 12.0 - mean.ln()) * 4.343;
                blocks += w;
            }
        }
        let tonal = ((-flat / f32::max(blocks, 1e-20) - 3.5) / 6.0).clamp(0.0, 1.0);
        lesson.colours.push(Colour { loud, outline, tonal });
    }
}

/// The band below a frequency, and how far it is to the next.
pub fn band_of(f: f32) -> (usize, f32) {
    if f <= BAND_AT[0] {
        return (0, 0.0);
    }
    if f >= BAND_AT[BANDS - 1] {
        return (BANDS - 1, 0.0);
    }
    let i = BAND_AT.iter().rposition(|b| *b <= f).unwrap_or(0);
    (i, (f / BAND_AT[i]).ln() / (BAND_AT[i + 1] / BAND_AT[i]).ln())
}

/// Weighted power of a noise given by its density in every band.
pub fn noise_power(density: &[f32; BANDS], curve: &Curve) -> f32 {
    density.iter().zip(BAND_AT).enumerate().map(|(i, (d, f))| d * band_width(i) * curve.at(f.log2())).sum()
}

/// What a band has to itself, in Hz.
pub fn band_width(i: usize) -> f32 {
    let a = if i == 0 { 0.6 * BAND_AT[0] } else { BAND_AT[i - 1] };
    let b = if i + 1 == BANDS { 20_500.0 } else { BAND_AT[i + 1] };
    if i == 0 { 0.5 * (BAND_AT[1] - a) + 0.2 * BAND_AT[0] } else { 0.5 * (b - a) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::quick::Rng;

    /// A tone whose harmonics fall by `tilt` dB per octave, with vibrato, and
    /// noise of a known density.
    fn tone(hz: f32, tilt: f32, noise: f32, secs: f32) -> Vec<f32> {
        let mut rng = Rng::new(3);
        let mut ph = 0.0f64;
        (0..(secs * RATE) as usize)
            .map(|i| {
                let t = i as f32 / RATE;
                let f = hz * (0.02 * (TAU * 5.5 * t).sin()).exp2();
                ph += f64::from(f / RATE);
                let mut s = 0.0;
                for k in 1..=((19_000.0 / hz) as usize).min(60) {
                    let kf = k as f32;
                    s += 0.1 * 10f32.powf(tilt * kf.log2() / 20.0) * (TAU * ((kf as f64 * ph).fract() as f32 + 0.1 * kf)).sin();
                }
                s + noise * rng.bell()
            })
            .collect()
    }

    #[test]
    fn it_finds_what_was_put_in() {
        for hz in [70.0, 146.8, 330.0, 880.0, 1800.0] {
            let sigma = 0.002f32;
            let x = tone(hz, -6.0, sigma, 1.0);
            let mut l = Lesson::default();
            Hearing::default().hear(&x, 0, x.len(), &mut l, |_| true);
            assert!(l.voiced() > 0.85, "{hz}: only {} s", l.voiced());
            let mid = &l.frames[40..l.frames.len() - 40];
            let mean = |f: &dyn Fn(&Frame) -> f32| mid.iter().map(f).sum::<f32>() / mid.len() as f32;
            let cents = 1200.0 * (mean(&|f| f.oct) - hz.log2());
            assert!(cents.abs() < 4.0, "{hz}: {cents} cents");
            for k in [2usize, 5, 9] {
                let d = mean(&|f| f.harm[k - 1] - f.harm[0]);
                assert!((d + 6.0 * (k as f32).log2()).abs() < 0.6, "{hz}, harmonic {k}: {d} dB");
            }
            // White noise of that deviation, per Hz, in dB (the mean of a logarithm is 2.5 dB or less below).
            let want = 10.0 * (sigma * sigma * 2.0 / RATE).log10();
            let got = mean(&|f| f.noise[14] + f.loud);
            assert!((got - want).abs() < 4.5, "{hz}: noise {got} for {want}");
        }
    }
}
