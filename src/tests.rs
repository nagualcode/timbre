//! The plug-in as a host meets it.

use super::*;
use crate::dsp::ear::tests::voice;
use crate::dsp::quick::Rng;
use crate::learn::hear::{Hearing, Lesson, RATE};
use crate::learn::teacher::Stage;
use crate::learn::teacher::tests::reed;
use crate::params::TimbreParamsParamId as P;
use std::time::{Duration, Instant};
use truce_core::events::TransportInfo;
use truce_test::*;

const FS: f64 = 48_000.0;

/// Somebody who sings two notes with vibrato, after a moment of silence.
fn sung(fs: f64, secs: f32) -> Vec<f32> {
    voice(fs as f32, secs, |t| if t < 0.15 { 0.0 } else { 220.0 * (0.03 * (std::f32::consts::TAU * 5.5 * t).sin() + if t > 1.0 { 0.25 } else { 0.0 }).exp2() })
}

fn db(x: &[f32]) -> f32 {
    10.0 * (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).max(1e-12).log10()
}

struct Rig {
    params: Arc<TimbreParams>,
    state: TimbreState,
    fs: f64,
    out_events: EventList,
}

impl Rig {
    fn new(fs: f64) -> Self {
        let params = Arc::new(TimbreParams::new());
        params.set_sample_rate(fs);
        params.snap_smoothers();
        let mut r = Self { params, state: TimbreState::default(), fs, out_events: EventList::with_capacity(16) };
        r.reset();
        r
    }

    fn reset(&mut self) {
        Timbre::reset(&mut self.state, &self.params, &AudioConfig::new(self.fs, 2048));
    }

    fn set(&self, p: P, plain: f64) {
        self.params.set_plain(p.into(), plain);
    }

    fn latency(&self) -> usize {
        Timbre::latency(&self.state) as usize
    }

