# One-time per-clone setup: point git at .githooks/ so the pre-push hook (which runs `just ok`) fires for everyone working in this repo, and the post-merge hook, which moves the community games' submodules after a pull.
setup:
    git config core.hooksPath .githooks
    @echo "[nekomata] git hooks installed (pre-push runs 'just ok', post-merge updates the community games)"

# Last upstream usagi commit (#314). CHANGELOG.md is generated from FORK_POINT..HEAD only, so upstream history stays out of it.
FORK_POINT := "4d2d2cd298d0289329959d8ccf8c3442265c27dc"

# Cargo flags for the `nekomata-jit` build flavor (LuaJIT, ADR 0012). The default flavor is `nekomata` on Lua 5.5.
JIT := "--no-default-features --features luajit"

# Run all checks and tests, on both Lua VM build flavors
ok: changelog-check check-cfg lint-lua doc-check
    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo test
    cargo clippy {{ JIT }} --all-targets -- -D warnings
    cargo test {{ JIT }}

# Clippy and tests on the `nekomata-jit` (LuaJIT) flavor only.
ok-jit:
    cargo clippy {{ JIT }} --all-targets -- -D warnings
    cargo test {{ JIT }}

# Build `nekomata-jit` (LuaJIT) into target/debug/, next to `nekomata`.
build-jit:
    cargo build {{ JIT }}

run:
    cargo run -- dev examples/hello_nekomata.lua

test:
    cargo test

fmt:
    cargo fmt
    deno fmt --ignore=CHANGELOG.md *.md **/*.md **/*.html

# Build the website into site/dist/ and serve it on http://localhost:3536 (needs node 22; see site/README.md).
site:
    cd site && npm ci && npm run build && npm run serve

# Open the pull request that adds a game submitted with the "Share a game" form, by its issue's number. Asks first (needs `gh`; see site/README.md).
add-game issue:
    cd site && npm ci --silent && node submission.mjs add {{ issue }}

# Play a community game before accepting its issue or merging its pull request. Builds the site in a temporary checkout; read the game's code first.
try-game number:
    cd site && npm ci --silent && node try-game.mjs {{ number }}

# Regenerate every picture of the nekomata cat (icon, card logos, vector and 3D files, example sprite tiles) from scripts/cat_design.py. Requires Pillow; output is deterministic.
cat-art:
    python3 scripts/gen_cat_art.py

[doc("""
Check that the README's and the manual's pictures (docs/images/) show the
current build: takes the seven screenshots again in a hidden display and names
those that differ, and the GIFs whose example or script changed since they were
recorded. Writes nothing in the repository; where it puts the new ones is in
what it prints. `python3 scripts/take_screenshots.py NAME.png` retakes one.
Linux; needs Xvfb, xdotool and Pillow.
""")]
[no-exit-message]
check-images:
    @python3 scripts/check_images.py

# Test scripts/check_images.py on throwaway pictures and a throwaway repository. Requires Pillow.
test-check-images:
    python3 scripts/test_check_images.py

# Regenerate the stand-in samples the drums_sampled_ factory presets play (examples/presets/sfx/) from the presets they are bounces of. Run after changing one of those.
stand-ins:
    python3 scripts/gen_stand_ins.py

# Regenerate the factory words (examples/presets/words/), all of them or the ones named (`just factory-words ready game_over`). Requires uv; downloads a 120 MB voice model once. Listen to a word after changing it.
factory-words *words:
    uv run scripts/gen_factory_words.py {{ words }}

[doc("""
Regenerate THIRD_PARTY_LICENSES.md from the current Cargo.lock. Requires
`cargo install cargo-about --features cli`. Run as part of release prep;
CI does not check it (see DEVELOPING.md "Third-party licenses").

The perl step normalizes CRLF -> LF; some upstream license texts ship
with Windows line endings, and git would otherwise warn on commit and
show false drift.
""")]
licenses:
    cargo about generate about.md.hbs --output-file THIRD_PARTY_LICENSES.md
    perl -i -pe 's/\r\n/\n/g' THIRD_PARTY_LICENSES.md

