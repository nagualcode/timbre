//! The knobs the host sees, the pupil that the project keeps, and the
//! lock-free ways between the audio thread and the editor.

use crate::dsp::engine::{Pace, Settings, Shift, Show};
use crate::dsp::quick::amp;
use crate::learn::teacher::Pupil;
use crate::model::OUT;
use std::sync::atomic::{AtomicU32, Ordering};
use truce::prelude::*;

/// Settings of the octave switch.
pub const OCTAVES: [&str; 6] = ["Auto", "−2", "−1", "0", "+1", "+2"];
pub const SOURCES: [&str; 2] = ["Input", "Sidechain"];
pub const PACES: [&str; 2] = ["Live", "Studio"];

#[derive(Params)]
pub struct TimbreParams {
    /// Where LEARN listens.
    #[param(name = "Learn From", group = "Learn", range = "discrete(0, 1)", default = 0, format = "fmt_source")]
    pub source: IntParam,

    #[param(name = "Octave", group = "Player", range = "discrete(0, 5)", default = 0, format = "fmt_octave")]
    pub octave: IntParam,
    #[param(name = "Snap", group = "Player", range = "linear(0, 1)", default = 0.0, format = "fmt_part")]
    pub snap: FloatParam,
    #[param(name = "Force", group = "Player", range = "linear(-1, 1)", default = 0.0, format = "fmt_both")]
    pub force: FloatParam,
    #[param(name = "Gate", group = "Player", range = "linear(-80, -20)", default = -55.0, format = "fmt_db")]
    pub gate: FloatParam,

    #[param(name = "Tone", group = "Sound", range = "linear(-6, 6)", default = 0.0, format = "fmt_tone")]
    pub tone: FloatParam,
    #[param(name = "Size", group = "Sound", range = "linear(-12, 12)", default = 0.0, format = "fmt_size")]
    pub size: FloatParam,
    #[param(name = "Air", group = "Sound", range = "linear(-24, 24)", default = 0.0, format = "fmt_air")]
    pub air: FloatParam,
    #[param(name = "Words", group = "Sound", range = "linear(0, 1)", default = 0.35, format = "fmt_part")]
    pub words: FloatParam,
    #[param(name = "Life", group = "Sound", range = "linear(0, 2)", default = 1.0, format = "fmt_part")]
    pub life: FloatParam,
    #[param(name = "Net", group = "Sound", default = true)]
    pub net: BoolParam,

    #[param(name = "Width", group = "Output", range = "linear(0, 1)", default = 0.5, format = "fmt_part")]
    pub width: FloatParam,
    #[param(name = "Mix", group = "Output", range = "linear(0, 1)", default = 1.0, format = "fmt_part")]
    pub mix: FloatParam,
    #[param(name = "Volume", group = "Output", range = "linear(-36, 12)", default = 0.0, format = "fmt_volume")]
    pub volume: FloatParam,
    /// Which delay the host is told.
    #[param(name = "Latency", group = "Output", range = "discrete(0, 1)", default = 0, format = "fmt_pace")]
    pub pace: IntParam,

    /// The sound, and whoever learns the next one.
    #[persist = "sound"]
    pub pupil: Pupil,
    /// The editor by day or by night.
    #[persist]
    pub night: AtomicCell<bool>,
    #[skip]
    pub ui: UiShared,
}

fn signed(v: f64, what: &str, digits: usize) -> String {
    if v.abs() < 0.5 * 10f64.powi(-(digits as i32)) { format!("0{what}") } else { format!("{v:+.digits$}{what}").replace('-', "−") }
}

fn one_of(names: &[&str], v: f64) -> String {
    names[(v.round().max(0.0) as usize).min(names.len() - 1)].to_owned()
}

impl TimbreParams {
    pub fn fmt_source(&self, v: f64) -> String {
        one_of(&SOURCES, v)
    }
    pub fn fmt_octave(&self, v: f64) -> String {
        one_of(&OCTAVES, v)
    }
    pub fn fmt_pace(&self, v: f64) -> String {
        one_of(&PACES, v)
    }
    pub fn fmt_part(&self, v: f64) -> String {
        format!("{:.0}%", 100.0 * v)
    }
    pub fn fmt_both(&self, v: f64) -> String {
        signed(100.0 * v, "%", 0)
    }
    pub fn fmt_db(&self, v: f64) -> String {
        signed(v, " dB", 0)
    }
    pub fn fmt_volume(&self, v: f64) -> String {
        signed(v, " dB", 1)
    }
    pub fn fmt_air(&self, v: f64) -> String {
        signed(v, " dB", 0)
    }
    pub fn fmt_tone(&self, v: f64) -> String {
        signed(v, " dB", 1)
    }
    pub fn fmt_size(&self, v: f64) -> String {
        signed(v, " st", 1)
    }

    pub fn settings(&self) -> Settings {
        let stage = self.pupil.stage();
        Settings {
            pace: if self.pace.value() == 0 { Pace::Live } else { Pace::Studio },
            shift: match self.octave.value() {
                0 => Shift::Auto,
                n => Shift::By(n as i8 - 3),
            },
            snap: self.snap.value(),
            force: self.force.value(),
            gate: self.gate.value(),
            air: self.air.value(),
            breath: self.words.value(),
            tone: self.tone.value(),
            // A larger size is a larger body, which is a lower one.
            size: -self.size.value() / 12.0,
            life: self.life.value(),
            width: self.width.value(),
            refine: self.net.value(),
            mix: self.mix.value(),
            gain: amp(self.volume.value()),
            // Whoever teaches wants to hear himself, not his pupil.
            open: stage.ears() && self.source.value() == 0,
        }
    }
}

/// Audio thread to picture, lock-free.
pub struct UiShared {
    pub oct: AtomicU32,
    pub voiced: AtomicU32,
    pub force: AtomicU32,
    pub loud: AtomicU32,
    pub shift: AtomicU32,
    pub sound: [AtomicU32; OUT],
    /// Peaks: main input, sidechain, output.
    pub peak: [AtomicU32; 3],
}

impl Default for UiShared {
    fn default() -> Self {
        let n = |v: f32| AtomicU32::new(v.to_bits());
        Self { oct: n(8.0), voiced: n(0.0), force: n(0.0), loud: n(-90.0), shift: n(0.0), sound: std::array::from_fn(|_| n(-120.0)), peak: [n(0.0), n(0.0), n(0.0)] }
    }
}

impl UiShared {
    pub fn publish(&self, s: &Show) {
        for (a, v) in [(&self.oct, s.oct), (&self.voiced, s.voiced), (&self.force, s.force), (&self.loud, s.loud), (&self.shift, s.shift)] {
            store_f32(a, v);
        }
        self.sound.iter().zip(s.sound).for_each(|(a, v)| store_f32(a, v));
    }
}

#[inline]
pub fn store_f32(a: &AtomicU32, v: f32) {
    a.store(v.to_bits(), Ordering::Relaxed);
}

#[inline]
pub fn load_f32(a: &AtomicU32) -> f32 {
    f32::from_bits(a.load(Ordering::Relaxed))
}

/// Leave the louder of the two; the picture takes it away.
#[inline]
pub fn raise_f32(a: &AtomicU32, v: f32) {
    if v > load_f32(a) {
        store_f32(a, v);
    }
}

#[inline]
pub fn take_f32(a: &AtomicU32) -> f32 {
    f32::from_bits(a.swap(0, Ordering::Relaxed))
}
