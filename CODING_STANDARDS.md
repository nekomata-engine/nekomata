# Coding standards

The rules a reviewer applies to a diff. `just ok` and CI already check
formatting, clippy, tests, changelog drift, raw `target_os` gates and Lua
lint (`just lint-lua`), so this file covers what no check can: judgement
calls, often across files. Apply every rule to every diff.

## Platform gating

Gate on the `cfg` aliases `build.rs` defines (`web`, `android`, `desktop`,
`luajit`). Pick the gate by what the code needs:

- Filesystem-, CLI- or native-toolchain-bound code is `#[cfg(desktop)]`: CLI
  dispatch, export, templates, init, share, update, refresh, launcher,
  tools, capture, font bake, the live-reload watcher.
- Platform arms inside core modules (save/settings paths, logging) take
  `#[cfg(web)]` / `#[cfg(android)]`.
- Code or tests that must tell the Lua VMs apart take `luajit`.
- A lib crate's `dead_code` lint differs from a bin's: code used only by a
  desktop-gated caller carries the same gate. There is no crate-wide allow.
- A new dependency compiles on wasm and Android, or is gated in a
  `Cargo.toml` target table (the one place that names `target_os`), as
  `rustls` (not on the web) and `ureq` (desktop only) are.

Web and Android are real targets: a diff touching gated code or deps needs
`just build-web` and `just build-android` green, not only `just ok`.

## Lua API bindings

Every Rust callback exposed to user Lua goes through `wrap` in `src/api.rs`,
stable and scoped callbacks alike (DEVELOPING.md → "Adding Lua API
bindings" says why). A new or changed binding also updates
`meta/nekomata.lua`, its LSP-facing mirror, and the manual. The first sentence
of its comment there becomes its line in the manual's cheatsheet.

## Lua code

Examples, `runtime/`, templates and Lua inside tests follow DEVELOPING.md →
"Lua style": `snake_case` locals, `Capitalized` module tables and
cross-frame globals, `SCREAMING_SNAKE_CASE` constants, `State` set only in
`_init`.

## Docs move with the code

- Doc comments describe the current behaviour. When a diff changes what a
  function does, its doc comment and the module's `//!` header change with
  it: hunt for sentences the diff made false.
- A user-facing change updates its chapter of the manual, in `manual/`. A new
  chapter also gets its line on the contents page, `NEKOMATA_MANUAL.md`.
- A change that settles or reverses something an ADR records updates that
  ADR's consequences (`docs/adr/`).
- Names in code, tests and docs use `GLOSSARY.md`'s terms.
- Generated files stay generated: `CHANGELOG.md` (`just changelog`),
  `THIRD_PARTY_LICENSES.md` (`just licenses`) and the manual's cheatsheet
  (`just cheatsheet`, from `meta/nekomata.lua`) never carry hand edits.

## Tests

- Logic lives where it can be tested without a window: each tools window
  editor's **document model** (`instrument_doc`, `song_doc`, `anim_doc`,
  `sends_doc`, `sheet_doc`, `palette_doc`) does no drawing. A test
  that needs a window is a design smell.
- A test name states the behaviour (`a_tie_with_a_step_volume_loads_and_saves`),
  not the function under test.
- A test that writes a file the code under test polls for changes sets
  the file's modification time with `File::set_modified` (`vfs::touch`
  in tests), so the change is seen without the clock ticking between
  writes.

## Commits

Commit subjects are the changelog text (Conventional Commits, `cliff.toml`):
written for a reader of release notes, saying what changed for them.

- Keep a `feat`, `fix` or `perf` subject to about 100 characters and one
  change; details go in the body.
- Give it a scope `cliff.toml` knows (`tools`, `synth`, `song`, `input`, ...),
  or it lands under "Other". Use `perf` for a speedup a player could notice:
  `refactor` is left out of the changelog.
- End the message with a `Changelog: skip` line when the commit fixes
  something no release has shipped yet, or another entry covers it.
