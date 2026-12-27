# Timbre, the manual

*Parrots have done this for a long time. They need longer, and they bite.*

This is for whoever plays it. How it works, what was measured and what was not is in the [engineering record](CIRCUIT.md).

![Timbre](screenshot.png)

## What is it, exactly?

An effect with one idea: it learns what one thing sounds like, and then speaks with that voice whenever you do.

From the thing it learns, it keeps how strong each harmonic is and how much breath, bow or air there is, for every note and every degree of force that it has heard. From you it keeps the pitch and the loudness, and forgets the rest. Your vibrato stays. Your glides stay. The way you lean into a note stays. The fact that you are not a violin is what goes.

It learns on your computer, inside the plug-in, in a second or two. Nothing is sent anywhere. There is nobody there to send it to.

## Installing

| System | What to do |
|---|---|
| macOS | Unzip and run `./install.sh`, or copy `Timbre.component`, `.vst3` and `.clap` into `~/Library/Audio/Plug-Ins/Components`, `/VST3` and `/CLAP`. The plug-ins are not notarised; the script takes care of that, and by hand it is `xattr -cr` on each of them |
| Windows | Copy `Timbre.vst3` to `C:\Program Files\Common Files\VST3`, or `Timbre.clap` to `C:\Program Files\Common Files\CLAP` |
| Linux | Copy `Timbre.vst3` to `~/.vst3`, or `Timbre.clap` to `~/.clap`. For the file button there must be `zenity` or `kdialog` |

It is an audio effect: it goes on an audio track, not on a MIDI one. In Ableton Live: Plug-ins → Jardim Sonoro → Timbre.

## First lesson (in two minutes)

1. Put it on a track with a voice, or arm the track and use a microphone. **Use headphones**, or it will hear itself and learn that.
2. Sing. It knows a violin from the start, so you are one.
3. Press **LEARN** and play it something else: an instrument, a kettle, your neighbour. While it listens you hear the thing as it is.
4. It says how it is getting on. The field on the right fills with stars, one for every place it has heard: pitches from left to right, force from bottom to top.
5. When nothing you play surprises it any more, it says **GOT IT**, and from then on you are that. If you stop playing, it takes the hint and makes do with what it has. If you are in a hurry, press again.

## Teaching it well

| Do | Because |
|---|---|
| Play different notes, low and high | It guesses between notes and beyond them, but a guess is a guess |
| Play softly and loudly | Loud is not the same as soft turned up. It will know the difference if you show it |
| Ten to thirty seconds | After about six it may be content. A minute is more than it needs |
| A dry sound | It cannot tell a room from an instrument. Teach it a cathedral and you will sing one |
| One note at a time | It follows one line. Chords teach it a colour, not an instrument |

**From another track:** choose *sidechain* under the red button and send it the other track (in Live, the Sidechain box in the plug-in's title bar; in Logic, the Side Chain menu). You can go on singing meanwhile.

**From a file:** *load a file*, or drop one on the window (macOS and Windows). WAV, AIFF, FLAC, MP3, OGG, M4A, up to ten minutes; of long ones it hears excerpts from all over.

**From rain, drums, a crowd:** it does what it can. Where there are no notes to follow it learns the colour of the thing and lays it on yours. It says so under the field, which then is grey.

The tray with the arrow at the top keeps a sound under a name of your choice, for other projects. The one in use is part of the project in any case.

## The field

Every star is the sound at one pitch and one force. The ray at the top is the first harmonic; the others follow clockwise. A clarinet has gaps where the even ones should be. A flute has little but the first. The colour of the field is the colour of the sound: dark ones are blue, bright ones go to brick and plum.

The large flower is what is being played now, and where. The dots around it are noise.

## The controls

Drag up and down; Shift is finer; a double click goes back. The picture inside each ring shows what it does.

| | |
|---|---|
| **Octave** | How far the sound is from your voice. *Auto* puts you where the learned thing is at home, and changes its mind only when you pause |
| **Snap** | Pulls you to the nearest semitone. At 0 you are as you are. Vibrato survives it |
| **Force** | How hard the thing is played for your loudness. Up: brighter, pushed. Your level stays the same |
| **Gate** | What is softer than this is not a note |
| **Tone** | Darker or brighter, by so many decibels per octave |
| **Size** | The body of the thing, built smaller or larger, while the notes stay |
| **Air** | More or less breath, bow and hiss |
| **Words** | What becomes of your consonants: noise of its own kind. At 0 it swallows them |
| **Life** | How much each harmonic wanders on its own. At 0 it holds still, and one hears that nobody is there |
| **Net** | A small network that has learned how notes begin and swell. Off, you hear only the map. Try both |
| **Width** | How wide the noise is. The notes stay in the middle |
| **Mix** | You, and it. In the middle, a duet |
| **Volume** | How loud it leaves |
| **Latency** | *Live*: 11 ms, for singing into it. *Studio*: 27 ms, for what is recorded already; beginnings are cleaner. The host knows, and moves everything back into place |

## Questions occasionally asked

**It does not say words.** No. It is a violin.

**I sang a chord with my flatmates.** It picked one of you. There may be trouble.

**It jumps an octave now and then.** Then your voice is rough there, or there is something else in the microphone. *Studio* makes it think longer. Raising the *Gate* helps with rooms.

**The piano sounds like a piano that has been to an organ school.** It learned that a piano is bright when loud and dull when soft, and you hold your notes. Sing short ones.

**Can it learn my voice?** It can. Then play it a violin, and hear the violin sing you, without words. Teach it only voices whose owners agree.

**Which network is it?** One with 1944 weights. It fits into a short letter.
