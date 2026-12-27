//! How high is it? A normalised cross-correlation that listens for two
//! periods of whatever it is looking for: a high voice is recognised after
//! four milliseconds, a double bass takes its time. Used by the ear that
//! follows the player and, with all the time in the world, by the pupil.

use super::quick::dot;

/// One guess: a pitch in Hz, and how much the last two periods of it are
/// alike (1 = the same twice).
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Guess {
    pub hz: f32,
    pub sure: f32,
}

/// Guesses kept for one moment.
pub const GUESSES: usize = 6;
/// No window is shorter than this, in seconds.
const LEAST: f32 = 0.0045;

/// Everything needed to look for pitches between two bounds. Nothing in here
/// allocates once it is made.
pub struct Finder {
    fs: f32,
    from: usize,
    to: usize,
    least: usize,
    alike: Vec<f32>,
    energy: Vec<f64>,
}

/// Rounds off what is above a quarter of the rate: a peak between two samples
/// is then as high as one that falls on a sample.
#[derive(Clone, Copy, Default)]
pub struct Round([f32; 4]);

impl Round {
    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        let z = &mut self.0;
        let y = (x + 4.0 * z[0] + 6.0 * z[1] + 4.0 * z[2] + z[3]) * 0.0625;
        *z = [x, z[0], z[1], z[2]];
        y
    }
}

impl Finder {
    pub fn new(fs: f32, low: f32, high: f32) -> Self {
        let (from, to) = (((fs / high).floor() as usize).max(3), (fs / low).ceil() as usize + 1);
        Self { fs, from, to, least: (LEAST * fs) as usize, alike: vec![0.0; to + 2], energy: vec![0.0; 2 * to.max((LEAST * fs) as usize) + to + 8] }
    }

    /// How many samples it wants to see.
    pub fn span(&self) -> usize {
        self.to + self.to.max(self.least) + 2
    }

    fn window(&self, lag: usize) -> usize {
        lag.max(self.least)
    }

    /// Looks at the end of `x`, of which there must be [`Self::span`]
    /// samples. The guesses come sorted, the surest first; what is not one
    /// has no pitch.
    pub fn look(&mut self, x: &[f32], out: &mut [Guess; GUESSES]) {
        let n = self.span();
        let x = &x[x.len() - n..];
        *out = [Guess::default(); GUESSES];
        self.energy[0] = 0.0;
        for (i, v) in x.iter().enumerate() {
            self.energy[i + 1] = self.energy[i] + f64::from(v * v);
        }
        let total = self.energy[n];
        if total < 1e-9 {
            return;
        }
        for lag in self.from - 1..=self.to {
            let w = self.window(lag);
            let (a, b) = (n - w, n - w - lag);
            let e = (self.energy[n] - self.energy[a]) + (self.energy[n - lag] - self.energy[b]);
            self.alike[lag] = if e > 1e-9 { 2.0 * dot(&x[a..n], &x[b..b + w]) / e as f32 } else { 0.0 };
        }
        for lag in self.from..self.to {
            let (l, c, r) = (self.alike[lag - 1], self.alike[lag], self.alike[lag + 1]);
            if c < 0.3 || c < l || c <= r {
                continue;
            }
            let bend = l - 2.0 * c + r;
            let d = if bend < -1e-9 { (0.5 * (l - r) / bend).clamp(-0.5, 0.5) } else { 0.0 };
            let sure = (c - 0.25 * (l - r) * d).min(1.0);
            let g = Guess { hz: self.fs / (lag as f32 + d), sure };
            // Keep the list sorted; longer lags give way when they say the same.
            let worth = |g: &Guess| g.sure + 0.01 * (g.hz.max(1.0)).log2();
            if let Some(at) = out.iter().position(|o| worth(&g) > worth(o) || o.hz == 0.0) {
                out[at..].rotate_right(1);
                out[at] = g;
            }
        }
        for g in out.iter_mut().filter(|g| g.hz > 0.0) {
            self.sharpen(x, g);
        }
    }

