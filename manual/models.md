# Models

A **model** is what makes a part's sound: one of 23 ways to generate it, from
plain oscillators to drums. Pick one with `model`. Without it a part plays
`synth.VA`.

This game plays the models one after another. Press right for the next one and
`BTN1` to hear it again:

```lua
Models = {
  "VA", "WAVESHAPING", "FM2", "FORMANT", "ADDITIVE", "WAVETABLE", "CHORDS",
  "SPEECH", "VA_VCF", "PHASE_DISTORTION", "WAVE_TERRAIN", "STRING_MACHINE",
  "CHIPTUNE", "SWARM", "FILTERED_NOISE", "PARTICLE", "STRING", "MODAL",
  "BASS_DRUM", "SNARE", "HI_HAT", "RIDE", "SIX_OP",
}

function _init()
  State = { index = 1 }
end

function _update()
  local next_one = input.pressed(input.RIGHT)
  if next_one then
    State.index = State.index % #Models + 1
  end
  if next_one or input.pressed(input.BTN1) then
    synth.sfx({ model = synth[Models[State.index]], freq = 220,
                harmonics = 0.5, timbre = 0.3, morph = 0.6, decay = 600 })
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("synth." .. Models[State.index], 10, 10, gfx.COLOR_WHITE)
end
```

