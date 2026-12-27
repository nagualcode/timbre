//! The part that listens until it has understood, on a thread of its own.
//! The audio thread only leaves a copy of what it hears on a tape and picks
//! up finished models; it never waits for anybody here.
//!
//! When has it understood? When it is no longer surprised. Every second and
//! a half of new sound is first compared with what the sketch made so far
//! would have expected, and only then learned from. Once the new is no more
//! wrong than the old, there is not much more to be had from this player.

use super::fit::{fit, surprise};
use super::hear::{Hearing, LEAD, Lesson, RATE, TRAIL};
use crate::file;
use crate::model::Model;
use crossbeam_queue::ArrayQueue;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use truce_core::custom_state::{PersistField, StateCursor};

/// Sound that is listened to in one go, in seconds.
const BITE: f32 = 1.5;
/// Seconds of notes before it may say that it knows …
const ENOUGH: f32 = 6.0;
/// … and after which it says so in any case.
const PLENTY: f32 = 40.0;
/// Of something without notes this much will do.
const COLOUR: f32 = 10.0;
/// The player has stopped, if there is nothing for so many seconds.
const STOPPED: f32 = 3.0;
/// With less than this it cannot do anything.
const LEAST: f32 = 0.8;
/// Of a long file it hears so many seconds, taken from all over it.
const EXCERPTS: f32 = 160.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum Stage {
    /// It has a sound and plays it.
    #[default]
    Ready,
    /// LEARN is on and nothing has been heard yet.
    Waiting,
    /// Something is being heard.
    Listening,
    /// A file is being read.
    Reading,
    /// It has heard enough and is thinking it over.
    Thinking,
}

impl Stage {
    fn from(v: u8) -> Self {
        [Self::Ready, Self::Waiting, Self::Listening, Self::Reading, Self::Thinking].into_iter().find(|s| *s as u8 == v).unwrap_or_default()
    }
    /// Is it busy with something new?
    pub fn busy(self) -> bool {
        self != Self::Ready
    }
    /// Does it want to hear what the player plays?
    pub fn ears(self) -> bool {
        matches!(self, Self::Waiting | Self::Listening)
    }
}

/// Samples from the audio thread to the pupil. When the pupil is slow, what
/// is new is lost, not what is old.
struct Tape {
    cells: Box<[AtomicU32]>,
    head: AtomicUsize,
    tail: AtomicUsize,
}

impl Tape {
    fn new(n: usize) -> Self {
        Self { cells: (0..n.next_power_of_two()).map(|_| AtomicU32::new(0)).collect(), head: AtomicUsize::new(0), tail: AtomicUsize::new(0) }
    }
    fn write(&self, x: impl ExactSizeIterator<Item = f32>) {
        let (h, t) = (self.head.load(Ordering::Relaxed), self.tail.load(Ordering::Acquire));
        let n = x.len().min(self.cells.len() - h.wrapping_sub(t));
        for (i, v) in x.take(n).enumerate() {
            self.cells[h.wrapping_add(i) & (self.cells.len() - 1)].store(v.to_bits(), Ordering::Relaxed);
        }
        self.head.store(h.wrapping_add(n), Ordering::Release);
    }
    fn read(&self, to: &mut Vec<f32>) {
        let (h, t) = (self.head.load(Ordering::Acquire), self.tail.load(Ordering::Relaxed));
        let n = h.wrapping_sub(t);
        to.extend((0..n).map(|i| f32::from_bits(self.cells[t.wrapping_add(i) & (self.cells.len() - 1)].load(Ordering::Relaxed))).map(|v| if v.is_finite() { v } else { 0.0 }));
        self.tail.store(h, Ordering::Release);
    }
}

