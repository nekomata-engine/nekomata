//! Static Lua API: installs the `gfx`, `input`, `synth`, and `nekomata` tables
//! with constants. The per-frame closures (gfx.clear, input.pressed, etc.)
//! live in the game loop because they need to borrow frame-local state.

use crate::config::{DEFAULT_SPRITE_SIZE, Resolution};
use crate::input::{ACTION_NAMES, KEY_TABLE, MOUSE_LEFT, MOUSE_MIDDLE, MOUSE_RIGHT};
use crate::lua_vm::LuaVm;
use crate::modulator::ModShape;
use crate::shader::{ShaderManager, ShaderValue};
use crate::vfs::VirtualFs;
use mlua::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

/// Wraps a raw fn returning `(value, err_message)`: raises the message via
/// Lua `error()` when non-nil, else returns the value. Lets fallible APIs
/// report failures without returning a Rust `Err`, whose `lua_error` longjmp
/// crosses Rust frames and aborts on Windows MSVC (see [`wrap`]).
const FALLIBLE_HELPER_LUA: &str = r##"
return function(raw)
  return function(...)
    local v, err = raw(...)
    if err ~= nil then error(err, 0) end
    return v
  end
end
"##;

/// Builder behind [`fallible_at_caller`]: `raw` returns a [`Caught`], so
/// `err` first and then the call's values. A non-nil `err` is raised at
/// level 2; `finish` is tail-called, so level 2 is the wrapper's caller.
const FALLIBLE_AT_CALLER_LUA: &str = r##"
local error = error
local function finish(err, ...)
  if err ~= nil then error(err, 2) end
  return ...
end
return function(raw)
  return function(...)
    return finish(raw(...))
  end
end
"##;

/// Installs `_neko_fallible`. Call once before any API registration so
/// [`fallible`] can find it.
pub fn install_wrap_helper(lua: &Lua) -> LuaResult<()> {
    let fallible_fn: LuaFunction = lua
        .load(FALLIBLE_HELPER_LUA)
        .set_name("=nekomata/fallible.lua")
        .eval()?;
    lua.globals().set("_neko_fallible", fallible_fn)?;
    Ok(())
}

/// Wraps `raw` (which returns `(value, err_message)`) so failures raise a Lua
/// error instead of returning a Rust `Err`. See [`FALLIBLE_HELPER_LUA`].
pub fn fallible(lua: &Lua, raw: LuaFunction) -> LuaResult<LuaFunction> {
    let helper: LuaFunction = lua.globals().get("_neko_fallible")?;
    helper.call(raw)
}

/// Lua source of the builder for `synth`'s `__index`: reading a retired
/// waveform constant (a name in `retired`) raises at the game's line with
/// the migration `hint`; any other missing key reads as nil.
const RETIRED_WAVEFORM_INDEX_LUA: &str = r##"
local error = error
return function(retired, hint)
  return function(_, key)
    if retired[key] then
      error("synth." .. key .. " is gone: waveforms became models (ADR 0021); " .. hint, 2)
    end
    return nil
  end
end
"##;

/// Lua source of `pattern`'s `__index`: songs replaced patterns (ADR 0028),
/// so reading any `pattern` function (`pattern.compile`, `pattern.play`,
/// ...) raises at the game's line, naming `song` and `nekomata migrate`.
const RETIRED_PATTERN_INDEX_LUA: &str = r##"
local error, tostring = error, tostring
return function(_, key)
  error("pattern." .. tostring(key) .. " is gone: songs replaced patterns (ADR 0028); "
    .. "use `song` (song.compile, song.play), and run `nekomata migrate` in the "
    .. "project to turn its pattern files into song files", 2)
end
"##;

/// Lua source of `sfx`'s `__index` and `__newindex`: file sound effects
/// are sample instruments played with `synth.sfx` (ADR 0033), so reading
/// or setting any `sfx` field (`sfx.play`, `sfx.stop = f`, ...) raises at
/// the game's line, naming `synth.sfx` and `nekomata migrate`.
const RETIRED_SFX_INDEX_LUA: &str = r##"
local error, tostring = error, tostring
return function(_, key)
  error("sfx." .. tostring(key) .. " is gone: a sound effect from a file is an "
    .. "instrument with a sample part (ADR 0033), played with synth.sfx, and "
    .. "synth.stop / synth.is_playing take the id it returns; run `nekomata migrate` "
    .. "in the project to write those instruments and rewrite sfx.play calls", 2)
end
"##;

/// Wraps `raw`, whose body returns [`caught`]'s result, so its error is
/// raised from Lua at the game's calling line with the same message,
/// instead of returned to mlua as a Rust `Err` (which aborts on Windows
/// MSVC, #103). Only for a function handed straight to [`wrap`]: its
/// validator tail-calls this wrapper, so the caller is the game.
pub fn fallible_at_caller(lua: &Lua, raw: LuaFunction) -> LuaResult<LuaFunction> {
    const CACHE: &str = "nekomata.fallible_at_caller";
    let builder = match lua.named_registry_value::<Option<LuaFunction>>(CACHE)? {
        Some(f) => f,
        None => {
            let f: LuaFunction = lua
                .load(FALLIBLE_AT_CALLER_LUA)
                .set_name("=nekomata/fallible.lua")
                .eval()?;
            lua.set_named_registry_value(CACHE, &f)?;
            f
        }
    };
    builder.call(raw)
}

/// A callback body's `Result` in the shape [`fallible_at_caller`] reads:
/// `nil` then the values on success, the error's message alone on failure.
pub struct Caught<T>(LuaResult<T>);

impl<T: IntoLuaMulti> IntoLuaMulti for Caught<T> {
    fn into_lua_multi(self, lua: &Lua) -> LuaResult<LuaMultiValue> {
        match self.0 {
            Ok(v) => {
                let mut values = v.into_lua_multi(lua)?;
                values.push_front(LuaValue::Nil);
                Ok(values)
            }
            Err(e) => (e.to_string(),).into_lua_multi(lua),
        }
    }
}

/// Returns `result` from a callback as a [`Caught`], never as an `Err`.
pub fn caught<T>(result: LuaResult<T>) -> LuaResult<Caught<T>> {
    Ok(Caught(result))
}

/// Lua source of the builder for `gfx.camera`'s pairing check: both of
/// `x, y` or neither. `wrap` checks the types first and tail-calls this
/// wrapper, so level 2 is the game's calling line.
const GFX_CAMERA_PAIR_LUA: &str = r##"
local error = error
return function(raw)
  return function(x, y)
    if (x == nil) ~= (y == nil) then
      error("gfx.camera: pass both x and y, or no arguments to reset", 2)
    end
    return raw(x, y)
  end
end
"##;

/// Wraps the Rust side of `gfx.camera` (`raw(x?, y?) -> (prev_x, prev_y)`)
/// in its argument checks: two numbers or none. A non-number, or one
/// argument without the other, raises at the game's calling line, so a
/// typo never silently resets the Camera. `_draw` re-registers
/// `gfx.camera` every frame, so the builder is cached per Lua state.
pub fn gfx_camera_binding(lua: &Lua, raw: LuaFunction) -> LuaResult<LuaFunction> {
    const CACHE: &str = "nekomata.gfx_camera_pair";
    let builder = match lua.named_registry_value::<Option<LuaFunction>>(CACHE)? {
        Some(f) => f,
        None => {
            let f: LuaFunction = lua
                .load(GFX_CAMERA_PAIR_LUA)
                .set_name("=nekomata/camera.lua")
                .eval()?;
            lua.set_named_registry_value(CACHE, &f)?;
            f
        }
    };
    let paired: LuaFunction = builder.call(raw)?;
    wrap(lua, paired, "gfx.camera", GFX_CAMERA_ARGS)
}

/// `wrap` argument types for `gfx.camera(x?, y?)`.
const GFX_CAMERA_ARGS: &[&str] = &["number?", "number?"];

/// Wraps `raw` with Lua-side argument validation. `types` lists the expected
/// `type()` of each positional arg (`"number"`, `"string"`, `"boolean"`,
/// `"function"`, `"table"`, `"nil"`, or `"any"` to skip the check). A
/// trailing `?` (`"number?"`) makes that arg optional: nil or absent is
/// accepted and reaches `raw` as `None` for an `Option<T>` param.
///
/// An argument `raw` takes as a Rust integer is declared with that integer
/// type instead of `"number"` (see [`INT_TYPES`]): it must be a number
/// inside the Rust type's range, so NaN, infinities and out-of-range values
/// are rejected here rather than failing mlua's conversion inside Rust. An
/// in-range fractional value passes and mlua truncates it toward zero.
///
/// The validator lives in Lua so a failed check raises a Lua `error(...)`
/// that unwinds through Lua/C frames only. Returning `Err` from the Rust
/// callback instead would longjmp through Rust frames, which aborts on
/// Windows MSVC.
///
/// Each signature gets its own validator, generated once (see
/// [`validator_source`]) and cached per Lua state: fixed locals with the
/// expected types baked in as literals, so a call does no per-argument
/// loop, string slicing or table packing. The arguments reach `raw` as the
/// caller passed them, extra trailing ones included.
///
/// `types.len()` must equal `raw`'s tuple arity. A shorter list lets
/// nil slip past validation into mlua's converter, which then raises
/// via `lua_error` through Rust frames and aborts on Windows MSVC.
pub fn wrap(lua: &Lua, raw: LuaFunction, name: &str, types: &[&str]) -> LuaResult<LuaFunction> {
    const CACHE: &str = "nekomata.wrap_builders";
    let cache = match lua.named_registry_value::<Option<LuaTable>>(CACHE)? {
        Some(t) => t,
        None => {
            let t = lua.create_table()?;
            lua.set_named_registry_value(CACHE, &t)?;
            t
        }
    };
    let key = types.join("\0");
    let builder = match cache.raw_get::<Option<LuaFunction>>(key.as_str())? {
        Some(f) => f,
        None => {
            let f: LuaFunction = lua
                .load(validator_source(types))
                .set_name("=nekomata/wrap.lua")
                .eval()?;
            cache.raw_set(key.as_str(), &f)?;
            f
        }
    };
    builder.call((raw, name))
}

/// Lua source of the validator builder for one signature: a chunk that
/// returns `function(raw, name)`, which returns the validating wrapper.
///
/// The wrapper reads the declared arguments into locals and checks them in
/// order, with the same outcomes as the shared runtime validator it
/// replaced (the oracle in `validator_table`):
///
/// - A required argument of the wrong type, or missing, raises
///   `bad argument #i to 'name' (T expected, got G)` at level 2.
/// - An absent optional argument ends the checks. Only when a required
///   argument follows does that need the argument count, so `select("#")`
///   runs only for a nil optional argument in that position, or a nil
///   required `any` / `nil` argument. A trailing optional nil needs no
///   count: every later argument is optional too, and absent ones are nil.
fn validator_source(types: &[&str]) -> String {
    let n = types.len();
    let required_after: Vec<bool> = (0..n)
        .map(|i| types[i + 1..].iter().any(|t| !t.ends_with('?')))
        .collect();
    let locals: Vec<String> = (1..=n).map(|i| format!("a{i}")).collect();
    let mut src = String::from(
        "local type, error, select = type, error, select\n\
         return function(raw, name)\n  return function(...)\n",
    );
    if n > 0 {
        src.push_str(&format!("    local {} = ...\n", locals.join(", ")));
    }
    for (idx, t) in types.iter().enumerate() {
        let i = idx + 1;
        let a = &locals[idx];
        let (base, optional) = match t.strip_suffix('?') {
            Some(b) => (b, true),
            None => (*t, false),
        };
        let fail = |got: &str| {
            format!(
                "error({} .. name .. {} .. {got} .. \")\", 2)",
                lua_lit(&format!("bad argument #{i} to '")),
                lua_lit(&format!("' ({base} expected, got ")),
            )
        };
        let ty = format!("type({a})");
        let (wrong_type, got) = match int_range(base) {
            // `not (lo <= a < hi + 1)` also rejects NaN, whose comparisons
            // are all false. Lua compares integers and floats exactly.
            // The upper bound is the float just past `hi`: `i64::MAX`
            // has no double, so `a <= hi` would let 2^63 through on
            // LuaJIT, where the literal parses as a double. `hi as f64`
            // already rounds `i64::MAX` up to 2^63; smaller bounds are
            // exact, so the `+ 1.0` steps past them.
            Some((lo, hi)) => (
                format!(
                    "not ({ty} == \"number\" and {a} >= {lo} and {a} < {:?})",
                    hi as f64 + 1.0
                ),
                format!("({ty} == \"number\" and \"out-of-range number\" or {ty})"),
            ),
            None => (format!("{ty} ~= {}", lua_lit(base)), ty),
        };
        let absent = format!("select(\"#\", ...) < {i}");
        let line = match (optional, base) {
            (false, "any") => format!("if {a} == nil and {absent} then {} end", fail("\"nil\"")),
            (false, "nil") => format!(
                "if {a} ~= nil then {} elseif {absent} then {} end",
                fail(&got),
                fail("\"nil\""),
            ),
            (false, _) => format!("if {wrong_type} then {} end", fail(&got)),
            (true, "any") if !required_after[idx] => continue,
            (true, _) if !required_after[idx] => {
                format!("if {a} ~= nil and {wrong_type} then {} end", fail(&got))
            }
            (true, "any") => format!("if {a} == nil and {absent} then return raw(...) end"),
            (true, _) => format!(
                "if {a} == nil then if {absent} then return raw(...) end \
                 elseif {wrong_type} then {} end",
                fail(&got)
            ),
        };
        src.push_str("    ");
        src.push_str(&line);
        src.push('\n');
    }
    src.push_str("    return raw(...)\n  end\nend\n");
    src
}

/// Integer argument types `wrap` accepts, each with the inclusive range a
/// value must fall in. Named after the Rust parameter type they guard.
/// `u64` stops at the largest Lua integer, the most a Lua number can hold
/// exactly as an integer.
pub const INT_TYPES: &[(&str, i64, i64)] = &[
    ("i32", i32::MIN as i64, i32::MAX as i64),
    ("u32", 0, u32::MAX as i64),
    ("u64", 0, i64::MAX),
];

/// The inclusive range of integer argument type `base`, or `None` when it
/// isn't one of [`INT_TYPES`].
fn int_range(base: &str) -> Option<(i64, i64)> {
    INT_TYPES
        .iter()
        .find(|(name, ..)| *name == base)
        .map(|&(_, lo, hi)| (lo, hi))
}

/// `s` as a double-quoted Lua string literal.
fn lua_lit(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for b in s.bytes() {
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            0x20..=0x7e => out.push(b as char),
            _ => out.push_str(&format!("\\{b:03}")),
        }
    }
    out.push('"');
    out
}

/// `wrap` argument types for `gfx.text(text, x, y, color, alpha?)`.
/// `text` is `any`: numbers, booleans and nil print without a
/// `tostring`. `alpha` is optional, as on every plain draw call.
pub const GFX_TEXT_ARGS: &[&str] = &["any", "number", "number", "i32", "number?"];

/// `wrap` argument types for `gfx.text_ex(text, x, y, scale, rotation,
/// color, alpha, spacing)`. `text` is `any`, as for [`GFX_TEXT_ARGS`].
/// `spacing` (the **letter spacing**) is required, like every `_ex`
/// argument.
pub const GFX_TEXT_EX_ARGS: &[&str] = &[
    "any", "number", "number", "number", "number", "i32", "number", "number",
];

/// The string `gfx.text` / `gfx.text_ex` draw and `neko.measure_text`
/// measures for a `text` argument of any type: Lua's `tostring` result, or
/// empty when that fails (a `__tostring` that errors). What can't be drawn
/// becomes replacement characters.
pub fn text_arg(value: &LuaValue) -> String {
    crate::font::drawable(match value {
        // Lossy, so a non-UTF-8 string still draws instead of erroring.
        LuaValue::String(s) => s.to_string_lossy(),
        other => other.to_string().unwrap_or_default(),
    })
}

/// Installs the Lua-facing globals: `gfx`, `input`, `synth`, `nekomata`. Each is a
/// table with any constants it owns. Per-frame function members (e.g.
/// gfx.clear) are registered inside `lua.scope` blocks in the main
/// loop so their closures can borrow the current frame's draw handle, audio
/// device, etc.
/// Build target the running binary was compiled for, exposed as
/// `neko.PLATFORM`. Returned values mirror the export targets in
/// `nekomata export`: web (emscripten), android, macos, linux, windows.
/// Anything else (BSDs, exotic Unixes) reports as "unknown" rather than
/// silently masquerading as Linux.
pub fn current_platform() -> &'static str {
    if cfg!(web) {
        "web"
    } else if cfg!(android) {
        "android"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "unknown"
    }
}

/// Replaces Lua's `print` with one that formats its arguments the way the
/// stock one does (each through `tostring`, joined by tabs) and hands the
/// line to `sink`. Android's stdout goes nowhere, so there the sink is
/// logcat.
#[cfg(any(android, test))]
pub fn install_print(lua: &Lua, sink: impl Fn(&str) + 'static) -> LuaResult<()> {
    let print = lua.create_function(move |_, args: LuaMultiValue| {
        let mut line = String::new();
        for (i, value) in args.iter().enumerate() {
            if i > 0 {
                line.push('\t');
            }
            line.push_str(&value.to_string()?);
        }
        sink(&line);
        Ok(())
    })?;
    lua.globals().set("print", print)
}

