# Synth

`synth` makes sounds: tones from the synth's [models](models.md), and `.wav`
files played as [samples](samples.md). A sound can be a short effect or a held
note of music.

This game plays a jump sound each time you press `BTN1`, and a low note for as
long as you hold `BTN2`:

```lua
function _init()
  State = { note = nil }
end

function _update()
  if input.pressed(input.BTN1) then
    -- A square wave that slides up an octave.
    synth.sfx({ freq = 220, morph = 1, slide = 12, decay = 150 })
  end
  if input.pressed(input.BTN2) then
    State.note = synth.music({ freq = 110, shape = synth.ADSR, release = 200 })
  end
  if input.released(input.BTN2) and State.note then
    synth.stop(State.note)
    State.note = nil
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("BTN1: jump   BTN2: hold a note", 10, 10, gfx.COLOR_WHITE)
end
```

The table given to `synth.sfx` describes the sound. Every field is optional, so
`synth.sfx({})` plays a sound too. The [instrument editor](instrument-editor.md)
shapes a sound by ear and saves it as a file you `require`.

More to listen to:

- [`examples/jumper.lua`](https://github.com/nekomata-engine/nekomata/blob/main/examples/jumper.lua)
  plays a bass riff and held chords.
- [`examples/sound`](https://github.com/nekomata-engine/nekomata/tree/main/examples/sound)
  plays `.wav` sound effects.
- [`examples/presets`](https://github.com/nekomata-engine/nekomata/tree/main/examples/presets)
  plays every factory preset, every [factory word](speech-and-dx7.md#factory-words)
  and a short demo song per genre.

## Playing and stopping sounds

Each sound that plays is a **voice**, with an `id`.

- `synth.sfx(opts)` starts a voice and returns its `id`. Use it for sound
  effects: the SFX slider of the pause menu sets its loudness.
- `synth.music(opts)` does the same, with the pause menu's Music slider. Use it
  for music you play note by note: bass lines, pads, arpeggios. This slider is
  the only difference from `synth.sfx`.
- `synth.stop(id)` releases the voice: it fades out over its `release` time. It
  does nothing if the voice has ended. A sound that ends by itself doesn't need
  it.
- `synth.stop_all()` releases every voice, on both sliders.
- `synth.is_playing(id)` is `true` from the call that started the voice until it
  ends. A voice ends when it runs out, when its fade after `synth.stop` is over,
  or when a newer note takes its place (see [How many voices play at
  once](#how-many-voices-play-at-once)). It is `false` for an unknown id. There
  is no check by instrument: keep the ids you need.

The pause menu pauses the synth and resumes it, together with the music files. A
[reset](live-reload.md#reset) releases every voice.

## Changing a playing voice

These work on any voice, whichever function started it. Each does nothing if the
voice has ended.

- `synth.set_freq(id, hz)` changes its pitch at once, without a click. Call it
  every frame for a glide between notes, a vibrato or a siren.
- `synth.set_volume(id, volume)` changes its volume, `0..1`. The pause menu's
  slider still applies on top. The change takes about 5 ms, so it doesn't click.
- `synth.set_pan(id, pan)` moves it left (`-1`) or right (`1`) of its
  instrument's [pan](reverb-delay-pan.md#pan); `0` is the instrument's own
  place. Every part moves together: the value is added to each part's own `pan`,
  and the sum is kept within `-1..1`. The change takes about 5 ms, or none on a
  voice that hasn't sounded yet (right after `synth.sfx`). Call it every frame
  to make a sound follow something across the screen.

`synth.space(name)` switches the reverb and the delay to another
[space](reverb-delay-pan.md#spaces), and `synth.space()` goes back to the
default one.

## Notes to frequencies

`freq` is in Hz. Two functions turn a note into its frequency:

- `util.note(name)` takes a note name: a letter `A` to `G` (upper or lower
  case), an optional `#` or `b`, and an octave, such as `"A3"`, `"C#4"` or
  `"Db4"`. `"A4"` is 440 Hz and `"C4"` is middle C. A rest, `"-"`, or `nil`
  gives `0`. Any other text is an error.
- `util.midi_to_freq(midi)` takes a MIDI note number, where `69` (the default)
  is A4.

```lua
synth.sfx({ freq = util.note("C4") })
synth.sfx({ freq = util.midi_to_freq(60) }) -- the same note
```

To play whole melodies, write a [song](songs.md).

## Sound options

These are the fields of the table given to `synth.sfx` and `synth.music`. A
song's instruments take the same ones.

The note:

- `freq` (number): its frequency in Hz (default `440`).
- `volume` (number): `0..1` (default `1`).
- `reverb`, `delay_send` (number): how much of the sound goes to the
  [reverb](reverb-delay-pan.md#reverb) and to the
  [delay](reverb-delay-pan.md#delay), `0..1` each (default `0`).
- `pan` (number): where it sits, from `-1` (left) to `1` (right) (default `0`).
  See [Pan](reverb-delay-pan.md#pan).
- `parts` (list): up to two sounds in one, see [Instruments](#instruments).

What makes the sound:

- `model` (integer): the [model](models.md) to play (default `synth.VA`).
- `harmonics`, `timbre`, `morph` (number): the model's three controls, `0..1`
  each (default `0.5`). What they do depends on the model.
- `dx7` (string): the [DX7 voice](speech-and-dx7.md#playing-a-dx7-voice) that
  `synth.SIX_OP` plays.
- `words` (list of strings): the
  [words](speech-and-dx7.md#speaking-your-own-words) that `synth.SPEECH` speaks.
- `sample` (string): a `.wav` file to play in place of a model, with its own
  fields. See [Samples](samples.md).
- `filter`, `cutoff`, `resonance`, `amp`, `aux`, `degrade`, `low_pass_gate`,
  `gate_decay`, `gate_color`: see [Tone](#tone).

How its level changes over time, its **envelope**:

- `shape` (integer), one of:
  - `synth.AHD` (the default): rises over `attack`, stays for `hold`, falls to
    silence over `decay`, and ends by itself.
  - `synth.DRUM`: the same, but the fall is fast at first and then slower.
  - `synth.ADSR`: rises over `attack`, falls to `sustain` over `decay`, and
    stays there until `synth.stop`. Then it fades over `release`.
- `attack`, `hold`, `decay`, `release` (number): times in ms (defaults `4`, `0`,
  `120` and `30`). `hold` is for all three shapes. `release` is the fade after
  `synth.stop`, for all three too.
- `sustain` (number): the level `synth.ADSR` stays at, `0..1` (default `1`).

Some sounds shape their own level, so they play in full without these fields: a
[struck model](models.md#struck-models), spoken words, a sample, and a part with
the [low-pass gate](#tone).

A pitch slide, or your own modulation:

- `slide` (number): semitones the pitch moves by, up (`+`) or down (`-`), and
  then stays at (default `0`). It is the quick way to a jump, a coin or a laser.
  A song's glide between notes is a different thing: the `PSL` [step
  command](step-commands.md).
- `slide_ms` (number): how long the slide takes, in ms (default: the `decay`
  time).
- `mods` (list): up to four [modulators](#modulators), in place of the envelope
  and the slide.

A number that isn't one of the constants, for `model`, `filter`, `shape` or a
modulator's fields, is an error.

## Instruments

The options above describe one sound, a **part**. An **instrument** can have two
parts that sound together as one voice, with one id. List them under `parts`.
The fields of the note (`freq`, `volume`, `reverb`, `delay_send`, `pan`) stay at
the top and belong to the whole instrument. A table without `parts` is an
instrument of one part.

```lua
-- A land thud: a falling square and a short noise burst.
synth.sfx({ freq = 110, parts = {
  { model = synth.VA, morph = 1, decay = 120, slide = -12 },
  { model = synth.PARTICLE, harmonics = 0, timbre = 1, decay = 60, pin = 3000 },
} })
-- A coin: two blips, the second a fourth up and 60 ms later.
synth.sfx({ freq = 988, parts = {
  { model = synth.VA, morph = 1, decay = 60 },
  { model = synth.VA, morph = 1, decay = 200, transpose = 5, delay = 60 },
} })
```

In these, `synth.VA` with `morph = 1` and the other controls at `0.5` is a plain
square wave. `synth.PARTICLE` with `harmonics = 0`, `timbre = 1` and a high
`pin` is a hiss.

A part takes every other field above, and these, which place it against the
note:

- `transpose` (number): semitones from the note (default `0`).
- `detune` (number): cents from the note, on top of `transpose` (default `0`).
  Two parts a few cents apart beat against each other.
- `pin` (number): a fixed pitch in Hz that the part plays on every note. It
  ignores the note, the part's `transpose` and `detune`, `synth.set_freq` and a
  song's glide. The part's own `slide` still bends it. Use it for a noise or a
  click that shouldn't follow the melody.
- `delay` (number): ms after the start of the note before the part starts
  (default `0`).
- `pan` (number): how far left or right of the instrument's
  [pan](reverb-delay-pan.md#pan) the part sits (default `0`).

`synth.stop` releases every part. A part that is still waiting for its `delay`
never starts. `synth.set_freq` moves every part without a `pin`, and keeps their
`transpose` and `detune`. `synth.set_volume` changes both parts. An empty
`parts`, or more than two, is an error.

A [song](songs.md) plays instruments too, listed in `instruments` of
`song.compile`:

- A step's volume changes both parts, and a rest releases both.
- A `PSL` glide moves every part without a `pin`, and keeps their `transpose`
  and `detune`.
- When a step's note ends (at the next note or a rest), a part still waiting for
  its `delay` isn't cancelled. It starts on time, plays for as long as the note
  was held, then releases.

A `slide_ms` beside `parts` is an error, see [Migrating from the step
slide](migrating.md#migrating-from-the-step-slide). Put it in a part, where it
times that part's `slide`.

## Modulators

A **modulator** moves one thing about a part while it plays: its level, its
pitch, or one of its controls. It is an envelope, which runs once per note, or
an **LFO**, which repeats. A part has up to four, listed in `mods`:

```lua
synth.sfx({
  model = synth.VA,
  freq = 220,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, attack = 3, decay = 200, sustain = 0.6, release = 80 },
    { shape = synth.DRUM, dest = synth.PITCH, amount = 12, decay = 40 },
    { shape = synth.AHD, dest = synth.TIMBRE, amount = 0.4, attack = 100, decay = 300 },
  },
})
```

The `shape`, `attack` to `release`, and `slide` fields of a part are short for
two modulators, an envelope on the level and one on the pitch. A part that has
`mods` as well as any of those fields is an error.

Every modulator takes these, both optional:

- `dest`: what it moves, one of:
  - `synth.LEVEL` (the default) and `synth.PITCH`;
  - the model's controls `synth.HARMONICS`, `synth.TIMBRE` and `synth.MORPH`;
  - the [tone](#tone) controls `synth.CUTOFF`, `synth.RESONANCE`, `synth.AUX`
    and `synth.DEGRADE`;
  - `synth.PAN`, the part's [pan](reverb-delay-pan.md#pan);
  - a [sample](samples.md)'s `synth.START`, `synth.LOOP_START` and
    `synth.LENGTH`, which do nothing on a model.
- `amount` (number, default `1`): how far it moves it.
  - For `LEVEL`, `0..1`. The level is multiplied by
    `1 - amount + amount * envelope`: at `1` it follows the envelope all the
    way, at `0.5` it dips to half. Several level modulators multiply.
  - For `PITCH`, semitones, up (`+`) or down (`-`).
  - For `PAN`, `-1..1`, added to the place the instrument, the part and
    `synth.set_pan` give it. The sum is kept within `-1..1`. Several pan
    modulators add up, and they move only their part.
  - For the other controls, `-1..1`, added to the control. The sum is kept
    within `0..1`.

An envelope also takes `shape`, `attack`, `hold`, `decay`, `sustain` and
`release`, with the meaning and defaults they have in [Sound
options](#sound-options). A `hold` of `synth.FOREVER` (the same as `math.huge`)
never ends. An instrument file can hold it: a slide becomes a modulator with such
a `hold`, so that the pitch stays where the slide took it. The instrument editor
writes it when it opens an older file and you edit it, and so does
`nekomata migrate` ([Migrating from the short
form](migrating.md#migrating-from-the-short-form-in-instrument-files)).

An envelope on `LEVEL` can also have a `model_gate` (number): how many ms after the
part starts its model is released, however long the note is. Without it, the model
is held until the note ends. Only a model with a sound to sustain notices, such as
a brass voice of `synth.SIX_OP`, or a part with a low-pass gate. It is how an
instrument file writes the envelope a [struck model](models.md#struck-models) has
by default. On another `dest`, or on an LFO, it is an error.

An **LFO** is a modulator with an `lfo` field. It repeats for as long as the
part sounds, and starts its cycle with the note. It moves its `dest` by up to
`amount` either way: `PITCH` with `amount = 0.3` is a gentle vibrato. On `LEVEL`
it only dips, from full level by up to `amount`, which is a tremolo. It takes:

- `lfo`: its shape, one of `synth.LFO_TRIANGLE`, `synth.LFO_SINE`,
  `synth.LFO_RAMP_UP`, `synth.LFO_RAMP_DOWN` or `synth.LFO_SQUARE` (up for half
  the cycle, down for the other half).
- `rate` (number, default `1`): cycles a second.
- `sync`: how many beats a cycle lasts, in place of `rate`. One of
  `synth.SYNC_4_1` (four bars), `SYNC_2_1`, `SYNC_1_1` (one bar), `SYNC_1_2`,
  `SYNC_1_4` (one beat), `SYNC_1_8`, `SYNC_1_16`, `SYNC_1_32`, or the triplets
  `SYNC_1_4T`, `SYNC_1_8T` and `SYNC_1_16T`. In a song it follows the song's
  tempo (its `bpm`, or the last `TPO` command). With `synth.sfx` and
  `synth.music` the tempo is 120 bpm.

An LFO with both `rate` and `sync`, or with an envelope's fields, is an error.
So is an envelope with `rate` or `sync`.

```lua
-- A bass whose filter opens and closes once a beat.
synth.music({ freq = 55, filter = synth.LOWPASS, cutoff = 0.5, mods = {
  { shape = synth.ADSR, dest = synth.LEVEL, release = 200 },
  { lfo = synth.LFO_TRIANGLE, dest = synth.CUTOFF, amount = 0.4, sync = synth.SYNC_1_4 },
} })
```

**When a note is released.** An `ADSR` envelope holds its `sustain` until
`synth.stop`, then fades. Any envelope on the level fades at `synth.stop` too.
An `AHD` or `DRUM` envelope on something else runs to its end: a pitch drop
finishes after the stop.

**When a part ends.** A part ends once a `LEVEL` envelope with `amount` `1` runs
out. An LFO never ends a part. With `mods` but no such envelope, the part is a
held note: it plays until `synth.stop`, or the end of its note in a song, then
fades out over 5 ms. That is the case with no level modulator, with only a level
LFO, or with a `LEVEL` envelope below `1`, whose level settles at `1 - amount`.

An `attack` of a few ms starts a sound without a click. The filter follows its
modulators every 12 samples (a quarter of a millisecond), and `AUX` follows them
on every sample.

## Tone

The tone fields change a part's sound after its model or sample made it. They
apply in this order: `degrade`, `aux`, the low-pass gate, the filter, `amp`.
Each part of an instrument has its own, so two parts can have two different
filters. Every one is `0..1`, except where it says otherwise.

Some models' waves sit above or below zero, such as a narrow pulse. Nobody hears
that offset, and it takes room in the mix, so the synth takes it out of a model's
sound before the low-pass gate. A sample plays as it is in its file.

- `degrade`: a rough, lo-fi sound (default `0`, off). It lowers the part's
  sample rate, as the DEGRADE of the M8 tracker does, by holding each frame of
  the sound for longer. Each step of `1/6` doubles how long, from one mixer
  sample at `0` to 64 at `1` (750 Hz). So `1/6` plays at 24 kHz, like an early
  sampling drum machine, and `0.5` holds each frame for 8 samples. Pitch and
  length stay the same.
- `aux`: every model has a second output, the **aux output**, with a variant of
  its sound. `aux` blends from the main output at `0` (the default) to the aux
  output at `1`.
- `low_pass_gate` (boolean, default `false`): the **low-pass gate** makes a
  sound like a plucked string. Each note opens it, then it closes a low-pass
  filter and the level together. It comes from Mutable Instruments Plaits.
  - `gate_decay`: how long it takes to close, from a few ms at `0` to seconds at
    `1` (default `0.5`).
  - `gate_color`: how much treble it lets through as it closes, from dark at `0`
    to bright at `1` (default `0.5`).
  - Without an envelope (no `shape`, envelope times or `mods`), the gate alone
    shapes the level, and the voice ends once the gate has closed. An envelope
    you give applies on top.
  - It does nothing on the [struck models](models.md#struck-models), on spoken
    words and on samples.
- `filter`: the filter's type (default: no filter).
  - `synth.LOWPASS` keeps what is below the cutoff.
  - `synth.HIGHPASS` keeps what is above it.
  - `synth.BANDPASS` keeps a band around it.
  - `synth.NOTCH` drops a band around it.
- `cutoff`: where the filter acts, from 16 Hz at `0` to 16 kHz at `1` (the
  default). Each `0.1` is an octave.
- `resonance`: how much the filter rings at its cutoff (default `0`, none). It
  makes the band of `BANDPASS` and `NOTCH` narrower.
- `amp`: the part's level, `0..8` (default `1`). Use it to balance two parts, or
  to make a quiet model louder. What goes past full scale in the mix is softly
  clipped.

```lua
-- A plucked, darkened bass.
synth.sfx({ model = synth.VA, freq = 110,
            low_pass_gate = true, gate_decay = 0.4, gate_color = 0.2,
            filter = synth.LOWPASS, cutoff = 0.6, resonance = 0.3 })

-- Two parts, two filters: a dark body and a thin, ringing top an octave up.
synth.sfx({ freq = 220, parts = {
  { model = synth.VA, filter = synth.LOWPASS, cutoff = 0.5 },
  { model = synth.VA, transpose = 12, filter = synth.HIGHPASS, cutoff = 0.8,
    resonance = 0.6, amp = 0.4 },
} })
```

[Modulators](#modulators) can move `cutoff`, `resonance`, `aux`, `degrade`, and
the level that `amp` sets. They move only the tone of their own part.

## How many voices play at once

Count on 16 voices. Every device plays 16, whatever their instruments.

Up to 128 can play at once, across `synth.sfx`, `synth.music` and songs. One
more note takes the place of the quietest voice, always a whole instrument. A
slow device plays fewer: when it is about to fall behind, the quietest voices
fade out, and new notes take the place of the quietest until it has time to
spare again. So keep the voices past 16 for sounds that a slow phone can do
without.

A voice of one part, without reverb or delay, costs a fraction of a heavier one.
`synth.is_playing(id)` tells whether a voice is still there.
