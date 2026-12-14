# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

Nekomata is a 2D game engine for making pixel-art games in **Lua 5.5**. The engine
itself is written in **Rust** (edition 2024) and renders via `sola-raylib`. Lua
runs through `mlua` (vendored lua55). It features live reload, single-command
cross-platform export, and a built-in pause menu with input remapping.

The binary is `nekomata`. A shipped desktop game is the engine binary with a
`.neko` bundle appended ("fused mode") — at startup the binary detects an
appended bundle and runs the embedded game directly, skipping the CLI. An
Android game is an APK holding `libnekomata.so` per ABI and the bundle at
`assets/game.neko`, written by `nekomata export --target android`.

## Commands

Tasks run through `just` (see `justfile`):

- `just ok` — the full gate: changelog drift check, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, then clippy and tests again on the LuaJIT flavor. The pre-push git hook runs this; run it before pushing. (`just setup` once per clone installs the hook via `core.hooksPath`.)
- `just test` / `cargo test` — run tests. Single test: `cargo test <name>` or `cargo test --test <file>`.
- `just fmt` — `cargo fmt` plus `deno fmt` on markdown/html.
- `just example <name>` — run an example in dev mode (live-reload). Flat file (`hello_nekomata`) or directory with `main.lua` (`spr`). `just examples` runs them all.
- `just run` — runs `examples/hello_nekomata.lua` in dev mode.
- `just tools [path]` — open the in-engine tools window: seven tabs (jukebox, patch editor, pattern editor, palette, tilepicker, animation editor, save inspector).
- `just cat-art` — regenerate the cat pixel art (`assets/icon.png`, `docs/images/card-logo.png`, example sprite tiles) from `scripts/gen_cat_art.py` (needs Pillow).
- `just licenses` — regenerate `THIRD_PARTY_LICENSES.md` (needs `cargo-about`). Done at release prep; CI does not check it.
- `just changelog` — regenerate `CHANGELOG.md` from Conventional Commits since the fork point (needs `git-cliff`, full history + tags); `just ok` and CI fail if it drifts.
- `just install` — release builds of `nekomata` and `nekomata-jit` copied to `~/.local/bin/`.
- `just build-jit` / `just ok-jit` — build, or clippy and test, the LuaJIT flavor (`--no-default-features --features luajit`, binary `nekomata-jit`, ADR 0012). Desktop-only; web and Android build the default `lua55` flavor.

Web (wasm) build, `target_os = "emscripten"`, needs `emcc` on PATH:
- `just setup-web` then `just build-web` — builds the game-agnostic wasm runtime into `target/web/`.
- `just example-web <name>` — rebundle a different game without rebuilding the runtime.
- `just serve-web` — serve `target/web/` on :3535.

Android build, needs the NDK (r27d) and the Rust Android targets (see
`DEVELOPING.md` "Android Build Notes"):
- `just build-android [abi...]` — builds `libnekomata.so` per ABI, runs the
  symbol audit, and assembles the export template `target/android-template/`.
  `--crash-test` adds the `debug.nekomata.crash` trigger (never in games).

CLI subcommands (`src/lib.rs` `Command` enum): `run`, `dev`, `init`, `tools`,
`templates {list,clear}`, `export`, `update`, `refresh`, `font`.

## Architecture

