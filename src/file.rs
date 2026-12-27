//! Sound files: reading whatever people have, at the rate the pupil wants.

use std::path::Path;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// Endings of files that can be read.
pub const KINDS: [&str; 11] = ["wav", "aif", "aiff", "aifc", "flac", "mp3", "ogg", "oga", "m4a", "mp4", "aac"];
/// No lesson is longer than this, in seconds: what comes after is left out.
pub const LONGEST: f32 = 600.0;

/// One channel, and its rate.
pub fn load(path: &Path) -> Result<(Vec<f32>, f32), String> {
    let file = std::fs::File::open(path).map_err(|_| "That file cannot be opened.".to_owned())?;
    let mut hint = Hint::new();
    if let Some(e) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(e);
    }
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let unknown = || "That is not a sound file I can read.".to_owned();
    let mut format = symphonia::default::get_probe().format(&hint, stream, &FormatOptions::default(), &MetadataOptions::default()).map_err(|_| unknown())?.format;
    let track = format.tracks().iter().find(|t| t.codec_params.sample_rate.is_some()).ok_or_else(unknown)?;
    let (id, rate) = (track.id, track.codec_params.sample_rate.unwrap_or(48_000));
    let mut decoder = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default()).map_err(|_| unknown())?;
    let mut out = Vec::new();
    let mut buf: Option<SampleBuffer<f32>> = None;
    let most = (LONGEST * rate as f32) as usize;
    while out.len() < most {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(_) => break,
        };
        if packet.track_id() != id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(a) => {
                let spec = *a.spec();
                let n = spec.channels.count().max(1);
                if buf.as_ref().is_none_or(|b| b.capacity() < a.capacity() * n) {
                    buf = Some(SampleBuffer::new(a.capacity() as u64, spec));
                }
                let b = buf.as_mut().expect("just made");
                b.copy_interleaved_ref(a);
                out.extend(b.samples().chunks_exact(n).map(|c| c.iter().sum::<f32>() / n as f32).map(|v| if v.is_finite() { v } else { 0.0 }));
            }
            // A bad patch in the middle: go on after it.
            Err(Error::DecodeError(_)) => {}
            Err(_) => break,
        }
    }
    if out.is_empty() { Err("There is no sound in that file.".to_owned()) } else { Ok((out, rate as f32)) }
}

/// Another rate, by a windowed sinc. Not for the audio thread.
pub fn resample(x: &[f32], from: f32, to: f32) -> Vec<f32> {
    if (from - to).abs() < 0.5 {
        return x.to_vec();
    }
    let ratio = f64::from(from) / f64::from(to);
    let cut = (1.0 / ratio).min(1.0) * 0.96;
    let half = (24.0 / cut).ceil() as isize;
    const FINE: usize = 512;
    // The filter, from its middle outwards.
    let table: Vec<f32> = (0..=half as usize * FINE + FINE)
        .map(|i| {
            let t = i as f64 / FINE as f64;
            let u = t / (half as f64 + 1.0);
            let s = if t == 0.0 { cut } else { (std::f64::consts::PI * cut * t).sin() / (std::f64::consts::PI * t) };
            let p = std::f64::consts::PI * u;
            (s * (0.42 + 0.5 * p.cos() + 0.08 * (2.0 * p).cos())) as f32
        })
        .collect();
    let n = (x.len() as f64 / ratio) as usize;
    (0..n)
        .map(|i| {
            let at = i as f64 * ratio;
            let mid = at.floor() as isize;
            (mid - half..=mid + half + 1).filter(|j| *j >= 0 && (*j as usize) < x.len()).map(|j| x[j as usize] * table[(((j as f64 - at).abs() * FINE as f64 + 0.5) as usize).min(table.len() - 1)]).sum()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_rate_is_the_same_sound() {
        let tone = |fs: f32| -> Vec<f32> { (0..(fs * 0.5) as usize).map(|i| (std::f64::consts::TAU * 1000.0 * i as f64 / f64::from(fs)).sin() as f32).collect() };
        for fs in [22_050.0f32, 44_100.0, 96_000.0] {
            let got = resample(&tone(fs), fs, 48_000.0);
            let want = tone(48_000.0);
            let e = got[2000..20_000].iter().zip(&want[2000..]).map(|(a, b)| (a - b).powi(2)).sum::<f32>() / 18_000.0;
            assert!(e.sqrt() < 1e-3, "{fs}: {}", e.sqrt());
        }
    }
}
