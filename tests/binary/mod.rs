//! The built engine, for the tests that run it: `nekomata` in the `lua55`
//! flavor, `nekomata-jit` in the `luajit` one.

#[cfg(not(luajit))]
pub const NEKOMATA: &str = env!("CARGO_BIN_EXE_nekomata");
#[cfg(luajit)]
pub const NEKOMATA: &str = env!("CARGO_BIN_EXE_nekomata-jit");
