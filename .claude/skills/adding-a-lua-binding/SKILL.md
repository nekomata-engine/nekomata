---
name: adding-a-lua-binding
description: Adding a Lua binding (a function, field or constant on an engine table such as `gfx`, `synth`, `song`, `neko`) or changing an existing binding's signature. Not for removing or renaming one: that needs a migration decision from the user.
---

A **binding** is a Rust callback or value that user Lua reaches through an engine table. Its contract is the engine's sharpest gotcha: a Rust `Err` returned to mlua longjmps through Rust frames and aborts on Windows MSVC (#103). DEVELOPING.md → "Adding Lua API bindings" says why and shows the code; read it before step 2.

## Steps

1. **Place it.** A binding that closes over an engine handle (input, audio, songs, effects, save, images) goes in `src/api/engine.rs`; one that draws during `_draw` stays with the drawing closures in `src/session.rs`; the rest go in `src/api.rs`. Put it beside its table's other bindings.
2. **Wrap it.** Attach every callback through `wrap(lua, raw, "<table>.<name>", &[types])`, stable and scoped callbacks alike. A body that can still fail after validation returns `caught(result)` and passes through `fallible_at_caller` before `wrap`. Done when no new `create_function` result reaches a table without `wrap`.
3. **Test it headless.** A behaviour test in `src/game.rs`'s tests (`project(&[...])` + `build`, then run Lua through `game.frame().lua`), named for what the game sees (`an_exported_game_switches_spaces_from_lua`). A bad argument is a Lua error naming the game's line: test that too when the binding is fallible.
4. **Mirror it in `meta/nekomata.lua`.** `meta/README.md` maps each kind of Rust change to its annotation. Done when the `---@param` / `---@return` lines match the Rust signature, optional arguments included.
5. **Document it in `NEKOMATA_MANUAL.md`**, under the table's `### \`<table>\`` section of `## Lua API`, and in its Cheatsheet when the table lists its functions there.
6. **Use the glossary's words** (`GLOSSARY.md`) in the binding's name, its doc comment, the meta entry and the manual.
7. **Run `just ok`.** It lints the Lua against the new meta entry. A binding inside gated code also needs `just build-web` and `just build-android` (CLAUDE.md → Platform gating).

## Done

Every callback wrapped, a headless test going red without the binding, the meta mirror and the manual matching the signature, `just ok` green.
