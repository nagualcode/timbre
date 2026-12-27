//! What a note is doing, in three numbers: which way its loudness goes, and
//! how long ago it began, twice. The pupil sees them while it learns and the
//! engine while it plays, and they must be the same: hence one place.

/// Numbers in a gesture.
pub const GESTURE: usize = 3;

#[derive(Clone)]
pub struct Gesture {
    dt: f32,
    fast: f32,
    slow: f32,
    low: f32,
    age: f32,
    settled: f32,
    out: [f32; GESTURE],
}

impl Gesture {
    /// `dt`: seconds from one call of [`Self::step`] to the next.
    pub fn new(dt: f32) -> Self {
        Self { dt, fast: -90.0, slow: -90.0, low: -90.0, age: 9.0, settled: 0.0, out: [0.0; GESTURE] }
    }

    pub fn step(&mut self, voiced: bool, oct: f32, loud: f32) -> [f32; GESTURE] {
        let toward = |x: &mut f32, y: f32, t: f32| *x += (y - *x) * (1.0 - (-self.dt / t).exp());
        if !voiced {
            self.age = 9.0;
            self.settled = 0.0;
            self.fast = loud;
            self.slow = loud;
            self.low = loud;
            self.out = [0.0; GESTURE];
            return self.out;
        }
        if self.settled == 0.0 {
            // From nothing: a note begins.
            self.age = 0.0;
            self.settled = oct;
            self.low = loud;
        }
        toward(&mut self.fast, loud, 0.008);
        toward(&mut self.slow, loud, 0.045);
        toward(&mut self.low, loud, 0.12);
        self.low = self.low.min(loud);
        // Another note, or the same one struck again.
        if (oct - self.settled).abs() > 0.8 / 12.0 && self.age > 0.06 || loud - self.low > 9.0 && self.age > 0.10 {
            self.age = 0.0;
            self.low = loud;
            self.settled = oct;
        }
        toward(&mut self.settled, oct, 0.10);
        self.out = [((self.fast - self.slow) / 8.0).clamp(-1.0, 1.0), (-self.age / 0.05).exp(), (-self.age / 0.30).exp()];
        self.age += self.dt;
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_begins_once() {
        let mut g = Gesture::new(0.003);
        let mut starts = 0;
        for i in 0..1000 {
            // Vibrato of a quarter tone, then a third up.
            let t = i as f32 * 0.003;
            let oct = 8.0 + 0.04 * (std::f32::consts::TAU * 5.5 * t).sin() + if t > 1.5 { 4.0 / 12.0 } else { 0.0 };
            let o = g.step(t > 0.3, oct, -20.0);
            starts += usize::from(o[1] == 1.0);
        }
        assert_eq!(starts, 2);
    }
}
