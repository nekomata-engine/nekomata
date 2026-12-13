//! Platform cfg aliases (ADR 0009). Rust code gates on `desktop`, `web`
//! and `android` instead of naming `target_os` directly. `luajit` marks
//! the `nekomata-jit` build flavor (ADR 0012), for the places that have to
//! tell the Lua VMs apart.

use cfg_aliases::cfg_aliases;

fn main() {
    cfg_aliases! {
        web: { target_os = "emscripten" },
        android: { target_os = "android" },
        desktop: { not(any(web, android)) },
        luajit: { feature = "luajit" },
    }
}
