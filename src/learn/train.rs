//! Teaches the net. It is shown moments in no particular order, says by how
//! much map and body will be wrong, and is told by how much they were. First
//! four times with a quarter of the lesson hidden: how it does on the hidden
//! part tells how long to go on and how far to trust it. If it does not do
//! better there than no net at all, there will be no net. Otherwise once more
//! with everything.

use super::fit::Row;
use crate::dsp::quick::{Rng, dot};
use crate::model::{LAYER2, LAYER3, NET_HID, NET_IN, NET_SIZE, NET_UNIT, NODES, Net, OUT, bent, layer};

const ROUNDS: usize = 30;
/// Parts of the lesson that are hidden in turn.
const FOLDS: u32 = 4;
/// Times it is asked during one course.
const ASKED: usize = 10;
/// How far it might be trusted: not at all, or up to its word.
const TRUST: [f32; 5] = [0.0, 0.3, 0.55, 0.8, 1.0];
/// What it knows about harmonics and about noise is trusted apart.
type Marks = [[f64; TRUST.len()]; 2];
const BATCH: usize = 32;
const PACE: f32 = 0.006;
/// Beyond this, in units, a miss counts by its size and not by its square.
const FAR: f32 = 1.5;

fn fold(block: u32) -> u32 {
    (block.wrapping_mul(0x9E37_79B1) >> 16) % FOLDS
}

/// How noise and harmonics are weighed against each other.
fn stake(o: usize) -> f32 {
    if o < NODES { 1.0 } else { 0.5 }
}

/// A note is known by its beginning.
fn matters(r: &Row) -> f32 {
    1.0 + 5.0 * r.senses[NET_IN - 2]
}

/// Squares of what is missed, by trust, and how much was asked.
fn missed(rows: &[Row], left: &[[f32; OUT]], net: Option<&Net>, only: Option<u32>) -> (Marks, [f64; 2]) {
    let (mut sum, mut all) = (Marks::default(), [1e-9f64; 2]);
    for (r, l) in rows.iter().zip(left).filter(|(r, _)| only.is_none_or(|f| fold(r.block) == f)) {
        let y = net.map_or([0.0; OUT], |n| n.run(&r.senses));
        for o in 0..OUT {
            let what = usize::from(o >= NODES);
            let w = f64::from(r.weight[o] * matters(r));
            for (s, t) in sum[what].iter_mut().zip(TRUST) {
                *s += w * f64::from(l[o] - t * NET_UNIT * y[o]).powi(2);
            }
            all[what] += w;
        }
    }
    (sum, all)
}

/// Both together as a root of the mean square, in dB.
fn db(harm: f64, noise: f64, all: [f64; 2]) -> f32 {
    ((harm + noise) / (all[0] + all[1])).sqrt() as f32
}

/// What map and body miss.
pub fn miss(rows: &[Row], left: &[[f32; OUT]]) -> f32 {
    let (s, n) = missed(rows, left, None, None);
    db(s[0][0], s[1][0], n)
}

struct Adam {
    m: Vec<f32>,
    v: Vec<f32>,
    t: i32,
}

impl Adam {
    fn step(&mut self, w: &mut [f32], g: &[f32], pace: f32) {
        self.t += 1;
        let (a, b) = (1.0 - 0.9f32.powi(self.t), 1.0 - 0.999f32.powi(self.t));
        for (((w, g), m), v) in w.iter_mut().zip(g).zip(&mut self.m).zip(&mut self.v) {
            *m = 0.9 * *m + 0.1 * g;
            *v = 0.999 * *v + 0.001 * g * g;
            // It forgets a little all the time, so that nothing grows without need.
            *w -= pace * ((*m / a) / ((*v / b).sqrt() + 1e-6) + 0.004 * *w);
        }
    }
}

/// Returns the net, if it is of any use, and what is missed of the unseen
/// without and with it. `None` altogether: it was told to stop.
pub fn train(rows: &[Row], left: &[[f32; OUT]], mut on: impl FnMut(f32) -> bool) -> Option<(Option<Net>, f32, f32)> {
    let before = miss(rows, left);
    if rows.len() < 100 {
        return Some((None, before, before));
    }
    // A short lesson is repeated more often, a long one less.
    let rounds = ((ROUNDS * 5000) / rows.len()).clamp(ROUNDS * 2 / 3, 4 * ROUNDS);
    let step = rounds.div_ceil(ASKED);
    let mut sums = [Marks::default(); ASKED + 1];
    let mut all = [0.0; 2];
    let share = 1.0 / (FOLDS + 1) as f32;
    for f in 0..FOLDS {
        let mut at = 0;
        course(rows, left, Some(f), rounds, |round, net| {
            if (round + 1) % step == 0 && at < sums.len() {
                let (s, n) = missed(rows, left, Some(net), Some(f));
                sums[at].iter_mut().flatten().zip(s.iter().flatten()).for_each(|(a, b)| *a += b);
                if at == 0 {
                    all = [all[0] + n[0], all[1] + n[1]];
                }
                at += 1;
            }
            on(share * (f as f32 + (round + 1) as f32 / rounds as f32))
        })?;
    }
    // When was it at its best, and in what?
    let best_of = |s: &[f64; TRUST.len()]| (0..TRUST.len()).filter(|t| s[*t].is_finite()).min_by(|a, b| s[*a].total_cmp(&s[*b])).unwrap_or(0);
    let none = [sums[0][0][0], sums[0][1][0]];
    let (at, t, best) = sums[..rounds / step]
        .iter()
        .enumerate()
        .map(|(at, s)| {
            let t = [best_of(&s[0]), best_of(&s[1])];
            (at, t, s[0][t[0]] + s[1][t[1]])
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))?;
    let before = db(none[0], none[1], all);
    if best > 0.98 * (none[0] + none[1]) {
        return Some((None, before, before));
    }
    let end = (at + 1) * step;
    let mut last = None;
    course(rows, left, None, rounds, |round, net| {
        if round + 1 == end {
            last = Some(net.clone());
        }
        on(1.0 - share + share * (round + 1) as f32 / rounds as f32)
    })?;
    let mut net = last?;
    for col in net.0[LAYER3..].chunks_exact_mut(OUT) {
        col.iter_mut().enumerate().for_each(|(o, w)| *w *= TRUST[t[usize::from(o >= NODES)]]);
    }
    Some((Some(net), before, db(best, 0.0, all)))
}

