# 06: 6-op FM plays a DX7 voice carried by the instrument

**Parent:** #239 (Instruments of two Plaits-model parts replace one-voice patches)

**What to build:** Plaits' three 6-op FM bank slots become one **model** (ADR 0021). Instead of choosing from Plaits' bundled Yamaha banks, an instrument carries one DX7 voice, and the model's harmonics control sets that voice's velocity. A game author can turn a DX7 voice from a `.syx` file they provide into instrument data, or pick one of a few voices nekomata ships.

**Blocked by:** 02 (Play a Plaits model from synth.sfx)

**Status:** ready-for-agent

- [ ] An instrument with the 6-op FM model and one DX7 voice plays through `synth.sfx`
- [ ] Harmonics sets the voice's velocity, and a velocity-sensitive voice changes its operator levels with it
- [ ] A converter turns a single-voice or 32-voice `.syx` file into one voice's data, rejecting malformed files with a clear message
- [ ] A few nekomata-made DX7 voices ship as defaults, and no Yamaha patch data ships
- [ ] The model matches a reference recording from Plaits' C++ code given the same voice, within the stated tolerance
- [ ] The model has a benchmark entry and denormal guards