[doc("""
Regenerate CHANGELOG.md from the Conventional Commit history since the
fork point (config: cliff.toml) and each release's highlights
(docs/releases/X.Y.Z.md). Requires `cargo install git-cliff` and
full history plus tags (not a shallow clone). `just ok` and CI fail if
the committed file drifts from this output.

Only tagged versions are rendered; for cutting a release see
DEVELOPING.md "Release Prep".
""")]
changelog *args:
    scripts/changelog.sh {{ args }} {{ FORK_POINT }}..HEAD > CHANGELOG.md.new || { rm -f CHANGELOG.md.new; exit 1; }
    mv CHANGELOG.md.new CHANGELOG.md

# Fail if CHANGELOG.md differs from a fresh `just changelog`. Offline: reads local git history only.
changelog-check:
    scripts/changelog.sh {{ FORK_POINT }}..HEAD | diff -u CHANGELOG.md - || { echo "[nekomata] CHANGELOG.md is stale; run 'just changelog' and commit" >&2; exit 1; }

# Write the manual's cheatsheet from meta/nekomata.lua. Run it after a change to that file; a test in `just ok` fails while the cheatsheet is out of date.
cheatsheet:
    cargo test --quiet --lib write_cheatsheet -- --ignored

# Fail on a broken doc comment: an intra-doc link to nothing, or `<T>` that rustdoc reads as an HTML tag. Both flavors, private items included; desktop cfg only.
doc-check:
    RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --document-private-items
    RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --document-private-items {{ JIT }}

# Fail on a raw `target_os = "emscripten"`/`"android"` in Rust code: gate on the `web`/`android`/`desktop` cfg aliases from build.rs instead (build.rs and Cargo.toml are the only places that name them).
check-cfg:
    @! grep -rnE --include='*.rs' 'target_os *= *"(emscripten|android)"' src tests || { echo "[nekomata] raw target_os gate above; use the web/android/desktop cfg aliases from build.rs" >&2; exit 1; }

[doc("""
Lint the repo's Lua (examples, runtime/, meta/, templates) with
lua-language-server against `.luarc.json`: Information level and up, so
`lowercase-global` (a global that isn't `Capitalized`) fails it. Skips
with a note when lua-language-server isn't installed; CI always runs it.
The Neovim plug-in has its own check, `just check-neovim`.
""")]
lint-lua:
    #!/usr/bin/env bash
    set -uo pipefail
    lls=$(command -v lua-language-server || ls ~/.local/share/nvim/mason/bin/lua-language-server 2>/dev/null)
    if [ -z "$lls" ]; then
      echo "[nekomata] lua-language-server not found; skipping Lua lint (CI runs it)" >&2
      exit 0
    fi
    tmp=$(mktemp -d)
    # `init` writes .luarc.json into projects, so what to leave out of the
    # lint is added to a copy.
    sed '1s#^{#{ "workspace.ignoreDir": [".vscode", "editors/neovim"],#' .luarc.json >"$tmp/luarc.json"
    "$lls" --check=. --configpath="$tmp/luarc.json" --checklevel=Information --check_format=pretty --logpath="$tmp" >"$tmp/out" 2>&1
    status=$?
    tr '\r' '\n' <"$tmp/out" | grep -vE '^ *(>|=|Initializing)|^ *$'
    rm -rf "$tmp"
    exit $status

# Format check, clippy and build of the Zed plug-in (editors/zed), a crate of its own that `just ok` and every cargo command here leave out. Needs `rustup target add wasm32-wasip2`.
check-zed:
    cd editors/zed && cargo fmt --check
    cd editors/zed && cargo clippy --release --locked --target wasm32-wasip2 -- -D warnings
    cd editors/zed && cargo build --release --locked --target wasm32-wasip2

# Type check and build the VS Code plug-in (editors/vscode) into the file that installs it, editors/vscode/nekomata-<version>.vsix. Needs node 22.
build-vscode:
    cd editors/vscode && npm ci && npm run package

