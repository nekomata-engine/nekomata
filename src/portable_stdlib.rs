//! The standard library a game sees, which follows the **Lua VM** it
//! declares (ADR 0012).
//!
//! A `lua55` game sees plain Lua 5.5 (or plain LuaJIT, when `nekomata-jit`
//! runs it). A `luajit` game sees one portable environment on both VMs,
//! so code that works natively also works where it runs on `lua55` (every
//! platform except Linux x64 and Windows x64):
//!
//! - `bit` is LuaJIT's BitOp API: the native library on LuaJIT, a Rust
//!   implementation with the same results on `lua55`.
//!   `require("bit")` returns it on both.
//! - `table.unpack` exists.
//! - `unpack`, `setfenv`, `jit` and `ffi` are gone, including from
//!   `package.loaded` and `package.preload`, so `require("ffi")` fails.
//!   So are the modules LuaJIT 2.1 preloads with no Lua 5.5 counterpart
//!   (`table.new`, `table.clear`, `string.buffer`).

use crate::api::fallible;
use crate::lua_vm::LuaVm;
use mlua::prelude::*;

/// Shapes the standard library of `lua` for a game that declares `vm`.
/// Called from API setup, after [`crate::api::install_wrap_helper`] and
/// before any game code runs.
pub fn install(lua: &Lua, vm: LuaVm) -> LuaResult<()> {
    if vm == LuaVm::Lua55 {
        return Ok(());
    }
    let globals = lua.globals();
    // LuaJIT's own `bit` stays; Lua 5.5 gets the Rust one.
    if globals.get::<LuaValue>("bit")?.is_nil() {
        globals.set("bit", bit_library(lua)?)?;
    }
    let package: LuaTable = globals.get("package")?;
    let loaded: LuaTable = package.get("loaded")?;
    loaded.set("bit", globals.get::<LuaValue>("bit")?)?;
    let table: LuaTable = globals.get("table")?;
    if table.get::<LuaValue>("unpack")?.is_nil() {
        table.set("unpack", globals.get::<LuaValue>("unpack")?)?;
    }
    for name in UNPORTABLE {
        globals.set(*name, LuaValue::Nil)?;
    }
    for field in ["loaded", "preload"] {
        let modules: LuaTable = package.get(field)?;
        let mut doomed = Vec::new();
        for pair in modules.pairs::<LuaValue, LuaValue>() {
            let (key, _) = pair?;
            if let LuaValue::String(s) = &key
                && is_unportable_module(&s.to_string_lossy())
            {
                doomed.push(key);
            }
        }
        for key in doomed {
            modules.set(key, LuaValue::Nil)?;
        }
    }
    Ok(())
}

/// Globals a `luajit` game must not see: they exist on only one VM.
const UNPORTABLE: &[&str] = &["unpack", "setfenv", "jit", "ffi"];

/// `jit`, its `jit.*` submodules, `ffi`, and the other modules LuaJIT 2.1
/// preloads (`lib_table.c`, `lib_buffer.c`) that Lua 5.5 lacks.
fn is_unportable_module(name: &str) -> bool {
    matches!(
        name,
        "ffi" | "jit" | "table.new" | "table.clear" | "string.buffer"
    ) || name.starts_with("jit.")
}

