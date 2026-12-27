//! The editor. In the middle a field: pitches from left to right, force from
//! bottom to top, and in every place the face of the sound there, a star with
//! one ray for each harmonic. What has not been heard is a dot. A flower
//! wanders over the field wherever the player is, and has the face of what is
//! being played at this moment.
//!
//! - [`paint`]: the colours, the lettering, the star;
//! - [`plan`]: where everything goes in a window of any size;
//! - [`stage`]: the field and the flower;
//! - [`teach`]: LEARN, and the way for files;
//! - [`knobs`]: the controls, each a picture of what it does;
//! - [`shelf`]: the line at the top, and the sounds behind it;
//! - [`ask`]: the system's own window for choosing a file;
//! - [`clock`]: when to paint, and when not to.

pub mod ask;
pub mod clock;
pub mod knobs;
pub mod paint;
pub mod plan;
pub mod shelf;
pub mod stage;
pub mod teach;

use crate::params::{TimbreParams, load_f32, take_f32};
use egui::{Align2, Color32, CornerRadius, Rect, Ui, vec2};
use paint::*;
use std::sync::{Arc, Mutex};
use truce_core::editor::{Editor, IntoEditor, PluginContext};
use truce_egui::{EditorUi, EguiEditor};

pub const WINDOW_W: u32 = 1080;
pub const WINDOW_H: u32 = 640;
pub const MIN_W: u32 = if cfg!(target_os = "ios") { 320 } else { 480 };
pub const MIN_H: u32 = if cfg!(target_os = "ios") { 320 } else { 380 };
pub const MAX_W: u32 = 2800;
pub const MAX_H: u32 = 1900;

pub type Ctx = PluginContext<TimbreParams>;

pub fn editor(params: Arc<TimbreParams>) -> Box<dyn Editor> {
    let mut v = egui::Visuals::light();
    v.panel_fill = DAY.page;
    v.window_fill = DAY.page;
    EguiEditor::with_ui(params.clone(), (WINDOW_W, WINDOW_H), Window::new(params)).with_visuals(v).resizable(true).min_size((MIN_W, MIN_H)).max_size((MAX_W, MAX_H)).into_editor()
}

/// The editor as the framework keeps it: from one opening of the window to
/// the next.
pub struct Window {
    params: Arc<TimbreParams>,
    clock: clock::Clock,
    open: bool,
}

impl Window {
    pub fn new(params: Arc<TimbreParams>) -> Self {
        Self { params, clock: clock::Clock::default(), open: false }
    }
}

impl EditorUi<TimbreParams> for Window {
    fn opened(&mut self, _: &Ctx) {
        // Another window: the clock of the last one is of no use to it.
        self.clock.stop();
        self.open = true;
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &Ctx) {
        let moves = timbre_ui(ui, ctx);
        // (Pictures are taken without a window.)
        if self.open {
            self.clock.painted(ui.ctx(), &self.params, moves);
        }
    }
}

/// What the editor remembers from one frame to the next.
#[derive(Default)]
pub struct Memo {
    /// Peaks as shown: input, sidechain, output.
    pub peak: [f32; 3],
    /// The flower, following the player with a little weight.
    pub flower: stage::Flower,
    /// Somebody is holding a file over the window.
    pub over: bool,
    pub ask: ask::Ask,
    pub shelf: shelf::Shelf,
    /// Until when it is proud of what it has just learned.
    pub proud: f64,
    learned: Option<u32>,
}

pub fn memo(ui: &Ui) -> Arc<Mutex<Memo>> {
    let id = egui::Id::new("timbre-memo");
    ui.ctx().data(|d| d.get_temp::<Arc<Mutex<Memo>>>(id)).unwrap_or_else(|| {
        let m: Arc<Mutex<Memo>> = Arc::default();
        ui.ctx().data_mut(|d| d.insert_temp(id, m.clone()));
        m
    })
}

/// Files that were let go over this window. (They come as letters that no
/// keyboard has: see vendor/baseview-truce/JARDIM.md.)
fn drops(ui: &Ui, ctx: &Ctx, memo: &mut Memo) {
    #[cfg(not(target_os = "ios"))]
    {
        use baseview::drops::{DROPPED, LEFT, OVER, take};
        let letters: Vec<String> = ui.input(|i| i.events.iter().filter_map(|e| if let egui::Event::Text(t) = e { Some(t.clone()) } else { None }).collect());
        for l in letters {
            match l.as_str() {
                OVER => memo.over = true,
                LEFT => memo.over = false,
                DROPPED => {
                    memo.over = false;
                    if let Some(f) = take().into_iter().next() {
                        ctx.params().pupil.read(f);
                    }
                }
                _ => {}
            }
        }
    }
    if let Some(f) = memo.ask.answer() {
        ctx.params().pupil.read(f);
    }
}

/// One frame. Returns whether anything in it moves by itself.
pub fn timbre_ui(ui: &mut Ui, ctx: &Ctx) -> bool {
    let win = ui.max_rect();
    let params = ctx.params();
    let t = if params.night.load() { &NIGHT } else { &DAY };
    let memo = memo(ui);
    let Ok(mut memo) = memo.lock() else { return false };
    drops(ui, ctx, &mut memo);
    for (m, p) in memo.peak.iter_mut().zip(&params.ui.peak) {
        *m = take_f32(p).max(*m * 0.86);
        if *m < 1e-3 {
            *m = 0.0;
        }
    }
    let learned = params.pupil.learned();
    let now = ui.input(|i| i.time);
    if memo.learned.is_some_and(|l| l != learned) {
        memo.proud = now + 5.0;
    }
    memo.learned = Some(learned);
    if params.pupil.stage().busy() || now > memo.proud {
        memo.proud = 0.0;
    }

    let plan = plan::plan(win);
    let k = Look { safe: win, s: plan.scale, t, letters: load_letters(ui.ctx()) };
    ui.painter().rect_filled(win, CornerRadius::ZERO, t.page);
    let flower = stage::stage(ui, k, plan.stage, ctx, &mut memo);
    teach::teach(ui, k, plan.teach, plan.lying, ctx, &mut memo);
    knobs::knobs(ui, k, &plan, ctx);
    shelf::header(ui, k, plan.head, ctx, &mut memo);
    shelf::browser(ui, k, Rect::from_min_max(plan.head.left_bottom(), win.max), ctx, &mut memo);
    if memo.over {
        ui.painter().rect_filled(win, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(t.live.r(), t.live.g(), t.live.b(), 236));
        text(ui.painter(), k, win.center() - vec2(0.0, 12.0 * k.s), Align2::CENTER_CENTER, "let go", k.bold(54.0), t.on_live, win.width());
        text(ui.painter(), k, win.center() + vec2(0.0, 32.0 * k.s), Align2::CENTER_CENTER, "and I will learn it", k.text(20.0), t.on_live, win.width());
    }
    flower || memo.proud > 0.0 || memo.peak.iter().any(|p| *p > 0.0) || load_f32(&params.ui.voiced) > 0.0 || params.pupil.stage().busy()
}

#[cfg(test)]
pub(crate) mod tests;