# Lint the Neovim plug-in (editors/neovim) with lua-language-server against the API of the `nvim` on the PATH. CI runs it on 0.11.0, the oldest version the plug-in supports.
check-neovim:
    #!/usr/bin/env bash
    set -euo pipefail
    export VIMRUNTIME=$(nvim --clean --headless -c 'lua io.stdout:write(vim.env.VIMRUNTIME)' -c quit)
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    lua-language-server --check=editors/neovim --checklevel=Information --check_format=pretty --logpath="$tmp"

# Copy the completion snippets (editors/snippets/lua.json) into each editor plug-in that has a copy. A test in `just ok` fails when one differs.
snippets:
    for copy in editors/*/snippets/lua.json; do cp editors/snippets/lua.json "$copy"; done

# Open the Nekomata tools window. Optional path is forwarded to `nekomata tools`.

# Example: `just tools examples/spr`.
tools *args:
    cargo run -- tools {{ args }}

[doc("""
One-time toolchain setup for the web build: emscripten + wasm target +
a tiny static server.

emscripten itself is not installed by this recipe — install it from
<https://emscripten.org/docs/getting_started/downloads.html>. After
install, run `source emsdk_env.sh` in your shell so `emcc` is on PATH.
""")]
setup-web:
    rustup target add wasm32-unknown-emscripten
    cargo install simple-http-server

[doc("""
Build the website from this checkout instead of the latest release, and
test it: its links, and that every game on it starts. Shows what the next
release would break on the site. Leaves it in site/dist/; `cd site && npm
run serve` serves it on http://localhost:3536. Needs `emcc` and node 22.
""")]
site-check: build-web-release
    cargo build --release --no-default-features --features luajit --bin nekomata-jit
    cd site && npm ci && npm install --no-save playwright@1.65.1 && npx playwright install chromium
    cd site && export ENGINE=checkout && npm run build && npm test && npm run test:games

build:
    cargo build

build-release:
    cargo build --release

[doc("""
Build the web (wasm) runtime. The runtime is game-agnostic: the bundle
(game.neko) is fetched by the JS shell at startup, so swapping games
does not require an emcc rebuild. `just example-web <name>` rebundles
without touching the runtime.

Requires `emcc` on PATH (see `just setup-web` for the setup notes).
`EMCC_CFLAGS` extends emcc's default flags for *every* invocation
(emscripten ports, raylib's CMake, etc.). See `DEVELOPING.md` for
the wasm-eh ABI rationale.
""")]
build-web:
    bash -c 'set -e; \
      command -v emcc >/dev/null 2>&1 || source ~/.local/share/emsdk/emsdk_env.sh >/dev/null 2>&1 || { echo "[nekomata] emcc not on PATH and no emsdk at ~/.local/share/emsdk/. Run scripts/setup_emscripten.sh first." >&2; exit 1; }; \
      EMCC_CFLAGS="-fwasm-exceptions -sSUPPORT_LONGJMP=wasm -s USE_LIBPNG=1 -s USE_OGG=1 -s USE_VORBIS=1" \
        cargo build --target wasm32-unknown-emscripten'
    mkdir -p target/web
    rm -rf target/web/*
    cp web/shell.html target/web/index.html
    cp web/mock-itch.html target/web/
    cp target/wasm32-unknown-emscripten/debug/nekomata.wasm target/web/
    cp target/wasm32-unknown-emscripten/debug/nekomata.js target/web/
    cargo run --quiet -- export examples/snake --target bundle -o target/web/game.neko

build-web-release:
    bash -c 'set -e; \
      command -v emcc >/dev/null 2>&1 || source ~/.local/share/emsdk/emsdk_env.sh >/dev/null 2>&1 || { echo "[nekomata] emcc not on PATH and no emsdk at ~/.local/share/emsdk/. Run scripts/setup_emscripten.sh first." >&2; exit 1; }; \
      EMCC_CFLAGS="-fwasm-exceptions -sSUPPORT_LONGJMP=wasm -s USE_LIBPNG=1 -s USE_OGG=1 -s USE_VORBIS=1" \
        cargo build --release --target wasm32-unknown-emscripten'
    mkdir -p target/web
    rm -rf target/web/*
    cp web/shell.html target/web/index.html
    cp web/mock-itch.html target/web/
    cp target/wasm32-unknown-emscripten/release/nekomata.wasm target/web/
    cp target/wasm32-unknown-emscripten/release/nekomata.js target/web/
    cargo run --release --quiet -- export examples/snake --target bundle -o target/web/game.neko

[doc("""
Web smoke test: build the release wasm runtime, then load it in headless
Chromium, Firefox and WebKit with a game that plays a sound on its first
frame, and one that talks to a local WebSocket server. Fails if the wasm
aborts, the AudioContext doesn't reach `running`, no audio signal arrives, or
a connection's events aren't the expected ones. Needs node; installs Playwright and its
browsers under tests/web-smoke/ on first run. Extra args go to Playwright.
Example: `just web-smoke --project firefox`. See DEVELOPING.md.
""")]
web-smoke *args: build-web-release
    scripts/web_smoke_test.sh {{ args }}

[doc("""
Build the web runtime (via build-web) and bundle the named example into
target/web/game.neko. The runtime is rebuilt first so a Rust change can't
leave a stale wasm running an old API; the cargo build no-ops when nothing
changed, so repeat game-swaps stay cheap. Refresh the browser tab to load
the new game. Example: `just example-web spr`.
""")]
example-web name: build-web
    cargo run --quiet -- export examples/{{ name }} --target bundle -o target/web/game.neko
    @echo "[nekomata] target/web/game.neko swapped to examples/{{ name }}"

[doc("""
Build libnekomata.so for Android (arm64-v8a and x86_64, API 28) into
target/android/<abi>/ and run the symbol audit on each, then assemble
the export template target/android-template/. Pass ABIs to
build only those, and --debug for a debug build. Needs the NDK and the
Rust targets: see DEVELOPING.md "Android Build Notes".
Example: `just build-android arm64-v8a`.
""")]
build-android *args:
    scripts/build_android.sh {{ args }}

# Test the Android symbol audit against small fixture libraries built with the NDK.
test-android-audit:
    scripts/test_android_symbol_audit.sh

[doc("""
Serve target/web/ locally on port 3535. Does NOT rebuild; pair with
`just build-web` (one-time runtime build) and `just example-web <name>`
(swap games without clobbering the runtime).
""")]
serve-web:
    simple-http-server --index --nocache -p ${PORT:=3535} target/web

[doc("""
Package the current local web runtime + a named example as an
itch-ready zip at `target/<name>-web.zip`. Use this for pre-release
testing of the engine itself (verifies the in-development wasm
against itch's actual iframe wrapper). Example: `just package-web-zip notetris`.

Distinct from `nekomata export --target web`: that ships with the
*released* engine binary, or the build `just install-web-template` last
kept on a `-dev` version; this ships with whatever's in the local
working tree, which is what you want when validating an RC. The
mock-itch.html dev harness is intentionally excluded.
""")]
package-web-zip name:
    just build-web-release
    cargo run --release --quiet -- export examples/{{ name }} --target bundle -o target/web/game.neko
    cd target/web && rm -f ../{{ name }}-web.zip && zip -q ../{{ name }}-web.zip index.html nekomata.js nekomata.wasm game.neko
    @echo "[nekomata] target/{{ name }}-web.zip"

# Smoke-test a `.neko` bundle: export it, then run via `nekomata run`. Drops the bundle file in the cwd. Example: `just bundle snake`.
bundle name:
    cargo run --quiet -- export examples/{{ name }} --target bundle
    cargo run --quiet -- run {{ name }}.neko

# Release-build `nekomata` and `nekomata-jit` (LuaJIT) and copy both to ~/.local/bin/ for testing.
install:
    cargo build --release
    cargo build --release {{ JIT }}
    mkdir -p ~/.local/bin
    cp target/release/nekomata target/release/nekomata-jit ~/.local/bin/
    @echo "[nekomata] installed nekomata and nekomata-jit to ~/.local/bin/"

[doc("""
Build the release web runtime and keep it as this version's web template, so
`nekomata export --target web` works for any game while the version is a
`-dev` one, which has no template to download. Run it again after engine
changes: nothing else updates the template. The `nekomata` that exports must
have the checkout's version (`just install`). Needs `emcc`.
""")]
install-web-template: build-web-release
    cargo run --release --quiet -- templates add target/web

# Run a specific example in dev mode (live-reload on). Works for flat files (`just example hello_nekomata`) and directory examples `just example spr` -> examples/spr/main.lua. Builds nekomata-jit too, so a `lua_vm = "luajit"` example (`just example luajit`) can hand off to it.
example name: build-jit
    cargo run -- dev examples/{{ name }}

# Headless catmark benchmark on both Lua VMs: the Lua side of a frame (physics plus draw calls into the engine, no rendering) at fixed cat counts. No window. Release builds.
bench-catmark:
    cargo test --release --lib bench_catmark -- --ignored --nocapture --test-threads=1
    cargo test --release --no-default-features --features luajit --lib bench_catmark -- --ignored --nocapture --test-threads=1

[doc("""
Measure an instrument file headless, as the model init tests do: its peak
(before the mixer's soft clip), its RMS and how far that sits from the VA
model init's, and the pitch it plays at `note` (MIDI, 60 = middle C) and
from C2 to C6. Sustained sounds are released at 500 ms of a 1 s render;
one-shots are measured over their own decay. No window.
""")]
measure-instrument file note="60":
    NEKO_MEASURE_FILE={{ absolute_path(file) }} NEKO_MEASURE_NOTE={{ note }} cargo test -q --release --lib measure_instrument_file -- --ignored --nocapture --test-threads=1

# Headless benchmark of each Plaits model, a part's tone and each send: its cost per second of audio while it sounds and while a long decay fades to silence. No window. Release build; the models are Rust only, so one Lua flavor covers them.
bench-plaits:
    cargo test --release --lib bench_plaits_models -- --ignored --nocapture --test-threads=1

# Headless voice budget check: whether the mixer renders the voice budget, 16 voices of two parts of the most expensive model, 16 of two looping stereo samples, and 16 decaying voices fading to silence, every voice feeding both sends, under half of real time per audio buffer. Fails over budget. No window. Release build.
bench-voices:
    cargo test --release --lib bench_voice_budget -- --ignored --nocapture --test-threads=1

[arg("where", pattern="desktop|web|android")]
[doc("""
Count how many voices stay within the voice budget's limits on time, past the
voice limit: light ones (one part, no sends) and the heaviest (two parts,
filters, modulators, both sends). `where` is `desktop`, `web` (wasm, run under
node) or `android` (the one device adb sees, then its slowest cores alone).
Passes or fails nothing. No window. Release build.
""")]
bench-headroom where="desktop":
    {{ if where == "desktop" { "cargo run --release --features voice-headroom --bin nekomata-synth-bench -- --headroom" } else { "scripts/bench_" + where + ".sh --headroom" } }}

# The Plaits benchmark and the voice budget check in the web build: wasm, release, run under node. No browser, no window. Needs emsdk (DEVELOPING.md "Measuring the synth on web and Android").
bench-web:
    scripts/bench_web.sh

# The Plaits benchmark and the voice budget check on the one Android device or emulator adb sees, run from an adb shell; then the voice budget in 192-frame buffers pinned to the slowest cores, which fails over the slow-core budget, and unpinned, report only. No app, no window. Needs the NDK (DEVELOPING.md "Measuring the synth on web and Android").
bench-android:
    scripts/bench_android.sh

[doc("""
Re-record the Plaits reference recordings in tests/fixtures/plaits/ from
Plaits' own C++ code, which src/plaits/ is tested against. `eurorack` is a
pichenettes/eurorack checkout with its stmlib submodule (the fixtures were
recorded from eurorack f4cfa76, stmlib e3bd7c9). Needs a C++ compiler.
Each line records one fixture: keep it in step with the `REFERENCES` table
in src/plaits/reference_tests.rs. The 6-op FM lines play nekomata-made DX7
voices from tests/fixtures/plaits/dx7_bank.syx, which the cargo line writes.
""")]
plaits-fixtures eurorack:
    make -C scripts/plaits-ref EURORACK={{ absolute_path(eurorack) }}
    scripts/plaits-ref/plaits-ref --model 8 --note 57 --harmonics 0.3 --timbre 0.6 --morph 0.4 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/va_a3.f32
    scripts/plaits-ref/plaits-ref --model 8 --note 45 --harmonics 0.85 --timbre 0.9 --morph 0.75 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/va_a2_sync.f32
    scripts/plaits-ref/plaits-ref --model 9 --note 57 --harmonics 0.3 --timbre 0.6 --morph 0.4 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/waveshaping_a3.f32
    scripts/plaits-ref/plaits-ref --model 9 --note 45 --harmonics 0.8 --timbre 0.9 --morph 0.7 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/waveshaping_a2_folded.f32
    scripts/plaits-ref/plaits-ref --model 10 --note 57 --harmonics 0.3 --timbre 0.6 --morph 0.4 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/fm2_a3.f32
    scripts/plaits-ref/plaits-ref --model 10 --note 45 --harmonics 0.7 --timbre 0.8 --morph 0.8 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/fm2_a2_feedback.f32
    scripts/plaits-ref/plaits-ref --model 11 --note 57 --harmonics 0.3 --timbre 0.6 --morph 0.4 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/formant_a3.f32
    scripts/plaits-ref/plaits-ref --model 11 --note 45 --harmonics 0.7 --timbre 0.3 --morph 0.8 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/formant_a2.f32
    scripts/plaits-ref/plaits-ref --model 12 --note 57 --harmonics 0.3 --timbre 0.6 --morph 0.4 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/additive_a3.f32
    scripts/plaits-ref/plaits-ref --model 12 --note 45 --harmonics 0.8 --timbre 0.3 --morph 0.7 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/additive_a2_bumps.f32
    scripts/plaits-ref/plaits-ref --model 13 --note 57 --harmonics 0.3 --timbre 0.6 --morph 0.4 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/wavetable_a3.f32
    scripts/plaits-ref/plaits-ref --model 13 --note 45 --harmonics 0.8 --timbre 0.3 --morph 0.7 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/wavetable_a2_quantized.f32
    scripts/plaits-ref/plaits-ref --model 14 --note 57 --harmonics 0.3 --timbre 0.6 --morph 0.4 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/chords_a3.f32
    scripts/plaits-ref/plaits-ref --model 14 --note 45 --harmonics 0.8 --timbre 0.3 --morph 0.7 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/chords_a2_wavetable.f32
    # Speech: nekomata's harmonics spans Plaits' lower third (naive, SAM, LPC
    # phonemes), so each line passes a third of the REFERENCES harmonics.
    scripts/plaits-ref/plaits-ref --model 15 --note 57 --harmonics 0.125 --timbre 0.6 --morph 0.4 --trigger gate --gate-off-ms 100 --ms 200 -o tests/fixtures/plaits/speech_a3_naive_sam.f32
    scripts/plaits-ref/plaits-ref --model 15 --note 50 --harmonics 0.25 --timbre 0.3 --morph 0.7 --trigger gate --gate-off-ms 100 --ms 200 -o tests/fixtures/plaits/speech_d3_sam_lpc.f32
    scripts/plaits-ref/plaits-ref --model 15 --note 45 --harmonics 0.33333334 --timbre 0.5 --morph 0.5 --trigger gate --gate-off-ms 100 --ms 200 -o tests/fixtures/plaits/speech_a2_lpc.f32
    scripts/plaits-ref/plaits-ref --model 16 --note 57 --harmonics 0.6 --timbre 0.5 --morph 0.4 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/swarm_a3.f32
    scripts/plaits-ref/plaits-ref --model 17 --note 60 --harmonics 0.3 --timbre 0.7 --morph 0.6 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/filtered_noise_c4.f32
    scripts/plaits-ref/plaits-ref --model 18 --note 60 --harmonics 0.5 --timbre 0.6 --morph 0.3 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/particle_diffused.f32
    scripts/plaits-ref/plaits-ref --model 18 --note 72 --harmonics 0.3 --timbre 0.4 --morph 0.8 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/particle_resonant.f32
    scripts/plaits-ref/plaits-ref --model 19 --note 45 --harmonics 0.1 --timbre 0.5 --morph 0.6 --trigger gate --gate-off-ms 50 --ms 100 -o tests/fixtures/plaits/string_bridge_a2.f32
    scripts/plaits-ref/plaits-ref --model 19 --note 52 --harmonics 0.9 --timbre 0.7 --morph 0.97 --trigger gate --gate-off-ms 50 --ms 100 -o tests/fixtures/plaits/string_dispersion_e3.f32
    scripts/plaits-ref/plaits-ref --model 20 --note 48 --harmonics 0.4 --timbre 0.6 --morph 0.5 --trigger gate --gate-off-ms 50 --ms 100 -o tests/fixtures/plaits/modal_c3.f32
    scripts/plaits-ref/plaits-ref --model 21 --note 36 --harmonics 0.7 --timbre 0.5 --morph 0.6 --trigger gate --gate-off-ms 50 --ms 100 -o tests/fixtures/plaits/bass_drum_c2.f32
    scripts/plaits-ref/plaits-ref --model 22 --note 50 --harmonics 0.5 --timbre 0.4 --morph 0.5 --trigger gate --gate-off-ms 50 --ms 100 -o tests/fixtures/plaits/snare_808.f32
    scripts/plaits-ref/plaits-ref --model 22 --note 55 --harmonics 0.3 --timbre 0.85 --morph 0.7 --trigger gate --gate-off-ms 50 --ms 100 -o tests/fixtures/plaits/snare_extra_modes.f32
    scripts/plaits-ref/plaits-ref --model 23 --note 72 --harmonics 0.4 --timbre 0.6 --morph 0.5 --trigger gate --gate-off-ms 50 --ms 100 -o tests/fixtures/plaits/hi_hat_c5.f32
    scripts/plaits-ref/plaits-ref --model 0 --note 45 --harmonics 0.2 --timbre 0.55 --morph 0.3 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/va_vcf_a2.f32
    scripts/plaits-ref/plaits-ref --model 0 --note 52 --harmonics 0.85 --timbre 0.4 --morph 0.9 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/va_vcf_e3_resonant.f32
    scripts/plaits-ref/plaits-ref --model 1 --note 57 --harmonics 0.3 --timbre 0.6 --morph 0.4 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/pd_a3.f32
    scripts/plaits-ref/plaits-ref --model 1 --note 48 --harmonics 0.75 --timbre 0.9 --morph 0.85 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/pd_c3_pulse.f32
    scripts/plaits-ref/plaits-ref --model 5 --note 57 --harmonics 0.3 --timbre 0.6 --morph 0.4 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/wave_terrain_a3.f32
    scripts/plaits-ref/plaits-ref --model 5 --note 36 --harmonics 0.9 --timbre 0.95 --morph 0.97 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/wave_terrain_c2_wavetable.f32
    scripts/plaits-ref/plaits-ref --model 5 --note 55 --harmonics 0.72 --timbre 0.8 --morph 0.1 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/wave_terrain_g3_wavetable.f32
    scripts/plaits-ref/plaits-ref --model 5 --note 40 --harmonics 0.02 --timbre 0.9 --morph 0.6 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/wave_terrain_e2_folds.f32
    scripts/plaits-ref/plaits-ref --model 7 --note 57 --harmonics 0.3 --timbre 0.6 --morph 0.4 --trigger none --ms 100 -o tests/fixtures/plaits/chiptune_a3.f32
    scripts/plaits-ref/plaits-ref --model 7 --note 48 --harmonics 0.8 --timbre 0.85 --morph 0.9 --trigger none --ms 100 -o tests/fixtures/plaits/chiptune_c3_inverted.f32
    scripts/plaits-ref/plaits-ref --model 6 --note 57 --harmonics 0.3 --timbre 0.6 --morph 0.4 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/string_machine_a3.f32
    scripts/plaits-ref/plaits-ref --model 6 --note 36 --harmonics 0.75 --timbre 0.15 --morph 0.85 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/string_machine_c2_organ.f32
    scripts/plaits-ref/plaits-ref --model 6 --note 84 --harmonics 0.95 --timbre 0.9 --morph 0.6 --trigger gate --gate-off-ms 100 --ms 100 -o tests/fixtures/plaits/string_machine_c6_high.f32
    cargo test --lib write_dx7_reference_bank -- --ignored
    scripts/plaits-ref/plaits-ref --model 2 --syx tests/fixtures/plaits/dx7_bank.syx --patch 0 --note 60 --harmonics 0.9 --accent 0.9 --timbre 0.5 --morph 0.5 --trigger gate --gate-off-ms 100 --ms 150 -o tests/fixtures/plaits/six_op_e_piano.f32
    scripts/plaits-ref/plaits-ref --model 2 --syx tests/fixtures/plaits/dx7_bank.syx --patch 3 --note 52 --harmonics 0.2 --accent 0.2 --timbre 0.7 --morph 0.3 --trigger gate --gate-off-ms 100 --ms 150 -o tests/fixtures/plaits/six_op_brass_soft.f32
    scripts/plaits-ref/plaits-ref --model 2 --syx tests/fixtures/plaits/dx7_bank.syx --patch 4 --note 64 --harmonics 0.6 --accent 0.6 --timbre 0.4 --morph 0.6 --trigger gate --gate-off-ms 100 --ms 150 -o tests/fixtures/plaits/six_op_alg4.f32
    scripts/plaits-ref/plaits-ref --model 2 --syx tests/fixtures/plaits/dx7_bank.syx --patch 5 --note 45 --harmonics 1.0 --accent 1.0 --timbre 0.55 --morph 0.45 --trigger gate --gate-off-ms 100 --ms 150 -o tests/fixtures/plaits/six_op_alg6.f32

# Benchmark catmark on one Lua VM: `just catmark` (lua55) or `just catmark luajit` (nekomata-jit). Release build, verbose per-second frame stats; see the header of examples/catmark.lua.
catmark vm="lua55":
    #!/usr/bin/env bash
    set -euo pipefail
    case "{{ vm }}" in
      lua55) NEKOMATA_VERBOSE=1 cargo run --release -- run examples/catmark.lua ;;
      luajit) NEKOMATA_VERBOSE=1 cargo run --release --no-default-features --features luajit --bin nekomata-jit -- run examples/catmark.lua ;;
      *) echo "[nekomata] vm must be lua55 or luajit, got {{ vm }}" >&2; exit 1 ;;
    esac

# Stress test: how much a game can do at 60 fps, scene by scene, on one Lua VM: `just stress-test` (lua55) or `just stress-test luajit` (nekomata-jit). Release build, fullscreen; see the header of examples/stress_test/main.lua.
stress-test vm="lua55":
    #!/usr/bin/env bash
    set -euo pipefail
    case "{{ vm }}" in
      lua55) cargo run --release -- run --fullscreen examples/stress_test ;;
      luajit) cargo run --release --no-default-features --features luajit --bin nekomata-jit -- run --fullscreen examples/stress_test ;;
      *) echo "[nekomata] vm must be lua55 or luajit, got {{ vm }}" >&2; exit 1 ;;
    esac

examples:
    just example hello_nekomata
    just example shapes
    just example demoscene
    just example cube
    just example input
    just example input_test
    just example versus
    just example spr
    just example sound
    just example presets
    just example sections
    just example jumper
    just example multifile
    just example operators
    just example snake
    just example notetris
    just example px
    just example pico8
    just example dialog
    just example music
    just example save
    just example mouse
    just example mouse_physics
    just example scrolling
    just example waypoint
    just example shader
    just example text
    just example keyboard
    just example util
    just example state_machine
    just example effect
    just example debug
    just example resolution/vertical
    just example resolution/high_res
    just example custom_sprite_size
    just example custom_menu
    just example custom_font
    just example palette_swap
    just example level_from_csv
    just example level_from_json
    just example localization
    just example to_json
    just example catmark
    just example stress_test
    just example pixel_perfect
    just example echo
    just example luajit
    NEKOMATA_VERBOSE=1 just example diagnostics
