//! From moments to a model. The map and the body explain the same decibels,
//! so they take turns: one says what it can, the other looks at the rest.
//! Where nothing was heard the map leans on its neighbours, and where it has
//! none, on what most instruments do: played harder, they get brighter.

use super::hear::{Frame, Lesson};
use super::solve::solve;
use super::train;
use crate::dsp::quick::{Rng, db_power};
use crate::model::*;
use std::f32::consts::TAU;

/// Moments used for one fit. More of them take longer and say the same.
const MOST: usize = 7000;
/// From soft to loud there are at least this many dB.
const SPAN: f32 = 18.0;

/// One moment, ready for the sums.
pub struct Row {
    pub oct: f32,
    pub force: f32,
    pub senses: [f32; NET_IN],
    /// What map and net together should say, and how much it matters.
    pub want: [f32; OUT],
    pub weight: [f32; OUT],
    pub block: u32,
    /// Four corners of the map.
    corners: [(usize, f32); 4],
    fair: f32,
    /// The map is about notes that are going on: 1 for those, less for
    /// beginnings and swells. (The net sees all of them alike.)
    calm: f32,
    /// How much a moment's noise is to be believed: a door that shuts is not
    /// part of the flute.
    odd: [f32; BANDS],
}

fn percentile(v: &mut [f32], p: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let i = ((v.len() - 1) as f32 * p).round() as usize;
    *v.select_nth_unstable_by(i, f32::total_cmp).1
}

/// How much a harmonic of this level is worth getting right.
fn worth(db: f32) -> f32 {
    ((db + 65.0) / 40.0).clamp(0.08, 1.0)
}

/// Learns from everything heard. `quick` leaves out the net. Calls `on` with
/// how far it is; gives up when that returns false.
pub fn fit(lesson: &Lesson, quick: bool, mut on: impl FnMut(f32) -> bool) -> Option<Model> {
    if !lesson.notes() {
        return colour(lesson);
    }
    let mut m = Model { kind: Kind::Notes, ..Model::default() };
    let mut dice = Rng::new(11);
    let frames: Vec<&Frame> = if lesson.frames.len() > MOST {
        let keep = MOST as f32 / lesson.frames.len() as f32;
        // Whole stretches of it, so that neighbours stay neighbours.
        let (mut block, mut take) = (u32::MAX, true);
        lesson
            .frames
            .iter()
            .filter(|f| {
                if f.block != block {
                    block = f.block;
                    take = dice.part() < keep;
                }
                take
            })
            .collect()
    } else {
        lesson.frames.iter().collect()
    };
    let mut octs: Vec<f32> = frames.iter().map(|f| f.oct).collect();
    let mut louds: Vec<f32> = frames.iter().map(|f| f.loud).collect();
    let (a, b) = (percentile(&mut octs, 0.01), percentile(&mut octs, 0.99));
    m.mid = percentile(&mut octs, 0.5);
    let pad = (0.5 - 0.5 * (b - a)).max(0.04);
    (m.low, m.high) = (a - pad, b + pad);
    let (a, b) = (percentile(&mut louds, 0.05), percentile(&mut louds, 0.97));
    let short = (SPAN - (b - a)).max(0.0);
    // One loudness only? Then it is somewhat above the middle.
    (m.soft, m.hard) = (a - 0.6 * short, b + 0.4 * short);
    m.usual = m.force_of(percentile(&mut louds, 0.72)).clamp(0.4, 0.95);

    let near = between();
    let mut count = vec![0.0f32; PITCHES * FORCES];
    let mut rows: Vec<Row> = frames
        .iter()
        .map(|f| {
            let force = m.force_of(f.loud);
            let c = corners(m.column(f.oct), force * (FORCES - 1) as f32);
            c.iter().for_each(|(i, w)| count[*i] += w);
            Row { oct: f.oct, force, senses: m.senses(f.oct, force, &f.gesture), want: [0.0; OUT], weight: [0.0; OUT], block: f.block, corners: c, fair: 0.0, calm: (1.0 - 0.9 * f.gesture[1]) * (1.0 - 0.7 * f.gesture[0].abs()), odd: [1.0; BANDS] }
        })
        .collect();
    // What was heard for a minute must not shout down what was heard once.
    for r in &mut rows {
        let n: f32 = r.corners.iter().map(|(i, w)| w * count[*i]).sum();
        r.fair = 1.0 / (1.0 + n / 25.0);
    }
    m.cover = std::array::from_fn(|i| (count[i] / 20.0).min(1.0));

    // Noise needs no turns.
    for (r, f) in rows.iter_mut().zip(&frames) {
        r.want[NODES..].copy_from_slice(&f.noise);
        for (w, n) in r.weight[NODES..].iter_mut().zip(&f.noise) {
            *w = ((f.sure - 0.65) / 0.3).clamp(0.05, 1.0) * if *n > -140.0 { 1.0 } else { 0.0 };
        }
    }
    const TURNS: usize = 5;
    for turn in 0..TURNS {
        for (r, f) in rows.iter_mut().zip(&frames) {
            let (mut sum, mut all) = ([0.0f32; NODES], [0.0f32; NODES]);
            for (k, db) in f.harm.iter().enumerate() {
                let y = db - m.body_at(f.oct + ((k + 1) as f32).log2());
                let b = near[k];
                let w = worth(*db) * ((f.sure - 0.65) / 0.3).clamp(0.05, 1.0);
                for (i, u) in [(usize::from(b.node), 1.0 - b.part), (usize::from(b.node) + 1, b.part)] {
                    sum[i] += w * u * y;
                    all[i] += w * u;
                }
            }
            for i in 0..NODES {
                r.want[i] = if all[i] > 1e-3 { sum[i] / all[i] } else { 0.0 };
                r.weight[i] = all[i].min(1.0);
            }
        }
        draw(&mut m, &rows);
        let mut said = [0.0; OUT];
        for r in &mut rows {
            m.look_map(r.oct, r.force, &mut said);
            for (i, odd) in r.odd.iter_mut().enumerate() {
                let d = r.want[NODES + i] - said[NODES + i];
                *odd = 1.0 / (1.0 + (d / if d > 0.0 { 4.0 } else { 8.0 }).powi(2));
            }
        }
        if turn + 1 < TURNS {
            carve(&mut m, &rows, &frames, &near);
        }
        if !on(if quick { 1.0 } else { 0.35 } * (turn + 1) as f32 / TURNS as f32) {
            return None;
        }
    }

    // What is left, the net may explain.
    let mut said = [0.0; OUT];
    let left: Vec<[f32; OUT]> = rows
        .iter()
        .map(|r| {
            m.look_map(r.oct, r.force, &mut said);
            std::array::from_fn(|i| r.want[i] - said[i])
        })
        .collect();
    if quick {
        m.miss_map = train::miss(&rows, &left);
        m.miss_net = m.miss_map;
    } else {
        let (net, before, after) = train::train(&rows, &left, |p| on(0.35 + 0.6 * p))?;
        m.miss_map = before;
        m.miss_net = after;
        m.net = net;
    }
    m.life = life(&m, &rows, &left);
    m.phase = phase(&frames);
    m.breath = lesson.breath().unwrap_or_else(|| {
        let mut b = [0.0; BANDS];
        m.look_map(m.mid, 0.6, &mut said);
        b.copy_from_slice(&said[NODES..]);
        level(&mut b);
        b
    });
    m.heard = lesson.voiced();
    on(1.0).then_some(m)
}

