//! Loudness as an ear has it, near enough: the K weighting of ITU-R BS.1770.
//! The player is measured through a filter; what the model plays is added up
//! on paper with the same weighting, so the two agree without listening.

/// The two stages of the weighting, made for any sample rate.
#[derive(Clone, Default)]
pub struct Weight {
    b: [[f32; 3]; 2],
    a: [[f32; 2]; 2],
    z: [[f32; 2]; 2],
}

fn stages(fs: f64) -> [([f64; 3], [f64; 2]); 2] {
    // The analogue prototypes behind the coefficients of the standard.
    let (f0, g, q) = (1_681.974_450_955_533, 3.999_843_853_973_347_f64, 0.707_175_236_955_419_6);
    let k = (std::f64::consts::PI * f0 / fs).tan();
    let vh = 10f64.powf(g / 20.0);
    let vb = vh.powf(0.499_666_774_154_541_6);
    let a0 = 1.0 + k / q + k * k;
    let shelf = ([(vh + vb * k / q + k * k) / a0, 2.0 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0], [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0]);
    let (f0, q) = (38.135_470_876_024_44, 0.500_327_037_323_877_3);
    let k = (std::f64::consts::PI * f0 / fs).tan();
    let a0 = 1.0 + k / q + k * k;
    let pass = ([1.0, -2.0, 1.0], [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0]);
    [shelf, pass]
}

impl Weight {
    pub fn new(fs: f32) -> Self {
        let s = stages(f64::from(fs));
        Self { b: s.map(|s| s.0.map(|v| v as f32)), a: s.map(|s| s.1.map(|v| v as f32)), z: [[0.0; 2]; 2] }
    }

    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        let mut x = x;
        for i in 0..2 {
            let y = self.b[i][0] * x + self.z[i][0];
            self.z[i][0] = self.b[i][1] * x - self.a[i][0] * y + self.z[i][1];
            self.z[i][1] = self.b[i][2] * x - self.a[i][1] * y;
            x = y;
        }
        x
    }

    pub fn clear(&mut self) {
        self.z = [[0.0; 2]; 2];
    }
}

/// What the weighting does to the power of a sine of `hz`.
fn exact(hz: f64) -> f64 {
    let fs = 192_000.0;
    let w = std::f64::consts::TAU * hz / fs;
    stages(fs)
        .iter()
        .map(|(b, a)| {
            let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
            let num = (b[0] + b[1] * c1 + b[2] * c2).powi(2) + (b[1] * s1 + b[2] * s2).powi(2);
            let den = (1.0 + a[0] * c1 + a[1] * c2).powi(2) + (a[0] * s1 + a[1] * s2).powi(2);
            num / den
        })
        .product()
}

/// The same as a table over the logarithm of the frequency, 24 steps to the
/// octave from 16 Hz.
pub struct Curve([f32; 260]);

impl Default for Curve {
    fn default() -> Self {
        Self(std::array::from_fn(|i| exact(16.0 * (i as f64 / 24.0).exp2()) as f32))
    }
}

impl Curve {
    /// `oct`: log2 of the frequency in Hz.
    #[inline(always)]
    pub fn at(&self, oct: f32) -> f32 {
        let x = ((oct - 4.0) * 24.0).clamp(0.0, 258.0);
        let i = x as usize;
        let f = x - i as f32;
        self.0[i] + (self.0[i + 1] - self.0[i]) * f
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_and_table_agree() {
        let curve = Curve::default();
        for fs in [44_100.0f32, 48_000.0, 96_000.0] {
            for hz in [60.0f32, 200.0, 1000.0, 3000.0, 9000.0] {
                let mut w = Weight::new(fs);
                let mut p = 0.0f64;
                let n = fs as usize;
                for i in 0..n {
                    let y = w.run((std::f64::consts::TAU * f64::from(hz) * i as f64 / f64::from(fs)).sin() as f32);
                    if i >= n / 2 {
                        p += f64::from(y * y);
                    }
                }
                let got = 10.0 * (2.0 * p / (n / 2) as f64).log10();
                let want = 10.0 * f64::from(curve.at(hz.log2())).log10();
                assert!((got - want).abs() < 0.2, "{fs} {hz}: {got} {want}");
            }
        }
    }
}
