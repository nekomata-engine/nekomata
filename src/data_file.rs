//! Plain-data Lua files the engine reads at load: the **cell edits**
//! (`sprites/edits.lua`), the **palette edits** (`palette/edits.lua`) and
//! the **spaces** (`sends.lua`, `sends/<name>.lua`).
//! Each runs in an empty Lua state, with none of Lua's own functions and a
//! bound on its work and its memory, and must return a table. The language
//! server reads them too, also in a folder the developer doesn't trust, so a
//! file must not be able to reach anything, or end the process.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// How often a file may reach [`crate::lua_limit::LIMIT_EVERY`] Lua
/// instructions before it counts as stuck.
const MAX_STEPS: u32 = 100;
/// How long it may take, for a file whose every step is slow.
const MAX_TIME: Duration = Duration::from_secs(5);
const TOO_LONG: &str = "it runs too long";

/// How much memory running a file may take, far more than the table of any
/// real one: 20,000 edited cells take 6 MB, or 14 MB on LuaJIT.
const MAX_MEMORY: usize = 64 * 1024 * 1024;
const TOO_MUCH_MEMORY: &str = "it uses too much memory";

/// Runs `text` (named `file` in its errors) and hands the table it
/// returns to `read`. An error means the file as a whole doesn't read:
/// it fails to run, runs too long, uses too much memory, or returns
/// something else.
pub(crate) fn read_table<R>(
    file: &str,
    text: &str,
    read: impl FnOnce(mlua::Table) -> Result<R, String>,
) -> Result<R, String> {
    // SAFETY: `debug`, which `limit` needs, is out of the file's reach
    // before the file runs, with everything else.
    let lua = unsafe { mlua::Lua::unsafe_new_with(mlua::StdLib::DEBUG, mlua::LuaOptions::new()) };
    let stuck = Rc::new(Cell::new(false));
    let attempt = prepare(&lua, stuck.clone()).map_err(|e| e.to_string())?;
    let file = compile(&lua, file, text).map_err(|e| e.to_string())?;

    let set_limit = |bytes| lua.set_memory_limit(bytes).map_err(|e| e.to_string());
    set_limit(lua.used_memory() + MAX_MEMORY)?;
    let result = attempt.call::<(bool, mlua::Value)>(file);
    set_limit(0)?;
    match result {
        Ok((true, mlua::Value::Table(root))) => read(root),
        Ok((true, _)) => Err("it doesn't return a table".into()),
        _ if stuck.get() => Err(TOO_LONG.into()),
        // Lua's own text for it, the same on both Lua VMs.
        Ok((false, mlua::Value::String(e))) if e == "not enough memory" => {
            Err(TOO_MUCH_MEMORY.into())
        }
        Ok((false, e)) => Err(e.to_string().unwrap_or_else(|e| e.to_string())),
        Err(e) => Err(e.to_string()),
    }
}

/// Readies `lua` for a file: limits how long it runs, which sets `stuck`,
/// and takes every global away. Returns Lua's `pcall`, to run the file with.
/// mlua's own calls build a traceback for an error, in a Rust function, and
/// one that doesn't fit in the memory that is left would raise a second error
/// out of it, which ends the process (see [`crate::lua_limit::limit`]).
/// `pcall` needs no memory.
fn prepare(lua: &mlua::Lua, stuck: Rc<Cell<bool>>) -> mlua::Result<mlua::Function> {
    let started = Instant::now();
    let steps = Cell::new(0u32);
    crate::lua_limit::limit(lua, TOO_LONG, move || {
        steps.set(steps.get() + 1);
        let passed = steps.get() > MAX_STEPS || started.elapsed() > MAX_TIME;
        stuck.set(stuck.get() || passed);
        passed
    })?;
    // The hook's first call allocates what mlua keeps for its errors: have
    // it now, while there is memory for sure.
    lua.load(format!(
        "for _ = 1, {} do end",
        2 * crate::lua_limit::LIMIT_EVERY
    ))
    .exec()?;
    let globals = lua.globals();
    let pcall = globals.raw_get("pcall")?;
    let names: Vec<mlua::Value> = globals
        .pairs()
        .map(|pair| pair.map(|(name, _): (_, mlua::Value)| name))
        .collect::<mlua::Result<_>>()?;
    for name in names {
        globals.raw_remove(name)?;
    }
    Ok(pcall)
}

/// `text` as a function: an expression, or statements that return a value.
/// Never bytecode, which could do anything.
fn compile(lua: &mlua::Lua, file: &str, text: &str) -> mlua::Result<mlua::Function> {
    let compile = |text: &str| {
        lua.load(text)
            .set_name(format!("={file}"))
            .set_mode(mlua::ChunkMode::Text)
            .into_function()
    };
    compile(&format!("return {text}")).or_else(|_| compile(text))
}

/// An integer value, from a Lua integer or a whole float.
pub(crate) fn integer(value: &mlua::Value) -> Option<i64> {
    match value {
        mlua::Value::Integer(i) => Some(*i),
        mlua::Value::Number(n) if n.fract() == 0.0 => Some(*n as i64),
        _ => None,
    }
}

/// A table key as warnings name it.
pub(crate) fn key_name(key: &mlua::Value) -> String {
    match key {
        mlua::Value::String(s) => crate::font::drawable(s.to_string_lossy()),
        mlua::Value::Integer(i) => format!("[{i}]"),
        other => format!("[{}]", other.type_name()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error_of(text: &str) -> String {
        read_table("edits.lua", text, |_| Ok(())).unwrap_err()
    }

    #[test]
    fn a_file_gives_its_table_as_statements_or_as_an_expression() {
        for text in [
            "local n = 3\nreturn { n = n }",
            "{ n = 3 }",
            "return { n = 3 } -- end",
        ] {
            let n = read_table("edits.lua", text, |root| {
                root.get::<i64>("n").map_err(|e| e.to_string())
            });
            assert_eq!(n, Ok(3), "{text}");
        }
    }

    #[test]
    fn a_large_file_stays_under_the_limits() {
        let cell = "{ flip_x = true, turns = 1, remap = { [1] = 2, [3] = 4 } },\n";
        let text = format!("return {{\n{}}}", cell.repeat(20_000));
        let cells = read_table("edits.lua", &text, |root| Ok(root.raw_len()));
        assert_eq!(cells, Ok(20_000));
    }

    #[test]
    fn a_file_can_call_none_of_luas_functions() {
        for name in ["print", "dofile", "loadfile", "load", "debug", "_G", "jit"] {
            let text = format!("if {name} == nil then return {{}} end");
            assert_eq!(read_table("edits.lua", &text, |_| Ok(())), Ok(()), "{name}");
        }
    }

    #[test]
    fn bytecode_is_not_run() {
        let error = error_of("\u{1b}Lua");
        assert!(error.contains("binary chunk"), "{error}");
    }

    #[test]
    fn a_failing_file_says_where() {
        let error = error_of("local x\nreturn { x.y }");
        assert!(error.contains("edits.lua:2:"), "{error}");
    }

    #[test]
    fn a_file_that_never_ends_or_grows_without_end_is_an_error() {
        assert_eq!(error_of("while true do end"), TOO_LONG);
        let doubled = "local s = 'x' while true do s = s .. s end";
        assert_eq!(error_of(doubled), TOO_MUCH_MEMORY);
    }

    #[test]
    fn a_key_with_a_zero_byte_is_named_with_a_replacement_character() {
        let lua = mlua::Lua::new();
        let key = mlua::Value::String(lua.create_string("a\0b").unwrap());
        assert_eq!(key_name(&key), "a\u{fffd}b");
    }
}
