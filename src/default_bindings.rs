//! Reads `_config().default_keys` and `default_pad` into the
//! [`DefaultBindings`] a game starts its players on. A mistake is reported
//! and skipped, so the rest of the layout still applies.
//! [`action_table`] is shared with [`crate::shown_actions`].

use crate::bindings::{Bindings, DefaultBindings, PerAction};
use crate::config::describe;
use crate::input::{ACTION_COUNT, ACTION_NAMES, GamepadFamily, MENU_ACTIONS};
use crate::keymap::{self, Keymap};
use crate::pad_map::{self, PadMap};
use mlua::prelude::*;

/// Reads both fields of `_config()`'s table, telling `report` about each
/// mistake. A missing field leaves every action on the engine's bindings.
pub fn read(tbl: &LuaTable, report: &mut dyn FnMut(String)) -> DefaultBindings {
    let game = DefaultBindings {
        keys: KEYS.read(tbl, report),
        buttons: BUTTONS.read(tbl, report),
    };
    report_unbound(&game, report);
    game
}

const KEYS: Field<sola_raylib::prelude::KeyboardKey> = Field {
    name: "default_keys",
    what: "a key players can bind, like \"K\" or \"Space\"",
    parse: keymap::key_from_label,
};

const BUTTONS: Field<sola_raylib::prelude::GamepadButton> = Field {
    name: "default_pad",
    what: "a button players can bind, like \"FaceUp\" or \"L1\"",
    parse: pad_map::button_from_canonical,
};

/// One of the two fields: a table from an action's name to the name the
/// saved remaps give a key or a button.
struct Field<T> {
    name: &'static str,
    /// What a value must be, for the messages.
    what: &'static str,
    parse: fn(&str) -> Option<T>,
}

impl<T: Copy + PartialEq> Field<T> {
    fn read(&self, tbl: &LuaTable, report: &mut dyn FnMut(String)) -> PerAction<T> {
        let mut bound = [None; ACTION_COUNT];
        let field = self.name;
        let Some(layout) = action_table(tbl, field, report) else {
            return bound;
        };
        // In `ACTION_NAMES` order, not Lua's, which changes from run to
        // run: the first of two actions given one key keeps it.
        for (i, action) in ACTION_NAMES.into_iter().enumerate() {
            let value = layout.get::<LuaValue>(action).unwrap_or(LuaValue::Nil);
            if value.is_nil() {
                continue;
            }
            let parsed = match &value {
                LuaValue::String(s) => (self.parse)(&s.to_string_lossy()),
                _ => None,
            };
            let Some(binding) = parsed else {
                report(format!(
                    "_config: {field}.{action} must be {}, got {}, skipped",
                    self.what,
                    describe(&value)
                ));
                continue;
            };
            match bound.iter().position(|b| *b == Some(binding)) {
                Some(owner) => report(format!(
                    "_config: {field} gives {} to both {} and {action}; {} keeps it",
                    describe(&value),
                    ACTION_NAMES[owner],
                    ACTION_NAMES[owner],
                )),
                None => bound[i] = Some(binding),
            }
        }
        bound
    }
}

/// The `field` of `_config()`'s table that goes from an action's name to
/// something about it, or `None` for a missing one. Reports a field that
/// isn't a table, and each key in it that names no action.
pub(crate) fn action_table(
    tbl: &LuaTable,
    field: &str,
    report: &mut dyn FnMut(String),
) -> Option<LuaTable> {
    let actions = match tbl.get::<LuaValue>(field) {
        Ok(LuaValue::Table(actions)) => actions,
        Ok(LuaValue::Nil) | Err(_) => return None,
        Ok(other) => {
            report(format!(
                "_config: {field} must be a table like {{ BTN1 = … }}, got {}",
                other.type_name()
            ));
            return None;
        }
    };
    for action in unknown_actions(&actions) {
        report(format!(
            "_config: {field} names {action}, which is not an action (\"LEFT\" … \"SELECT\"), \
             skipped"
        ));
    }
    Some(actions)
}

/// `actions`' keys that name no action, sorted so the messages come in the
/// same order every run.
fn unknown_actions(actions: &LuaTable) -> Vec<String> {
    let mut unknown: Vec<String> = actions
        .pairs::<LuaValue, LuaValue>()
        .flatten()
        .filter(|(name, _)| match name {
            LuaValue::String(s) => !ACTION_NAMES.contains(&s.to_string_lossy().as_str()),
            _ => true,
        })
        .map(|(name, _)| describe(&name))
        .collect();
    unknown.sort();
    unknown
}

