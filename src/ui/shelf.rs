//! The line at the top, and the sounds behind it: those it knows from the
//! start, and the player's own.

use super::paint::*;
use super::{Ctx, Memo};
use crate::dsp::gesture::GESTURE;
use crate::library;
use crate::model::{Model, OUT};
use egui::{Align2, Color32, CornerRadius, CursorIcon, Pos2, Rect, Sense, Ui, pos2, vec2};
use std::sync::Arc;

#[derive(Default)]
pub struct Shelf {
    pub open: bool,
    yours: Vec<Arc<Model>>,
    /// The name that is being written.
    naming: Option<String>,
    fresh: bool,
}

impl Shelf {
    fn look(&mut self) {
        // (Tests must not depend on what somebody has at home.)
        if cfg!(not(test)) {
            self.yours = library::folder().map(|f| library::yours(&f)).unwrap_or_default();
        }
    }

    fn all(&self) -> Vec<Arc<Model>> {
        library::factory().iter().chain(&self.yours).cloned().collect()
    }

    fn walk(&mut self, ctx: &Ctx, by: isize) {
        self.look();
        let all = self.all();
        let now = ctx.params().pupil.now();
        let n = all.len() as isize;
        if n > 0 {
            let i = all.iter().position(|m| m.name == now.name).map_or(if by > 0 { 0 } else { n - 1 }, |i| (i as isize + by).rem_euclid(n));
            put(ctx, &all[i as usize]);
        }
    }

    fn keep(&mut self, ctx: &Ctx) {
        let name = self.naming.take().unwrap_or_default().trim().to_owned();
        let p = &ctx.params().pupil;
        if !name.is_empty() {
            p.rename(&name);
        }
        match library::folder().ok_or_else(|| std::io::Error::other("no home")).and_then(|f| library::save(&f, &p.now())) {
            Ok(_) => self.look(),
            Err(e) => p.say(Some(&format!("It could not be kept: {e}"))),
        }
    }
}

fn put(ctx: &Ctx, m: &Arc<Model>) {
    let p = &ctx.params().pupil;
    p.cancel();
    p.say(None);
    p.put(m.clone());
}

/// The face of a sound in its middle, played firmly.
pub fn portrait(m: &Model) -> [f32; 14] {
    let mut y = [0.0; OUT];
    m.look(m.mid, 0.7, &[0.0; GESTURE], 0.0, &mut y);
    let f = face(m, m.mid, &y);
    std::array::from_fn(|i| f[i])
}

