//! Per-game gamepad remapping. Mirror of `keymap.rs`: at most one
//! override per action, stored beside `settings.json` (web: same
//! localStorage shim) as `pad_map.json`, keyed by action name.
//!
//! An override replaces the action's default button, and the Nintendo
//! south/east swap does not apply (the player picked the specific
//! physical button they want). The left stick keeps firing the
//! directions whatever the overrides say. These are the player's own
//! choices, as saved; `crate::bindings` lays them over the defaults.

use crate::game_id::GameId;
use crate::input::ACTION_COUNT;
use sola_raylib::prelude::*;

#[cfg(not(web))]
const PAD_MAP_FILE: &str = "pad_map.json";

/// Per-action gamepad override. `overrides[i]` corresponds to action
/// id `i + 1` (matching the indexing scheme in `input::BINDINGS`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PadMap {
    pub overrides: [Option<GamepadButton>; ACTION_COUNT],
}

impl Default for PadMap {
    fn default() -> Self {
        Self {
            overrides: [None; ACTION_COUNT],
        }
    }
}

/// Loads the per-game pad map. Returns the default (no overrides) on
/// any failure: missing file, parse error, IO error. Errors log to
/// stderr but never panic.
pub fn load(game_id: &GameId) -> PadMap {
    let body = match read_blob(game_id) {
        Ok(Some(s)) => s,
        Ok(None) => return PadMap::default(),
        Err(e) => {
            crate::msg::warn!("pad_map: read error: {e}; using defaults");
            return PadMap::default();
        }
    };
    let value: serde_json::Value = match serde_json::from_str(&body) {
        Ok(v) => v,
        Err(e) => {
            crate::msg::warn!("pad_map: parse error: {e}; using defaults");
            return PadMap::default();
        }
    };
    parse(&value)
}

fn parse(value: &serde_json::Value) -> PadMap {
    let mut pad_map = PadMap::default();
    let Some(obj) = value.get("overrides").and_then(|v| v.as_object()) else {
        return pad_map;
    };
    for (action_name, btn_value) in obj {
        let Some(action_idx) = crate::input::ACTION_NAMES
            .iter()
            .position(|n| n.eq_ignore_ascii_case(action_name))
        else {
            continue;
        };
        let Some(label) = btn_value.as_str() else {
            continue;
        };
        if let Some(b) = button_from_canonical(label) {
            pad_map.overrides[action_idx] = Some(b);
        }
    }
    pad_map
}

/// The saved form: `{ "overrides": { "<ACTION>": "<canonical button>" } }`.
fn to_json(pad_map: &PadMap) -> serde_json::Value {
    let mut overrides = serde_json::Map::new();
    for (i, slot) in pad_map.overrides.iter().enumerate() {
        if let Some(b) = slot
            && let Some(label) = button_canonical(*b)
        {
            overrides.insert(
                crate::input::ACTION_NAMES[i].to_string(),
                serde_json::Value::String(label.to_string()),
            );
        }
    }
    serde_json::json!({ "overrides": overrides })
}

pub fn write(game_id: &GameId, pad_map: &PadMap) -> std::io::Result<()> {
    let body = serde_json::to_string_pretty(&to_json(pad_map))
        .map_err(|e| std::io::Error::other(format!("serialize pad_map: {e}")))?;
    write_blob(game_id, &body)
}

#[cfg(not(web))]
pub fn pad_map_path(game_id: &GameId) -> std::io::Result<std::path::PathBuf> {
    Ok(crate::save::save_dir(game_id)?.join(PAD_MAP_FILE))
}

#[cfg(not(web))]
fn read_blob(game_id: &GameId) -> std::io::Result<Option<String>> {
    let path = pad_map_path(game_id)?;
    match std::fs::read_to_string(&path) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(not(web))]
fn write_blob(game_id: &GameId, body: &str) -> std::io::Result<()> {
    let path = pad_map_path(game_id)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, body)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

#[cfg(web)]
fn read_blob(game_id: &GameId) -> std::io::Result<Option<String>> {
    crate::save::kv_read(&format!("neko.pad_map.{}", game_id.as_str()))
}

#[cfg(web)]
fn write_blob(game_id: &GameId, body: &str) -> std::io::Result<()> {
    crate::save::kv_write(&format!("neko.pad_map.{}", game_id.as_str()), body)
}

