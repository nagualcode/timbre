//! Two ways to teach it: let it listen, or give it a file.

use super::paint::*;
use super::{Ctx, Memo};
use crate::learn::teacher::Stage;
use crate::params::{SOURCES, TimbreParamsParamId as P, load_f32};
use egui::{Align2, Color32, CursorIcon, Painter, Pos2, Rect, Sense, Ui, pos2, vec2};
use std::f32::consts::{PI, TAU};

/// A ring, as far as it has come.
fn arc(pt: &Painter, c: Pos2, r: f32, w: f32, u: f32, col: Color32) {
    if u > 0.004 {
        line(pt, curve((64.0 * u) as usize + 2, |v| c + r * vec2((TAU * u * v - 0.5 * PI).cos(), (TAU * u * v - 0.5 * PI).sin())), w, col);
    }
}

/// What it has to say, in one or two lines.
pub struct Say {
    /// The note it plays.
    big: Option<String>,
    text: String,
    wrong: bool,
}

pub fn sentence(ctx: &Ctx, memo: &Memo) -> Say {
    let p = ctx.params();
    let side = p.source.value() == 1;
    if let Some(t) = p.pupil.trouble() {
        return Say { big: None, text: t, wrong: true };
    }
    let s = match p.pupil.stage() {
        Stage::Waiting if side && memo.peak[1] == 0.0 => "Nothing on the sidechain yet. Send me the track that I am to learn.",
        Stage::Waiting if !side && memo.peak[0] == 0.0 && memo.peak[1] > 0.02 => "All is quiet here, but not on the sidechain. Listen there?",
        Stage::Waiting => "I am listening. Play me the sound.",
        Stage::Listening if p.pupil.progress() < 0.55 => "Go on. Other notes, some soft, some loud.",
        Stage::Listening => "I nearly have it.",
        Stage::Reading => "I am reading the file.",
        Stage::Thinking => "Let me think.",
        Stage::Ready if memo.proud > 0.0 => "I have it. Now you.",
        Stage::Ready if load_f32(&p.ui.voiced) > 0.0 => {
            // What it makes of the player.
            let (oct, by) = (load_f32(&p.ui.oct), load_f32(&p.ui.shift));
            let moved = match by.round() as i32 {
                0 => String::new(),
                1 => "an octave above you".into(),
                -1 => "an octave below you".into(),
                n if n > 0 => format!("{n} octaves above you"),
                n => format!("{} octaves below you", -n),
            };
            return Say { big: Some(note(oct)), text: moved, wrong: false };
        }
        Stage::Ready => "Press, and play me a sound.",
    };
    Say { big: None, text: s.into(), wrong: false }
}

