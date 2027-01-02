source /tmp/env.sh; cd /home/user/wt/738
cargo build --release --bin nekomata; echo HOST $?
export PATH=/tmp/738bin:$PATH; CARGO_TARGET_DIR=target/gles cargo build --release --features gles --bin nekomata; echo EXIT $?
cp /tmp/w/Cargo.lock.orig Cargo.lock
