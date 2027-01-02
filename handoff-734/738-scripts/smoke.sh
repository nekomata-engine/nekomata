#!/bin/bash
# smoke.sh <runtime dir>: chromium part of the smoke test
set -e; R=/home/user/wt/738; S=$R/target/web-smoke; rm -rf $S; mkdir -p $S
cp $R/web/shell.html $S/index.html; cp $1/nekomata.{js,wasm} $S
for p in game:game net-game:net; do /tmp/w/nekomata-old export $R/tests/web-smoke/${p%:*} --target bundle -o $S/${p#*:}.neko >/dev/null; done
cd $R/tests/web-smoke; export CHROME=/opt/pw-browsers/chromium_headless_shell-1243/chrome-headless-shell-linux64/chrome-headless-shell
WEB_SMOKE_DIR=$S npx playwright test -c pw.local.config.mjs "${@:2}"
