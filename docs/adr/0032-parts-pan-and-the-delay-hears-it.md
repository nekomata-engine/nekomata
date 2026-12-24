# 32. Parts pan, and the delay hears where a voice sits

Date: 2026-12-21

## Status

Accepted. Amends ADR 0031, which gave pan to the instrument alone and
had the sends hear a voice before its pan, and keeps ADR 0027's send
levels per instrument. Decided in the design Q&A on #351.

## Context

An instrument has up to two parts (ADR 0021). Its mix settings, `volume`,
`reverb`, `delay_send` and `pan`, are set once for the whole instrument,
and the voice adds its parts into one mono sample before mixing it. So
the two parts can't be spread apart for width, a modulator can't move
pan (modulators belong to a part, pan to the instrument), and a voice
panned to one side echoes from both.

## Decision

- **A part has a pan**, added to the instrument's pan and the voice's
  offset (`synth.set_pan`, the `PAN` command), and the sum clamped to
  −1…1. It defaults to 0 and is saved only when not 0, so every existing
  file plays as before. The instrument's pan still places the whole
  sound; the parts' spread it. A `pan` inside a `parts` entry is that
  part's; one beside `parts`, or in a flat table, is the instrument's. In
  the instrument editor it sits next to the part's Amp.
- **`PAN` is a modulator destination** and moves the pan of the part it
  belongs to, by `amount × contour` with `amount` −1…1. A part's pan
  modulators add up, and one on the first part leaves the second where
  it is. A flat instrument's one part is the whole voice, so an LFO on
  its pan auto-pans the sound.
- **The `PAN` command and `synth.set_pan` stay the voice's**, moving every
  part together: the step has no way to name a part, and a game places a
  whole sound.
- **Volume and send levels stay per instrument.** A part's `amp` already
  sets its share of the voice (and of the sends), and a `LEVEL` modulator
  moves it.
- **The sends hear each voice after all its pans**: instrument, part,
  voice offset and modulator. A centred voice (left = right = s under
  ADR 0031's law) feeds them exactly what it fed before, so every
  existing song and preset sounds the same to the sample.
  - **The reverb stays mono-fed**, from (left + right) / 2. Rings'
    reverb, which ours ports, adds its left and right inputs into one
    too (`rings/dsp/fx/reverb.h`), and its diffuse room hides a side
    anyway.
  - **The delay takes stereo**, blended by its `width` w: the left line
    takes (1 − w)·L/2 + w·(L + R)/2 and the right line (1 − w)·R/2. At
    width 0 a voice echoes from its own side; at width 1 the ping-pong
    starts on the left whatever the pan, as it does now.
- **Bounces follow ADR 0031.** A dry bounce stays mono and ignores every
  pan, part pan and pan modulator included, since `sfx.play_ex` pans it
  again; a wet bounce applies them all.

## Considered options

- **Pan for the instrument only, a part's pan modulator moving the whole
  voice.** No change to files, but no width between the parts, and two
  parts' pan modulators would fight over one pan.
- **A part's pan replacing the instrument's.** Moving a whole sound
  effect would then take a pan on each part, ADR 0027's objection to
  per-part send levels.
- **Send levels per part, as a scale on the instrument's.** Answers ADR
  0027's objection (one setting still gives a sound effect reverb), and
  lets only the attack part reach the reverb. Two send taps per voice and
  two more fields on every part, for a sound `amp` and an envelope
  mostly make already.
- **The sends hearing the parts added together, before pan** (ADR 0031
  as it stood). Cheapest, but a voice panned hard left echoes from both
  sides.
- **A stereo reverb input**, each side fed into one half of the loop, or
  a reverb per side. The first leaves Rings' topology and risks the
  centred case; the second doubles the reverb's cost and memory.
- **A ping-pong that starts on the voice's side.** Nicer for a panned
  voice, but a centred voice would start on both sides at once, changing
  every song with a delay width above 0.

## Consequences

- The voice mixes each part to stereo before adding them: a pair of pan
  gains per part, recomputed when a part's pan moves, and a second
  accumulator for the delay's send.
- Pan reaches the delay but not the reverb: a panned voice's echoes come
  from its side while its room stays centred.
- (L + R) / 2 of a hard-panned voice is √2/2 of the centred one, so its
  reverb is 3 dB quieter (and so is its ping-pong at width 1).
- A stereo **sample** (ADR 0033) has two sides even in the centre, so its
  echoes keep its stereo image below width 1, where the delay once heard
  its two sides added together. Its reverb is unchanged.