    fn block<'a>(&mut self, ins: &'a [&'a [f32]], out: &'a mut [&'a mut [f32]]) {
        let n = out[0].len();
        let mut buffer = AudioBuffer::from_slices_checked(ins, out, n);
        let transport = TransportInfo::default();
        let mut cx = ProcessContext::new(&transport, self.fs, n, &mut self.out_events);
        Timbre::process(&mut self.state, &self.params, &mut buffer, &EventList::with_capacity(1), &mut cx);
    }

    /// Two channels in, two on the side, two out; in blocks of `n`.
    fn run(&mut self, main: &[f32], side: &[f32], n: usize) -> [Vec<f32>; 2] {
        let mut out = [vec![7.0; main.len()], vec![7.0; main.len()]];
        let [a, b] = &mut out;
        let silence = vec![0.0; main.len()];
        let side = if side.is_empty() { &silence } else { side };
        for (((l, r), m), s) in a.chunks_mut(n).zip(b.chunks_mut(n)).zip(main.chunks(n)).zip(side.chunks(n)) {
            self.block(&[m, m, s, s], &mut [l, r]);
        }
        out
    }
}

fn heard(x: &[f32]) -> Lesson {
    let mut l = Lesson::default();
    Hearing::default().hear(x, 0, x.len(), &mut l, |_| true);
    l
}

#[test]
fn info_and_buses_are_valid() {
    assert_valid_info::<Plugin>();
    assert_au_type_codes_ascii::<Plugin>();
    assert_fourcc_roundtrip::<Plugin>();
    assert_bus_config_effect::<Plugin>();
    assert_param_defaults_match::<Plugin>();
    assert_param_normalized_clamped::<Plugin>();
    assert_param_normalized_roundtrip::<Plugin>();
    assert_param_count_matches::<Plugin>();
    assert_no_duplicate_param_ids::<Plugin>();
    // An Audio Unit cannot have a sidechain in one layout and none in the other.
    assert!(Timbre::bus_layouts().iter().all(|l| l.sidechain_input_indices().count() == 1));
}

#[test]
fn state_round_trips_and_survives_garbage() {
    assert_state_round_trip::<Plugin>();
    assert_corrupt_state_no_crash::<Plugin>();
    assert_empty_state_no_crash::<Plugin>();
}

#[test]
fn untouched_it_is_silent() {
    let mut r = Rig::new(FS);
    let x = vec![0.0; 96_000];
    let [l, _] = r.run(&x, &[], 256);
    assert!(l.iter().all(|v| *v == 0.0));
    // Nor does it answer to the hum of a room.
    let mut dice = Rng::new(4);
    let x: Vec<f32> = (0..96_000).map(|_| 2e-4 * dice.bell()).collect();
    assert!(db(&r.run(&x, &[], 256)[0]) < -85.0);
}

/// The promise: my notes, my loudness, its sound, and on time.
#[test]
fn it_plays_what_is_sung() {
    for (pace, fs) in [(0.0, 48_000.0), (1.0, 48_000.0), (0.0, 44_100.0), (1.0, 96_000.0)] {
        let mut r = Rig::new(fs);
        r.set(P::Pace, pace);
        r.set(P::Octave, 3.0);
        r.set(P::Life, 0.0);
        r.reset();
        let x = sung(fs, 2.4);
        let late = r.latency();
        let [l, right] = r.run(&[x.clone(), vec![0.0; late]].concat(), &[], 333);
        let y: Vec<f32> = l[late..].iter().zip(&right[late..]).map(|(a, b)| 0.5 * (a + b)).collect();
        let (x, y) = (file::resample(&x, fs as f32, RATE), file::resample(&y, fs as f32, RATE));
        let (a, b) = (heard(&x), heard(&y));
        // Moment by moment.
        let track = |l: &Lesson| l.frames.iter().map(|f| f.oct).collect::<Vec<_>>();
        let (ta, tb) = (track(&a), track(&b));
        assert!((ta.len() as i32 - tb.len() as i32).abs() < 14, "{pace} {fs}: {} moments sung, {} played", ta.len(), tb.len());
        // (One of them may have begun a moment earlier.)
        let miss = |by: i32| {
            let pairs: Vec<f32> = (20..ta.len() as i32 - 20).filter_map(|i| Some(1200.0 * (ta[i as usize] - tb.get(usize::try_from(i + by).ok()?)?).abs())).filter(|c| *c < 150.0).collect();
            pairs.iter().sum::<f32>() / pairs.len() as f32
        };
        let e = (-8..=8).map(miss).fold(f32::MAX, f32::min);
        assert!(e < 8.0, "{pace} {fs}: {e} cents");
        let loud = |x: &[f32], from: usize| db(&x[from..from + 24_000]);
        for at in [14_400, 57_600] {
            let d = loud(&y, at) - loud(&x, at);
            // The ear weighs treble more than a meter does.
            assert!(d.abs() < 5.0, "{pace} {fs}: {d} dB louder");
        }
        // When does it begin?
        let begin = |x: &[f32]| x.iter().position(|v| v.abs() > 0.02).unwrap_or(0) as f32 / RATE;
        let d = 1000.0 * (begin(&y) - begin(&x));
        assert!(d.abs() < if pace > 0.0 { 8.0 } else { 16.0 }, "{pace} {fs}: begins {d} ms late");
    }
}

/// A singer who is 35 cents sharp, with vibrato: the note is put right, the
/// vibrato is left alone.
#[test]
fn snap_puts_notes_right() {
    let x = voice(FS as f32, 2.0, |t| 220.0 * ((0.35 + 0.3 * (std::f32::consts::TAU * 5.5 * t).sin()) / 12.0).exp2());
    for (snap, want) in [(0.0, 35.0), (1.0, 0.0)] {
        let mut r = Rig::new(FS);
        r.set(P::Octave, 3.0);
        r.set(P::Snap, snap);
        r.set(P::Life, 0.0);
        let [y, _] = r.run(&x, &[], 256);
        let l = heard(&y[30_000..]);
        let cents: Vec<f32> = l.frames.iter().map(|f| 1200.0 * (f.oct - 220f32.log2())).collect();
        let mean = cents.iter().sum::<f32>() / cents.len() as f32;
        let sway = (cents.iter().map(|c| (c - mean).powi(2)).sum::<f32>() / cents.len() as f32).sqrt();
        assert!((mean - want).abs() < 5.0, "{snap}: {mean} cents");
        assert!((14.0..26.0).contains(&sway), "{snap}: vibrato of {sway} cents (21 was sung)");
    }
}

/// With nothing of it in the mix the player comes out as he went in.
#[test]
fn dry_is_dry() {
    for fs in [44_100.0, 96_000.0] {
        let mut r = Rig::new(fs);
        r.set(P::Mix, 0.0);
        let x = sung(fs, 1.0);
        let late = r.latency();
        let [l, _] = r.run(&[x.clone(), vec![0.0; late]].concat(), &[], 512);
        let worst = l[late..].iter().zip(&x).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(worst < 1e-6, "{fs}: {worst}");
    }
}

/// The size of the host's blocks is nobody's business.
#[test]
fn blocks_of_any_size_give_the_same() {
    let x = sung(FS, 1.2);
    let whole = Rig::new(FS).run(&x, &[], 512);
    for n in [1, 32, 77, 1024, 2048] {
        let got = Rig::new(FS).run(&x, &[], n);
        let worst = got[0].iter().zip(&whole[0]).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(worst < 1e-5, "{n}: {worst}");
    }
}

#[test]
fn it_learns_from_the_input_and_plays_it_at_once() {
    let mut r = Rig::new(FS);
    r.set(P::Octave, 3.0);
    let before = r.params.pupil.now();
    r.params.pupil.listen("reed");
    let lesson = reed(FS as f32, 40.0);
    let late = r.latency();
    let mut last = vec![];
    for (i, c) in lesson.chunks(4096).enumerate() {
        let [l, _] = r.run(c, &[], 512);
        std::thread::sleep(Duration::from_millis(4));
        if i == 20 {
            // Whoever teaches hears himself.
            let from = 20 * 4096 - late;
            let worst = l.iter().zip(&lesson[from..]).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(worst < 1e-5, "{worst}");
        }
        last = l;
        if !r.params.pupil.stage().ears() {
            break;
        }
    }
    assert!(!last.is_empty());
    let t = Instant::now();
    while r.params.pupil.stage().busy() && t.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!Arc::ptr_eq(&before, &r.params.pupil.now()));
    // Sung into, it has the harmonics of the reed: every other one.
    let x = sung(FS, 2.4);
    let [y, _] = r.run(&x, &[], 512);
    let l = heard(&y[10_000..]);
    let mean = |k: usize| l.frames.iter().map(|f| f.harm[k - 1]).sum::<f32>() / l.frames.len() as f32;
    assert!(mean(3) - mean(2) > 15.0 && mean(5) - mean(4) > 10.0, "{} {} {} {}", mean(2), mean(3), mean(4), mean(5));
}

