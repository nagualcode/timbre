//! No host, no window: learns from some files, plays another through it.
//!
//!     tonbau-render learn out.tonbau [first=seconds] a.wav b.wav …
//!     tonbau-render play  a.tonbau in.wav out.wav [key=value …]
//!     tonbau-render bench
//!     tonbau-render listen in.wav
//!     tonbau-render frames in.wav

use std::sync::Arc;
use tonbau::dsp::engine::{Engine, Pace, Settings, Shift};
use tonbau::learn::{fit, hear::*};
use tonbau::model::Model;

fn learn(out: &str, files: &[String]) {
    // `first=4`: only the first four seconds of every file.
    let first = files.iter().find_map(|f| f.strip_prefix("first=")).and_then(|v| v.parse::<f32>().ok());
    let (mut l, mut h) = (Lesson::default(), Hearing::default());
    let t = std::time::Instant::now();
    let mut secs = 0.0;
    for f in files.iter().filter(|f| !f.starts_with("first=")) {
        let (mut x, fs) = tonbau::file::load(f.as_ref()).unwrap_or_else(|e| panic!("{f}: {e}"));
        if let Some(n) = first {
            let start = x.iter().position(|v| v.abs() > 0.003).unwrap_or(0).saturating_sub(2000);
            x.drain(..start);
            x.truncate((n * fs) as usize);
        }
        let x = tonbau::file::resample(&x, fs, RATE);
        secs += x.len() as f32 / RATE;
        h.hear(&x, 0, x.len(), &mut l, |_| true);
    }
    let heard = t.elapsed().as_secs_f32();
    let mut m = fit::fit(&l, false, |_| true).expect("nothing to learn");
    m.name = std::path::Path::new(out).file_stem().unwrap().to_string_lossy().into_owned();
    let b = m.write();
    std::fs::write(out, &b).expect("write");
    println!(
        "{}: {:?}, {secs:.1} s of sound, {:.1} s of notes, heard in {heard:.2} s, learned in {:.2} s; {:.0} to {:.0} Hz, {:.0} to {:.0} dB; misses {:.2} dB by map, {:.2} dB with net; {} bytes",
        m.name,
        m.kind,
        l.voiced(),
        t.elapsed().as_secs_f32() - heard,
        m.low.exp2(),
        m.high.exp2(),
        m.soft,
        m.hard,
        m.miss_map,
        m.miss_net,
        b.len()
    );
}

