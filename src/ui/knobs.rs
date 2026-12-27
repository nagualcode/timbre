//! The controls. Inside each ring is a picture of what it does, and the
//! picture changes with the value: with the numbers covered one still sees
//! where it stands.

use super::Ctx;
use super::paint::*;
use super::plan::{CELL_H, CELLS, Plan};
use crate::params::TimbreParamsParamId as P;
use egui::{Align2, Color32, CursorIcon, Id, Painter, Pos2, Rect, Sense, Ui, pos2, vec2};
use std::f32::consts::{PI, TAU};
use truce::prelude::*;
use truce_core::editor::PluginContextReadF32;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Form {
    Slide,
    /// Either way from the middle.
    Lean,
    /// So many positions; a click goes to the next.
    Steps(usize),
}

pub struct Knob {
    pub id: P,
    pub name: &'static str,
    pub form: Form,
}

/// In the order of the plan.
pub const KNOBS: [Knob; CELLS] = [
    Knob { id: P::Octave, name: "octave", form: Form::Steps(6) },
    Knob { id: P::Snap, name: "snap", form: Form::Slide },
    Knob { id: P::Force, name: "force", form: Form::Lean },
    Knob { id: P::Gate, name: "gate", form: Form::Slide },
    Knob { id: P::Tone, name: "tone", form: Form::Lean },
    Knob { id: P::Size, name: "size", form: Form::Lean },
    Knob { id: P::Air, name: "air", form: Form::Lean },
    Knob { id: P::Words, name: "words", form: Form::Slide },
    Knob { id: P::Life, name: "life", form: Form::Slide },
    Knob { id: P::Net, name: "net", form: Form::Steps(2) },
    Knob { id: P::Width, name: "width", form: Form::Slide },
    Knob { id: P::Mix, name: "mix", form: Form::Slide },
    Knob { id: P::Volume, name: "volume", form: Form::Slide },
    Knob { id: P::Pace, name: "latency", form: Form::Steps(2) },
];

/// What it is for, in a few words.
pub fn about(id: P) -> &'static str {
    match id {
        P::Octave => "octaves between you and the sound",
        P::Snap => "pulls you to the nearest note",
        P::Force => "how hard it is played, for your loudness",
        P::Gate => "what is softer is not a note",
        P::Tone => "darker, or brighter",
        P::Size => "the same thing, built smaller or larger",
        P::Air => "breath and bow, less or more",
        P::Words => "what your consonants leave behind",
        P::Life => "how much it trembles by itself",
        P::Net => "beginnings and swells, as the net has learned them",
        P::Width => "how wide the noise is",
        P::Mix => "you, and it",
        P::Volume => "how loud it leaves",
        P::Pace => "live: 11 ms. studio: 27 ms, with cleaner beginnings",
        _ => "",
    }
}

/// Where a double click puts it.
fn home(ctx: &Ctx, id: P) -> f64 {
    let raw = u32::from(id);
    ctx.params().param_infos().into_iter().find(|i| i.id == raw).map_or(0.0, |i| i.range.normalize(i.default_plain))
}

pub fn knobs(ui: &mut Ui, k: Look, plan: &Plan, ctx: &Ctx) {
    for g in &plan.gaps {
        line(ui.painter(), g.to_vec(), 1.5, k.t.line);
    }
    let mut told = None;
    for (knob, r) in KNOBS.iter().zip(&plan.cells) {
        if one(ui, k, *r, ctx, knob) {
            told = Some((about(knob.id), *r));
        }
    }
    // A word about the one under the pointer, over the edge of the picture.
    if let Some((s, r)) = told {
        let pt = ui.painter();
        let f = k.text(14.0);
        let w = width_of(pt, s, f.clone()) + 24.0 * k.s;
        let h = 25.0 * k.s;
        let x = r.center().x.clamp(k.safe.left() + 0.5 * w + 6.0, (k.safe.right() - 0.5 * w - 6.0).max(k.safe.left() + 0.5 * w + 6.0));
        let b = around(pos2(x, plan.cells[0].top() - 0.62 * h), w, h);
        slab(pt, b, 0.5 * h, k.t.ink);
        text(pt, k, b.center(), Align2::CENTER_CENTER, s, f, k.t.page, w);
    }
}