pub fn teach(ui: &mut Ui, k: Look, r: Rect, lying: bool, ctx: &Ctx, memo: &mut Memo) {
    let t = k.t;
    slab(ui.painter(), r, 18.0 * k.s, t.card);
    let pad = 12.0 * k.s;
    let inner = r.shrink(pad);
    let (disc_at, rad, words, foot) = if lying {
        let rad = (0.5 * inner.height()).min(0.16 * inner.width());
        let x = inner.left() + 2.0 * rad + pad;
        let split = lerp(x, inner.right(), 0.50).min(inner.right() - (178.0 * k.s).min(0.62 * (inner.right() - x)));
        (pos2(inner.left() + rad, inner.center().y), rad, Rect::from_min_max(pos2(x, inner.top()), pos2(split - 0.5 * pad, inner.bottom())), Rect::from_min_max(pos2(split + 0.5 * pad, inner.top()), inner.max))
    } else {
        let low = (92.0 * k.s).min(0.36 * inner.height());
        let say = (46.0 * k.s).min(0.18 * inner.height()).max(34.0);
        let top = inner.height() - low - say;
        let rad = (0.46 * top).min(0.42 * inner.width());
        let y = inner.top() + 0.5 * top;
        (pos2(inner.center().x, y), rad, Rect::from_min_max(pos2(inner.left(), inner.top() + top), pos2(inner.right(), inner.top() + top + say)), Rect::from_min_max(pos2(inner.left(), inner.bottom() - low), inner.max))
    };
    learn(ui, k, disc_at, rad, ctx, memo);

    let say = sentence(ctx, memo);
    let mut words = words;
    if let Some(n) = &say.big {
        let h = 30.0 * k.s;
        let up = if say.text.is_empty() { 0.5 * words.height() } else { (0.5 * words.height() - 9.0 * k.s).max(0.4 * h) };
        let (x, a) = if lying { (words.left(), Align2::LEFT_CENTER) } else { (words.center().x, Align2::CENTER_CENTER) };
        text(ui.painter(), k, pos2(x, words.top() + up), a, n, k.bold(27.0), t.ink, words.width());
        words.min.y += up + 0.45 * h;
    }
    let (say, wrong) = (say.text, say.wrong);
    if !say.is_empty() {
        let col = if wrong { t.alarm } else { t.ink };
        let mut size = 15.5;
        let g = loop {
            let mut job = egui::text::LayoutJob::simple(say.clone(), k.text(size), col, words.width());
            job.halign = if lying { egui::Align::Min } else { egui::Align::Center };
            let g = ui.painter().layout_job(job);
            if g.size().y <= words.height() + 2.0 || size < 11.0 {
                break g;
            }
            size -= 0.75;
        };
        let x = if lying { words.left() } else { words.center().x };
        ui.painter().galley(pos2(x, words.center().y - 0.5 * g.size().y), g, col);
    }
    file(ui, k, foot, ctx, memo);
}

