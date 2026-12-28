//! The field, and the flower on it.

use super::paint::*;
use super::{Ctx, Memo};
use crate::dsp::gesture::GESTURE;
use crate::model::{BANDS, FORCES, Kind, Model, NODES, OUT, PITCHES};
use crate::params::load_f32;
use egui::{Align2, Color32, Pos2, Rect, Shape, Ui, pos2, vec2};
use std::f32::consts::{PI, TAU};

/// Rays of the small faces: more would be a blur.
const SMALL: usize = 14;

#[derive(Clone)]
pub struct Flower {
    at: Pos2,
    size: f32,
    rays: [f32; NODES],
    hiss: [f32; BANDS],
}

impl Default for Flower {
    fn default() -> Self {
        Self { at: pos2(0.5, 0.5), size: 0.0, rays: [0.0; NODES], hiss: [0.0; BANDS] }
    }
}

/// Returns whether the flower is still moving.
pub fn stage(ui: &mut Ui, k: Look, r: Rect, ctx: &Ctx, memo: &mut Memo) -> bool {
    let p = ctx.params();
    let busy = p.pupil.stage().busy();
    // While it learns, the picture is of what it knows so far.
    let sketch = if busy { p.pupil.sketch() } else { None };
    let empty = busy && sketch.is_none();
    let m = sketch.unwrap_or_else(|| p.pupil.now());
    let bed = if empty { STONE } else { ground(&m) };
    let round = 18.0 * k.s;
    let pt = ui.painter().with_clip_rect(r);
    slab(&pt, r, round, bed);

    let foot = 26.0 * k.s;
    let side = 14.0 * k.s;
    let field = Rect::from_min_max(pos2(r.left() + side, r.top() + 12.0 * k.s), pos2(r.right() - side, r.bottom() - foot));
    let step = vec2(field.width() / PITCHES as f32, field.height() / FORCES as f32);
    let place = |col: f32, row: f32| pos2(field.left() + (col + 0.5) * step.x, field.bottom() - (row + 0.5) * step.y);
    let size = 0.56 * step.min_elem().max(0.72 * step.max_elem().min(1.6 * step.min_elem()));

    let mut mesh = egui::Mesh::default();
    let mut y = [0.0; OUT];
    let weak = mix(bed, CREAM, 0.30);
    for c in 0..PITCHES {
        for f in 0..FORCES {
            let at = place(c as f32, f as f32);
            let cover = if empty {
                0.0
            } else if m.kind == Kind::Colour {
                0.7
            } else {
                m.cover[c * FORCES + f]
            };
            if cover < 0.02 {
                small_star(&mut mesh, at, 1.6 * k.s, 1.0, &[1.0; 6], weak);
                continue;
            }
            let oct = m.low + (m.high - m.low) * c as f32 / (PITCHES - 1) as f32;
            m.look(oct, f as f32 / (FORCES - 1) as f32, &[0.0; GESTURE], 0.0, &mut y);
            let face = face(&m, oct, &y);
            let big = 0.55 + 0.45 * f as f32 / (FORCES - 1) as f32;
            small_star(&mut mesh, at, size * big * (0.55 + 0.45 * cover.sqrt()), 0.16, &face[..SMALL], mix(bed, CREAM, 0.34 + 0.42 * cover));
        }
    }
    pt.add(Shape::mesh(mesh));

    axes(&pt, k, r, field, &m, empty, bed);
    let moves = flower(&pt, k, field, ctx, &m, memo, busy, bed);
    corners(ui.painter(), r, round, k.t.page);
    moves
}

