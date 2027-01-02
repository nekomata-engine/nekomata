# Developing Nekomata

Guide to how to work on the engine.

## Style

The Rust code uses the default styles from `cargo fmt`.

Pull requests will be renamed to follow
[the Conventional Commits spec](https://www.conventionalcommits.org/en/v1.0.0/).

### Lua style

- 2 spaces for indentation. `snake_case` for locals, function names, table
  fields, and helper module names (e.g. `enemy.lua`, `local fresh_state`).
- Exception: module and class tables are `Capitalized`, local or global,
  the same as a `require` result bound to a global. A class module starts
  `local Enemy = {}` and ends `return Enemy`; a file that uses it writes
  `local Enemy = require("enemy")` or `Enemy = require("enemy")`.
- `SCREAMING_SNAKE_CASE` for compile-time-ish constants (file-scope
  `local TICK = 0.12`, `local MAX_BULLETS = 12`, the engine's `gfx.COLOR_*`
  table). Distinguishes "tunable knob" from "runtime variable."
- Engine API is lowercase (`gfx`, `input`, `synth`, `music`, `nekomata`). It's
  declared in `meta/nekomata.lua` so the LSP treats it as predefined; reads in user
  code don't trip `lowercase-global`.
- **Cross-frame globals are `Capitalized`.** This includes the canonical
  game-state container (`State = { ... }` set inside `_init`) and module imports
  kept as globals (`Player = require("player")`). The capitalization signals
  "intentional global, lives across reloads"; anything lowercase at file scope
  is treated by `lowercase-global` as an accident (forgot a `local`).
- Why `State` is a global: live reload re-execs the chunk on every saved edit. A
  `local State` at module scope would get re-bound to a fresh table every save
  and obliterate the running game. Setting `State` in `_init` (and only in
  `_init`, which only runs at startup and on F5) lets the table outlive reloads.
- If you have a real cross-frame need that isn't `State`, the convention scales:
  capitalize and document it. Module-bound require results (`Enemy`, `Bullet`)
  are the common second case.

This pattern (engine-API lowercase / game-state capitalized / locals snake_case)
is the same one shipped in `.luarc.json` and the `nekomata init` template, and is
what every example under `examples/` follows.

## License of contributions

Nekomata is dual-licensed under [MIT](LICENSE-MIT) and
[Apache-2.0](LICENSE-APACHE). Unless you explicitly state otherwise, any
contribution you submit for inclusion in Nekomata is dual-licensed the same way,
without any additional terms or conditions.

## Dependencies

Install Rust: https://rustup.rs

### Windows build prerequisites

Use the **MSVC** toolchain (`stable-x86_64-pc-windows-msvc`). The `gnu`
toolchain is not supported: it lacks `dlltool.exe`, which other deps in our tree
require, and switching does not fix the zlib issue below.

The `nekomata font bake` subcommand brings in `freetype-rs` with vendored FreeType.
FreeType's bundled build compiles libpng, which `#include`s `zlib.h`, and
freetype-sys 0.23.0 doesn't expose zlib's include path properly on Windows.

Install [vcpkg](https://vcpkg.io/) (the Microsoft C/C++ package manager), then
install zlib and point `cl` at it before building:

```pwsh
vcpkg install zlib:x64-windows-static-md
$env:CFLAGS_x86_64_pc_windows_msvc = "-IC:\vcpkg\installed\x64-windows-static-md\include"
cargo build
```

Linux and macOS find a usable zlib path automatically and don't need this step.
The canonical reference for the Windows setup is the
`Install Windows zlib for freetype-sys` step in
[check.yml](https://github.com/nekomata-engine/nekomata/blob/main/.github/workflows/check.yml).

### Third-party licenses

`THIRD_PARTY_LICENSES.md` is generated from `Cargo.lock` by
[cargo-about](https://github.com/EmbarkStudios/cargo-about) and committed. It's
regenerated as part of release prep, not on every CI run: cargo-about picks one
"representative" LICENSE file per SPDX group and the pick varies between
environments, so a CI sync check produces flaky diffs that don't reflect real
problems. Run it locally before tagging a release:

```sh
cargo install cargo-about --features cli  # one-time
just licenses
git diff THIRD_PARTY_LICENSES.md          # review
```

The accepted-licenses list lives in `about.toml`. If a new dep brings in a
license that's not in the list, cargo-about errors; add the SPDX ID after
eyeballing the terms, or replace the dep.

Code ported into nekomata's own source from another project (the Plaits port in
`src/plaits/`) isn't a crate, so cargo-about can't see it: its notice is written
into the template, `about.md.hbs`, under "Ported code".

## Docs

Documentation is written in Markdown. It's formatted with `deno fmt`, but it's
not a huge deal if there's drift there, so CI doesn't enforce this.

The user manual is the chapters in `manual/`, one file for each subject, and their
contents page, `NEKOMATA_MANUAL.md`. `nekomata init` and `nekomata refresh` copy
them into game projects under the same names, so each project carries the manual
for the version of Nekomata that built it. Document user-facing changes in the
chapter they belong to.

- Every `.md` file in `manual/` is a chapter, and has its line on the contents page,
  under its group: `- [Title](manual/<name>.md): Description.` The title is the
  chapter's `#` heading too. The website takes the order, groups, titles and
  descriptions from there, and a chapter's file name is its address: see
  [site/README.md](site/README.md#the-manuals-contents-page).
- Link to another chapter with `other.md` or `other.md#heading`, and to anything
  else in this repository with its full address: a project doesn't have it.
- `src/manual_tests.rs` checks the links, and every chapter and heading that an
  engine message, the agent guidance, a README or a skill names. It finds a heading
  named right after its file, as in `manual/migrating.md, "Migrating from patches"`.
- `manual/cheatsheet.md` is made from `meta/nekomata.lua`: run `just cheatsheet`
  after a change to that file.

`README.md` is the repo's front page: a pitch, install and hello world
that link into the manual. It names no version, so releases don't touch it.

`CHANGELOG.md` contains a list of changes for each version. It is generated
by `just changelog` and never edited by hand; `just ok` fails if it drifts. Each
version has its highlights (`docs/releases/X.Y.Z.md`), its breaking changes, then
the commit subjects by area, which `cliff.toml` reads from the commit's scope.
Documentation, tests, chores and refactors are left out. Only tagged versions
are rendered, so commits since the last tag appear at release time.

The website is in `site/`: `just site` builds and serves it, and
`site/README.md` explains it. Its manual and examples come from the latest
published release, so a change here shows up there once it ships.

## Local

After cloning, run `just setup` once. It points git at `.githooks/`, so
`just ok` runs automatically before every push (skip with `--no-verify` in a
pinch), and a `git pull` moves the community games you have in `site/` to the
versions `main` names.

`just ok` runs the changelog drift check, fmt, clippy, and tests (one of them
checks the manual's cheatsheet). Run before
any commit. The drift check needs `cargo install git-cliff` and a full clone
(history and tags). Clippy and tests run on both Lua VM build flavors.

The engine builds in two flavors, one per Lua VM (ADR 0012). The default
builds `nekomata` on Lua 5.5. The `luajit` cargo feature builds `nekomata-jit`
on vendored LuaJIT instead: `cargo build --no-default-features --features
luajit`, or `just build-jit`. mlua's Lua features can't be combined, so pass
`--no-default-features`. `just ok-jit` runs clippy and tests on that flavor
alone, and `just install` installs both binaries. Code that has to tell the
VMs apart gates on the `luajit` cfg alias from `build.rs`. A test that only
holds on one VM is gated on it, with a comment saying why. LuaJIT is
desktop-only: web and Android always build the default flavor.

`just example <name>` boots an example in dev mode with live reload.

While developing Nekomata itself, replace `nekomata` with `cargo run --` (for example
`cargo run -- dev examples/hello_nekomata.lua`).

`just install` builds a release binary and copies it to `~/.local/bin/`, the
same folder the install scripts use, so it replaces any installed release.
`nekomata update` skips pre-release versions, so it leaves a build from `main`
(`X.Y.Z-dev`) alone. A source build of a release tag is replaced like any
release, with the old binary kept as `nekomata.vX.Y.Z.bak`.

`just build-web` then `just serve-web` builds the wasm runtime and serves it
locally on port 3535. Needs emscripten on PATH; run
`./scripts/setup_emscripten.sh` once to install it on Fedora.
`brew install emscripten` works on macOS.

`just build-android` builds `libnekomata.so` for Android, audits it, and
assembles the runtime template `--target android` exports from. It needs
the NDK; see [Android Build Notes](#android-build-notes).

See `justfile` for the full list of recipes.

## Developing

- `just run` - run hello_nekomata example
- `just ok` - run all checks
- `just fmt` - format Rust code
- `just serve-web` - build and serve the web build at <http://localhost:3535>
  (requires `emcc` on PATH; see
  [Web Build Notes](#web-build-wasm32-unknown-emscripten-notes))
- `just web-smoke` - load the web build in headless browsers and check that
  audio starts and connections work (see [Web smoke test](#web-smoke-test))
- `just measure-instrument <file> [note]` - render an instrument file
  headless and print its peak, RMS (and its distance from the VA model
  init's), and the pitch it plays at `note` and from C2 to C6, measured as
  the model init tests measure (`src/tools/measure.rs`). For tuning model
  inits and factory presets by numbers before listening.

## Completion snippets

The snippets the editor plug-ins offer are in `editors/snippets/lua.json`, in
the VS Code snippet format. Edit only that file, then run `just snippets` to
update the copies the plug-ins have committed. The VS Code plug-in has none: its
build (`just build-vscode`) takes the file from there.

- The body keeps to what VS Code, Zed and Neovim all read: blanks are
  `${1:default}`, and `$0` is where the cursor ends. Repeat a blank with its
  default (`${1:Enemy}` each time, not `$1`), or Zed leaves the repeats empty.
- The default values must run in a new project. `src/snippet_tests.rs` inserts
  each snippet into one and runs `nekomata check` on it, looks for engine names
  that don't exist, and live-reloads them all together. A new snippet needs its
  line in `SNIPPETS` there, which says where it goes, and a row in
  `manual/code-editors.md`, "Completion snippets".
- `just lint-lua` doesn't read them, so check the Lua style by eye.

## Font and cat art

The bundled font is `assets/monogram.png`, and its source is
`assets/monogram-extended.ttf`. To rebake it, run
`cargo run -- font bake assets/monogram-extended.ttf 15 --out assets/monogram.png`.

The default window/app icon (`assets/icon.png`), the README card logos
(`docs/images/card-logo*.png`) and the cat tiles in the examples' `sprites.png`
files are generated by `scripts/gen_cat_art.py` (Pillow) from the points and
colors in `scripts/cat_design.py`. Edit them there and rerun
`python3 scripts/gen_cat_art.py`. The cat's drawing rules, and its vector and 3D
files, are in [docs/cat](docs/cat).

## Neovim plug-in

`editors/neovim` is the whole plug-in: try it by adding that folder to
`runtimepath`, as its README says. It has no automatic tests. `just check-neovim`
lints it against the API of the `nvim` on your `PATH`; CI uses 0.11.0, the
oldest version it supports, so a function that came later fails there.

`scripts/setup_neovim.sh` sets your own Neovim up to use the plug-in and the
debug engine of this checkout. It shows you the one file it adds to your config,
connects LuaSnip or blink.cmp to the completion snippets, and tests the result.
Delete that file to undo it. Outside a checkout, the same script installs the
published plug-in for the `nekomata` on the `PATH`: the plug-in's README has players
run it straight from `main`, so a change to it reaches them on merge.

`.github/workflows/neovim.yml` copies it to
[nekomata.nvim](https://github.com/nekomata-engine/nekomata.nvim) when it changes
on `main`, and tags the `version` in its `package.json` when that is a new one.
Never edit that repository by hand: the next copy overwrites it.

The workflow pushes with a deploy key: its public half is in `nekomata.nvim`, with
write access, and the private half is this repository's `NVIM_DEPLOY_KEY` secret.
Without the secret, the workflow ends without doing anything.

## Publishing the editor plug-ins

Each plug-in has its own version, apart from the engine's. One that needs
something new in the engine waits for the engine's release. #543, #544 and #545
have the steps for the first time: the accounts, keys and names.

1. Raise the version, and merge that to `main`:
   - **Neovim**: `version` in `editors/neovim/package.json`. The workflow above
     then publishes it, and there is nothing more to do.
   - **VS Code**: `version` in `editors/vscode/package.json`, then `npm install`
     there to update the lock file.
   - **Zed**: `version` in `editors/zed/extension.toml`.
2. Run `scripts/publish_editor_plugins.sh`. It compares `main` with the stores and
   takes you through what is missing. It can be stopped and run again.

The wizard builds the VS Code plug-in from `main`, has you try it, opens the
[Marketplace's publisher page](https://marketplace.visualstudio.com/manage) for
the upload, and sends the same file to Open VSX with a token you paste.

For Zed, it prepares a pull request to
[zed-industries/extensions](https://github.com/zed-industries/extensions) in
`../zed-extensions`, a clone of your fork (`ZED_CLONE` sets another folder). The
change moves the `extensions/nekomata` submodule to `main`'s commit and raises
`version` in `extensions.toml`. Zed's checks need the license files in
`editors/zed`. Test the plug-in in Zed at that commit, and write the pull request
and your answers to reviewers yourself: Zed's
[AI policy](https://github.com/zed-industries/extensions/blob/main/AI_POLICY.md)
refuses AI-written ones, and agents.

## Adding Lua API bindings

Every Rust callback exposed to user Lua (anything registered with
`lua.create_function` or `scope.create_function` and assigned onto `gfx`,
`input`, `synth`, `music`, `nekomata`, `effect`, etc.) MUST go through the `wrap`
helper in `src/api.rs` before being attached to its public table.

Pattern:

```rust
let raw = lua.create_function(|_, c: i32| { /* ... */ })?;
gfx.set("clear", wrap(lua, raw, "gfx.clear", &["number"])?)?;
```

`types` is a slice of expected `type()` strings (`"number"`, `"string"`,
`"boolean"`, `"function"`, `"table"`, `"nil"`, or `"any"` to skip a check). The
wrapper calls `error(...)` from Lua-land when validation fails.

### Why this is mandatory

Lua's only error mechanism is `lua_error`, which is `longjmp`. When a Rust
callback returns `Err`, mlua re-raises via `lua_error`, and the longjmp has to
unwind back to the nearest `lua_pcall`, crossing every Rust frame on the way. On
Windows MSVC that trips the GS stack-cookie check and aborts the process with
`STATUS_STACK_BUFFER_OVERRUN`. See
[#103](https://github.com/nekomata-engine/nekomata/issues/103).

The wrapper sidesteps this by validating in Lua-land first. When a user calls
`gfx.clear(nil)`, the validator's `error(...)` originates from Lua's `error`
builtin, so the longjmp traverses Lua/C frames only and lands safely at the
outer pcall on every platform.

This applies to BOTH stable callbacks (registered once at session start) and
per-frame scoped callbacks inside `lua.scope` blocks. The wrap call goes inside
the scope alongside the `scope.create_function` call.

If the new binding accepts something mlua's typed conversion can't easily
express (an `Option<T>`, a serializable `LuaValue`, a multi-type union), use
`"any"` for that arg and let the Rust closure handle the variant.

A callback whose body can still fail after validation (reading an options
table, parsing, file I/O) never returns that `Err` to mlua either: return
`caught(result)` from the callback and pass it through `fallible_at_caller`
before `wrap`. The error is then raised by Lua's `error` at the game's calling
line, with the same message:

```rust
let raw = lua.create_function(|_, opts: LuaTable| caught(read_opts(&opts)))?;
let raw = fallible_at_caller(lua, raw)?;
synth.set("sfx", wrap(lua, raw, "synth.sfx", &["table"])?)?;
```

There are regression tests in `src/api.rs` (`wrap_rejects_bad_arg_*`) that lock
the contract in place.

## Testing the Web Build Locally

`nekomata export --target web` normally fetches a runtime template from the
matching release tag. A `-dev` version has no published release, so build the
web runtime and keep it as that version's template:

```sh
just install                 # the nekomata on your PATH, at the checkout's version
just install-web-template    # its web template
```

Then the plain command works for any game, in any folder:

```sh
nekomata export examples/snake --target web
```

Run `just install-web-template` again after engine changes. Every commit between
two releases has the same version, so nothing tells you that the template is
older than the engine. `nekomata export --no-cache` deletes the template and
then fails, as it has nothing to download: run the recipe again.

To try a build without keeping it, point the CLI at it. `--template-path`
accepts an extracted directory in addition to an archive:

```sh
just build-web-release
cargo run -- export examples/snake --target web \
    --template-path target/web
```

Either way, that writes `snake-web.zip` in the cwd. To run it in a browser:

```sh
unzip -d /tmp/snake-web snake-web.zip
simple-http-server --index --nocache -p 3535 /tmp/snake-web
# open http://localhost:3535
```

`simple-http-server` is the same server `just serve-web` uses (installed by
`just setup-web`).

The web build in `target/web/` has no `shell.html`, so the export uses the page
in the `nekomata` binary, which is `web/shell.html` from when it was built. Pass
`--web-shell PATH` (or drop a `shell.html` next to your script) to use a custom
one.

`just site-check` builds the whole website with the checkout's web runtime and
starts every game on it, and `cd site && npm run serve` then serves it.

### Web smoke test

`just web-smoke` builds the release wasm runtime, stages it with
`web/shell.html` and the bundle of `tests/web-smoke/game` (a game that plays a
sound on its first frame) in `target/web-smoke/`, and loads it in headless
Chromium, Firefox and WebKit with Playwright, autoplay allowed. Each engine
fails if:

- the wasm aborts: `Module.onAbort` fires, or the console or an uncaught error
  says `abort` or `unreachable`;
- the `AudioContext` doesn't reach `running`;
- an `AnalyserNode` spliced in front of the audio destination reads no signal
  within 10 seconds.

A second game, `tests/web-smoke/net-game`, checks connections through the
browser's own WebSocket. It sends a text and a binary message to a Node `ws`
echo server (`tests/web-smoke/echo.mjs`, on port 3537) and closes, then
connects where nothing listens (port 3538). Each engine fails if a message
comes back different, an event is missing or out of order, or the game stops
running after the `error` and `close`.

`tests/web-smoke/graphics.spec.mjs` starts the first game again and fails if
its canvas has no WebGL 2 context, if a browser without WebGL 2 shows no
message that names it, or if a game's own `#version 100` shader doesn't run or
reads anything but the edge's color past the edge.

It needs node. The first run installs Playwright, `ws` and the browsers under
`tests/web-smoke/` (the browsers' own system libraries come from
`npx playwright install-deps` on Ubuntu; other distros may lack WebKit's).
Extra arguments go to Playwright: `just web-smoke --project firefox` runs one
engine. `scripts/web_smoke_test.sh` is the same test without the build step;
`WEB_SMOKE_RUNTIME` and `NEKOMATA` point it at a prebuilt runtime and host
binary, as CI does.

To check the test still catches what it guards, `NEKO_SMOKE_FAULT=abort`
calls emscripten's abort as the game first connects audio to the speakers, and
`NEKO_SMOKE_FAULT=silent` drops that connection. Each must fail the audio test in every engine:

```sh
NEKO_SMOKE_FAULT=abort scripts/web_smoke_test.sh   # fails: the wasm aborted
NEKO_SMOKE_FAULT=silent scripts/web_smoke_test.sh  # fails: no audio signal
```

### Measuring the synth on web and Android

Two headless benchmarks guard the synth's cost (ADR 0021), with no window
and no audio device:

- `just bench-plaits`: what one part of each Plaits model costs per second
  of audio, sounding and decaying to silence, what the part's tone adds, and
  what each send (reverb, delay) costs fed and ringing out.
- `just bench-voices`: the voice budget check. It renders the mixer one
  480-frame buffer (10 ms at 48 kHz) at a time, as the audio callback does,
  with the voice budget, 16 voices of two parts, of each model in turn
  (filtered, three envelopes and an LFO each, a new note stealing a voice
  every 60 ms), then 16 voices of two parts looping a stereo sample
  (filtered, LFOs on the loop's length and start), then 16 voices of
  string, modal and drums struck once and fading to silence. The voice
  limit, 128, is higher; the voices past the budget aren't measured here
  (`just bench-headroom`, below, does).
  Every voice sends half its sound to the reverb and half to the delay: the
  busy voices play in the default space, the decaying ones in the space with
  the longest tails (the reverb's longest decay, the delay's longest time
  and feedback), which still ring when the voices end. It fails when a
  scenario's mean render time per buffer reaches half the buffer's duration
  (2x headroom). Each line prints the mean, the 99th-percentile and the
  slowest buffer.

Render cost is the proxy for dropout-free playback: nothing here plays a
sound. The same two run on the other targets through `nekomata-synth-bench`,
a program built only with the `synth-bench` feature (the library's tests
don't build there), which exits non-zero over budget:

- `just bench-web` builds it for wasm in release, with the web runtime's
  codegen and link flags minus the browser-only ones, and runs it under node
  (V8, the engine Chromium runs the wasm on).
- `just bench-android` builds it for the ABI of the one device or emulator
  `adb` sees, pushes it to `/data/local/tmp` and runs it from a shell there.
  That run, in 480-frame buffers on whichever core the scheduler picks (a
  fast one), is one pass or fail. Two voice budget runs follow in
  192-frame (4 ms) buffers, the bursts a low-latency AAudio stream asks
  for. The first, pinned with `taskset` to the CPUs sharing the lowest
  `cpufreq/cpuinfo_max_freq`, read on the device, is the other pass or
  fail (`nekomata-synth-bench --frames 192 --slow-core --voices-only`):
  any scenario past the slow-core budget (mean 80%, p99 100%, ADR 0021)
  fails the run: each model's, the looping samples', the decay's and its
  tail's. The second, unpinned, is report only (`--report-only` in place
  of `--slow-core`; the two exclude each other). Each prints the mean, p99 and slowest
  buffer per scenario and marks `OVER` a line past the slow-core budget.
  `--model NAME` (`synth.NAME`, such as `ADDITIVE`) runs only that model's
  busiest scenario, for profiling one model. To profile on the phone, build
  the bench as `scripts/bench_android.sh` does with
  `CARGO_PROFILE_RELEASE_DEBUG=true RUSTFLAGS="-C force-frame-pointers=yes"`,
  push it, and record it pinned to the slow cores with the phone's own
  simpleperf: `taskset 7 simpleperf record -e cpu-cycles:u -f 4000
  --call-graph fp -o out.data ./nekomata-synth-bench --frames 192
  --report-only --voices-only --model ADDITIVE` (CPUs 0–2 on a Galaxy S23).
  Pull `out.data` and report on the host with the NDK's
  `simpleperf/bin/<host>/simpleperf report --symfs <dir>`, where `<dir>`
  holds the unstripped binary at its device path. Most of the mixer
  inlines into `AudioEngine::render`, so read it by source line
  (`llvm-symbolizer --inlining` on the sample addresses), not by symbol.
  An emulator runs x86_64 on the host's CPU, so only a real phone (arm64)
  measures what a player hears; measure on one before a release. A headless
  emulator: `emulator -avd <name> -no-window -no-audio -no-snapshot
  -no-boot-anim -gpu swiftshader_indirect`.

`just bench-headroom` answers another question: how many voices a machine
could play, past the voice limit. It builds the same program with the
`voice-headroom` feature, whose voice pool holds 1,024, and climbs until the
mixer leaves its budget, for a light voice (one part of `VA`, no sends) and
for the heaviest: two parts of `VA`, `STRING` or `FM2`, or two looping
samples, set as in the voice budget check. `just bench-headroom web` runs it
under node, and `just bench-headroom android` on the phone: first in
480-frame buffers against half of real time, then in 192-frame buffers on the
slowest cores against the slow-core budget. It prints every count it tried
and then the most voices of each sound, to about 3%, and never fails.
`--model NAME` counts one model's heavy voices. Close other programs first:
the count reads the machine as busy as it is.

### Measuring how much a game can do

The stress test, `examples/stress_test/`, finds how many sprites, shapes,
labels and so on a game can afford at 60 frames per second. `just stress-test`
runs it on desktop, and it runs in a browser and on a phone too.
[docs/stress-test.md](docs/stress-test.md) has the steps for each, what the
results mean, and the table to add them to. It doesn't block a release.

### Watching the garbage collector

`examples/diagnostics` allocates short-lived tables in `_update`, with controls
to scale the rate, plus a burst button. Run it as
`NEKOMATA_VERBOSE=1 just example diagnostics` and watch the terminal.

## CI (`.github/workflows/ci.yml`)

Runs on every push to `main` and every pull request. It only builds on Linux
runners: macOS runners are often short, and a job GitHub can't place gets
cancelled, which used to fail unrelated PRs. The native macOS, Windows and
Linux arm64 runs live in `platforms.yml` (below). Jobs:

- `changes`: decides whether the build jobs need to run. A change that only
  touches `docs/**`, `editors/**` or top-level `*.md` files skips `check`,
  `web`, `web-smoke` and `android`. A PR is compared with the base branch as it is
  now (the first parent of GitHub's merge commit), so commits merged into
  `main` after the PR opened don't count as its changes.
  `NEKOMATA_MANUAL.md`, `manual/` and `THIRD_PARTY_LICENSES.md` are compiled into the
  binary, so changing them runs everything. So does changing the "Share a game" form
  (`nekomata share` fills in its fields), and the completion snippets
  (`editors/snippets/`) or a plug-in's copy: the engine's tests run them.
- `changelog`: checks `CHANGELOG.md` against a fresh `git-cliff` run. Always
  runs.
- `lint`: `just check-cfg` (no raw `target_os` gate in Rust code),
  `just lint-lua` (lua-language-server, pinned in the job, against
  `.luarc.json`) and `just check-neovim` (the [Neovim
  plug-in](#neovim-plug-in), on the oldest Neovim it supports). Always runs.
- `check`: `check.yml` on `ubuntu-22.04`. Runs fmt, clippy, tests, and a
  release build. Uploads the binary as an artifact.
- `check-jit`: `check.yml` again with `vm: luajit`. Runs clippy, tests and a
  release build of `nekomata-jit` on `ubuntu-22.04`. Skipped by the same
  filter as `check`.
- `web`: builds the emscripten wasm runtime. Uploads `nekomata.js` and
  `nekomata.wasm`.
- `web-smoke` (check name `web smoke`): runs the [web smoke
  test](#web-smoke-test) on the runtime from `web`, with the bundle exported
  by the Linux binary from `check`. Starts a PulseAudio null sink first: the
  runner has no sound card, and without an audio server Firefox never starts
  its `AudioContext`. Playwright's browsers (per `package-lock.json`) and the
  Ubuntu packages (per week) are cached, so a slow mirror doesn't time the
  install out. Skipped by the same filter as `web`.
- `android`: tests the symbol audit script, then builds `libnekomata.so` for
  arm64-v8a with NDK r27d and audits it. Skipped by the same filter as `web`.
- `site`: `site-build.yml` builds the website and tests its pages and games in
  browsers. Runs on a PR that touches `site/**`, its workflows or the "Share a
  game" form. On `main`, `site.yml` runs the same before it publishes.
- `game-moves` (check name `community games`): `scripts/check_game_moves.sh`
  fails a PR from a branch of this repository that adds a community game or
  moves its `source`, unless the branch is `community-game/<issue>` (from the
  `accept-game` label or `just add-game`) or a `revert-` one. Runs the script's
  own tests first.
- `game-check`: `game-check.yml`, the workflow that games in other repositories
  call to test themselves, on one example. Runs on a change to that file. Games
  call it at `@main`, so a merge changes their CI at once.
- `game-release`: `game-release.yml`, the workflow that games in other
  repositories call to release themselves, on the engine's own version. Runs on a
  PR that changes that file or `ci.yml`, and releases nothing there. Games call it
  at `@main` too.
- `zed` (check name `zed plug-in`): `just check-zed`, on a change to
  `editors/zed/**`, the justfile or `ci.yml`.
- `vscode` (check name `vs code plug-in`): `just build-vscode`, on a change to
  `editors/vscode/**`, the snippets, the justfile or `ci.yml`. Uploads the
  installable `.vsix` as `nekomata-vscode`.
- `ci-ok` (check name `ci ok`): passes when every other job succeeded or was
  skipped. It is the only status check the `main` ruleset requires, because
  skipped matrix jobs never report their per-OS names.

### Platforms (`.github/workflows/platforms.yml`)

Runs `check.yml` on `ubuntu-22.04-arm` (plus a `--features gles` build),
`macos-15` and `windows-2022`, and builds the universal macOS binary
(`macos universal`). It doesn't gate PRs. It runs:

- by hand: `gh workflow run platforms.yml` or the Actions tab;
- weekly, Monday 06:00 UTC, so platform-only breakage shows up between
  releases;
- on a PR that edits `platforms.yml` or `check.yml`.

`release.yml` runs the same `check.yml` jobs on the tag, so a release is
tested on these platforms without a separate run first.

If a job is cancelled because no runner picked it up, re-run it:
`gh run rerun <id> --failed`.

CI artifacts expire after 90 days and require a GitHub login to download. Use
them for spot-checking a PR. For distribution, cut a release.

## Releases (`.github/workflows/release.yml`)

The repo lives at `nekomata-engine/nekomata`. Releases up to v1.2.0 have the
old `adamico/nekomata` address built in (template downloads and
`nekomata update`) and reach the new repo only through GitHub's redirect.
**Never create a new repository named `adamico/nekomata`**: doing so breaks
that redirect for every shipped binary. See ADR 0007.

### Release Prep

`scripts/release_wizard.sh <version>` (e.g. `scripts/release_wizard.sh 1.2.0`)
walks through everything below, from Release Prep to Post Release: it runs the
commands, pauses for the manual checks, and can be stopped and re-run, since
finished stages skip themselves.

Before running it, tidy the changelog in a pull request. Preview it with
`scripts/changelog.sh --tag vX.Y.Z $(just --evaluate FORK_POINT)..HEAD`, then:

- Write the highlights, 3 to 6 bullets on the major changes, in
  `docs/releases/X.Y.Z.md`. The website's changelog page marks up only a
  `**bold:**` lead and `code`. The wizard stops without this file.
- In `cliff.toml`, skip the fixes to things new in this release, merge the
  entries about one feature and shorten the long ones.

The steps:

1. Run `just ok` to ensure all checks pass. macOS, Windows and Linux arm64
   are tested by the release workflow itself (see
   [Platforms](#platforms-githubworkflowsplatformsyml))
2. Run `just examples` to verify everything is working as expected
3. Test syntax error recovery in a `require` to ensure it works
4. Test `nekomata tools`: open `examples/band` and click through every tab
   (Instr, Song, Palette, Sheet, Anim, Saves, Sends); play an
   instrument and turn a knob. In Song, play a phrase of `songs/verse.lua`,
   write a note and undo it. Open
   `examples/animation` for the Anim tab
5. Run `just site-check`: it builds the website from the code about to be
   released and starts every game on it. Then `cd site && npm run serve`, and
   play a round of <http://localhost:3536/play/notetris.html>
6. Verify gamepads work
7. Check Android on a real phone. Build the template and export a game from
   it, with nothing but the template (no SDK in the environment):
   `just build-android`, then
   `nekomata export examples/notetris --target android --template-path target/android-template`.
   Install it with `adb install -r notetris-android.apk` and play a round:
   touch controls, sound, the pause menu, and that a save survives closing
   the app. Note the phone model and Android version in the release notes.
   (The release workflow only smoke-tests the x86_64 emulator.)
8. Run `just check-images`: it takes the seven screenshots in `docs/images/`
   again and names those that differ from the current build, and the GIFs whose
   example or script changed since they were recorded. Look at each one it
   names, and retake and commit the stale ones on `main`:
   - a screenshot: `python3 scripts/take_screenshots.py NAME.png`. The script
     holds the steps for each picture
   - `demo.gif`: `python3 scripts/record_demo_gif.py`, which records one loop of
     `examples/demoscene.lua`
   - `3d.gif`: `python3 scripts/record_3d_gif.py`, which plays the three scenes
     of the poly3d demo (`site/community/libraries/poly3d`) and records them

   All of them need Linux, and the first lines of `scripts/take_screenshots.py`
   and `scripts/gif_recorder.py` say what to install. Anywhere else, compare the
   nine pictures with the build by hand.

   Look at the local copies: one committed on local `main` isn't on GitHub
   until the release branch is pushed
9. Bump `version` in `Cargo.toml` and run `cargo update -p nekomata` to refresh
   `Cargo.lock` before tagging. The tag should match the manifest version
10. Run `just licenses` to regenerate `THIRD_PARTY_LICENSES.md` from the current
    `Cargo.lock`. Review the diff and commit it. (See
    [Third-party licenses](#third-party-licenses) for setup.)
11. Update the "Latest release" line in `manual/getting-started.md`
12. Run `just changelog --tag vX.Y.Z` to generate the new version's section,
    commit it as `chore(release): vX.Y.Z`, and tag that commit before pushing
    (the drift check only matches once the tag exists; the release commit
    itself is excluded so the section stays stable after tagging)
13. On top of the release commit, bump `Cargo.toml` to the next version with a
    `-dev` suffix (`v1.1.0` → `1.2.0-dev`), run `cargo update -p nekomata`, and
    commit it as `chore: start 1.2.0-dev`. It goes out in the release PR, so
    `main` never claims to be the published version

### Tagging

`main` only takes pull requests, so the release commit and the `-dev` bump on
top of it go out on a `release/vX.Y.Z` branch together with the tag. Pushing a
tag matching `v*` triggers a release build from the tagged commit, so it
doesn't wait for the PR's CI:

```sh
git tag -a v0.1.0 <release commit>
# paste in the changelog into the tag
git push --atomic origin HEAD:refs/heads/release/v0.1.0 v0.1.0
```

Then open a PR from `release/v0.1.0` and merge it with a **merge commit**, not
squash or rebase: the tag points at the release commit, which has to stay in
`main`'s history. The merge also moves `main` to the next `-dev` version.

A local tag of the same name that isn't on a release commit, such as one of
upstream usagi's own `vX.Y.Z` tags fetched from its repository, makes the
wizard stop. Move it aside with `git tag usagi/vX.Y.Z vX.Y.Z && git tag -d
vX.Y.Z`.

### Publishing the Release

The workflow builds release binaries on every supported target, packages them,
and creates a GitHub Release **as a draft** with the archives attached. The
draft waits for the Android emulator smoke test and the macOS, Windows and
Linux arm64 checks (`check.yml`); if one fails, there's no draft. A job GitHub
couldn't place on a runner shows as cancelled: `gh run rerun <id> --failed`. Once the
workflow finishes, there will be a draft release.

Paste the output of `scripts/release_notes.sh X.Y.Z` (the changelog section, its
areas folded) on the Releases page, check the assets, then click Publish to make
it public. Tags containing a hyphen (`v0.1.0-rc.1`) are flagged as
prereleases following semver convention.

### Release Artifacts

| File                               | Target                                               |
| ---------------------------------- | ---------------------------------------------------- |
| `nekomata-<ver>-linux-x86_64.tar.gz`  | Linux x86_64, glibc 2.35+                            |
| `nekomata-<ver>-linux-aarch64.tar.gz` | Linux aarch64 (Pi, ARM SBCs, ARM handhelds, ARM VMs) |
| `nekomata-<ver>-macos.tar.gz` | macOS universal (Apple Silicon + Intel) |
| `nekomata-<ver>-macos-aarch64.tar.gz` | Alias of the universal binary; kept so `nekomata update` from <= v1.2.x arm Macs still resolves |
| `nekomata-<ver>-windows-x86_64.zip`   | Windows 10+                                          |
| `nekomata-<ver>-linux-x86_64-luajit.tar.gz` | `nekomata-jit` (LuaJIT) for Linux x86_64: the template a `lua_vm = "luajit"` game exports onto, and what `nekomata run`/`dev` fetches to run one when no `nekomata-jit` is next to `nekomata`. Cached as `linux-x64-luajit` |
| `nekomata-<ver>-windows-x86_64-luajit.zip`  | `nekomata-jit.exe` (LuaJIT) for Windows 10+, likewise. Cached as `windows-x64-luajit` |
| `nekomata-<ver>-wasm.tar.gz`          | Web runtime (`nekomata.js` + `nekomata.wasm` + shell.html) |
| `nekomata-<ver>-android.tar.gz`       | Android runtime: `lib/<abi>/libnekomata.so` (arm64-v8a, x86_64) + `framework/android.jar` (API 34) |
| `nekomata-<ver>-android-demo.apk`     | `hello_nekomata` exported from that template; what the emulator smoke test installs |

Each artifact also publishes a `<file>.sha256` sidecar (sha256sum format).
`nekomata export` fetches the sidecar alongside the archive and verifies before
extraction; mismatches fail loudly.

Filenames carry the architecture so future arm/x86 splits drop in without
renaming. `nekomata export` resolves `--target linux` to the matching artifact via
the URL convention `${NEKOMATA_TEMPLATE_BASE}/v<ver>/<file>`. The lookup is
keyed by version: for releases before v1.3.0, `--target macos` resolves to
`macos-aarch64` (the only macOS asset back then); from v1.3.0 it resolves to the
universal `macos` asset.

A game's declared Lua VM picks the flavor (ADR 0012): `--target linux` and
`--target windows` export a `luajit` game onto the `*-luajit` asset (cached as
`linux-x64-luajit` / `windows-x64-luajit`), and a `lua55` game never fetches
it. A `luajit` game exported to any other target uses that target's usual
(`lua55`) asset. On Linux x64 and Windows x64, `nekomata` fuses onto the
`nekomata-jit` installed next to it instead of downloading, as it does with
itself for a `lua55` game; `--template-path <dir>` holding `nekomata-jit`
overrides either.

The LuaJIT flavors' cache ids (`linux-x64-luajit`, `windows-x64-luajit`, also
the cache directory names) differ from their release asset names, which follow
the `platform_str` scheme of the other assets (`linux-x86_64-luajit`,
`windows-x86_64-luajit`).

The installers and `nekomata update` install only `nekomata`: a user who never
writes `lua_vm = "luajit"` never downloads LuaJIT. `nekomata run`/`dev` finds
`nekomata-jit` for a `luajit` game next to `nekomata` first (`just install`
puts it there), then in the cached `*-luajit` template for this engine
version, fetching it on first use. A dev build of an unreleased version has no
template to fetch, so it needs `just install` or `just build-jit`.

The Android jobs: `build-android` builds and audits both ABIs
(`scripts/build_android.sh`), packages the template
(`scripts/package_android_template.sh`) and exports the demo APK from the
packaged archive with every `ANDROID_*` variable blank. `smoke-android` boots
an x86_64 API 34 emulator on a KVM runner and runs
`scripts/android_smoke_test.sh`: install, launch, wait for
`boot: session ready` in logcat. `publish` needs it, so an APK that can't
boot never reaches a draft release. Run the smoke test locally against any
emulator or device with
`scripts/android_smoke_test.sh <apk> com.nekomata.hello_nekomata`.

### The Website

Publishing the release starts `site.yml`, which rebuilds
<https://nekomata-engine.github.io/> from it. If that run fails, the site keeps
showing the previous release: fix `site/` on `main`, which publishes the site
again, or start the workflow by hand with
`gh workflow run site.yml --ref main`.

### Post Release

Share the release:

- Bluesky
- Mastodon
- 
- YouTube post
- Discord

The next `-dev` version needs no step of its own: it's the commit on top of
the release commit in the release PR (Release Prep step 13).

## Build Environment Notes

- The Linux x86_64 runner is `ubuntu-22.04` (glibc 2.35) for portability.
  Binaries should run on Debian 12+, RHEL 9+, Fedora, Arch, openSUSE Leap 15.4+.
- The Linux aarch64 runner is `ubuntu-22.04-arm`, GitHub's free arm64 Linux
  runner. Same glibc floor as the x86_64 build.
- The Linux aarch64 release is built with the `gles` cargo feature
  (`cargo build --release --features gles`), which builds sola-raylib against
  OpenGL ES 3.0 instead of desktop GL 3.3 so it runs on boards whose drivers
  lack GL 3.3 (Raspberry Pi 4 and 5 and other ARM SBCs). It needs `libgles-dev`,
  `libglvnd-dev` and `libegl-dev`. A `gles` build loads `_es.fs` shaders first,
  like the web build. The platforms workflow's `ubuntu-22.04-arm` job builds it too; every other
  target uses desktop GL.
- macOS ships a universal binary, built on one Apple Silicon runner
  (`macos-15`): `cargo build` runs for both `aarch64-apple-darwin` and
  `x86_64-apple-darwin`, then `lipo` fuses them. Cross-compiling the x86_64
  slice works because the `cmake` crate sets `CMAKE_OSX_ARCHITECTURES` per
  target (raylib) and the `cc` crate passes `-arch` (vendored Lua, freetype).
  One runner, no Intel hardware needed. The platforms workflow's
  `macos universal` job runs the same build and uploads the binary as an
  artifact.

## Web Build (wasm32-unknown-emscripten) Notes

The non-obvious bits of getting Nekomata to compile and link for the web. If the
web build breaks, start here.

### Toolchain

- Stable Rust (currently 1.95.0 verified). No `rust-toolchain.toml` pin.
- Emscripten via emsdk. `scripts/setup_emscripten.sh` installs to
  `$XDG_DATA_HOME/emsdk` (or `~/.local/share/emsdk`); source
  `~/.local/share/emsdk/emsdk_env.sh` to put `emcc` on `PATH`. On macOS, you can
  do `brew install emscripten`.
- emcc 5.0.6 verified.

Build with `just build-web` (or `just build-web-release`).

### The wasm exception ABI: what you need to know

Rust 1.93+ unconditionally passes `-fwasm-exceptions` to emcc when targeting
`wasm32-unknown-emscripten`. This was [rust-lang/rust#147224][r147224]. The
older `panic = "abort"`-disables-it advice from blog posts and Stack Overflow no
longer applies: rustc emits `-fwasm-exceptions` regardless of panic strategy
because the prebuilt stable sysroot is itself built with wasm-eh (see
[rust-lang/rust#135450][r135450]).

That means _every_ C/C++ object file in the link must also use the wasm-eh ABI.
If anything is built with the legacy JS-EH ABI, the link fails with undefined
symbols like `__cxa_find_matching_catch_3`.

[r147224]: https://github.com/rust-lang/rust/pull/147224
[r135450]: https://github.com/rust-lang/rust/pull/135450

#### Three places to keep in sync

1. **rustc link args** in `.cargo/config.toml` rustflags:
   `-C link-arg=-sSUPPORT_LONGJMP=wasm`. emcc rejects
   `SUPPORT_LONGJMP=emscripten` (the legacy setjmp ABI) when wasm-eh is on, so
   we use the wasm-native pairing. mlua's vendored Lua uses setjmp for error
   handling, which is why this matters.
2. **cc-rs CFLAGS** in `.cargo/config.toml` `[env]`:
   `CFLAGS_wasm32_unknown_emscripten` and `CXXFLAGS_wasm32_unknown_emscripten`
   set to `-fwasm-exceptions -sSUPPORT_LONGJMP=wasm`. cc-rs reads these when
   compiling C deps for the target, including mlua's vendored Lua.
3. **emcc CFLAGS** via `EMCC_CFLAGS` in the justfile recipes:
   `-fwasm-exceptions -sSUPPORT_LONGJMP=wasm` (alongside the raylib port flags).
   raylib's CMake build is invoked through emcc directly, bypassing cc-rs, so it
   needs the same flags via `EMCC_CFLAGS`.

If you change one of these, change them together. A mismatch shows up as either
a `__cxa_find_matching_catch_*` undefined symbol error (some object file used
JS-EH ABI) or as a
`SUPPORT_LONGJMP=emscripten is not compatible
with -fwasm-exceptions` rejection
(legacy longjmp ABI).

#### What `panic = "abort"` is and isn't doing

The `[profile.dev]` and `[profile.release]` `panic = "abort"` settings in
`Cargo.toml` are there for binary size, on all targets. They are NOT what makes
the web build link. (The 2024-era articles claiming panic=abort disables
`-fwasm-exceptions` are stale; that path was removed.)

Cargo automatically uses `panic = "unwind"` for the test profile, so
`cargo test` is unaffected by these settings.

### WebGL 2

The web build draws with OpenGL ES 3, as Android and the ARM build do. Two
places ask for it: the `opengl_es_30` feature of sola-raylib in `Cargo.toml`,
which compiles raylib for it, and `MIN_WEBGL_VERSION` / `MAX_WEBGL_VERSION` in
`.cargo/config.toml`, which make emscripten ask the browser for a `webgl2`
context and nothing older. Shaders keep the `#version 100` form, which ES 3
still compiles.

When the browser has no WebGL 2, no window opens and `main` shows the reason on
the page through `web/neko_message.js`. It is part of `nekomata.js`, so a page
of the game's own shows it too. `tests/web-smoke/graphics.spec.mjs` checks both.

### Frame loop

Nekomata's wasm build uses `emscripten_set_main_loop_arg` (not ASYNCIFY). The
browser drives the per-frame body at requestAnimationFrame rate. The session
struct owns all per-frame state so it can hand a single `&mut Session` to
emscripten's main loop.

The build links without `-sASYNCIFY`, so nothing on the web path may call
`emscripten_sleep`: without ASYNCIFY it aborts the wasm. raylib's web
`WindowShouldClose` sleeps, which is why `Session` skips it on web. raylib's
`WaitTime` frame pacing sleeps too, but `SUPPORT_CUSTOM_FRAME_CONTROL=1` keeps
it out of `EndDrawing`. miniaudio's AudioWorklet init also sleeps, but it is
only compiled with `MA_ENABLE_AUDIO_WORKLETS`, which raylib doesn't define.
`.cargo/config.toml` has the details; `just web-smoke` catches a regression.

### Game data: runtime is decoupled from the game

The wasm runtime is game-agnostic. It does NOT have a game baked in via
`--preload-file`. Instead:

1. The JS shell (`web/shell.html`) fetches `game.neko` (overridable via
   `window.NEKOMATA_BUNDLE_URL`) over HTTP after the runtime initializes.
2. JS writes the bytes into the wasm virtual FS at `/game.neko` using
   `Module.FS.writeFile` (which is why `FS` is in `EXPORTED_RUNTIME_METHODS`).
3. JS calls `Module.callMain([])`. Rust's `main()` on the emscripten target
   loads `/game.neko`, builds a `BundleBacked` vfs, and runs.

This is the same `.neko` bundle format `nekomata export --target bundle` produces
on native. So the build artifacts in `target/web/` are:

| File         | Role                                     | Game-specific? |
| ------------ | ---------------------------------------- | -------------- |
| `index.html` | Shell with click-to-play overlay         | No             |
| `nekomata.js`   | Emscripten loader / glue                 | No             |
| `nekomata.wasm` | Nekomata runtime                            | No             |
| `game.neko` | Bundled `main.lua` + `sprites.png` + sfx | **Yes**        |

To swap games you only need to replace `game.neko`; the other three files are
reusable across games. That's also what makes `nekomata export --target web` viable
without an emcc rebuild on the user's machine.

### Developing and testing examples in the browser

Quickstart:

1. One-time setup (per machine):
   - `bash scripts/setup_emscripten.sh` (installs emsdk to
     `~/.local/share/emsdk`).
   - `just setup-web` (adds the wasm target and a tiny static server).
2. Each new shell session, source emsdk so `emcc` is on PATH:
   ```sh
   source ~/.local/share/emsdk/emsdk_env.sh
   ```
3. Build + serve at `http://localhost:3535`:
   ```sh
   just serve-web
   ```
   Or just build (no server):
   ```sh
   just build-web        # debug
   just build-web-release # release, much smaller, no source maps
   ```

#### Running a different example

The runtime in `target/web/` is game-agnostic. To swap the game without
rebuilding the runtime:

```sh
just example-web spr           # rebundles examples/spr -> target/web/game.neko
# refresh the browser tab
```

This works for any path that `nekomata export --target bundle` accepts: a directory
with a `main.lua`, a single `.lua` file, etc. If you change something in the
bundled game's source, rerun `just example-web <name>` and refresh.

Skip `just build-web` between examples; the runtime is identical across games.

### Click-to-play overlay

`web/shell.html` shows a "Click to play" overlay that holds `Module.main()`
until the user clicks. It does three things on click:

1. Fetches `game.neko` over HTTP and writes it to the wasm virtual FS.
2. Resumes any suspended AudioContext (browsers gate audio behind a user
   gesture).
3. Calls `Module.callMain([])` to start the game.

`Module.noInitialRun = true` is used so emscripten doesn't auto-run main() the
moment the runtime initializes; the click handler drives it instead. The bundle
URL defaults to `game.neko` (relative to the page); set
`window.NEKOMATA_BUNDLE_URL` before loading `nekomata.js` to override.

While the overlay is up, the shell times a short float loop to tell whether
the browser runs JavaScript and WebAssembly with its optimizer on. Some turn
it off for sites a user rarely visits (Microsoft Edge's enhanced security
mode, Safari's Lockdown Mode). The game then runs 10-20x slower, and since
the synth renders on the page's main thread (miniaudio's
`ScriptProcessorNode`), its sound drops out and songs lose tempo. The
loop takes a few ms optimized and tens of ms without (2.6 ms vs 36 ms under
node with and without `--jitless`), so past 20 ms the overlay tells the
player how to turn it back on for the site.

## Android Build Notes

Android loads the engine as a shared library, `libnekomata.so`, from a
NativeActivity (ADR 0009). There is no binary and no CLI on Android:
`src/android/entry.rs` exports the C `main` that raylib's glue calls, reads the
game's bundle from the APK's `assets/game.neko`, and runs it. Every
desktop-only module (CLI, export, templates, tools, capture, live reload)
is compiled out.

### Toolchain

- **Android NDK r27d.** Install it with Android Studio's SDK Manager, or
  unzip `android-ndk-r27d-<host>.zip` from
  <https://developer.android.com/ndk/downloads>. Point the build at it with
  `ANDROID_NDK_HOME`, or set `ANDROID_HOME` (or `ANDROID_SDK_ROOT`) and keep
  the NDK under `$ANDROID_HOME/ndk/<version>`, where the newest wins:

  ```sh
  export ANDROID_NDK_HOME=~/Android/Sdk/ndk/android-ndk-r27d
  ```

  With none of these set, the scripts use Android Studio's default SDK
  folder (`~/Android/Sdk` on Linux, `~/Library/Android/sdk` on macOS) when
  it exists, so a standard install needs no exports.

  Linux and macOS hosts only. The scripts use the NDK's
  `<triple>28-clang` wrappers as linker and C compiler, so no
  `.cargo/config.toml` edit is needed.
- **Rust targets:**

  ```sh
  rustup target add aarch64-linux-android x86_64-linux-android
  ```

- **cmake** (raylib's C build) and **libclang** (bindgen), the same as the
  desktop and web builds need.

Then `just build-android` builds both ABIs into
`target/android/<abi>/libnekomata.so` and audits each.
`just build-android arm64-v8a` builds one; `--debug` makes a debug build.
Export refuses a template that lacks an ABI, so a broken template can't
ship an APK missing one. A build of fewer ABIs notes them in
`target/android-template/partial-abis.txt`, and export packs just those;
release packaging never copies the note.

### What the build fixes, and why

- **minSdk 28.** Rust's std calls bionic functions that only exist from
  API 28 (`getrandom` among them), and bionic resolves every symbol when
  the library loads, so a library built for a lower level fails to load
  anywhere. `ANDROID_API_LEVEL` overrides it; don't.
- **ABIs: arm64-v8a** (phones) and **x86_64** (the emulator). 32-bit armv7 is
  not built.
- **16 KB pages** and **static libc++.** `.cargo/config.toml` links with
  `-Wl,-z,max-page-size=16384` so the library loads on devices with 16 KB
  memory pages, and with `-static-libstdc++` because `libc++_shared.so`
  isn't on the device. A `RUSTFLAGS` in your environment replaces those
  flags; the audit catches the page size.
- **A cdylib on request.** `Cargo.toml` lists only `rlib`; the script builds
  the `.so` with `cargo rustc --lib --crate-type cdylib` (ADR 0009).
- **OpenGL ES 3.0.** Every phone draws with it, as the web does with WebGL 2.
  The manifest says so (`android:glEsVersion`), which only app stores read. On
  a device without it, `android/gles_version.rs` shows a toast and ends the
  app. To see that, start the emulator with
  `-feature -GLESDynamicVersion`, which leaves it at ES 2.
- **The `ANativeActivity_onCreate` forwarder.** The NDK glue inside raylib's
  static archive defines it, but a Rust cdylib hides every symbol that comes
  from a static archive. sola-raylib compiles the glue's copy as
  `__sola_anative_activity_on_create`, and `android/entry.rs` exports the real name
  and forwards to it.
- **Logs go to logcat**, tag `nekomata`: `adb logcat -s nekomata`.
  stdout and stderr go nowhere on Android, so `msg::info!` and friends write
  through `__android_log_write` there, and so does Lua's `print`
  (`api::install_print`), at info priority. raylib logs under the tag `raylib`.
- **Save data lives in the app's private data folder**, which
  `sola_android_data_path()` returns (`/data/user/0/<package>/files`):
  `<game_id>/save.json` plus the settings, keymap and pad map files beside
  it. `directories` has no Android backend, so `save::save_dir` has an
  Android arm. Uninstalling the app deletes it. On the emulator's default
  (non-Play) image, `adb root` then
  `adb shell ls /data/data/<package>/files/<game_id>` shows the files.

### The symbol audit

`scripts/android_symbol_audit.sh <lib.so> <abi>` runs after every build, in
`just build-android` and in CI. A library that imports a symbol the device
lacks fails at load, and the player sees "app has stopped" with nothing from
us in logcat. The audit turns that into a build failure. It fails when:

- a needed library (`DT_NEEDED`) isn't a system library at API 28;
- a non-weak undefined symbol isn't exported by those libraries' API 28
  stubs in the NDK (catching anything newer than minSdk);
- `main` or `ANativeActivity_onCreate` isn't exported;
- any GLFW symbol is defined or imported (the desktop backend leaked in);
- a LOAD segment is aligned below 16 KB.

`just test-android-audit` (`scripts/test_android_symbol_audit.sh`) checks the
audit itself against tiny libraries built with the NDK, one per failure
above plus a clean one. Run it after changing the audit.

If the audit flags a symbol after a sola-raylib bump, the fork's glue
probably references something it doesn't define. Fix the fork rather than
weakening the audit.

### Exporting an APK

`just build-android` also assembles a local runtime template in
`target/android-template/`:

```text
lib/arm64-v8a/libnekomata.so
lib/x86_64/libnekomata.so
framework/android.jar        (copied from $ANDROID_HOME/platforms/android-34)
```

Releases publish this layout as `nekomata-<ver>-android.tar.gz` (see
[Release Artifacts](#release-artifacts)), and `--target android` fetches it
like any other template. A development build's version isn't published, so
pass the local one with `--template-path` (a directory or an archive):

```sh
cargo run -- export examples/hello_nekomata.lua --target android \
    --template-path target/android-template
adb install -r hello_nekomata-android.apk
adb shell am start -a android.intent.action.MAIN \
    -c android.intent.category.LAUNCHER \
    -n com.nekomata.hello_nekomata/android.app.NativeActivity
adb logcat -s nekomata   # boot: ... → bundle: ... → boot: session ready
```

`src/android_export.rs` writes the APK in-process with the `apk` crate (no
Java, Gradle or aapt2): the binary manifest (one NativeActivity, no DEX,
minSdk 28, targetSdk 30), the launcher icon as `res/icon/icon<px>.png`
mipmaps plus `resources.arsc`, each ABI's library at `lib/<abi>/`, the
bundle at `assets/game.neko` where `src/android/entry.rs` reads it, and the
license notices in `assets/LICENSES/`. The APK is v2-signed with the debug
key the `apk` crate ships, the same on every export, so a re-export
installs over the last one.

- **The framework jar must be API 34.** The manifest is compiled against
  the jar's `resources.arsc`, which `apk` 0.4 can't parse from API 35 on.
  The export checks the jar first and says so.
- **targetSdk 30.** API 30+ targets must ship an aligned
  `resources.arsc`, which `apk` only writes along with icon mipmaps, so
  every APK carries an icon: the `_config().icon` sprite tile, else the
  engine's cat (`icon::launcher_png_for_export`, scaled nearest-neighbour
  to the 512 px square `apk` needs).
- **`_config()` sets the version and orientation**: `android_version_code`,
  `android_version_name` and `orientation` (`landscape` →
  `sensorLandscape`, `portrait`, `sensor` → `fullUser`).
- **`INTERNET` is the only permission**, and only for a game with
  `network = true` in `_config()`.
- **Immersive mode is always on** (`src/android/immersive.rs`). Hiding the
  navigation bar takes `View.setSystemUiVisibility` on the UI thread, which
  runs no code of ours in a NativeActivity, except the activity's native
  callbacks. So `ANativeActivity_onCreate` hides the bars there and wraps
  the glue's `onResume` and `onWindowFocusChanged` to hide them again after
  a task switch or an edge swipe. No sola-raylib bridge is needed.
- **The package name is the game id**, mapped when the id isn't a valid
  Android package (`android_export::package_name`): empty
  segments are dropped, other characters become `_`, a segment that doesn't
  start with a letter gets an `x` prefix, a Java keyword segment gets a `_`
  suffix, and a one-segment id gets `com.nekomata.`. Only an id set in
  `_config().game_id` warns; the engine's `com.nekomata.<name>` fallback is
  mapped silently. So `com.nekomata.my-game` ships as
  `com.nekomata.my_game`. The package is the app's update identity and data
  folder, so the mapping must never change.

The host tests that compile a manifest need the API 34 jar: they look under
`$ANDROID_HOME`, `$ANDROID_SDK_ROOT` and `~/Android/Sdk`, and skip without
it.

### Android logs and crash reports

Every engine message goes to logcat under the `nekomata` tag:

```sh
adb logcat -s nekomata
```

A boot prints `boot: nekomata <version> android`, `boot: data path = …`,
`bundle: …` and `boot: session ready, entering frame loop`. If the first
line is missing, the library never loaded.

A failed launch also leaves `error.txt` in the app's data folder
(`/data/data/<package>/files/`), which survives the crash so the reason
can be read after the fact:

- a Rust panic writes `panic: <message and location>`;
- a native crash (SIGSEGV, SIGABRT, SIGBUS, SIGFPE, SIGILL) appends
  `nekomata crash: signal <n> <NAME> pc=0x… fault=0x…`, with the program
  counter and, for a memory or instruction fault, the faulting address
  (an abort has no `fault=`). It then passes the signal on to the
  handler that was there before (debuggerd's), so the tombstone, the crash
  dump in logcat and the system's "keeps stopping" dialog still happen. A
  panic is followed by its abort line;
- a boot error the engine survives (missing or corrupt bundle, a game that
  fails to load) writes its reason and also shows it on screen for 12
  seconds, which is what a player without adb sees.

Exported APKs aren't debuggable, so `adb shell run-as <package>` can't reach
the file and a stock phone can't read it without root. On an emulator image
that allows `adb root` (not the Google Play ones):

```sh
adb root
adb shell cat /data/data/<package>/files/error.txt
```

On a phone, use logcat instead: panics and boot errors are logged under
`nekomata`, and the system logs a native crash's tombstone under `DEBUG`
(`adb logcat -s nekomata DEBUG`).

A clean launch removes the last launch's `error.txt`. While a boot runs, the
report is kept open as `files/error.txt.pending` and only renamed to
`error.txt` when something is written to it, so the async-signal-safe handler
has a file to write to without creating one.

To check the reports on a device, build a library that can crash on
request, export from it, and ask the next launch to crash (`debug.*`
properties are settable from adb only). The trigger is the
`android-crash-test` cargo feature, which `just build-android` leaves off,
so game exports never carry it:

```sh
just build-android --crash-test x86_64
cargo run -- export examples/hello_nekomata.lua --target android \
    --template-path target/android-template
adb install -r hello_nekomata-android.apk
adb shell setprop debug.nekomata.crash panic   # or: segv
adb shell am start -a android.intent.action.MAIN \
    -c android.intent.category.LAUNCHER -n <package>/android.app.NativeActivity
adb shell setprop debug.nekomata.crash ''      # back to normal
```

## Porting from upstream usagi and rlyrvra/usagi

nekomata picks changes from two sources by porting, not merging (ADR 0007):

- **Upstream usagi** develops on the `next` branch on Codeberg
  (<https://codeberg.org/brettchalupa/usagi>); GitHub is a mirror. Batch 1
  reached upstream `18e5237` and batch 2 reaches `c8ac32a`.
- **rlyrvra/usagi** (zeafy's fork) is ported theme by theme in the order
  ADR 0007 sets. Work written on its restructured `src/` is re-implemented
  on nekomata's flat layout, not ported.

Each ported commit carries a `Ported-from: usagi <sha>` or
`Ported-from: rlyrvra/usagi <sha>` trailer and credits the original author
as co-author. `usagi` identifiers are renamed with no compatibility aliases.
To see what is already in: `git log --grep "Ported-from"`.

A commit that re-implements a rlyrvra design without copying its code
carries a `Based-on: rlyrvra/usagi <sha>` trailer instead, still with zeafy
as co-author. `Ported-from:` stays reserved for code that came across.

An upstream usagi feature re-implemented with a different signature from
upstream carries a `Based-on: usagi <sha>` trailer, crediting the original
author as co-author. Its commit body says how the nekomata API differs.