struct Inner {
    stage: AtomicU8,
    progress: AtomicU32,
    /// Seconds of use heard so far.
    heard: AtomicU32,
    rate: AtomicU32,
    tape: Tape,
    /// It learns from a player, and not from a file.
    live: AtomicBool,
    /// "That will do", and "never mind".
    enough: AtomicBool,
    stop: AtomicBool,
    /// The sound in force, and what is known of the next one.
    now: Mutex<Arc<Model>>,
    sketch: Mutex<Option<Arc<Model>>>,
    /// Bumped whenever a picture of it would look different.
    news: AtomicU32,
    /// How often it was replaced by something newly learned.
    learned: AtomicU32,
    /// What went wrong last, for people.
    trouble: Mutex<Option<String>>,
    /// Finished models on their way to the audio thread, and old ones back.
    inbox: ArrayQueue<Arc<Model>>,
    attic: ArrayQueue<Arc<Model>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Inner {
    fn stage(&self, s: Stage) {
        self.stage.store(s as u8, Ordering::Release);
        self.news.fetch_add(1, Ordering::Release);
    }
    fn progress(&self, p: f32) {
        self.progress.store(p.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }
    fn on(&self) -> bool {
        !self.stop.load(Ordering::Relaxed)
    }
    fn publish(&self, m: Arc<Model>) {
        while self.attic.pop().is_some() {}
        *lock(&self.now) = m.clone();
        self.inbox.force_push(m);
        self.news.fetch_add(1, Ordering::Release);
    }
    fn sketch(&self, m: Option<Model>) {
        *lock(&self.sketch) = m.map(Arc::new);
        self.news.fetch_add(1, Ordering::Release);
    }
    fn fail(&self, why: &str) {
        *lock(&self.trouble) = Some(why.into());
    }

    /// Thinks everything over once more, thoroughly, and hands over.
    fn conclude(&self, lesson: &Lesson, name: &str) {
        self.stage(Stage::Thinking);
        self.progress(0.0);
        let m = fit(lesson, false, |p| {
            self.progress(p);
            self.on()
        });
        if !self.on() {
            return;
        }
        match m {
            Some(mut m) => {
                m.name = name.into();
                self.publish(Arc::new(m));
                self.learned.fetch_add(1, Ordering::Release);
            }
            None => self.fail("There was not enough to learn from."),
        }
    }

    /// LEARN: until it knows, or the player stops, or somebody says enough.
    fn listen(&self, name: &str) {
        let rate = f32::from_bits(self.rate.load(Ordering::Acquire));
        self.tape.read(&mut Vec::new());
        self.stage(Stage::Waiting);
        let (mut raw, mut from) = (Vec::<f32>::new(), 0usize);
        let (mut lesson, mut hearing) = (Lesson::default(), Hearing::default());
        let mut sketch: Option<Model> = None;
        let mut calm = 0;
        let mut last = Instant::now();
        let samples = |secs: f32| (secs * rate) as usize;
        let (lead, trail) = (samples(LEAD as f32 / RATE), samples(TRAIL as f32 / RATE) + 64);
        while self.on() {
            // Behind? Then go on at once, but not in larger bites: how it
            // judges must not depend on how fast this computer is.
            if raw.len() < from + samples(BITE) + trail {
                std::thread::park_timeout(Duration::from_millis(60));
            }
            self.tape.read(&mut raw);
            let quiet = last.elapsed().as_secs_f32();
            let done = self.enough.load(Ordering::Relaxed) || quiet > STOPPED && lesson.sounding > LEAST;
            // Nobody has played yet: do not collect silence.
            if lesson.sounding == 0.0 && raw.len() > samples(8.0) {
                let cut = raw.len() - samples(4.0);
                raw.drain(..cut);
                from = from.saturating_sub(cut);
            }
            let end = if done { raw.len() } else { raw.len().saturating_sub(trail).min(from + samples(BITE)) };
            if end.saturating_sub(from) < samples(BITE) && !done {
                continue;
            }
            if end > from {
                let a = from.saturating_sub(lead);
                let x = file::resample(&raw[a..raw.len().min(end + trail)], rate, RATE);
                let to = |i: usize| ((i - a) as f32 * (RATE / rate)) as usize;
                let (sounding, seen) = (lesson.sounding, lesson.frames.len());
                if !hearing.hear(&x, to(from), to(end), &mut lesson, |_| self.on()) {
                    return;
                }
                from = end;
                if lesson.sounding > sounding + 0.05 {
                    if sounding == 0.0 {
                        self.stage(Stage::Listening);
                    }
                    last = Instant::now();
                }
                // Was any of that new?
                if let Some(m) = &sketch
                    && let Some(e) = surprise(m, &lesson.frames[seen..])
                {
                    let used = surprise(m, &lesson.frames[..seen]).unwrap_or(e);
                    calm = if e < 1.3 * used + 0.5 { calm + 1 } else { 0 };
                }
                if lesson.sounding > LEAST
                    && let Some(m) = fit(&lesson, true, |_| self.on())
                {
                    self.sketch(Some(m.clone()));
                    sketch = Some(m);
                }
            }
            let voiced = lesson.voiced();
            let notes = lesson.notes();
            let p = if notes { (voiced / ENOUGH).min(1.0) * 0.7 + 0.15 * calm.min(2) as f32 } else { 0.95 * lesson.sounding / COLOUR };
            self.progress(p.max(voiced / PLENTY));
            self.heard.store(if notes { voiced } else { lesson.sounding }.to_bits(), Ordering::Relaxed);
            let knows = if notes { voiced > ENOUGH && calm >= 2 || voiced > PLENTY } else { lesson.sounding > COLOUR };
            if knows || done {
                if lesson.sounding > LEAST {
                    self.conclude(&lesson, name);
                } else {
                    self.fail("I heard nothing to learn from.");
                }
                return;
            }
        }
    }

    fn read(&self, path: &Path) {
        self.stage(Stage::Reading);
        self.progress(0.0);
        let name = path.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned());
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case(crate::library::EXT)) {
            match std::fs::read(path).ok().filter(|b| b.len() < 1 << 17).and_then(|b| Model::read(&b)) {
                Some(mut m) => {
                    if m.name.is_empty() {
                        m.name = name;
                    }
                    self.publish(Arc::new(m));
                }
                None => self.fail("That file is not a sound of mine."),
            }
            return;
        }
        let (x, rate) = match file::load(path) {
            Ok(x) => x,
            Err(e) => return self.fail(&e),
        };
        if !self.on() {
            return;
        }
        self.progress(0.05);
        let (mut lesson, mut hearing) = (Lesson::default(), Hearing::default());
        let secs = x.len() as f32 / rate;
        let parts = if secs > EXCERPTS { (EXCERPTS / 10.0) as usize } else { 1 };
        let each = if parts > 1 { (10.0 * rate) as usize } else { x.len() };
        let lead = (LEAD as f32 / RATE * rate) as usize;
        for p in 0..parts {
            let a = if parts > 1 { (x.len() - each) / (parts - 1) * p } else { 0 };
            let before = a.min(lead);
            let y = file::resample(&x[a - before..a + each], rate, RATE);
            let from = (before as f32 * RATE / rate) as usize;
            let end = if parts > 1 { y.len() - TRAIL } else { y.len() };
            let heard = hearing.hear(&y, from, end, &mut lesson, |q| {
                self.progress(0.05 + 0.75 * (p as f32 + q) / parts as f32);
                self.on()
            });
            if !heard {
                return;
            }
            self.heard.store(lesson.voiced().max(lesson.sounding).to_bits(), Ordering::Relaxed);
        }
        if lesson.sounding < 0.05 {
            return self.fail("That file is silent.");
        }
        if let Some(m) = fit(&lesson, true, |_| self.on()) {
            self.sketch(Some(m));
        }
        self.conclude(&lesson, &name);
    }
}

