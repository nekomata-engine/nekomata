# 37. Nekomata adds models of its own where Plaits has none

Date: 2026-12-24

## Status

Accepted. Amends ADR 0021, under which every model was one of Plaits'.

## Context

No Plaits model plays a cymbal. The nearest, `synth.HI_HAT`, fades all of
its metal on one envelope, where a cymbal's bands fade at different rates,
and it has no stick ping, which is what makes a ride a ride.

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
- **The first is `synth.RIDE`**, a ride cymbal: harmonics from pure metal to
  noisy wash, timbre from dark to bright by balancing the low and high bands,
  morph its decay, and the wash without the ping on aux. `synth.HI_HAT`
  keeps the hats.
- **A crash is a sample part's job** (ADR 0033). We built one, on the same
  three bands, and by ear every setting was further from a real crash than
  the `synth.HI_HAT` one it was to replace.

## Considered options

- **Plaits models only.** One source and one kind of test, but no ride.
- **One model for crashes and rides.** Its crash didn't convince, and a
  constant can't be taken back.
- **Samples in factory presets.** The most realistic cymbals, but they need
  recordings we have the rights to, grow every engine binary, and a copied
  preset would have to bring its `.wav` along. (ADR 0022's amendment of
  2026-12-24 lets a preset bring a stand-in rendered from our own synth,
  for the author's recording to replace; recordings stay out.)
- **Porting another open-source synth.** None of those we looked at has a
  cymbal we could use.
