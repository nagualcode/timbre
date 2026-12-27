# timbre

An effect that learns the sound of one thing and gives it to another. Play it a violin, then sing: what comes out is the violin, on your notes, as loud as you are. It learns inside the plug-in, in seconds, from anything it can hear or from a file. AU, VST3, CLAP and standalone, for macOS (Apple Silicon and Intel), Windows and Linux (x86_64).

<a class="bmc" href="https://buymeacoffee.com/jardimsonoro" rel="noopener">
    <img src="https://cdn.buymeacoffee.com/buttons/v2/default-yellow.png" alt="Buy Me a Coffee" width="217" height="60" loading="lazy">
</a>

![timbre](docs/screenshot.png)

**This file is for whoever maintains the code.** Elsewhere:

| | |
|---|---|
| Installing it, teaching it, every control | [docs/MANUAL.md](docs/MANUAL.md) |
| How it works, what was measured, what was not | [docs/CIRCUIT.md](docs/CIRCUIT.md) |
| What is missing | [ROADMAP.md](ROADMAP.md) |

## Build, test, run

Rust stable (edition 2024) and [truce](https://crates.io/crates/truce) 6.3, which wraps the plug-in formats, the parameters and the window. On Linux also:

```sh
sudo apt-get install pkg-config libasound2-dev libjack-jackd2-dev \
  libx11-dev libxcursor-dev libxrandr-dev libxi-dev \
  libxcb1-dev libxcb-icccm4-dev libxcb-dri2-0-dev libxcb-xfixes0-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libgl1-mesa-dev libglu1-mesa-dev \
  libfontconfig1-dev libfreetype6-dev libwayland-dev
```

```sh
# Tests, with the checker that fails on any allocation in the audio thread
cargo test --release --lib --no-default-features --features rt-paranoid
# Pictures of the editor, into docs/ and target/sizes/ (look at all of them)
cargo test --release --lib --no-default-features screenshot -- --ignored

# The plug-in, into target/bundles
cargo install cargo-truce --version 6.3.0
cargo truce build --vst3 --clap            # macOS: --au2 as well

# Standalone, with the microphone on
cargo run --release --no-default-features --features standalone --bin timbre-standalone -- --input-enabled on

# No host at all
R="cargo run --release --no-default-features --bin timbre-render --"
$R learn violin.timbre a.wav b.wav …       # some recordings into one sound
$R play violin.timbre voice.wav out.wav    # and a voice through it
$R listen take.wav                         # LEARN: when does it think it knows?
$R bench
```

Always test in release mode.

## What is where

```
src/
  lib.rs            the plug-in: buses, host blocks, what the editor gets to see
  params.rs         the 15 parameters; UiShared
  model.rs          what is learned: map, body, net, life. Start here
  library.rs        the factory's sounds, compiled in (factory_files.rs: generated), and the player's folder
  file.rs           reading sound files, changing their rate
  denormals.rs      flush-to-zero while the audio thread is ours
  dsp/
    pitch.rs        how high is it? A normalised cross-correlation
    path.rs         … and is it still the same note? A Viterbi search that answers a little late
    loud.rs         loudness, after ITU-R BS.1770
    ear.rs          the three together, following the player
    gesture.rs      when a note began, and which way its loudness is going
    voice.rs        up to 160 harmonics and noise in twenty bands
    engine.rs       everything in its order, and in time
  learn/
    hear.rs         takes a recording apart, five milliseconds at a time
    fit.rs          finds the map and the body
    train.rs        teaches the net, and examines it
    teacher.rs      the thread that does this while somebody plays; the way to the audio thread and back
  ui/               see ui/mod.rs
  bin/render.rs     no host, no window
tools/factory.sh    learns the factory sounds again
vendor/             two libraries with a change of ours each: see the note in either folder
```

## Threads

- **Audio.** Never allocates, frees, locks or waits. It leaves a copy of what it hears on a tape (`Pupil::hear`) and picks up finished models from a queue (`Pupil::fetch`); the old one goes back by another queue, for somebody else to throw away.
- **The pupil.** One thread, only while LEARN is on or a file is being read. It ends with the plug-in: `Drop` waits for it, because the library may be unloaded next.
- **The editor.** Reads atomics. A thread of its own wakes the window thirty times a second while something moves, and not at all while nothing does.
- **The question for a file.** One thread while the system's window is open. On Linux that window is a process of its own (kdialog or zenity).

## Sharp edges

- `Gesture` is used by the pupil and by the engine. Change it, and every sound learned before means something else: raise the version in `Model::write`.
- A model is written in hundredths of a decibel. `Model::read` refuses what it does not know; a project with an unknown sound keeps the one that is there.
- All bus layouts must have the same sidechain: an Audio Unit cannot have it in one and not in the other.
- Latency is told to the host and depends on the switch. Whatever is added to the path must be added to `late()` in `engine.rs`.
- Dropped files reach the editor as letters that no keyboard has: `vendor/baseview-truce/JARDIM.md`.

## The factory's sounds

Learned from [VSCO 2 Community Edition](https://github.com/sgossner/VSCO-2-CE) by Versilian Studios, which is in the public domain (CC0). No recording is in this repository: a sound is some five thousand numbers, 14 KB.

## Releases

`.github/workflows/release.yml` tests, builds, validates (pluginval 10, clap-validator, `auval -strict`) and packs on all three systems. A push to `rehearsal` does everything but publish; a tag `v1.2.3` publishes.

## Licence

MIT, see [LICENSE](LICENSE). The lettering is Jost, under the [SIL Open Font License](assets/timbre-lettering-OFL.txt).
