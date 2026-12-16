# 14: Migrate patch files and retire waveforms

**Parent:** #239 (Instruments of two Plaits-model parts replace one-voice patches)

**What to build:** Close the expand-contract: existing projects move to instruments, and the old one-voice path goes away. A migration script turns each patch file into a one-part instrument file, maps each **waveform** (SINE, SAW, SQUARE, NOISE, TRIANGLE) to the nearest **model** and settings, its envelope and slide to modulators, and rewrites pattern files' links. The examples move over, and the waveform constants, the old oscillator and the patch editor are removed.

**Blocked by:** 03 (Port the original pitched models), 04 (Port the noise and percussion models), 12 (Instrument files), 13 (The instrument editor)

**Status:** ready-for-agent

- [ ] The script migrates a project's patch files and rewrites its pattern files' `require` links, and is idempotent
- [ ] Each waveform maps to a documented model and settings, and a test checks each migrated example sound stays close to the original (pitch and level)
- [ ] The band example's patch files are migrated and `the_band_example_plays_its_pattern_files` still passes
- [ ] `examples/jumper.lua`'s land and coin sounds are one instrument each, and its pattern uses instruments
- [ ] The waveform constants and the old oscillator are gone from the engine, the Lua API and `meta/nekomata.lua`
- [ ] The glossary drops the 'planned' marks from the new terms and retires patch, waveform and shape parameter; ADR 0021 is marked Accepted
- [ ] The changelog entry tells users how to run the migration
