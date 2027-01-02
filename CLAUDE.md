# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

Nekomata is a 2D engine for making pixel-art games in **Lua 5.5**. The engine
itself is written in **Rust** (edition 2024) and renders via `sola-raylib`. Lua
runs through `mlua` (vendored lua55). It features live reload, single-command
cross-platform export, and a built-in pause menu with input remapping.

The binary is `nekomata`. A shipped desktop game is the engine binary with a
`.neko` bundle appended ("fused mode") — at startup the binary detects an
appended bundle and runs the embedded game directly, skipping the CLI. An
Android game is an APK holding `libnekomata.so` per ABI and the bundle at
`assets/game.neko`, written by `nekomata export --target android`.

## Commands

Tasks run through `just`: `just --list` names them, with their docs. What
the list doesn't tell you:

- `just ok` is the gate the pre-push hook runs (`just setup` installs the
  hook once per clone): changelog drift, the raw-`target_os` check, Lua
  lint (`just lint-lua`, skipped without lua-language-server), rustdoc
  (`just doc-check`), fmt, clippy `-D warnings` and tests, on both Lua VM
  flavors. Run it before pushing.
- `just build-web` needs `emcc` on PATH; `just build-android` needs the NDK
  r27d and the Rust Android targets (DEVELOPING.md → "Android Build Notes").
  Run both when a change touches gated code or deps: `just ok` builds
  desktop only.
- The LuaJIT flavor (`nekomata-jit`, ADR 0012) is desktop-only; web and
  Android build the default `lua55` flavor.

CLI subcommands live in the `Command` enum in `src/lib.rs`.

## Architecture

