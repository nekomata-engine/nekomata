//! The restricted file loader (ADR 0014): runs a patch or pattern file in a
//! Lua environment that holds only the `synth` constants and a `require`
//! that resolves `patches.<name>`, and turns what the file returns into
//! plain [`Data`]. Anything else (another global, a function value, a
//! runaway loop) becomes a reason string, never a crash, so an editor can
//! open the file read-only.

use mlua::{HookTriggers, Lua, LuaOptions, StdLib, Table, Value};
use std::cell::RefCell;
use std::rc::Rc;

/// What a file returned, as plain data. A table keeps its entries in the
/// order Lua's `next` gave them; callers that care about order (saving)
/// impose their own.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Data {
    Bool(bool),
    Int(i64),
    Num(f64),
    Str(String),
    Table(Vec<(Data, Data)>),
    /// `require("patches.<name>")`: a link to a patch file, by name.
    PatchLink(String),
}

/// Instructions a file may run before it is called runaway. Plain data
/// needs a few hundred; this only stops an infinite loop hanging the tools
/// window.
const INSTRUCTION_BUDGET: u32 = 1_000_000;

/// Deepest table nesting accepted (and the guard against a table that
/// contains itself).
const MAX_DEPTH: usize = 16;

/// Runs `text` (a file shown to the user as `chunk_name`) in the restricted
/// environment and returns its value as plain [`Data`], or why it isn't
/// plain data.
pub(crate) fn run(text: &str, chunk_name: &str) -> Result<Data, String> {
    let lua = Lua::new_with(StdLib::NONE, LuaOptions::default())
        .map_err(|e| format!("can't start Lua: {e}"))?;
    // The first refusal raised by our own guards. Lua's error text differs
    // between VMs and carries a traceback, so the reason the user sees is
    // ours whenever we have one.
    let refusal: Rc<RefCell<Option<String>>> = Rc::default();
    let links: Rc<RefCell<Vec<(Table, String)>>> = Rc::default();

    let value = (|| -> mlua::Result<Value> {
        let env = environment(&lua, &refusal, &links)?;
        let budget_refusal = refusal.clone();
        lua.set_hook(
            HookTriggers::new().every_nth_instruction(INSTRUCTION_BUDGET),
            move |_, _| {
                let reason = "it runs too long to be plain data".to_string();
                budget_refusal.borrow_mut().get_or_insert(reason.clone());
                Err(mlua::Error::runtime(reason))
            },
        )?;
        lua.load(text)
            .set_name(format!("@{chunk_name}"))
            .set_environment(env)
            .eval::<Value>()
    })();

    let value = match value {
        Ok(v) => v,
        Err(e) => {
            return Err(refusal
                .borrow_mut()
                .take()
                .unwrap_or_else(|| first_line(&e.to_string())));
        }
    };
    if value.is_nil() {
        return Err("it returns nothing; a file must return a table".into());
    }
    to_data(&value, &links.borrow(), 0)
}

/// The file's whole world: `synth` (constants only) and `require`. Reading
/// any other global, or an unknown `synth` field, records a refusal.
fn environment(
    lua: &Lua,
    refusal: &Rc<RefCell<Option<String>>>,
    links: &Rc<RefCell<Vec<(Table, String)>>>,
) -> mlua::Result<Table> {
    let synth = lua.create_table()?;
    for (name, value, _) in crate::synth::Waveform::LUA_CONSTS {
        synth.set(*name, *value)?;
    }
    for (name, value, _) in crate::modulator::ModShape::LUA_CONSTS {
        synth.set(*name, *value)?;
    }
    let r = refusal.clone();
    synth.set_metatable(Some(refusing_meta(lua, move |key| {
        r.borrow_mut().get_or_insert(format!(
            "it uses `synth.{key}`; only synth constants are allowed"
        ));
    })?))?;

    let env = lua.create_table()?;
    env.set("synth", synth)?;

    let r = refusal.clone();
    let l = links.clone();
    let require = lua.create_function(move |lua, module: String| {
        let Some(name) = module.strip_prefix("patches.").filter(|n| is_patch_name(n)) else {
            let reason =
                format!("it requires \"{module}\"; only require(\"patches.<name>\") is allowed");
            r.borrow_mut().get_or_insert(reason.clone());
            return Err(mlua::Error::runtime(reason));
        };
        let link = lua.create_table()?;
        l.borrow_mut().push((link.clone(), name.to_string()));
        Ok(link)
    })?;
    env.set("require", require)?;

    let r = refusal.clone();
    env.set_metatable(Some(refusing_meta(lua, move |key| {
        r.borrow_mut().get_or_insert(format!(
            "it uses `{key}`; only synth constants and require(\"patches.<name>\") are allowed"
        ));
    })?))?;
    Ok(env)
}

