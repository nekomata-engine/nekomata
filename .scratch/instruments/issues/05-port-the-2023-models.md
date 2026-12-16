# 05: Port the 2023 models (except 6-op FM)

**Parent:** #239 (Instruments of two Plaits-model parts replace one-voice patches)

**What to build:** The models Plaits gained in its 2023 firmware become playable in a one-part instrument: virtual analog with filter, phase distortion, wave terrain, string machine and chiptune.

**Blocked by:** 02 (Play a Plaits model from synth.sfx)

**Status:** ready-for-agent

- [ ] Each model plays through `synth.sfx` with its own Lua constant, documented in `meta/nekomata.lua`
- [ ] Each model matches a reference recording from Plaits' C++ code within the stated tolerance
- [ ] Each model has a benchmark entry
- [ ] Each model's decaying paths have denormal guards
- [ ] Nekomata's documentation of each model is written from scratch
