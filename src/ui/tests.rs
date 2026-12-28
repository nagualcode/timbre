//! The editor as a hand meets it, and pictures of it.

use super::*;
use crate::learn::teacher::Stage;
use crate::params::store_f32;
use egui::{Pos2, pos2};
use truce::prelude::*;

/// An editor context that writes into `params`, as a host would.
pub fn live(params: &Arc<TonBauParams>) -> Ctx {
    let (a, b, c, d) = (params.clone(), params.clone(), params.clone(), params.clone());
    PluginContext::from_closures(
        truce_core::editor::ClosureBridge {
            begin_edit: Box::new(|_| {}),
            set_param: Box::new(move |id, v| a.set_normalized(id, v)),
            end_edit: Box::new(|_| {}),
            request_resize: Box::new(|_, _| false),
            get_param: Box::new(move |id| b.get_normalized(id).unwrap_or(0.5)),
            get_param_plain: Box::new(move |id| c.get_plain(id).unwrap_or(0.0)),
            format_param: Box::new(move |id| d.format_value(id, d.get_plain(id).unwrap_or(0.0)).unwrap_or_default()),
            get_meter: Box::new(|_| 0.0),
            get_state: Box::new(Vec::new),
            set_state: Box::new(|_| {}),
            transport: Box::new(|| None),
        },
        params.clone() as Arc<dyn Params>,
    )
    .with_params(params.clone())
}

thread_local! {
    static CUT: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A word that had no room.
pub fn cut_off(s: &str) {
    CUT.with_borrow_mut(|c| c.push(s.into()));
}

/// One editor, one hand.
struct Hand {
    params: Arc<TonBauParams>,
    ctx: Ctx,
    egui: egui::Context,
    size: (f32, f32),
    time: f64,
}

impl Hand {
    fn new(size: (f32, f32)) -> Self {
        let params = Arc::new(TonBauParams::new());
        let ctx = live(&params);
        let mut h = Self { params, ctx, egui: egui::Context::default(), size, time: 0.0 };
        h.frame(vec![]);
        h.frame(vec![]);
        h
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        self.time += 0.03;
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(self.size.0, self.size.1));
        let input = egui::RawInput { screen_rect: Some(screen), events, focused: true, time: Some(self.time), ..Default::default() };
        let ctx = &self.ctx;
        let _ = self.egui.run_ui(input, |ui| {
            tonbau_ui(ui, ctx);
        });
    }

    fn click(&mut self, at: Pos2) {
        let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        self.frame(vec![egui::Event::PointerMoved(at)]);
        self.frame(vec![press(true)]);
        self.frame(vec![press(false)]);
        self.frame(vec![]);
        // Far enough from the next one not to be a double click.
        self.time += 1.0;
    }

    fn drag(&mut self, at: Pos2, by: egui::Vec2) {
        let press = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        self.frame(vec![egui::Event::PointerMoved(at)]);
        self.frame(vec![press(at, true)]);
        for i in 1..=5 {
            self.frame(vec![egui::Event::PointerMoved(at + by * (i as f32 / 5.0))]);
        }
        self.frame(vec![press(at + by, false)]);
        self.time += 1.0;
    }

    fn plan(&self) -> plan::Plan {
        plan::plan(Rect::from_min_size(Pos2::ZERO, vec2(self.size.0, self.size.1)))
    }
}

#[test]
fn every_control_answers() {
    for size in plan::tests::SIZES {
        let mut h = Hand::new(size);
        let plan = h.plan();
        for (knob, r) in knobs::KNOBS.iter().zip(&plan.cells) {
            let id: u32 = knob.id.into();
            let before = h.params.get_normalized(id).unwrap();
            // Down, if there is room for it, and up again further.
            h.drag(r.center(), vec2(0.0, if before > 0.5 { 60.0 } else { -60.0 }));
            let after = h.params.get_normalized(id).unwrap();
            assert!((after - before).abs() > 0.1, "{size:?}: {} stays at {before}", knob.name);
            if let knobs::Form::Steps(n) = knob.form {
                h.click(r.center());
                let next = h.params.get_normalized(id).unwrap();
                let want = (after * (n - 1) as f64).round() as usize + 1;
                assert_eq!((next * (n - 1) as f64).round() as usize, want % n, "{}", knob.name);
            }
        }
    }
}