/// From another track, while somebody sings.
#[test]
fn it_learns_from_the_sidechain() {
    let mut r = Rig::new(FS);
    r.set(P::Source, 1.0);
    r.params.pupil.listen("reed");
    let lesson = reed(FS as f32, 5.0);
    let song = sung(FS, 5.0);
    let mut out = vec![];
    for (c, s) in song.chunks(4096).zip(lesson.chunks(4096)) {
        out.extend(r.run(c, s, 512)[0].iter().copied());
        std::thread::sleep(Duration::from_millis(4));
    }
    // It goes on playing meanwhile, and not the lesson.
    assert!(db(&out[20_000..]) > -40.0);
    r.params.pupil.enough();
    while r.params.pupil.stage().busy() {
        std::thread::sleep(Duration::from_millis(5));
    }
    let m = r.params.pupil.now();
    assert_eq!((r.params.pupil.learned(), m.name.as_str()), (1, "reed"));
    let mut y = [0.0; crate::model::OUT];
    m.look(8.0, 0.6, &[0.0; 3], 1.0, &mut y);
    assert!(y[2] + m.body_at(8.0 + 3f32.log2()) > y[1] + m.body_at(9.0) + 20.0, "that was the singer");
}

/// A host may have only two channels for us, or one.
#[test]
fn narrow_hosts_are_welcome() {
    let x = sung(FS, 1.0);
    let mut r = Rig::new(FS);
    let mut out = vec![0.0; x.len()];
    for (o, i) in out.chunks_mut(256).zip(x.chunks(256)) {
        r.block(&[i], &mut [o]);
    }
    assert!(db(&out[20_000..]) > -40.0);
    let (mut a, mut b) = (vec![0.0; x.len()], vec![0.0; x.len()]);
    let mut r = Rig::new(FS);
    for ((o, p), i) in a.chunks_mut(256).zip(b.chunks_mut(256)).zip(x.chunks(256)) {
        r.block(&[i, i], &mut [o, p]);
    }
    assert!(db(&a[20_000..]) > -40.0 && db(&b[20_000..]) > -40.0);
    // With LEARN on the sidechain, and no sidechain: nothing happens, but
    // nothing breaks either.
    r.set(P::Source, 1.0);
    r.params.pupil.listen("x");
    r.block(&[&x[..256], &x[..256]], &mut [&mut a[..256], &mut b[..256]]);
    r.params.pupil.cancel();
}