/// By how many dB a model that has not seen these moments is wrong about
/// them. `None` if there are too few to say.
pub fn surprise(m: &Model, frames: &[Frame]) -> Option<f32> {
    let near = between();
    let (mut sum, mut all, mut n) = (0.0f64, 1e-9f64, 0);
    let mut said = [0.0; OUT];
    for f in frames.iter().filter(|f| f.sure > 0.8 && f.gesture[1] < 0.3) {
        m.look_map(f.oct, m.force_of(f.loud), &mut said);
        for (k, db) in f.harm.iter().enumerate().take(24) {
            let b = near[k];
            let (i, u) = (usize::from(b.node), b.part);
            let y = said[i] + (said[i + 1] - said[i]) * u + m.body_at(f.oct + ((k + 1) as f32).log2());
            let w = f64::from(worth(*db));
            sum += w * f64::from(db - y).powi(2);
            all += w;
        }
        n += 1;
    }
    (n >= 40).then(|| (sum / all).sqrt() as f32)
}

/// The map: a sheet pinned to what was heard, stiff in between.
fn draw(m: &mut Model, rows: &[Row]) {
    const N: usize = PITCHES * FORCES;
    let step = (m.high - m.low) / (PITCHES - 1) as f32;
    // Stiffer when the columns are closer together.
    let across = f64::from((0.25 / step).clamp(0.5, 4.0)) * 0.8;
    let along = 0.25;
    for o in 0..OUT {
        let (mut a, mut b) = (vec![0.0f64; N * N], vec![0.0f64; N]);
        for r in rows {
            let w = f64::from(r.weight[o] * r.fair * r.calm * if o < NODES { 1.0 } else { r.odd[o - NODES] });
            if w <= 0.0 {
                continue;
            }
            for (i, u) in r.corners {
                let wu = w * f64::from(u);
                b[i] += wu * f64::from(r.want[o]);
                for (j, v) in r.corners {
                    a[i * N + j] += wu * f64::from(v);
                }
            }
        }
        // What force does if nobody says otherwise, in dB from step to step.
        let habit = f64::from(if o < NODES { (3.0 * NODE_AT[o].log2()).min(13.0) } else { -5.0 } / (FORCES - 1) as f32);
        let mut tie = |i: usize, j: usize, w: f64, d: f64| {
            a[i * N + i] += w;
            a[j * N + j] += w;
            a[i * N + j] -= w;
            a[j * N + i] -= w;
            b[i] -= w * d;
            b[j] += w * d;
        };
        for p in 0..PITCHES {
            for f in 0..FORCES {
                let i = p * FORCES + f;
                if p + 1 < PITCHES {
                    tie(i, i + FORCES, across, 0.0);
                }
                if f + 1 < FORCES {
                    tie(i, i + 1, along, habit);
                }
            }
        }
        for i in 0..N {
            // Silent, if nothing is known at all.
            a[i * N + i] += 1e-4;
            b[i] -= 1e-4 * 80.0;
        }
        solve(&mut a, &mut b, N);
        for (i, v) in b.iter().enumerate() {
            m.map[i * OUT + o] = *v as f32;
        }
    }
}

