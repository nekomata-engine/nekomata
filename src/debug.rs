//! The **debug overlay**: the frame rate plus the named values a game
//! sets with `neko.debug.set(key, value)`.

use crate::api::wrap;
use mlua::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

/// The rows shared between the `neko.debug` closures and the session
/// that draws them.
pub type DebugStore = Rc<RefCell<DebugRows>>;

/// Installs `neko.debug.set(key, value)` and `neko.debug.get(key)`.
/// `set` turns `value` into text the way `gfx.text` does. Both work in
/// every build; only drawing the rows is limited to **dev mode**.
pub fn register_api(lua: &Lua, store: &DebugStore) -> LuaResult<()> {
    let neko: LuaTable = lua.globals().get("neko")?;
    let table = lua.create_table()?;

    let rows = store.clone();
    let set = lua.create_function(move |_, (key, value): (String, LuaValue)| {
        rows.borrow_mut().set(&key, crate::api::text_arg(&value));
        Ok(())
    })?;
    // `value` is optional so `set(key)` records nil, as `set(key, nil)` does.
    table.set(
        "set",
        wrap(lua, set, "neko.debug.set", &["string", "any?"])?,
    )?;

    let rows = store.clone();
    let get =
        lua.create_function(move |_, key: String| Ok(rows.borrow().get(&key).map(str::to_string)))?;
    table.set("get", wrap(lua, get, "neko.debug.get", &["string"])?)?;

    neko.set("debug", table)
}

/// The named values a game has set, in the order each key was first set.
#[derive(Default)]
pub struct DebugRows {
    rows: Vec<(String, String)>,
}

impl DebugRows {
    /// Sets `key`'s text, adding a row at the end the first time.
    pub fn set(&mut self, key: &str, text: String) {
        match self.rows.iter_mut().find(|(k, _)| k == key) {
            Some((_, v)) => *v = text,
            None => self.rows.push((key.to_string(), text)),
        }
    }

    /// Drops every row, as **reset** does.
    pub fn clear(&mut self) {
        self.rows.clear();
    }

    /// The text last set for `key`, if any.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.rows
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// The overlay's text lines, top to bottom: the frame rate, then the
    /// rows, which show only in **dev mode** so a shipped game never
    /// leaks them.
    pub fn overlay_lines(&self, fps: u32, dev: bool) -> Vec<String> {
        let mut lines = vec![format!("FPS: {fps}")];
        if dev {
            lines.extend(
                self.rows
                    .iter()
                    .map(|(k, v)| crate::font::drawable(format!("{k}: {v}"))),
            );
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_show_in_the_order_they_were_first_set() {
        let mut rows = DebugRows::default();
        rows.set("y", "2".into());
        rows.set("x", "1".into());
        assert_eq!(
            rows.overlay_lines(60, true),
            vec!["FPS: 60", "y: 2", "x: 1"]
        );
    }

    #[test]
    fn setting_a_key_again_updates_its_row_in_place() {
        let mut rows = DebugRows::default();
        rows.set("a", "1".into());
        rows.set("b", "2".into());
        rows.set("a", "3".into());
        assert_eq!(
            rows.overlay_lines(30, true),
            vec!["FPS: 30", "a: 3", "b: 2"]
        );
        assert_eq!(rows.get("a"), Some("3"));
    }

    #[test]
    fn rows_are_hidden_outside_dev_mode() {
        let mut rows = DebugRows::default();
        rows.set("x", "1".into());
        assert_eq!(rows.overlay_lines(60, false), vec!["FPS: 60"]);
        assert_eq!(rows.get("x"), Some("1"), "get still works");
    }

    #[test]
    fn a_zero_byte_in_a_row_shows_as_a_replacement_character() {
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        let store = DebugStore::default();
        register_api(&lua, &store).unwrap();
        lua.load(r#"neko.debug.set("a\0b", "c\0d")"#)
            .exec()
            .unwrap();
        assert_eq!(
            store.borrow().overlay_lines(60, true),
            ["FPS: 60", "a\u{fffd}b: c\u{fffd}d"]
        );
    }
}