#[test]
fn a_press_and_it_listens_another_and_it_does_not() {
    for size in plan::tests::SIZES {
        let mut h = Hand::new(size);
        let plan = h.plan();
        let at = if plan.lying { pos2(plan.teach.left() + 0.42 * plan.teach.height(), plan.teach.center().y) } else { pos2(plan.teach.center().x, plan.teach.top() + 0.28 * plan.teach.height()) };
        h.click(at);
        assert!(h.params.pupil.stage().ears(), "{size:?}");
        h.click(at);
        assert_eq!(h.params.pupil.stage(), Stage::Ready, "{size:?}");
    }
}

/// It says so when it has learned something.
#[test]
fn it_is_proud_for_a_while() {
    let mut h = Hand::new((1080.0, 640.0));
    let proud = |h: &Hand| h.egui.data(|d| d.get_temp::<Arc<Mutex<Memo>>>(egui::Id::new("tonbau-memo"))).unwrap().lock().unwrap().proud > 0.0;
    h.params.pupil.listen("x");
    let fs = 48_000.0;
    h.params.pupil.rate(fs);
    for c in crate::learn::teacher::tests::reed(fs, 3.0).chunks(4096) {
        h.params.pupil.hear(c.iter().copied());
        std::thread::sleep(std::time::Duration::from_millis(4));
    }
    h.params.pupil.enough();
    while h.params.pupil.stage().busy() {
        std::thread::sleep(std::time::Duration::from_millis(5));
        h.frame(vec![]);
    }
    h.frame(vec![]);
    assert!(proud(&h));
    h.time += 6.0;
    h.frame(vec![]);
    assert!(!proud(&h));
}

#[test]
fn sounds_can_be_chosen_and_walked_through() {
    let mut h = Hand::new((1080.0, 640.0));
    let names: Vec<String> = crate::library::factory().iter().map(|m| m.name.clone()).collect();
    assert_eq!(h.params.pupil.now().name, names[0]);
    let head = h.plan().head;
    // The arrow to the right of the name, and the name itself.
    h.click(head.center() + vec2(182.0, 0.0));
    assert_eq!(h.params.pupil.now().name, names[1]);
    h.click(head.center());
    h.frame(vec![]);
    h.click(pos2(540.0 - 3.0 * 112.0 * 1.0, 52.0 + 2.0 + 14.0 + 30.0 + 40.0));
    assert_eq!(h.params.pupil.now().name, names[0], "the first on the shelf");
    assert!(h.params.pupil.fetch().is_some(), "the audio thread was told");
}

#[test]
fn every_word_is_written_out() {
    for size in plan::tests::SIZES {
        let mut h = Hand::new(size);
        CUT.with_borrow_mut(Vec::clear);
        for (i, u) in [0.0, 0.5, 1.0].into_iter().enumerate() {
            for knob in &knobs::KNOBS {
                h.params.set_normalized(knob.id.into(), u);
            }
            h.params.pupil.put(crate::library::factory()[i * 5].clone());
            h.frame(vec![]);
        }
        // Everything that it may say.
        h.params.pupil.listen("x");
        h.frame(vec![]);
        h.params.pupil.cancel();
        h.params.pupil.read("/not/there.wav".into());
        while h.params.pupil.stage().busy() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        h.frame(vec![]);
        let cut = CUT.with_borrow(|c| c.clone());
        assert!(cut.is_empty(), "{size:?}: {cut:?}");
    }
}

/// Files are let go over the window.
#[test]
fn a_drop_is_read() {
    let mut h = Hand::new((1080.0, 640.0));
    h.frame(vec![egui::Event::Text(baseview::drops::OVER.into())]);
    assert!(h.egui.data(|d| d.get_temp::<Arc<Mutex<Memo>>>(egui::Id::new("tonbau-memo"))).unwrap().lock().unwrap().over);
    h.frame(vec![egui::Event::Text(baseview::drops::LEFT.into())]);
    // Nothing waits there: nothing happens.
    h.frame(vec![egui::Event::Text(baseview::drops::DROPPED.into())]);
    assert_eq!(h.params.pupil.stage(), Stage::Ready);
}

