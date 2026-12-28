//! Where everything goes. Nothing is drawn here, so all of it can be tested.

use egui::{Rect, pos2, vec2};

/// Controls, by group.
pub const GROUPS: [usize; 3] = [4, 6, 4];
pub const CELLS: usize = 14;

#[derive(Clone, Debug)]
pub struct Plan {
    pub head: Rect,
    pub stage: Rect,
    pub teach: Rect,
    /// The teaching side lies on its back: narrow windows.
    pub lying: bool,
    pub cells: Vec<Rect>,
    /// Lines between groups that stand side by side.
    pub gaps: Vec<[egui::Pos2; 2]>,
    /// Size of controls and lettering, 1 = as drawn.
    pub scale: f32,
}

pub const CELL_W: f32 = 66.0;
pub const CELL_H: f32 = 92.0;

/// Controls in rows of whole groups where that is possible.
fn rows(w: f32, cell: f32) -> Vec<Vec<usize>> {
    let fits = |n: usize, groups: usize| n as f32 * cell + groups.saturating_sub(1) as f32 * 0.3 * cell <= w;
    for split in [vec![vec![0, 1, 2]], vec![vec![0, 1], vec![2]], vec![vec![0], vec![1], vec![2]]] {
        // (Two rows of ten and four look poor: seven and seven is better.)
        if split.len() == 2 {
            if fits(7, 1) {
                return vec![vec![7], vec![7]];
            }
            continue;
        }
        if split.iter().all(|r| fits(r.iter().map(|g| GROUPS[*g]).sum(), r.len())) {
            return split.iter().map(|r| r.iter().map(|g| GROUPS[*g]).collect()).collect();
        }
    }
    vec![vec![5], vec![5], vec![4]]
}

pub fn plan(win: Rect) -> Plan {
    let (w, h) = (win.width(), win.height());
    let scale = (w / 1080.0).min(h / 640.0).clamp(0.72, 2.2);
    // In a narrow window everything may be larger than its width says.
    let scale = if w < h { (w / 620.0).min(h / 820.0).clamp(0.72, 2.2) } else { scale };
    let pad = (16.0 * scale).clamp(8.0, 32.0);
    let head_h = (52.0 * scale).clamp(38.0, 92.0);
    let head = Rect::from_min_size(win.min, vec2(w, head_h));

    // Controls at the bottom, as large as the height allows.
    let mut size = scale;
    let (lines, cell_h) = loop {
        let lines = rows(w - 2.0 * pad, CELL_W * size);
        let ch = CELL_H * size;
        if ch * lines.len() as f32 <= 0.44 * h || size <= 0.62 {
            let ch = ch.min(0.46 * h / lines.len() as f32);
            break (lines, ch);
        }
        size *= 0.96;
    };
    let desk_h = cell_h * lines.len() as f32;
    let desk = Rect::from_min_max(pos2(win.left() + pad, win.bottom() - desk_h - 0.5 * pad), pos2(win.right() - pad, win.bottom() - 0.5 * pad));
    let (mut cells, mut gaps) = (Vec::with_capacity(CELLS), Vec::new());
    for (i, line) in lines.iter().enumerate() {
        let y = desk.top() + i as f32 * cell_h;
        let n: usize = line.iter().sum();
        let between = if line.len() > 1 { 0.3 * CELL_W * size } else { 0.0 };
        // Spread over the width, but not without end.
        let cw = ((desk.width() - between * (line.len() - 1) as f32) / n as f32).min(1.55 * CELL_W * size);
        let all = cw * n as f32 + between * (line.len() - 1) as f32;
        let mut x = desk.center().x - 0.5 * all;
        for (g, n) in line.iter().enumerate() {
            if g > 0 {
                let m = x + 0.5 * between;
                gaps.push([pos2(m, y + 0.14 * cell_h), pos2(m, y + 0.86 * cell_h)]);
                x += between;
            }
            for _ in 0..*n {
                cells.push(Rect::from_min_size(pos2(x, y), vec2(cw, cell_h)));
                x += cw;
            }
        }
    }

    let middle = Rect::from_min_max(pos2(win.left() + pad, head.bottom()), pos2(win.right() - pad, desk.top() - 0.6 * pad));
    let lying = middle.width() < 1.35 * middle.height() || middle.width() < 560.0;
    let (teach, stage) = if lying {
        let th = (0.24 * middle.height()).clamp(64.0, 150.0 * scale.max(0.8));
        (Rect::from_min_max(pos2(middle.left(), middle.bottom() - th), middle.max), Rect::from_min_max(middle.min, pos2(middle.right(), middle.bottom() - th - 0.6 * pad)))
    } else {
        let tw = (0.25 * middle.width()).clamp(168.0, 340.0 * scale.max(1.0));
        (Rect::from_min_max(middle.min, pos2(middle.left() + tw, middle.bottom())), Rect::from_min_max(pos2(middle.left() + tw + pad, middle.top()), middle.max))
    };
    Plan { head, stage, teach, lying, cells, gaps, scale: size.max(0.72) }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub const SIZES: [(f32, f32); 18] = [
        (1080.0, 640.0),
        (480.0, 380.0),
        (600.0, 1000.0),
        (900.0, 900.0),
        (960.0, 560.0),
        (1400.0, 420.0),
        (820.0, 1180.0),
        (1180.0, 820.0),
        (393.0, 852.0),
        (852.0, 393.0),
        (375.0, 812.0),
        (812.0, 375.0),
        (375.0, 667.0),
        (667.0, 375.0),
        (480.0, 1180.0),
        (1000.0, 700.0),
        (1920.0, 1080.0),
        (2800.0, 1900.0),
    ];

    #[test]
    fn everything_has_a_place_of_its_own() {
        for (w, h) in SIZES {
            let win = Rect::from_min_size(egui::Pos2::ZERO, vec2(w, h));
            let p = plan(win);
            assert_eq!(p.cells.len(), CELLS, "{w} × {h}");
            let mut all = vec![p.head, p.stage, p.teach];
            all.extend(&p.cells);
            for (i, a) in all.iter().enumerate() {
                assert!(win.expand(0.5).contains_rect(*a), "{w} × {h}: {i} is outside: {a:?}");
                assert!(a.width() > 40.0 && a.height() > 36.0, "{w} × {h}: {i} is too small: {a:?}");
                for (j, b) in all.iter().enumerate().skip(i + 1) {
                    let o = a.intersect(*b);
                    assert!(o.width() < 0.5 || o.height() < 0.5, "{w} × {h}: {i} and {j} overlap by {o:?}");
                }
            }
            assert!(p.stage.area() > 0.12 * win.area(), "{w} × {h}: no room for the picture");
        }
    }
}