/// Every `synth.<NAME>` constant, as (name, value): the one list both the
/// `synth` table and the tools window's restricted loader read, so an
/// instrument file can use any constant a game can.
///
/// - Envelope shapes (AHD, ADSR, DRUM): `ModShape::from_i32`. AHD/DRUM
///   self-terminate; ADSR sustains until `synth.stop(id)`.
/// - Modulator destinations (LEVEL, PITCH, ...): `ModDest::from_lua_value`.
/// - LFO shapes (LFO_SINE, ...) and the beat divisions a synced LFO cycles
///   in (SYNC_1_4, ...): `LfoShape::from_lua_value`, `lfo_sync_beats`.
/// - Plaits models (VA, ...): `plaits::Model::from_i32`.
/// - Filter types (LOWPASS, ...): `plaits::FilterType::from_i32`.
/// - A sample part's play modes (FORWARD, ...): `sample::PlayMode::from_lua_value`.
pub(crate) fn synth_constants() -> impl Iterator<Item = (&'static str, i32)> {
    use crate::modulator::{LFO_SYNC_CONSTS, LfoShape, ModDest};
    use crate::plaits::{FilterType, Model};
    let shapes = ModShape::LUA_CONSTS.iter().map(|(n, v, _)| (*n, *v));
    let dests = ModDest::LUA_CONSTS.iter().map(|(n, v, _)| (*n, *v));
    let lfos = LfoShape::LUA_CONSTS.iter().map(|(n, v, _)| (*n, *v));
    let syncs = LFO_SYNC_CONSTS.iter().map(|(n, v, _)| (*n, *v));
    let plays = crate::sample::PlayMode::LUA_CONSTS
        .iter()
        .map(|(n, v, _)| (*n, *v));
    shapes
        .chain(dests)
        .chain(lfos)
        .chain(syncs)
        .chain(Model::LUA_CONSTS.iter().copied())
        .chain(FilterType::LUA_CONSTS.iter().copied())
        .chain(plays)
}

/// [`setup_api`] for a test of the engine API itself: a `lua55` game,
/// outside dev mode.
#[cfg(test)]
pub(crate) fn setup_api_lua55(lua: &Lua) {
    setup_api(lua, false, LuaVm::Lua55).unwrap();
}

/// Installs the static engine API tables for a game that declares the
/// Lua VM `vm`, and shapes the standard library to match it
/// ([`crate::portable_stdlib`]). Runs before any game code.
pub fn setup_api(lua: &Lua, dev: bool, vm: LuaVm) -> LuaResult<()> {
    install_wrap_helper(lua)?;
    crate::portable_stdlib::install(lua, vm)?;
    #[cfg(android)]
    install_print(lua, |line| {
        crate::android::log(crate::android::LogPriority::Info, line)
    })?;

    let gfx = lua.create_table()?;
    // Color slots are **1-based** to match `gfx.spr` and Lua array
    // conventions: slot 1 is the first color, slot 16 is the last.
    // Slot `0` is `COLOR_TRUE_WHITE`: pure (255,255,255) regardless of
    // the active palette. It's the identity tint for
    // `gfx.spr_ex` / `gfx.sspr_ex` because Pico-8's `COLOR_WHITE`
    // (255,241,232) shifts sprite colors slightly.
    gfx.set("COLOR_TRUE_WHITE", 0)?;
    // `COLOR_NAMES[i]` names slot `i + 1`.
    for (slot, name) in (1i32..).zip(crate::palette::COLOR_NAMES) {
        gfx.set(name, slot)?;
    }
    lua.globals().set("gfx", gfx)?;

    let input = lua.create_table()?;
    // `ACTION_NAMES[i]` names action id `i + 1`.
    for (id, name) in (1u32..).zip(ACTION_NAMES) {
        input.set(name, id)?;
    }
    input.set("MOUSE_LEFT", MOUSE_LEFT)?;
    input.set("MOUSE_RIGHT", MOUSE_RIGHT)?;
    input.set("MOUSE_MIDDLE", MOUSE_MIDDLE)?;
    input.set("MAX_TOUCHES", crate::touch::MAX_TOUCHES)?;
    // Direct keyboard constants (escape hatch — bypasses keymap and
    // gamepad). See `KEY_TABLE` in `crate::input` for the full list and
    // the rationale for only exposing common keys.
    for (name, key) in KEY_TABLE {
        input.set(*name, *key as i32 as u32)?;
    }
    input.set(
        "SOURCE_KEYBOARD",
        crate::input::InputSource::Keyboard.as_str(),
    )?;
    input.set(
        "SOURCE_GAMEPAD",
        crate::input::InputSource::Gamepad.as_str(),
    )?;
    lua.globals().set("input", input)?;

    // File sound effects are sample instruments (ADR 0033): reading or
    // setting any `sfx` field raises at the game's line, saying how to
    // move on.
    let retired_sfx: LuaFunction = lua
        .load(RETIRED_SFX_INDEX_LUA)
        .set_name("=nekomata/sfx.lua")
        .eval()?;
    let sfx = lua.create_table()?;
    let retired = lua.create_table()?;
    retired.set("__index", &retired_sfx)?;
    retired.set("__newindex", retired_sfx)?;
    sfx.set_metatable(Some(retired))?;
    lua.globals().set("sfx", sfx)?;

    let music = lua.create_table()?;
    lua.globals().set("music", music)?;

    // Synthesized sound namespace: its constants, from the one list the
    // tools window's restricted loader also reads. Play/stop closures are
    // registered in the session.
    let synth = lua.create_table()?;
    for (name, value) in synth_constants() {
        synth.set(name, value)?;
    }
    let (forever, ms) = crate::modulator::FOREVER;
    synth.set(forever, f64::from(ms))?;
    // A waveform constant from before instruments (ADR 0021) is an error
    // that says how to migrate, rather than a nil that plays nothing.
    // The metamethod is Lua code so the error is raised by Lua's `error`,
    // never a Rust `Err` out of a raw callback (#103).
    let names = lua.create_table()?;
    for (name, _) in crate::audio_engine::RETIRED_WAVEFORMS {
        names.set(name, true)?;
    }
    let builder: LuaFunction = lua
        .load(RETIRED_WAVEFORM_INDEX_LUA)
        .set_name("=nekomata/synth.lua")
        .eval()?;
    let index: LuaFunction = builder.call((names, crate::audio_engine::MIGRATE_HINT))?;
    let retired = lua.create_table()?;
    retired.set("__index", index)?;
    synth.set_metatable(Some(retired))?;
    lua.globals().set("synth", synth)?;

    // Songs replaced patterns (ADR 0028): reading any `pattern` function
    // raises at the game's line, saying how to move on.
    let retired_pattern: LuaFunction = lua
        .load(RETIRED_PATTERN_INDEX_LUA)
        .set_name("=nekomata/pattern.lua")
        .eval()?;
    let pattern = lua.create_table()?;
    let retired = lua.create_table()?;
    retired.set("__index", retired_pattern)?;
    pattern.set_metatable(Some(retired))?;
    lua.globals().set("pattern", pattern)?;
    lua.globals().set("song", lua.create_table()?)?;

    // `gfx` / `input` are top-level globals (see above). The `nekomata` table is
    // reserved for engine-level info: runtime constants, current frame stats,
    // etc. Not a namespace for the per-domain APIs.
    let neko = lua.create_table()?;
    // GAME_W / GAME_H are seeded with the engine defaults at API
    // setup so tests / tools that don't drive a session see sane
    // values. The session re-writes them with the resolved
    // `_config().game_width / game_height` once read, before
    // `_init` runs.
    neko.set("GAME_W", Resolution::DEFAULT.w)?;
    neko.set("GAME_H", Resolution::DEFAULT.h)?;
    neko.set("SPRITE_SIZE", DEFAULT_SPRITE_SIZE)?;
    // Build target the binary was compiled for: "web", "macos",
    // "linux", "windows", or "unknown". Lets games gate code paths
    // by platform without parsing UA strings or shelling out (e.g.
    // skip mouse-only UI on web, hide CLI hints on desktop).
    neko.set("PLATFORM", current_platform())?;
    // True when running under `nekomata dev`. False for `nekomata run` and
    // fused/compiled binaries. Lets games gate debug overlays, dev menus,
    // verbose logging, etc.
    neko.set("IS_DEV", dev)?;
    // The inverse of IS_DEV. Reads nicer than `not neko.IS_DEV` when
    // gating release-only code.
    neko.set("IS_RELEASE", !dev)?;
    // The version of the engine running the game, not of the one the
    // project was made with. Text to show or log.
    neko.set("VERSION", env!("CARGO_PKG_VERSION"))?;
    // Wall-clock seconds since the session started. The session updates
    // this once per frame before _update; tests and tools that don't
    // drive a frame loop see the seed value below. Doesn't reset on F5.
    neko.set("elapsed", 0.0_f64)?;
    // `neko.measure_text` is registered later, once the bundled font
    // is loaded, so the closure can capture it. Stubbed here so tests
    // and tools that don't drive a session can still reference the
    // field without erroring.
    neko.set(
        "measure_text",
        lua.create_function(|_, _a: (LuaString, Option<f32>, Option<f32>)| Ok((0i32, 0i32)))?,
    )?;
    // `neko.dump` lives in runtime/nekomata.lua so the pretty-printer is
    // pure Lua and easy to fork or override at the script level. The
    // file returns the dump function so we can attach it without
    // round-tripping through a global.
    let dump_fn: LuaFunction = lua
        .load(include_str!("../runtime/nekomata.lua"))
        .set_name("nekomata/nekomata.lua")
        .eval()?;
    neko.set("dump", dump_fn)?;
    lua.globals().set("neko", neko)?;

    // Pure-Lua stdlib (`util.clamp`, `util.rect_overlap`, etc.). Loaded
    // here so it's available to user `_init` / `_update` / `_draw` and
    // also to tests and tools that only call `setup_api`. Source lives
    // in `runtime/util.lua` for forkability — anyone modifying Nekomata
    // can edit it without touching Rust.
    let util_src = include_str!("../runtime/util.lua");
    let util_table: LuaTable = lua.load(util_src).set_name("nekomata/util.lua").eval()?;
    lua.globals().set("util", util_table)?;

    // Animation playback (ADR 0015): the pure core, bound from Rust.
    // The animation player is runtime Lua on top of it.
    let anim = anim_lua::anim_table(lua)?;
    lua.load(include_str!("../runtime/anim.lua"))
        .set_name("nekomata/anim.lua")
        .call::<()>(anim.clone())?;
    lua.globals().set("anim", anim)?;

    Ok(())
}

/// Installs `neko.read_json(path)`, `neko.read_text(path)`, and
/// `neko.to_json(t)`. The two readers resolve paths forward-slash
/// relative to the project's `data/` dir; `safe_rel_path` (in vfs.rs)
/// rejects backslashes, absolute paths, and `..` segments so users
/// can't escape `data/` by accident. Each call reads fresh from the
/// vfs (no caching) so live reload via the data-mtime watcher Just
/// Works on top-level reads. `to_json` is a pure encoder, sharing the
/// validator with `neko.save` so the same shape rules apply.
///
/// Call between `install_require` and `load_script` so top-level
/// `neko.read_json` calls in `main.lua` resolve.
pub fn register_data_api(lua: &Lua, vfs: Rc<dyn VirtualFs>) -> LuaResult<()> {
    let neko: LuaTable = lua.globals().get("neko")?;

    // These return `(value, err_message)` and go through `fallible` so a
    // missing/invalid file raises via Lua `error()`, not a Rust `Err` (which
    // aborts on Windows MSVC, see `wrap`). `to_string_lossy` for the same
    // reason: a non-UTF-8 path arg must not error at the FFI boundary.
    let vfs_for_json = vfs.clone();
    let read_json = lua.create_function(
        move |lua, path: LuaString| -> LuaResult<(LuaValue, Option<String>)> {
            let path = path.to_string_lossy();
            let key = format!("data/{path}");
            let Some(bytes) = vfs_for_json.read_file(&key) else {
                return Ok((LuaValue::Nil, Some(format!(
                    "neko.read_json: data/{path} not found (use forward slashes; no \\, no .., no leading /)"
                ))));
            };
            let s = match std::str::from_utf8(&bytes) {
                Ok(s) => s,
                Err(e) => {
                    return Ok((
                        LuaValue::Nil,
                        Some(format!("neko.read_json: data/{path} is not UTF-8: {e}")),
                    ));
                }
            };
            match crate::save::json_to_lua(lua, s) {
                Ok(v) => Ok((v, None)),
                Err(e) => Ok((
                    LuaValue::Nil,
                    Some(format!("neko.read_json: data/{path}: {e}")),
                )),
            }
        },
    )?;
    let read_json = fallible(lua, read_json)?;
    neko.set(
        "read_json",
        wrap(lua, read_json, "neko.read_json", &["string"])?,
    )?;

    let vfs_for_text = vfs;
    let read_text = lua.create_function(
        move |lua, path: LuaString| -> LuaResult<(LuaValue, Option<String>)> {
            let path = path.to_string_lossy();
            let key = format!("data/{path}");
            let Some(bytes) = vfs_for_text.read_file(&key) else {
                return Ok((LuaValue::Nil, Some(format!(
                    "neko.read_text: data/{path} not found (use forward slashes; no \\, no .., no leading /)"
                ))));
            };
            match std::str::from_utf8(&bytes) {
                Ok(s) => Ok((LuaValue::String(lua.create_string(s)?), None)),
                Err(e) => Ok((
                    LuaValue::Nil,
                    Some(format!("neko.read_text: data/{path} is not UTF-8: {e}")),
                )),
            }
        },
    )?;
    let read_text = fallible(lua, read_text)?;
    neko.set(
        "read_text",
        wrap(lua, read_text, "neko.read_text", &["string"])?,
    )?;

    let to_json =
        lua.create_function(|lua, value: LuaValue| caught(crate::save::lua_to_json(lua, value)))?;
    let to_json = fallible_at_caller(lua, to_json)?;
    neko.set("to_json", wrap(lua, to_json, "neko.to_json", &["table"])?)?;

    Ok(())
}

/// Installs the `gfx.shader_set` / `gfx.shader_uniform` Lua bindings
/// against a shared `ShaderManager`. Calls only enqueue requests; the
/// session drains them once per frame where `&mut RaylibHandle` is in
/// scope. Registered once at session startup so the bindings work
/// from `_init`, `_update`, and `_draw`.
pub fn register_shader_api(lua: &Lua, mgr: &Rc<RefCell<ShaderManager>>) -> LuaResult<()> {
    let gfx: LuaTable = lua.globals().get("gfx")?;

    let m = Rc::clone(mgr);
    let shader_set = lua.create_function(move |_, name: Option<LuaString>| {
        // Lossy conversion so a non-UTF-8 name doesn't error at the FFI
        // boundary (Windows MSVC longjmp hazard); an unknown shader name
        // is already a silent no-op downstream.
        let name = name.map(|s| s.to_string_lossy());
        m.borrow_mut().request_set(name);
        Ok(())
    })?;
    // `name` is optional (nil clears the active shader), so the wrapper
    // accepts "any" and lets mlua's Option<String> conversion sort it.
    gfx.set(
        "shader_set",
        wrap(lua, shader_set, "gfx.shader_set", &["any"])?,
    )?;

    let m = Rc::clone(mgr);
    let shader_uniform = lua.create_function(move |_, (name, value): (LuaString, LuaValue)| {
        let name = name.to_string_lossy();
        caught(
            parse_uniform(&value)
                .map_err(mlua::Error::external)
                .map(|v| {
                    m.borrow_mut().queue_uniform(name, v);
                }),
        )
    })?;
    let shader_uniform = fallible_at_caller(lua, shader_uniform)?;
    gfx.set(
        "shader_uniform",
        wrap(
            lua,
            shader_uniform,
            "gfx.shader_uniform",
            &["string", "any"],
        )?,
    )?;

    Ok(())
}

fn parse_uniform(value: &LuaValue) -> Result<ShaderValue, String> {
    if let Some(n) = value.as_f64() {
        return Ok(ShaderValue::Float(n as f32));
    }
    if let Some(n) = value.as_integer() {
        return Ok(ShaderValue::Float(n as f32));
    }
    if let LuaValue::Table(t) = value {
        let len = t.raw_len();
        return match len {
            2 => Ok(ShaderValue::Vec2([read_idx(t, 1)?, read_idx(t, 2)?])),
            3 => Ok(ShaderValue::Vec3([
                read_idx(t, 1)?,
                read_idx(t, 2)?,
                read_idx(t, 3)?,
            ])),
            4 => Ok(ShaderValue::Vec4([
                read_idx(t, 1)?,
                read_idx(t, 2)?,
                read_idx(t, 3)?,
                read_idx(t, 4)?,
            ])),
            n => Err(format!(
                "shader_uniform: table must have 2, 3, or 4 numbers, got {n}"
            )),
        };
    }
    Err("shader_uniform: value must be a number or 2/3/4-length table".to_string())
}

fn read_idx(t: &LuaTable, idx: usize) -> Result<f32, String> {
    let v: f64 = t
        .raw_get(idx)
        .map_err(|e| format!("shader_uniform: reading index {idx}: {e}"))?;
    Ok(v as f32)
}