/// A round button without a word on it.
fn button(ui: &Ui, k: Look, c: Pos2, r: f32, key: &str) -> (bool, Color32, Color32) {
    let resp = ui.interact(around(c, 2.0 * r, 2.0 * r).expand(2.0), ui.id().with(key), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    let hot = resp.hovered();
    let bed = if hot { k.t.high } else { k.t.page };
    if hot {
        disc(ui.painter(), c, r, bed);
    }
    (resp.clicked(), if hot { k.t.ink } else { k.t.dim }, bed)
}

pub fn header(ui: &mut Ui, k: Look, r: Rect, ctx: &Ctx, memo: &mut Memo) {
    let t = k.t;
    let k = Look { s: (r.height() / 52.0).clamp(0.9, 1.7), ..k };
    let now = ctx.params().pupil.now();
    let cy = r.center().y;
    let h = r.height();
    let edge = 16.0 * k.s;
    let br = (0.31 * h).clamp(14.0, 28.0);

    let mut right = r.right() - edge;
    let night = ctx.params().night.load();
    let c = pos2(right - br, cy);
    let (clicked, col, bed) = button(ui, k, c, br, "night");
    weather(ui.painter(), c, 0.52 * br, night, col, bed);
    if clicked {
        ctx.params().night.store(!night);
    }
    right = c.x - br - 2.0;
    // Down into a tray.
    let c = pos2(right - br, cy);
    let (clicked, col, _) = button(ui, k, c, br, "keep");
    let (u, w) = (0.30 * br, 0.12 * br);
    let pt = ui.painter();
    line(pt, vec![c + vec2(0.0, -1.7 * u), c + vec2(0.0, 0.5 * u)], w, col);
    line(pt, vec![c + vec2(-0.9 * u, -0.35 * u), c + vec2(0.0, 0.55 * u), c + vec2(0.9 * u, -0.35 * u)], w, col);
    line(pt, vec![c + vec2(-1.7 * u, 0.5 * u), c + vec2(-1.7 * u, 1.5 * u), c + vec2(1.7 * u, 1.5 * u), c + vec2(1.7 * u, 0.5 * u)], w, col);
    let shelf = &mut memo.shelf;
    if clicked {
        shelf.naming = Some(now.name.clone());
        shelf.fresh = true;
        shelf.open = false;
    }
    right = c.x - br - 6.0;

    // The name of the thing, behind the face of the sound in it.
    let mut left = r.left() + edge;
    if right - left > 290.0 {
        let sr = 0.36 * h;
        disc(ui.painter(), pos2(left + sr, cy), sr, ground(&now));
        star(ui.painter(), pos2(left + sr, cy), 0.86 * sr, 0.2, &portrait(&now), CREAM);
        left += 2.0 * sr + 8.0 * k.s;
        if right - left > 330.0 {
            left = text(ui.painter(), k, pos2(left, cy - 1.0), Align2::LEFT_CENTER, "TonBau", k.bold(27.0), t.ink, 200.0).right();
        }
        left += 12.0;
    }

    let side = 2.0 * br;
    let w = (right - left).min(330.0 * k.s + 2.0 * side);
    let x0 = (r.center().x - 0.5 * w).clamp(left, (right - w).max(left));
    for (key, x, by) in [("prev", x0, -1), ("next", x0 + w - side, 1)] {
        let c = pos2(x + 0.5 * side, cy);
        let (clicked, col, _) = button(ui, k, c, 0.94 * br, key);
        chevron(ui.painter(), c, by as f32, 0.40 * br, 0.14 * br, col);
        if clicked {
            shelf.walk(ctx, by);
        }
    }
    let ph = (0.66 * h).clamp(27.0, 58.0);
    let pill = Rect::from_min_max(pos2(x0 + side + 3.0, cy - 0.5 * ph), pos2(x0 + w - side - 3.0, cy + 0.5 * ph));
    if let Some(name) = shelf.naming.as_mut() {
        slab(ui.painter(), pill, ph, t.high);
        let kw = width_of(ui.painter(), "keep", k.bold(15.0)) + 26.0;
        let b = Rect::from_min_max(pos2(pill.right() - kw - 3.0, pill.top() + 3.0), pill.max - vec2(3.0, 3.0));
        let edit = egui::TextEdit::singleline(name).char_limit(40).font(k.bold(16.0)).text_color(t.ink).frame(egui::Frame::NONE).hint_text("name");
        let resp = ui.put(Rect::from_min_max(pill.min + vec2(0.45 * ph, 0.18 * ph), pos2(b.left() - 4.0, pill.bottom())), edit);
        if std::mem::take(&mut shelf.fresh) {
            resp.request_focus();
        }
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
        let kr = ui.interact(b, ui.id().with("keep-it"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        slab(ui.painter(), b, ph, if kr.hovered() { mix(t.main, t.ink, 0.2) } else { t.main });
        text(ui.painter(), k, b.center(), Align2::CENTER_CENTER, "keep", k.bold(15.0), t.page, kw);
        if kr.clicked() || enter {
            shelf.keep(ctx);
        } else if esc {
            shelf.naming = None;
        }
        return;
    }
    let resp = ui.interact(pill.expand2(vec2(0.0, 4.0)), ui.id().with("sounds"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    if resp.clicked() {
        shelf.open = !shelf.open;
        if shelf.open {
            shelf.look();
        }
    }
    let pt = ui.painter();
    slab(pt, pill, ph, if resp.hovered() || shelf.open { t.high } else { t.card });
    let name = if now.name.is_empty() { "nameless" } else { &now.name };
    let room = pill.width() - 1.5 * ph;
    text(pt, k, pill.center(), Align2::CENTER_CENTER, name, fit(pt, name, k.bold(17.0), room), t.ink, room);
    let c = pos2(pill.right() - 0.48 * ph, cy + 1.0);
    line(pt, vec![c + vec2(-5.0, -2.5), c + vec2(0.0, 2.5), c + vec2(5.0, -2.5)], 2.0, t.ink);
}

/// The shelves, over everything below the header while they are open.
pub fn browser(ui: &mut Ui, k: Look, below: Rect, ctx: &Ctx, memo: &mut Memo) {
    let shelf = &mut memo.shelf;
    if !shelf.open {
        return;
    }
    let t = k.t;
    // What is added later wins the click: first the veil, then the sheet.
    let veil = ui.interact(below, ui.id().with("veil"), Sense::click_and_drag());
    let mut close = veil.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
    ui.painter().rect_filled(below, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(t.page.r(), t.page.g(), t.page.b(), 200));
    let all = shelf.all();
    let own = library::factory().len();
    let s = k.s.clamp(0.85, 1.5);
    let k = Look { s, ..k };
    let (cw, ch) = (112.0 * s, 98.0 * s);
    let pad = 14.0 * s;
    let cols = (((below.width() - 2.0 * pad - 20.0) / cw).floor() as usize).clamp(2, 7);
    let lines = |n: usize| n.div_ceil(cols) as f32;
    let head = 30.0 * s;
    let mine = all.len() - own;
    let tall = head + ch * lines(own) + if mine > 0 { head + ch * lines(mine) } else { 0.0 };
    let size = vec2(cols as f32 * cw + 2.0 * pad, (tall + 2.0 * pad).min(below.height() - 12.0));
    let card = Rect::from_min_size(pos2(below.center().x - 0.5 * size.x, below.top() + 2.0), size);
    ui.interact(card, ui.id().with("shelf"), Sense::click_and_drag());
    slab(ui.painter(), card, 22.0 * s, t.card);
    let area = card.shrink(pad);
    let now = ctx.params().pupil.now();
    let mut chosen = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
        ui.set_clip_rect(area.expand2(vec2(6.0, 2.0)));
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let (space, _) = ui.allocate_exact_size(vec2(area.width(), tall), Sense::hover());
            let kk = Look { safe: space.expand(4000.0), ..k };
            let mut y = space.top();
            for (title, from, n) in [("it knows these", 0, own), ("yours", own, mine)] {
                if n == 0 {
                    continue;
                }
                text(ui.painter(), kk, pos2(space.left() + 8.0 * s, y + 0.45 * head), Align2::LEFT_CENTER, title, k.text(15.0), t.dim, 300.0);
                y += head;
                for (i, m) in all[from..from + n].iter().enumerate() {
                    let b = Rect::from_min_size(pos2(space.left() + (i % cols) as f32 * cw, y + (i / cols) as f32 * ch), vec2(cw, ch)).shrink(3.0 * s);
                    let resp = ui.interact(b, ui.id().with(("sound", from + i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                    let on = m.name == now.name;
                    let pt = ui.painter();
                    slab(
                        pt,
                        b,
                        14.0 * s,
                        if on {
                            t.page
                        } else if resp.hovered() {
                            t.high
                        } else {
                            t.card
                        },
                    );
                    let (c, r) = (pos2(b.center().x, b.top() + 35.0 * s), 28.0 * s);
                    disc(pt, c, r, ground(m));
                    star(pt, c, 0.86 * r, 0.2, &portrait(m), CREAM);
                    text(pt, kk, pos2(b.center().x, b.bottom() - 14.0 * s), Align2::CENTER_CENTER, &m.name, fit(pt, &m.name, if on { k.bold(14.0) } else { k.text(14.0) }, b.width() - 8.0), t.ink, b.width() - 6.0);
                    if resp.clicked() {
                        chosen = Some(m.clone());
                    }
                }
                y += ch * lines(n);
            }
        });
    });
    if tall > area.height() + 1.0 {
        // There is more below.
        let c = pos2(card.center().x, card.bottom() - 8.0 * s);
        line(ui.painter(), vec![c + vec2(-6.0, -3.0), c + vec2(0.0, 3.0), c + vec2(6.0, -3.0)], 2.0, t.dim);
    }
    if let Some(m) = chosen {
        put(ctx, &m);
        close = true;
    }
    if close {
        shelf.open = false;
    }
}