fn play(model: &str, input: &str, output: &str, sets: &[String]) {
    let m = Model::read(&std::fs::read(model).expect("model")).expect("not a model");
    let (x, fs) = tonbau::file::load(input.as_ref()).expect("input");
    let mut s = Settings { pace: Pace::Studio, ..Settings::default() };
    let mut chunk = 256;
    for a in sets {
        let (k, v) = a.split_once('=').expect("key=value");
        let n = || v.parse::<f32>().expect("number");
        match k {
            "pace" => s.pace = if v == "live" { Pace::Live } else { Pace::Studio },
            "shift" => s.shift = Shift::By(n() as i8),
            "snap" => s.snap = n(),
            "force" => s.force = n(),
            "gate" => s.gate = n(),
            "air" => s.air = n(),
            "breath" => s.breath = n(),
            "tone" => s.tone = n(),
            "size" => s.size = n() / 12.0,
            "life" => s.life = n(),
            "refine" => s.refine = n() > 0.5,
            "mix" => s.mix = n(),
            "chunk" => chunk = n() as usize,
            _ => panic!("unknown: {k}"),
        }
    }
    let mut e = Engine::new(f64::from(fs));
    e.learn(Arc::new(m));
    let t = std::time::Instant::now();
    let (mut l, mut r) = (x.clone(), x.clone());
    l.resize(x.len() + 4096, 0.0);
    r.resize(x.len() + 4096, 0.0);
    for (a, b) in l.chunks_mut(chunk).zip(r.chunks_mut(chunk)) {
        e.process(&s, a, b);
    }
    let took = t.elapsed().as_secs_f32();
    let cut = e.latency();
    let spec = hound::WavSpec { channels: 2, sample_rate: fs as u32, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(output, spec).expect("wav");
    let mut peak = 0.0f32;
    for (a, b) in l[cut..].iter().zip(&r[cut..]).take(x.len()) {
        for v in [a, b] {
            peak = peak.max(v.abs());
            w.write_sample((v.clamp(-1.0, 1.0) * 8_388_607.0) as i32).expect("write");
        }
    }
    w.finalize().expect("write");
    println!("{output}: peak {:.1} dBFS, {:.0} times real time, {} samples late", 20.0 * peak.log10(), x.len() as f32 / fs / took, cut);
}

/// Everything the pupil notices, moment by moment, for looking at elsewhere.
fn frames(input: &str) {
    let (x, fs) = tonbau::file::load(input.as_ref()).expect("input");
    let (mut l, mut h) = (Lesson::default(), Hearing::default());
    let x = tonbau::file::resample(&x, fs, RATE);
    h.hear(&x, 0, x.len(), &mut l, |_| true);
    if std::env::var("BRIEF").is_ok() {
        let mut p: Vec<f32> = l.frames.iter().map(|f| f.pure).collect();
        p.sort_unstable_by(f32::total_cmp);
        println!(
            "{input}: {:.1} s of notes in {:.1} s; pure {:.2} {:.2} {:.2}; tonal {:.2}",
            l.voiced(),
            l.sounding,
            p.get(p.len() / 10).unwrap_or(&0.0),
            p.get(p.len() / 2).unwrap_or(&0.0),
            p.get(p.len() * 9 / 10).unwrap_or(&0.0),
            l.colours.iter().map(|c| c.tonal).sum::<f32>() / l.colours.len().max(1) as f32
        );
        return;
    }
    for f in &l.frames {
        print!("{} {} {} {} {} {}", f.block, f.oct, f.loud, f.sure, f.gesture[0], f.gesture[1]);
        f.noise.iter().chain(f.harm.iter().chain(std::iter::repeat(&-120.0)).take(40)).for_each(|v| print!(" {v:.2}"));
        println!();
    }
}

/// LEARN, some twenty times faster than anybody plays.
fn listen(input: &str) {
    let (x, fs) = tonbau::file::load(input.as_ref()).expect("input");
    let p = tonbau::learn::teacher::Pupil::default();
    p.rate(fs);
    p.listen("heard");
    let mut used = 0;
    let mut shown = 0;
    for c in x.chunks(4096) {
        p.hear(c.iter().copied());
        std::thread::sleep(std::time::Duration::from_secs_f32(4096.0 / fs / 20.0));
        if !p.stage().ears() {
            break;
        }
        used += c.len();
        let q = (p.progress() * 10.0) as i32;
        if q != shown {
            shown = q;
            print!("{:.1} s: {:.0} %  ", used as f32 / fs, 100.0 * p.progress());
        }
    }
    let t = std::time::Instant::now();
    while p.stage().busy() {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let m = p.now();
    println!(
        "\n  done after {:.1} s of {:.1} s ({:.1} s of use), thought for {:.2} s: {:?} {:.0} to {:.0} Hz, misses {:.1} -> {:.1} dB {:?}",
        used as f32 / fs,
        x.len() as f32 / fs,
        m.heard,
        t.elapsed().as_secs_f32(),
        m.kind,
        m.low.exp2(),
        m.high.exp2(),
        m.miss_map,
        m.miss_net,
        p.trouble()
    );
}

/// Somebody who sings one long note, for as long as it takes to be sure; and
/// how long it takes to learn from him.
fn bench() {
    let fs = 48_000.0f32;
    let mut ph = 0.0f64;
    let song: Vec<f32> = (0..(20.0 * fs) as usize)
        .map(|i| {
            let t = i as f32 / fs;
            ph += f64::from(220.0 * (0.03 * (34.5 * t).sin() + 0.25 * (0.8 * t).sin()).exp2() / fs);
            (1..24).map(|k| 0.1 / k as f32 * (std::f64::consts::TAU * (f64::from(k) * ph).fract()).sin() as f32).sum()
        })
        .collect();
    for (what, pace, x) in [("singing, live", Pace::Live, song.clone()), ("singing, studio", Pace::Studio, song.clone()), ("nobody", Pace::Live, vec![0.0; song.len()])] {
        let least = (0..3)
            .map(|_| {
                let mut e = Engine::new(f64::from(fs));
                e.learn(tonbau::library::factory()[0].clone());
                let s = Settings { pace, ..Settings::default() };
                let (mut l, mut r) = (x.clone(), x.clone());
                let t = std::time::Instant::now();
                l.chunks_mut(128).zip(r.chunks_mut(128)).for_each(|(a, b)| e.process(&s, a, b));
                t.elapsed().as_secs_f32()
            })
            .fold(f32::MAX, f32::min);
        println!("{what:18} {:7.0} times real time", 20.0 / least);
    }
    let (mut l, mut h) = (Lesson::default(), Hearing::default());
    let t = std::time::Instant::now();
    h.hear(&song, 0, song.len(), &mut l, |_| true);
    let heard = t.elapsed().as_secs_f32();
    fit::fit(&l, false, |_| true);
    println!("learning from 20 s {:7.2} s to listen, {:.2} s to think", heard, t.elapsed().as_secs_f32() - heard);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["learn", out, _, ..] => learn(out, &args[2..]),
        ["play", m, i, o, ..] => play(m, i, o, &args[4..]),
        ["bench"] => bench(),
        ["frames", i] => frames(i),
        ["listen", i] => listen(i),
        _ => {
            eprintln!("tonbau-render learn <out.tonbau> [first=seconds] <file …> | play <a.tonbau> <in> <out.wav> [key=value …] | listen <in> | frames <in> | bench");
            std::process::exit(2);
        }
    }
}