fn axes(pt: &egui::Painter, k: Look, r: Rect, field: Rect, m: &Model, empty: bool, bed: Color32) {
    let faint = mix(bed, CREAM, 0.78);
    let y = r.bottom() - 13.0 * k.s;
    if empty {
        text(pt, k, pos2(r.center().x, y), Align2::CENTER_CENTER, "nothing heard yet", k.text(14.0), faint, r.width() - 20.0);
        return;
    }
    if m.kind == Kind::Colour {
        text(pt, k, pos2(r.center().x, y), Align2::CENTER_CENTER, "a colour, not a note: it goes with any pitch", k.text(14.0), faint, r.width() - 20.0);
        return;
    }
    let n = if r.width() > 420.0 * k.s { 5 } else { 3 };
    for i in 0..n {
        let u = i as f32 / (n - 1) as f32;
        let oct = m.low + (m.high - m.low) * u;
        let half = 0.5 * field.width() / PITCHES as f32;
        text(pt, k, pos2(lerp(field.left() + half, field.right() - half, u), y), Align2::CENTER_CENTER, &note(oct), k.text(14.0), faint, 60.0 * k.s);
    }
}

fn flower(pt: &egui::Painter, k: Look, field: Rect, ctx: &Ctx, m: &Model, memo: &mut Memo, busy: bool, bed: Color32) -> bool {
    let u = &ctx.params().ui;
    let voiced = if busy { 0.0 } else { load_f32(&u.voiced) };
    let fl = &mut memo.flower;
    let was = fl.size;
    fl.size += (voiced - fl.size) * if voiced > fl.size { 0.65 } else { 0.22 };
    if fl.size < 0.01 {
        fl.size = 0.0;
        return was > 0.0;
    }
    if voiced > 0.0 {
        let oct = load_f32(&u.oct);
        let y: [f32; OUT] = std::array::from_fn(|i| load_f32(&u.sound[i]));
        let to = pos2(((m.column(oct) + 0.5) / PITCHES as f32).clamp(0.02, 0.98), (1.0 - load_f32(&u.force)).clamp(0.06, 0.94));
        let by = if was == 0.0 { 1.0 } else { 0.45 };
        fl.at += (to - fl.at) * by;
        fl.rays.iter_mut().zip(face(m, oct, &y)).for_each(|(a, b)| *a += (b - *a) * by.max(0.6));
        fl.hiss.iter_mut().zip(hiss(m, oct, &y)).for_each(|(a, b)| *a += (b - *a) * by.max(0.6));
    }
    let r = 0.25 * field.height().min(0.75 * field.width()) * (0.35 + 0.65 * fl.size);
    let keep = field.shrink(1.04 * r);
    let c = pos2(lerp(field.left(), field.right(), fl.at.x), lerp(field.top(), field.bottom(), fl.at.y));
    let c = if keep.is_positive() { keep.clamp(c) } else { field.center() };
    // It has a plate of its own, so that nothing shows between the rays.
    disc(pt, c, 1.13 * r, mix(bed, Color32::BLACK, 0.30));
    // Noise is what is not on any ray: a ring of dots around them.
    for (i, h) in fl.hiss.iter().enumerate() {
        if *h > 0.03 {
            let a = TAU * i as f32 / BANDS as f32 - 0.5 * PI;
            disc(pt, c + 1.055 * r * vec2(a.cos(), a.sin()), (0.045 * r * h).max(0.6), mix(bed, CREAM, 0.85));
        }
    }
    star(pt, c, r, 0.24, &fl.rays, CREAM);
    disc(pt, c, 0.15 * r, DAY.live);
    let _ = k;
    true
}

/// What is left of a rectangle's corners when they are rounded, in the colour
/// of whatever is round it: for pictures that go up to the edge.
fn corners(pt: &egui::Painter, r: Rect, round: f32, col: Color32) {
    let round = round.min(0.5 * r.width().min(r.height()));
    let mut m = egui::Mesh::default();
    for (i, c) in [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].into_iter().enumerate() {
        let (sx, sy) = ([1.0, -1.0, -1.0, 1.0][i], [1.0, 1.0, -1.0, -1.0][i]);
        let o = c + round * vec2(sx, sy);
        let first = m.vertices.len() as u32;
        m.colored_vertex(c - 0.8 * vec2(sx, sy), col);
        for j in 0..=12 {
            let a = 0.5 * PI * j as f32 / 12.0;
            m.colored_vertex(o - (round + 0.3) * vec2(sx * a.cos(), sy * a.sin()), col);
            if j > 0 {
                m.add_triangle(first, first + j, first + j + 1);
            }
        }
    }
    pt.add(Shape::mesh(m));
}