The engine is a library crate (`[lib] nekomata`) with a thin binary on top
(ADR 0009). Cargo.toml lists only `rlib`; Android builds the `cdylib` with
`cargo rustc --lib --crate-type cdylib` (a listed `cdylib` breaks the web link
and collides with the bin's output names on web and Windows). The Rust source is flat under `src/` with a few
subdirs. Key modules:

- `lib.rs` — the library root: declares every module (all private to the crate) and holds the clap CLI types plus `nekomata::main()`, the only public entry. Dispatch: on web it runs `/game.neko` (the JS shell writes it into the wasm VFS before `main()`); on desktop it runs an appended bundle (fused mode), otherwise parses the CLI.
- `main.rs` — the `nekomata` binary, one line: `nekomata::main()`. Desktop and web both build the bin (emcc links it into `.js`/`.wasm`); Android has no bin and loads the library as `libnekomata.so`.
- `android/` — the Android port. `entry.rs` is the only Android entry: the C `main` raylib's glue calls (reads the bundle from APK assets and runs it like fused mode), the `ANativeActivity_onCreate` forwarder, logcat, the data path, and the panic/signal crash loggers. `crash_report.rs` writes `error.txt` (async-signal-safe; host-tested), `immersive.rs` hides the system bars over JNI (`jni.rs`), `gles_version.rs` tells the player of a phone without OpenGL ES 3. `perf_hint.rs` gives the audio thread an `APerformanceHint` session (API 33+, looked up at runtime) so the scheduler keeps the mix on a fast enough core, and `fast_cores.rs` keeps that thread off the phone's slow cores (ADR 0046). `apk_layout.rs` holds the APK/template paths export and runtime share, so it also compiles on desktop.
- `android_export.rs` — `nekomata export --target android` (desktop-only): package name, manifest, template check, APK writing and signing with the `apk` crate.
- `session.rs` (the largest module) — the frame loop: opens the window and audio device, holds one Game, calls `_update`/`_draw` through the Game's frame borrow, reloads assets (sprites, images, palette, samples, music, shader) when the Game says live reload is on, and runs the pause menu, shortcuts and overlays. F5 asks the Game to reset.
- `game.rs` — the **Game** (`GLOSSARY.md`): builds a project's Lua state from the VFS and the engine link (the session's window and audio handles, or `EngineLink::headless` in tests and `nekomata check`), and owns it with the bound callbacks, starting `_config` settings, last error and live reload bookkeeping. It polls for script reloads, resets, and fires menu items; all of it is tested without a window.
- `api.rs` — Lua bindings. Exposes the engine API tables to Lua (`gfx`, `input`, `synth`, `song`, `music`, `net`, `neko`, etc.); the retired `sfx` table raises on any use, naming `synth.sfx` and `nekomata migrate` (ADR 0033). `api/engine.rs` holds the bindings that close over engine handles (input, audio, songs, effects, save, images); only the `_draw`-time drawing closures stay in `session.rs`, bound through `api/draw_fns.rs`'s `DRAW_FNS` table of names and argument checks. `meta/nekomata.lua` is the LSP-facing type/annotation mirror of this surface (so user code doesn't trip `lowercase-global`).
- `audio_engine.rs` + `plaits/` — the synth mixer and the Rust port of Mutable Instruments Plaits (ADR 0021): an **instrument** of up to two **parts**, each a Plaits **model** with tone, low-pass gate and four modulators (`modulator.rs`). A part can play a **sample** in place of a model (ADR 0033): `sample/` reads `sfx/*.wav` (`wav.rs`), holds the project's samples and hands them to the mixer apart from the note-on (`bank.rs`), and plays them with play mode, start/loop/length, slices and degrade (`voice.rs`, `controls.rs`). Voices, sample parts included, feed the shared **sends** (ADR 0027): the reverb is `plaits/reverb.rs`, the delay `plaits/delay.rs`. `plaits/ride.rs` is nekomata's own model (ADR 0037), with its own tests; `plaits/reference_tests.rs` checks the others against recordings from Plaits' C++ (`scripts/plaits-ref/`, `just plaits-fixtures`); `just bench-plaits` measures them.
- `net/` — **connections** (ADR 0019), the `net` table: `mod.rs` holds the platform-neutral `Connection` and the `Connections` the engine link owns, `inbox.rs` the status and unread events, and `native.rs` (desktop and Android, one I/O thread each, with `tls.rs` for `wss://`) and `web.rs` the transports behind them. `args.rs` checks what the game passes, `lua.rs` is the binding, and `tests/` runs Lua games against `test_server.rs`.
- `song.rs` / `song_player.rs` / `song_registry.rs` — songs (ADR 0028): `song.compile`'s checks, the audio-side player (a `PatternPlayer` per track, each phrase a one-track pattern on its own pattern clock) and the game-side registry handing players to the mixer. `pattern.rs` / `pattern_player.rs` keep the engine's name from before songs replaced patterns: no Lua API or project file holds a pattern any more.
- `assets.rs` / `vfs.rs` — asset loading and the virtual filesystem abstraction (same code path for on-disk dev assets and bundled `.neko` archives). `assets.rs` reads the art's files: `SheetImages` (the sprite sheet), `read_palettes` (the source palette and its palette edits) and `compose_image`.
- `art.rs` / `palette_edits.rs` / `cell_edits.rs` — the art compose (ADR 0035, ADR 0033): `art::compose` is the one place the sprite sheet and every image are made from their source pixels, the palette edits (`palette/edits.lua`) and, for the sheet, the cell edits (`sprites/edits.lua`). `data_file.rs` holds the restricted Lua reader both edits files and the **spaces** (`sends.lua`, `sends/<name>.lua`) share: no Lua functions, and a limit on work and memory.
- `tri_batch.rs` — the **triangle batch**, `gfx.tri_batch` (ADR 0045): reads and checks its table and options without a window. `tri_batch/renderer.rs` draws it into the render target with its own shader and the depth buffer, and puts all the drawing state back.
- `export.rs` / `bundle.rs` / `templates.rs` — cross-platform export. Per-platform runtime templates auto-fetch by version (SHA-256 verified), then a `.neko` bundle is appended (desktop) or packed into the APK (Android). `left_out.rs` keeps `_config().export_exclude`'s files out of the bundle and holds export's warnings about them.
- `input.rs` / `keymap.rs` / `pad_map.rs` — input, plus Pico-8-style per-game key/gamepad remapping (override replaces defaults). `bindings.rs` lays the player's remaps over the game's defaults (`default_bindings.rs` reads `_config().default_keys` / `default_pad`) over the engine's: input resolves against the result, and only the remaps are saved. `shown_actions.rs` reads `_config().action_names`: which actions the pause menu's input screens show, and their names there. `gamepad_mappings.rs` adds nekomata's own button mappings (`assets/gamepads.txt`) to sola-raylib's database (desktop). `players.rs` keeps which device belongs to which **player** (ADR 0040) and each one's own input. `mouse_grab.rs` holds the mouse inside the game view (`input.set_mouse_grabbed`) and measures its movement (`input.mouse_delta`), over raylib on desktop and `web/neko_mouse.js` in the browser.
- `pause/` + `menu_items.rs` — built-in pause menu (settings, input config) and Lua-registered custom menu items (`neko.menu_item`).
- `ui_scale.rs` — the **interface scale**: how many times larger the pause menu, the debug overlay and script errors are drawn in a game of a high resolution (1 up to 640 pixels a side). The menu is laid out on its `UiScreen`, never on the game's resolution.
- `save.rs` / `settings.rs` / `game_id.rs` — per-game persistence. `game_id` namespaces save data across every target (native data dir, web localStorage, the Android app's data folder, macOS CFBundleIdentifier, and the Android package name).
- `tools/` — the tools window (`mod.rs` holds the run loop and the `TABS` tab table) and its tabs: `instruments` (instrument editor; `samples` lists `sfx/*.wav` with live reload, `waveform` draws a sample part's waveform and its markers), `songs` (the song editor: `songs.rs` is the phrase screen, `songs/arrangement.rs` the arrangement screen), `palette_editor` (the palette editor, ADR 0035, with `palette_preview` its cell preview and `palette_import` the palette files it imports), `sheet_editor` (the sheet editor, ADR 0033), `animations` (animation editor), `save_inspector`, `sends` (the reverb's and delay's settings). `step_doc` holds the steps the song editor reads and writes, `step_cell` the phrase screen's step cell (note, volume, command column), and `song_time` the song overview's time layout. `migrate/pattern_file.rs` reads old pattern files for `nekomata migrate`, and `migrate/sfx.rs` turns `sfx/*.wav` and `sfx.*` calls into sample instruments. The editors' document models (`instrument_doc`, `song_doc`, `anim_doc`, `sends_doc`, `sheet_doc`, `palette_doc`) do no drawing, so they are tested without a window; `model_init` holds the settings picking a model gives a part, `factory_presets` and `factory_words` hold the files New and the WORDS list copy into a project (ADR 0022), `bounce` renders instruments headless to WAV files in `sfx/` (never over a file a sample part plays) (`nekomata bounce` and the instrument editor's Bounce buttons) and, in `bounce/song`, a song to `bounces/<song>/` (`nekomata bounce --song` and the Song tab's Bounce button, ADR 0038), and the test-only `measure` renders one for its peak, RMS and pitch (`just measure-instrument`). Desktop-only (`#[cfg(desktop)]`).
- `check.rs` — `nekomata check` (desktop-only): runs a Game on `EngineLink::headless` for a number of frames, `_draw` against `DRAW_FNS`'s headless stand-ins, and fails on the first script error or a hang. `--report` writes the outcome as JSON for another program; `script_error.rs` takes the error's text apart for it (phase, message, file, line). Checks take turns over a file lock, because they share one save. `check/deadline.rs` holds the time limit of each phase, and the thread that ends the process when a game is stuck inside one C call.
- `lsp.rs` + `lsp/` — `nekomata lsp` (desktop-only, ADR 0042): the language server code editors start. `lsp.rs` is the message loop; each feature has its own file (`checks` runs `nekomata check --report` on save, `running_games` reads the game records, `completion` offers asset names, `pictures` shows an image beside its name for a plug-in that asks, `colors` gives the `gfx.COLOR_*` swatches, `code_actions` opens a file in the tools window), and they share `project`, `documents`, `text`, `lua_text` (tokens), `uri` and `marks` (what is marked, merged from its sources). Its standard output is the protocol's: nothing there may print. Tested through its messages by `tests/lsp/`.
- `game_record.rs` — the script error a running `nekomata dev` keeps in the user's cache folder for the language server, with a file lock that says the game still runs (desktop-only). `session::run` updates it each frame; it is tested on a Game without a window.
- `manual_tests.rs` — checks the manual: its contents page (`NEKOMATA_MANUAL.md`), the links between its chapters (`manual/`), and the chapters and headings that messages, the agent guidance and other documents name. Test-only.
- `cheatsheet.rs` — makes the manual's cheatsheet from `meta/nekomata.lua` (`just cheatsheet`) and checks that it's up to date. Test-only: no build of the engine has it.
- `share.rs` — `nekomata share` (desktop-only): prints a link to the website's "Share a game" form with the project's answers in it, by the ids of the form's fields.
- `capture.rs`, `font_bake.rs`, `macos_app.rs`, `icon.rs` — desktop-only utilities (`icon.rs` is a no-op on web).

`runtime/nekomata.lua` + `runtime/util.lua` are Lua shipped into every game.

`editors/` holds the editor plug-ins, thin clients of `nekomata lsp` and the CLI
(ADR 0042). `editors/zed` is a crate of its own that no cargo command at the root
builds: `just check-zed` does. `editors/vscode` is a Node package that
`just build-vscode` builds into its `.vsix`. `editors/neovim` is Lua for Neovim,
not for nekomata: `just check-neovim` lints it, and `just lint-lua` leaves it out.

`site/` is the website and its community games: Node, apart from the engine's
build, published by each merge to `main`. The `website` skill has its rules; a
game's `source` submodule moves only through the "Share a game" issue.

### Platform gating

Gate on the cfg aliases `build.rs` defines, never on a raw `target_os`
(`just ok` fails on one outside `build.rs`):

- `web` — `target_os = "emscripten"`
- `android` — `target_os = "android"`
- `desktop` — `not(any(web, android))`
- `luajit` — the `nekomata-jit` build flavor (`feature = "luajit"`)

Which gate a piece of code takes, and the lib-crate `dead_code` trap, are in
`CODING_STANDARDS.md` → "Platform gating".

## Conventions

- Review rules: `CODING_STANDARDS.md`. Lua style: DEVELOPING.md → "Lua style".
- `CHANGELOG.md`, `THIRD_PARTY_LICENSES.md` and the manual's cheatsheet are
  generated (`just changelog`, `just licenses`, `just cheatsheet`). Commit subjects are the changelog text, so write them for
  readers.

## Agent skills

### Issue tracker

Reading, filing or closing issues on `nekomata-engine/nekomata`: the `gh` commands and filing rules are in `docs/agents/issue-tracker.md`.

### Triage labels

The five default labels: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: one `GLOSSARY.md` + `docs/adr/` at the repo root. See
`docs/agents/domain.md`.
