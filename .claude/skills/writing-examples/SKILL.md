---
name: writing-examples
description: Writing or changing a game in `examples/`, or Lua shipped in `runtime/`.
---

An example is a small game that shows one part of the engine off, and it is what users copy. It follows DEVELOPING.md → "Lua style" (`snake_case` locals, `Capitalized` module tables and cross-frame globals, `SCREAMING_SNAKE_CASE` constants, `State` set only in `_init` so it survives live reload).

## Looking up the API

- **Signatures**: `meta/nekomata.lua`, the typed index of every engine table. Search it by name.
- **Behaviour**: `NEKOMATA_MANUAL.md` → `## Lua API`, one `###` section per table. Read the one section you need, never the whole manual.
- **Callbacks** (`_config`, `_init`, `_update`, `_draw`): the manual's `### Callbacks`; live reload's rules: `### Writing Reload-Friendly Scripts`.
- An existing example often already does the thing: `ls examples/`.

## New example

1. **Layout**: a single `examples/<name>.lua`, or `examples/<name>/main.lua` when it carries assets (`band` has instruments, songs and sends; `snake` has sfx).
2. **List it** in the justfile's `examples` recipe.
3. **Test it headless** in `src/session.rs`'s tests: `load_example("examples/<name>...")`, step `_update` from Lua, and assert on `State`. Name the test for what the example does (`the_scrolling_example_keeps_its_camera_inside_the_level`).

## Done

- The behaviour test in `session.rs` passes and goes red when the example breaks; `every_example_script_parses` alone doesn't count.
- `just ok` green, which lints the Lua against `meta/nekomata.lua`.
- Run it with `just example <name>` when a display is available; otherwise say it was tested headless only.
