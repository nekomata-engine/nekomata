//! The `nekomata-jit` binary: the engine built on LuaJIT (ADR 0012). Same
//! shell as `nekomata`; the `luajit` feature picks the Lua VM.

fn main() -> std::process::ExitCode {
    nekomata::main()
}
