//! One moment alone is easily an octave wrong. A path through many of them
//! is not: staying where one is costs nothing, leaping does. (A Viterbi
//! search that answers with a small delay.)

use super::pitch::{GUESSES, Guess};

/// Moments remembered.
pub const DEEP: usize = 64;
const NONE: usize = GUESSES;
const STATES: usize = GUESSES + 1;

/// What it costs to go from note to silence or back,
const TURN: f32 = 0.30;
/// to leap (per octave, and at most),
const LEAP: f32 = 2.2;
const LEAP_MOST: f32 = 0.55;
/// and to say that there is no pitch.
const NO_PITCH: f32 = 0.36;

#[derive(Clone, Copy, Default)]
struct Moment {
    guess: [Guess; GUESSES],
    from: [u8; STATES],
}

pub struct Path {
    cost: [f32; STATES],
    past: [Moment; DEEP],
    at: usize,
    pub len: usize,
}

impl Default for Path {
    fn default() -> Self {
        Self { cost: [0.0; STATES], past: [Moment::default(); DEEP], at: 0, len: 0 }
    }
}

impl Path {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Another moment. `quiet`: nothing is to be heard, whatever the guesses.
    pub fn push(&mut self, guess: &[Guess; GUESSES], quiet: bool) {
        let last = self.past[self.at].guess;
        let mut m = Moment { guess: *guess, from: [0; STATES] };
        let mut next = [f32::MAX; STATES];
        for to in 0..STATES {
            let here = if to == NONE {
                if quiet { 0.0 } else { NO_PITCH }
            } else if guess[to].hz <= 0.0 || quiet {
                m.from[to] = NONE as u8;
                next[to] = 1e6;
                continue;
            } else {
                // A little in favour of the higher of two that are as good.
                1.0 - guess[to].sure - 0.01 * (guess[to].hz * 0.01).log2()
            };
            for from in 0..STATES {
                let way = match (from, to) {
                    (NONE, NONE) => 0.0,
                    (NONE, _) | (_, NONE) => TURN,
                    (f, t) if last[f].hz > 0.0 => (LEAP * (guess[t].hz / last[f].hz).log2().abs()).min(LEAP_MOST),
                    _ => 1e6,
                };
                let c = self.cost[from] + way + here;
                if c < next[to] {
                    next[to] = c;
                    m.from[to] = from as u8;
                }
            }
        }
        let least = next.iter().copied().fold(f32::MAX, f32::min);
        self.cost = next.map(|c| (c - least).min(1e6));
        self.at = (self.at + 1) % DEEP;
        self.past[self.at] = m;
        self.len = (self.len + 1).min(DEEP);
    }

    /// Walks back from now. `see(age, guess)` gets every moment in turn, 0
    /// being the present one, until it says that it has seen enough.
    pub fn back(&self, mut see: impl FnMut(usize, Option<Guess>) -> bool) {
        let mut s = (0..STATES).min_by(|a, b| self.cost[*a].total_cmp(&self.cost[*b])).unwrap_or(NONE);
        let mut at = self.at;
        for age in 0..self.len {
            let m = &self.past[at];
            let g = (s != NONE).then(|| m.guess[s]);
            if see(age, g) {
                return;
            }
            s = usize::from(m.from[s]);
            at = (at + DEEP - 1) % DEEP;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_octave_for_a_moment_is_not_believed() {
        let mut p = Path::default();
        let g = |a: f32, b: f32| {
            let mut x = [Guess::default(); GUESSES];
            x[0] = Guess { hz: 220.0, sure: a };
            x[1] = Guess { hz: 440.0, sure: b };
            x
        };
        for i in 0..30 {
            // Twice the octave looks better.
            let odd = (12..14).contains(&i);
            p.push(&if odd { g(0.90, 0.99) } else { g(0.98, 0.70) }, false);
        }
        let mut seen = 0;
        p.back(|_, g| {
            assert_eq!(g.map(|g| g.hz), Some(220.0));
            seen += 1;
            false
        });
        assert_eq!(seen, 30);
    }
}
