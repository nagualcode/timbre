//! Paper, ink and a few flat colours; the lettering; and the plain shapes
//! that everything in the editor is made of.
//!
//! The big plane of the picture takes its colour from the sound itself: dark
//! sounds are blue, bright ones go by green and ochre to brick and plum, and
//! what has no notes is stone. So one knows a sound by its colour before one
//! has read its name. Red is for what is alive, or wants to be pressed.

use crate::model::{BANDS, Kind, Model, NODE_AT, NODES, OUT};
use egui::{Align2, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2, pos2, vec2};
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

/// Subsets of one open typeface in two weights
/// (assets/timbre-lettering-OFL.txt).
const TEXT: &[u8] = include_bytes!("../../assets/timbre-text.ttf");
const BOLD: &[u8] = include_bytes!("../../assets/timbre-bold.ttf");
const FACES: [(&str, &[u8]); 2] = [("timbre-text", TEXT), ("timbre-bold", BOLD)];

const fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

pub struct Theme {
    pub page: Color32,
    pub card: Color32,
    pub high: Color32,
    pub ink: Color32,
    /// Names of things, a step behind their values.
    pub dim: Color32,
    pub line: Color32,
    /// What a control is drawn with, and what it is drawn on.
    pub main: Color32,
    pub soft: Color32,
    pub live: Color32,
    pub on_live: Color32,
    /// Something went wrong, in words.
    pub alarm: Color32,
}

pub const DAY: Theme = Theme {
    page: rgb(0xF6F0E1),
    card: rgb(0xEAE2CF),
    high: rgb(0xDDD3BC),
    ink: rgb(0x1B1A18),
    dim: rgb(0x5B564C),
    line: rgb(0xC9BFA8),
    main: rgb(0x23408E),
    soft: rgb(0xD3D6DC),
    live: rgb(0xD2341F),
    on_live: rgb(0xFFF8EA),
    alarm: rgb(0xAE2413),
};

pub const NIGHT: Theme = Theme {
    page: rgb(0x16171B),
    card: rgb(0x222329),
    high: rgb(0x32343C),
    ink: rgb(0xF3ECDC),
    dim: rgb(0xB6AF9F),
    line: rgb(0x44464F),
    main: rgb(0x9DB2F5),
    soft: rgb(0x2C3247),
    live: rgb(0xFF5A45),
    on_live: rgb(0x240400),
    alarm: rgb(0xFF8573),
};

/// On every ground: cream.
pub const CREAM: Color32 = rgb(0xFFF6E3);
/// From the darkest sound to the brightest.
pub const GROUNDS: [Color32; 8] = [rgb(0x1D2A5C), rgb(0x23489B), rgb(0x12606C), rgb(0x1C6847), rgb(0x5F6418), rgb(0x8C5A0E), rgb(0xA03A20), rgb(0x7C2C57)];
/// Without notes.
pub const STONE: Color32 = rgb(0x4B4A47);

/// The colour of a sound: where the weight of its spectrum lies.
pub fn ground(m: &Model) -> Color32 {
    if m.kind == Kind::Colour {
        return STONE;
    }
    let mut y = [0.0; OUT];
    m.look(m.mid, 0.6, &[0.0; 3], 0.0, &mut y);
    let (mut sum, mut all) = (0.0, 1e-9);
    for (i, k) in NODE_AT.iter().enumerate() {
        let a = 10f32.powf(0.05 * (y[i] + m.body_at(m.mid + k.log2())));
        // Harmonics that stand for several count for several.
        let n = if i < 16 { 1.0 } else { 0.2 * k };
        sum += n * a * k.log2();
        all += n * a;
    }
    let x = ((sum / all - 0.25) / 2.75).clamp(0.0, 0.999);
    GROUNDS[(x * GROUNDS.len() as f32) as usize]
}