/// Records a Lua error: stores the message so it can be displayed on-screen,
/// and prints to stderr only when the message changed from what `state` was
/// already holding. Wraps every call into user Lua so a typo / nil-call /
/// runtime error doesn't tear down the process. Per-frame callbacks
/// (`_update`, `_draw`) hit this every frame while a bug stands; the
/// dedupe keeps the terminal usable until the user fixes the script.
pub fn record_err(state: &mut Option<String>, label: &str, result: LuaResult<()>) {
    if let Err(e) = result {
        let msg = format!("{}: {}", label, e);
        if state.as_deref() != Some(msg.as_str()) {
            crate::msg::err!("{}", msg);
            *state = Some(msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::is_valid_action;
    use crate::palette::color;

    /// Installs `print` with a sink that keeps each line.
    fn capture_print(lua: &Lua) -> std::rc::Rc<std::cell::RefCell<Vec<String>>> {
        let lines = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let sink = lines.clone();
        install_print(lua, move |line| sink.borrow_mut().push(line.to_owned())).unwrap();
        lines
    }

    #[test]
    fn the_build_flavor_picks_the_lua_vm() {
        let lua = Lua::new();
        let version: String = lua.globals().get("_VERSION").unwrap();
        let expected = if cfg!(luajit) { "Lua 5.1" } else { "Lua 5.5" };
        assert_eq!(version, expected);
        let has_jit = !lua.globals().get::<LuaValue>("jit").unwrap().is_nil();
        assert_eq!(has_jit, cfg!(luajit));
    }

    #[test]
    fn print_hands_each_call_to_the_sink_as_one_line_like_lua() {
        let lua = Lua::new();
        let lines = capture_print(&lua);
        lua.load(
            r#"
            print("score", 42, 1.5, nil, true)
            print(setmetatable({}, { __tostring = function() return "Player" end }))
            print()
            "#,
        )
        .exec()
        .unwrap();
        assert_eq!(*lines.borrow(), ["score\t42\t1.5\tnil\ttrue", "Player", ""]);
    }

    #[test]
    fn print_raises_when_tostring_does_not_return_a_string() {
        let lua = Lua::new();
        let _lines = capture_print(&lua);
        let err = lua
            .load(r#"print(setmetatable({}, { __tostring = function() return {} end }))"#)
            .exec()
            .unwrap_err();
        assert!(err.to_string().contains("__tostring"), "{err}");
    }

    #[test]
    fn setup_installs_expected_globals() {
        let lua = Lua::new();
        setup_api_lua55(&lua);

        let gfx: LuaTable = lua.globals().get("gfx").unwrap();
        let input: LuaTable = lua.globals().get("input").unwrap();
        let music: LuaTable = lua.globals().get("music").unwrap();
        let synth: LuaTable = lua.globals().get("synth").unwrap();
        let neko: LuaTable = lua.globals().get("neko").unwrap();

        assert_eq!(gfx.get::<i32>("COLOR_TRUE_WHITE").unwrap(), 0);
        assert_eq!(gfx.get::<i32>("COLOR_BLACK").unwrap(), 1);
        assert_eq!(gfx.get::<i32>("COLOR_WHITE").unwrap(), 8);
        assert_eq!(gfx.get::<i32>("COLOR_RED").unwrap(), 9);
        assert_eq!(gfx.get::<i32>("COLOR_PEACH").unwrap(), 16);

        // Input constants just need to be present; values are action IDs.
        assert!(input.get::<u32>("LEFT").is_ok());
        assert!(input.get::<u32>("BTN1").is_ok());
        assert!(input.get::<u32>("BTN2").is_ok());
        assert!(input.get::<u32>("BTN3").is_ok());
        assert!(input.get::<u32>("MOUSE_LEFT").is_ok());
        assert!(input.get::<u32>("MOUSE_RIGHT").is_ok());
        assert!(input.get::<u32>("MOUSE_MIDDLE").is_ok());

        // synth exposes its constants at static-setup time, but its
        // play/stop closures live in the session loop (per-frame scope), as do
        // music's, so those are nil here.
        assert_eq!(synth.get::<i32>("VA").unwrap(), 0);
        assert_eq!(synth.get::<i32>("ADSR").unwrap(), 1);
        assert!(synth.get::<LuaValue>("play").unwrap().is_nil());
        assert!(music.get::<LuaValue>("play").unwrap().is_nil());
        assert!(music.get::<LuaValue>("loop").unwrap().is_nil());
        assert!(music.get::<LuaValue>("stop").unwrap().is_nil());

        assert_eq!(neko.get::<f32>("GAME_W").unwrap(), Resolution::DEFAULT.w);
        assert_eq!(neko.get::<f32>("GAME_H").unwrap(), Resolution::DEFAULT.h);
        assert_eq!(neko.get::<i32>("SPRITE_SIZE").unwrap(), DEFAULT_SPRITE_SIZE);
        assert_eq!(neko.get::<f64>("elapsed").unwrap(), 0.0);
    }

    /// Top-level `neko.read_json` must resolve when the chunk runs, so
    /// every headless caller has to register the data API before
    /// `load_script`. Pre-1.0 regressions in either path break tools
    /// silently.
    #[test]
    fn register_data_api_supports_top_level_read_json() {
        use crate::assets::load_script;
        use crate::vfs::FsBacked;
        use std::fs;

        let lua = Lua::new();
        setup_api_lua55(&lua);

        let dir = tempfile::TempDir::new().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("data")).unwrap();
        fs::write(root.join("data").join("test.json"), r#"{"word":"bird"}"#).unwrap();
        let script = root.join("main.lua");
        fs::write(
            &script,
            "data = neko.read_json(\"test.json\")\nfunction _config() return { game_id = \"t.t.t\" } end\n",
        )
        .unwrap();

        let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&script));
        register_data_api(&lua, vfs.clone()).unwrap();
        load_script(&lua, vfs.as_ref()).unwrap();

        let data: LuaTable = lua.globals().get("data").unwrap();
        assert_eq!(data.get::<String>("word").unwrap(), "bird");
    }

    /// A missing file must raise a plain Lua error the game can `pcall`
    /// and inspect as a string. Before the fallible helper, the failure
    /// was a Rust `Err` re-raised through Rust frames, which aborts on
    /// Windows MSVC and reaches Lua as an opaque userdata.
    #[test]
    fn reading_a_missing_data_file_raises_a_catchable_lua_error() {
        use crate::vfs::FsBacked;
        use std::fs;

        let lua = Lua::new();
        setup_api_lua55(&lua);

        let dir = tempfile::TempDir::new().unwrap();
        let script = dir.path().join("main.lua");
        fs::write(&script, "").unwrap();
        let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&script));
        register_data_api(&lua, vfs).unwrap();

        for api in ["read_json", "read_text"] {
            let (ok, kind, msg): (bool, String, String) = lua
                .load(format!(
                    "local ok, err = pcall(neko.{api}, \"missing.json\")\n\
                     return ok, type(err), tostring(err)"
                ))
                .eval()
                .unwrap();
            assert!(!ok, "{api} on a missing file must fail");
            assert_eq!(kind, "string", "{api} must raise a plain string error");
            assert!(
                msg.starts_with(&format!("neko.{api}: data/missing.json not found")),
                "{api}: {msg}"
            );
        }
    }

    #[test]
    fn wrap_rejects_bad_arg_with_lua_error_not_panic() {
        // GH Issue #103: callbacks must reject bad input via Lua-side
        // `error(...)` so the longjmp stays inside Lua/C frames. Returning
        // `Err` from a typed Rust callback would re-raise via `lua_error`
        // through Rust frames, which trips Windows MSVC's GS stack-cookie
        // check and aborts the process.
        //
        // This test exercises the wrap machinery on every platform; on
        // Mac/Linux longjmp-through-Rust happens to work, so this would
        // have passed pre-fix too — it locks the wrap contract in place.
        let lua = Lua::new();
        install_wrap_helper(&lua).unwrap();

        let raw = lua
            .create_function(|_, c: i32| Ok(c * 2))
            .expect("raw callback");
        let wrapped = wrap(&lua, raw, "test.double", &["number"]).expect("wrap");
        lua.globals().set("doublez", wrapped).unwrap();

        // Happy path: a number passes the validator and reaches the raw fn.
        let v: i32 = lua.load("return doublez(7)").eval().unwrap();
        assert_eq!(v, 14);

        // Sad path: nil is caught by the Lua wrapper before mlua's i32
        // conversion even runs. The error must propagate cleanly as Err,
        // not crash the process.
        let err = lua
            .load("doublez(nil)")
            .exec()
            .expect_err("nil arg must be rejected");
        let s = err.to_string();
        assert!(
            s.contains("test.double") && s.contains("number expected"),
            "expected friendly arg error, got: {s}"
        );

        // Sad path 2: wrong type (string) is also caught.
        let err = lua
            .load("doublez('hi')")
            .exec()
            .expect_err("string arg must be rejected");
        assert!(err.to_string().contains("test.double"));
    }

    /// A short-arg call must be rejected by wrap with a message naming
    /// the missing index. If wrap lets it through, mlua's converter
    /// raises Err mid-Rust and longjmps through Rust frames, which
    /// process-aborts on Windows MSVC.
    #[test]
    fn wrap_rejects_short_arg_call_at_missing_index() {
        let lua = Lua::new();
        install_wrap_helper(&lua).unwrap();

        let raw = lua
            .create_function(|_, _a: (LuaString, f32, f32, f32, f32, i32, f32)| Ok(()))
            .unwrap();
        let wrapped = wrap(
            &lua,
            raw,
            "test.text_ex",
            &[
                "string", "number", "number", "number", "number", "number", "number",
            ],
        )
        .unwrap();
        lua.globals().set("text_ex", wrapped).unwrap();

        lua.load("text_ex('hi', 0, 0, 1, 0, 1, 1)").exec().unwrap();

        let err = lua
            .load("text_ex('hi', 0, 0, 1, 0, 1)")
            .exec()
            .expect_err("short-arg call must be rejected by wrap");
        let s = err.to_string();
        assert!(
            s.contains("test.text_ex")
                && s.contains("argument #7")
                && s.contains("number expected"),
            "expected wrap-style short-arg rejection, got: {s}"
        );
    }

    /// `gfx.text_ex` requires a trailing **letter spacing**, so a call
    /// written for the old 7-argument form fails loudly at arg 8
    /// instead of drawing with a guessed spacing.
    #[test]
    fn gfx_text_ex_requires_spacing_as_arg_8() {
        let lua = Lua::new();
        install_wrap_helper(&lua).unwrap();
        let raw = lua
            .create_function(|_, _a: (LuaValue, f32, f32, f32, f32, i32, f32, f32)| Ok(()))
            .unwrap();
        let wrapped = wrap(&lua, raw, "gfx.text_ex", GFX_TEXT_EX_ARGS).unwrap();
        lua.globals().set("text_ex", wrapped).unwrap();

        lua.load("text_ex('hi', 0, 0, 1, 0, 1, 1, -1)")
            .exec()
            .unwrap();
        let s = lua
            .load("text_ex('hi', 0, 0, 1, 0, 1, 1)")
            .exec()
            .expect_err("a 7-argument text_ex call must be rejected")
            .to_string();
        assert!(
            s.contains("gfx.text_ex") && s.contains("argument #8") && s.contains("number expected"),
            "expected an arg 8 rejection, got: {s}"
        );
    }

    /// Plain draw calls take an optional trailing alpha (`"number?"`).
    /// Omitted or nil reaches the raw fn as `None`; a number arrives as
    /// `Some`; a wrong type is still rejected Lua-side by the wrapper.
    #[test]
    fn wrap_accepts_optional_trailing_alpha() {
        let lua = Lua::new();
        install_wrap_helper(&lua).unwrap();

        let raw = lua
            .create_function(|_, (_x, _c, a): (f32, i32, Option<f32>)| Ok(a.unwrap_or(-1.0)))
            .unwrap();
        let wrapped = wrap(&lua, raw, "test.px", &["number", "number", "number?"]).unwrap();
        lua.globals().set("px", wrapped).unwrap();

        let omitted: f32 = lua.load("return px(1, 2)").eval().unwrap();
        assert_eq!(omitted, -1.0);
        let nil: f32 = lua.load("return px(1, 2, nil)").eval().unwrap();
        assert_eq!(nil, -1.0);
        let half: f32 = lua.load("return px(1, 2, 0.5)").eval().unwrap();
        assert_eq!(half, 0.5);

        let err = lua
            .load("px(1, 2, 'opaque')")
            .exec()
            .expect_err("a non-number alpha must be rejected");
        let s = err.to_string();
        assert!(
            s.contains("test.px") && s.contains("argument #3") && s.contains("number expected"),
            "expected wrap-style rejection of a bad alpha, got: {s}"
        );

        // Required args stay required.
        let err = lua.load("px(1)").exec().expect_err("short call rejected");
        assert!(err.to_string().contains("argument #2"));
    }

    #[test]
    fn lua_string_param_accepts_non_utf8_without_error() {
        // Regression: `string.char(127+)` passed to a Rust callback used
        // to fail mlua's `FromLua for String` conversion (invalid UTF-8),
        // and that Err propagated back through the C trampoline via
        // longjmp. On Windows MSVC the longjmp can't cross Rust frames
        // and the process aborts with "panic in a function that cannot
        // unwind". Accepting `LuaString` + `to_string_lossy` keeps the
        // conversion infallible, so the call returns Ok with U+FFFD
        // replacement chars instead.
        let lua = Lua::new();
        lua.globals()
            .set(
                "echo_len",
                lua.create_function(|_, s: LuaString| {
                    let s = s.to_string_lossy();
                    Ok(s.chars().count())
                })
                .unwrap(),
            )
            .unwrap();
        for code_point in [127u32, 128, 200, 255] {
            let code = format!("return echo_len(string.char({code_point}))");
            let len: usize = lua
                .load(&code)
                .eval()
                .unwrap_or_else(|e| panic!("string.char({code_point}) failed: {e}"));
            assert_eq!(
                len, 1,
                "every byte should produce exactly one char (replacement char counts as one)"
            );
        }
    }

    /// `gfx.text` / `gfx.text_ex` print any value, so debug output needs
    /// no `tostring`. Drives the real argument validation and text
    /// conversion; only the draw call is stubbed (it needs a window).
    #[test]
    fn gfx_text_accepts_numbers_booleans_and_nil() {
        let lua = Lua::new();
        setup_api_lua55(&lua);
        let drawn = Rc::new(RefCell::new(Vec::<String>::new()));

        let gfx: LuaTable = lua.globals().get("gfx").unwrap();
        let sink = drawn.clone();
        let text = lua
            .create_function(
                move |_, (s, _x, _y, _c, _a): (LuaValue, f32, f32, i32, Option<f32>)| {
                    sink.borrow_mut().push(text_arg(&s));
                    Ok(())
                },
            )
            .unwrap();
        gfx.set("text", wrap(&lua, text, "gfx.text", GFX_TEXT_ARGS).unwrap())
            .unwrap();
        let sink = drawn.clone();
        let text_ex = lua
            .create_function(
                move |_, (s, ..): (LuaValue, f32, f32, f32, f32, i32, f32, f32)| {
                    sink.borrow_mut().push(text_arg(&s));
                    Ok(())
                },
            )
            .unwrap();
        gfx.set(
            "text_ex",
            wrap(&lua, text_ex, "gfx.text_ex", GFX_TEXT_EX_ARGS).unwrap(),
        )
        .unwrap();

        lua.load(
            r#"
            gfx.text(10, 4, 4, gfx.COLOR_WHITE)
            gfx.text(false, 4, 4, gfx.COLOR_WHITE)
            gfx.text(nil, 4, 4, gfx.COLOR_WHITE)
            gfx.text("hi", 4, 4, gfx.COLOR_WHITE)
            gfx.text("faded", 4, 4, gfx.COLOR_WHITE, 0.5)
            gfx.text_ex(1.5, 0, 0, 2, 0, gfx.COLOR_WHITE, 1.0, 0)
            gfx.text_ex(true, 0, 0, 2, 0, gfx.COLOR_WHITE, 1.0, 0)
            gfx.text_ex(nil, 0, 0, 2, 0, gfx.COLOR_WHITE, 1.0, 0)
            "#,
        )
        .exec()
        .unwrap();

        assert_eq!(
            *drawn.borrow(),
            ["10", "false", "nil", "hi", "faded", "1.5", "true", "nil"]
        );
    }

    /// raylib's strings end at a zero byte, and sola-raylib panics on one.
    #[test]
    fn text_with_a_zero_byte_or_no_utf8_draws_a_replacement_character() {
        let lua = Lua::new();
        for text in [r#""hi\0bye""#, r#""hi\xffbye""#] {
            let value: LuaValue = lua.load(text).eval().unwrap();
            assert_eq!(text_arg(&value), "hi\u{fffd}bye", "{text}");
        }
        let named = r#"setmetatable({}, { __tostring = function() return "a\0b" end })"#;
        assert_eq!(text_arg(&lua.load(named).eval().unwrap()), "a\u{fffd}b");
    }

    #[test]
    fn wrap_with_any_skips_validation() {
        // The "any" placeholder lets a callback opt out of Lua-side type
        // checking for an arg whose conversion is best handled by mlua
        // (e.g. Option<String>, LuaValue serialization).
        let lua = Lua::new();
        install_wrap_helper(&lua).unwrap();

        let raw = lua
            .create_function(|_, _v: LuaValue| Ok(true))
            .expect("raw callback");
        let wrapped = wrap(&lua, raw, "test.any", &["any"]).expect("wrap");
        lua.globals().set("any_ok", wrapped).unwrap();

        let result: bool = lua.load("return any_ok(nil)").eval().unwrap();
        assert!(result);
        let result: bool = lua.load("return any_ok({1, 2, 3})").eval().unwrap();
        assert!(result);
    }

    #[test]
    fn is_dev_reflects_setup_arg() {
        let lua = Lua::new();
        setup_api(&lua, true, LuaVm::Lua55).unwrap();
        let neko: LuaTable = lua.globals().get("neko").unwrap();
        assert!(neko.get::<bool>("IS_DEV").unwrap());
        assert!(!neko.get::<bool>("IS_RELEASE").unwrap());

        let lua = Lua::new();
        setup_api_lua55(&lua);
        let neko: LuaTable = lua.globals().get("neko").unwrap();
        assert!(!neko.get::<bool>("IS_DEV").unwrap());
        assert!(neko.get::<bool>("IS_RELEASE").unwrap());
    }

    #[test]
    fn record_err_stores_and_prefixes_label() {
        let lua = Lua::new();
        let result: LuaResult<()> = lua.load("error('boom')").exec();
        let mut state = None;
        record_err(&mut state, "_update", result);
        let stored = state.expect("should have recorded");
        assert!(stored.starts_with("_update: "), "got: {stored}");
        assert!(stored.contains("boom"), "got: {stored}");
    }

    #[test]
    fn record_err_leaves_state_alone_on_ok() {
        let mut state = Some("previous".to_string());
        record_err(&mut state, "_update", Ok(()));
        assert_eq!(state.as_deref(), Some("previous"));
    }

    /// Repeating the same error (the typical per-frame `_update` /
    /// `_draw` failure) overwrites `state` with the same text but
    /// must not change anything observable. The visible promise this
    /// test stands behind is the `record_err` body's `as_deref()
    /// != Some(...)` guard around the stderr write.
    #[test]
    fn record_err_is_idempotent_for_repeated_messages() {
        let mut state = None;
        record_err(&mut state, "_update", Err(mlua::Error::external("same")));
        let first = state.clone().expect("first should record");
        record_err(&mut state, "_update", Err(mlua::Error::external("same")));
        assert_eq!(state.as_deref(), Some(first.as_str()));
    }

    /// A new error message after an old one still records (and
    /// would be logged): the dedupe is per-content, not "log only
    /// once ever".
    #[test]
    fn record_err_records_new_message_after_old() {
        let mut state = None;
        record_err(&mut state, "_update", Err(mlua::Error::external("alpha")));
        record_err(&mut state, "_update", Err(mlua::Error::external("beta")));
        let stored = state.expect("second error should record");
        assert!(stored.contains("beta"), "got: {stored}");
        assert!(
            !stored.contains("alpha"),
            "old text should be replaced: {stored}"
        );
    }

    /// Every `gfx.COLOR_*` constant must map to a real palette entry.
    /// Guards against adding a new color constant without teaching
    /// `palette::color`, which would silently render as magenta.
    #[test]
    fn every_gfx_color_maps_to_a_distinct_palette_entry() {
        let lua = Lua::new();
        setup_api_lua55(&lua);
        let gfx: LuaTable = lua.globals().get("gfx").unwrap();

        let magenta = color(i32::MAX); // known sentinel color
        let mut indices: Vec<i32> = Vec::new();

        for pair in gfx.pairs::<String, i32>() {
            let (name, idx) = pair.unwrap();
            if !name.starts_with("COLOR_") {
                continue;
            }
            let c = color(idx);
            assert!(
                (c.r, c.g, c.b) != (magenta.r, magenta.g, magenta.b),
                "{name}={idx} falls through to the magenta sentinel in palette::color",
            );
            indices.push(idx);
        }

        assert!(
            indices.len() >= 16,
            "expected at least 16 COLOR_* constants, got {}",
            indices.len()
        );

        let mut sorted = indices.clone();
        sorted.sort();
        let unique = sorted.len();
        sorted.dedup();
        assert_eq!(
            unique,
            sorted.len(),
            "duplicate COLOR_* indices in setup_api"
        );
    }

    /// Every `input.*` constant must map to a valid action in
    /// `crate::input`. Guards against adding a new input action to
    /// `setup_api` without extending `BINDINGS`, which would make
    /// `input.held(input.X)` always return false. `MOUSE_*`, `SOURCE_*`,
    /// and `KEY_*` constants are skipped here because they're not
    /// action IDs (KEY_* are raw raylib keycodes, MOUSE_* are mouse
    /// button enum values, SOURCE_* are strings).
    #[test]
    fn every_input_constant_is_a_valid_action() {
        let lua = Lua::new();
        setup_api_lua55(&lua);
        let input: LuaTable = lua.globals().get("input").unwrap();
        let mut checked = 0;
        for pair in input.pairs::<String, mlua::Value>() {
            let (name, value) = pair.unwrap();
            if name.starts_with("MOUSE_")
                || name.starts_with("SOURCE_")
                || name.starts_with("KEY_")
                || name == "MAX_TOUCHES"
            {
                continue;
            }
            let code: u32 = mlua::FromLua::from_lua(value, &lua).unwrap_or_else(|e| {
                panic!("input.{name} should be a u32 action id but was not: {e}")
            });
            assert!(
                is_valid_action(code),
                "input.{name} = {code} is not a valid action",
            );
            checked += 1;
        }
        assert_eq!(checked, 13, "expected 13 input.* actions, got {checked}");
    }

    /// A minimal Lua script exercises the registered API surface without
    /// erroring. Covers the per-frame scope closures by registering stub
    /// implementations of the runtime functions.
    #[test]
    fn script_can_call_full_api_under_scope() {
        let lua = Lua::new();
        setup_api_lua55(&lua);

        lua.scope(|scope| {
            let gfx: LuaTable = lua.globals().get("gfx")?;
            gfx.set("clear", scope.create_function(|_, _c: i32| Ok(()))?)?;
            gfx.set(
                "rect",
                scope.create_function(|_, _a: (f32, f32, f32, f32, i32, Option<f32>)| Ok(()))?,
            )?;
            gfx.set(
                "rect_fill",
                scope.create_function(|_, _a: (f32, f32, f32, f32, i32, Option<f32>)| Ok(()))?,
            )?;
            gfx.set(
                "circ",
                scope.create_function(|_, _a: (f32, f32, f32, i32, Option<f32>)| Ok(()))?,
            )?;
            gfx.set(
                "circ_fill",
                scope.create_function(|_, _a: (f32, f32, f32, i32, Option<f32>)| Ok(()))?,
            )?;
            gfx.set(
                "line",
                scope.create_function(|_, _a: (f32, f32, f32, f32, i32, Option<f32>)| Ok(()))?,
            )?;
            gfx.set(
                "rect_ex",
                scope
                    .create_function(|_, _a: (f32, f32, f32, f32, f32, i32, Option<f32>)| Ok(()))?,
            )?;
            gfx.set(
                "circ_ex",
                scope.create_function(|_, _a: (f32, f32, f32, f32, i32, Option<f32>)| Ok(()))?,
            )?;
            gfx.set(
                "line_ex",
                scope
                    .create_function(|_, _a: (f32, f32, f32, f32, f32, i32, Option<f32>)| Ok(()))?,
            )?;
            gfx.set(
                "tri",
                scope.create_function(
                    |_, _a: (f32, f32, f32, f32, f32, f32, i32, Option<f32>)| Ok(()),
                )?,
            )?;
            gfx.set(
                "tri_fill",
                scope.create_function(
                    |_, _a: (f32, f32, f32, f32, f32, f32, i32, Option<f32>)| Ok(()),
                )?,
            )?;
            gfx.set(
                "text",
                scope.create_function(|_, _a: (LuaString, f32, f32, i32, Option<f32>)| Ok(()))?,
            )?;
            gfx.set(
                "text_ex",
                scope.create_function(
                    |_, _a: (LuaString, f32, f32, f32, f32, i32, f32, f32)| Ok(()),
                )?,
            )?;
            gfx.set(
                "spr",
                scope.create_function(|_, _a: (i32, f32, f32, Option<f32>)| Ok(()))?,
            )?;
            gfx.set(
                "spr_ex",
                scope
                    .create_function(|_, _a: (i32, f32, f32, bool, bool, f32, i32, f32)| Ok(()))?,
            )?;
            gfx.set(
                "sspr",
                scope
                    .create_function(|_, _a: (f32, f32, f32, f32, f32, f32, Option<f32>)| Ok(()))?,
            )?;
            type SsprExArgs = (
                f32,
                f32,
                f32,
                f32,
                f32,
                f32,
                f32,
                f32,
                bool,
                bool,
                f32,
                i32,
                f32,
            );
            gfx.set(
                "sspr_ex",
                scope.create_function(|_, _a: SsprExArgs| Ok(()))?,
            )?;
            gfx.set(
                "px",
                scope.create_function(|_, _a: (f32, f32, i32, Option<f32>)| Ok(()))?,
            )?;

            let input: LuaTable = lua.globals().get("input")?;
            input.set("pressed", scope.create_function(|_, _k: u32| Ok(false))?)?;
            input.set("held", scope.create_function(|_, _k: u32| Ok(false))?)?;
            input.set("released", scope.create_function(|_, _k: u32| Ok(false))?)?;
            input.set(
                "stick",
                scope.create_function(|_, _n: f64| Ok((0.0f32, 0.0f32)))?,
            )?;
            input.set("trigger", scope.create_function(|_, _n: f64| Ok(0.0f32))?)?;
            input.set("mouse", scope.create_function(|_, ()| Ok((0i32, 0i32)))?)?;
            input.set(
                "mouse_delta",
                scope.create_function(|_, ()| Ok((0.0f32, 0.0f32)))?,
            )?;
            input.set("mouse_held", scope.create_function(|_, _b: u32| Ok(false))?)?;
            input.set(
                "mouse_pressed",
                scope.create_function(|_, _b: u32| Ok(false))?,
            )?;
            input.set(
                "mouse_released",
                scope.create_function(|_, _b: u32| Ok(false))?,
            )?;
            input.set("mouse_scroll", scope.create_function(|_, ()| Ok(0.0f32))?)?;
            input.set("key_held", scope.create_function(|_, _k: u32| Ok(false))?)?;
            input.set(
                "key_pressed",
                scope.create_function(|_, _k: u32| Ok(false))?,
            )?;
            input.set(
                "key_released",
                scope.create_function(|_, _k: u32| Ok(false))?,
            )?;
            input.set(
                "set_mouse_visible",
                scope.create_function(|_, _v: bool| Ok(()))?,
            )?;
            input.set("mouse_visible", scope.create_function(|_, ()| Ok(true))?)?;
            input.set(
                "mapping_for",
                scope.create_function(|_, _k: u32| Ok(None::<String>))?,
            )?;
            input.set(
                "last_source",
                scope.create_function(|_, ()| Ok("keyboard"))?,
            )?;

            let music: LuaTable = lua.globals().get("music")?;
            music.set("play", scope.create_function(|_, _n: LuaString| Ok(()))?)?;
            music.set("loop", scope.create_function(|_, _n: LuaString| Ok(()))?)?;
            music.set("stop", scope.create_function(|_, ()| Ok(()))?)?;
            music.set(
                "play_ex",
                scope.create_function(|_, _a: (LuaString, f32, f32, f32, bool)| Ok(()))?,
            )?;
            music.set(
                "mutate",
                scope.create_function(|_, _a: (f32, f32, f32)| Ok(()))?,
            )?;

            lua.load(
                r#"
                gfx.clear(gfx.COLOR_BLACK)
                gfx.rect(10, 20, 30, 40, gfx.COLOR_RED)
                gfx.rect_fill(10, 20, 30, 40, gfx.COLOR_BLUE)
                gfx.circ(50, 50, 8, gfx.COLOR_GREEN)
                gfx.circ_fill(60, 60, 4, gfx.COLOR_YELLOW)
                gfx.line(0, 0, 100, 100, gfx.COLOR_WHITE)
                gfx.rect_ex(10, 20, 30, 40, 2, gfx.COLOR_RED)
                gfx.circ_ex(50, 50, 8, 2, gfx.COLOR_GREEN)
                gfx.line_ex(0, 0, 100, 100, 3, gfx.COLOR_WHITE)
                gfx.tri(10, 10, 30, 10, 20, 30, gfx.COLOR_RED)
                gfx.tri_fill(10, 10, 30, 10, 20, 30, gfx.COLOR_BLUE)
                gfx.text("hi", 0, 0, gfx.COLOR_WHITE)
                gfx.text_ex("hi", 0, 0, 2, math.pi / 4, gfx.COLOR_WHITE, 1.0, 0)
                gfx.spr(1, neko.GAME_W / 2, neko.GAME_H / 2)
                gfx.spr_ex(1, 0, 0, true, true, math.pi / 2, gfx.COLOR_WHITE, 1.0)
                gfx.sspr(0, 0, 16, 16, 10, 10)
                gfx.sspr_ex(0, 0, 16, 16, 10, 10, 32, 32, true, false, 0, gfx.COLOR_RED, 0.5)
                gfx.px(5, 5, gfx.COLOR_WHITE)
                -- every plain draw call takes an optional trailing alpha
                gfx.rect(10, 20, 30, 40, gfx.COLOR_RED, 0.5)
                gfx.rect_fill(10, 20, 30, 40, gfx.COLOR_BLUE, 0.5)
                gfx.circ(50, 50, 8, gfx.COLOR_GREEN, 0.5)
                gfx.circ_fill(60, 60, 4, gfx.COLOR_YELLOW, 0.5)
                gfx.line(0, 0, 100, 100, gfx.COLOR_WHITE, 0.5)
                gfx.rect_ex(10, 20, 30, 40, 2, gfx.COLOR_RED, 0.5)
                gfx.circ_ex(50, 50, 8, 2, gfx.COLOR_GREEN, 0.5)
                gfx.line_ex(0, 0, 100, 100, 3, gfx.COLOR_WHITE, 0.5)
                gfx.tri(10, 10, 30, 10, 20, 30, gfx.COLOR_RED, 0.5)
                gfx.tri_fill(10, 10, 30, 10, 20, 30, gfx.COLOR_BLUE, 0.5)
                gfx.text("hi", 0, 0, gfx.COLOR_WHITE, 0.5)
                gfx.spr(1, 0, 0, 0.5)
                gfx.sspr(0, 0, 16, 16, 10, 10, 0.5)
                gfx.px(5, 5, gfx.COLOR_WHITE, 0.5)
                local mw, mh = neko.measure_text("hello")
                assert(type(mw) == "number" and type(mh) == "number")
                mw, mh = neko.measure_text("hello", 2, -1)
                assert(type(mw) == "number" and type(mh) == "number")
                assert(type(neko.elapsed) == "number")
                assert(type(input.pressed(input.LEFT)) == "boolean")
                assert(type(input.held(input.BTN1)) == "boolean")
                assert(type(input.released(input.BTN1)) == "boolean")
                assert(type(input.pressed(input.BTN2)) == "boolean")
                assert(type(input.pressed(input.BTN3)) == "boolean")
                local sx, sy = input.stick(1)
                assert(type(sx) == "number" and type(sy) == "number")
                assert(type(input.trigger(2)) == "number")
                local mx, my = input.mouse()
                assert(type(mx) == "number" and type(my) == "number")
                assert(type(input.mouse_held(input.MOUSE_LEFT)) == "boolean")
                assert(type(input.mouse_pressed(input.MOUSE_RIGHT)) == "boolean")
                assert(type(input.mouse_released(input.MOUSE_LEFT)) == "boolean")
                assert(type(input.mouse_scroll()) == "number")
                local dx, dy = input.mouse_delta()
                assert(type(dx) == "number" and type(dy) == "number")
                assert(type(input.key_held(input.KEY_F1)) == "boolean")
                assert(type(input.key_pressed(input.KEY_BACKTICK)) == "boolean")
                assert(type(input.key_released(input.KEY_SPACE)) == "boolean")
                input.set_mouse_visible(false)
                input.set_mouse_visible(true)
                assert(type(input.mouse_visible()) == "boolean")
                music.play("missing")
                music.loop("missing")
                music.stop()
                music.play_ex("missing", 0.7, 1.0, 0.0, true)
                music.mutate(0.5, 1.2, 0.0)
                "#,
            )
            .exec()?;
            Ok(())
        })
        .expect("api smoke script failed");
    }

    /// Lua 5.4 keeps integers and floats as distinct number subtypes.
    /// `gfx.shader_uniform("u_pulse", 0)` must not be rejected just
    /// because `0` is an integer literal — both subtypes need to land
    /// as a float uniform.
    #[test]
    fn parse_uniform_accepts_integer_and_float() {
        let lua = Lua::new();
        let int_val: LuaValue = lua.load("return 0").eval().unwrap();
        match parse_uniform(&int_val).unwrap() {
            ShaderValue::Float(n) => assert_eq!(n, 0.0),
            other => panic!("expected Float, got {other:?}"),
        }

        let float_val: LuaValue = lua.load("return 0.5").eval().unwrap();
        match parse_uniform(&float_val).unwrap() {
            ShaderValue::Float(n) => assert!((n - 0.5).abs() < 1e-6),
            other => panic!("expected Float, got {other:?}"),
        }
    }

    #[test]
    fn parse_uniform_accepts_2_3_4_length_tables() {
        let lua = Lua::new();
        let v2: LuaValue = lua.load("return {1, 2}").eval().unwrap();
        assert!(matches!(parse_uniform(&v2).unwrap(), ShaderValue::Vec2(_)));

        let v3: LuaValue = lua.load("return {1, 2, 3}").eval().unwrap();
        assert!(matches!(parse_uniform(&v3).unwrap(), ShaderValue::Vec3(_)));

        let v4: LuaValue = lua.load("return {1.5, 2, 3, 4.25}").eval().unwrap();
        match parse_uniform(&v4).unwrap() {
            ShaderValue::Vec4(v) => assert_eq!(v, [1.5, 2.0, 3.0, 4.25]),
            other => panic!("expected Vec4, got {other:?}"),
        }
    }

    #[test]
    fn parse_uniform_rejects_unsupported_types() {
        let lua = Lua::new();

        let nil_val: LuaValue = LuaValue::Nil;
        let err = parse_uniform(&nil_val).unwrap_err();
        assert!(err.contains("number"), "got: {err}");

        let str_val: LuaValue = lua.load("return 'hi'").eval().unwrap();
        let err = parse_uniform(&str_val).unwrap_err();
        assert!(err.contains("number"), "got: {err}");

        let bad_table: LuaValue = lua.load("return {1, 2, 3, 4, 5}").eval().unwrap();
        let err = parse_uniform(&bad_table).unwrap_err();
        assert!(err.contains("got 5"), "got: {err}");
    }

    /// Exercises every `util.*` function with valid inputs and expected
    /// outputs. Pure-Lua, so we run a single chunk that returns true on
    /// success or raises an assertion failure with a message.
    #[test]
    fn util_functions_compute_expected_values() {
        let lua = Lua::new();
        setup_api_lua55(&lua);
        lua.load(
            r#"
            local eq = function(a, b, label)
              assert(a == b, label .. ": expected " .. tostring(b) .. ", got " .. tostring(a))
            end
            local feq = function(a, b, label)
              assert(math.abs(a - b) < 1e-9, label .. ": expected ~" .. b .. ", got " .. a)
            end

            eq(util.clamp(5, 0, 10), 5, "clamp mid")
            eq(util.clamp(-1, 0, 10), 0, "clamp low")
            eq(util.clamp(11, 0, 10), 10, "clamp high")

            feq(util.lerp(0, 10, 0), 0, "lerp 0")
            feq(util.lerp(0, 10, 1), 10, "lerp 1")
            feq(util.lerp(0, 10, 0.5), 5, "lerp half")
            feq(util.lerp(0, 10, 2), 20, "lerp extrapolate")

            feq(util.wrap(0, 0, 4), 0, "wrap zero")
            feq(util.wrap(4, 0, 4), 0, "wrap upper")
            feq(util.wrap(-1, 0, 4), 3, "wrap negative")
            feq(util.wrap(5, 0, 4), 1, "wrap above")
            feq(util.wrap(0, 1, 5), 4, "wrap into shifted span")

            local n = util.vec_normalize({ x = 10, y = 0 })
            feq(n.x, 1, "normalize x"); feq(n.y, 0, "normalize y")
            local z = util.vec_normalize({ x = 0, y = 0 })
            feq(z.x, 0, "zero vec x"); feq(z.y, 0, "zero vec y")
            local d = util.vec_normalize({ x = 3, y = 4 })
            feq(d.x, 0.6, "diag x"); feq(d.y, 0.8, "diag y")

            assert(util.rect_overlap({x=0,y=0,w=10,h=10}, {x=5,y=5,w=10,h=10}), "rect overlap")
            assert(not util.rect_overlap({x=0,y=0,w=10,h=10}, {x=10,y=0,w=10,h=10}), "edge-adjacent rects do not overlap")
            assert(not util.rect_overlap({x=0,y=0,w=10,h=10}, {x=20,y=20,w=10,h=10}), "far rects")

            assert(util.circ_overlap({x=0,y=0,r=5}, {x=3,y=0,r=5}), "circ overlap")
            assert(not util.circ_overlap({x=0,y=0,r=5}, {x=10,y=0,r=5}), "tangent circs do not overlap")
            assert(not util.circ_overlap({x=0,y=0,r=5}, {x=20,y=0,r=5}), "far circs")

            assert(util.circ_rect_overlap({x=5,y=5,r=3}, {x=0,y=0,w=10,h=10}), "circ inside rect")
            assert(util.circ_rect_overlap({x=12,y=5,r=3}, {x=0,y=0,w=10,h=10}), "circ overlapping rect edge")
            assert(not util.circ_rect_overlap({x=20,y=20,r=3}, {x=0,y=0,w=10,h=10}), "circ far from rect")

            -- point_in_rect: half-open [x, x+w) on each axis.
            assert(util.point_in_rect({x=5,y=5}, {x=0,y=0,w=10,h=10}), "point inside rect")
            assert(util.point_in_rect({x=0,y=0}, {x=0,y=0,w=10,h=10}), "point at top-left edge is inside")
            assert(not util.point_in_rect({x=10,y=5}, {x=0,y=0,w=10,h=10}), "point at right edge is outside")
            assert(not util.point_in_rect({x=5,y=10}, {x=0,y=0,w=10,h=10}), "point at bottom edge is outside")
            assert(not util.point_in_rect({x=-1,y=5}, {x=0,y=0,w=10,h=10}), "point left of rect")

            -- point_in_circ: strict (boundary outside, matching circ_overlap).
            assert(util.point_in_circ({x=0,y=0}, {x=0,y=0,r=5}), "point at center")
            assert(util.point_in_circ({x=3,y=0}, {x=0,y=0,r=5}), "point inside circle")
            assert(not util.point_in_circ({x=5,y=0}, {x=0,y=0,r=5}), "point on boundary is outside")
            assert(not util.point_in_circ({x=10,y=0}, {x=0,y=0,r=5}), "point far from circle")

            eq(util.sign(5), 1, "sign positive")
            eq(util.sign(-3), -1, "sign negative")
            eq(util.sign(0), 0, "sign zero")

            feq(util.round(0.4), 0, "round down")
            feq(util.round(0.5), 1, "round half up")
            feq(util.round(0.51), 1, "round up")
            feq(util.round(-0.6), -1, "round neg down")

            -- approach caps so it never overshoots its target
            feq(util.approach(0, 10, 5), 5, "approach mid")
            feq(util.approach(8, 10, 5), 10, "approach caps at target")
            feq(util.approach(10, 0, 3), 7, "approach down")
            feq(util.approach(5, 5, 100), 5, "approach already there")

            feq(util.vec_dist({x=0,y=0}, {x=3,y=4}), 5, "vec_dist 3-4-5")
            feq(util.vec_dist({x=10,y=10}, {x=10,y=10}), 0, "vec_dist same point")
            feq(util.vec_dist_sq({x=0,y=0}, {x=3,y=4}), 25, "vec_dist_sq 3-4-25")

            local v = util.vec_from_angle(0, 10)
            feq(v.x, 10, "vec_from_angle 0 x"); feq(v.y, 0, "vec_from_angle 0 y")
            local u = util.vec_from_angle(math.pi / 2, 4)
            feq(u.y, 4, "vec_from_angle pi/2 y")
            assert(math.abs(u.x) < 1e-9, "vec_from_angle pi/2 x near zero")
            local unit = util.vec_from_angle(0)
            feq(unit.x, 1, "vec_from_angle default len = 1")

            -- flash: at 4 hz the on/off interval is 0.25s
            assert(util.flash(0, 4) == true, "flash true at t=0")
            assert(util.flash(0.125, 4) == true, "flash still on within first interval")
            assert(util.flash(0.25, 4) == false, "flash off after first interval")
            assert(util.flash(0.5, 4) == true, "flash on again")
            "#,
        )
        .exec()
        .expect("util correctness");
    }

    /// Every `util.ease` curve lands exactly on 0 and 1, so
    /// `util.lerp(a, b, curve(t))` starts at `a` and ends at `b`. Each
    /// `_in_out` crosses 0.5 at the halfway point, and each curve hits a
    /// worked midpoint value (at t = 0.5, or t = 0.25 for `_in_out`).
    #[test]
    fn util_ease_curves_land_on_both_ends_and_known_midpoints() {
        let lua = Lua::new();
        setup_api_lua55(&lua);
        lua.load(
            r#"
            local cases = {
              { "sine_in", 0.5, 1 - math.sqrt(2) / 2 },
              { "sine_out", 0.5, math.sqrt(2) / 2 },
              { "sine_in_out", 0.25, (1 - math.sqrt(2) / 2) / 2 },
              { "circ_in", 0.5, 1 - math.sqrt(3) / 2 },
              { "circ_out", 0.5, math.sqrt(3) / 2 },
              { "circ_in_out", 0.25, (1 - math.sqrt(3) / 2) / 2 },
              { "expo_in", 0.5, 1 / 32 },
              { "expo_out", 0.5, 31 / 32 },
              { "expo_in_out", 0.25, 1 / 64 },
            }
            for _, c in ipairs(cases) do
              local name, t, want = c[1], c[2], c[3]
              local f = util.ease[name]
              assert(type(f) == "function", "util.ease." .. name .. " missing")
              assert(f(0) == 0, name .. "(0) should be exactly 0, got " .. f(0))
              assert(f(1) == 1, name .. "(1) should be exactly 1, got " .. f(1))
              local got = f(t)
              assert(math.abs(got - want) < 1e-12,
                name .. "(" .. t .. "): expected ~" .. want .. ", got " .. got)
              if name:match("_in_out$") then
                assert(math.abs(f(0.5) - 0.5) < 1e-12,
                  name .. "(0.5) should be 0.5, got " .. f(0.5))
              end
            end
            "#,
        )
        .exec()
        .expect("util.ease curves");
    }

    /// Each shape-checked util raises a helpful error when given a
    /// table missing a required field, so users see "missing field 'h'"
    /// instead of "attempt to perform arithmetic on a nil value."
    #[test]
    fn util_shape_assertions_fire_with_helpful_messages() {
        let lua = Lua::new();
        setup_api_lua55(&lua);

        let cases: &[(&str, &str, &str)] = &[
            (
                "util.rect_overlap({x=0,y=0,w=10,h=10}, {x=0,y=0,w=10})",
                "rect_overlap",
                "'h'",
            ),
            (
                "util.rect_overlap({x=0,y=0,w=10,h=10}, 'nope')",
                "rect_overlap",
                "must be a table",
            ),
            (
                "util.circ_overlap({x=0,y=0}, {x=0,y=0,r=5})",
                "circ_overlap",
                "'r'",
            ),
            (
                "util.circ_rect_overlap({x=0,y=0,r=5}, {x=0,y=0,w=10})",
                "circ_rect_overlap",
                "'h'",
            ),
            ("util.vec_normalize({x=0})", "vec_normalize", "'y'"),
            ("util.vec_dist({x=0,y=0}, {x=0})", "vec_dist", "'y'"),
            (
                "util.vec_dist_sq({x=0,y=0}, 'oops')",
                "vec_dist_sq",
                "must be a table",
            ),
            (
                "util.point_in_rect({x=0}, {x=0,y=0,w=10,h=10})",
                "point_in_rect",
                "'y'",
            ),
            (
                "util.point_in_circ({x=0,y=0}, {x=0,y=0})",
                "point_in_circ",
                "'r'",
            ),
        ];

        for (snippet, fn_name, expected) in cases {
            let err = lua
                .load(*snippet)
                .exec()
                .expect_err(&format!("expected {snippet} to error"));
            let msg = err.to_string();
            assert!(
                msg.contains(fn_name),
                "{snippet}: error should mention '{fn_name}', got: {msg}"
            );
            assert!(
                msg.contains(expected),
                "{snippet}: error should mention '{expected}', got: {msg}"
            );
        }
    }

    #[test]
    fn nekomata_dump_renders_nested_table_with_sorted_keys() {
        let lua = Lua::new();
        setup_api_lua55(&lua);
        let neko: LuaTable = lua.globals().get("neko").unwrap();
        let dump: LuaFunction = neko.get("dump").unwrap();
        let t: LuaTable = lua
            .load(
                r#"
                return {
                    name = "snake",
                    level = 3,
                    tags = { "fast", "small" },
                }
                "#,
            )
            .eval()
            .unwrap();
        let s: String = dump.call(t).unwrap();
        assert!(s.contains("name = \"snake\""), "got: {s}");
        assert!(s.contains("level = 3"), "got: {s}");
        // Array entries render in order, no `[1] =` prefix.
        assert!(s.contains("\"fast\""), "got: {s}");
        assert!(s.contains("\"small\""), "got: {s}");
        // Keys are sorted: level comes before name comes before tags.
        let lvl = s.find("level").unwrap();
        let nm = s.find("name").unwrap();
        let tg = s.find("tags").unwrap();
        assert!(lvl < nm && nm < tg, "keys not sorted: {s}");
    }

    #[test]
    fn nekomata_dump_handles_primitives_and_cycles() {
        let lua = Lua::new();
        setup_api_lua55(&lua);
        let neko: LuaTable = lua.globals().get("neko").unwrap();
        let dump: LuaFunction = neko.get("dump").unwrap();

        assert_eq!(dump.call::<String>(42i32).unwrap(), "42");
        assert_eq!(dump.call::<String>(true).unwrap(), "true");
        assert_eq!(dump.call::<String>(LuaValue::Nil).unwrap(), "nil");
        // %q quotes the string.
        assert_eq!(dump.call::<String>("hi").unwrap(), "\"hi\"");
        // Empty table is the literal "{}".
        let empty: LuaTable = lua.create_table().unwrap();
        assert_eq!(dump.call::<String>(empty).unwrap(), "{}");

        // A self-referencing table renders <cycle> instead of recursing forever.
        let t: LuaTable = lua
            .load(
                r#"
                local a = {}
                a.self = a
                return a
                "#,
            )
            .eval()
            .unwrap();
        let s: String = dump.call(t).unwrap();
        assert!(s.contains("<cycle>"), "got: {s}");
    }

    /// The values `neko.PLATFORM` can take: a stable contract for games
    /// doing `neko.PLATFORM == "web"` checks. Unknown is allowed for
    /// builds on uncovered targets (BSDs etc.) but should never come up
    /// on a shipped export target.
    const KNOWN_PLATFORMS: [&str; 6] = ["web", "android", "macos", "linux", "windows", "unknown"];

    #[test]
    fn platform_is_one_of_the_known_values() {
        let p = current_platform();
        assert!(KNOWN_PLATFORMS.contains(&p), "unexpected platform: {p}");
    }

    #[test]
    fn lsp_stub_documents_every_platform_value() {
        let meta = include_str!("../meta/nekomata.lua");
        let line = meta
            .lines()
            .find(|l| l.contains("@field PLATFORM"))
            .expect("meta/nekomata.lua documents neko.PLATFORM");
        for p in KNOWN_PLATFORMS {
            assert!(
                line.contains(&format!("\"{p}\"")),
                "{p} missing from: {line}"
            );
        }
    }

    #[test]
    fn setup_exposes_platform_on_nekomata_table() {
        let lua = Lua::new();
        setup_api_lua55(&lua);
        let neko: LuaTable = lua.globals().get("neko").unwrap();
        let p: String = neko.get("PLATFORM").unwrap();
        assert_eq!(p, current_platform());
    }

    #[test]
    fn a_game_reads_the_engine_version_as_the_package_has_it() {
        let lua = Lua::new();
        setup_api_lua55(&lua);
        let neko: LuaTable = lua.globals().get("neko").unwrap();
        let version: String = neko.get("VERSION").unwrap();
        assert_eq!(version, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn debug_library_is_available_on_unsafe_lua() {
        // session/config/save_inspector build their Lua via `unsafe_new`
        // so user code can call `debug.getinfo` / `debug.traceback` for
        // logging and third-party debuggers. Lock that in.
        let lua = unsafe { Lua::unsafe_new() };
        setup_api_lua55(&lua);
        // Not `return debug.getinfo(...)`: LuaJIT runs that as a tail
        // call, which drops the chunk's frame from level 1.
        let info: LuaTable = lua
            .load("local info = debug.getinfo(1, 'l'); return info")
            .eval()
            .expect("debug.getinfo should be callable");
        assert!(info.get::<i64>("currentline").is_ok());
        let trace: String = lua
            .load("return debug.traceback('hi')")
            .eval()
            .expect("debug.traceback should be callable");
        assert!(trace.contains("hi"));
    }

    fn meta_nekomata_lua() -> String {
        let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        std::fs::read_to_string(std::path::Path::new(&manifest_dir).join("meta/nekomata.lua"))
            .unwrap()
    }

    /// A group title (`-- ## `) that touches the declaration below it shows
    /// in that declaration's hover text in code editors.
    #[test]
    fn group_titles_in_meta_nekomata_lua_stay_out_of_hover_text() {
        let meta = meta_nekomata_lua();
        let lines: Vec<&str> = meta.lines().collect();
        let mut titles = std::collections::HashSet::new();
        for (i, line) in lines.iter().enumerate() {
            let Some(title) = line.strip_prefix("-- ## ") else {
                continue;
            };
            assert!(
                lines[i - 1].is_empty() && lines[i + 1].is_empty(),
                "`{line}` needs a blank line on both sides"
            );
            assert!(titles.insert(title), "two groups are called `{title}`");
        }
        assert!(!titles.is_empty());
    }

    /// Every input action constant is a field of `Nekomata.Input` in the
    /// LSP stubs and listed with its bindings in the class comment.
    #[test]
    fn every_input_action_is_declared_in_meta_nekomata_lua() {
        let meta = meta_nekomata_lua();
        for name in crate::input::ACTION_NAMES {
            let field = format!("---@field {name} ");
            assert!(
                meta.contains(&field),
                "meta/nekomata.lua is missing `{field}`"
            );
            let doc = format!("---- {name}:");
            assert!(
                meta.contains(&doc),
                "meta/nekomata.lua doesn't document `{name}` in the input actions list"
            );
        }
    }

    /// The action constants keep their ids: saved keymaps, touch
    /// layouts and games compare against these numbers.
    #[test]
    fn input_action_constants_keep_their_ids() {
        let lua = Lua::new();
        setup_api_lua55(&lua);
        let input: LuaTable = lua.globals().get("input").unwrap();
        let expected = [
            ("LEFT", 1),
            ("RIGHT", 2),
            ("UP", 3),
            ("DOWN", 4),
            ("BTN1", 5),
            ("BTN2", 6),
            ("BTN3", 7),
            ("BTN4", 8),
            ("L1", 9),
            ("L2", 10),
            ("R1", 11),
            ("R2", 12),
            ("SELECT", 13),
        ];
        for (name, id) in expected {
            assert_eq!(input.get::<u32>(name).unwrap(), id, "input.{name}");
        }
    }

    /// Every function the runtime puts on `util` is declared in the LSP
    /// stubs, so it autocompletes and isn't flagged as undefined. That
    /// includes functions in sub-tables such as `util.ease`.
    #[test]
    fn every_util_function_is_declared_in_meta_nekomata_lua() {
        let meta = meta_nekomata_lua();
        let lua = Lua::new();
        setup_api_lua55(&lua);
        let util: LuaTable = lua.globals().get("util").unwrap();
        let mut functions = Vec::new();
        for pair in util.pairs::<String, LuaValue>() {
            let (name, value) = pair.unwrap();
            match value {
                LuaValue::Function(_) => functions.push(format!("util.{name}")),
                LuaValue::Table(sub) => {
                    for pair in sub.pairs::<String, LuaValue>() {
                        let (inner, value) = pair.unwrap();
                        if value.is_function() {
                            functions.push(format!("util.{name}.{inner}"));
                        }
                    }
                }
                _ => {}
            }
        }
        for path in &functions {
            assert!(
                meta.contains(&format!("function {path}(")),
                "meta/nekomata.lua is missing `function {path}(...)`"
            );
        }
        assert!(
            functions.len() >= 10,
            "expected util functions, got {functions:?}"
        );
    }

    /// Every `anim.*` function and every animation player method has a
    /// stub in `meta/nekomata.lua`, so the LSP completes them.
    #[test]
    fn every_anim_function_and_player_method_is_declared_in_meta_nekomata_lua() {
        let meta = meta_nekomata_lua();
        let lua = Lua::new();
        setup_api_lua55(&lua);
        let anim: LuaTable = lua.globals().get("anim").unwrap();
        let player: LuaTable = lua.load("return anim.player({})").eval().unwrap();
        let methods: LuaTable = player.metatable().unwrap().get("__index").unwrap();
        let mut stubs = Vec::new();
        for pair in anim.pairs::<String, LuaValue>() {
            let (name, value) = pair.unwrap();
            if value.is_function() {
                stubs.push(format!("function anim.{name}("));
            }
        }
        for pair in methods.pairs::<String, LuaValue>() {
            let (name, value) = pair.unwrap();
            if value.is_function() {
                stubs.push(format!("function AnimationPlayer:{name}("));
            }
        }
        for stub in &stubs {
            assert!(
                meta.contains(stub.as_str()),
                "meta/nekomata.lua is missing `{stub}...)`"
            );
        }
        assert_eq!(stubs.len(), 8, "{stubs:?}");
    }

    /// Runs a Lua chunk against the util harness with the `feq` and
    /// `rect_eq` helpers in scope; panics with the chunk's assertion
    /// message.
    fn run_util_lua(label: &str, src: &str) {
        let lua = Lua::new();
        setup_api_lua55(&lua);
        let prelude = r#"
            local function feq(a, b, label)
              assert(math.abs(a - b) < 1e-9,
                label .. ": expected ~" .. tostring(b) .. ", got " .. tostring(a))
            end
            local function rect_eq(r, x, y, w, h, label)
              local got = string.format("{%s, %s, %s, %s}", r.x, r.y, r.w, r.h)
              local want = string.format("{%s, %s, %s, %s}", x, y, w, h)
              assert(r.x == x and r.y == y and r.w == w and r.h == h,
                label .. ": expected " .. want .. ", got " .. got)
            end
        "#;
        lua.load(format!("{prelude}\n{src}"))
            .exec()
            .unwrap_or_else(|e| panic!("{label}: {e}"));
    }

    /// A 160x120 screen on a 1000x1000 level, so clamping stays out of
    /// the way unless a test moves near an edge.
    const BIG_LEVEL: &str = "bounds = { x = 0, y = 0, w = 1000, h = 1000 }, w = 160, h = 120";

    #[test]
    fn camera_follow_holds_still_while_the_target_is_inside_the_deadzone() {
        run_util_lua(
            "deadzone",
            &format!(
                r#"
                local cf = util.camera_follow{{ deadzone_w = 40, deadzone_h = 20, {BIG_LEVEL} }}
                cf:snap(500, 500)
                feq(cf.x, 420, "snap centres x"); feq(cf.y, 440, "snap centres y")
                -- The deadzone spans 480..520 by 490..510 on screen centre.
                cf:update(519, 491, 1 / 60)
                feq(cf.x, 420, "inside: x holds"); feq(cf.y, 440, "inside: y holds")
                -- Past the right/top edge, the view moves just enough to
                -- put the target back on the deadzone's edge.
                cf:update(530, 480, 1 / 60)
                feq(cf.x, 430, "past right edge"); feq(cf.y, 430, "past top edge")
                "#
            ),
        );
    }

    /// With a half-life of 0.5 s, one second covers three quarters of
    /// the way to the goal, whether it arrives as one step or sixty.
    #[test]
    fn camera_follow_smoothing_converges_the_same_however_dt_is_sliced() {
        run_util_lua(
            "smoothing",
            &format!(
                r#"
                local one = util.camera_follow{{ half_life = 0.5, {BIG_LEVEL} }}
                local many = util.camera_follow{{ half_life = 0.5, {BIG_LEVEL} }}
                one:snap(80, 60); many:snap(80, 60)
                -- The goal is 100 px right of the start.
                one:update(180, 60, 1)
                for _ = 1, 60 do many:update(180, 60, 1 / 60) end
                feq(one.x, 75, "one step: 3/4 of the way")
                feq(many.x, 75, "sixty steps: 3/4 of the way")
                feq(one.y, 0, "y already on target")
                -- `half_life = 0` (or nil) jumps straight to the goal.
                one.half_life = 0
                one:update(180, 60, 1 / 60)
                feq(one.x, 100, "no smoothing")
                "#
            ),
        );
    }

    #[test]
    fn camera_follow_stays_inside_the_level_bounds() {
        run_util_lua(
            "bounds",
            &format!(
                r#"
                local cf = util.camera_follow{{ {BIG_LEVEL} }}
                cf:update(10, 10, 1 / 60)
                feq(cf.x, 0, "left edge"); feq(cf.y, 0, "top edge")
                cf:update(990, 995, 1 / 60)
                feq(cf.x, 840, "right edge"); feq(cf.y, 880, "bottom edge")
                -- Snap ignores the deadzone and smoothing, not the bounds.
                cf.deadzone_w, cf.half_life = 100, 10
                cf:snap(-50, 2000)
                feq(cf.x, 0, "snap clamps x"); feq(cf.y, 880, "snap clamps y")
                -- A room change: new bounds apply on the next call.
                cf.bounds = {{ x = 2000, y = -300, w = 400, h = 200 }}
                cf:snap(0, 0)
                feq(cf.x, 2000, "new room left edge"); feq(cf.y, -220, "new room bottom edge")
                -- No bounds: free to go anywhere.
                cf.bounds = nil
                cf:snap(-500, -500)
                feq(cf.x, -580, "unbounded x"); feq(cf.y, -560, "unbounded y")
                "#
            ),
        );
    }

    /// A level narrower or shorter than the screen sits centred on that
    /// axis and never moves, while the other axis still follows.
    #[test]
    fn camera_follow_centres_a_level_smaller_than_the_screen() {
        run_util_lua(
            "small level",
            r#"
            local cf = util.camera_follow{
              bounds = { x = 0, y = 0, w = 100, h = 1000 }, w = 160, h = 120,
            }
            cf:snap(90, 500)
            feq(cf.x, -30, "centred x"); feq(cf.y, 440, "y follows")
            cf:update(10, 600, 1 / 60)
            feq(cf.x, -30, "x stays centred"); feq(cf.y, 540, "y still follows")
            cf.bounds = { x = 40, y = 0, w = 100, h = 1000 }
            cf:update(10, 600, 1 / 60)
            feq(cf.x, 10, "an offset level stays centred")
            "#,
        );
    }

    /// The position stays a float (`gfx.camera` does the pixel
    /// snapping), and the screen size defaults to the game resolution
    /// read at construction.
    #[test]
    fn camera_follow_keeps_a_float_position_and_defaults_to_the_game_size() {
        run_util_lua(
            "float",
            r#"
            neko.GAME_W, neko.GAME_H = 200, 100
            local cf = util.camera_follow()
            assert(cf.w == 200 and cf.h == 100, "w, h default to GAME_W, GAME_H")
            assert(cf.deadzone_w == 0 and cf.deadzone_h == 0, "no deadzone by default")
            cf:snap(100.25, 50.75)
            feq(cf.x, 0.25, "fractional x kept"); feq(cf.y, 0.75, "fractional y kept")
            cf:update(110.5, 50.75, 1 / 60)
            feq(cf.x, 10.5, "fractional x after update")
            "#,
        );
    }

    /// Bad arguments name the call and the field, and point at the
    /// game's own line, not inside `util.lua`.
    #[test]
    fn camera_follow_rejects_bad_arguments_at_the_calling_line() {
        let cases: &[(&str, &str)] = &[
            (
                "util.camera_follow('wide')",
                "util.camera_follow: arg 1 must be a table",
            ),
            (
                "util.camera_follow{ half_life = 'slow' }",
                "util.camera_follow: half_life must be a number, got string",
            ),
            (
                "util.camera_follow{ deadzone_w = true }",
                "util.camera_follow: deadzone_w must be a number, got boolean",
            ),
            (
                "util.camera_follow{ bounds = { x = 0, y = 0, w = 10 } }",
                "util.camera_follow: bounds table missing or non-numeric field 'h'",
            ),
            (
                "util.camera_follow():update(1, 2)",
                "util.camera_follow:update: dt must be a number, got nil",
            ),
            (
                "util.camera_follow():update('a', 2, 0.1)",
                "util.camera_follow:update: tx must be a number, got string",
            ),
            (
                "util.camera_follow():snap(1)",
                "util.camera_follow:snap: ty must be a number, got nil",
            ),
            (
                "local cf = util.camera_follow(); cf.bounds = 5; cf:snap(1, 2)",
                "util.camera_follow:snap: bounds must be a table, got number",
            ),
            (
                "local cf = util.camera_follow(); cf.w = nil; cf:update(1, 2, 0.1)",
                "util.camera_follow:update: w must be a number, got nil",
            ),
            (
                "util.camera_follow():update(1, 2, -0.1)",
                "util.camera_follow:update: dt must be 0 or more, got -0.1",
            ),
            (
                "util.camera_follow{ half_life = -1 }",
                "util.camera_follow: half_life must be 0 or more, got -1",
            ),
            (
                "local cf = util.camera_follow(); cf.half_life = -0.5; cf:update(1, 2, 0.1)",
                "util.camera_follow:update: half_life must be 0 or more, got -0.5",
            ),
            (
                "util.camera_follow{ w = 0 }",
                "util.camera_follow: w must be above 0, got 0",
            ),
            (
                "local cf = util.camera_follow(); cf.h = -120; cf:snap(1, 2)",
                "util.camera_follow:snap: h must be above 0, got -120",
            ),
        ];
        assert_errors_at_game_line(cases);
    }

    /// Runs each `(snippet, expected)` as line 1 of `game.lua` and asserts
    /// it raises `expected` positioned at that line, so a util function's
    /// argument errors point at the game, not inside `util.lua`.
    fn assert_errors_at_game_line(cases: &[(&str, &str)]) {
        let lua = Lua::new();
        setup_api_lua55(&lua);
        for (snippet, expected) in cases {
            let err = lua
                .load(*snippet)
                .set_name("=game.lua")
                .exec()
                .expect_err(&format!("expected {snippet} to error"));
            // The message's own position prefix must be the game's line:
            // mlua's traceback mentions `game.lua:1:` anyway, so a bare
            // `contains("game.lua:1:")` would pass for an error raised
            // inside util.lua.
            let msg = err.to_string();
            let want = format!("game.lua:1: {expected}");
            assert!(msg.contains(&want), "{snippet}: want '{want}', got: {msg}");
        }
    }

    /// Asserts every method of each `(constructor, class)` object has a
    /// `function Class:method(` stub in `meta/nekomata.lua`, and that
    /// there are `count` of them in all.
    fn assert_methods_declared_in_meta(objects: &[(&str, &str)], count: usize) {
        let meta = meta_nekomata_lua();
        let lua = Lua::new();
        setup_api_lua55(&lua);
        let mut stubs = Vec::new();
        for (ctor, class) in objects {
            let obj: LuaTable = lua.load(format!("return {ctor}")).eval().unwrap();
            let methods: LuaTable = obj.metatable().unwrap().get("__index").unwrap();
            for pair in methods.pairs::<String, LuaValue>() {
                let (name, value) = pair.unwrap();
                if value.is_function() {
                    stubs.push(format!("function {class}:{name}("));
                }
            }
        }
        for stub in &stubs {
            assert!(
                meta.contains(stub.as_str()),
                "meta/nekomata.lua is missing `{stub}...)`"
            );
        }
        assert_eq!(stubs.len(), count, "{stubs:?}");
    }

    /// Every camera follow method has a stub in `meta/nekomata.lua`.
    #[test]
    fn every_camera_follow_method_is_declared_in_meta_nekomata_lua() {
        assert_methods_declared_in_meta(&[("util.camera_follow()", "CameraFollow")], 2);
    }

    /// Every state machine method has a stub in `meta/nekomata.lua`.
    #[test]
    fn every_state_machine_method_is_declared_in_meta_nekomata_lua() {
        assert_methods_declared_in_meta(&[("util.state_machine({})", "StateMachine")], 4);
    }

    /// Every timer and cooldown method has a stub in `meta/nekomata.lua`.
    #[test]
    fn every_timer_and_cooldown_method_is_declared_in_meta_nekomata_lua() {
        assert_methods_declared_in_meta(
            &[("util.timer(1)", "Timer"), ("util.cooldown(1)", "Cooldown")],
            6,
        );
    }

    /// Every stepper method has a stub in `meta/nekomata.lua`.
    #[test]
    fn every_stepper_method_is_declared_in_meta_nekomata_lua() {
        assert_methods_declared_in_meta(&[("util.stepper(60)", "Stepper")], 1);
    }

    /// A 1 s timer fires on the one update that reaches 1 s, and never
    /// again until it is reset.
    #[test]
    fn timer_fires_once_when_it_runs_out() {
        run_util_lua(
            "timer once",
            r#"
            local t = util.timer(1)
            assert(not t:done(), "fresh timer is running")
            assert(t:update(0.5) == false, "half way: no fire")
            feq(t.left, 0.5, "half way left")
            assert(t:update(0.5) == true, "fires at 1 s")
            assert(t:done(), "done after firing")
            assert(t:update(0.5) == false, "no second fire")
            feq(t.left, 0, "left stays at 0")
            "#,
        );
    }

    /// A `dt` far past the end fires once and leaves nothing owed; a
    /// reset starts a full countdown again, optionally with a new length.
    #[test]
    fn timer_overshoot_fires_once_and_reset_restarts_it() {
        run_util_lua(
            "timer overshoot",
            r#"
            local t = util.timer(1)
            assert(t:update(5) == true, "a 5 s step fires a 1 s timer")
            feq(t.left, 0, "overshoot is not carried")
            assert(t:update(5) == false, "and fires only once")
            t:reset()
            assert(not t:done(), "reset: running again")
            feq(t.left, 1, "reset: full duration")
            assert(t:update(0.75) == false, "reset: no early fire")
            assert(t:update(0.25) == true, "reset: fires again at 1 s")
            t:reset(2)
            feq(t.duration, 2, "reset(2) sets the duration")
            assert(t:update(1.5) == false, "reset(2): running at 1.5 s")
            assert(t:update(0.5) == true, "reset(2): fires at 2 s")
            local z = util.timer(0)
            assert(z:update(0) == true, "a 0 s timer fires on its first update")
            assert(z:update(0) == false, "and only once")
            "#,
        );
    }

    /// Steps that add up to the duration fire on the last one, though
    /// subtracting them in floats leaves a residue (1 - 0.1 * 10 > 0).
    #[test]
    fn timer_and_cooldown_expire_on_the_step_that_adds_up_to_the_duration() {
        run_util_lua(
            "float residue",
            r#"
            local t, cd = util.timer(1), util.cooldown(1)
            cd:reset()
            for i = 1, 9 do
              assert(t:update(0.1) == false, "timer step " .. i)
              assert(cd:update(0.1) == false, "cooldown step " .. i)
            end
            assert(t:update(0.1) == true, "timer fires on step 10")
            assert(cd:update(0.1) == true, "cooldown expires on step 10")
            local f = util.timer(1)
            for i = 1, 59 do assert(f:update(1 / 60) == false, "frame " .. i) end
            assert(f:update(1 / 60) == true, "fires on frame 60")
            "#,
        );
    }

    /// A cooldown starts ready; `reset` starts it, and it reports ready
    /// again once `duration` has passed, however `dt` overshoots.
    #[test]
    fn cooldown_is_ready_until_reset_and_again_once_it_expires() {
        run_util_lua(
            "cooldown",
            r#"
            local cd = util.cooldown(0.5)
            assert(cd:ready(), "fresh cooldown is ready")
            assert(cd:update(1) == false, "a ready cooldown has nothing to expire")
            cd:reset()
            assert(not cd:ready(), "reset: cooling down")
            feq(cd.left, 0.5, "reset: full duration")
            assert(cd:update(0.25) == false, "half way: not expired")
            assert(not cd:ready(), "half way: not ready")
            assert(cd:update(0.25) == true, "expires at 0.5 s")
            assert(cd:ready(), "ready after expiring")
            assert(cd:update(0.25) == false, "expires only once")
            cd:reset()
            assert(cd:update(10) == true, "a 10 s step expires it")
            feq(cd.left, 0, "overshoot is not carried")
            cd:reset()
            feq(cd.left, 0.5, "the next reset is a full cooldown")
            cd:reset(2)
            feq(cd.duration, 2, "reset(2) sets the duration")
            assert(cd:update(1.5) == false and not cd:ready(), "reset(2): cooling at 1.5 s")
            assert(cd:update(0.5) == true, "reset(2): expires at 2 s")
            "#,
        );
    }

    /// Bad arguments, and fields the game broke, raise at the game's
    /// own line, naming the call and the value.
    #[test]
    fn timer_and_cooldown_reject_bad_arguments_at_the_calling_line() {
        let cases: &[(&str, &str)] = &[
            (
                "util.timer()",
                "util.timer: duration must be a number, got nil",
            ),
            (
                "util.timer(-1)",
                "util.timer: duration must be 0 or more, got -1",
            ),
            (
                "util.timer(1):update()",
                "util.timer:update: dt must be a number, got nil",
            ),
            (
                "util.timer(1):update(-0.1)",
                "util.timer:update: dt must be 0 or more, got -0.1",
            ),
            (
                "util.timer(1):reset('long')",
                "util.timer:reset: duration must be a number, got string",
            ),
            (
                "util.timer(1):reset(-2)",
                "util.timer:reset: duration must be 0 or more, got -2",
            ),
            (
                "local t = util.timer(1); t.left = nil; t:update(0.1)",
                "util.timer:update: left must be a number, got nil",
            ),
            (
                "local t = util.timer(1); t.duration = 'x'; t:reset()",
                "util.timer:reset: duration must be a number, got string",
            ),
            (
                "util.cooldown('x')",
                "util.cooldown: duration must be a number, got string",
            ),
            (
                "util.cooldown(-0.5)",
                "util.cooldown: duration must be 0 or more, got -0.5",
            ),
            (
                "util.cooldown(1):update(true)",
                "util.cooldown:update: dt must be a number, got boolean",
            ),
            (
                "util.cooldown(1):update(-1)",
                "util.cooldown:update: dt must be 0 or more, got -1",
            ),
            (
                "util.cooldown(1):reset({})",
                "util.cooldown:reset: duration must be a number, got table",
            ),
            (
                "local cd = util.cooldown(1); cd.left = 'soon'; cd:ready()",
                "util.cooldown:ready: left must be a number, got string",
            ),
            (
                "local cd = util.cooldown(1); cd.duration = -3; cd:reset()",
                "util.cooldown:reset: duration must be 0 or more, got -3",
            ),
        ];
        assert_errors_at_game_line(cases);
    }

    /// A stepper turns the time passed into whole steps and keeps the
    /// rest, however the time is cut into frames.
    #[test]
    fn stepper_returns_the_whole_steps_and_carries_the_rest() {
        run_util_lua(
            "stepper",
            r#"
            local s = util.stepper(60)
            assert(s.progress == 0, "a new stepper is between no steps")
            assert(s:update(0) == 0, "no time, no step")
            assert(s:update(0.1) == 6, "0.1 s at 60 is 6 steps")
            local t = util.stepper(10)
            assert(t:update(0.05) == 0, "half a step is none")
            feq(t.progress, 0.5, "half way into a step")
            assert(t:update(0.07) == 1, "the half is carried")
            feq(t.progress, 0.2, "and so is what is left")
            assert(t:update(0.33) == 3, "several steps in one frame")
            feq(t.progress, 0.5, "left after several")
            "#,
        );
    }

    /// Lua for the stepper runs below. `run(s, hz, frames, jitter, check)`
    /// feeds `s` the frame times of a display at `hz` whose every frame
    /// shows up to `jitter` seconds early or late, and calls
    /// `check(steps, i, time)` after each. Returns the steps it ran and
    /// the time that passed.
    const STEPPER_RUN: &str = r#"
        math.randomseed(515)
        local function run(s, hz, frames, jitter, check)
          local total, last = 0, 0
          for i = 1, frames do
            local now = i / hz + (math.random() * 2 - 1) * jitter
            local n = s:update(now - last)
            last = now
            total = total + n
            assert(s.progress >= 0 and s.progress < 1, hz .. " Hz: progress " .. s.progress)
            if check then check(n, i, total - now * s.rate) end
          end
          return total, last
        end
    "#;

    /// The steps follow the time passed on any display, never two or
    /// more off, with even and with slightly uneven frames.
    #[test]
    fn stepper_follows_the_time_passed_at_any_frame_rate() {
        run_util_lua(
            "stepper rates",
            &format!(
                "{STEPPER_RUN}{}",
                r#"
                for _, rate in ipairs({ 30, 60, 120 }) do
                  for _, hz in ipairs({ 30, 59.94, 60, 60.06, 75, 100, 144, 240 }) do
                    for _, jitter in ipairs({ 0, 0.0005 }) do
                      run(util.stepper(rate), hz, math.floor(hz * 60), jitter, function(_, i, off)
                        assert(math.abs(off) < 2,
                          rate .. " at " .. hz .. " Hz, frame " .. i .. ": off by " .. off)
                      end)
                    end
                  end
                end
                "#
            ),
        );
    }

    /// Where a frame lasts a whole number of steps, every frame runs that
    /// number though frame times waver, and does again after a slow one,
    /// wherever between two steps that one leaves the game.
    #[test]
    fn stepper_gives_a_steady_display_a_steady_count() {
        run_util_lua(
            "stepper steady",
            &format!(
                "{STEPPER_RUN}{}",
                r#"
                for hz, want in pairs({ [60] = 1, [30] = 2 }) do
                  local function steady(n, i)
                    assert(n == want, hz .. " Hz, frame " .. i .. ": " .. n .. " steps")
                  end
                  run(util.stepper(60), hz, hz * 60, 0.0005, steady)
                  for slow = 1 / hz, 0.1, 0.0005 do
                    local s = util.stepper(60)
                    run(s, hz, 30, 0.0005, steady)
                    s:update(slow)
                    run(s, hz, hz * 10, 0.0005, function(n, i)
                      if i > 1 then steady(n, i) end
                    end)
                  end
                end
                "#
            ),
        );
    }

    /// A display just under the rate runs one step a frame, and now and
    /// then two to keep up with real time, never none.
    #[test]
    fn stepper_catches_up_on_a_display_just_under_the_rate() {
        run_util_lua(
            "stepper 59.94 Hz",
            &format!(
                "{STEPPER_RUN}{}",
                r#"
                for _, jitter in ipairs({ 0, 0.0005 }) do
                  local doubles = 0
                  run(util.stepper(60), 59.94, 3596, jitter, function(n, i)
                    assert(n == 1 or n == 2, "frame " .. i .. ": " .. n .. " steps")
                    if n == 2 then doubles = doubles + 1 end
                  end)
                  -- 60 s owe 3600 steps in 3596 frames.
                  assert(doubles >= 2 and doubles <= 5, doubles .. " frames of 2 steps")
                end
                "#
            ),
        );
    }

    /// Where frames are shorter than a step, a thing drawn between two
    /// steps with `progress` moves by the same amount every frame.
    #[test]
    fn stepper_progress_moves_evenly_on_a_display_faster_than_the_rate() {
        run_util_lua(
            "stepper progress",
            r#"
            for _, hz in ipairs({ 72, 75, 90, 100, 144, 165, 240 }) do
              local s, steps, last = util.stepper(60), 0, 0
              for i = 1, hz * 10 do
                steps = steps + s:update(1 / hz)
                local drawn = steps + s.progress
                assert(math.abs(drawn - last - 60 / hz) < 1e-6,
                  hz .. " Hz, frame " .. i .. ": moved " .. drawn - last)
                last = drawn
              end
            end
            "#,
        );
    }

    /// Bad arguments, and fields the game broke, raise at the game's own
    /// line. A step count that isn't finite would hang the game's loop.
    #[test]
    fn stepper_rejects_bad_arguments_at_the_calling_line() {
        let cases: &[(&str, &str)] = &[
            (
                "util.stepper()",
                "util.stepper: rate must be a number, got nil",
            ),
            (
                "util.stepper(0)",
                "util.stepper: rate must be above 0, got 0",
            ),
            (
                "util.stepper(-60)",
                "util.stepper: rate must be above 0, got -60",
            ),
            (
                "util.stepper(math.huge)",
                "util.stepper: rate must be finite, got inf",
            ),
            (
                "util.stepper(0/0)",
                "util.stepper: rate must be above 0, got ",
            ),
            (
                "util.stepper(60):update()",
                "util.stepper:update: dt must be a number, got nil",
            ),
            (
                "util.stepper(60):update(-0.1)",
                "util.stepper:update: dt must be 0 or more, got -0.1",
            ),
            (
                "util.stepper(60):update(math.huge)",
                "util.stepper:update: dt must be finite, got inf",
            ),
            (
                "local s = util.stepper(60); s.rate = 'x'; s:update(0.1)",
                "util.stepper:update: rate must be a number, got string",
            ),
            (
                "local s = util.stepper(60); s.carry = nil; s:update(0.1)",
                "util.stepper:update: carry must be a number, got nil",
            ),
            (
                "local s = util.stepper(60); s.carry = math.huge; s:update(0.1)",
                "util.stepper:update: carry must be finite, got inf",
            ),
        ];
        assert_errors_at_game_line(cases);
    }

    /// A change exits the old state, sets the owner's field, then enters
    /// the new one, telling each side where the owner comes from and
    /// goes to, and handing `enter` the change's extra arguments.
    #[test]
    fn state_machine_change_exits_the_old_state_then_enters_the_new_one() {
        run_util_lua(
            "change order",
            r#"
            local log = {}
            local m = util.state_machine({
              idle = {
                enter = function(o, from) log[#log + 1] = "enter idle from " .. tostring(from) .. " at " .. tostring(o.state) end,
                exit = function(o, to) log[#log + 1] = "exit idle to " .. to .. " at " .. o.state end,
              },
              hurt = {
                enter = function(o, from, dmg, dir) log[#log + 1] = "enter hurt from " .. from .. " " .. dmg .. " " .. dir end,
              },
            })
            local p = {}
            m:change(p, "idle")
            m:change(p, "hurt", 3, "left")
            local got = table.concat(log, "; ")
            local want = "enter idle from nil at idle; exit idle to hurt at idle; enter hurt from idle 3 left"
            assert(got == want, "got: " .. got)
            assert(p.state == "hurt", "the field holds the new state")
            assert(m:current(p) == "hurt", "current reads it")
            assert(m:current({}) == nil, "no state before the first change")
            "#,
        );
    }

    /// Changing to the state the owner is already in runs neither its
    /// exit nor its enter, so calling `change` every frame is safe.
    #[test]
    fn state_machine_change_to_the_current_state_does_nothing() {
        run_util_lua(
            "same state",
            r#"
            local calls = 0
            local m = util.state_machine({
              run = {
                enter = function() calls = calls + 1 end,
                exit = function() calls = calls + 100 end,
              },
            })
            local p = {}
            m:change(p, "run")
            m:change(p, "run")
            m:change(p, "run", "extra")
            assert(calls == 1, "entered once, never exited; got " .. calls)
            "#,
        );
    }

    /// `update` and `draw` hand the owner and every extra argument to the
    /// state's own; a name `update` returns changes state, and `draw`'s
    /// return is ignored.
    #[test]
    fn state_machine_update_passes_its_arguments_and_changes_to_a_returned_name() {
        run_util_lua(
            "update",
            r#"
            local seen, drawn, entered = nil, nil, 0
            local m = util.state_machine({
              ground = {
                update = function(o, dt, jump)
                  seen = { o = o, dt = dt, jump = jump }
                  if jump then return "air" end
                end,
                draw = function(o, scale) drawn = scale; return "air" end,
              },
              air = { enter = function(_, from) entered = entered + 1; assert(from == "ground") end },
            })
            local p = {}
            m:change(p, "ground")
            m:update(p, 0.5, false)
            assert(seen.o == p and seen.dt == 0.5 and seen.jump == false, "update got owner, dt, jump")
            assert(p.state == "ground", "a nil return stays")
            m:draw(p, 2)
            assert(drawn == 2, "draw got its argument")
            assert(p.state == "ground", "draw's return never changes state")
            m:update(p, 0.5, true)
            assert(p.state == "air" and entered == 1, "a returned name changes state")
            m:update(p, 0.5)
            m:draw(p)
            assert(p.state == "air", "a state without update or draw stays put")
            "#,
        );
    }

    /// An enter that returns a name changes again, without the first
    /// change's arguments, until a state settles.
    #[test]
    fn state_machine_enter_returning_a_name_changes_again_until_a_state_settles() {
        run_util_lua(
            "chain",
            r#"
            local log = {}
            local m = util.state_machine({
              pick = {
                enter = function(o, _, speed)
                  log[#log + 1] = "pick " .. speed
                  if speed > 0 then return "walk" end
                  return "idle"
                end,
                exit = function(_, to) log[#log + 1] = "exit pick to " .. to end,
              },
              walk = { enter = function(_, from, extra) log[#log + 1] = "walk from " .. from .. " " .. tostring(extra) end },
              idle = {},
            })
            local p = {}
            m:change(p, "pick", 3)
            local got = table.concat(log, "; ")
            assert(got == "pick 3; exit pick to walk; walk from pick nil", "got: " .. got)
            assert(p.state == "walk", "settled on walk")
            "#,
        );
    }

    /// Two machines can run on one owner, each keeping its state in the
    /// field it was built with, and each callback gets the owner itself.
    #[test]
    fn state_machine_two_machines_share_an_owner_through_their_own_fields() {
        run_util_lua(
            "two machines",
            r#"
            local move = util.state_machine({
              idle = { update = function(o) if o.vx ~= 0 then return "run" end end },
              run = {},
            }, { field = "move" })
            local life = util.state_machine({
              alive = { update = function(o) if o.hp <= 0 then return "dying" end end },
              dying = { enter = function(o) o.vx = 0 end },
            }, { field = "life" })
            local p = { vx = 2, hp = 0 }
            move:change(p, "idle")
            life:change(p, "alive")
            move:update(p)
            life:update(p)
            assert(p.move == "run" and p.life == "dying", "each field holds its machine's state")
            assert(p.state == nil, "neither machine touches the default field")
            assert(move:current(p) == "run" and life:current(p) == "dying", "current reads each field")
            assert(p.vx == 0, "dying's enter got the owner")
            "#,
        );
    }

    /// The guard against a change from inside an exit is per owner: an
    /// exit may change another owner, even one with an exit of its own,
    /// and the guard on the first owner still holds afterwards. An exit
    /// that raises leaves no guard behind, so the owner can change again.
    #[test]
    fn state_machine_exit_guard_is_per_owner_and_never_left_behind() {
        run_util_lua(
            "exit guard",
            r#"
            local other = {}
            local m
            m = util.state_machine({
              a = { exit = function(o)
                m:change(other, "y")
                local ok, err = pcall(m.change, m, o, "z")
                o.inner = ok and "changed" or tostring(err)
              end },
              x = { exit = function() end },
              b = {}, y = {}, z = {},
            })
            local p = {}
            m:change(other, "x")
            m:change(p, "a")
            m:change(p, "b")
            assert(other.state == "y", "an exit may change another owner")
            assert(p.state == "b", "the outer change finished; got " .. tostring(p.state))
            assert(p.inner:find("can't change state from inside an exit (a.exit, changing to b)", 1, true),
              "the guard held after the other owner's exit: " .. p.inner)

            local bad = util.state_machine({
              a = { exit = function() error("boom") end },
              b = {},
            })
            local q = {}
            bad:change(q, "a")
            local ok, err = pcall(bad.change, bad, q, "b")
            assert(not ok and tostring(err):find("boom"), "the exit's own error comes through: " .. tostring(err))
            assert(q.state == "a", "a failed exit leaves the owner where it was")
            bad.states.a.exit = nil
            bad:change(q, "b")
            assert(q.state == "b", "no guard left behind")
            "#,
        );
    }

    /// Every mistake raises at the game's own line, naming the call and
    /// the state; an unknown name lists the states the machine has.
    #[test]
    fn state_machine_mistakes_raise_at_the_calling_line() {
        let m = "local m = util.state_machine({ ground = {}, air = {} });";
        let r = "local r = util.state_machine({ \
                 ground = { update = function(_, v) return v end }, \
                 pick = { enter = function(_, _, v) return v end }, \
                 }, { field = 'move' });";
        let cases: Vec<(String, &str)> = vec![
            (
                format!("{m} m:change({{}}, 'jump')"),
                r#"util.state_machine:change: no state named "jump" (have: air, ground)"#,
            ),
            (
                format!("{m} m:update({{}}, 1)"),
                r#"util.state_machine:update: the owner has no state in field "state" yet: call change first"#,
            ),
            (
                format!("{r} r:draw({{}})"),
                r#"util.state_machine:draw: the owner has no state in field "move" yet: call change first"#,
            ),
            (
                format!("{m} m:update({{ state = 'jump' }})"),
                r#"util.state_machine:update: no state named "jump" (have: air, ground)"#,
            ),
            (
                format!("{m} m:draw({{ state = 'jump' }})"),
                r#"util.state_machine:draw: no state named "jump" (have: air, ground)"#,
            ),
            (
                format!("{r} local p = {{}}; r:change(p, 'ground'); r:update(p, 'grnd')"),
                r#"util.state_machine:update: ground.update returned "grnd", not a state name (have: ground, pick)"#,
            ),
            (
                format!("{r} local p = {{}}; r:change(p, 'ground'); r:update(p, true)"),
                r#"util.state_machine:update: ground.update returned true, not a state name (have: ground, pick)"#,
            ),
            (
                format!("{r} r:change({{}}, 'pick', 7)"),
                r#"util.state_machine:change: pick.enter returned 7, not a state name (have: ground, pick)"#,
            ),
            (
                "local c = util.state_machine({ ping = { enter = function() return 'pong' end }, \
                 pong = { enter = function() return 'ping' end } }); c:change({}, 'ping')"
                    .into(),
                r#"util.state_machine:change: more than 16 changes in a row from "ping" (an enter keeps returning another state)"#,
            ),
            (
                // The change inside the exit raises at its own line in the
                // game, which is line 1 here too.
                "local e; e = util.state_machine({ a = { exit = function(o) e:change(o, 'c') end }, \
                 b = {}, c = {} }); local p = {}; e:change(p, 'a'); e:change(p, 'b')"
                    .into(),
                "util.state_machine:change: can't change state from inside an exit (a.exit, changing to b)",
            ),
            (
                "util.state_machine()".into(),
                "util.state_machine: states must be a table of states by name, got nil",
            ),
            (
                "util.state_machine({ [1] = {} })".into(),
                "util.state_machine: state names must be strings, got number",
            ),
            (
                "util.state_machine({ idle = true })".into(),
                r#"util.state_machine: state "idle" must be a table, got boolean"#,
            ),
            (
                "util.state_machine({ idle = { udpate = function() end } })".into(),
                "util.state_machine: idle.udpate is not a state callback (enter, exit, update, draw)",
            ),
            (
                "util.state_machine({ idle = { update = 1 } })".into(),
                "util.state_machine: idle.update must be a function, got number",
            ),
            (
                "util.state_machine({}, 'move')".into(),
                "util.state_machine: opts must be a table, got string",
            ),
            (
                "util.state_machine({}, { field = 1 })".into(),
                "util.state_machine: opts.field must be a string, got number",
            ),
            (
                "util.state_machine({}, { feild = 'move' })".into(),
                "util.state_machine: opts.feild is not an option (field)",
            ),
            (
                format!("{m} m:change(nil, 'air')"),
                "util.state_machine:change: owner must be a table, got nil",
            ),
            (
                format!("{m} m:update('p')"),
                "util.state_machine:update: owner must be a table, got string",
            ),
            (
                format!("{m} m:draw(1)"),
                "util.state_machine:draw: owner must be a table, got number",
            ),
            (
                format!("{m} m:current(true)"),
                "util.state_machine:current: owner must be a table, got boolean",
            ),
            (
                format!("{m} m.change({{}}, 'air')"),
                "util.state_machine:change: call it with a colon, machine:change(...)",
            ),
        ];
        let cases: Vec<(&str, &str)> = cases.iter().map(|(s, e)| (s.as_str(), *e)).collect();
        assert_errors_at_game_line(&cases);
    }

    #[test]
    fn grid_splits_bounds_into_row_major_cells_with_gaps() {
        run_util_lua(
            "grid",
            r#"
            local cells = util.grid({ x = 10, y = 20, w = 100, h = 50 }, 3, 2, { gap = 5 })
            assert(#cells == 6, "6 cells, got " .. #cells)
            rect_eq(cells[1], 10, 20, 30, 22, "row 1 col 1")
            rect_eq(cells[2], 45, 20, 30, 22, "row 1 col 2")
            rect_eq(cells[3], 80, 20, 30, 22, "row 1 col 3")
            rect_eq(cells[4], 10, 47, 30, 23, "row 2 col 1")
            rect_eq(cells[6], 80, 47, 30, 23, "row 2 col 3")
            "#,
        );
    }

    /// Space that doesn't divide evenly is spread one pixel at a time,
    /// so every cell stays whole pixels and the grid fills its bounds.
    #[test]
    fn grid_spreads_leftover_pixels_and_fills_its_bounds() {
        run_util_lua(
            "grid uneven",
            r#"
            local cells = util.grid({ x = 0, y = 0, w = 10, h = 7 }, 3, 1)
            rect_eq(cells[1], 0, 0, 3, 7, "col 1")
            rect_eq(cells[2], 3, 0, 3, 7, "col 2")
            rect_eq(cells[3], 6, 0, 4, 7, "col 3")
            local last = util.grid({ x = 3, y = 4, w = 101, h = 33 }, 4, 3, { gap = 2 })[12]
            assert(last.x + last.w == 104 and last.y + last.h == 37,
              "last cell ends at the bounds' corner")
            "#,
        );
    }

    #[test]
    fn grid_takes_separate_column_and_row_gaps() {
        run_util_lua(
            "grid gap_x gap_y",
            r#"
            local cells = util.grid({ x = 0, y = 0, w = 22, h = 22 }, 2, 2,
              { gap = 9, gap_x = 2, gap_y = 0 })
            rect_eq(cells[1], 0, 0, 10, 11, "top left")
            rect_eq(cells[4], 12, 11, 10, 11, "bottom right")
            "#,
        );
    }

    /// Gaps that use up the whole bounds leave zero-size cells; any
    /// more is an error rather than cells of negative size.
    #[test]
    fn grid_allows_gaps_that_exactly_fill_its_bounds() {
        run_util_lua(
            "grid full gaps",
            r#"
            local cells = util.grid({ x = 0, y = 0, w = 10, h = 4 }, 3, 1, { gap = 5 })
            rect_eq(cells[1], 0, 0, 0, 4, "first")
            rect_eq(cells[3], 10, 0, 0, 4, "last")
            "#,
        );
    }

    #[test]
    fn vstack_stacks_uneven_items_down_with_a_gap() {
        run_util_lua(
            "vstack",
            r#"
            local r = util.vstack({ x = 10, y = 20, w = 80, h = 200 },
              { { w = 40, h = 10 }, { w = 60, h = 30 }, 12 }, { gap = 4 })
            assert(#r == 3, "3 rects, got " .. #r)
            rect_eq(r[1], 10, 20, 40, 10, "first")
            rect_eq(r[2], 10, 34, 60, 30, "second")
            rect_eq(r[3], 10, 68, 80, 12, "a bare number fills the width")
            "#,
        );
    }

    #[test]
    fn hstack_stacks_uneven_items_across_with_a_gap() {
        run_util_lua(
            "hstack",
            r#"
            local r = util.hstack({ x = 10, y = 20, w = 200, h = 16 },
              { { w = 30, h = 8 }, 20 }, { gap = 3 })
            rect_eq(r[1], 10, 20, 30, 8, "first")
            rect_eq(r[2], 43, 20, 20, 16, "a bare number fills the height")
            "#,
        );
    }

    /// `align` places items across the stack, `justify` places the whole
    /// stack along it; both centre by rounding down to whole pixels.
    #[test]
    fn stacks_align_items_and_justify_the_stack() {
        run_util_lua(
            "stack alignment",
            r#"
            local b = { x = 0, y = 0, w = 100, h = 101 }
            local items = { { w = 20, h = 10 }, { w = 51, h = 20 } }
            local c = util.vstack(b, items, { gap = 5, align = "center", justify = "center" })
            rect_eq(c[1], 40, 33, 20, 10, "centred first")
            rect_eq(c[2], 24, 48, 51, 20, "centred second")
            local e = util.vstack(b, items, { gap = 5, align = "end", justify = "end" })
            rect_eq(e[1], 80, 66, 20, 10, "end first")
            rect_eq(e[2], 49, 81, 51, 20, "end second")
            local h = util.hstack({ x = 5, y = 5, w = 50, h = 30 },
              { { w = 10, h = 10 } }, { align = "end", justify = "center" })
            rect_eq(h[1], 25, 25, 10, 10, "hstack end + center")
            "#,
        );
    }

    /// Layout returns fresh tables: neither the bounds nor the size
    /// tables come back, so editing a result can't change the input.
    #[test]
    fn layout_helpers_return_new_rect_tables() {
        run_util_lua(
            "layout fresh tables",
            r#"
            local b = { x = 0, y = 0, w = 10, h = 10 }
            local size = { w = 4, h = 4 }
            assert(util.grid(b, 1, 1)[1] ~= b, "grid returned its bounds")
            assert(util.vstack(b, { size })[1] ~= size, "vstack returned its item")
            assert(#util.hstack(b, {}) == 0, "empty stack")
            "#,
        );
    }

    /// Bad layout arguments raise at the game's line with a message
    /// naming the argument.
    #[test]
    fn layout_helpers_reject_bad_arguments_at_the_calling_line() {
        let b = "{ x = 0, y = 0, w = 10, h = 10 }";
        let cases: Vec<(String, &str)> = vec![
            (
                "util.grid({ x = 0, y = 0, w = 10 }, 2, 2)".into(),
                "util.grid: arg 1 table missing or non-numeric field 'h'",
            ),
            (
                format!("util.grid({b}, 0, 2)"),
                "util.grid: cols must be a whole number above 0, got 0",
            ),
            (
                format!("util.grid({b}, 2, 1.5)"),
                "util.grid: rows must be a whole number above 0, got 1.5",
            ),
            (
                format!("util.grid({b}, 2, 2, {{ gap = -1 }})"),
                "util.grid: gap must be 0 or more, got -1",
            ),
            (
                format!("util.grid({b}, 2, 2, {{ gap_y = 'wide' }})"),
                "util.grid: gap_y must be a number, got string",
            ),
            (
                format!("util.grid({b}, 2, 2, 3)"),
                "util.grid: arg 4 must be a table, got number",
            ),
            (
                format!("util.grid({b}, 5, 1, {{ gap = 3 }})"),
                "util.grid: 5 columns with gaps of 3 don't fit in a width of 10",
            ),
            (
                format!("util.grid({b}, 1, 3, {{ gap_y = 6 }})"),
                "util.grid: 3 rows with gaps of 6 don't fit in a height of 10",
            ),
            (
                format!("util.vstack({b}, 'tall')"),
                "util.vstack: arg 2 must be a table, got string",
            ),
            (
                format!("util.vstack({b}, {{ 4, 'x' }})"),
                "util.vstack: sizes[2] must be a table, got string",
            ),
            (
                format!("util.vstack({b}, {{}}, {{ gap = true }})"),
                "util.vstack: gap must be a number, got boolean",
            ),
            (
                format!("util.vstack({b}, {{}}, 'loose')"),
                "util.vstack: arg 3 must be a table, got string",
            ),
            (
                format!("util.hstack({b}, {{ {{ w = 4 }} }})"),
                "util.hstack: sizes[1] table missing or non-numeric field 'h'",
            ),
            (
                format!("util.hstack({b}, {{ -2 }})"),
                "util.hstack: sizes[1] must be 0 or more, got -2",
            ),
            (
                format!("util.hstack({b}, {{ {{ w = -5, h = 4 }} }})"),
                "util.hstack: sizes[1].w must be 0 or more, got -5",
            ),
            (
                format!("util.vstack({b}, {{ {{ w = -5, h = 4 }} }})"),
                "util.vstack: sizes[1].w must be 0 or more, got -5",
            ),
            (
                format!("util.vstack({b}, {{}}, {{ align = 'middle' }})"),
                "util.vstack: align must be \"start\", \"center\" or \"end\", got middle",
            ),
            (
                format!("util.hstack({b}, {{}}, {{ justify = 1 }})"),
                "util.hstack: justify must be \"start\", \"center\" or \"end\", got 1",
            ),
        ];
        let cases: Vec<(&str, &str)> = cases.iter().map(|(s, e)| (s.as_str(), *e)).collect();
        assert_errors_at_game_line(&cases);
    }

    #[test]
    fn util_remap_maps_between_ranges() {
        let lua = Lua::new();
        setup_api_lua55(&lua);
        let v: f64 = lua
            .load("return util.remap(128, 0, 256, 0, 100)")
            .eval()
            .unwrap();
        assert_eq!(v, 50.0);
        let v: f64 = lua
            .load("return util.remap(0, -1, 1, 0, 1)")
            .eval()
            .unwrap();
        assert_eq!(v, 0.5);
    }

    /// Multiplying by slot 0 (`COLOR_TRUE_WHITE`, pure 255/255/255) is the
    /// only no-op tint; `COLOR_WHITE` is the palette's off-white.
    #[test]
    fn tint_docs_name_true_white_as_no_tint() {
        let meta = meta_nekomata_lua();
        let tint_lines: Vec<&str> = meta
            .lines()
            .filter(|l| l.starts_with("---@param tint"))
            .collect();
        assert!(!tint_lines.is_empty());
        for line in tint_lines {
            assert!(
                line.contains("`gfx.COLOR_TRUE_WHITE` for none"),
                "tint doc should name COLOR_TRUE_WHITE: {line}"
            );
        }
    }

    #[test]
    fn synth_constants_parity_with_meta_nekomata_lua() {
        let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        let meta_path = std::path::Path::new(&manifest_dir).join("meta/nekomata.lua");
        let content = std::fs::read_to_string(&meta_path).unwrap();

        let mut found_waveforms = std::collections::HashMap::new();
        let mut found_shapes = std::collections::HashMap::new();
        let mut found_models = std::collections::HashMap::new();
        let model_names: Vec<&str> = crate::plaits::Model::LUA_CONSTS
            .iter()
            .map(|(name, _)| *name)
            .collect();

        for line in content.lines() {
            if let Some((key, val)) = line
                .trim()
                .strip_prefix("synth.")
                .and_then(|rest| rest.split_once(" = "))
                .and_then(|(k, v)| v.parse::<i32>().ok().map(|n| (k, n)))
            {
                let waveform_names = ["SINE", "SAW", "SQUARE", "NOISE", "TRIANGLE"];
                let shape_names = ["AHD", "ADSR", "DRUM"];

                if waveform_names.contains(&key) {
                    found_waveforms.insert(key.to_string(), val);
                } else if shape_names.contains(&key) {
                    found_shapes.insert(key.to_string(), val);
                } else if model_names.contains(&key) {
                    found_models.insert(key.to_string(), val);
                }
            }
        }

        for (name, _) in crate::audio_engine::RETIRED_WAVEFORMS {
            assert!(
                !found_waveforms.contains_key(name),
                "meta/nekomata.lua still declares the retired synth.{name}"
            );
        }

        for (name, value, _) in ModShape::LUA_CONSTS {
            assert!(
                found_shapes.contains_key(*name),
                "meta/nekomata.lua missing synth.{} = ...",
                name
            );
            assert_eq!(
                found_shapes[*name], *value,
                "synth.{} mismatch: meta/nekomata.lua says {}, Rust says {}",
                name, found_shapes[*name], value
            );
        }

        for (name, value) in crate::plaits::Model::LUA_CONSTS {
            assert_eq!(
                found_models.get(*name),
                Some(value),
                "meta/nekomata.lua must say synth.{name} = {value}"
            );
        }

        let declared = |name: &str| {
            content.lines().find_map(|l| {
                l.trim()
                    .strip_prefix(&format!("synth.{name} = "))
                    .and_then(|v| v.parse::<i32>().ok())
            })
        };
        for (name, value, _) in crate::modulator::ModDest::LUA_CONSTS {
            assert_eq!(
                declared(name),
                Some(*value),
                "meta/nekomata.lua must say synth.{name} = {value}"
            );
        }
        for (name, value, _) in crate::modulator::LfoShape::LUA_CONSTS {
            assert_eq!(
                declared(name),
                Some(*value),
                "meta/nekomata.lua must say synth.{name} = {value}"
            );
        }
        for (name, value, _) in crate::modulator::LFO_SYNC_CONSTS {
            assert_eq!(
                declared(name),
                Some(*value),
                "meta/nekomata.lua must say synth.{name} = {value}"
            );
        }
        for (name, value) in crate::plaits::FilterType::LUA_CONSTS {
            assert_eq!(
                declared(name),
                Some(*value),
                "meta/nekomata.lua must say synth.{name} = {value}"
            );
        }
        for (name, value, _) in crate::sample::PlayMode::LUA_CONSTS {
            assert_eq!(
                declared(name),
                Some(*value),
                "meta/nekomata.lua must say synth.{name} = {value}"
            );
        }

        assert_eq!(
            found_shapes.len(),
            ModShape::LUA_CONSTS.len(),
            "extra shapes in meta/nekomata.lua not in ModShape::LUA_CONSTS"
        );
    }

    /// A retired waveform constant raises from Lua (never a Rust `Err`
    /// out of a raw callback, #103) at the game's line, naming the
    /// migration; an unknown key still reads as nil.
    #[test]
    fn retired_waveform_constant_raises_from_lua_at_the_calling_line() {
        let lua = Lua::new();
        setup_api(&lua, false, LuaVm::Lua55).unwrap();
        let index: LuaFunction = lua
            .load("return getmetatable(synth).__index")
            .eval()
            .unwrap();
        assert_eq!(
            index.info().what,
            "Lua",
            "the __index metamethod must be Lua code"
        );
        let err = lua
            .load("local _ = 0\nlocal w = synth.SAW")
            .set_name("=main.lua")
            .exec()
            .expect_err("synth.SAW must raise")
            .to_string();
        assert!(err.contains("main.lua:2: synth.SAW is gone"), "{err}");
        assert!(err.contains("nekomata migrate"), "{err}");
        let unknown: bool = lua.load("return synth.NOT_A_THING == nil").eval().unwrap();
        assert!(unknown);
    }

    #[test]
    fn synth_forever_is_an_endless_hold() {
        let lua = Lua::new();
        setup_api(&lua, false, LuaVm::Lua55).unwrap();
        let forever: bool = lua
            .load("return synth.FOREVER == math.huge")
            .eval()
            .unwrap();
        assert!(forever);
    }

    /// `gfx.camera` takes two numbers or none. One argument or a
    /// non-number fails at the game's calling line instead of quietly
    /// resetting the Camera, and a good call returns what the engine side
    /// returns (the previous offset).
    #[test]
    fn gfx_camera_takes_x_and_y_or_nothing_and_rejects_the_rest() {
        let lua = Lua::new();
        install_wrap_helper(&lua).unwrap();
        let raw = lua
            .create_function(|lua, (x, y): (Option<f64>, Option<f64>)| {
                lua.globals().set("Got", format!("{x:?} {y:?}"))?;
                Ok((7, -3))
            })
            .unwrap();
        let camera = gfx_camera_binding(&lua, raw).unwrap();
        lua.globals().set("camera", camera).unwrap();

        let (px, py, got): (i32, i32, String) = lua
            .load("local x, y = camera(1.5, 2); return x, y, Got")
            .eval()
            .unwrap();
        assert_eq!((px, py, got.as_str()), (7, -3, "Some(1.5) Some(2.0)"));
        let got: String = lua.load("camera(); return Got").eval().unwrap();
        assert_eq!(got, "None None", "no arguments resets");

        for (call, expect) in [
            ("camera(5)", "main.lua:2: gfx.camera: pass both x and y"),
            (
                "camera(nil, 5)",
                "main.lua:2: gfx.camera: pass both x and y",
            ),
            (
                "camera('a', 5)",
                "main.lua:2: bad argument #1 to 'gfx.camera'",
            ),
            (
                "camera(5, {})",
                "main.lua:2: bad argument #2 to 'gfx.camera'",
            ),
        ] {
            let err = lua
                .load(format!("local _ = 0\n{call}"))
                .set_name("=main.lua")
                .exec()
                .expect_err(call)
                .to_string();
            assert!(err.contains(expect), "{call}: {err}");
        }
    }
}

#[cfg(test)]
pub(crate) mod validator_table;

mod anim_lua;
#[cfg(test)]
mod anim_tests;
pub(crate) mod draw_fns;
pub(crate) mod engine;
