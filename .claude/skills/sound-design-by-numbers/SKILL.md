---
name: sound-design-by-numbers
description: Instrument sound tuning: a factory preset, a model init, or an example game's instrument file.
---

You can't hear the sound. **Measure** it instead: you report numbers and a WAV, and the user says how it sounds.

## Sources

- What makes a target sound, per model: `docs/research/factory-preset-recipes.md`.
- Instruments and parts: ADR 0021; factory presets: ADR 0022; the sends: ADR 0027.
- How a sound is measured and the limits: `src/tools/measure.rs`'s header and constants. Loudness is held within `LOUDNESS_TOLERANCE_DB` of a reference: the VA init's for a model init, its category's median for a factory preset. The peak stays below 1 (no clip); a pitched sound plays in tune from C2 to C6.

## Steps

1. **Measure the starting point**: `just measure-instrument <file> [note]` prints the peak, the RMS (as its distance from the VA model init) and the pitch at each C. Record it.
2. **Change one thing**, guided by the recipe, then measure again, until the numbers meet the limits:
   - A model init: the measure output shows all three directly.
   - A factory preset: its loudness reference is the category median, which only the guarding test computes. Read the peak and pitch from the measure output; for the loudness, run the test in step 3, which names a preset outside the limit and its distance from the median.
3. **Run the tests that guard it**:
   - A factory preset: `every_factory_preset_sounds_in_tune_and_level_with_its_category` (`src/tools/factory_presets.rs`). A new preset is also added to `examples/presets/main.lua`'s `Presets` list (the header of `factory_presets.rs` says why).
   - A model init: `every_model_init_sits_within_3_db_of_the_va_init` and `every_model_init_sounds_at_middle_c_and_peaks_below_full_scale` (`src/tools/model_init.rs`). No test checks a model init's tuning from C2 to C6: check it in the measure output yourself.
4. **Bounce it in a scratch copy** of the project, so the WAV stays out of the repo: copy the project folder to your scratchpad, then `cargo run -- bounce <copy> <instrument>` writes `<copy>/sfx/<name>.wav` (`--wet` adds the sends, `--note` picks the note).
5. **Hand off**: give the user the WAV's full path and the before/after numbers, and ask them to listen.

## Done

The guarding tests green, the numbers before and after reported, and the bounced WAV with the user for the listening pass.
