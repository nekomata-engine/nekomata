#!/usr/bin/env bash
# Synth benchmarks in the web build: builds `nekomata-synth-bench` (the
# Plaits per-model benchmark and the voice budget check) for
# wasm32-unknown-emscripten in release, the same Rust code and codegen the
# web runtime ships, and runs it under node (V8, the engine Chromium runs
# the wasm on). No browser, no window, no audio device: render cost is the
# proxy for dropout-free playback. Exits non-zero when the mixer is over
# its voice budget.
#
# Usage: scripts/bench_web.sh [--headroom]
#
# --headroom counts how many voices stay within the budget instead, past
# the voice limit, and passes or fails nothing.
#
# The link flags are the web runtime's (.cargo/config.toml) minus the
# browser-only ones: node as the environment, no audio-focus pre-js.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

features=synth-bench
args=()
# The bench builds its engines on the stack (the game's is a static):
# more than emscripten's 64 KB default stack.
stack=4MB
case "${1:-}" in
  "") ;;
  --headroom) features=voice-headroom; args=(--headroom); stack=64MB ;;
  *) echo "usage: scripts/bench_web.sh [--headroom]" >&2; exit 2 ;;
esac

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
  -sMIN_WEBGL_VERSION=2
  -sMAX_WEBGL_VERSION=2
  -sINITIAL_MEMORY=134217728
  -sALLOW_MEMORY_GROWTH=1
  -sENVIRONMENT=node
  "-sSTACK_SIZE=$stack"
  --js-library=web/neko_save.js
  --js-library=web/neko_fullscreen.js
  --js-library=web/neko_touch.js
  --js-library=web/neko_net.js
  --js-library=web/neko_message.js
)
rustflags=""
for f in "${flags[@]}"; do rustflags+="-C link-arg=$f "; done
# RUSTFLAGS replaces the config's target rustflags instead of adding to them.
export RUSTFLAGS="$rustflags"
export EMCC_CFLAGS="-fwasm-exceptions -sSUPPORT_LONGJMP=wasm -s USE_LIBPNG=1 -s USE_OGG=1 -s USE_VORBIS=1"

cargo build --release --target wasm32-unknown-emscripten \
  --features "$features" --bin nekomata-synth-bench
echo "[bench-web] node $(node --version)"
node target/wasm32-unknown-emscripten/release/nekomata-synth-bench.js ${args[@]+"${args[@]}"}