/// The body: what the map leaves over, by frequency.
fn carve(m: &mut Model, rows: &[Row], frames: &[&Frame], near: &[Between; HARMS]) {
    let (mut a, mut b) = (vec![0.0f64; BODY * BODY], vec![0.0f64; BODY]);
    let mut said = [0.0; OUT];
    for (r, f) in rows.iter().zip(frames) {
        m.look_map(r.oct, r.force, &mut said);
        for (k, db) in f.harm.iter().enumerate() {
            let n = near[k];
            let (i, u) = (usize::from(n.node), n.part);
            let y = db - (said[i] + (said[i + 1] - said[i]) * u);
            let x = ((f.oct + ((k + 1) as f32).log2() - BODY_FROM) * BODY_STEPS).clamp(0.0, BODY as f32 - 1.01);
            let (j, v) = (x as usize, f64::from(x.fract()));
            // High harmonics are many; together they count like a few.
            let w = f64::from(r.fair * worth(*db) * (6.0 / (k + 6) as f32));
            for (p, q) in [(j, 1.0 - v), (j + 1, v)] {
                b[p] += w * q * f64::from(y);
                a[p * BODY + p] += w * q * q;
            }
            a[j * BODY + j + 1] += w * v * (1.0 - v);
            a[(j + 1) * BODY + j] += w * v * (1.0 - v);
        }
    }
    // It bends, but not sharply, and would rather be flat.
    for i in 1..BODY - 1 {
        for (p, x) in [(i - 1, 1.0), (i, -2.0), (i + 1, 1.0)] {
            for (q, y) in [(i - 1, 1.0), (i, -2.0), (i + 1, 1.0)] {
                a[p * BODY + q] += 3.0 * x * y;
            }
        }
    }
    for i in 0..BODY {
        a[i * BODY + i] += 0.35;
    }
    solve(&mut a, &mut b, BODY);
    m.body.iter_mut().zip(&b).for_each(|(o, v)| *o = v.clamp(-40.0, 30.0) as f32);
}

/// How much every harmonic wanders on its own: what is left once the slow
/// part is taken away, which is only the model being wrong.
fn life(m: &Model, rows: &[Row], left: &[[f32; OUT]]) -> [f32; NODES] {
    const HALF: usize = 12;
    let rest: Vec<[f32; NODES]> = rows
        .iter()
        .zip(left)
        .map(|(r, l)| {
            let y = m.net.as_ref().map(|n| n.run(&r.senses));
            std::array::from_fn(|i| l[i] - y.map_or(0.0, |y| NET_UNIT * y[i]))
        })
        .collect();
    let (mut sum, mut n) = ([0.0f32; NODES], [1e-6f32; NODES]);
    for t in (HALF..rows.len().saturating_sub(HALF)).step_by(3) {
        let r = &rows[t];
        // Not at the beginning of a note, and only within one.
        if r.senses[NET_IN - 1] > 0.5 || rows[t - HALF].block / 64 != rows[t + HALF].block / 64 {
            continue;
        }
        for i in 0..NODES {
            if r.weight[i] < 0.3 {
                continue;
            }
            let mean = rest[t - HALF..=t + HALF].iter().map(|x| x[i]).sum::<f32>() / (2 * HALF + 1) as f32;
            let d = (rest[t][i] - mean).clamp(-8.0, 8.0);
            sum[i] += d * d;
            n[i] += 1.0;
        }
    }
    std::array::from_fn(|i| if n[i] > 20.0 { (sum[i] / n[i]).sqrt().min(2.2) } else { 0.6 })
}

