---
name: writing-examples
description: Writing or changing a game in `examples/`, or Lua shipped in `runtime/`.
---

An example is a small game that shows one part of the engine off, and it is what users copy. Its Lua follows DEVELOPING.md → "Lua style".

## Looking up the API

- **Game-side rules**: `templates/init/nekomata_agents.md`, the guidance `nekomata init` ships into every game: API lookup through `meta/nekomata.lua` and one chapter of the manual at a time, the callbacks and live reload's rules, engine constraints. Its lookup paths (`meta/nekomata.lua`, `NEKOMATA_MANUAL.md`, `manual/`) hold in this repo too; run and lint examples with `just example` and `just lint-lua`.
- An existing example often already does the thing: `ls examples/`.

## New example

1. **Layout**: a single `examples/<name>.lua`, or `examples/<name>/main.lua` when it carries assets (`band` has instruments, songs and sends; `snake` has sfx).
2. **List it** in the justfile's `examples` recipe.
3. **Test it headless** in `src/session.rs`'s tests: `load_example("examples/<name>...")`, step `_update` from Lua, and assert on `State`. Name the test for what the example does (`the_scrolling_example_keeps_its_camera_inside_the_level`). An example that connects to a server is tested in `src/net/tests/example.rs` instead, against a `TestServer`. The stress test's scenes are tested in `src/stress_test_tests/`, a file per scene, with the helpers of `src/stress_test_tests.rs`.

## Done

- The behaviour test passes and goes red when the example breaks; `every_example_script_parses` alone doesn't count.
- `just ok` green, with its `lint-lua` run (it checks the Lua against `meta/nekomata.lua`) or its skip reported: it is skipped without lua-language-server.
- Run it with `just example <name>` when a display is available; otherwise say it was tested headless only.
