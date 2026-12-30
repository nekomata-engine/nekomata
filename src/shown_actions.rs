//! Which actions the pause menu's input screens show, and what each is
//! called there: every action under its own name, unless the game picks
//! with `_config().action_names`. A mistake is reported and skipped, as in
//! [`crate::default_bindings`].

use crate::bindings::PerAction;
use crate::config::describe;
use crate::default_bindings::action_table;
use crate::input::{ACTION_NAMES, MENU_ACTIONS};
use mlua::prelude::*;
use std::borrow::Cow;

/// The actions Configure Keys, Configure Gamepad and the Input Tester
/// show. Actions are counted from 0 here, as in [`ACTION_NAMES`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownActions {
    /// What each action is called; `None` hides it.
    names: PerAction<Cow<'static, str>>,
}

impl Default for ShownActions {
    /// Every action under its own name.
    fn default() -> Self {
        Self {
            names: ACTION_NAMES.map(|name| Some(name.into())),
        }
    }
}

impl ShownActions {
    /// Reads `action_names` of `_config()`'s table, telling `report` about
    /// each mistake.
    pub fn read(tbl: &LuaTable, report: &mut dyn FnMut(String)) -> Self {
        const FIELD: &str = "action_names";
        let own = Self::default();
        let Some(given) = action_table(tbl, FIELD, report) else {
            return own;
        };
        let mut names = own.names;
        for (id, (slot, action)) in (1u32..).zip(names.iter_mut().zip(ACTION_NAMES)) {
            match given.get::<LuaValue>(action).unwrap_or(LuaValue::Nil) {
                LuaValue::Nil if MENU_ACTIONS.contains(&id) => {}
                LuaValue::Nil => *slot = None,
                // The game means the action to be shown, so a bad name
                // leaves it its own.
                value => match line_of_text(&value) {
                    Some(name) => *slot = Some(name.into()),
                    None => report(format!(
                        "_config: {FIELD}.{action} must be a line of text, like \"Jump\", \
                         got {}, skipped",
                        describe(&value)
                    )),
                },
            }
        }
        Self { names }
    }

    /// The actions shown, in [`ACTION_NAMES`] order, each with its name.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (usize, &str)> {
        self.names
            .iter()
            .enumerate()
            .filter_map(|(i, name)| Some((i, name.as_deref()?)))
    }

    /// The actions a game with `action_names = { names }` shows.
    #[cfg(test)]
    pub fn named(names: &str) -> Self {
        let lua = Lua::new();
        let tbl = lua
            .load(format!("return {{ action_names = {{ {names} }} }}"))
            .eval()
            .unwrap();
        Self::read(&tbl, &mut |mistake| panic!("{mistake}"))
    }

    /// Where `action` comes among the actions shown.
    pub fn position(&self, action: usize) -> usize {
        self.names[..action].iter().flatten().count()
    }

    pub fn shows(&self, action: usize) -> bool {
        self.names[action].is_some()
    }

    /// The first action shown.
    pub fn first(&self) -> usize {
        self.iter().next().map_or(0, |(i, _)| i)
    }

    /// The next action shown after `action`.
    pub fn after(&self, action: usize) -> Option<usize> {
        self.iter().map(|(i, _)| i).find(|i| *i > action)
    }

    /// The last action shown before `action`.
    pub fn before(&self, action: usize) -> Option<usize> {
        self.iter().rev().map(|(i, _)| i).find(|i| *i < action)
    }
}