    /// A lag of a few samples is a coarse ruler. So measure several periods
    /// in one go, as far as they are still alike.
    fn sharpen(&self, x: &[f32], g: &mut Guess) {
        let n = x.len();
        let mut lag = self.fs / g.hz;
        for m in [2usize, 4, 8] {
            let long = lag * m as f32;
            let at = long.round() as usize;
            if at + 2 > self.to || lag > 0.012 * self.fs {
                break;
            }
            let w = self.window(at).min(n - at - 2);
            let c = |l: usize| {
                let e = (self.energy[n] - self.energy[n - w]) + (self.energy[n - l] - self.energy[n - w - l]);
                if e > 1e-9 { 2.0 * dot(&x[n - w..], &x[n - w - l..n - l]) / e as f32 } else { 0.0 }
            };
            let (l, mid, r) = (c(at - 1), c(at), c(at + 1));
            let bend = l - 2.0 * mid + r;
            if mid < 0.8 || bend > -1e-9 {
                break;
            }
            let d = 0.5 * (l - r) / bend;
            if d.abs() > 1.0 {
                break;
            }
            lag = (at as f32 + d) / m as f32;
        }
        g.hz = self.fs / lag;
    }
}

/// Two lists of guesses, the best of both.
pub fn best_of(a: &[Guess; GUESSES], b: &[Guess; GUESSES]) -> [Guess; GUESSES] {
    let mut all = [Guess::default(); 2 * GUESSES];
    all[..GUESSES].copy_from_slice(a);
    all[GUESSES..].copy_from_slice(b);
    all.sort_unstable_by(|p, q| q.sure.total_cmp(&p.sure));
    // Where the two ranges overlap both have found the same.
    let mut out = [Guess::default(); GUESSES];
    let mut n = 0;
    for g in all {
        if n < GUESSES && g.hz > 0.0 && !out[..n].iter().any(|o: &Guess| (o.hz / g.hz - 1.0).abs() < 0.01) {
            out[n] = g;
            n += 1;
        }
    }
    // What repeats after one period repeats after two and three as well. If
    // the short one is as good as the long one, the long one is not the note.
    let all = out;
    for g in &mut out[..n] {
        let again = all[..n].iter().any(|o| {
            let r = o.hz / g.hz;
            r > 1.9 && r < 6.1 && (r / r.round() - 1.0).abs() < 0.02 && o.sure > g.sure - 0.04
        });
        if again {
            g.sure -= 0.07;
        }
    }
    out.sort_unstable_by(|p, q| q.sure.total_cmp(&p.sure));
    out
}

/// Middle of the stretch of sound that a guess is about, in samples before
/// its end.
pub fn middle(hz: f32, fs: f32) -> f32 {
    let t = fs / hz;
    0.5 * (t + t.max(LEAST * fs))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reads_a_ruler() {
        let fs = 48_000.0;
        let mut f = Finder::new(fs, 55.0, 2500.0);
        for hz in [58.0f32, 82.4, 110.0, 220.0, 440.0, 987.8, 1760.0, 2400.0] {
            // Twelve harmonics that fall off slowly.
            let x: Vec<f32> = (0..f.span() + 100).map(|i| (1..=12).filter(|k| *k as f32 * hz < 20_000.0).map(|k| (std::f32::consts::TAU * (k as f32 * hz * i as f32 / fs).fract() + k as f32).sin() / (k as f32).sqrt()).sum::<f32>()).collect();
            let mut round = Round::default();
            let x: Vec<f32> = x.into_iter().map(|v| round.run(v)).collect();
            let mut out = [Guess::default(); GUESSES];
            f.look(&x, &mut out);
            let cents = 1200.0 * (out[0].hz / hz).log2();
            assert!(cents.abs() < 6.0, "{hz} Hz: {:?}, {cents} cents", out[0]);
            assert!(out[0].sure > 0.97, "{hz}: {:?}", out[0]);
        }
    }
}