/// Reports `BTN1` or `BTN2` ending up with no key or no button: the pause
/// menu confirms and goes back with them. Both families' buttons are
/// checked, because the Nintendo swap changes whose button is taken.
fn report_unbound(game: &DefaultBindings, report: &mut dyn FnMut(String)) {
    let menu_actions = MENU_ACTIONS.map(|a| (a, ACTION_NAMES[a as usize - 1]));
    const WHY: &str = "the pause menu confirms with BTN1 and goes back with BTN2";
    let bindings = Bindings::resolve(game, &Keymap::default(), &PadMap::default());

    let no_key: Vec<&str> = menu_actions
        .iter()
        .filter(|(action, _)| bindings.key(*action).is_none())
        .map(|(_, name)| *name)
        .collect();
    if !no_key.is_empty() {
        report(format!(
            "_config: {} leaves {} without a key; {WHY}",
            KEYS.name,
            no_key.join(" and ")
        ));
    }

    let no_button: Vec<String> = [
        (GamepadFamily::Xbox, "Xbox and PlayStation"),
        (GamepadFamily::Nintendo, "Nintendo"),
    ]
    .iter()
    .flat_map(|(family, pads)| {
        menu_actions
            .iter()
            .filter(|(action, _)| bindings.button(*action, *family).is_none())
            .map(move |(_, name)| format!("{name} on {pads} gamepads"))
    })
    .collect();
    if !no_button.is_empty() {
        report(format!(
            "_config: {} leaves {} without a button; {WHY}",
            BUTTONS.name,
            no_button.join(" and ")
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::input::{
        ACTION_BTN1, ACTION_BTN2, ACTION_BTN3, ACTION_L2, ACTION_R2, GamepadFamily,
    };
    use crate::keymap::Keymap;
    use crate::pad_map::PadMap;
    use sola_raylib::prelude::{GamepadButton::*, KeyboardKey::*};

    /// The bindings of a game whose `_config()` returns `fields`, for a
    /// player who remapped nothing, and the last mistake reported.
    fn started(fields: &str) -> (Bindings, Option<String>) {
        let lua = Lua::new();
        lua.load(format!("function _config() return {{ {fields} }} end"))
            .exec()
            .unwrap();
        let mut err = None;
        let config = Config::read_from_lua(&lua, Some(&mut err));
        let game = &config.default_bindings;
        let bindings = Bindings::resolve(game, &Keymap::default(), &PadMap::default());
        (bindings, err)
    }

    fn mistake(fields: &str) -> String {
        started(fields)
            .1
            .unwrap_or_else(|| panic!("{fields} reported nothing"))
    }

    #[test]
    fn a_game_with_both_fields_starts_on_its_own_bindings() {
        let (b, err) = started(
            r#"default_keys = { BTN1 = "K", BTN2 = "L", BTN3 = "I", BTN4 = "J", L2 = "Space" },
               default_pad = { L2 = "R2", R2 = "L2" }"#,
        );
        assert_eq!(err, None);
        assert_eq!(b.key(ACTION_BTN1), Some(KEY_K));
        assert_eq!(b.key(ACTION_BTN3), Some(KEY_I));
        assert_eq!(b.key(ACTION_L2), Some(KEY_SPACE));
        assert_eq!(b.key(ACTION_R2), Some(KEY_NINE), "unlisted");
        let xbox = GamepadFamily::Xbox;
        assert_eq!(
            b.button(ACTION_L2, xbox),
            Some(GAMEPAD_BUTTON_RIGHT_TRIGGER_2)
        );
        assert_eq!(
            b.button(ACTION_BTN1, xbox),
            Some(GAMEPAD_BUTTON_RIGHT_FACE_DOWN)
        );
    }

    #[test]
    fn a_game_with_neither_field_or_empty_ones_has_the_engines_bindings() {
        for fields in ["", "default_keys = {}, default_pad = {}"] {
            assert_eq!(started(fields), (Bindings::default(), None));
        }
    }

    #[test]
    fn a_field_that_is_not_a_table_is_reported() {
        for (field, value) in [("default_keys", r#""K""#), ("default_pad", "true")] {
            let fields = format!("{field} = {value}");
            let msg = mistake(&fields);
            assert!(
                msg.contains(field) && msg.contains("must be a table"),
                "{msg}"
            );
            assert_eq!(started(&fields).0, Bindings::default());
        }
    }

    #[test]
    fn an_unknown_action_is_reported_and_the_rest_applies() {
        for bad in [r#"FIRE = "Z""#, r#"btn1 = "Z""#, r#""Z""#, r#"START = "Z""#] {
            let fields = format!(r#"default_keys = {{ {bad}, BTN1 = "I" }}"#);
            let (b, err) = started(&fields);
            let msg = err.unwrap_or_else(|| panic!("{bad} reported nothing"));
            assert!(
                msg.contains("default_keys") && msg.contains("action"),
                "{msg}"
            );
            assert_eq!(b.key(ACTION_BTN1), Some(KEY_I));
            assert!(!b.binds_key(KEY_Z));
        }
        let msg = mistake(r#"default_pad = { FIRE = "L1" }"#);
        assert!(msg.contains("default_pad") && msg.contains("FIRE"), "{msg}");
    }

    #[test]
    fn a_key_or_button_no_player_can_bind_is_reported_and_skipped() {
        for bad in [
            r#""F1""#,
            r#""Enter""#,
            r#""k""#,
            r#""KEY_K""#,
            "75",
            "true",
        ] {
            let (b, err) = started(&format!("default_keys = {{ BTN1 = {bad} }}"));
            let msg = err.unwrap_or_else(|| panic!("{bad} reported nothing"));
            assert!(msg.contains("default_keys.BTN1"), "{msg}");
            assert_eq!(b, Bindings::default(), "{bad}");
        }
        for bad in [r#""Start""#, r#""L3""#, r#""A""#, "1"] {
            let (b, err) = started(&format!("default_pad = {{ BTN1 = {bad} }}"));
            let msg = err.unwrap_or_else(|| panic!("{bad} reported nothing"));
            assert!(msg.contains("default_pad.BTN1"), "{msg}");
            assert_eq!(b, Bindings::default(), "{bad}");
        }
    }

    /// Lua hands out a table's fields in an order of its own, which mustn't
    /// decide who keeps the key.
    #[test]
    fn one_key_given_to_two_actions_stays_with_the_first_action() {
        for fields in [
            r#"BTN1 = "I", BTN3 = "Q", BTN2 = "I""#,
            r#"BTN2 = "I", BTN3 = "Q", BTN1 = "I""#,
        ] {
            for _ in 0..20 {
                let (b, err) = started(&format!("default_keys = {{ {fields} }}"));
                let msg = err.expect("reported");
                assert!(msg.contains("BTN1") && msg.contains("BTN2"), "{msg}");
                assert_eq!(b.key(ACTION_BTN1), Some(KEY_I));
                assert_eq!(b.key(ACTION_BTN2), Some(KEY_K), "skipped, so its own");
                assert_eq!(b.key(ACTION_BTN3), Some(KEY_Q));
            }
        }
        let msg = mistake(r#"default_pad = { L2 = "R2", R2 = "R2" }"#);
        assert!(msg.contains("L2") && msg.contains("R2"), "{msg}");
    }

    #[test]
    fn a_layout_that_leaves_btn1_or_btn2_no_key_is_reported_and_applies() {
        let (b, err) = started(r#"default_keys = { BTN1 = "K" }"#);
        let msg = err.expect("BTN2 lost K");
        assert!(msg.contains("leaves BTN2") && msg.contains("key"), "{msg}");
        assert_eq!(b.key(ACTION_BTN1), Some(KEY_K));

        // Any other action may end up with none.
        let (b, err) = started(r#"default_keys = { BTN1 = "L" }"#);
        assert_eq!((b.key(ACTION_BTN3), err), (None, None));
    }

    #[test]
    fn a_pad_layout_is_checked_with_and_without_the_nintendo_swap() {
        let msg = mistake(r#"default_pad = { BTN3 = "FaceRight" }"#);
        assert!(msg.contains("BTN2 on Xbox and PlayStation"), "{msg}");
        assert!(msg.contains("BTN1 on Nintendo"), "{msg}");

        // BTN2 is only without a button where BTN1 isn't on it already.
        let msg = mistake(r#"default_pad = { BTN1 = "FaceRight" }"#);
        assert!(msg.contains("BTN2 on Xbox and PlayStation"), "{msg}");
        assert!(!msg.contains("Nintendo"), "{msg}");

        let fine = r#"default_pad = { BTN1 = "FaceRight", BTN2 = "FaceDown" }"#;
        assert_eq!(started(fine).1, None);
    }

    /// The manual and the annotations list the names by hand.
    #[test]
    fn the_docs_list_every_name_a_layout_can_use() {
        let meta = include_str!("../meta/nekomata.lua");
        let manual = include_str!("../NEKOMATA_MANUAL.md");
        let quoted = |line: &str| -> Vec<String> {
            line.split('"')
                .skip(1)
                .step_by(2)
                .map(str::to_owned)
                .collect()
        };
        let alias = |name: &str| {
            let start = format!("---@alias {name} ");
            quoted(meta.lines().find(|l| l.starts_with(&start)).unwrap())
        };
        let keys: Vec<&str> = keymap::KEY_LABELS.iter().map(|(_, name)| *name).collect();
        assert_eq!(alias("Nekomata.Key"), keys);
        let mut buttons: Vec<&str> = pad_map::BINDABLE_BUTTONS
            .iter()
            .filter_map(|b| pad_map::button_canonical(*b))
            .collect();
        assert_eq!(alias("Nekomata.PadButton"), buttons);
        // The manual gives letters and digits as ranges.
        buttons.extend(keys.iter().filter(|k| k.len() > 1));
        for name in buttons {
            assert!(manual.contains(&format!("`\"{name}\"`")), "{name}");
        }
        for class in ["Nekomata.DefaultKeys", "Nekomata.DefaultPad"] {
            let start = format!("---@class {class}\n");
            let body = meta.split(&start).nth(1).unwrap();
            let fields: Vec<&str> = body
                .lines()
                .map_while(|l| l.strip_prefix("---@field ")?.split('?').next())
                .collect();
            assert_eq!(fields, ACTION_NAMES);
        }
    }
}
