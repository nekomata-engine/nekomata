# Samples

A part can play a recording, a **sample**, in place of a model: `sample =
"kick"` plays `sfx/kick.wav`. It plays in the synth's mixer like any part, so
it starts on its song step to the sample, and feeds the reverb and delay by
its instrument's `reverb` and `delay_send`.

```lua
-- A kick, played as a sound effect at its recorded speed.
synth.sfx({ sample = "kick", freq = 261.63 })
-- A sample layered with a model: a snare under a burst of noise.
synth.sfx({ freq = 261.63, parts = {
  { sample = "snare", filter = synth.HIGHPASS, cutoff = 0.4 },
  { model = synth.PARTICLE, harmonics = 0, timbre = 1, decay = 40, amp = 0.3 },
} })
```

- A sample is a mono or stereo `.wav` file under `sfx/`: 8, 16, 24 or 32-bit
  PCM, or 32 or 64-bit float. A stereo file stays stereo: `pan` balances it,
  and the part's filter runs on each side.
- C4 (261.63 Hz) plays it at the speed it was recorded. Other notes, and the
  part's `transpose`, `detune` and `pin`, play it faster or slower, which
  moves its pitch with its length. `synth.sfx`'s `freq` defaults to 440 Hz
  (A4), nine semitones up, so a sound effect names its `freq`.
- It plays a stretch of the sample in its **play mode**. `start` is where the
  stretch starts and `length` how long it is, each a fraction `0..1` of the
  whole sample (defaults 0 and 1); a stretch running past the sample's end
  stops there. `play_mode` is one of:
  - `synth.FORWARD` (the default): from the start to the end, once.
  - `synth.REVERSE`: from the end back to the start, once.
  - `synth.FORWARD_LOOP`: from the start to the end, then from `loop_start`
    to the end over and over.
  - `synth.REVERSE_LOOP`: from the end back to `loop_start`, over and over.
  - `synth.PING_PONG`: from the start to the end, then back and forth
    between the end and `loop_start`.
  - `synth.REVERSE_PING_PONG`: from the end back to `loop_start`, then back
    and forth.

  `loop_start` is a fraction of the whole sample too (default 0); one before
  `start` loops from `start`. A `start`, `loop_start` or `length` outside
  `0..1`, or an unknown `play_mode`, is an error where the instrument plays or
  compiles.
- A mode that plays once ends the part at the stretch's end, even while its
  envelope holds. A looping mode loops until the level modulator releases the
  part: hold it with an ADSR and `synth.stop` the voice, or let an AHD run
  out. Without an envelope of its own the part plays at full level while the
  note is held and fades over a second after a note-off.
  The filter, `amp`, modulators, `delay`, `pan` and send levels work as on a
  model part; `harmonics`, `timbre`, `morph`, `aux` and the low-pass gate do
  nothing.
- Modulators can aim at `synth.START`, `synth.LOOP_START` and
  `synth.LENGTH`, moving each by up to the whole sample (`amount` `-1..1`);
  the sum stays within `0..1`. An LFO on `LOOP_START` sweeps the loop
  through the sample while it plays.

  ```lua
  -- A held pad from a vocal: one pass, then the last third looping.
  local id = synth.music({ sample = "aah", freq = 261.63, shape = synth.ADSR,
    release = 300, play_mode = synth.FORWARD_LOOP, loop_start = 0.66 })
  ```
- `slices` (a whole number, `1..128`, default `1`, off) cuts the sample
  into that many equal **slices**, and the note picks one: C0 the first, C#0
  the second, and so on up. A slice plays from its own start to its own end
  at the sample's recorded speed, whatever the note; `transpose`, `detune`
  and `pin` still move its pitch. A note above the last slice, or below C0,
  plays nothing. On a sliced part, `start`, `loop_start` and `length` are
  fractions of the slice, and it plays in the part's `play_mode`.

  ```lua
  -- A drum loop of four hits: C0 to D#0 play them in turn.
  synth.sfx({ sample = "break", slices = 4, freq = 16.35 })
  ```
- [`degrade`](synth.md#tone) works on a sample part as on a model part, for a lo-fi
  crunch. On a sample, any `degrade` above `0` also stops interpolating
  between the file's frames. It keeps the sample's speed and pitch: only the
  rate it is read at drops.

  ```lua
  synth.sfx({ sample = "voice", freq = 261.63, degrade = 0.6 })
  ```
- In a song, the [step commands](step-commands.md) `STA`, `LOP`, `LEN`,
  `DEG`, `SLI` and `PLY` set these controls from a step.
- A part names a `model` or a `sample`, not both. One naming a file the
  project lacks, or one that isn't a sample, is an error where the
  instrument plays (`synth.sfx`, `synth.music`) or compiles (`song.compile`),
  naming the file.
- Saving a sample in dev mode reloads it: notes played after the save play
  the new file, while those already playing finish on the old one.