#[test]
fn a_bad_sample_from_the_host_does_not_silence_the_plugin() {
    let mut r = Rig::new(FS);
    let mut x = sung(FS, 2.0);
    for (i, bad) in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30, -1e30].into_iter().enumerate() {
        x[30_000 + 700 * i] = bad;
    }
    let [l, right] = r.run(&x, &[], 256);
    assert!(l.iter().chain(&right).all(|v| v.is_finite() && v.abs() < 8.5));
    assert!(db(&l[70_000..]) > -40.0, "{} dB", db(&l[70_000..]));
}

#[test]
fn extreme_settings_stay_finite_and_bounded() {
    let x = sung(FS, 0.8);
    let mut dice = Rng::new(21);
    let ids = r_ids();
    let sounds = library::factory();
    for i in 0..60 {
        let mut r = Rig::new([44_100.0, 48_000.0, 96_000.0, 192_000.0][i % 4]);
        for id in &ids {
            // The corners first, then anything.
            let u = if i < 30 { f64::from(dice.bits() & 1) } else { f64::from(dice.part()) };
            r.params.set_normalized(*id, u);
        }
        r.set(P::Volume, 0.0);
        r.params.pupil.put(sounds[i % sounds.len()].clone());
        let [l, right] = r.run(&x, &[], 480);
        let top = l.iter().chain(&right).fold(0.0f32, |m, v| m.max(if v.is_finite() { v.abs() } else { 99.0 }));
        assert!(top < 6.0, "{i}: {top}");
    }
}

fn r_ids() -> Vec<u32> {
    TimbreParams::new().param_infos().iter().map(|i| i.id).collect()
}

#[test]
fn every_factory_sound_sounds() {
    let x = sung(FS, 1.6);
    for m in library::factory() {
        let mut r = Rig::new(FS);
        r.params.pupil.put(m.clone());
        let [l, _] = r.run(&x, &[], 256);
        let d = db(&l[24_000..]) - db(&x[24_000..]);
        assert!(d.abs() < 8.0, "{}: {d} dB louder than the singer", m.name);
    }
}