/// A metatable whose `__index` refuses every key (after letting `record`
/// note which) and whose `__newindex` refuses assignment.
fn refusing_meta(lua: &Lua, record: impl Fn(&str) + 'static) -> mlua::Result<Table> {
    let record = Rc::new(record);
    let meta = lua.create_table()?;
    let on_read = record.clone();
    meta.set(
        "__index",
        lua.create_function(move |_, (_, key): (Value, Value)| -> mlua::Result<()> {
            let key = key_name(&key);
            on_read(&key);
            Err(mlua::Error::runtime(format!("`{key}` is not available")))
        })?,
    )?;
    meta.set(
        "__newindex",
        lua.create_function(
            move |_, (_, key, _): (Value, Value, Value)| -> mlua::Result<()> {
                let key = key_name(&key);
                record(&key);
                Err(mlua::Error::runtime(format!("`{key}` can't be set")))
            },
        )?,
    )?;
    Ok(meta)
}

fn key_name(key: &Value) -> String {
    match key {
        Value::String(s) => s.to_string_lossy(),
        other => format!("{other:?}"),
    }
}

/// A patch name as it appears after `patches.`: a plain file stem.
pub(crate) fn is_patch_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn first_line(s: &str) -> String {
    s.lines().next().unwrap_or(s).to_string()
}

fn to_data(value: &Value, links: &[(Table, String)], depth: usize) -> Result<Data, String> {
    Ok(match value {
        Value::Boolean(b) => Data::Bool(*b),
        Value::Integer(i) => Data::Int(*i),
        Value::Number(n) => Data::Num(*n),
        Value::String(s) => Data::Str(s.to_string_lossy()),
        Value::Table(t) => {
            if let Some((_, name)) = links.iter().find(|(link, _)| link == t) {
                return Ok(Data::PatchLink(name.clone()));
            }
            if depth >= MAX_DEPTH {
                return Err("its tables nest too deeply to be plain data".into());
            }
            let mut entries = Vec::new();
            for pair in t.pairs::<Value, Value>() {
                let (k, v) = pair.map_err(|e| first_line(&e.to_string()))?;
                entries.push((
                    to_data(&k, links, depth + 1)?,
                    to_data(&v, links, depth + 1)?,
                ));
            }
            Data::Table(entries)
        }
        other => {
            return Err(format!(
                "it holds a {}, which isn't plain data",
                other.type_name()
            ));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn require_of_a_patch_resolves_to_a_link() {
        let data = run(
            r#"return { bass = require("patches.bass") }"#,
            "patterns/song.lua",
        )
        .unwrap();
        assert_eq!(
            data,
            Data::Table(vec![(
                Data::Str("bass".into()),
                Data::PatchLink("bass".into())
            )])
        );
    }

    #[test]
    fn any_other_global_call_is_refused_with_a_reason() {
        let reason = run(r#"print("hi") return {}"#, "patches/a.lua").unwrap_err();
        assert_eq!(
            reason,
            "it uses `print`; only synth constants and require(\"patches.<name>\") are allowed"
        );
    }

    #[test]
    fn requiring_anything_but_a_patch_is_refused_with_a_reason() {
        let reason = run(r#"return require("player")"#, "patches/a.lua").unwrap_err();
        assert_eq!(
            reason,
            "it requires \"player\"; only require(\"patches.<name>\") is allowed"
        );
    }

    #[test]
    fn calling_the_synth_api_is_refused_with_a_reason() {
        let reason = run(r#"synth.sfx({}) return {}"#, "patches/a.lua").unwrap_err();
        assert_eq!(
            reason,
            "it uses `synth.sfx`; only synth constants are allowed"
        );
    }

    #[test]
    fn synth_constants_are_available() {
        let data = run("return { wave = synth.SQUARE, shape = synth.ADSR }", "p").unwrap();
        let Data::Table(entries) = data else {
            panic!("expected a table, got {data:?}");
        };
        assert!(entries.contains(&(Data::Str("wave".into()), Data::Int(2))));
        assert!(entries.contains(&(Data::Str("shape".into()), Data::Int(1))));
        assert_eq!(entries.len(), 2);
    }

    #[test]
    fn a_function_value_is_not_plain_data() {
        let reason = run("return { f = function() end }", "p").unwrap_err();
        assert_eq!(reason, "it holds a function, which isn't plain data");
    }

    #[test]
    fn a_runaway_loop_is_stopped_with_a_reason() {
        let reason = run("while true do end", "p").unwrap_err();
        assert_eq!(reason, "it runs too long to be plain data");
    }

    #[test]
    fn a_syntax_error_is_a_reason_not_a_crash() {
        assert!(run("return {", "p").is_err());
    }

    #[test]
    fn returning_nothing_is_a_reason() {
        let reason = run("local x = 1", "p").unwrap_err();
        assert_eq!(reason, "it returns nothing; a file must return a table");
    }
}
