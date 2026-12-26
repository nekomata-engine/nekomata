//! Stops Lua code that runs too long: a game that hangs under `nekomata
//! check`, or a data file stuck in a loop.
use mlua::prelude::*;

/// How many Lua instructions run between two calls of [`limit`]'s `passed`.
pub(crate) const LIMIT_EVERY: u32 = 10_000;

/// Makes Lua code still running once `passed` says so raise `message`.
/// From then on every instruction raises it, so a `pcall` round the stuck
/// code can't swallow it: the first instruction back outside the `pcall`
/// raises again. Code from a chunk named `nekomata/...`, the engine's own,
/// still runs, so what surrounds the stuck code can finish and report the
/// error. The hook is the global one, which coroutines get too.
///
/// The hook never returns an `Err`: mlua would raise it with a longjmp out
/// of a Rust frame, which ends the whole process in a binary built with
/// `panic = "abort"` (`lua55` on Windows MSVC, LuaJIT everywhere). It puts a
/// Lua function in its place instead, on the thread that is stuck, whose
/// `error` jumps through Lua and C frames only. A test build unwinds and
/// can't show the difference; `tests/check_report.rs` runs the binary.
///
/// It can't stop code that stays inside one call of a C function.
///
/// `lua` needs the `debug` library. LuaJIT calls no hooks from compiled
/// code, so its compiler is turned off.
pub(crate) fn limit(
    lua: &Lua,
    message: &str,
    passed: impl Fn() -> bool + 'static,
) -> LuaResult<()> {
    const RAISE_FROM_NOW: &str = "nekomata.raise_from_now";
    const SOURCE: &str = r#"
if jit then jit.off() end
local is_engine_chunk, message = ...
local sethook, getinfo, error = debug.sethook, debug.getinfo, error
local function raise()
  if not is_engine_chunk(getinfo(2, "S").source) then
    error(message, 0)
  end
end
return function() sethook(raise, "", 1) end
"#;
    let is_engine_chunk =
        lua.create_function(|_, source: LuaString| Ok(is_engine_chunk(&source.to_string_lossy())))?;
    let raise_from_now: LuaFunction = lua
        .load(SOURCE)
        .set_name("=nekomata/limit.lua")
        .call((is_engine_chunk, message))?;
    lua.set_named_registry_value(RAISE_FROM_NOW, raise_from_now)?;
    lua.set_global_hook(
        LuaHookTriggers::new().every_nth_instruction(LIMIT_EVERY),
        move |lua, _| {
            if passed() {
                // It fails only without memory, and the next call tries again.
                let _ = lua
                    .named_registry_value::<LuaFunction>(RAISE_FROM_NOW)
                    .and_then(|raise_from_now| raise_from_now.call::<()>(()));
            }
            Ok(LuaVmState::Continue)
        },
    )
}

/// Whether `source` (a chunk name) is one of the engine's own: the Lua
/// shipped in `runtime/` and the validators `wrap` builds, all named
/// `nekomata/...`.
fn is_engine_chunk(source: &str) -> bool {
    source
        .trim_start_matches(['=', '@'])
        .starts_with("nekomata/")
}