/// LuaJIT's `bit` library (BitOp), for Lua 5.5. Every operation works on
/// 32-bit integers and returns a signed 32-bit result, as on LuaJIT.
///
/// Each function reports a bad argument through [`fallible`] (a Lua
/// `error`) rather than a Rust `Err`, whose longjmp across Rust frames
/// aborts on Windows MSVC.
fn bit_library(lua: &Lua) -> LuaResult<LuaTable> {
    let bit = lua.create_table()?;
    let unary = |name: &'static str, op: fn(i32) -> i32| {
        let raw = lua.create_function(move |lua, x: LuaValue| {
            Ok(outcome(tobit(lua, &x, 1, name).map(op)))
        })?;
        fallible(lua, raw)
    };
    bit.set("tobit", unary("tobit", |x| x)?)?;
    bit.set("bnot", unary("bnot", |x| !x)?)?;
    bit.set("bswap", unary("bswap", i32::swap_bytes)?)?;
    let fold = |name: &'static str, op: fn(i32, i32) -> i32| {
        let raw = lua.create_function(move |lua, args: LuaMultiValue| {
            let mut args = args.into_iter();
            let first = args.next().unwrap_or(LuaValue::Nil);
            let folded = tobit(lua, &first, 1, name).and_then(|first| {
                args.enumerate().try_fold(first, |acc, (i, arg)| {
                    tobit(lua, &arg, i + 2, name).map(|x| op(acc, x))
                })
            });
            Ok(outcome(folded))
        })?;
        fallible(lua, raw)
    };
    bit.set("band", fold("band", |a, b| a & b)?)?;
    bit.set("bor", fold("bor", |a, b| a | b)?)?;
    bit.set("bxor", fold("bxor", |a, b| a ^ b)?)?;
    let shift = |name: &'static str, op: fn(i32, u32) -> i32| {
        let raw = lua.create_function(move |lua, (x, n): (LuaValue, LuaValue)| {
            let shifted = tobit(lua, &x, 1, name)
                .and_then(|x| Ok(op(x, tobit(lua, &n, 2, name)? as u32 & 31)));
            Ok(outcome(shifted))
        })?;
        fallible(lua, raw)
    };
    bit.set("lshift", shift("lshift", |x, n| x << n)?)?;
    bit.set("rshift", shift("rshift", |x, n| ((x as u32) >> n) as i32)?)?;
    bit.set("arshift", shift("arshift", |x, n| x >> n)?)?;
    bit.set("rol", shift("rol", |x, n| x.rotate_left(n))?)?;
    bit.set("ror", shift("ror", |x, n| x.rotate_right(n))?)?;
    let tohex = lua.create_function(|lua, (x, n): (LuaValue, LuaValue)| {
        let hex = tobit(lua, &x, 1, "tohex").and_then(|x| {
            let n = if n.is_nil() {
                8
            } else {
                tobit(lua, &n, 2, "tohex")?
            };
            let digits = n.unsigned_abs().min(8) as usize;
            let hex = if n < 0 {
                format!("{:08X}", x as u32)
            } else {
                format!("{:08x}", x as u32)
            };
            Ok(hex[8 - digits..].to_owned())
        });
        Ok(outcome(hex))
    })?;
    bit.set("tohex", fallible(lua, tohex)?)?;
    Ok(bit)
}

/// A `bit` result in [`fallible`]'s `(value, err_message)` shape.
fn outcome<T>(result: Result<T, String>) -> (Option<T>, Option<String>) {
    match result {
        Ok(v) => (Some(v), None),
        Err(e) => (None, Some(e)),
    }
}

/// Normalizes argument `arg` of `bit.<name>` to a signed 32-bit integer the
/// way LuaJIT does: an integer wraps modulo 2^32, a float rounds to the
/// nearest integer (ties to even) and then wraps, and a numeric string
/// converts first. Anything else is a "bad argument" message.
fn tobit(lua: &Lua, x: &LuaValue, arg: usize, name: &str) -> Result<i32, String> {
    let n = match x {
        LuaValue::Integer(i) => return Ok(*i as i32),
        LuaValue::Number(n) => Some(*n),
        LuaValue::String(_) => lua.coerce_number(x.clone()).ok().flatten(),
        _ => None,
    };
    n.map(float_tobit).ok_or_else(|| {
        format!(
            "bad argument #{arg} to '{name}' (number expected, got {})",
            x.type_name()
        )
    })
}

/// LuaJIT's `lj_num2bit`: adding 2^52 + 2^51 puts the integer part of
/// `n`, rounded ties-to-even, in the low 32 bits of the double.
fn float_tobit(n: f64) -> i32 {
    (n + 6_755_399_441_055_744.0).to_bits() as u32 as i32
}

#[cfg(test)]
mod tests {
    use crate::api::setup_api;
    use crate::lua_vm::LuaVm;
    use mlua::prelude::*;

    /// A fresh VM opened like the session's (`unsafe_new`: the full
    /// standard library) with API setup for `vm`.
    fn env(vm: LuaVm) -> Lua {
        let lua = unsafe { Lua::unsafe_new() };
        setup_api(&lua, false, vm).unwrap();
        lua
    }

    fn run(lua: &Lua, snippet: &str) {
        lua.load(snippet)
            .exec()
            .unwrap_or_else(|e| panic!("{e}\n--- snippet ---\n{snippet}"));
    }

    #[test]
    fn a_luajit_game_has_bit_with_luajit_results() {
        run(
            &env(LuaVm::Luajit),
            r#"
            assert(bit.band(0xFF, 0x0F) == 15)
            assert(bit.band(0xFFFFFFFF, 0xFFFFFFFF) == -1)
            assert(bit.band(7, 6, 3) == 2)
            assert(bit.bor(1, 2, 4) == 7)
            assert(bit.bxor(5, 3) == 6)
            assert(bit.bxor(1, 2, 4, 1) == 6)
            assert(bit.bnot(0) == -1)
            assert(bit.lshift(1, 4) == 16)
            assert(bit.lshift(1, 31) == -2147483648)
            assert(bit.lshift(1, 33) == 2)
            assert(bit.rshift(-1, 28) == 15)
            assert(bit.rshift(256, 4) == 16)
            assert(bit.arshift(-256, 4) == -16)
            assert(bit.rol(0x12345678, 12) == 0x45678123)
            assert(bit.ror(0x12345678, 12) == 0x67812345)
            assert(bit.bswap(0x12345678) == 0x78563412)
            assert(bit.tobit(2^32 + 5) == 5)
            assert(bit.tobit(0xFFFFFFFF) == -1)
            assert(bit.tobit(2.5) == 2)
            assert(bit.tobit(3.5) == 4)
            assert(bit.band(3.0, 1) == 1)
            assert(bit.tohex(255) == "000000ff")
            assert(bit.tohex(-1, -4) == "FFFF")
            assert(bit.tohex(0x1234, 2) == "34")
            assert(bit.band("12", 4) == 4)
            "#,
        );
    }