#[test]
fn lettering_can_be_read() {
    for t in [&DAY, &NIGHT] {
        for (what, a, b, least) in [
            ("ink on page", t.ink, t.page, 7.0),
            ("ink on card", t.ink, t.card, 7.0),
            ("ink on high", t.ink, t.high, 7.0),
            ("dim on page", t.dim, t.page, 4.5),
            ("dim on card", t.dim, t.card, 4.5),
            ("page on main", t.page, t.main, 4.5),
            ("on live", t.on_live, t.live, 4.5),
            ("alarm on card", t.alarm, t.card, 4.5),
            ("page on ink", t.page, t.ink, 7.0),
            ("figures", t.main, t.soft, 4.5),
        ] {
            let c = contrast(a, b);
            assert!(c >= least, "{what}: {c:.1}");
        }
    }
    for g in GROUNDS.iter().chain([&STONE]) {
        assert!(contrast(mix(*g, CREAM, 0.78), *g) >= 3.5 && contrast(CREAM, *g) >= 4.5, "{g:?}: {:.1} {:.1}", contrast(mix(*g, CREAM, 0.78), *g), contrast(CREAM, *g));
    }
}

/// Lets `params` look as if somebody were singing.
fn sing(params: &TonBauParams, oct: f32, force: f32) {
    let m = params.pupil.now();
    let mut y = [0.0; crate::model::OUT];
    m.look(oct, force, &[0.0; 3], 1.0, &mut y);
    let u = &params.ui;
    for (a, v) in [(&u.oct, oct), (&u.voiced, 1.0), (&u.force, force), (&u.loud, -18.0), (&u.peak[0], 0.4), (&u.peak[1], 0.4)] {
        store_f32(a, v);
    }
    u.sound.iter().zip(y).for_each(|(a, v)| store_f32(a, v));
}

fn picture(params: &Arc<TonBauParams>, (w, h): (u32, u32), path: &str) {
    let mut e = editor(params.clone());
    e.set_size(w, h);
    let (px, pw, ph) = e.screenshot(params.clone()).expect("a graphics card, or something that passes for one");
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let f = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
    let mut p = png::Encoder::new(f, pw, ph);
    p.set_color(png::ColorType::Rgba);
    p.set_depth(png::BitDepth::Eight);
    p.write_header().unwrap().write_image_data(&px).unwrap();
}

#[test]
#[ignore = "takes pictures"]
fn screenshots() {
    let params = Arc::new(TonBauParams::new());
    sing(&params, 9.1, 0.72);
    picture(&params, (WINDOW_W, WINDOW_H), "docs/screenshot.png");
    params.night.store(true);
    params.pupil.put(crate::library::factory()[5].clone());
    sing(&params, 8.2, 0.55);
    picture(&params, (WINDOW_W, WINDOW_H), "target/sizes/night.png");
    params.night.store(false);
    // Half way through a lesson.
    let half = Arc::new(TonBauParams::new());
    half.pupil.listen("x");
    let fs = 48_000.0;
    half.pupil.rate(fs);
    for c in crate::learn::teacher::tests::reed(fs, 3.6).chunks(4096) {
        half.pupil.hear(c.iter().copied());
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let t = std::time::Instant::now();
    while half.pupil.sketch().is_none() && t.elapsed().as_secs() < 5 {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    store_f32(&half.ui.peak[0], 0.3);
    picture(&half, (WINDOW_W, WINDOW_H), "docs/learning.png");
    half.pupil.cancel();
    for (i, m) in crate::library::factory().iter().enumerate() {
        params.pupil.put(m.clone());
        sing(&params, m.mid, 0.7);
        picture(&params, (540, 320), &format!("target/sizes/sound-{i:02}.png"));
    }
}

#[test]
#[ignore = "takes pictures"]
fn screenshot_sizes() {
    let params = Arc::new(TonBauParams::new());
    sing(&params, 9.4, 0.8);
    for (w, h) in plan::tests::SIZES {
        picture(&params, (w as u32, h as u32), &format!("target/sizes/{w}x{h}.png"));
    }
}
