# 27. Synth sends are shared, stereo and set per project

Date: 2026-12-17

## Status

Accepted. Follows up ADR 0021 (send effects out of V1) and ADR 0022
(factory presets ship dry). Decided in the design Q&A on #275.
Amended by ADR 0029: Lua switches between named spaces.
Amended by ADR 0031: instruments pan, so the dry mix is stereo.

## Context

Every instrument plays dry. Ambient and symphonic presets fake space with
detuned second parts and slow modulation, but they can't fake a hall. The
synth mix is mono: `AudioEngine::mix` sums the voices, scales each by its
Sfx or Music slider, soft-clips and writes the same sample to both
channels. "Effect" already names hitstop, shake, flash and slow-mo, so the
new processors are **sends**.

## Decision

The synth gets two **sends**, one **reverb** and one **delay**, shared by
every synth voice, as the M8's are.

- **Fed by synth voices only.** Sampled sound effects and streamed music
  play through raylib, outside the synth mixer, and don't reach them.
- **Per-voice levels.** An instrument carries `reverb` and `delay_send`
  levels (0–1, default 0, so existing files stay dry), shared by both its
  parts. Not `delay`: that is already a part's start offset in ms, and a
  flat one-part instrument file couldn't tell the two apart (amended in
  #306).
  The `SRV` and `SDL` step commands override them for one step.
- **Post-fader.** A voice feeds the sends after its Sfx or Music slider,
  so a muted bus leaves no tail.
- **Stereo returns over a mono dry mix.** The reverb returns decorrelated
  left and right tails; the delay can ping-pong. Voices keep no pan.
- **Parallel.** The delay doesn't feed the reverb; both return to the
  output.
- **Set per project, in the tools window only.** The sends' settings live
  in one `sends.lua` at the project root, edited in a Sends tab: reverb
  `decay`, `tone`, `level`; delay `time` (ms), `feedback`, `tone`, `width`,
  `level`. Engine defaults apply without the file. Lua can't change them,
  so a game has one space for its whole run (amended by ADR 0029: Lua
  switches between named spaces). Saving the file applies live and lets
  tails ring; F5 clears them.
- **Delay time in milliseconds.** Each pattern keeps its own clock and a
  sound effect has none, so there is no one tempo to lock to.
- **Algorithms.** The reverb is Mutable Instruments' (Rings/Elements),
  built on the same `fx_engine` as `diffuser.rs` (one port,
  `fx_engine.rs`, serves both); the
  delay is a stereo delay with a low-pass in its feedback path.
- **Cost.** A send skips its work while nothing feeds it and its tail has
  died out. Both join the per-model benchmark and are measured on web and
  Android before release (ADR 0021).

## Considered options

- **Inserts per pattern track, or a pair per bus.** Each multiplies the
  cost and puts sounds in separate rooms, which a pixel-art game rarely
  wants.
- **Send levels per part.** Finer, but a sound effect would need a level
  on each part to get any reverb.
- **A Lua call to set the sends** (`synth.reverb{...}`), so a level could
  change its space. Left out of V1: the space is authored with the sounds,
  in the tools window. Per-scene sends, from Lua or from a future song,
  are a later design.
- **Delay time as a beat division** of the last pattern played. The echo
  would jump whenever another pattern started.
- **A stereo mixer with pan per voice first.** Most of the width comes
  from the sends' returns at a fraction of the change.
- **Freeverb or Dattorro reverbs.** Heavier; Mutable Instruments' reverb
  fits the Plaits lineage and ran on a 2012 microcontroller.
- **Chorus as a third send, and delay into reverb**, as the M8 has.
  Later, if wanted.
