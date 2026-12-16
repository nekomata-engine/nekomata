# 08: Filter, amp, aux and low-pass gate per part

**Parent:** #239 (Instruments of two Plaits-model parts replace one-voice patches)

**What to build:** Each **part** gets the M8-style tone controls ADR 0021 keeps: a multi-mode filter (type, cutoff, resonance), an amp level, a crossfade from its model's main output to its **aux output**, and an opt-in **low-pass gate** with decay and colour for a plucked sound.

**Blocked by:** 02 (Play a Plaits model from synth.sfx)

**Status:** ready-for-agent

- [ ] A part's filter type, cutoff and resonance audibly change its spectrum (measured in a test)
- [ ] A part's amp level scales it, so two parts can be balanced
- [ ] The `aux` control crossfades from the main output (0) to the aux output (1), defaulting to 0
- [ ] With the low-pass gate off (the default), a part's level comes only from its envelope
- [ ] With it on, each note-on closes filter and level together over the part's decay, coloured by its colour setting
- [ ] Filter-type constants are in the Lua `synth` table and `meta/nekomata.lua`