/// One course, from nothing, without the moments of the fold `hide`. `on`
/// gets to see the net after every round.
fn course(rows: &[Row], left: &[[f32; OUT]], hide: Option<u32>, rounds: usize, mut on: impl FnMut(usize, &Net) -> bool) -> Option<()> {
    let mut order: Vec<u32> = (0..rows.len() as u32).filter(|i| hide.is_none_or(|f| fold(rows[*i as usize].block) != f)).collect();
    let mut dice = Rng::new(17);
    let mut net = Net::default();
    let spread = |n: usize| (1.0 / n as f32).sqrt();
    for (i, w) in net.0.iter_mut().enumerate() {
        *w = match i {
            i if i < NET_IN * NET_HID => 1.2 * dice.bell() * spread(NET_IN),
            i if i < LAYER2 => 0.5 * dice.bell(),
            i if i < LAYER2 + NET_HID * NET_HID => 1.4 * dice.bell() * spread(NET_HID),
            // The last layer begins with nothing to say.
            _ => 0.0,
        };
    }
    let mut adam = Adam { m: vec![0.0; NET_SIZE], v: vec![0.0; NET_SIZE], t: 0 };
    let mut g = vec![0.0f32; NET_SIZE];
    let batches = order.len().div_ceil(BATCH).max(1);
    for round in 0..rounds {
        for i in (1..order.len()).rev() {
            order.swap(i, (dice.bits() as usize) % (i + 1));
        }
        for (b, batch) in order.chunks(BATCH).enumerate() {
            g.fill(0.0);
            for i in batch {
                learn(&net, &rows[*i as usize], &left[*i as usize], &mut g);
            }
            let scale = 1.0 / batch.len() as f32;
            g.iter_mut().for_each(|g| *g *= scale);
            let u = (round * batches + b) as f32 / (rounds * batches) as f32;
            // In at once, out slowly.
            let pace = PACE * (20.0 * u).min(1.0) * (0.5 + 0.5 * (std::f32::consts::PI * u).cos()).max(0.02);
            adam.step(&mut net.0, &g, pace);
        }
        if !on(round, &net) {
            return None;
        }
    }
    Some(())
}

/// Adds to `g` which way every weight would have to go.
fn learn(net: &Net, r: &Row, left: &[f32; OUT], g: &mut [f32]) {
    let w = &net.0[..NET_SIZE];
    let slope = |x: f32| 1.0 / (1.0 + x.abs()).powi(2);
    let a0 = layer::<NET_IN, NET_HID>(w, &r.senses);
    let a = a0.map(bent);
    let b0 = layer::<NET_HID, NET_HID>(&w[LAYER2..], &a);
    let b = b0.map(bent);
    let y = layer::<NET_HID, OUT>(&w[LAYER3..], &b);
    let m = 0.4 * matters(r);
    let dy: [f32; OUT] = std::array::from_fn(|o| r.weight[o] * m * stake(o) * (y[o] - left[o] / NET_UNIT).clamp(-FAR, FAR));
    let back = |g: &mut [f32], x: &[f32], d: &[f32]| {
        let m = d.len();
        for (x, col) in x.iter().zip(g.chunks_exact_mut(m)) {
            col.iter_mut().zip(d).for_each(|(g, d)| *g += x * d);
        }
        g[x.len() * m..(x.len() + 1) * m].iter_mut().zip(d).for_each(|(g, d)| *g += d);
    };
    let through = |w: &[f32], d: &[f32], x: &[f32; NET_HID]| -> [f32; NET_HID] { std::array::from_fn(|i| slope(x[i]) * dot(&w[i * d.len()..(i + 1) * d.len()], d)) };
    back(&mut g[LAYER3..], &b, &dy);
    let db = through(&w[LAYER3..], &dy, &b0);
    back(&mut g[LAYER2..LAYER3], &a, &db);
    let da = through(&w[LAYER2..], &db, &a0);
    back(&mut g[..LAYER2], &r.senses, &da);
}
