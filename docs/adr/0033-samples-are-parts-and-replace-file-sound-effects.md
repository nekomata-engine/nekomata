# 33. Samples are parts, and replace file sound effects

Date: 2026-12-21

## Status

Accepted. Decided in the design Q&A on #302. Amends ADR 0002 (file
`.wav` sound effects no longer stay on raylib `Sound`) and ADR 0021 (a
part's source is a model or a sample; DEGRADE comes in for sample parts).

## Context

A song track plays instruments, and an instrument's parts are Plaits
models (ADR 0021). Recorded sound (a drum hit, a vocal chop) can only play
through `sfx.play`, on raylib `Sound` pools outside the callback mixer.
It doesn't keep the song's timing, and it doesn't reach the sends (ADR
0027) or the stereo dry mix's pan (ADR 0031).

The reference is the Dirtywave M8's Sampler instrument: one sample as the
source, then the same filter, amp, modulators and sends as the synth
instruments, plus sample controls (SLICE, PLAY, START, LOOP ST., LEN,
DETUNE, DEGRADE), each with a step command.

## Decision

**A sample is a part's source, in place of a model, and it is the only
way a `.wav` file plays.**

- **A sample part.** A part names a sample (`sample = "kick"`, the file
  stem of `sfx/kick.wav`) instead of a model, and keeps its placement,
  filter, level, pan, four modulators and the instrument's send levels.
  One sample part is the M8's Sampler; two parts can layer a sample with a
  synth part. Songs, chains and phrases don't change.
- **Played in the callback mixer**, as a voice like any other:
  sample-accurate on the song clock, through the sends and the pan.
- **`sfx` goes.** Every `sfx.*` call fails with a message that names
  `nekomata migrate`. A sound effect from a file is an instrument with a
  sample part, played with `synth.sfx`. `synth` gains
  `synth.is_playing(id)`. There is no stop or check by instrument or by
  file: a game keeps the ids it needs.
- **Migration.** `nekomata migrate` writes `instruments/<stem>.lua` for
  each `sfx/<stem>.wav` (one sample part, forward once, at its recorded
  pitch, ending with the sample) and rewrites `sfx.play("x")` and
  `sfx.play_ex("x", volume, pitch, pan)` calls with a literal name into
  `synth.sfx(require("instruments.x"))`, the pitch ratio becoming a
  transpose. It leaves `sfx.stop`, `sfx.stop_all`, `sfx.is_playing` and
  calls with a computed name as they are, and lists each with its file
  and line.
- **A voice limit of 32** (128 since ADR 0046)**.** File sounds lose their own pools (8 voices per
  file) and share the synth's, so the **voice limit** (`MAX_VOICES`, the
  most voices that sound at once) goes from 16 to 32. The **voice budget**
  stays ADR 0021's 16 voices of two parts, of any model, dropout-free on
  every target (its amendment of 2026-12-21): the voices past it are room
  for cheap sounds beside a song, not a promise for the dearest model on a
  slow core.
- **Files.** Samples stay mono or stereo PCM `.wav` files under `sfx/`,
  carried by the bundle as today. Stereo stays stereo: pan balances it and
  the filter runs per channel. A missing or unreadable file fails when
  the instrument is checked, naming the file; live reload sends a changed
  file to the mixer for voices started after it.
- **Memory.** A 16-bit sample plays straight from the WAV bytes already in
  memory (the bundle on every shipped target), with no decoded copy beside
  them; 8-bit, 24-bit and float files are converted to 16-bit once at
  load. If sharing the bundle's bytes with the audio thread proves
  awkward, one 16-bit copy per sample is the fallback. A sample plays at
  its own rate with linear interpolation. No cap on sample memory in V1.
- **Pitch.** C4 plays a sample at its recorded speed; the part's transpose
  and detune move that root.
- **Play modes.** Forward, reverse, forward loop, reverse loop and
  ping-pong starting forward or in reverse. A looping mode loops until the
  level modulator releases it; a mode that doesn't loop ends the part when
  the sample runs out, even if an envelope still holds.
- **Start, loop start and length** are 0–1 fractions of the sample, and
  modulators can aim at them.
- **Slices.** `slices = N` cuts the sample into N equal slices (1 is off).
  Notes from the lowest note upward pick a slice, which plays at the
  sample's own pitch.
- **Degrade** lowers the sample rate; above 0 it also turns interpolation
  off.
- **Step commands**, named after the M8's: `STA`, `LOP`, `LEN`, `DEG`
  (xx/FF), `SLI` (cue slice xx) and `PLY` (set the play mode). `HAR`,
  `TBR`, `MOR` and `AUX` do nothing on a sample part, as these do nothing
  on a model part; every other command works on both.
- **No word for sample processing.** Slice, play mode, start, loop start,
  length and degrade are a sample part's controls, as harmonics and timbre
  are a model's. **Effect** stays hitstop, shake, flash and slow-mo.