/// Buttons the pad config flow accepts as overrides, with their
/// canonical, family-agnostic names in `pad_map.json` and a game's
/// `default_pad`: the d-pad, the
/// four face buttons, the shoulders and triggers, and Select. Start
/// (the pause menu), Guide and the stick clicks are reserved, so
/// capture can't bind them and a hand-edited file can't name them.
///
/// Face buttons are named by position on the diamond (FaceDown /
/// FaceRight / ...) instead of A/B/X/Y so the same JSON works whichever
/// gamepad family the player saves with. For display use
/// `crate::input::button_label`, which is family-aware.
const BUTTON_NAMES: [(GamepadButton, &str); 13] = [
    (GamepadButton::GAMEPAD_BUTTON_LEFT_FACE_LEFT, "DpadLeft"),
    (GamepadButton::GAMEPAD_BUTTON_LEFT_FACE_RIGHT, "DpadRight"),
    (GamepadButton::GAMEPAD_BUTTON_LEFT_FACE_UP, "DpadUp"),
    (GamepadButton::GAMEPAD_BUTTON_LEFT_FACE_DOWN, "DpadDown"),
    (GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN, "FaceDown"),
    (GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT, "FaceRight"),
    (GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_UP, "FaceUp"),
    (GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_LEFT, "FaceLeft"),
    (GamepadButton::GAMEPAD_BUTTON_LEFT_TRIGGER_1, "L1"),
    (GamepadButton::GAMEPAD_BUTTON_LEFT_TRIGGER_2, "L2"),
    (GamepadButton::GAMEPAD_BUTTON_RIGHT_TRIGGER_1, "R1"),
    (GamepadButton::GAMEPAD_BUTTON_RIGHT_TRIGGER_2, "R2"),
    (GamepadButton::GAMEPAD_BUTTON_MIDDLE_LEFT, "Select"),
];

/// Every button capture can bind, in [`BUTTON_NAMES`] order.
pub const BINDABLE_BUTTONS: &[GamepadButton] = &{
    let mut out = [BUTTON_NAMES[0].0; BUTTON_NAMES.len()];
    let mut i = 0;
    while i < BUTTON_NAMES.len() {
        out[i] = BUTTON_NAMES[i].0;
        i += 1;
    }
    out
};

/// Canonical name for a bindable button; `None` for a reserved one.
pub fn button_canonical(b: GamepadButton) -> Option<&'static str> {
    BUTTON_NAMES
        .iter()
        .find(|(button, _)| *button == b)
        .map(|(_, name)| *name)
}