/// The pupil, as the plug-in keeps it.
pub struct Pupil {
    inner: Arc<Inner>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Default for Pupil {
    fn default() -> Self {
        let first = crate::library::factory().first().cloned().unwrap_or_default();
        let inner = Inner {
            stage: AtomicU8::new(0),
            progress: AtomicU32::new(0),
            heard: AtomicU32::new(0),
            rate: AtomicU32::new(RATE.to_bits()),
            tape: Tape::new(1 << 20),
            live: AtomicBool::new(false),
            enough: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            now: Mutex::new(first),
            sketch: Mutex::new(None),
            news: AtomicU32::new(0),
            learned: AtomicU32::new(0),
            trouble: Mutex::new(None),
            inbox: ArrayQueue::new(4),
            attic: ArrayQueue::new(16),
        };
        Self { inner: Arc::new(inner), worker: Mutex::new(None) }
    }
}

impl Drop for Pupil {
    fn drop(&mut self) {
        // The library may be unloaded next: nobody may still be in it.
        self.cancel();
    }
}

impl Pupil {
    fn start(&self, name: &str, stage: Stage, work: impl FnOnce(&Inner) + Send + 'static) {
        self.cancel();
        let i = self.inner.clone();
        i.enough.store(false, Ordering::Relaxed);
        *lock(&i.trouble) = None;
        i.sketch(None);
        i.progress(0.0);
        i.heard.store(0, Ordering::Relaxed);
        i.live.store(stage == Stage::Waiting, Ordering::Relaxed);
        i.stage(stage);
        let run = move || {
            // Whatever a strange file may do in there, the host goes on.
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&i))).is_err() {
                i.fail("That was too much for me.");
            }
            i.stage(Stage::Ready);
        };
        match std::thread::Builder::new().name(name.into()).spawn(run) {
            Ok(t) => *lock(&self.worker) = Some(t),
            Err(_) => {
                self.inner.fail("There is no thread to be had.");
                self.inner.stage(Stage::Ready);
            }
        }
    }

    /// Listens to the player from now on.
    pub fn listen(&self, name: &str) {
        let name = name.to_owned();
        self.start("timbre-pupil", Stage::Waiting, move |i| i.listen(&name));
    }

    /// "That will do": learns from what it has.
    pub fn enough(&self) {
        self.inner.enough.store(true, Ordering::Relaxed);
    }

    pub fn read(&self, path: PathBuf) {
        self.start("timbre-reader", Stage::Reading, move |i| i.read(&path));
    }

    /// Never mind. Returns once the thread is gone.
    pub fn cancel(&self) {
        if let Some(t) = lock(&self.worker).take() {
            self.inner.stop.store(true, Ordering::Relaxed);
            t.thread().unpark();
            let _ = t.join();
        }
        self.inner.stop.store(false, Ordering::Relaxed);
    }

    /// Another sound, from the shelf or from a project.
    pub fn put(&self, m: Arc<Model>) {
        self.inner.publish(m);
    }

    pub fn rename(&self, name: &str) {
        let mut now = lock(&self.inner.now);
        let mut m = (**now).clone();
        m.name = name.into();
        *now = Arc::new(m);
        drop(now);
        self.inner.news.fetch_add(1, Ordering::Release);
    }

    pub fn stage(&self) -> Stage {
        Stage::from(self.inner.stage.load(Ordering::Acquire))
    }
    /// Is somebody teaching it just now, by playing? Until it has understood
    /// everything he wants to hear himself, and not the sound of before.
    pub fn taught(&self) -> bool {
        let s = self.stage();
        s.ears() || s == Stage::Thinking && self.inner.live.load(Ordering::Relaxed)
    }
    pub fn progress(&self) -> f32 {
        f32::from_bits(self.inner.progress.load(Ordering::Relaxed))
    }
    pub fn heard(&self) -> f32 {
        f32::from_bits(self.inner.heard.load(Ordering::Relaxed))
    }
    pub fn now(&self) -> Arc<Model> {
        lock(&self.inner.now).clone()
    }
    pub fn sketch(&self) -> Option<Arc<Model>> {
        lock(&self.inner.sketch).clone()
    }
    pub fn news(&self) -> u32 {
        self.inner.news.load(Ordering::Acquire)
    }
    pub fn learned(&self) -> u32 {
        self.inner.learned.load(Ordering::Acquire)
    }
    pub fn trouble(&self) -> Option<String> {
        lock(&self.inner.trouble).clone()
    }
    pub fn say(&self, trouble: Option<&str>) {
        *lock(&self.inner.trouble) = trouble.map(str::to_owned);
        self.inner.news.fetch_add(1, Ordering::Release);
    }

    // For the audio thread.

    pub fn rate(&self, fs: f32) {
        self.inner.rate.store(fs.to_bits(), Ordering::Release);
    }
    /// A copy of what it is to learn from.
    pub fn hear(&self, x: impl ExactSizeIterator<Item = f32>) {
        self.inner.tape.write(x);
    }
    /// A new model, if there is one and there is room for the old.
    pub fn fetch(&self) -> Option<Arc<Model>> {
        if self.inner.attic.is_full() { None } else { self.inner.inbox.pop() }
    }
    /// The old one: somebody else will throw it away.
    pub fn give_back(&self, m: Arc<Model>) {
        if let Err(m) = self.inner.attic.push(m) {
            std::mem::forget(m);
        }
    }
}

