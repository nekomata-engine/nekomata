//! Plain-data Lua files the engine reads at load: the **cell edits**
//! (`sprites/edits.lua`), the **palette edits** (`palette/edits.lua`) and
//! the **spaces** (`sends.lua`, `sends/<name>.lua`).
//! Each runs in an empty Lua state, with no standard library and a bound
//! on its work, and must return a table.

/// How often a file may reach [`crate::lua_limit::LIMIT_EVERY`] Lua
/// instructions before it counts as stuck.
const MAX_STEPS: u32 = 100;
const TOO_LONG: &str = "it runs too long";

/// Runs `text` (named `file` in its errors) and hands the table it
/// returns to `read`. An error means the file as a whole doesn't read:
/// it fails to run, runs too long, or returns something else.
pub(crate) fn read_table<R>(
    file: &str,
    text: &str,
    read: impl FnOnce(mlua::Table) -> Result<R, String>,
) -> Result<R, String> {
    // SAFETY: `debug`, which `limit` needs, is out of the file's reach
    // before the file runs.
    let lua = unsafe { mlua::Lua::unsafe_new_with(mlua::StdLib::DEBUG, mlua::LuaOptions::new()) };
    let steps = std::cell::Cell::new(0u32);
    crate::lua_limit::limit(&lua, TOO_LONG, move || {
        steps.set(steps.get() + 1);
        steps.get() > MAX_STEPS
    })
    .and_then(|()| lua.globals().raw_remove("debug"))
    .map_err(|e| e.to_string())?;
    let value: mlua::Value =
        lua.load(text)
            .set_name(format!("={file}"))
            .eval()
            .map_err(|e| match e.to_string() {
                e if e.contains(TOO_LONG) => TOO_LONG.into(),
                e => e,
            })?;
    let mlua::Value::Table(root) = value else {
        return Err("it doesn't return a table".into());
    };
    read(root)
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
        mlua::Value::String(s) => s.to_string_lossy(),
        mlua::Value::Integer(i) => format!("[{i}]"),
        other => format!("[{}]", other.type_name()),
    }
}
