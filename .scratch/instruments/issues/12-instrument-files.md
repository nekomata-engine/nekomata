# 12: Instrument files

**Parent:** #239 (Instruments of two Plaits-model parts replace one-voice patches)

**What to build:** **Patch files** become **instrument files**: one instrument per file under the project, holding every field this feature adds (both parts, their models, placement, filter, amp, aux, low-pass gate, modulators and a DX7 voice). Like patch files, they are plain data the tools window rewrites whole, and **pattern files** link them with `require` (ADR 0014). The pattern editor plays each track's instrument file as last saved.

**Blocked by:** 06 (6-op FM plays a DX7 voice), 07 (Two parts per instrument), 08 (Filter, amp, aux and low-pass gate), 09 (Four modulator slots), 11 (LFOs)

**Status:** ready-for-agent

- [ ] An instrument file loads, saves and loads again to the same instrument
- [ ] A saved instrument file resolves through the game's reader to the same instrument the editor holds
- [ ] Fields are written in a fixed order, and only when they apply
- [ ] A file that isn't plain data opens read-only with a clear message, as patch files do
- [ ] Pattern files link instrument files with `require`, and `pattern.compile` plays them
- [ ] The pattern editor's preview plays a track's instrument file and hot-reloads it on save