/// Inverse of [`button_canonical`]; `None` for anything else, reserved
/// buttons included.
pub fn button_from_canonical(label: &str) -> Option<GamepadButton> {
    BUTTON_NAMES
        .iter()
        .find(|(_, name)| *name == label)
        .map(|(b, _)| *b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{ACTION_BTN1, ACTION_BTN2, ACTION_BTN3};

    #[test]
    fn default_is_all_none() {
        let m = PadMap::default();
        for slot in m.overrides.iter() {
            assert!(slot.is_none());
        }
    }

    #[test]
    fn bindable_buttons_round_trip_through_canonical() {
        for b in BINDABLE_BUTTONS {
            let label = button_canonical(*b).expect("bindable has canonical name");
            let back = button_from_canonical(label).expect("canonical round-trips");
            assert_eq!(back, *b);
        }
    }

    #[test]
    fn start_guide_and_stick_clicks_stay_outside_the_bindable_set() {
        for b in [
            GamepadButton::GAMEPAD_BUTTON_MIDDLE,
            GamepadButton::GAMEPAD_BUTTON_MIDDLE_RIGHT,
            GamepadButton::GAMEPAD_BUTTON_LEFT_THUMB,
            GamepadButton::GAMEPAD_BUTTON_RIGHT_THUMB,
        ] {
            assert!(!BINDABLE_BUTTONS.contains(&b), "{b:?} must not be bindable");
            assert!(button_canonical(b).is_none());
        }
    }

    #[test]
    fn parse_picks_up_named_overrides_only() {
        // Recognized actions stick; an unknown action name and an
        // unknown button label silently drop. Action names compare
        // case-insensitively.
        let body = r#"{
            "overrides": {
                "btn1": "FaceRight",
                "BTN2": "R1",
                "BTN3": "L9",
                "PAUSE": "FaceDown"
            }
        }"#;
        let value: serde_json::Value = serde_json::from_str(body).unwrap();
        let m = parse(&value);
        assert_eq!(
            m.overrides[ACTION_BTN1 as usize - 1],
            Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT)
        );
        assert_eq!(
            m.overrides[ACTION_BTN2 as usize - 1],
            Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_TRIGGER_1)
        );
        // BTN3 had an unknown button label; PAUSE isn't an action.
        assert_eq!(m.overrides[ACTION_BTN3 as usize - 1], None);
        assert!(
            !m.overrides
                .contains(&Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN))
        );
    }

    #[test]
    fn an_old_pad_map_loads_unchanged() {
        // Saved when only BTN1–BTN3 were remappable: each keeps its
        // override, and the new actions keep their defaults.
        let body = r#"{
            "overrides": { "BTN1": "FaceRight", "BTN2": "FaceDown", "BTN3": "L1" }
        }"#;
        let value: serde_json::Value = serde_json::from_str(body).unwrap();
        let m = parse(&value);
        use GamepadButton::*;
        assert_eq!(
            m.overrides[ACTION_BTN1 as usize - 1],
            Some(GAMEPAD_BUTTON_RIGHT_FACE_RIGHT)
        );
        assert_eq!(
            m.overrides[ACTION_BTN2 as usize - 1],
            Some(GAMEPAD_BUTTON_RIGHT_FACE_DOWN)
        );
        assert_eq!(
            m.overrides[ACTION_BTN3 as usize - 1],
            Some(GAMEPAD_BUTTON_LEFT_TRIGGER_1)
        );
        for action in 8..=13 {
            assert_eq!(m.overrides[action - 1], None, "action {action}");
        }
    }

    #[test]
    fn every_action_round_trips_through_the_saved_file() {
        // One distinct bindable button per action, all 13 of them.
        use GamepadButton::*;
        let buttons = [
            GAMEPAD_BUTTON_LEFT_FACE_LEFT,
            GAMEPAD_BUTTON_LEFT_FACE_RIGHT,
            GAMEPAD_BUTTON_LEFT_FACE_UP,
            GAMEPAD_BUTTON_LEFT_FACE_DOWN,
            GAMEPAD_BUTTON_RIGHT_FACE_LEFT,
            GAMEPAD_BUTTON_RIGHT_FACE_UP,
            GAMEPAD_BUTTON_RIGHT_FACE_RIGHT,
            GAMEPAD_BUTTON_RIGHT_FACE_DOWN,
            GAMEPAD_BUTTON_LEFT_TRIGGER_2,
            GAMEPAD_BUTTON_LEFT_TRIGGER_1,
            GAMEPAD_BUTTON_MIDDLE_LEFT,
            GAMEPAD_BUTTON_RIGHT_TRIGGER_2,
            GAMEPAD_BUTTON_RIGHT_TRIGGER_1,
        ];
        let mut m = PadMap::default();
        for (i, b) in buttons.iter().enumerate() {
            m.overrides[i] = Some(*b);
        }
        let back = parse(&to_json(&m));
        assert_eq!(back, m);
        for (action, b) in (1..=13).zip(buttons) {
            assert_eq!(back.overrides[action - 1], Some(b), "action {action}");
        }
    }

    #[test]
    fn the_saved_file_is_keyed_by_action_name() {
        let mut m = PadMap::default();
        m.overrides[crate::input::ACTION_SELECT as usize - 1] =
            Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_LEFT);
        m.overrides[crate::input::ACTION_L2 as usize - 1] =
            Some(GamepadButton::GAMEPAD_BUTTON_MIDDLE_LEFT);
        assert_eq!(
            to_json(&m),
            serde_json::json!({ "overrides": { "SELECT": "FaceLeft", "L2": "Select" } })
        );
    }

    #[test]
    fn an_override_naming_a_reserved_button_is_ignored() {
        // Start, Guide and the stick clicks are never bindable, so a
        // hand-edited file can't claim them; the action keeps its default.
        for label in [
            "Start",
            "Guide",
            "Home",
            "L3",
            "R3",
            "LeftThumb",
            "RightThumb",
        ] {
            let body =
                format!(r#"{{ "overrides": {{ "BTN1": "{label}", "SELECT": "{label}" }} }}"#);
            let value: serde_json::Value = serde_json::from_str(&body).unwrap();
            assert_eq!(parse(&value), PadMap::default(), "{label}");
        }
    }

    #[test]
    fn west_shoulders_triggers_and_select_are_bindable() {
        use GamepadButton::*;
        for b in [
            GAMEPAD_BUTTON_RIGHT_FACE_LEFT,
            GAMEPAD_BUTTON_LEFT_TRIGGER_1,
            GAMEPAD_BUTTON_RIGHT_TRIGGER_1,
            GAMEPAD_BUTTON_LEFT_TRIGGER_2,
            GAMEPAD_BUTTON_RIGHT_TRIGGER_2,
            GAMEPAD_BUTTON_MIDDLE_LEFT,
        ] {
            assert!(BINDABLE_BUTTONS.contains(&b), "{b:?} must be bindable");
        }
    }

    #[test]
    fn parse_returns_default_for_missing_overrides_section() {
        let value: serde_json::Value = serde_json::from_str("{}").unwrap();
        let m = parse(&value);
        assert_eq!(m, PadMap::default());
    }

    #[test]
    fn load_returns_default_for_missing_game_id() {
        let gid = GameId::resolve(Some("com.nekomata.test-missing-pad-map"), None, None);
        let m = load(&gid);
        assert_eq!(m, PadMap::default());
    }
}
