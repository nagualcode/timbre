# TonBau, the engineering record

What it is made of, where the numbers come from, and what nobody has checked. Marks: **measured** on recordings, **derived** on paper, **chosen** by judgement.

## The idea

A sound that can be sung with is described by a pitch, a loudness, the strength of its harmonics and the density of its noise. The first two come from the player, the last two from the thing learned. This is spectral modelling synthesis with the control curves supplied by a model, as in *DDSP: Differentiable Digital Signal Processing* (Engel and others, 2020). The difference is how the model is found. There, a network of some millions of weights is trained through the synthesiser for hours. Here the harmonics and the noise are *measured* first, every five milliseconds, and the model only has to explain those measurements. That is a least-squares problem and a very small regression, and takes about a second.

## What is learned (`model.rs`)

Everything is in dB against the loudness of the moment, and is added up:

| Part | Size | What it is |
|---|---|---|
| Map | 16 pitches × 6 forces × 48 | 28 nodes over the harmonics (1 to 16 singly, then in groups up to 160) and 20 bands of noise |
| Body | 206 | What depends on frequency and not on the number of the harmonic, in quarter tones |
| Net | 5 → 24 → 24 → 48, 1944 weights | Corrects the map by pitch, force, slope of the loudness and age of the note |
| Life | 28 | How much each node wanders |
| Phase | 64 | Where harmonics are when the first one starts |

14 KB as written into the project.

## Taking a recording apart (`learn/hear.rs`)

1. Pitch by normalised cross-correlation over two periods (at least 4.5 ms), six guesses per moment, and a Viterbi path through them.
2. A few periods around each moment are resampled, with the slope of the pitch taken into account, so that one period has 2ⁿ samples. Harmonics then fall on lines of the spectrum, where the Hann window of all others is zero. Pitch is corrected twice by comparing phases one period apart.
3. Noise is read between the lines from a window twice as long: the middle one of three places in every gap.

**Measured**, on synthetic tones with vibrato of ±24 cents, 70 to 1800 Hz: pitch within 4 cents, harmonics within 0.6 dB, noise within 4.5 dB (test `it_finds_what_was_put_in`). On 118 single notes of ten instruments: 0.5 % of all moments more than a semitone away from the note.

## Fitting (`learn/fit.rs`)

Map and body take turns, five times, by regularised least squares. Moments that say the same share their weight; beginnings and swells count little (they are for the net); outliers in the noise count little. Where nothing was heard the map leans on its neighbours and on a habit, **chosen**: up to 3 dB per octave brighter from soft to loud, and 5 dB less noise.

Without notes to follow (less than 0.35 s, or less than a quarter of what sounds, in which 85 % of the power is in harmonics) only the outline of the spectrum is learned, by force.

## The net (`learn/train.rs`)

Adam, Huber loss, moments at the beginning of a note count six times. The lesson is divided into four; each quarter is hidden in turn, and what is missed there decides how long to train, and how far to trust the net for harmonics and for noise. If it is not at least 1 % better on what it has not seen, there is no net.

**Measured** error on hidden moments, root of the mean square in dB, beginnings weighted:

| Sound | Map and body | With the net |
|---|---|---|
| Violin | 5.0 | 4.6 |
| Clarinet | 5.1 | 4.3 |
| Bassoon | 5.9 | 5.0 |
| Harp | 7.0 | 5.6 |
| Marimba | 7.5 | 5.8 |

Most of what remains is real trembling and the rooms of the recordings, which no function of pitch and force can explain. What the net adds is mostly the noise at the beginning of notes; on held notes it makes little difference. (Measured apart in an earlier version, which did not yet favour beginnings: noise there 10.2 → 7.8 dB for the violin and 10.5 → 6.4 dB for the clarinet, held harmonics 5.0 → 4.9 and 4.5 → 4.5.)

## When has it understood? (`learn/teacher.rs`)

Each 1.5 s of new sound is compared with what the sketch made without it expects. If it is no more wrong than about what it has seen (1.3 times, plus 0.5 dB) twice in a row, and there have been six seconds of notes, it knows. Otherwise after 40 s, or three seconds after the player has stopped. All **chosen**.

## Following and playing (`dsp/`)

Every 128 samples at 44.1 and 48 kHz. Live: 512 samples late, Studio: 1280. The answer is taken from the path at the moment in question, so it is always equally late.

Loudness is K-weighted, over whole periods. The model's harmonics and noise are added up with the same weighting on paper and scaled to it, so what comes out is as loud as what went in, whatever the sound. Force is loudness against how the player usually is (up in 0.35 s, down in 14 s, **chosen**).

**Measured**, real voices from the test sounds of [sms-tools](https://github.com/MTG/sms-tools-materials) (not in this repository), through the violin:

| | |
|---|---|
| Median pitch, out against in | 0.1 to 1.4 cents apart, on four sung or played phrases |
| Loudness curve, out against in | correlation 0.98 to 0.99 |
| Distance of the first 20 harmonics from the real instrument at that pitch | the voice itself: 8 to 15 dB. What comes out: 2 to 8 dB (violin 1.7 and 2.6, flute 2.9, clarinet 2.8 and 5.8, oboe 3.8 and 4.3, trumpet 4.8 and 8.2) |

The factory's sounds were learned from the same notes they are compared with here; the voices were not known to them.

## Speed

One core of a Xeon at 2.1 GHz, 48 kHz: singing, 75 times real time (1.3 % of the core); at rest, 1000 times. Learning from 20 s: 0.6 s to take it apart, 0.5 s to think.

## Not checked

- Nobody has listened to it yet but the instruments above. Whether it is *beautiful* is not in any of these tables.
- Speech as a player: consonants and creaking voices upset the pitch more than singing does.
- Dropping files was tried by the tests as far as the editor; the last step, from the system's window to it, only on paper.
