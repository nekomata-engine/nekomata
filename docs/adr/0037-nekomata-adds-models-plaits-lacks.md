# 37. Nekomata adds models of its own where Plaits has none

Date: 2026-12-24

## Status

Accepted. Amends ADR 0021, under which every model was one of Plaits'.

## Context

A crash built today is a long `synth.HI_HAT` beside filtered noise. All of
its metal fades on one envelope, where a cymbal's bands fade at different
rates, and no setting of the two parts an instrument has can split them. No
Plaits model does it either.

The open-source drum machines we looked at offer no code to port. The TR-808
clone among them, Yocto, makes its sound in analog circuits, its firmware
sequences and triggers them, and its repository has no licence. The original
TR-909's hats and cymbals, like all of a LinnDrum's or TR-707's sounds, were
recordings played back.

## Decision

**A model may be nekomata's own, when no Plaits model, layered, filtered
and modulated, makes the sound.**

- **Presets first.** A sound gets a model only once a factory preset has
  failed to make it. Every model is a permanent `synth` constant that must
  hold the voice budget on slow phones.
- **The same shape as a Plaits model.** Harmonics, timbre, morph, a main and
  an aux output, the same block renderer, a model init, and two factory
  presets that play it.
- **Written from how the instrument works**, from published descriptions of
  a circuit or a sound, never by copying unlicensed code or drawings.
- **Tested by its own measurements.** There is no C++ original to compare
  with, so its tests check what the design promises, such as each band's
  level and decay time.
- **The first is `synth.CYMBAL`**, for crashes and rides: harmonics from pure
  metal to noisy wash, timbre from dark to bright by balancing the low and
  high bands, morph from a short choke to a long crash, and a ride with a
  clearer ping on aux. `synth.HI_HAT` keeps the hats.

## Considered options

- **Plaits models only.** One source and one kind of test, but no crash.
- **Samples in factory presets.** The most realistic crash, but it needs
  recordings we have the rights to, grows every engine binary, and a copied
  preset would have to bring its `.wav` along.
- **Porting another open-source synth.** None of those we looked at has a
  cymbal we could use.