    #[test]
    fn bit_rejects_a_non_number_like_luajit() {
        let err = env(LuaVm::Luajit)
            .load("return bit.band({}, 1)")
            .exec()
            .unwrap_err()
            .to_string();
        assert!(err.contains("bad argument #1"), "{err}");
    }

    #[test]
    fn a_luajit_game_has_table_unpack() {
        run(
            &env(LuaVm::Luajit),
            r#"
            local a, b, c = table.unpack({1, 2, 3})
            assert(a == 1 and b == 2 and c == 3)
            "#,
        );
    }

    #[test]
    fn a_luajit_game_has_no_unportable_globals() {
        run(
            &env(LuaVm::Luajit),
            r#"
            assert(unpack == nil, "unpack")
            assert(setfenv == nil, "setfenv")
            assert(jit == nil, "jit")
            assert(ffi == nil, "ffi")
            for name in pairs(package.loaded) do
              assert(name ~= "jit" and name ~= "ffi" and not name:find("^jit%."), "loaded " .. name)
            end
            for name in pairs(package.preload) do
              assert(name ~= "ffi" and name ~= "jit" and not name:find("^jit%."), "preload " .. name)
            end
            assert(not pcall(require, "ffi"), "require ffi")
            assert(not pcall(require, "jit"), "require jit")
            "#,
        );
    }

    /// LuaJIT 2.1 preloads modules Lua 5.5 has no counterpart for; a
    /// `luajit` game can't `require` them on either VM.
    #[test]
    fn a_luajit_game_cannot_require_luajit_only_modules() {
        run(
            &env(LuaVm::Luajit),
            r#"
            for _, name in ipairs({ "table.new", "table.clear", "string.buffer" }) do
              assert(package.loaded[name] == nil, "loaded " .. name)
              assert(package.preload[name] == nil, "preload " .. name)
              assert(not pcall(require, name), "require " .. name)
            end
            "#,
        );
    }

    #[test]
    fn a_luajit_game_can_require_bit_on_both_vms() {
        let lua = env(LuaVm::Luajit);
        let mut bundle = crate::bundle::Bundle::new();
        bundle.insert("main.lua", b"".to_vec());
        let vfs: std::rc::Rc<dyn crate::vfs::VirtualFs> =
            std::rc::Rc::new(crate::vfs::BundleBacked::new(bundle));
        crate::assets::install_require(&lua, vfs).unwrap();
        run(
            &lua,
            r#"assert(require("bit") == bit and require("bit").band(6, 3) == 2)"#,
        );
    }

    #[test]
    fn a_luajit_game_cannot_require_ffi_through_the_engine_require() {
        let lua = env(LuaVm::Luajit);
        let mut bundle = crate::bundle::Bundle::new();
        bundle.insert("main.lua", b"".to_vec());
        let vfs: std::rc::Rc<dyn crate::vfs::VirtualFs> =
            std::rc::Rc::new(crate::vfs::BundleBacked::new(bundle));
        crate::assets::install_require(&lua, vfs).unwrap();
        run(&lua, r#"assert(not pcall(require, "ffi"))"#);
    }

    #[test]
    fn a_lua55_game_sees_the_stock_globals_of_this_vm() {
        let stock = unsafe { Lua::unsafe_new() };
        let game = env(LuaVm::Lua55);
        for name in ["bit", "unpack", "setfenv", "jit", "ffi"] {
            let had = !stock.globals().get::<LuaValue>(name).unwrap().is_nil();
            let has = !game.globals().get::<LuaValue>(name).unwrap().is_nil();
            assert_eq!(has, had, "{name}");
        }
        let table_unpack = |lua: &Lua| {
            !lua.load("return table.unpack")
                .eval::<LuaValue>()
                .unwrap()
                .is_nil()
        };
        assert_eq!(table_unpack(&game), table_unpack(&stock));
        if !cfg!(luajit) {
            run(&game, "assert(bit == nil and unpack == nil)");
        }
    }
}