fn one(ui: &mut Ui, k: Look, r: Rect, ctx: &Ctx, knob: &Knob) -> bool {
    let t = k.t;
    let id = ui.id().with(("knob", knob.name));
    let resp = ui.interact(r, id, Sense::click_and_drag()).on_hover_cursor(CursorIcon::ResizeVertical);
    hand(ui, ctx, knob, id, &resp);
    let u = ctx.get_param(knob.id);
    let hot = resp.hovered() || resp.dragged();
    let s = (r.height() / CELL_H).min(1.25 * r.width() / super::plan::CELL_W);
    let pt = ui.painter();
    if hot {
        slab(pt, r.shrink2(vec2(2.0, 1.0)), 14.0 * s, t.card);
    }
    let c = pos2(r.center().x, r.top() + 31.0 * s);
    let rad = 24.0 * s;
    disc(pt, c, rad, t.soft);
    // The ring: how far, from the left over the top to the right.
    let (from, span) = (0.75 * PI, 1.5 * PI);
    let at = |v: f32, r: f32| c + r * vec2((from + span * v).cos(), (from + span * v).sin());
    let w = 3.0 * s;
    let bend = |pt: &Painter, a: f32, b: f32, col: Color32| line(pt, curve(((b - a).abs() * 40.0) as usize + 2, |v| at(lerp(a, b, v), rad + 1.0)), w, col);
    bend(pt, 0.0, 1.0, t.line);
    let zero = if knob.form == Form::Lean { 0.5 } else { 0.0 };
    if (u - zero).abs() > 0.004 {
        bend(pt, zero, u, t.main);
    }
    disc(pt, at(u, rad + 1.0), 4.2 * s, t.live);
    figure(pt, knob.id, c, 14.0 * s, u, t.main, t.soft);
    let k = Look { s, ..k };
    text(pt, k, pos2(r.center().x, r.top() + 66.0 * s), Align2::CENTER_CENTER, knob.name, fit(pt, knob.name, k.text(14.0), r.width() - 2.0), if hot { t.ink } else { t.dim }, r.width());
    let v = ctx.format_param(knob.id);
    text(pt, k, pos2(r.center().x, r.top() + 82.0 * s), Align2::CENTER_CENTER, &v, fit(pt, &v, k.bold(14.0), r.width() - 2.0), t.ink, r.width());
    resp.hovered() && !resp.dragged()
}

/// Dragging up and down, the wheel, a click for what has steps, and a double
/// click to go home.
fn hand(ui: &Ui, ctx: &Ctx, knob: &Knob, id: Id, resp: &egui::Response) {
    let p = knob.id;
    let round = |v: f32| match knob.form {
        Form::Steps(n) => (v * (n - 1) as f32).round() / (n - 1) as f32,
        _ => v,
    };
    if resp.drag_started() {
        ctx.begin_edit(p);
        ui.data_mut(|d| d.insert_temp(id, ctx.get_param(p)));
    }
    if resp.dragged() {
        let fine = if ui.input(|i| i.modifiers.shift) { 0.14 } else { 1.0 };
        let travel = match knob.form {
            Form::Steps(n) => 26.0 * n as f32,
            _ => 210.0,
        };
        let d = resp.drag_delta();
        let v: f32 = ui.data(|d| d.get_temp(id)).unwrap_or_else(|| ctx.get_param(p));
        let v = (v + fine * (d.x * 0.5 - d.y) / travel).clamp(0.0, 1.0);
        ui.data_mut(|d| d.insert_temp(id, v));
        ctx.set_param(p, f64::from(round(v)));
    }
    if resp.drag_stopped() {
        ctx.end_edit(p);
    }
    if resp.double_clicked() && !matches!(knob.form, Form::Steps(_)) {
        ctx.automate(p, home(ctx, p));
    } else if resp.clicked()
        && let Form::Steps(n) = knob.form
    {
        let i = (ctx.get_param(p) * (n - 1) as f32).round() as usize;
        ctx.automate(p, ((i + 1) % n) as f64 / (n - 1) as f64);
    }
    if resp.hovered() {
        let y = ui.input(|i| i.smooth_scroll_delta().y);
        if y != 0.0 {
            match knob.form {
                Form::Steps(n) => {
                    // A notch at a time, not a stream of them.
                    let key = id.with("wheel");
                    let sum = ui.data(|d| d.get_temp::<f32>(key)).unwrap_or(0.0) + y;
                    let go = sum.abs() > 24.0;
                    ui.data_mut(|d| d.insert_temp(key, if go { 0.0 } else { sum }));
                    if go {
                        let v = ctx.get_param(p) + sum.signum() / (n - 1) as f32;
                        ctx.automate(p, f64::from(round(v.clamp(0.0, 1.0))));
                    }
                }
                _ => ctx.automate(p, f64::from((ctx.get_param(p) + y / 900.0).clamp(0.0, 1.0))),
            }
        }
    }
}

