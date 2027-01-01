# Samples

A **sample** is a recording that the [synth](synth.md) plays. Use it for sound
effects made in another program, for drums in a [song](songs.md), or for
anything you recorded.

Put a `.wav` file in the project's `sfx/` folder, such as `sfx/jump.wav`, and
name it without the folder and `.wav`:

```lua
function _update()
  if input.pressed(input.BTN1) then
    synth.sfx({ sample = "jump", freq = 261.63 })
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("BTN1: play sfx/jump.wav", 10, 10, gfx.COLOR_WHITE)
end
```

[`examples/sound`](https://github.com/nekomata-engine/nekomata/tree/main/examples/sound)
is a small game with two of them.

`sample` takes the place of `model` in a part. The part plays in the synth's
mixer like any other, so in a song it starts exactly on its step, and it can
have [reverb and delay](reverb-delay-pan.md). You can also layer it with a
model:

```lua
-- A snare under a burst of noise.
synth.sfx({ freq = 261.63, parts = {
  { sample = "snare", filter = synth.HIGHPASS, cutoff = 0.4 },
  { model = synth.PARTICLE, harmonics = 0, timbre = 1, decay = 40, amp = 0.3 },
} })
```

**What works on a sample.** The envelope, the filter, `amp`, `degrade`, the
[modulators](synth.md#modulators), `delay`, `pan` and the reverb and delay
levels work as on a model. `harmonics`, `timbre`, `morph`, `aux` and the
low-pass gate do nothing.

**Errors.** Each of these is an error where the instrument plays (`synth.sfx`,
`synth.music`) or compiles (`song.compile`): a part with both a `model` and a
`sample`, a file that isn't in the project, and a file that isn't a sample. The
last two name the file.

**Live reload.** In dev mode, saving a sample reloads it. Notes played after
that play the new file, and those already playing finish on the old one.

## Files

A sample is a mono or stereo `.wav` file under `sfx/`: 8, 16, 24 or 32-bit PCM,
or 32 or 64-bit float. A stereo file stays stereo: `pan` changes the balance of
its sides, and the filter runs on each side.

## Pitch and speed

C4 (261.63 Hz, `util.note("C4")`) plays the sample at the speed it was recorded.
Other notes play it faster or slower, which changes its pitch and its length
together. So do the part's `transpose`, `detune` and `pin`.

Always give a sound effect its `freq`. The default is 440 Hz (A4), nine
semitones higher than recorded.

## Which part plays, and how

- `start` (number): where to start, `0..1` of the whole sample (default `0`).
- `length` (number): how much to play from there, `0..1` of the whole sample
  (default `1`). It stops at the sample's end.
- `loop_start` (number): where a loop starts, `0..1` of the whole sample
  (default `0`). One before `start` counts as `start`.
- `play_mode` (integer), one of:
  - `synth.FORWARD` (the default): from the start to the end, once.
  - `synth.REVERSE`: from the end back to the start, once.
  - `synth.FORWARD_LOOP`: from the start to the end, then from `loop_start` to
    the end over and over.
  - `synth.REVERSE_LOOP`: from the end back to `loop_start`, over and over.
  - `synth.PING_PONG`: from the start to the end, then back and forth between
    the end and `loop_start`.
  - `synth.REVERSE_PING_PONG`: from the end back to `loop_start`, then back and
    forth.

"The end" is where `length` stops. A number outside `0..1`, or an unknown
`play_mode`, is an error.

A mode that plays once ends the part at the end, even while its envelope holds.
A looping mode repeats until its level envelope lets it go: give it an `ADSR`
and call `synth.stop`, or let an `AHD` run out. Without an envelope the part
plays at full level while the note is held, and fades over a second after
`synth.stop` or the end of its note in a song.

```lua
-- A held pad from a vocal: one pass, then the last third looping.
local id = synth.music({ sample = "aah", freq = 261.63, shape = synth.ADSR,
  release = 300, play_mode = synth.FORWARD_LOOP, loop_start = 0.66 })
```

[Modulators](synth.md#modulators) can move `synth.START`, `synth.LOOP_START` and
`synth.LENGTH`, each by up to the whole sample. An LFO on `LOOP_START` sweeps
the loop through the sample while it plays.

In a song, the [step commands](step-commands.md) `STA`, `LOP`, `LEN`, `DEG`,
`SLI` and `PLY` set a sample's controls from a step.

## Slices

`slices` (a whole number, `1..128`, default `1`, off) cuts the sample into that
many equal **slices**, and the note picks one: C0 the first, C#0 the second, and
so on up. Any other number is an error.

```lua
-- A drum loop of four hits: C0 to D#0 play them in turn.
synth.sfx({ sample = "break", slices = 4, freq = util.note("C0") })
```

- A slice plays at the speed it was recorded, whatever the note. `transpose`,
  `detune` and `pin` still change its pitch.
- A note above the last slice, or below C0, plays nothing.
- `start`, `loop_start` and `length` are fractions of the slice, and it plays in
  the part's `play_mode`.

## Lo-fi samples

[`degrade`](synth.md#tone) works on a sample as on a model. On a sample, any
`degrade` above `0` also stops the smoothing between the file's frames, for a
rougher sound.

```lua
synth.sfx({ sample = "voice", freq = 261.63, degrade = 0.6 })
```

## Limits

A game can name up to 4,096 different samples in one run.
