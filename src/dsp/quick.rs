//! Small sums that are done very often.

use std::f32::consts::LOG2_10;

/// 2^x, to about 2 parts in a million.
#[inline(always)]
pub fn exp2(x: f32) -> f32 {
    let x = x.clamp(-120.0, 120.0);
    // Round to nearest without calling anybody: the compiler can do eight at once.
    let r = (x + 12_582_912.0) - 12_582_912.0;
    let f = x - r;
    let p = 1.0 + f * (0.693_147_2 + f * (0.240_226_5 + f * (0.055_504_11 + f * (0.009_618_13 + f * 0.001_339_89))));
    p * f32::from_bits(((r as i32 + 127) << 23) as u32)
}

/// Decibels to a factor.
#[inline(always)]
pub fn amp(db: f32) -> f32 {
    exp2(db * (LOG2_10 / 20.0))
}

/// Power to decibels, with a floor.
#[inline]
pub fn db_power(p: f32) -> f32 {
    10.0 * p.max(1e-12).log10()
}

/// sin(2πx) for any x, to about 1 part in 100 000.
#[inline(always)]
pub fn sine(x: f32) -> f32 {
    let x = x - ((x + 12_582_912.0) - 12_582_912.0);
    // Fold into a quarter turn.
    let y = 0.25 - (x.abs() - 0.25).abs();
    let y = if x < 0.0 { -y } else { y };
    let z = y * y;
    y * (6.283_185 + z * (-41.341_68 + z * (81.602_3 + z * (-76.574_98 + z * 39.710_67))))
}

/// Sum of products, eight at a time.
#[inline(always)]
pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut s = [0.0f32; 8];
    let (x, y) = (a.chunks_exact(8), b.chunks_exact(8));
    let rest: f32 = x.remainder().iter().zip(y.remainder()).map(|(p, q)| p * q).sum();
    for (p, q) in x.zip(y) {
        for i in 0..8 {
            s[i] += p[i] * q[i];
        }
    }
    let four: [f32; 4] = std::array::from_fn(|i| s[i] + s[i + 4]);
    (four[0] + four[2]) + (four[1] + four[3]) + rest
}

pub fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Dice that always fall the same way when started the same way.
#[derive(Clone)]
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9) | 1)
    }
    #[inline(always)]
    pub fn bits(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
    /// 0 to 1.
    #[inline(always)]
    pub fn part(&mut self) -> f32 {
        (self.bits() >> 8) as f32 * (1.0 / 16_777_216.0)
    }
    /// Nearly Gaussian, variance 1.
    #[inline(always)]
    pub fn bell(&mut self) -> f32 {
        let mut s = 0.0;
        for _ in 0..4 {
            s += self.part() - 0.5;
        }
        s * 1.732_050_8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_short_cuts_arrive() {
        for i in -4000..4000 {
            let x = i as f32 * 0.01;
            assert!((exp2(x) / x.exp2() - 1.0).abs() < 1e-5, "2^{x}");
            let s = (std::f64::consts::TAU * f64::from(x)).sin() as f32;
            assert!((sine(x) - s).abs() < 2e-5 * (1.0 + x.abs()), "sin {x}: {} {s}", sine(x));
        }
    }
}
