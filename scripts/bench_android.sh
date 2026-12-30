#!/usr/bin/env bash
# Synth benchmarks on Android: builds `nekomata-synth-bench` (the Plaits
# per-model benchmark and the voice budget check) in release for the ABI
# of the one connected device or emulator, pushes it with adb and runs it
# from a shell there. No app, no window, no audio device: render cost is
# the proxy for dropout-free playback. Exits non-zero when the mixer is
# over its voice budget in 480-frame buffers, wherever the scheduler runs
# it, or over the slow-core budget (ADR 0021) pinned with taskset to the
# CPUs with the lowest max frequency, in 192-frame (4 ms) buffers, a
# low-latency AAudio burst. Then a report-only run in the same buffers,
# unpinned: lines over the slow-core budget are marked but don't change
# the exit status. Usage:
#
#   scripts/bench_android.sh [--headroom]
#
# --headroom counts how many voices stay within each budget instead, past
# the voice limit: in 480-frame buffers wherever the scheduler runs it,
# then in 192-frame buffers on the slowest cores. It passes or fails
# nothing.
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

features=synth-bench
case "${1:-}" in
  "") ;;
  --headroom) features=voice-headroom ;;
  *) echo "usage: scripts/bench_android.sh [--headroom]" >&2; exit 2 ;;
esac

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
  cargo build --release --target "$target" --features "$features" --bin nekomata-synth-bench

remote=/data/local/tmp/nekomata-synth-bench
adb push "target/$target/release/nekomata-synth-bench" "$remote" >/dev/null
adb shell chmod 755 "$remote"
trap 'adb shell rm -f "$remote"' EXIT

# Runs `$1` in an adb shell, prints its output and returns its exit status
# (adb shell doesn't pass it through on every Android release).
run_on_device() {
  local out
  out="$(adb shell "$1; echo \"exit=\$?\"" | tr -d '\r')"
  printf '%s\n' "$out" | sed '$d'
  [ "$(printf '%s\n' "$out" | tail -1)" = exit=0 ]
}

# The gate: the Plaits benchmark and the voice budget in 480-frame buffers,
# wherever the scheduler puts a steady load (a fast core).
status=0
if [ "$features" = voice-headroom ]; then
  run_on_device "$remote --headroom" || status=$?
else
  run_on_device "$remote" || status=$?
fi

# The slowest cores: the CPUs sharing the lowest cpuinfo_max_freq, read on
# the device, since phones differ. A CPU with no cpufreq counts as 0.
freqs="$(adb shell 'for d in /sys/devices/system/cpu/cpu[0-9]*; do
  echo "${d##*/cpu} $(cat "$d/cpufreq/cpuinfo_max_freq" 2>/dev/null || echo 0)"
done' | tr -d '\r')"
lowest="$(printf '%s\n' "$freqs" | awk 'NR == 1 || $2 < min { min = $2 } END { print min }')"
slow="$(printf '%s\n' "$freqs" | awk -v f="$lowest" '$2 == f { print $1 }' | sort -n | tr '\n' ' ')"
slow="${slow% }"
mask=0
for cpu in $slow; do mask=$((mask | (1 << cpu))); done
mask="$(printf '%x' "$mask")"
all="$(printf '%s\n' "$freqs" | wc -l | tr -d ' ')"
if [ "$(printf '%s\n' "$freqs" | awk '{ print $2 }' | sort -u | wc -l)" -eq 1 ]; then
  where="all $all CPUs share one max frequency, so pinned to all of them"
else
  where="pinned to the slowest cores"
fi
if [ "$lowest" -ge 1000 ]; then max="max $((lowest / 1000)) MHz"
elif [ "$lowest" -gt 0 ]; then max="max $lowest kHz"
else max="no cpufreq"; fi
echo
echo "[bench-android] Slow cores (the slow-core budget, ADR 0021): CPUs $slow (mask $mask), \
$max, 192-frame buffers; $where"
if [ "$features" = voice-headroom ]; then
  run_on_device "taskset $mask $remote --frames 192 --slow-core --headroom" || status=$?
  exit "$status"
fi
run_on_device "taskset $mask $remote --frames 192 --slow-core --voices-only" || status=$?

# Unpinned in the same short buffers: a per-burst cost shows apart from
# core placement (#377).
echo
echo "[bench-android] Unpinned (report only), 192-frame buffers"
run_on_device "$remote --frames 192 --report-only --voices-only" || true

exit "$status"