/// What it does, at `u` from 0 to 1, in a circle of radius `r`.
fn figure(pt: &Painter, id: P, c: Pos2, r: f32, u: f32, col: Color32, bed: Color32) {
    let pale = mix(bed, col, 0.34);
    let w = (0.15 * r).max(1.4);
    match id {
        // Five steps; the one it stands on. All of them, if it may choose.
        P::Octave => {
            let i = (u * 5.0).round() as usize;
            for j in 0..5 {
                let y = c.y + (2.0 - j as f32) * 0.38 * r;
                let half = (0.34 + 0.12 * j as f32) * r;
                let on = i == 0 || i == j + 1;
                slab(pt, Rect::from_min_max(pos2(c.x - half, y - 0.11 * r), pos2(c.x + half, y + 0.11 * r)), r, if on { col } else { pale });
            }
        }
        // A slope that turns into stairs.
        P::Snap => {
            let p = curve(48, |x| {
                let s = (3.0 * x).floor().min(2.0);
                let edge = ((3.0 * x - s - 0.5) * lerp(1.0, 14.0, u) + 0.5).clamp(0.0, 1.0);
                let y = (s + edge) / 3.0;
                c + r * vec2(1.7 * x - 0.85, 0.75 - 1.5 * y)
            });
            line(pt, p, 1.5 * w, col);
        }
        P::Force => star(pt, c, r * (0.45 + 0.55 * u), 0.62 - 0.36 * u, &[1.0; 10], col),
        // Water up to here; what is below stays below.
        P::Gate => {
            disc(pt, c, 0.92 * r, pale);
            let h = (1.0 - 2.0 * u).clamp(-0.98, 0.98);
            let a = h.asin();
            let p = curve(28, |x| {
                let b = lerp(a, PI - a, x);
                c + 0.92 * r * vec2(b.cos(), b.sin())
            });
            if u > 0.01 {
                poly(pt, p, col);
            }
        }
        // More weight on the left, or on the right.
        P::Tone => {
            let (a, b) = (0.12 + 0.88 * (1.0 - u), 0.12 + 0.88 * u);
            poly(pt, vec![c + r * vec2(-0.85, 0.7 - 1.4 * a), c + r * vec2(0.85, 0.7 - 1.4 * b), c + r * vec2(0.85, 0.7), c + r * vec2(-0.85, 0.7)], col);
        }
        P::Size => {
            ring(pt, c, 0.95 * r, 0.6 * w, pale);
            disc(pt, c, (0.18 + 0.74 * u) * r, col);
        }
        P::Air => {
            for i in 0..9 {
                let at = c + 0.60 * r * vec2((i % 3) as f32 - 1.0, (i / 3) as f32 - 1.0);
                disc(pt, at, (0.06 + 0.24 * u) * r, col);
            }
        }
        // A mouth.
        P::Words => {
            let gap = 0.05 + 0.42 * u;
            for (turn, s) in [(PI, -1.0), (0.0, 1.0)] {
                slice(pt, c + vec2(0.0, s * gap * r), 0.62 * r, turn, PI, col);
            }
        }
        P::Life => line(pt, curve(40, |x| c + r * vec2(1.8 * x - 0.9, -0.72 * u * (TAU * 1.5 * x).sin())), 1.35 * w, col),
        // Threads between the knots, or none.
        P::Net => {
            let on = u > 0.5;
            let a = [-0.6, 0.0, 0.6].map(|y| c + r * vec2(-0.7, y));
            let b = [-0.35, 0.35].map(|y| c + r * vec2(0.7, 1.3 * y));
            if on {
                for p in a {
                    for q in b {
                        line(pt, vec![p, q], 0.6 * w, col);
                    }
                }
            }
            a.iter().chain(&b).for_each(|p| disc(pt, *p, 0.20 * r, if on { col } else { pale }));
        }
        P::Width => {
            let d = 0.52 * u * r;
            disc(pt, c - vec2(d, 0.0), 0.46 * r, col);
            if u > 0.01 {
                disc(pt, c + vec2(d, 0.0), 0.46 * r, mix(bed, col, 0.62));
            }
        }
        P::Mix => {
            disc(pt, c, 0.92 * r, pale);
            if u > 0.995 {
                disc(pt, c, 0.92 * r, col);
            } else if u > 0.005 {
                // In thirds, for a slice must not be more than half a disc.
                let span = TAU * u / 3.0;
                for i in 0..3 {
                    slice(pt, c, 0.92 * r, -0.5 * PI + i as f32 * span, span + 0.01, col);
                }
            }
        }
        P::Volume => {
            for i in 0..5 {
                let x = c.x + (i as f32 - 2.0) * 0.40 * r;
                let h = (0.35 + 0.29 * i as f32) * r;
                let on = u * 5.0 > i as f32 + 0.2;
                slab(pt, Rect::from_min_max(pos2(x - 0.14 * r, c.y + 0.75 * r - h), pos2(x + 0.14 * r, c.y + 0.75 * r)), 0.14 * r, if on { col } else { pale });
            }
        }
        // From the one to the other: next door, or some way off.
        P::Pace => {
            let d = if u > 0.5 { 0.72 } else { 0.30 } * r;
            line(pt, vec![c - vec2(d, 0.0), c + vec2(d, 0.0)], 0.7 * w, pale);
            disc(pt, c - vec2(d, 0.0), 0.26 * r, pale);
            disc(pt, c + vec2(d, 0.0), 0.26 * r, col);
        }
        _ => {}
    }
}
