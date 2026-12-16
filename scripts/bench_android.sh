#!/usr/bin/env bash
# Synth benchmarks on Android: builds `nekomata-synth-bench` (the Plaits
# per-model benchmark and the voice budget check) in release for the ABI
# of the one connected device or emulator, pushes it with adb and runs it
# from a shell there. No app, no window, no audio device: render cost is
# the proxy for dropout-free playback. Exits non-zero when the mixer is
# over its voice budget. Usage:
#
#   scripts/bench_android.sh
#
# Needs adb, the NDK and the device ABI's Rust target (DEVELOPING.md
# "Android Build Notes"). An emulator runs x86_64 on the host's CPU, so
# only a real phone measures what a player hears.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(cd "$here/.." && pwd)"
# shellcheck source=android_env.sh
source "$here/android_env.sh"
cd "$root"

adb wait-for-device
# A booting emulator's apps still compete for the CPU.
until [ "$(adb shell getprop sys.boot_completed | tr -d '\r')" = 1 ]; do sleep 2; done
abi="$(adb shell getprop ro.product.cpu.abi | tr -d '\r')"
target="$(android_rust_target "$abi")"
clang="$(android_clang "$abi")"
upper="$(echo "$target" | tr 'a-z-' 'A-Z_')"
lower="${target//-/_}"
echo "[bench-android] $(adb shell getprop ro.product.model | tr -d '\r'), $abi"
env \
  "CARGO_TARGET_${upper}_LINKER=$clang" \
  "CC_${lower}=$clang" \
  "CXX_${lower}=${clang}++" \
  "AR_${lower}=$ANDROID_LLVM/bin/llvm-ar" \
  cargo build --release --target "$target" --features synth-bench --bin nekomata-synth-bench

remote=/data/local/tmp/nekomata-synth-bench
adb push "target/$target/release/nekomata-synth-bench" "$remote" >/dev/null
adb shell chmod 755 "$remote"
# adb shell doesn't pass the exit status through on every Android release.
out="$(adb shell "$remote; echo \"exit=\$?\"" | tr -d '\r')"
adb shell rm -f "$remote"
printf '%s\n' "$out" | sed '$d'
[ "$(printf '%s\n' "$out" | tail -1)" = exit=0 ]