impl PersistField for Pupil {
    fn persist_write(&self, buf: &mut Vec<u8>) {
        let b = self.now().write();
        buf.extend_from_slice(&(b.len() as u32).to_le_bytes());
        buf.extend_from_slice(&b);
    }

    fn persist_read(&self, cursor: &mut StateCursor) {
        let Some(n) = cursor.read_bytes(4).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes) else { return };
        if let Some(m) = cursor.read_bytes(n as usize).and_then(Model::read) {
            self.put(Arc::new(m));
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::model::Kind;
    use std::f32::consts::TAU;

    /// A clarinet of sorts: odd harmonics, brighter when louder.
    pub fn reed(fs: f32, secs: f32) -> Vec<f32> {
        let scale = [0, 3, 7, 10, 12, 15, 12, 7];
        let mut ph = 0.0f64;
        (0..(secs * fs) as usize)
            .map(|i| {
                let t = i as f32 / fs;
                let note = (t / 0.5) as usize;
                let u = (t % 0.5) / 0.5;
                let hz = 196.0 * (scale[note % scale.len()] as f32 / 12.0).exp2();
                ph += f64::from(hz / fs);
                let loud = 0.05 + 0.15 * ((note * 5 % 7) as f32 / 6.0);
                let env = (u * 30.0).min(1.0) * ((1.0 - u) * 20.0).min(1.0);
                let tilt = 1.2 + 4.0 * (0.2 - loud);
                loud * env * (1..24).step_by(2).filter(|k| *k as f32 * hz < 0.45 * fs).map(|k| (k as f32).powf(-tilt) * (TAU * (f64::from(k) * ph).fract() as f32).sin()).sum::<f32>()
            })
            .collect()
    }

    fn feed(p: &Pupil, x: &[f32], mut until: impl FnMut() -> bool) {
        // Much faster than anybody plays, but never more than the tape holds.
        for c in x.chunks(4096) {
            p.hear(c.iter().copied());
            std::thread::sleep(Duration::from_millis(3));
            if until() {
                return;
            }
        }
    }

    #[test]
    fn it_listens_until_it_knows() {
        let fs = 44_100.0;
        let p = Pupil::default();
        p.rate(fs);
        p.listen("reed");
        assert_eq!(p.stage(), Stage::Waiting);
        // Silence teaches nothing, however long.
        feed(&p, &vec![0.0; (6.0 * fs) as usize], || false);
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(p.stage(), Stage::Waiting);
        feed(&p, &reed(fs, 60.0), || !p.stage().ears());
        let t = Instant::now();
        while p.stage().busy() && t.elapsed() < Duration::from_secs(60) {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(p.learned(), 1, "{:?}", p.trouble());
        let m = p.fetch().expect("a model for the audio thread");
        assert!(m.heard > ENOUGH && m.heard < 0.9 * PLENTY, "content after {} s", m.heard);
        assert_eq!((m.name.as_str(), m.kind), ("reed", Kind::Notes));
        // Odd harmonics are there, even ones are not, and loud is brighter.
        let at = |force: f32| {
            let mut o = [0.0; crate::model::OUT];
            m.look(8.3, force, &[0.0; 3], 1.0, &mut o);
            let h = |k: f32| o[k as usize - 1] + m.body_at(8.3 + k.log2());
            (h(3.0) - h(2.0), h(9.0) - h(1.0))
        };
        assert!(at(0.6).0 > 25.0, "{:?}", at(0.6));
        assert!(at(0.9).1 > at(0.2).1 + 4.0, "{:?} {:?}", at(0.9), at(0.2));
    }

    #[test]
    fn it_can_be_told_to_stop_and_to_be_content() {
        let fs = 48_000.0;
        let p = Pupil::default();
        let before = p.now();
        p.rate(fs);
        p.listen("x");
        feed(&p, &reed(fs, 2.0), || false);
        p.cancel();
        assert_eq!((p.stage(), p.learned()), (Stage::Ready, 0));
        assert!(Arc::ptr_eq(&before, &p.now()), "it changed its mind all the same");
        p.listen("y");
        feed(&p, &reed(fs, 3.0), || false);
        p.enough();
        while p.stage().busy() {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!((p.learned(), p.now().name.as_str()), (1, "y"));
        // Nothing at all: it says so, and keeps what it had.
        p.listen("z");
        p.enough();
        while p.stage().busy() {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(p.trouble().is_some() && p.now().name == "y");
    }

    #[test]
    fn it_goes_into_the_project_and_comes_out_again() {
        let p = Pupil::default();
        p.rename("Ünder glass");
        let mut b = vec![];
        p.persist_write(&mut b);
        let q = Pupil::default();
        q.persist_read(&mut StateCursor::new(&b));
        assert_eq!(q.now().write(), p.now().write());
        assert_eq!(q.fetch().expect("handed over").name, "Ünder glass");
        // Rubbish changes nothing.
        for n in [0, 3, 40, b.len() - 1] {
            q.persist_read(&mut StateCursor::new(&b[..n]));
        }
        assert!(q.fetch().is_none());
    }

    #[test]
    fn whatever_the_file_it_learns_something_or_says_why() {
        let dir = std::env::temp_dir().join(format!("timbre-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut rng = crate::dsp::quick::Rng::new(9);
        let fs = 32_000.0;
        let write = |name: &str, x: &[f32]| {
            let path = dir.join(name);
            let mut w = hound::WavWriter::create(&path, hound::WavSpec { channels: 1, sample_rate: fs as u32, bits_per_sample: 16, sample_format: hound::SampleFormat::Int }).unwrap();
            x.iter().for_each(|v| w.write_sample((v * 30_000.0) as i16).unwrap());
            w.finalize().unwrap();
            path
        };
        let hiss: Vec<f32> = (0..64_000).map(|_| 0.1 * rng.bell()).collect();
        let chord: Vec<f32> = (0..64_000).map(|i| [220.0, 277.2, 329.6, 415.3, 493.9].iter().map(|f| 0.08 * (TAU * f * i as f32 / fs).sin() + 0.03 * (TAU * 2.0 * f * i as f32 / fs).sin()).sum()).collect();
        let click: Vec<f32> = (0..16_000).map(|i| (-(i as f32) / 900.0).exp() * 0.5 * rng.bell()).collect();
        std::fs::write(dir.join("text.wav"), "not a sound").unwrap();
        let cases = [("reed.wav", reed(fs, 6.0), Some(Kind::Notes)), ("hiss.wav", hiss, Some(Kind::Colour)), ("chord.wav", chord, None), ("click.wav", click, Some(Kind::Colour)), ("nothing.wav", vec![0.0; 32_000], None)];
        let p = Pupil::default();
        for (name, x, kind) in &cases {
            let before = p.learned();
            p.read(write(name, x));
            while p.stage().busy() {
                std::thread::sleep(Duration::from_millis(5));
            }
            if *name == "nothing.wav" {
                assert!(p.trouble().is_some(), "silence was learned");
                continue;
            }
            assert_eq!(p.learned(), before + 1, "{name}: {:?}", p.trouble());
            if let Some(k) = kind {
                assert_eq!(p.now().kind, *k, "{name}");
            }
            assert!(p.now().map.iter().chain(&p.now().body).all(|v| v.is_finite()), "{name}");
        }
        for bad in ["text.wav", "not there.wav"] {
            p.read(dir.join(bad));
            while p.stage().busy() {
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(p.trouble().is_some(), "{bad}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

