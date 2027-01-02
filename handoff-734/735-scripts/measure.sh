#!/bin/bash
export HOME=/home/user/work/home; B=/home/user/work/nekomata-base; R=/home/user/wt/prototype/target/release/nekomata; G=/home/user/wt/prototype/proto3d/game/main.lua
Xvfb :77 -screen 0 1920x1080x24 +extension GLX >/dev/null 2>&1 & x=$!; sleep 1; export DISPLAY=:77
t(){ local s=$(date +%s%N); "$@" 2>/dev/null | grep '^proto3d' >&2; local e=$(date +%s%N); echo $(( (e-s)/1000000 )); }
echo "== start to end of frame 1, ms, 5 runs"
for c in "base|$B|" "r3d build, no scene|$R|X" "r3d plain scene|$R|" "r3d goal scene|$R|G"; do IFS='|' read n b k <<<"$c"
 echo "$n: $(for i in 1 2 3 4 5; do PROTO3D_QUIT=1 PROTO3D_KEYS=$k t $b run $G 2>/dev/null; done | sort -n | tr '\n' ' ')"; done
echo "== 2D only, ms a frame over 600 frames (uncapped)"
for c in "base|$B|" "r3d build, no scene|$R|XH"; do IFS='|' read n b k <<<"$c"
 a=$(PROTO3D_FPS=100000 PROTO3D_QUIT=1 PROTO3D_KEYS=$k t $b run $G 2>/dev/null); z=$(PROTO3D_FPS=100000 PROTO3D_QUIT=601 PROTO3D_KEYS=$k t $b run $G 2>/dev/null); echo "$n: $(echo "scale=3; ($z-$a)/600" | bc)"; done
echo "== scenes"
for res in 1280x720 1920x1080; do for k in V GV GVL; do PROTO3D_RES=$res PROTO3D_KEYS=$k PROTO3D_QUIT=14 timeout 60 $R run $G 2>/dev/null | grep '^proto3d'; done; done
kill $x