Every model has the same three controls, `harmonics`, `timbre` and `morph`,
`0..1` each (default `0.5`). They mean something different on each model. Every
model also has a second output, which `aux` blends in (see
[Tone](synth.md#tone)). An LFO or an envelope on a control brings most models to
life: see [Modulators](synth.md#modulators).

The models come from Mutable Instruments Plaits, except `synth.RIDE`, which is
nekomata's own. How loud each one plays is [at the
end](#how-loud-each-model-is).

## Held models

These sound for as long as their envelope lets them.

### `synth.VA`: virtual analog

Two classic oscillators mixed. In tune everywhere.

- `timbre` brings in a square: a thin pulse, then an even square, then a square
  hard-synced for a tearing, vocal edge.
- `morph` shapes the other oscillator, from a triangle at `0` through notched
  saws. Toward `1` it fades out and leaves the square.
- `harmonics` detunes the other oscillator: in unison at `0.5`, then up or down
  through a fifth, an octave, and an octave and a fifth, to two octaves.
- `aux` is two hard-synced oscillators.

Keep `timbre` below `0.5` for clean pulses (around `0.3` is hollow and reedy),
and above `0.6` for sync leads. A slow LFO on `timbre` is pulse-width
modulation.

### `synth.WAVESHAPING`: folded triangle

A triangle bent by a waveshaper, then folded back on itself, for hollow to
metallic tones. In tune.

- `harmonics` picks the waveshaper's curve: a straight line at `0.5`, rounder or
  bumpier on either side.
- `timbre` folds harder, for more overtones: gentle below `0.3`, growling from
  `0.4` to `0.6`, glassy and metallic above.
- `morph` skews the triangle toward a ramp.
- `aux` folds a sine, in another way.

An envelope on `timbre` makes a fold that opens on the attack and settles.

### `synth.FM2`: two-operator FM

One sine bends the phase of another, for bells, electric pianos and basses.

- `harmonics` sets the frequency ratio between them, and stays longer on musical
  ratios. Only whole ratios sit still: around `0.23` it is 1:1 (like a saw),
  around `0.47` it is 2:1 (hollow, like a clarinet). Just above each (`0.25`,
  `0.5`) a slightly detuned ratio beats against the note and sounds a few cents
  sharp.
- `timbre` sets how far the phase bends: `0.2` to `0.5` for keys and basses,
  above `0.6` for bells and clangs.
- `morph` adds feedback, grittier below `0.5` and noisier above.
- `aux` is a sine an octave down, bent by the main sound.

An envelope on `timbre` that falls from the attack is the classic FM pluck.

### `synth.FORMANT`: vowel-like bursts

Short bursts of a sine, restarted on every cycle of the note. It sounds like a
vowel or a resonant filter.

- `timbre` sets the burst's frequency (the formant).
- `harmonics` sets the ratio of a second formant. Below `0.5` the plain note
  bleeds in.
- `morph` sets the shape of each burst.
- `aux` makes the formant in another way, with a synced sine.

A slow LFO on `timbre` makes it talk. Low notes play slightly sharp, about ten
cents at C2, so tune bass parts by ear.

### `synth.ADDITIVE`: sine harmonics

24 sine harmonics whose levels form a peak.

- `timbre` moves the peak up the harmonics.
- `morph` narrows the peak, from a broad spread to a single harmonic.
- `harmonics` adds ripples to it.
- `aux` is an organ, with eight harmonics like drawbars.

Keep `timbre` below `0.4` for a sound whose pitch is the note. A narrow peak
high up is heard as that harmonic, an octave or more above.

### `synth.WAVETABLE`: a grid of waves

Single-cycle waves in banks of 8 by 8, blended with their neighbours.

- `timbre` and `morph` pick a column and a row of the bank.
- `harmonics` picks the bank. Past the middle it goes back down the banks, and
  steps between waves instead of blending them.
- `aux` is the same sound at 5-bit resolution, for a lo-fi edge.

The first bank (`harmonics` below `0.25`) is soft, 6 dB or more quieter than
`synth.VA`. The banks from `0.3` up are brighter and louder. A slow LFO on
`morph` sweeps through the waves.

### `synth.CHORDS`: four-note chords

A chord on one note.

- `harmonics` picks the chord: octaves, fifth, sus4, minor, minor 7th, minor
  9th, minor 11th, 6/9, major 9th, major 7th, major.
- `timbre` picks its inversion.
- `morph` goes from organ through string machine to wavetables.
- `aux` is the root of the chord alone.

A chord has no single pitch. Use it for pads and stabs over a bass, with the
root as `freq`. An attack of tens of ms makes it a pad.

### `synth.SPEECH`: sung vowels

- `morph` picks the vowel.
- `timbre` shifts the formants, for a smaller or larger throat.
- `harmonics` picks how the voice is made: a filtered pulse at `0`, 8-bit sines
  in the style of SAM at `0.5`, and LPC at `1`, the technique of speaking toys,
  which starts each note on a short consonant.
- `aux` is the raw sound, before it is shaped into a vowel.

A slow LFO or an envelope on `morph` moves through the vowels over a note, which
makes it sound like singing. The SAM range is the quietest, whatever `timbre`
and `morph` are; LPC, from `harmonics = 0.7` up, is some 12 dB louder. To make a
SAM part louder, use `amp` and not the controls.

With `words` it speaks words instead: see [Speech and DX7
voices](speech-and-dx7.md#speaking-your-own-words).

### `synth.VA_VCF`: virtual analog with a filter

One oscillator, with a second one an octave down, through a resonant low-pass
filter that saturates when pushed. In tune.

- `timbre` opens the filter, which follows the note: at `0.2` it sits on the
  note, and each `0.1` more opens it an octave. `0.3` to `0.5` is usual for a
  bass or a lead.
- `harmonics` sets the resonance: none at `0.5`, more toward either end. Below
  `0.5` the filter is steeper (four poles), above it gentler but with a higher
  peak.
- `morph` goes from a saw at `0` to a square at `0.5` and a thin pulse at
  `0.75`, then widens it again. The lower oscillator comes in near either end.
- `aux` is the filter's high-pass.

An AHD envelope on `timbre` is the classic filter sweep.

### `synth.PHASE_DISTORTION`: like Casio's CZ synths

A sine read with a bent phase; a second oscillator does the bending. In tune.

- `harmonics` sets the second oscillator's pitch against the note, snapping to
  musical ratios.
- `timbre` sets how hard it bends, from a pure sine at `0` to a bright, resonant
  buzz.
- `morph` skews the bend's shape.
- `aux` lets the second oscillator run free, for clangorous, bell-like tones. On
  the main output it restarts on every cycle of the note, which sounds like a
  resonant filter sweeping.

An envelope on `timbre` is the CZ's filter sweep.

### `synth.WAVE_TERRAIN`: a circle over a landscape

A point travels in a circle over hills and valleys, and the height under it is
the sound. In tune.

- `harmonics` picks the landscape, and blends between neighbours: five smooth
  ones made of sines, then three made of wavetables. Those below about `0.6` are
  smooth and vocal.
- `timbre` sets the circle's size, from a small one (soft, almost a sine) to one
  across the whole landscape (rich and bright).
- `morph` slides the circle across the landscape, centred near `0.5`. A slow LFO
  on it makes the smooth landscapes shimmer.
- `aux` reads the heights through a sine, for a brighter, folded tone.

### `synth.STRING_MACHINE`: a 1970s string ensemble

A four-note chord of organ-like voices, each a mix of saws and squares an octave
apart, through a low-pass filter and a three-voice chorus.

- `harmonics` picks the chord: octaves, fifths, sus4, then minor and major
  chords up to elevenths.
- `morph` sets the mix, from bright saws (like strings) to squares (like an
  organ).
- `timbre` sets the filter's brightness. The chorus is strongest at either end
  of it, and off at `0.5`.
- `aux` is a different blend of the ensemble: the chord's notes alternate
  between the two outputs, like a stereo pair.

The lowest note of the chord is an octave above `freq`, so play it with
`transpose = -12` to land on the note. An attack of 100 ms or more and a long
release make the classic string pad.

### `synth.CHIPTUNE`: a game console's sound chip

A chord of square waves, each hard-synced to its note, over a 32-step triangle
bass.

- `harmonics` picks the chord, as for `synth.STRING_MACHINE`.
- `timbre` picks the voicing: each step raises the lowest note an octave.
- `morph` goes from thin pulses at `0` through plain squares at `0.5` to
  buzzing, vocal ones at `1`.
- `aux` is the bass alone, an octave below the note.

The chord is an octave above `freq`, as in `synth.STRING_MACHINE`.

## Noise models

Textures and effects, which follow `freq` only loosely.

### `synth.SWARM`: a cloud of saws

Eight saw voices scattered around the note, in short grains. Its pitch is a
cloud, never a clear note.

- `harmonics` spreads their pitches, from a unison chorus at `0` to a wide
  cluster.
- `timbre` sets how often new grains start, from a slow drift to a busy flutter.
- `morph` goes from short separate blips at `0` to long glides that overlap into
  one moving tone at `1`.
- `aux` plays the same grains as sines.

Each note starts all its grains together, in a burst that slows down. A slow
attack turns that into a pad.

### `synth.FILTERED_NOISE`: wind, surf, engines, steam

Noise through a resonant filter whose cutoff is the note.

- `timbre` sets the noise: slow random steps at `0`, then a gritty
  sample-and-hold buzz, then a smooth hiss toward `1`.
- `harmonics` turns the filter from low-pass at `0` through band-pass at `0.5`
  to high-pass at `1`. A slow LFO on it makes the wind gust.
- `morph` adds resonance, until the filter whistles at the note. From `0.6` up
  the whistle has a pitch you can play.
- `aux` runs the noise through two band-passes instead, the second up to two
  octaves from the note, as `harmonics` sets.

### `synth.PARTICLE`: crackle and rain

Random clicks, each ringing a filter tuned near the note.

- `timbre` sets how many: a sparse crackle at `0`, rain toward `1`.
- `harmonics` scatters each click's pitch around the note, up to four octaves.
- `morph` below `0.5` smears the clicks into a wash like a reverb, most at `0`.
  Above `0.5` it makes the filters ring longer, until each click is a tiny bell.
- `aux` is the bare clicks.

It is very quiet when sparse. With `timbre` at `0.8` and over, its level sits
with the other models.

## Struck models

Each note strikes these, and they fade out by themselves, like the instruments
they imitate. Give one no envelope (no `shape`, envelope times or `mods`), and
you hear its own decay:

- With `synth.sfx` it plays and ends by itself, once the sound has died away.
- `synth.stop` fades it out over a second.
- The model holds its note for a second at most, then releases it. Only
  `synth.SIX_OP` notices, with a voice that sustains: it goes into its release,
  so `synth.sfx({ model = synth.SIX_OP, dx7 = "brass" })` ends by itself. To
  hold it longer, give it an `ADSR`.
- An instrument file writes this envelope out, as an `ADSR` on `synth.LEVEL` with
  an `attack` and `decay` of `0`, a `sustain` of `1`, a `release` of `1000` and a
  [`model_gate`](synth.md#modulators) of `1000`. That last one releases the model
  after a second. Without it, a part with `mods` holds its model for as long as
  the note.
- A part that is never loud enough to hear (with `amp = 0`, for example) ends
  after that second too.

An envelope you do give still applies, so a short `decay` cuts the tail off. The
[low-pass gate](synth.md#tone) does nothing on these models.

### `synth.STRING`: a plucked string

- `harmonics` changes what the string is made of: a buzzing, sitar-like bridge
  below `0.25`, a plain string around it, then stiffer and more bell-like toward
  `1`, with a little roughness at the top.
- `timbre` brightens the pluck and the string.
- `morph` sets how long it rings. Near `1` it rings on.
- `aux` is the burst of noise that plucks it.

Three strings take turns, so a new note lets the last one keep ringing. It is in
tune with `harmonics` below about `0.3`. From `0.35` it goes flat (about 70
cents at `0.4`, more above), and from `0.7` the pitch is lost. It is quiet at
its defaults; with `timbre` and `morph` around `0.8` it is loud and in tune.

### `synth.MODAL`: a struck bar, plate or bell

- `harmonics` stretches the partials, from squeezed and wooden at `0` to wide
  and bell-like toward `1`. Around `0.3` it is in tune. From about `0.6` you
  can't hear a pitch.
- `timbre` brightens the strike.
- `morph` sets how long it rings, from a dull knock to a long chime.
- `aux` is the strike alone.

The strike peaks hard. From `timbre` of about `0.2` up, one note goes past full
scale (by 5 dB at the defaults), and the mix softly clips it. Keep `timbre` low,
or turn `amp` down.

### `synth.BASS_DRUM`: an 808 kick

- `harmonics` adds a punch to the attack, then past `0.5` drives it into
  distortion. Above `0.3` the punch raises the note by 20 to 100 cents. It also
  makes the kick louder: about 9 dB quieter than `synth.VA` at `0.2`, and as
  loud at `0.9`.
- `timbre` goes from a soft thump to a clicky kick.
- `morph` sets its decay, from a tight knock to a long boom.
- `aux` is a kick in the style of the 909: a swept sine with a click.

Its pitch is low: try a `freq` of 40 to 80 Hz.

### `synth.SNARE`: an 808 snare

- `harmonics` goes from all drum body at `0` to all noise at `1`. More noise is
  louder: `0.5` to `0.7` sits with the other models. Above `0.7` with a long
  `morph` it peaks past full scale.
- `timbre` tunes the body, from one deep mode to a brighter, ringing set of
  them.
- `morph` sets its decay.
- `aux` is a snare in the style of the 909.

It has no clear pitch. Tune the body with `freq` and `timbre` together.

### `synth.HI_HAT`: an 808 hi-hat

A metallic cluster of square waves.

- `harmonics` blends in plain noise, for a softer hat.
- `timbre` brightens it.
- `morph` opens it, from a closed tick at `0` to a long open hat. It changes the
  length far more than the level.
- `aux` is a harsher hat of ring-modulated oscillators, cut short once it falls
  to half its level.

It is the quietest drum. It is loudest with `harmonics` near `1` and a low
`timbre`, still a dB or two under the other drums.

### `synth.RIDE`: a ride cymbal

A stick's clear ping over a wash in three bands. The high bands fade first, so
it darkens as it rings.

- `harmonics` takes the wash from pure metal at `0` to noise at `1`.
- `timbre` goes from dark to bright.
- `morph` sets its decay, from a short choke at `0` to about four seconds at
  `1`.
- `aux` is the wash alone, so a little `aux` makes a washier ride.

`freq` tunes the ping and the metal: middle C is the ride's tip, a few notes
lower its bell. For a crash, play a recording with a [sample part](samples.md).

### `synth.SIX_OP`: a DX7 voice

6-op FM: six sine waves that bend each other's phase, arranged and shaped by a
DX7 voice. The `dx7` option picks it, see [Playing a DX7
voice](speech-and-dx7.md#playing-a-dx7-voice). In tune with every voice that
ships with nekomata.

- `harmonics` is how hard the note is struck. A voice made to respond to it gets
  louder and brighter toward `1`: `"e_piano"` plays about 9 dB louder at `0.9`
  than at `0.1`. Another voice sounds the same at any setting.
- `timbre` brightens the voice above `0.5` and darkens it below.
- `morph` makes its envelopes longer below `0.5` and shorter above.

## How loud each model is

Measured at middle C with `amp = 1`. A held model plays at its defaults with an
`ADSR` envelope at full sustain. A struck model plays at its defaults over its
own decay. RMS is in dB below full scale, without what is too low to hear. The last column is the **model init**:
what picking the model in the [instrument editor](instrument-editor.md) sets.

| Model                    | Own decay | RMS at defaults | Model init: harmonics, timbre, morph; level; modulators |
| ------------------------ | --------- | --------------- | ------------------------------------------------------- |
| `synth.VA`               | no        | -11.5           | 0.5, 0.3, 0.3; ADSR 5/150/0.08/300; LFO on timbre        |
| `synth.WAVESHAPING`      | no        | -12.7           | 0.3, 0.4, 0.3; ADSR 5/200/0.08/300; AHD on timbre        |
| `synth.FM2`              | no        | -11.2           | 0.47, 0.4, 0.5; ADSR 2/200/0.04/400; AHD on timbre       |
| `synth.FORMANT`          | no        | -13.9           | 0.5, 0.5, 0.5; ADSR 20/200/0.2/300; LFO on timbre        |
| `synth.ADDITIVE`         | no        | -15.7           | 0.1, 0.35, 0.4; ADSR 10/300/0.2/400; LFO on timbre       |
| `synth.WAVETABLE`        | no        | -18.0           | 0.3, 0.5, 0.6; ADSR 5/300/0.25/300; LFO on morph         |
| `synth.CHORDS`           | no        | -12.5           | 0.5, 0.4, 0.3; ADSR 15/400/0.4/500                       |
| `synth.SPEECH`           | no        | -20.8           | 0.5, 0.5, 0.3; ADSR 10/200/1/200; LFO on morph           |
| `synth.SWARM`            | no        | -14.8           | 0.4, 0.7, 0.6; ADSR 200/300/0.2/600                      |
| `synth.FILTERED_NOISE`   | no        | -13.4           | 0.5, 0.9, 0.6; ADSR 5/200/0.25/300; LFO on harmonics     |
| `synth.PARTICLE`         | no        | -31.8           | 0.3, 0.9, 0.7; ADSR 5/300/0.25/400                       |
| `synth.STRING`           | yes       | -29.6           | 0.2, 0.8, 0.8; its own decay                             |
| `synth.MODAL`            | yes       | -23.4           | 0.3, 0.1, 0.6; its own decay                             |
| `synth.BASS_DRUM`        | yes       | -24.2           | 0.2, 0.5, 0.7; its own decay                             |
| `synth.SNARE`            | yes       | -21.1           | 0.6, 0.5, 0.5; its own decay                             |
| `synth.HI_HAT`           | yes       | -23.5           | 0.9, 0.1, 0.8; its own decay                             |
| `synth.VA_VCF`           | no        | -12.2           | 0.7, 0.35, 0.3; ADSR 2/200/0.07/300; AHD on timbre       |
| `synth.PHASE_DISTORTION` | no        | -9.7            | 0.3, 0.5, 0.5; ADSR 2/150/0.04/300; AHD on timbre        |
| `synth.SIX_OP`           | yes       | -12.6           | 0.1, 0.5, 0.5; its own decay; the `"e_piano"` voice      |
| `synth.WAVE_TERRAIN`     | no        | -12.9           | 0.2, 0.5, 0.5; ADSR 10/200/0.07/400; LFO on morph        |
| `synth.STRING_MACHINE`   | no        | -20.3           | 0.0, 0.6, 0.3; ADSR 150/300/0.8/700                      |
| `synth.CHIPTUNE`         | no        | -15.5           | 0.0, 0.5, 0.3; ADSR 2/200/0.8/150                        |
| `synth.RIDE`             | yes       | -22.1           | 0.4, 0.5, 0.7; its own decay                             |

A struck model's number is over a short, loud decay, and a held model's over a
second that includes the release. So compare numbers within each group only.

The differences are large: at full level `synth.PHASE_DISTORTION` is some 20 dB
louder than a sparse `synth.PARTICLE`. Balance them in a mix with `amp` (up to
`8`) and `volume`.

Every model init is within 3 dB of the loudness of the one for `synth.VA`, about
-21 dB RMS measured as above. So switching models in the editor compares sounds
and not levels. Held models get there with a low sustain, so most of them start
like plucks that still hold while the key is down. For a pad or an organ, raise
the sustain, and lower `amp` or `volume`.
