# 03: Port the original pitched models

**Parent:** #239 (Instruments of two Plaits-model parts replace one-voice patches)

**What to build:** The rest of Plaits' original pitched **models** become playable in a one-part instrument: waveshaping, 2-op FM, formant (grain), additive (harmonics), wavetable, chords and speech, each with its harmonics, timbre and morph controls and its **aux output** rendered.

**Blocked by:** 02 (Play a Plaits model from synth.sfx)

**Status:** ready-for-agent

- [ ] Each model plays through `synth.sfx` with its own Lua constant, documented in `meta/nekomata.lua`
- [ ] Each model matches a reference recording from Plaits' C++ code within the stated tolerance
- [ ] Each model has a benchmark entry
- [ ] Each model's decaying paths have denormal guards
- [ ] Nekomata's documentation of each model is written from scratch, not copied from the Plaits or Braids manuals
