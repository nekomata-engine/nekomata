#!/bin/bash
# Builds the prototype and zips it with its start scripts: package.sh <folder>.
set -euo pipefail
cd "$(dirname "$0")/.."
out=$(realpath "$1")
name=nekomata-3d-prototype-linux
cargo build --release --features proto3d --bin nekomata
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
target/release/nekomata export --target host -o "$work/game.zip" proto3d/game
mkdir "$work/$name"
unzip -q "$work/game.zip" -d "$work/$name"
cp proto3d/CREDITS.md "$work/$name/"
cp proto3d/play.txt "$work/$name/README.txt"
cp vendor/r3d/LICENSE "$work/$name/LICENSES/LICENSE-R3D"
start() {
    printf '#!/bin/sh\ncd "$(dirname "$0")" && %s exec ./3d-prototype\n' "$2" > "$work/$name/$1"
    chmod +x "$work/$name/$1"
}
start play.sh "PROTO3D_RES=1280x720"
start goal-720p.sh "PROTO3D_RES=1280x720 PROTO3D_KEYS=GV"
start goal-1080p.sh "PROTO3D_RES=1920x1080 PROTO3D_KEYS=GV"
rm -f "$out/$name.zip"
(cd "$work" && zip -qry "$out/$name.zip" "$name")
ls -la "$out/$name.zip"
