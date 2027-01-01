# 21. Instruments of two Plaits-model parts replace one-voice patches

Date: 2026-12-16

## Status

Accepted. Supersedes the one-voice **patch** of ADR 0005 and turns ADR
0014's patch files into instrument files under `instruments/`. Extended by ADR
0048: instrument files always list their modulators. Amended 2027-01-01: a
model part plays without its constant offset (see the end).

## Context

A patch describes one voice: one waveform (SINE, SAW, SQUARE, NOISE), one
shape parameter, one envelope. Sounds built from more than one voice can't
be one patch. `examples/jumper.lua` fires two `synth.sfx` calls for its
land thud (a sliding square plus a noise burst) and for its coin jingle,
where the second blip's "a moment later" is faked with a slow attack. A
pattern track can't play such a sound at all: it holds one patch.

The model to grow into is the Dirtywave M8 instrument: an oscillator with
model-specific controls, a filter, an amp, and a few modulation slots that
each aim an envelope or LFO at a parameter. The oscillator source is
Mutable Instruments Plaits rather than Braids (the M8's Macrosynth). Plaits
is MIT-licensed code like Braids. It renders in float at 48 kHz, close to
nekomata's own rate, where Braids is fixed-point at 96 kHz. It shipped with
16 models, including eight noise and percussion models (swarm, filtered
noise, particle noise, inharmonic string, modal resonator, bass drum,
snare, hi-hat) that suit sound effects. A 2023 firmware update added eight
more (virtual analog with filter, phase distortion, three 6-op FM banks,
wave terrain, string machine, chiptune), for 24 in all.

## Decision

**An instrument is up to two parts. Each part is a Plaits model with its
own placement, filter, amp and modulators.**

- **Instrument.** The sound a pattern track or a `synth.sfx` call plays.
  It carries a base frequency that a note overrides, and a name. Step
  volume (ADR 0020) and step slide (ADR 0016) apply to the whole
  instrument, as the M8's phrase volume and `PSL` do: a glide moves every
  unpinned part and keeps each part's offset.
- **Part.** One Plaits model with its controls (harmonics, timbre, morph),
  a placement (transpose in semitones, detune in cents, an optional pin to
  a fixed pitch, a start delay in ms), a multi-mode filter (type, cutoff,
  resonance), an amp level, and four modulator slots. Two parts at most.
- **Modulators.** Four per part, each an AHD, ADSR or DRUM envelope or an
  LFO, aimed at one part parameter with an amount. Envelopes time in ms.
  An LFO's rate is in Hz or a beat division synced to the **pattern
  clock**. A synced LFO played as a sound effect, which has no clock, uses
  a default tempo of 120 bpm; in a pattern it keeps the pattern's tempo,
  and its beat divisions are note values in 4/4, `synth.SYNC_4_1` to
  `synth.SYNC_1_32` with triplets (settled in #250). A note-off releases ADSR modulators and every one aimed
  at the level; an AHD or DRUM modulator aimed elsewhere runs its course,
  so a patch's slide (an AHD ramp with an endless hold aimed at the pitch)
  plays as it always has (settled in #248). Modulators step once per
  12-sample block (0.25 ms), Plaits' block, and their level and offsets
  ramp linearly across it; a gate change starts a new block on its
  sample, so a note-off still releases where it lands (settled in #441,
  for slow phone cores).
- **One voice is one sounding instrument.** It has one voice id: stop
  releases every part and cancels parts whose delay hasn't run out, and
  stealing takes the whole instrument.
- **Files and migration.** A patch file becomes an **instrument file**,
  still linked from pattern files by `require` (ADR 0014 stands), from its
  own `instruments/` folder. `nekomata migrate` moves old patch files there,
  mapping each waveform to the nearest model (by spectrum, with the level
  made up on the volume) and relinking every `require`. The waveforms are
  then gone, not kept beside the models: a `synth.SINE`, a `wave` field, a
  pattern's `patches` key or a `require("patches.x")` is an error that
  names the migration, rather than a sound that plays silence.
- **The full model set.** Every Plaits model, the 2023 additions included:
  chiptune suits a pixel-art engine, and the extra pitched models widen
  what one part can do.
- **Licence.** The Plaits and stmlib code is MIT, compatible with ADR
  0006; the port keeps Émilie Gillet's notice in `THIRD_PARTY_LICENSES.md`.
  Nekomata's model documentation is written from scratch: the Plaits and
  Braids manual text and the M8 manual are not reused.
- **48 kHz.** The engine runs at 48 kHz, and raylib's audio device is
  opened at that rate, converting where the hardware differs. Plaits'
  tables and tuning are used as generated, and browsers and Android
  usually run at 48 kHz natively.
- **Plaits' low-pass gate is opt-in.** By default a part's level comes
  from its modulators alone. A part can turn on Plaits' low-pass gate,
  with its decay and colour, for the hardware's pluck. Models that shape
  their own decay (drums, string, modal, 6-op FM) are triggered on every
  note-on either way. Off, the gate costs nothing; on, its envelope steps
  once per 12-sample block and a two-pole low-pass filter runs per sample,
  as Plaits' does. On, it shapes the level on top of the part's envelope.
- **Main to aux crossfade.** Each Plaits model renders a second, aux
  output with a variant of its sound. A part's `aux` control (0 to 1,
  default 0) crossfades from the main output to the aux one, and a
  modulator can sweep it.
- **6-op FM plays one DX7 voice per instrument.** Plaits' bundled DX7
  cartridge patches are Yamaha's, and their rights don't come from the
  MIT notice. An instrument file instead carries one DX7 voice, imported
  from a `.syx` file the game author provides; nekomata ships a few
  voices of its own as defaults.
- **One 6-op FM model, with velocity on harmonics.** Plaits' three 6-op FM
  slots differ only in their bank, so they become one model: 22 models in
  all. Its `harmonics` control, no longer picking a patch, sets the DX7
  voice's velocity, which the voice's own velocity sensitivity turns into
  operator levels. It is the only way to play a DX7 voice softer: a step
  volume scales loudness, not velocity.
- **Denormals in the code, 16 voices of two parts.** The port flushes
  tiny values to zero in its own feedback loops and decay tails, so the
  web build, which has no flush-to-zero mode, stays fast. The audio
  thread does not turn on the CPU's flush-to-zero mode: Rust code assumes
  the default floating-point environment, and changing it from inside
  Rust is undefined behaviour, so the port's own flushing is the guard on
  every target (settled in #241). The port ships
  a per-model benchmark test, and web and Android are measured against it
  before release.

## Out of scope for V1

The M8 table micro-sequencer, sample-rate and bit-depth reduction
(DEGRADE, REDUX), the limiter (LIM), TRIG and TRACKING modulators, send
effects and EQ.

## Considered options

- **Layers of whole patches.** An instrument as a list of today's patches,
  each placed by transpose, detune, pin and delay. Smallest change, but it
  keeps the four bare waveforms and leaves modulation at one envelope per
  voice.
- **Braids models** (the M8 Macrosynth's 47 shapes). Rejected for Plaits:
  fixed-point code tuned for 96 kHz, whose tables and aliasing headroom
  both need reworking at 44.1 kHz, and fewer models suited to sound
  effects.
- **Ticks for every time value**, as the M8 does. A sound effect has no
  tempo, and a tick at 120 BPM is about 21 ms, too coarse for a click-free
  attack. A sync switch on every time value was deferred: it doubles every
  time field, and it can be added later without breaking files.
- **Regenerate the Plaits tables for 44.1 kHz.** Keeps nekomata's rate,
  but touches every rate-dependent table and constant in the port.
- **Follow the device's rate at runtime.** Flexible, but makes every
  table and constant depend on a value only known at startup.
- **Ship the Plaits DX7 banks**, or write 96 nekomata patches to replace
  them. The first ships data we have no clear right to; the second is a
  lot of sound design before anyone can use the model.

## Measured cost

Plaits compiled natively (C++ `-O2`, a shared 2.1 GHz Xeon, one core,
flush-to-zero on): one part costs 0.1–0.7% of the core in real time,
median 0.3%; 32 parts of the median model cost about 10%, of the most
expensive (2-op FM) about 22%. Without flush-to-zero the decaying models
(string, modal, drums, particle, chord) run 3–7× slower, and 32 string
parts need more than the whole core. Wasm has no flush-to-zero mode.
Each part needs about 27 KB of state and work buffer.

## Amendment, 2026-12-21 (the budget on slow cores)

- **The budget holds on slow cores.** On a Galaxy S23 a game playing 16
  voices of two ADDITIVE parts lost a tenth of its audio to underruns,
  while `just bench-android` passed: the bench ran on a fast core, and
  pinned to the phone's in-order Cortex-A510 cores the same mix needed
  127% of real time (#376). The **voice budget** (16 voices of two parts,
  any model) is still promised on every target. A target that can't play
  the dearest model at the full budget is an engine bug to fix, not a
  smaller budget for that target.
- **How Android is measured.** Besides the fast-core run, the Android
  bench renders the budget pinned to the phone's slowest cores, in the
  192-frame (4 ms) buffers a low-latency AAudio stream asks for. That run
  passes when the mean buffer takes at most 0.8 of real time and the
  99th-percentile buffer at most 1.0: there is no performance hint and no
  fast core to fall back on in the phones it stands for.
- **A fast core for the audio thread.** On API 33 and up the audio thread
  opens an `APerformanceHint` session on its first burst, with the burst's
  duration as the target, and reports each burst's work time, so the
  scheduler moves it to a core that keeps up (#432). The calls are looked
  up at runtime: below API 33 the game plays as before.
- **Considered and rejected.** A smaller `MAX_VOICES` on Android: a game
  that plays clean on desktop would steal voices on a phone (ADR 0046 later
  chose that over crackling, for the voices past the budget). Pinning the
  audio thread to the fast cores with `sched_setaffinity`: it fights the
  scheduler and some vendors' cpusets refuse it (ADR 0046 later chose
  that too). A larger AAudio buffer
  helps a late burst, not a mix that needs more than real time, and adds
  latency to every game.

## Amendment, 2027-01-01 (no constant offset)

- **A model part's offset is taken out in its tone.** Several models put out
  a constant offset: a narrow `VA` pulse is nearly all offset, and a
  `VA_VCF`, wave terrain or FM part can carry a large one. Nobody hears it,
  it takes headroom, and it counted as loudness, so presets that sounded far
  too quiet measured level (#673). The part's tone runs a one-pole high-pass
  at 5 Hz after the aux crossfade, where one filter covers both outputs and
  the degrade, and ahead of the low-pass gate and the level, which would turn
  an offset into a thump as they close.
- **The models keep their own output.** The port still matches Plaits'
  recordings; only what the mixer does with it changed.
- **5 Hz.** The fundamentals of the kicks and basses stay within 0.2 dB. A
  higher cutoff would follow a moving control sooner, but would bend the
  waves of the lowest notes.
- **Loudness is measured from 20 Hz up**, in the tests that hold the presets
  (ADR 0022) and the model inits level, so an offset can't pass for it.
- **Sample parts are left alone.** Their sound is the author's file.
