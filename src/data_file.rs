//! Plain-data Lua files the engine reads at load: the **cell edits**
//! (`sprites/edits.lua`) and the **palette edits** (`palette/edits.lua`).
//! Each runs in an empty Lua state, with no standard library and a bound
//! on its work, and must return a table.

/// Lua instructions a file may run before it counts as stuck, in steps
/// of [`HOOK_STEP`].
const HOOK_STEP: u32 = 10_000;
const MAX_HOOK_STEPS: u32 = 100;

/// Runs `text` (named `file` in its errors) and hands the table it
/// returns to `read`. An error means the file as a whole doesn't read:
/// it fails to run, runs too long, or returns something else.
pub(crate) fn read_table<R>(
    file: &str,
    text: &str,
    read: impl FnOnce(mlua::Table) -> Result<R, String>,
) -> Result<R, String> {
    let lua = mlua::Lua::new_with(mlua::StdLib::NONE, mlua::LuaOptions::new())
        .map_err(|e| e.to_string())?;
    let steps = std::cell::Cell::new(0u32);
    lua.set_hook(
        mlua::HookTriggers::new().every_nth_instruction(HOOK_STEP),
        move |_, _| {
            steps.set(steps.get() + 1);
            if steps.get() > MAX_HOOK_STEPS {
                Err(mlua::Error::runtime("it runs too long"))
            } else {
                Ok(mlua::VmState::Continue)
            }
        },
    )
    .map_err(|e| e.to_string())?;
    let value: mlua::Value = lua
        .load(text)
        .set_name(format!("={file}"))
        .eval()
        .map_err(|e| e.to_string())?;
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
