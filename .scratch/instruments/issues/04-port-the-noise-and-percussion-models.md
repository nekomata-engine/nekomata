# 04: Port the noise and percussion models

**Parent:** #239 (Instruments of two Plaits-model parts replace one-voice patches)

**What to build:** Plaits' eight noise and percussion **models** become playable in a one-part instrument: swarm, filtered noise, particle noise, inharmonic string, modal resonator, bass drum, snare and hi-hat. The models that shape their own decay (string, modal and the drums) are triggered on every note-on, so they sound right with a plain amp setting.

**Blocked by:** 02 (Play a Plaits model from synth.sfx)

**Status:** ready-for-agent

- [ ] Each model plays through `synth.sfx` with its own Lua constant, documented in `meta/nekomata.lua`
- [ ] Each model matches a reference recording from Plaits' C++ code within the stated tolerance
- [ ] Each model has a benchmark entry
- [ ] Self-decaying models are triggered on every note-on and decay on their own
- [ ] The decaying models (string, modal, drums, particle) render at their measured speed with flush-to-zero off, thanks to the port's own denormal guards
- [ ] Nekomata's documentation of each model is written from scratch
