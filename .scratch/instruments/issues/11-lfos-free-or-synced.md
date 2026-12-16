# 11: LFOs, free or synced to the pattern clock

**Parent:** #239 (Instruments of two Plaits-model parts replace one-voice patches)

**What to build:** A **modulator** slot can be an **LFO** with a rate either in Hz or as a beat division locked to the **pattern clock** (ADR 0021). In a pattern, a synced LFO follows the pattern's tempo; played as a sound effect, which has no clock, it uses a stated default tempo.

**Blocked by:** 09 (Four modulator slots per part), 10 (Patterns play instruments)

**Status:** ready-for-agent

- [ ] An LFO aimed at a parameter repeats its contour at a rate in Hz
- [ ] A synced LFO in a pattern completes its cycle in the stated number of steps at the pattern's tempo, measured in a test
- [ ] A synced LFO played through `synth.sfx` runs at the documented default tempo
- [ ] LFO shape and rate constants are in the Lua `synth` table and `meta/nekomata.lua`