/// The strength of every harmonic between 0 and 1, the strongest being 1:
/// what a sound looks like.
pub fn face(m: &Model, oct: f32, y: &[f32; OUT]) -> [f32; NODES] {
    let mut f = [0.0f32; NODES];
    let mut top = -200.0f32;
    for (i, k) in NODE_AT.iter().enumerate() {
        // What nobody can hear is not drawn.
        f[i] = if oct + k.log2() > 14.2 { -200.0 } else { y[i] + m.body_at(oct + k.log2()) };
        top = top.max(f[i]);
    }
    f.map(|v| ((v - top + 54.0) / 54.0).clamp(0.0, 1.0))
}

/// The same for the noise, against the strongest harmonic.
pub fn hiss(m: &Model, oct: f32, y: &[f32; OUT]) -> [f32; BANDS] {
    let top = NODE_AT.iter().enumerate().map(|(i, k)| y[i] + m.body_at(oct + k.log2())).fold(-200.0, f32::max);
    std::array::from_fn(|i| ((y[NODES + i] + 26.0 - top + 48.0) / 48.0).clamp(0.0, 1.0))
}

/// Sizes and colours every drawing needs.
#[derive(Clone, Copy)]
pub struct Look {
    /// The whole window: lettering is kept inside it.
    pub safe: Rect,
    /// Size of the controls, 1 = as drawn.
    pub s: f32,
    pub t: &'static Theme,
    /// The lettering is loaded.
    pub letters: bool,
}

/// Nothing is written smaller than this.
pub const LEAST: f32 = 11.5;

impl Look {
    fn font(&self, face: usize, size: f32) -> FontId {
        let size = (size * self.s).max(LEAST);
        if self.letters { FontId::new(size, FontFamily::Name(FACES[face].0.into())) } else { FontId::proportional(0.9 * size) }
    }
    pub fn text(&self, size: f32) -> FontId {
        self.font(0, size)
    }
    pub fn bold(&self, size: f32) -> FontId {
        self.font(1, size)
    }
}

