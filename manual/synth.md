# Synth

Sound generated and mixed on the audio thread: tones from the models, and
`.wav` files under `sfx/` played as [samples](samples.md). A voice can sustain
like music as readily as it fires a one-shot effect; `examples/jumper.lua` uses
it for both a bass riff and a sustained pad chord progression, and
`examples/sound` plays `.wav` sound effects. See also `examples/presets`, which plays every
factory preset, every [factory word](speech-and-dx7.md#factory-words) and a short demo song per genre. The tools window's [instrument editor](instrument-editor.md) shapes
a voice's opts by ear and saves them as an instrument file you `require`.

A voice is started on one of two volume buses, matching the two pause-menu
sliders, so the player's sliders attenuate the sounds they expect:

- `synth.sfx(opts)` starts a voice on the **SFX** bus (the pause-menu SFX
  slider). Use it for sound effects (jumps, coins, lasers).
- `synth.music(opts)` starts a voice on the **Music** bus (the pause-menu Music
  slider). Use it for synthesized music (bass lines, pads, arps).

Both take the same `opts` and return a voice `id`. The choice of bus is the only
difference; pick the one that matches how a player thinks of the sound, so the
right slider controls it. All `opts` fields are optional:

- `model` (integer): the model constant the voice plays (default `synth.VA`;
  see [Models](models.md)). Any other number is an error.
- `harmonics`, `timbre`, `morph` (number): the model's three controls, `0..1`
  each (default `0.5`).
- `dx7` (string): the DX7 voice `synth.SIX_OP` plays (see [Models](models.md)).
- `words` (list of strings): words `synth.SPEECH` speaks, from
  `nekomata word` (see [Models](models.md)).
- `filter`, `cutoff`, `resonance`, `amp`, `aux`, `low_pass_gate`,
  `gate_decay`, `gate_color`: the model's tone (see [Tone](#tone) below).
- `freq` (number): frequency in Hz (default `440`).
- `volume` (number): `0..1` on top of the voice's bus volume (default `1`).

- `shape` (integer): envelope constant, one of `synth.AHD` (default),
  `synth.ADSR`, `synth.DRUM`. `AHD` and `DRUM` self-terminate (fire-and-forget
  one-shots); `ADSR` sustains until `synth.stop(id)`. A struck model, or a
  part behind the low-pass gate, can go without an envelope and shape its own
  decay (see the struck models in [Models](models.md), and `low_pass_gate` in
  [Tone](#tone)).
- `attack`, `hold`, `decay`, `release` (number): envelope times in ms.
- `sustain` (number): `0..1` ADSR sustain level (default `1`).
- `slide` (number): pitch bend in semitones (`+` up, `-` down) reached over
  `slide_ms` then held (default `0`). The arcade jump/coin/laser knob. A
  song's glide between notes is a different thing: the `PSL` step command
  (see [Step commands](step-commands.md)).
- `slide_ms` (number): slide window in ms (defaults to `decay`).
- `mods` (list): up to four modulators, in place of the envelope and slide
  above (see [Modulators](#modulators) below).

The id-based controls are bus-agnostic (they act on a voice by `id` regardless
of which bus it plays on):

- `synth.stop(id)` releases the voice with this `id` into its envelope release.
  A no-op if no live voice matches; self-terminating one-shots do not need it.
- `synth.stop_all()` releases every active synth voice (both buses).
- `synth.is_playing(id)` is `true` while the voice with this `id` still
  sounds: from the `synth.sfx` or `synth.music` call that started it until it
  runs out, is stolen by a newer note, or a `synth.stop` has released it to
  silence (its release tail still counts). `false` for an unknown id. There is
  no check by instrument: keep the ids you need.
- `synth.set_freq(id, hz)` moves a sounding voice to a new pitch at once,
  click-free (continuous oscillator phase). Call it every frame for portamento,
  vibrato, or sirens.
- `synth.set_volume(id, vol)` swells or fades a sounding voice's volume
  (`0..1`), on top of its bus volume. The change ramps in over about 5 ms, so
  it doesn't click.
- `synth.set_pan(id, pan)` moves a voice left or right of its instrument's
  [pan](reverb-delay-pan.md#pan) (`-1` hard left, `1` hard right, `0` the instrument's own place).
  It moves every part together: they add up with each part's own `pan`,
  clamped to `-1..1`. The change glides over about 5 ms, and
  lands at once on a voice that hasn't sounded yet (right after `synth.sfx`).
  Call it every frame to make a sound follow something across the screen.
- `synth.space(name)` switches the reverb and the delay to another
  [space](reverb-delay-pan.md#spaces); `synth.space()` goes back to the default.

Up to 128 voices play at once across both buses; one more note-on steals the
quietest, always a whole instrument. A device that can't mix them all in time
plays fewer: when the mixer is about to fall behind, the quietest voices fade
out, and new notes take the place of the quietest until it has time to spare
again. It never goes under 16 voices, which every target plays whatever their
instruments. So count on 16, and keep the voices past them for sounds that a
slow phone can do without. Light voices, of one part without reverb or delay,
cost a fraction of heavy ones. `synth.is_playing(id)` tells whether a voice is
still there. The synth is paused and resumed alongside music by the pause menu, and
`synth.stop_all` runs on game reset so a held tone never survives the wipe.

## Instruments

The `opts` above describe one sound, a **part**. An **instrument** layers up to
two parts that sound together from one note-on, as one voice with one id: list
them under `parts`, and keep `freq` and `volume` at the top, where they belong
to the whole instrument. A table without `parts` is an instrument of one part.

```lua
-- A land thud: a falling square and a short noise burst, one id.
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

`synth.VA` at `morph = 1`, with `harmonics` and `timbre` at their default
`0.5`, is a plain square; `synth.PARTICLE` at `harmonics = 0`, `timbre = 1`,
pinned high, is a hiss.

Each part takes every field above but `freq` and `volume`, plus where it sits
against the note:

- `transpose` (number): semitones from the note (default `0`).
- `detune` (number): cents from the note, on top of `transpose` (default `0`).
  Two parts detuned a few cents apart beat against each other.
- `pin` (number): a fixed pitch in Hz the part plays on every note, ignoring
  the note, `synth.set_freq` and a song's glide (its own `slide` still
  bends it). For a noise or click layer that shouldn't follow the melody.
- `delay` (number): ms after the note-on before the part starts (default `0`).
- `pan` (number): how far left or right of the instrument's [pan](reverb-delay-pan.md#pan) the
  part sits (default `0`).

`synth.stop` releases every part, and cancels a part still waiting out its
delay: it never starts. A song step's note ending (the next note, a rest)
doesn't cancel it: the late part starts on time and plays the note for as
long as it was held, then releases. `synth.set_freq` moves every unpinned part and keeps
each one's `transpose` and `detune`; `synth.set_volume` scales both parts. More
than two parts is an error.

A song plays instruments too (`instruments` in `song.compile`).
Its step volume scales both parts, a rest releases both, and a `PSL` glide
moves every unpinned part, keeping its `transpose` and `detune`. A `slide_ms`
beside `parts` timed the retired step slide, and is an error now (see
[Migrating from the step slide](migrating.md#migrating-from-the-step-slide)); a part's own
`slide_ms` is its slide's window.

## Modulators

Each part has four **modulator** slots. Each aims an envelope at one parameter
and moves it by up to an `amount` as the envelope rises and falls. The flat
`shape`/`attack`/.../`slide` fields above are shorthand for two of them: the
envelope aimed at the level, and the slide aimed at the pitch. To use the slots
yourself, give `mods`, a list of up to four tables (mixing it with the flat
envelope or slide fields is an error):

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

Each entry's fields are optional:

- `shape`: `synth.AHD` (default), `synth.ADSR` or `synth.DRUM`.
- `dest`: what it moves, one of `synth.LEVEL` (default), `synth.PITCH`,
  `synth.HARMONICS`, `synth.TIMBRE`, `synth.MORPH`, or a [tone](#tone)
  control: `synth.CUTOFF`, `synth.RESONANCE`, `synth.AUX`, or a
  [sample](samples.md) part's `synth.DEGRADE`, `synth.START`,
  `synth.LOOP_START` or `synth.LENGTH` (which move nothing on a model
  part), or `synth.PAN`, the part's [pan](reverb-delay-pan.md#pan).
- `amount` (number, default `1`): for `LEVEL`, `0..1`: the level is scaled by
  `1 - amount + amount * envelope`, so `1` follows the envelope all the way
  and `0.5` dips to half; several level modulators multiply. For `PITCH`, in
  semitones (`+` up, `-` down). For the model, tone and sample controls,
  `-1..1`, added to the control and kept within `0..1`. For `PAN`, `-1..1`,
  added to where the instrument, the part and `synth.set_pan` place it and
  kept within `-1..1`; pan modulators on one part add up and move only that
  part. The filter follows its
  modulators every 12 samples (a quarter of a millisecond); `AUX` follows them
  every sample.
- `attack`, `hold`, `decay`, `sustain`, `release`: the envelope, in ms, with
  the same defaults as the flat fields. A `hold` of `synth.FOREVER` (the same
  as `math.huge`) holds forever, and an instrument file keeps it: the editor
  writes a slide turned into a modulator that way, so it never snaps back.

An `ADSR` modulator holds its sustain while the note is held and releases on
`synth.stop`; so does any modulator aimed at the level. An `AHD` or `DRUM`
modulator aimed elsewhere runs its course whatever the note does: a pitch drop
finishes after the stop. A part ends once a `LEVEL` envelope at amount `1`
runs out. A part whose level never runs out is a held note, like an `ADSR`
one: a `LEVEL` envelope at an amount below `1` (its level settles at `1 -
amount`), a level LFO, or no level modulator at all. It plays until
`synth.stop` (or its song's note-off), then fades out over 5 ms.
An attack of a few ms starts a sound without a click.

An entry with an `lfo` field is an **LFO** instead of an envelope: it repeats
a contour for as long as the part sounds, starting its cycle at the note-on.
It takes `dest` and `amount` as above, and swings the destination by up to
`amount` either way (`PITCH` with `amount = 0.3` is a gentle vibrato). Aimed
at `LEVEL`, it dips the level from full by up to `amount` (a tremolo). An LFO
never ends a part.

- `lfo`: the shape, one of `synth.LFO_TRIANGLE`, `synth.LFO_SINE`,
  `synth.LFO_RAMP_UP`, `synth.LFO_RAMP_DOWN`, `synth.LFO_SQUARE` (up for half
  the cycle, down for the other half).
- `rate` (number, default `1`): cycles a second.
- `sync`: instead of `rate`, a beat division the cycle lasts, locked to the
  tempo: `synth.SYNC_4_1`, `SYNC_2_1`, `SYNC_1_1` (four bars, two, one),
  `SYNC_1_2`, `SYNC_1_4` (one beat), `SYNC_1_8`, `SYNC_1_16`, `SYNC_1_32`, and
  the triplets `SYNC_1_4T`, `SYNC_1_8T`, `SYNC_1_16T`. In a song the tempo
  is the song's (its `bpm`, or the last `TPO`); played with `synth.sfx` or
  `synth.music`, which have no song clock, it is 120 bpm.

```lua
-- A bass whose filter opens and closes once a beat.
{ dest = synth.CUTOFF, amount = 0.4, lfo = synth.LFO_TRIANGLE, sync = synth.SYNC_1_4 }
```

## Tone

A model's sound then passes through its tone controls, in this order: the
degrade, the aux crossfade, the low-pass gate, the filter, the amp. Every
control is `0..1`. Each part of an instrument has its own tone, set among its
part fields, and runs it on its own sound before the parts are summed: two
parts can carry two different filters.

- `aux`: every model has a second, **aux output** with a variant of its sound.
  `aux` crossfades from the main output (`0`, the default) to the aux one
  (`1`).
- `degrade`: lowers the part's sample rate for a lo-fi crunch, as the M8's
  DEGRADE does, whether the part plays a model or a [sample](samples.md). Above
  `0` (the default, off) the part holds each frame of its sound for longer.
  Each step of `1/6` doubles the hold, from one mixer sample at `0` to 64 at
  `1` (750 Hz), so `1/6` plays at 24 kHz, like an early sampling drum machine,
  and `0.5` holds each frame for 8. The pitch and the length stay.
- `low_pass_gate` (boolean): `true` turns on the **low-pass gate**, ported
  from Plaits: each note-on strikes it, and it closes a low-pass filter and the
  level together, like a plucked string. `gate_decay` sets how long it takes to
  close (a few ms at `0`, seconds at `1`; default `0.5`), and `gate_color` how
  much of the top it lets through as it closes (dark at `0`, bright at `1`;
  default `0.5`). Off (the default), the level comes only from the envelope
  (or the `LEVEL` modulators). On, the gate shapes the level: give the part no
  envelope (no `shape`, envelope times or `mods`) and its level is full, so
  the gate alone shapes the pluck and the voice ends once the gate has closed.
  An envelope you do give shapes the level on top of the gate. The struck
  models (`synth.STRING` to `synth.HI_HAT`, `synth.SIX_OP` and
  `synth.RIDE`) shape their own decay, so the gate leaves them alone, as
  Plaits does.
- `filter`: a filter type, one of `synth.LOWPASS` (keeps what is below the
  cutoff), `synth.HIGHPASS` (above it), `synth.BANDPASS` (a band around it),
  `synth.NOTCH` (drops a band around it). Default none: no filter. Any other
  number is an error.
- `cutoff`: where the filter acts, from 16 Hz at `0` to 16 kHz at `1` (the
  default), an octave per `0.1`.
- `resonance`: how sharply the filter rings at its cutoff, flat at `0` (the
  default). It narrows the band of `BANDPASS` and `NOTCH`.
- `amp`: the part's level (default `1`), to balance two parts, or the part
  against other sounds. Below `1` it turns the part down; up to `8` it makes
  up a quiet model's level (the mix soft-clips what goes past full scale).

[Modulators](#modulators) can sweep `cutoff`, `resonance`, `aux` and `degrade`
(`dest = synth.CUTOFF`, `synth.RESONANCE`, `synth.AUX`, `synth.DEGRADE`); a
`LEVEL` modulator moves the level `amp` sets. A part's modulators move only its own tone.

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