The engine is a library crate (`[lib] nekomata`) with a thin binary on top
(ADR 0009). Cargo.toml lists only `rlib`; Android builds the `cdylib` with
`cargo rustc --lib --crate-type cdylib` (a listed `cdylib` breaks the web link
and collides with the bin's output names on web and Windows). The Rust source is flat under `src/` with a few
subdirs. Key modules:

- `lib.rs` — the library root: declares every module (all private to the crate) and holds the clap CLI types plus `nekomata::main()`, the only public entry. Dispatch: on web it runs `/game.neko` (the JS shell writes it into the wasm VFS before `main()`); on desktop it runs an appended bundle (fused mode), otherwise parses the CLI.
- `main.rs` — the `nekomata` binary, one line: `nekomata::main()`. Desktop and web both build the bin (emcc links it into `.js`/`.wasm`); Android has no bin and loads the library as `libnekomata.so`.
- `android/` — the Android port. `entry.rs` is the only Android entry: the C `main` raylib's glue calls (reads the bundle from APK assets and runs it like fused mode), the `ANativeActivity_onCreate` forwarder, logcat, the data path, and the panic/signal crash loggers. `crash_report.rs` writes `error.txt` (async-signal-safe; host-tested), `immersive.rs` hides the system bars over JNI. `apk_layout.rs` holds the APK/template paths export and runtime share, so it also compiles on desktop.
- `android_export.rs` — `nekomata export --target android` (desktop-only): package name, manifest, template check, APK writing and signing with the `apk` crate.
- `session.rs` (the largest module) — the run loop: load script, drive `_config`/`_init`/`_update`/`_draw`, live-reload on file save (F5 resets state).
- `api.rs` — Lua bindings. Exposes the engine API tables to Lua (`gfx`, `input`, `sfx`, `music`, `neko`, etc.). `meta/nekomata.lua` is the LSP-facing type/annotation mirror of this surface (so user code doesn't trip `lowercase-global`).
- `assets.rs` / `vfs.rs` — asset loading and the virtual filesystem abstraction (same code path for on-disk dev assets and bundled `.neko` archives).
- `export.rs` / `bundle.rs` / `templates.rs` — cross-platform export. Per-platform runtime templates auto-fetch by version (SHA-256 verified), then a `.neko` bundle is appended (desktop) or packed into the APK (Android).
- `input.rs` / `keymap.rs` / `pad_map.rs` — input, plus Pico-8-style per-game key/gamepad remapping (override replaces defaults).
- `pause/` + `menu_items.rs` — built-in pause menu (settings, input config) and Lua-registered custom menu items (`neko.menu_item`).
- `save.rs` / `settings.rs` / `game_id.rs` — per-game persistence. `game_id` namespaces save data across every target (native data dir, web localStorage, the Android app's data folder, macOS CFBundleIdentifier, and the Android package name).
- `tools/` — the tools window (`mod.rs` holds the run loop and the `TABS` / `TAB_KEYS` tab table) and its tabs: `jukebox`, `patches` (patch editor), `patterns` (pattern editor), `color_palette`, `tilepicker`, `animations` (animation editor), `save_inspector`. The editors' document models (`patch_doc`, `pattern_doc`, `anim_doc`) do no drawing, so they are tested without a window. Desktop-only (`#[cfg(desktop)]`).
- `capture.rs`, `font_bake.rs`, `macos_app.rs`, `icon.rs` — desktop-only utilities (`icon.rs` is a no-op on web).

`runtime/nekomata.lua` + `runtime/util.lua` are Lua shipped into every game.

### Platform gating

Gate on the cfg aliases `build.rs` defines (via `cfg_aliases`), never on a
raw `target_os = "emscripten"` / `"android"`:

- `web` — `target_os = "emscripten"`
- `android` — `target_os = "android"`
- `desktop` — `not(any(web, android))`
- `luajit` — the `nekomata-jit` build flavor (`feature = "luajit"`); gate code
  or tests that must tell the Lua VMs apart on it

Web and Android are real build targets and frequent sources of breakage;
`just build-web` and `just build-android` both have to stay green. Anything filesystem-, CLI-, or native-toolchain-bound is
gated `#[cfg(desktop)]` (CLI dispatch, export, templates, init, update,
refresh, launcher, tools, capture, font bake, the live-reload watcher).
Platform arms inside core modules (save/settings paths, logging) take
`#[cfg(web)]` / `#[cfg(android)]`. `Cargo.toml` target tables can't see
the aliases, so they're the one place that names `target_os`: export-only
deps are gated there to keep the wasm build green (e.g. `ureq`/`ring`
don't build for wasm). When adding deps or modules, consider whether they
compile on wasm and Android. A lib crate's `dead_code` lint differs from a
bin's: code used only by a desktop-gated caller needs the same gate (there
is no crate-wide allow; check the web and Android builds for warnings).

## Lua conventions (for engine API, examples, and templates)

- 2-space indent. `snake_case` locals/functions/fields, except module/class tables, which are `Capitalized` even as locals (`local Enemy = {}`, `local Player = require("player")`).
- `SCREAMING_SNAKE_CASE` for file-scope constants and the engine's `gfx.COLOR_*` table.
- Engine API tables are lowercase (`gfx`, `input`, `sfx`, `music`, `neko`) — declared in `meta/nekomata.lua` so the LSP treats them as predefined.
- **Cross-frame globals are `Capitalized`.** The canonical game-state container is `State = { ... }` set **only inside `_init`** — because live reload re-execs the chunk every save, a `local State` at module scope would be obliterated on each edit. Module imports kept across reloads (`Player = require("player")`) are likewise capitalized.

These rules live in `.luarc.json` and the `nekomata init` template; every example
under `examples/` follows them. Full rationale in `DEVELOPING.md`.

## Conventions

- PRs are renamed to follow Conventional Commits.
- `THIRD_PARTY_LICENSES.md` is generated; don't hand-edit. Regenerated with `just licenses` at release prep (see `DEVELOPING.md`).
- `CHANGELOG.md` is generated by `git-cliff` (`cliff.toml`, range `FORK_POINT..HEAD` in the justfile); don't hand-edit. Only tagged versions render, so it only changes at release time (procedure: `DEVELOPING.md` → Release Prep). Commit subjects are the changelog text, so write them for readers.

## Agent skills

### Issue tracker

GitHub Issues on `nekomata-engine/nekomata`, via the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

The five default labels: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: one `GLOSSARY.md` + `docs/adr/` at the repo root. See
`docs/agents/domain.md`.

<!-- rtk-instructions v2 -->
# RTK (Rust Token Killer) - Token-Optimized Commands

## Golden Rule

**Always prefix commands with `rtk`**. If RTK has a dedicated filter, it uses it. If not, it passes through unchanged. This means RTK is always safe to use.

**Important**: Even in command chains with `&&`, use `rtk`:
```bash
# ❌ Wrong
git add . && git commit -m "msg" && git push

# ✅ Correct
rtk git add . && rtk git commit -m "msg" && rtk git push
```

## RTK Commands by Workflow

### Build & Compile (80-90% savings)
```bash
rtk cargo build         # Cargo build output
rtk cargo check         # Cargo check output
rtk cargo clippy        # Clippy warnings grouped by file (80%)
rtk tsc                 # TypeScript errors grouped by file/code (83%)
rtk lint                # ESLint/Biome violations grouped (84%)
rtk prettier --check    # Files needing format only (70%)
rtk next build          # Next.js build with route metrics (87%)
```

### Test (60-99% savings)
```bash
rtk cargo test          # Cargo test failures only (90%)
rtk go test             # Go test failures only (90%)
rtk jest                # Jest failures only (99.5%)
rtk vitest              # Vitest failures only (99.5%)
rtk playwright test     # Playwright failures only (94%)
rtk pytest              # Python test failures only (90%)
rtk rake test           # Ruby test failures only (90%)
rtk rspec               # RSpec test failures only (60%)
rtk test <cmd>          # Generic test wrapper - failures only
```

### Git (59-80% savings)
```bash
rtk git status          # Compact status
rtk git log             # Compact log (works with all git flags)
rtk git diff            # Compact diff (80%)
rtk git show            # Compact show (80%)
rtk git add             # Ultra-compact confirmations (59%)
rtk git commit          # Ultra-compact confirmations (59%)
rtk git push            # Ultra-compact confirmations
rtk git pull            # Ultra-compact confirmations
rtk git branch          # Compact branch list
rtk git fetch           # Compact fetch
rtk git stash           # Compact stash
rtk git worktree        # Compact worktree
```

Note: Git passthrough works for ALL subcommands, even those not explicitly listed.

### GitHub (26-87% savings)
```bash
rtk gh pr view <num>    # Compact PR view (87%)
rtk gh pr checks        # Compact PR checks (79%)
rtk gh run list         # Compact workflow runs (82%)
rtk gh issue list       # Compact issue list (80%)
rtk gh api              # Compact API responses (26%)
```

### JavaScript/TypeScript Tooling (70-90% savings)
```bash
rtk pnpm list           # Compact dependency tree (70%)
rtk pnpm outdated       # Compact outdated packages (80%)
rtk pnpm install        # Compact install output (90%)
rtk npm run <script>    # Compact npm script output
rtk npx <cmd>           # Compact npx command output
rtk prisma              # Prisma without ASCII art (88%)
```

### Files & Search (60-75% savings)
```bash
rtk ls <path>           # Tree format, compact (65%)
rtk read <file>         # Code reading with filtering (60%)
rtk grep <pattern>      # Search grouped by file (75%)
rtk find <pattern>      # Find grouped by directory (70%)
```

### Analysis & Debug (70-90% savings)
```bash
rtk err <cmd>           # Filter errors only from any command
rtk log <file>          # Deduplicated logs with counts
rtk json <file>         # JSON structure without values
rtk deps                # Dependency overview
rtk env                 # Environment variables compact
rtk summary <cmd>       # Smart summary of command output
rtk diff                # Ultra-compact diffs
```

### Infrastructure (85% savings)
```bash
rtk docker ps           # Compact container list
rtk docker images       # Compact image list
rtk docker logs <c>     # Deduplicated logs
rtk kubectl get         # Compact resource list
rtk kubectl logs        # Deduplicated pod logs
```

### Network (65-70% savings)
```bash
rtk curl <url>          # Compact HTTP responses (70%)
rtk wget <url>          # Compact download output (65%)
```

### Meta Commands
```bash
rtk gain                # View token savings statistics
rtk gain --history      # View command history with savings
rtk discover            # Analyze Claude Code sessions for missed RTK usage
rtk proxy <cmd>         # Run command without filtering (for debugging)
rtk init                # Add RTK instructions to CLAUDE.md
rtk init --global       # Add RTK to ~/.claude/CLAUDE.md
```

## Token Savings Overview

| Category | Commands | Typical Savings |
|----------|----------|-----------------|
| Tests | vitest, playwright, cargo test | 90-99% |
| Build | next, tsc, lint, prettier | 70-87% |
| Git | status, log, diff, add, commit | 59-80% |
| GitHub | gh pr, gh run, gh issue | 26-87% |
| Package Managers | pnpm, npm, npx | 70-90% |
| Files | ls, read, grep, find | 60-75% |
| Infrastructure | docker, kubectl | 85% |
| Network | curl, wget | 65-70% |

Overall average: **60-90% token reduction** on common development operations.
<!-- /rtk-instructions -->