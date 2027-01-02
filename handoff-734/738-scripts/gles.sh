# gles.sh <binary> <out prefix> <project>
Xvfb :$D -screen 0 1280x720x24 +extension GLX >/dev/null 2>&1 & X=$!; sleep 1
DISPLAY=:$D LIBGL_ALWAYS_SOFTWARE=1 NEKOMATA_RAYLIB_VERBOSE=1 HOME=/tmp/w/h$D timeout 14 $1 run $3 > $2.log 2>&1 & sleep 9
DISPLAY=:$D import -window root $2.png; sleep 5; kill $X
