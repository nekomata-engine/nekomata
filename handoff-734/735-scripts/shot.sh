#!/bin/bash
# shot.sh <out.png> <keys> <res> [seconds] [binary...]: runs the prototype in Xvfb and takes the window.
out=$1 keys=$2 res=$3 secs=${4:-8}; shift 4
cmd=("$@"); [ ${#cmd[@]} = 0 ] && cmd=(/home/user/wt/prototype/target/release/nekomata run /home/user/wt/prototype/proto3d/game/main.lua)
export HOME=/home/user/work/home; mkdir -p $HOME
n=$((90 + RANDOM % 900))
Xvfb :$n -screen 0 1920x1080x24 +extension GLX >/dev/null 2>&1 & x=$!
sleep 1
DISPLAY=:$n PROTO3D_KEYS=$keys PROTO3D_RES=$res "${cmd[@]}" > ${out%.png}.log 2>&1 & p=$!
sleep $secs
DISPLAY=:$n import -window root $out
kill $p 2>/dev/null; wait $p 2>/dev/null; kill $x
grep -v ALSA ${out%.png}.log