- **The instrument editor** offers Sample beside the models, listing the
  `sfx/` files, shows the sample controls in place of harmonics, timbre and
  morph, and draws the waveform with the start, loop, length and slice
  points.

## Out of scope for V1

The M8's OSC and REPITCH play modes, slice points from WAV cue markers,
the sample editor (record, crop, normalise, auto-slice), degrade on model
parts, bit-depth reduction, compressed sample formats, and a cap on
sample memory. Removing the Jukebox tab is #381.

**Amendment, 2026-12-24 (degrade on model parts).** A model part has a
`degrade` too, the same control with the same hold, on what the model
renders and before the rest of its tone, so a synthesized drum can have an
early sampling drum machine's low rate without a recording. It is off by
default, moved by `synth.DEGRADE` modulators and `DEG` as on a sample part,
and costs next to nothing while off. Bit-depth reduction stays out.

## Considered options

- **Keep `sfx.play` on raylib beside sample parts.** No breaking change,
  but two ways to play one file, which behave differently (only one keeps
  time and reaches the sends) and decode it twice.
- **Move `sfx.play` into the mixer and keep its API.** One sound path
  without breaking games, but two ways to describe a played file: a name
  with per-call volume, pitch and pan, or an instrument.
- **A separate sampler instrument kind**, as the M8 has. It needs its own
  file shape and editor, and can't layer a sample with a synth part.
- **Samples named by a phrase step, with no instrument.** No filter,
  modulators or send level unless the step carries them.
- **Streaming samples from disk**, as the M8 streams from its SD card.
  Every shipped target already holds the bundle in memory, and the
  audio thread can't read files; a feeder thread with per-voice buffers
  and preloaded heads would fight slices, reverse and modulated starts.
- **Decoding to 32-bit float at 48 kHz.** Simpler playback for double the
  memory or more.
- **Summing stereo to mono at load.** Half the filter cost, but loses the
  stereo image now that the dry mix is stereo.
- **Stopping by instrument** (`synth.stop(instrument)`), so migrate could
  rewrite `sfx.stop(name)`. Turned down: a game keeps its ids.

## Consequences

- The glossary entries that say file sounds stay on raylib or miss the
  sends (**Callback mixer**, **Send**, the sound-effect entries) change
  when this is built.
- `examples/dialog`, `notetris`, `sound` and `snake` call `sfx.play`; they
  are migrated, then fixed by hand where migrate lists a call.
- The settings' Sfx volume slider now scales file sounds as synth sound
  effects, since they are.
- Sharing the bundle's bytes with the audio thread proved awkward (a
  bundle hands out a copy of a file, and the mixer needs bytes that live
  for the run), so the memory fallback is taken: each sample keeps one
  copy of its file as read, a 16-bit file played from it in place, any
  other converted to 16-bit once. Samples are never freed during a run,
  so a live reload adds the changed file beside the old one.
- **32 voices, measured** (#389). Before the voice limit and the budget
  were told apart, the voice budget check (`just bench-voices`,
  `bench-web`, `bench-android`) rendered 32 voices of two parts of each
  model, every voice feeding both sends, in 480-frame buffers. The busiest
  model's mean render time, as a share of real time, against the 50%
  budget:

  | Target | Dearest model, 32 voices x 2 parts | 32 decaying voices |
  | --- | --- | --- |
  | Desktop (x86_64, release) | ADDITIVE 32.8%, FM2 30.3% | 5.3% |
  | Web (wasm under node 26) | ADDITIVE 33.7%, FM2 32.8% | 6.1% |
  | Android emulator (x86_64, API 34) | ADDITIVE 30.8–31.8%, FM2 31.0–37.1% | 5.4% |

  All three were measured on one shared, busy host: runs where another
  process took the cores spiked a random model past the budget, and the
  quiet runs above pass. One part's cost (`just bench-plaits`) is
  unchanged by the voice count: 0.07–0.35% of a core per model on
  desktop. The emulator runs on the host's CPU. On a Galaxy S23's slowest
  cores, in 192-frame buffers (ADR 0021's amendment), 32 voices were far
  over: ADDITIVE 248.9% of real time, 23 of 24 lines past the slow-core
  budget (#379). That is why the budget stays at 16.
- **The check renders the budget.** The voice budget check renders 16
  voices, the budget, not the voice limit. It gains a sampled scenario:
  16 voices of two parts looping a stereo sample at 44.1 kHz, filtered,
  with LFOs on the loop's length and start, the dearest way a sample
  plays. On desktop it costs about what a mid-priced model does (11.8% of
  real time, beside VA's 11.2% and ADDITIVE's 27.3%, on a busy host): a
  sample part reads its frames one at a time, where a model renders a
  block.