/// `value` when it is text the menu can draw as a name: not blank, and
/// without line breaks or other control characters.
fn line_of_text(value: &LuaValue) -> Option<String> {
    let LuaValue::String(s) = value else {
        return None;
    };
    let text = s.to_str().ok()?.trim().to_owned();
    (!text.is_empty() && !text.contains(char::is_control)).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    /// The actions shown by a game whose `_config()` returns `fields`, as
    /// `ACTION=name`, and every mistake reported.
    fn shown(fields: &str) -> (Vec<String>, Vec<String>) {
        let lua = Lua::new();
        let tbl = lua.load(format!("return {{ {fields} }}")).eval().unwrap();
        let mut mistakes = Vec::new();
        let shown = ShownActions::read(&tbl, &mut |msg| mistakes.push(msg));
        let shown = shown
            .iter()
            .map(|(i, name)| format!("{}={name}", ACTION_NAMES[i]))
            .collect();
        (shown, mistakes)
    }

    fn every_action() -> Vec<String> {
        ACTION_NAMES.map(|name| format!("{name}={name}")).to_vec()
    }

    #[test]
    fn a_game_without_the_field_shows_every_action_under_its_own_name() {
        assert_eq!(shown(""), (every_action(), vec![]));
    }

    #[test]
    fn a_game_shows_the_actions_it_names_and_the_two_the_menu_needs() {
        let (actions, mistakes) =
            shown(r#"action_names = { R1 = "Right arm", L1 = "Bras gauche é", BTN1 = "Start" }"#);
        assert_eq!(
            actions,
            [
                "BTN1=Start",
                "BTN2=BTN2",
                "L1=Bras gauche é",
                "R1=Right arm"
            ]
        );
        assert_eq!(mistakes, [""; 0]);
        assert_eq!(shown("action_names = {}").0, ["BTN1=BTN1", "BTN2=BTN2"]);
    }

    #[test]
    fn a_field_that_is_not_a_table_is_reported_and_every_action_shows() {
        let (actions, mistakes) = shown(r#"action_names = "Jump""#);
        assert_eq!(actions, every_action());
        assert_eq!(
            mistakes,
            ["_config: action_names must be a table like { BTN1 = … }, got string"]
        );
    }

    #[test]
    fn an_unknown_action_is_reported_and_the_rest_applies() {
        let (actions, mistakes) = shown(r#"action_names = { FIRE = "Fire", BTN1 = "Jump" }"#);
        assert_eq!(actions, ["BTN1=Jump", "BTN2=BTN2"]);
        assert_eq!(mistakes.len(), 1);
        assert!(
            mistakes[0].contains("action_names names \"FIRE\""),
            "{mistakes:?}"
        );
    }

    /// The game meant the action to be shown, so a bad name costs it only
    /// the name.
    #[test]
    fn a_name_that_is_not_a_line_of_text_is_reported_and_the_action_keeps_its_own() {
        for bad in [
            "5",
            "true",
            "{}",
            r#""""#,
            r#"" ""#,
            r#""Left\narm""#,
            r#""a\0b""#,
        ] {
            let (actions, mistakes) = shown(&format!("action_names = {{ L1 = {bad} }}"));
            assert_eq!(actions, ["BTN1=BTN1", "BTN2=BTN2", "L1=L1"], "{bad}");
            assert_eq!(mistakes.len(), 1, "{bad}");
            assert!(
                mistakes[0].starts_with("_config: action_names.L1 must be"),
                "{mistakes:?}"
            );
        }
    }

    #[test]
    fn config_carries_the_names_and_the_last_mistake() {
        let lua = Lua::new();
        lua.load(r#"function _config() return { action_names = { L1 = "Left arm", L2 = 5 } } end"#)
            .exec()
            .unwrap();
        let mut err = None;
        let config = Config::read_from_lua(&lua, Some(&mut err));
        assert!(
            config
                .shown_actions
                .iter()
                .any(|(_, name)| name == "Left arm")
        );
        assert!(err.unwrap().contains("action_names.L2"));
    }

    /// The annotations list the actions by hand.
    #[test]
    fn the_annotations_list_every_action_a_game_can_name() {
        let meta = include_str!("../meta/nekomata.lua");
        let body = meta
            .split("---@class Nekomata.ActionNames\n")
            .nth(1)
            .expect("the class");
        let fields: Vec<&str> = body
            .lines()
            .map_while(|l| l.strip_prefix("---@field ")?.split('?').next())
            .collect();
        assert_eq!(fields, ACTION_NAMES);
    }
}
