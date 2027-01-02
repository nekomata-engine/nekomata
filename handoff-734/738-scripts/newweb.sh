source /tmp/env.sh; export PATH=/tmp/738bin:$PATH; cd /home/user/wt/738
EMCC_CFLAGS="-fwasm-exceptions -sSUPPORT_LONGJMP=wasm -s USE_LIBPNG=1 -s USE_OGG=1 -s USE_VORBIS=1" cargo build --release --target wasm32-unknown-emscripten && mkdir -p /tmp/w/new && cp target/wasm32-unknown-emscripten/release/nekomata.{js,wasm} /tmp/w/new/ && cp web/shell.html /tmp/w/new/
echo EXIT $?
cp /tmp/w/Cargo.lock.orig Cargo.lock