fn learn(ui: &mut Ui, k: Look, c: Pos2, r: f32, ctx: &Ctx, memo: &Memo) {
    let t = k.t;
    let p = &ctx.params().pupil;
    let stage = p.stage();
    let resp = ui.interact(around(c, 2.0 * r, 2.0 * r), ui.id().with("learn"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    if resp.clicked() {
        match stage {
            Stage::Ready => p.listen(&name(ctx)),
            // Something is there already: make do with it.
            Stage::Listening => p.enough(),
            _ => p.cancel(),
        }
    }
    let pt = ui.painter();
    let w = (0.075 * r).max(3.0);
    let hot = resp.hovered();
    let down = resp.is_pointer_button_down_on();
    if stage == Stage::Ready {
        let r = r * if down { 0.95 } else { 1.0 };
        if memo.proud > 0.0 {
            // In the colours of what it has learned, for all to see.
            let m = p.now();
            disc(pt, c, r, ground(&m));
            star(pt, c - vec2(0.0, 0.20 * r), 0.58 * r, 0.22, &super::shelf::portrait(&m), CREAM);
            text(pt, k, c + vec2(0.0, 0.62 * r), Align2::CENTER_CENTER, "GOT IT", FontOf(0.24 * r).bold(k), CREAM, 1.5 * r);
            return;
        }
        disc(pt, c, r, if hot { mix(t.live, t.ink, 0.12) } else { t.live });
        text(pt, k, c, Align2::CENTER_CENTER, "LEARN", FontOf(0.42 * r).bold(k), t.on_live, 1.9 * r);
        return;
    }
    let ears = stage.ears();
    let col = if ears { t.live } else { t.main };
    ring(pt, c, r - 0.5 * w, w, mix(t.card, t.ink, 0.13));
    arc(pt, c, r - 0.5 * w, w, p.progress(), col);
    // How loud is what it hears? The disc breathes with it, and with nothing
    // else.
    let peak = memo.peak[usize::from(ctx.params().source.value() == 1)];
    let level = if ears { ((20.0 * peak.max(1e-4).log10() + 54.0) / 54.0).clamp(0.0, 1.0) } else { 0.62 };
    disc(pt, c, (r - 2.0 * w) * (0.30 + 0.66 * level), mix(t.card, col, if hot { 0.34 } else { 0.22 }));
    let heard = p.heard();
    let (big, small) = match stage {
        Stage::Listening => (format!("{heard:.0} s"), "that will do"),
        Stage::Waiting => ("…".into(), "never mind"),
        Stage::Reading => (format!("{:.0}%", 100.0 * p.progress()), "never mind"),
        _ => ("…".into(), "never mind"),
    };
    text(pt, k, c - vec2(0.0, 0.10 * r), Align2::CENTER_CENTER, &big, FontOf(0.44 * r).bold(k), t.ink, 1.6 * r);
    let small = if r < 38.0 { small.split(' ').next().map_or("", |w| if w == "that" { "enough" } else { "stop" }) } else { small };
    let f = fit(pt, small, FontOf((0.19 * r).max(12.0)).text(k), 1.6 * r);
    text(pt, k, c + vec2(0.0, 0.36 * r), Align2::CENTER_CENTER, small, f, t.ink, 2.0 * r);
}

/// Lettering whose size is given in points, not in units of the plan.
struct FontOf(f32);
impl FontOf {
    fn bold(&self, k: Look) -> egui::FontId {
        k.bold(self.0 / k.s)
    }
    fn text(&self, k: Look) -> egui::FontId {
        k.text(self.0 / k.s)
    }
}

/// What it calls a sound that nobody has named.
fn name(ctx: &Ctx) -> String {
    format!("Heard {}", ctx.params().pupil.learned() + 1)
}

fn file(ui: &mut Ui, k: Look, r: Rect, ctx: &Ctx, memo: &mut Memo) {
    let t = k.t;
    let gap = 7.0 * k.s;
    let h = ((r.height() - gap) * 0.5).min(44.0 * k.s);
    let y = r.center().y;
    // Where LEARN listens.
    let from = Rect::from_min_max(pos2(r.left(), y - 0.5 * gap - h), pos2(r.right(), y - 0.5 * gap));
    slab(ui.painter(), from, 0.5 * h, mix(t.card, t.ink, 0.08));
    let now = usize::from(ctx.params().source.value() == 1);
    for (i, word) in SOURCES.iter().enumerate() {
        let half = Rect::from_min_size(pos2(from.left() + 0.5 * i as f32 * from.width(), from.top()), vec2(0.5 * from.width(), h));
        let resp = ui.interact(half, ui.id().with(("from", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() {
            ctx.automate(P::Source, i as f64);
        }
        let pt = ui.painter();
        if i == now {
            slab(pt, half.shrink(2.5), 0.5 * h, t.page);
        }
        // A light, if there is something to hear.
        let lit = memo.peak[i] > 0.004;
        let mut word = word.to_lowercase();
        if width_of(pt, &word, FontOf(LEAST).text(k)) > half.width() - 25.0 {
            // As one says in a hurry.
            word = if i == 0 { "in" } else { "side" }.into();
        }
        let font = fit(pt, &word, if i == now { k.bold(14.5) } else { k.text(14.5) }, half.width() - 26.0);
        let w = text(pt, k, half.center() + vec2(5.0 * k.s, 0.0), Align2::CENTER_CENTER, &word, font, if i == now { t.ink } else { t.dim }, half.width() - 24.0);
        let c = pos2(w.left() - 8.0 * k.s, half.center().y);
        if lit {
            disc(pt, c, 3.2 * k.s, t.live);
        } else {
            ring(pt, c, 2.8 * k.s, 1.0, t.dim);
        }
    }
    // A file.
    let b = Rect::from_min_max(pos2(r.left(), y + 0.5 * gap), pos2(r.right(), y + 0.5 * gap + h));
    let resp = ui.interact(b, ui.id().with("file"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    if resp.clicked() {
        memo.ask.open(ui.ctx());
        ctx.params().pupil.say(None);
    }
    if let Some(why) = memo.ask.trouble() {
        ctx.params().pupil.say(Some(&why));
    }
    let pt = ui.painter();
    slab(pt, b, 0.5 * h, if resp.hovered() { mix(t.main, t.ink, 0.15) } else { t.main });
    let word = if b.width() > 190.0 * k.s && cfg!(not(target_os = "linux")) { "load a file, or drop one" } else { "load a file" };
    text(pt, k, b.center(), Align2::CENTER_CENTER, word, fit(pt, word, k.bold(15.0), b.width() - 16.0), t.page, b.width() - 12.0);
}
