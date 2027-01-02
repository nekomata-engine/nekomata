cd /tmp/fresh; export CARGO_HOME=/tmp/fresh-cargo CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 PATH=/tmp/nopy:$PATH
[ -f ~/.cargo/config.toml ] && mkdir -p $CARGO_HOME && cp ~/.cargo/config.toml $CARGO_HOME/
cargo build --release --locked --features proto3d --bin nekomata && echo FRESH-OK
