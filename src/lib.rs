//! Timbre: an effect that learns the sound of one thing and gives it to
//! another. Play it a violin, then sing: what comes out is the violin.
//!
//! What is heard is taken apart into pitch, loudness, harmonics and noise.
//! From the thing to be learned [`learn`] makes a [`model`]: which harmonics
//! and how much noise belong to a note of this pitch and this force. From the
//! player only pitch and loudness are kept, and [`dsp`] plays the model with
//! them. This file maps parameters and buffers.

#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]

pub mod denormals;
pub mod dsp;
pub mod file;
pub mod learn;
pub mod library;
pub mod model;
pub mod params;
pub mod ui;

use dsp::engine::Engine;
use params::{TimbreParams, raise_f32};
use std::sync::Arc;
use truce::prelude::*;
use truce_core::bus::{BusLayout, ChannelConfig};

const MAX_CHUNK: usize = 512;

pub struct TimbreState {
    engine: Option<Engine>,
    left: Vec<f32>,
    right: Vec<f32>,
}

impl Default for TimbreState {
    fn default() -> Self {
        Self { engine: None, left: vec![0.0; MAX_CHUNK], right: vec![0.0; MAX_CHUNK] }
    }
}

pub struct Timbre;

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m: f32, v| m.max(v.abs()))
}

impl PluginLogic for Timbre {
    type Params = TimbreParams;
    type DspState = TimbreState;

    /// The sidechain is for learning from another track. (All layouts have
    /// the same one: an Audio Unit cannot change it.)
    fn bus_layouts() -> Vec<BusLayout> {
        [ChannelConfig::Stereo, ChannelConfig::Mono].map(|c| BusLayout::new().with_input("Main", c).with_sidechain_input("Teacher", ChannelConfig::Stereo).with_output("Main", c)).into()
    }

    fn reset(state: &mut Self::DspState, params: &Self::Params, config: &AudioConfig) {
        let fs = config.sample_rate as f32;
        if state.engine.as_ref().is_none_or(|e| (e.rate() - fs).abs() > 0.5) {
            state.engine = Some(Engine::new(config.sample_rate));
        } else if let Some(e) = state.engine.as_mut() {
            e.clear();
        }
        params.pupil.rate(fs);
        if let Some(e) = state.engine.as_mut() {
            e.learn(params.pupil.now());
            e.pace(params.settings().pace);
        }
    }

    fn latency(state: &Self::DspState) -> u32 {
        state.engine.as_ref().map_or(0, |e| e.latency() as u32)
    }

    fn tail(state: &Self::DspState) -> u32 {
        state.engine.as_ref().map_or(0, |e| 2 * e.latency() as u32)
    }

    fn process(state: &mut Self::DspState, params: &Self::Params, buffer: &mut AudioBuffer, _: &EventList, _: &mut ProcessContext) -> ProcessStatus {
        let _ftz = denormals::NoDenormals::new();
        let n = buffer.num_samples();
        let (ins, outs) = (buffer.num_input_channels(), buffer.num_output_channels());
        let Some(engine) = state.engine.as_mut() else { return ProcessStatus::Normal };
        if n == 0 || outs == 0 {
            return ProcessStatus::Normal;
        }
        if let Some(m) = params.pupil.fetch() {
            params.pupil.give_back(engine.learn(m));
        }
        let settings = params.settings();
        // The main bus is as wide as the output; what comes after it is the
        // sidechain.
        let main = outs.min(2);
        let side = (ins > main).then(|| (main, (main + 1).min(ins - 1)));
        let ui = &params.ui;
        if let Some((a, b)) = side {
            raise_f32(&ui.peak[1], peak(buffer.input(a)).max(peak(buffer.input(b))));
        }
        if params.pupil.stage().ears() {
            let from = if params.source.value() == 0 { Some((0, (main - 1).min(ins.saturating_sub(1)))) } else { side };
            if let Some((a, b)) = from.filter(|_| ins > 0) {
                params.pupil.hear(buffer.input(a).iter().zip(buffer.input(b)).map(|(a, b)| 0.5 * (a + b)));
            }
        }
        let mut done = 0;
        while done < n {
            let end = (done + MAX_CHUNK).min(n);
            let len = end - done;
            let (left, right) = (&mut state.left[..len], &mut state.right[..len]);
            if ins == 0 {
                left.fill(0.0);
                right.fill(0.0);
            } else {
                left.copy_from_slice(&buffer.input(0)[done..end]);
                right.copy_from_slice(&buffer.input((main - 1).min(ins - 1))[done..end]);
            }
            raise_f32(&ui.peak[0], peak(left).max(peak(right)));
            engine.process(&settings, left, right);
            raise_f32(&ui.peak[2], peak(left).max(peak(right)));
            if outs >= 2 {
                buffer.output(0)[done..end].copy_from_slice(left);
                buffer.output(1)[done..end].copy_from_slice(right);
            } else {
                buffer.output(0)[done..end].iter_mut().zip(left.iter().zip(right.iter())).for_each(|(o, (l, r))| *o = 0.5 * (l + r));
            }
            done = end;
        }
        ui.publish(engine.show());
        ProcessStatus::Normal
    }

    fn editor(params: Arc<Self::Params>) -> Box<dyn Editor> {
        ui::editor(params)
    }
}

truce::plugin! {
    logic: Timbre,
    params: TimbreParams,
}

// Makes the allocation gate real under `--features rt-paranoid`; expands to
// nothing in shipped builds.
truce::enable_rt_paranoid!();

#[cfg(test)]
mod tests;
