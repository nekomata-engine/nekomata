#!/usr/bin/env bash
# Synth benchmarks in the web build: builds `nekomata-synth-bench` (the
# Plaits per-model benchmark and the voice budget check) for
# wasm32-unknown-emscripten in release, the same Rust code and codegen the
# web runtime ships, and runs it under node (V8, the engine Chromium runs
# the wasm on). No browser, no window, no audio device: render cost is the
# proxy for dropout-free playback. Exits non-zero when the mixer is over
# its voice budget.
#
# Usage: scripts/bench_web.sh
#
# The link flags are the web runtime's (.cargo/config.toml) minus the
# browser-only ones: node as the environment, no audio-focus pre-js.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

if ! command -v emcc >/dev/null 2>&1; then
  # shellcheck disable=SC1091
  source "$HOME/.local/share/emsdk/emsdk_env.sh" >/dev/null 2>&1 || {
    echo "[bench-web] emcc not on PATH and no emsdk at ~/.local/share/emsdk/. Run scripts/setup_emscripten.sh first." >&2
    exit 1
  }
fi

flags=(
  -sSUPPORT_LONGJMP=wasm
  -sUSE_GLFW=3
  -sINITIAL_MEMORY=134217728
  -sALLOW_MEMORY_GROWTH=1
  -sENVIRONMENT=node
  # The bench builds its engines on the stack (the game's is a static):
  # more than emscripten's 64 KB default stack.
  -sSTACK_SIZE=4MB
  --js-library=web/neko_save.js
  --js-library=web/neko_fullscreen.js
  --js-library=web/neko_touch.js
  --js-library=web/neko_net.js
)
rustflags=""
for f in "${flags[@]}"; do rustflags+="-C link-arg=$f "; done
# RUSTFLAGS replaces the config's target rustflags instead of adding to them.
export RUSTFLAGS="$rustflags"
export EMCC_CFLAGS="-fwasm-exceptions -sSUPPORT_LONGJMP=wasm -s USE_LIBPNG=1 -s USE_OGG=1 -s USE_VORBIS=1"

cargo build --release --target wasm32-unknown-emscripten \
  --features synth-bench --bin nekomata-synth-bench
echo "[bench-web] node $(node --version)"
node target/wasm32-unknown-emscripten/release/nekomata-synth-bench.js