/// Loads the lettering once; it is there from the next pass on.
pub fn load_letters(ctx: &egui::Context) -> bool {
    let family = FontFamily::Name(FACES[0].0.into());
    if ctx.fonts(|f| f.definitions().families.contains_key(&family)) {
        return true;
    }
    let id = egui::Id::new("timbre-font");
    if !ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false) {
        let mut defs = ctx.fonts(|f| f.definitions().clone());
        for (name, data) in FACES {
            defs.font_data.insert(name.into(), Arc::new(egui::FontData::from_static(data)));
            // Whatever the subset lacks comes from the standard faces.
            let mut chain = vec![name.to_owned()];
            chain.extend(defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default());
            defs.families.insert(FontFamily::Name(name.into()), chain);
        }
        ctx.set_fonts(defs);
        ctx.data_mut(|d| d.insert_temp(id, true));
        // Lay this very frame out again with the face in place.
        ctx.request_discard("lettering");
    }
    false
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| lerp(f32::from(x), f32::from(y), t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Rectangle by its middle.
pub fn around(c: Pos2, w: f32, h: f32) -> Rect {
    Rect::from_center_size(c, vec2(w, h))
}

/// `u` across and `v` down a rectangle.
pub fn at(r: Rect, u: f32, v: f32) -> Pos2 {
    pos2(lerp(r.left(), r.right(), u), lerp(r.top(), r.bottom(), v))
}

// ---------------------------------------------------------------------------
// Lettering: always measured, always inside the window.
// ---------------------------------------------------------------------------

/// Text no wider than `room` (cut with an ellipsis), pushed inside the
/// window. Returns its rectangle.
pub fn text(pt: &Painter, k: Look, at: Pos2, align: Align2, s: &str, font: FontId, col: Color32, room: f32) -> Rect {
    let mut job = egui::text::LayoutJob::simple_singleline(s.to_owned(), font, col);
    job.wrap.max_width = room.max(8.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let g = pt.layout_job(job);
    #[cfg(test)]
    if g.elided {
        super::tests::cut_off(s);
    }
    let mut r = align.anchor_size(at, g.size());
    let safe = k.safe.shrink(2.0);
    r = r.translate(vec2((safe.left() - r.left()).max(0.0) + (safe.right() - r.right()).min(0.0), (safe.top() - r.top()).max(0.0) + (safe.bottom() - r.bottom()).min(0.0)));
    pt.galley(r.min, g, col);
    r
}

pub fn width_of(pt: &Painter, s: &str, font: FontId) -> f32 {
    pt.layout_no_wrap(s.to_owned(), font, Color32::WHITE).size().x
}

/// The same lettering, smaller if the words would not fit otherwise; what
/// does not fit then is cut.
pub fn fit(pt: &Painter, s: &str, font: FontId, room: f32) -> FontId {
    let w = width_of(pt, s, font.clone());
    if w <= room { font } else { FontId { size: (font.size * room / w).floor().max(LEAST - 0.5), ..font } }
}

// ---------------------------------------------------------------------------
// Shapes
// ---------------------------------------------------------------------------

pub fn disc(pt: &Painter, c: Pos2, r: f32, col: Color32) {
    pt.circle_filled(c, r, col);
}

/// A rectangle with corners as round as said, half its height at most.
pub fn slab(pt: &Painter, r: Rect, round: f32, col: Color32) {
    pt.rect_filled(r, CornerRadius::same(round.min(0.5 * r.height().min(r.width())).clamp(0.0, 255.0).round() as u8), col);
}



/// Anything without a dent.
pub fn poly(pt: &Painter, p: Vec<Pos2>, col: Color32) {
    pt.add(Shape::convex_polygon(p, col, Stroke::NONE));
}

/// `n` + 1 points of a curve given over 0..1.
pub fn curve(n: usize, f: impl Fn(f32) -> Pos2) -> Vec<Pos2> {
    (0..=n).map(|i| f(i as f32 / n as f32)).collect()
}

/// Part of a disc: from `from` over `span` radians, clockwise on the screen,
/// with the middle if it is a slice and without if it is half of it.
pub fn slice(pt: &Painter, c: Pos2, r: f32, from: f32, span: f32, col: Color32) {
    let mut p = curve(((r * span.abs() / 3.0) as usize).clamp(10, 48), |u| {
        let a = from + span * u;
        c + r * vec2(a.cos(), a.sin())
    });
    if span.abs() < PI - 0.01 {
        p.push(c);
    }
    poly(pt, p, col);
}




pub fn line(pt: &Painter, p: Vec<Pos2>, w: f32, col: Color32) {
    pt.add(Shape::line(p, Stroke::new(w, col)));
}

pub fn ring(pt: &Painter, c: Pos2, r: f32, w: f32, col: Color32) {
    pt.circle_stroke(c, r, Stroke::new(w, col));
}



pub fn chevron(pt: &Painter, c: Pos2, dir: f32, r: f32, w: f32, col: Color32) {
    line(pt, vec![c + vec2(-0.4 * dir * r, -0.8 * r), c + vec2(0.4 * dir * r, 0.0), c + vec2(-0.4 * dir * r, 0.8 * r)], w, col);
}

pub fn plus(pt: &Painter, c: Pos2, r: f32, w: f32, col: Color32) {
    line(pt, vec![c - vec2(r, 0.0), c + vec2(r, 0.0)], w, col);
    line(pt, vec![c - vec2(0.0, r), c + vec2(0.0, r)], w, col);
}

pub fn cross(pt: &Painter, c: Pos2, r: f32, w: f32, col: Color32) {
    line(pt, vec![c - vec2(r, r), c + vec2(r, r)], w, col);
    line(pt, vec![c + vec2(-r, r), c + vec2(r, -r)], w, col);
}

/// The sun, or a slice of the moon.
pub fn weather(pt: &Painter, c: Pos2, r: f32, night: bool, col: Color32, behind: Color32) {
    if night {
        disc(pt, c, 0.52 * r, col);
        for i in 0..8 {
            let a = TAU * i as f32 / 8.0;
            let d = vec2(a.cos(), a.sin());
            line(pt, vec![c + 0.74 * r * d, c + r * d], 0.16 * r, col);
        }
    } else {
        disc(pt, c, 0.85 * r, col);
        disc(pt, c + vec2(0.42, -0.30) * r, 0.70 * r, behind);
    }
}

/// How far two colours are apart to the eye: 1 the same, 21 black on white.
#[cfg(test)]
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let light = |c: Color32| {
        let l = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * l(c.r()) + 0.7152 * l(c.g()) + 0.0722 * l(c.b()) + 0.05
    };
    let (a, b) = (light(a), light(b));
    (a / b).max(b / a)
}

/// Half the width of a ray, in steps from one ray to the next.
const RAY: f32 = 0.37;

/// A star: every ray as long as it is told, clockwise from the top. `heart`
/// is the part of the radius that is always there.
pub fn star(pt: &Painter, c: Pos2, r: f32, heart: f32, rays: &[f32], col: Color32) {
    let n = rays.len() as f32;
    let dir = |x: f32| {
        let a = TAU * x / n - 0.5 * PI;
        vec2(a.cos(), a.sin())
    };
    for (i, v) in rays.iter().enumerate() {
        let i = i as f32;
        let len = r * (heart + (1.0 - heart) * v);
        if *v > 0.01 {
            // The end follows the circle.
            let mut p = curve(4, |u| c + len * dir(i + RAY * (2.0 * u - 1.0)));
            p.push(c + 0.5 * r * heart * dir(i + RAY));
            p.push(c + 0.5 * r * heart * dir(i - RAY));
            poly(pt, p, col);
        }
    }
    disc(pt, c, r * heart, col);
}

/// Hundreds of small stars go into one mesh.
pub fn small_star(m: &mut egui::Mesh, c: Pos2, r: f32, heart: f32, rays: &[f32], col: Color32) {
    let n = rays.len() as f32;
    let clear = Color32::from_rgba_premultiplied(0, 0, 0, 0);
    let dir = |x: f32| {
        let a = TAU * x / n - 0.5 * PI;
        Vec2::new(a.cos(), a.sin())
    };
    // The heart, with a soft edge.
    let first = m.vertices.len() as u32;
    m.colored_vertex(c, col);
    const EDGE: u32 = 14;
    for i in 0..EDGE {
        let a = TAU * i as f32 / EDGE as f32;
        let d = Vec2::new(a.cos(), a.sin());
        m.colored_vertex(c + r * heart * d, col);
        m.colored_vertex(c + (r * heart + 0.9) * d, clear);
    }
    for i in 0..EDGE {
        let (a, b) = (first + 1 + 2 * i, first + 1 + 2 * ((i + 1) % EDGE));
        m.add_triangle(first, a, b);
        m.add_triangle(a, a + 1, b);
        m.add_triangle(b, a + 1, b + 1);
    }
    for (i, v) in rays.iter().enumerate().filter(|(_, v)| **v > 0.02 && heart < 1.0) {
        let i = i as f32;
        let (near, far) = (0.8 * r * heart, r * (heart + (1.0 - heart) * v));
        let side = 0.45 * dir(i + 0.25 * n);
        let at = m.vertices.len() as u32;
        // Left edge, right edge, and a hair of nothing beyond either.
        for (x, s) in [(-RAY, -1.0), (RAY, 1.0)] {
            for d in [near, far] {
                m.colored_vertex(c + d * dir(i + x), col);
                m.colored_vertex(c + d * dir(i + x) + 2.0 * s * side, clear);
            }
        }
        // 0 near left, 2 far left, 4 near right, 6 far right; odd: beyond.
        for t in [[0, 2, 4], [2, 6, 4], [0, 1, 2], [1, 3, 2], [4, 6, 5], [5, 6, 7]] {
            m.add_triangle(at + t[0], at + t[1], at + t[2]);
        }
    }
}

/// Name of a note, and nothing about cents.
pub fn note(oct: f32) -> String {
    let n = (69.0 + 12.0 * (oct - 440f32.log2())).round() as i32;
    format!("{}{}", ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"][n.rem_euclid(12) as usize], n.div_euclid(12) - 1)
}