/// Where harmonics usually are when the first one starts.
fn phase(frames: &[&Frame]) -> [f32; PHASES] {
    let mut dice = Rng::new(5);
    std::array::from_fn(|k| {
        let (mut c, mut s, mut n) = (0.0f32, 0.0f32, 0.0f32);
        for f in frames {
            if f.phase[k].is_finite() {
                c += (TAU * f.phase[k]).cos();
                s += (TAU * f.phase[k]).sin();
                n += 1.0;
            }
        }
        // No agreement: anywhere, but always the same anywhere.
        if n > 5.0 && c.hypot(s) / n > 0.15 { (s.atan2(c) / TAU).rem_euclid(1.0) } else { dice.part() }
    })
}

/// Densities in dB, moved so that together they are as loud as the moment.
fn level(b: &mut [f32; BANDS]) {
    let p = super::hear::noise_power(&b.map(|d| 10f32.powf(0.1 * d)), &crate::dsp::loud::Curve::default());
    let by = db_power(p);
    b.iter_mut().for_each(|b| *b -= by);
}

/// 0 = hiss, 1 = tones.
fn tones(l: &Lesson) -> f32 {
    l.colours.iter().map(|c| c.tonal).sum::<f32>() / l.colours.len().max(1) as f32
}

/// No notes to be followed. Then the outline of the spectrum is all there is
/// to learn, and how it changes when it gets loud.
fn colour(l: &Lesson) -> Option<Model> {
    if l.colours.is_empty() {
        return None;
    }
    let mut m = Model { kind: Kind::Colour, low: 6.8, high: 9.8, mid: 8.3, ..Model::default() };
    let mut louds: Vec<f32> = l.colours.iter().map(|c| c.loud).collect();
    let (a, b) = (percentile(&mut louds, 0.05), percentile(&mut louds, 0.97));
    let short = (SPAN - (b - a)).max(0.0);
    (m.soft, m.hard) = (a - 0.6 * short, b + 0.4 * short);
    // By force, and over all of it.
    let (mut by, mut n) = (vec![[0.0f64; BODY]; FORCES], [0.0f64; FORCES]);
    for c in &l.colours {
        let x = (m.force_of(c.loud) * (FORCES - 1) as f32).clamp(0.0, (FORCES - 1) as f32);
        for (f, by) in by.iter_mut().enumerate() {
            let w = f64::from((1.0 - (x - f as f32).abs() / 1.5).max(0.0));
            n[f] += w;
            by.iter_mut().zip(c.outline.iter()).for_each(|(b, o)| *b += w * 10f64.powf(0.1 * f64::from(*o)));
        }
    }
    let all: Vec<f64> = (0..BODY).map(|i| by.iter().map(|b| b[i]).sum::<f64>() / n.iter().sum::<f64>().max(1e-9)).collect();
    let db = |v: f64| (10.0 * v.max(1e-16).log10()) as f32;
    let outline = |f: usize, i: usize| if n[f] > 1.0 { db((by[f][i] + 2.0 * all[i]) / (n[f] + 2.0)) } else { db(all[i]) };
    m.body = (0..BODY).map(|i| db(all[i])).collect();
    // A recording that is all hiss gives hiss; one that is all tones, tones.
    let tonal = tones(l);
    let (tone, hiss) = (10.0 * (0.08 + 0.9 * tonal).log10(), 10.0 * (1.02 - 0.97 * tonal).log10());
    let step = |oct: f32| (((oct - BODY_FROM) * BODY_STEPS).round().max(0.0) as usize).min(BODY - 1);
    for p in 0..PITCHES {
        let oct = m.low + (m.high - m.low) * p as f32 / (PITCHES - 1) as f32;
        for f in 0..FORCES {
            let cell = &mut m.map[(p * FORCES + f) * OUT..][..OUT];
            for (v, k) in cell.iter_mut().zip(NODE_AT) {
                let i = step(oct + k.log2());
                // Harmonics stand further apart than hertz: each has more to carry.
                *v = outline(f, i) - m.body[i] + 3.01 * oct + tone;
            }
            for (v, hz) in cell[NODES..].iter_mut().zip(BAND_AT) {
                *v = outline(f, step(hz.log2())) + hiss;
            }
        }
    }
    let mut b: [f32; BANDS] = std::array::from_fn(|i| db(all[step(BAND_AT[i].log2())]));
    level(&mut b);
    m.breath = b;
    let mut dice = Rng::new(5);
    m.phase = std::array::from_fn(|_| dice.part());
    m.life = [1.2; NODES];
    m.cover = [0.0; PITCHES * FORCES];
    m.heard = l.sounding;
    Some(m)
}
