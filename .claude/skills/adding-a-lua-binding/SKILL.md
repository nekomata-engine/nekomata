---
name: adding-a-lua-binding
description: Lua binding work: adding a function, field or constant to an engine table such as `gfx`, `synth`, `song`, `neko`, or changing an existing binding's signature. Not for removing or renaming one: that needs a migration decision from the user.
---

A *binding* is a Rust callback or value that user Lua reaches through an engine table. Its contract is DEVELOPING.md → "Adding Lua API bindings": the code pattern, and why a Rust `Err` returned to mlua aborts on Windows MSVC (#103). Read it first.

## Steps

1. **Place it** where CLAUDE.md's `api.rs` entry puts its kind of binding, beside its table's other bindings.
2. **Wrap it** as DEVELOPING.md shows, fallible bodies included. Done when every new `create_function` result reaches its table through `wrap`.
3. **Test it headless**, named for what the game sees:
   - A binding a game calls from `_init` or `_update`: in `src/game.rs`'s tests, build a `Game` and run Lua through `game.frame().lua`, as `reset_clears_menu_items_and_effects` does with `effect.hitstop` (audio bindings take `lock_engine_for_test` first).
   - A `_draw`-time binding, or a bad argument raised at the game's line: in `src/session.rs`'s tests, as `a_bad_synth_table_is_a_catchable_error_at_the_games_line` does.
4. **Mirror it in `meta/nekomata.lua`.** `meta/README.md` maps each kind of Rust change to its annotation. Put it in the group it belongs to (`-- ## ` titles). Done when the `---@param` / `---@return` lines match the Rust signature, optional arguments included. The first sentence of its comment is its note in the manual's cheatsheet: `just cheatsheet` writes that.
5. **Document it in its chapter of the manual**: `NEKOMATA_MANUAL.md` lists the chapters and the table each is about. `manual/cheatsheet.md` is generated (step 4).
6. **Offer its asset names.** When a parameter names an image, a music track or a sample, add the function to `asset_named_after` in `src/lsp/completion.rs`, a line to `tests/lsp/completion.rs`, and its row in the table of `manual/code-editors.md`, "Asset names". A unit test there fails for a `gfx` or `music` function that takes a string first and is in neither list.
7. **Use the glossary's words** (`GLOSSARY.md`) in the binding's name, its doc comment, the meta entry and the manual.
8. **Run `just ok`** and read its output for `lint-lua`: it checks the Lua against the new meta entry, and is skipped without lua-language-server. When it was skipped, say so. A binding inside gated code also needs `just build-web` and `just build-android` (CLAUDE.md → Platform gating).

## Done

Every callback wrapped, a headless test going red without the binding, the meta mirror and the manual matching the signature, `just ok` green with `lint-lua` run or its skip reported.