/// Knobs that are turned while it sounds do not click.
#[test]
fn turning_makes_no_noise() {
    let x: Vec<f32> = voice(FS as f32, 2.0, |_| 262.0);
    // How much there is above what a held note has.
    let edge = |y: &[f32]| y.windows(3).map(|w| (w[0] - 2.0 * w[1] + w[2]).abs()).fold(0.0, f32::max);
    let still = {
        let mut r = Rig::new(FS);
        r.set(P::Life, 0.0);
        r.set(P::Air, -24.0);
        r.params.pupil.put(library::factory()[3].clone());
        edge(&r.run(&x, &[], 64)[0][24_000..])
    };
    for (p, from, to) in [(P::Mix, 0.4, 1.0), (P::Volume, -20.0, 0.0), (P::Force, -1.0, 1.0), (P::Tone, -3.0, 1.0), (P::Size, -5.0, 5.0), (P::Snap, 0.0, 1.0)] {
        let mut r = Rig::new(FS);
        r.set(P::Life, 0.0);
        r.set(P::Air, -24.0);
        r.params.pupil.put(library::factory()[3].clone());
        let mut y = vec![];
        for (i, c) in x.chunks(64).enumerate() {
            let u = (0.5 + 0.5 * (i as f64 * 0.02).sin()).clamp(0.0, 1.0);
            r.set(p, from + (to - from) * u);
            y.extend(r.run(c, &[], 64)[0].iter().copied());
        }
        let e = edge(&y[24_000..]);
        assert!(e < 3.0 * still + 0.02, "{p:?}: {e} against {still}");
    }
}

#[test]
fn process_is_allocation_free() {
    assert!(truce_core::rt::is_active(), "run with --features rt-paranoid");
    let x = sung(FS, 1.4);
    let mut r = Rig::new(FS);
    // A new sound arrives in the middle, and it is listening, too.
    r.params.pupil.listen("x");
    let mut out = [vec![0.0; 256], vec![0.0; 256]];
    for (i, c) in x.chunks_exact(256).enumerate() {
        if i == 60 {
            r.params.pupil.cancel();
            r.params.pupil.put(library::factory()[1].clone());
        }
        if i == 100 {
            r.set(P::Pace, 1.0);
            r.set(P::Snap, 1.0);
        }
        let [a, b] = &mut out;
        let events = EventList::with_capacity(1);
        let transport = TransportInfo::default();
        let ins = [c, c, c, c];
        let mut outs = [a.as_mut_slice(), b.as_mut_slice()];
        let mut buffer = AudioBuffer::from_slices_checked(&ins, &mut outs, 256);
        let (state, params, fs, ev) = (&mut r.state, &r.params, r.fs, &mut r.out_events);
        // Neither taken nor given back.
        assert_realtime_clean(|| {
            let _rt = truce_core::rt::RtSection::enter();
            let mut cx = ProcessContext::new(&transport, fs, 256, ev);
            Timbre::process(state, params, &mut buffer, &events, &mut cx);
        });
    }
}

/// Is the checker awake?
#[test]
fn the_rt_checker_catches_an_allocation() {
    assert!(truce_core::rt::is_active(), "run with --features rt-paranoid");
    assert_audio_alloc(|| {
        let _rt = truce_core::rt::RtSection::enter();
        std::hint::black_box(vec![1u8; 64]);
    });
}

#[test]
fn a_project_brings_its_sound_back() {
    let a = Rig::new(FS);
    a.params.pupil.put(library::factory()[7].clone());
    a.params.pupil.rename("Mine");
    let mut b = vec![];
    truce_core::custom_state::PersistField::persist_write(&a.params.pupil, &mut b);
    let mut r = Rig::new(FS);
    truce_core::custom_state::PersistField::persist_read(&r.params.pupil, &mut truce_core::custom_state::StateCursor::new(&b));
    assert_eq!(r.params.pupil.now().name, "Mine");
    r.run(&[0.0; 512], &[], 512);
    assert_eq!(r.state.engine.as_ref().unwrap().model().name, "Mine");
    assert_eq!(r.params.pupil.stage(), Stage::Ready);
}

/// Prints how many times faster than real time it is, singing and at rest.
#[test]
#[ignore = "takes a while, and says something only on a quiet machine"]
fn speed() {
    let sing = sung(FS, 20.0);
    for (what, x, pace) in [("singing, live", &sing, 0.0), ("singing, studio", &sing, 1.0), ("silence", &vec![0.0; 960_000], 0.0)] {
        let mut r = Rig::new(FS);
        r.set(P::Pace, pace);
        r.run(&x[..4800], &[], 256);
        let t = Instant::now();
        r.run(x, &[], 256);
        println!("::notice::{what}: {:.0} times real time", 20.0 / t.elapsed().as_secs_f32());
    }
}
