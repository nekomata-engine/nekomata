---
name: sound-design-by-numbers
description: Tuning how an instrument sounds: a factory preset, a model init, or an example game's instrument file. The agent can't listen, so it works from measurements and hands the listening to the user.
---

You can't hear the sound. **Measure** it instead: you report numbers and a WAV, and the user says how it sounds.

## Sources

- What makes a target sound, per model: `docs/research/factory-preset-recipes.md`.
- Instruments and parts: ADR 0021; factory presets: ADR 0022; the sends: ADR 0027.
- How a sound is measured, and the limits: `src/tools/measure.rs`'s header and constants. A model init is held to the VA init's loudness, a factory preset to its category's median, both within `LOUDNESS_TOLERANCE_DB`; peak below 1 (no clip); in tune from C2 to C6 when pitched.

## Steps

1. **Measure the starting point**: `just measure-instrument <file> [note]` prints peak, RMS and pitch per C. Record it.
2. **Change one thing**, guided by the recipe, then measure again. Repeat until the numbers sit inside the limits the matching test enforces.
3. **Run the test that guards it**: `every_factory_preset_sounds_in_tune_and_level_with_its_category` (`tools/factory_presets.rs`) for a preset, the loudness test in `tools/model_init.rs` for a model init. A new preset is also added to `examples/presets/main.lua`'s `Presets` list (the module header of `factory_presets.rs` says why).
4. **Bounce it**: `cargo run -- bounce <project> <instrument>` writes `sfx/<name>.wav` (`--wet` adds the sends, `--note` picks the note).
5. **Hand off**: give the user the WAV's path and the before/after numbers, and ask them to listen.

## Done

The guarding test green, the numbers before and after reported, and the bounced WAV with the user for the listening pass.
