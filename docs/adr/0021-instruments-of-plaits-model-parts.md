# 21. Instruments of two Plaits-model parts replace one-voice patches

Date: 2026-12-16

## Status

Proposed. Would supersede the one-voice **patch** of ADR 0005 and turn ADR
0014's patch files into instrument files. Open questions at the end.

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
  a default tempo.
- **One voice is one sounding instrument.** It has one voice id: stop
  releases every part and cancels parts whose delay hasn't run out, and
  stealing takes the whole instrument.
- **Files and migration.** A patch file becomes an **instrument file**,
  still linked from pattern files by `require` (ADR 0014 stands). A script
  rewrites old patch files, mapping each waveform to the nearest model.
- **The full model set.** All 24 models, the 2023 additions included:
  chiptune suits a pixel-art engine, and the extra pitched models widen
  what one part can do.
- **Licence.** The Plaits and stmlib code is MIT, compatible with ADR
  0006; the port keeps Émilie Gillet's notice in `THIRD_PARTY_LICENSES.md`.
  Nekomata's model documentation is written from scratch: the Plaits and
  Braids manual text and the M8 manual are not reused.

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

## Open questions

- **Sample rate.** Move the engine from 44.1 to 48 kHz so the Plaits
  tables stay as generated, or regenerate them for 44.1 kHz.
- **Plaits' own envelope.** Plaits has a low-pass gate and decay that run
  when a model is triggered, and some models (drums, string, modal, 6-op
  FM) shape their own decay. How these sit with the part's modulators.
- **AUX output.** Each Plaits model has a second output with a variant of
  its sound. Whether a part can choose it.
- **6-op FM banks.** Plaits' three 6-op FM models play bundled DX7
  cartridge patches whose rights don't come from the MIT notice. The full
  set needs patch data nekomata can ship: patches written for nekomata,
  or banks under a clear licence.
- **Profiling.** The cost of two parts × 16 voices on web and Android.
