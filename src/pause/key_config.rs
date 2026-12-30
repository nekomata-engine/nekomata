//! Key Config capture flow. Pico-8-style: one action highlighted at
//! a time, the next supported keypress is captured. Backspace undoes
//! the previous capture; Delete resets every override and bails out;
//! Esc cancels without persisting. Captures stage into a clone
//! of the current keymap, and only on completion does the menu emit
//! `PauseAction::SetKeymap` so the session writes once.

use super::PauseAction;
use super::PauseMenu;
use super::View;
use super::capture;
use super::grid::{CaptureScreen, draw_capture_screen};
use super::inputs::{KeyConfigInputs, MenuInputs};
use crate::keymap::{self, Keymap};
use crate::palette;
use crate::palette::Pal;
use sola_raylib::prelude::*;

/// In-flight Key Config capture. Mutated as the player presses keys;
/// emitted via `PauseAction::SetKeymap` on completion.
#[derive(Debug, Clone)]
pub(super) struct KeyConfigState {
    pub staging: Keymap,
    /// Index of the action currently awaiting a key: one that is shown.
    pub action_index: usize,
}

/// Keys that capture refuses to bind: menu controls (Esc/Enter), the
/// reset gesture (Delete), the undo gesture (Backspace), and keys with
/// system meaning (F-keys, modifiers).
pub(super) fn is_reserved_key(k: KeyboardKey) -> bool {
    matches!(
        k,
        KeyboardKey::KEY_ESCAPE
            | KeyboardKey::KEY_ENTER
            | KeyboardKey::KEY_DELETE
            | KeyboardKey::KEY_BACKSPACE
            | KeyboardKey::KEY_LEFT_SHIFT
            | KeyboardKey::KEY_RIGHT_SHIFT
            | KeyboardKey::KEY_LEFT_CONTROL
            | KeyboardKey::KEY_RIGHT_CONTROL
            | KeyboardKey::KEY_LEFT_ALT
            | KeyboardKey::KEY_RIGHT_ALT
            | KeyboardKey::KEY_LEFT_SUPER
            | KeyboardKey::KEY_RIGHT_SUPER
            | KeyboardKey::KEY_F1
            | KeyboardKey::KEY_F2
            | KeyboardKey::KEY_F3
            | KeyboardKey::KEY_F4
            | KeyboardKey::KEY_F5
            | KeyboardKey::KEY_F6
            | KeyboardKey::KEY_F7
            | KeyboardKey::KEY_F8
            | KeyboardKey::KEY_F9
            | KeyboardKey::KEY_F10
            | KeyboardKey::KEY_F11
            | KeyboardKey::KEY_F12
    )
}

impl PauseMenu {
    pub(super) fn handle_key_config(
        &mut self,
        _inputs: MenuInputs,
        kc: KeyConfigInputs,
    ) -> Option<PauseAction> {
        // DEL: Pico-8-style "reset to defaults" + exit. Single emit so
        // the session writes once.
        if kc.delete {
            self.view = View::InputTester;
            self.key_config = None;
            return Some(PauseAction::SetKeymap(Keymap::default()));
        }
        // BKSP undoes the last capture: step back, clear that slot.
        // No-op at the first action.
        if kc.backspace {
            if let Some(state) = self.key_config.as_mut() {
                capture::undo(
                    &mut state.staging.overrides,
                    &mut state.action_index,
                    &self.actions,
                );
            }
            return None;
        }
        let key = kc.captured_key?;
        let state = self.key_config.as_mut()?;
        let complete = capture::bind(
            &mut state.staging.overrides,
            &mut state.action_index,
            key,
            &self.actions,
        );
        if complete {
            // Drop the player on the Tester so they can verify their new
            // bindings live.
            let staged = state.staging.clone();
            self.view = View::InputTester;
            self.key_config = None;
            return Some(PauseAction::SetKeymap(staged));
        }
        None
    }

    pub(super) fn draw_key_config<D: RaylibDraw>(
        &self,
        d: &mut D,
        font: &Font,
        y: f32,
        res: crate::config::Resolution,
    ) {
        let Some(state) = self.key_config.as_ref() else {
            // Defensive: if state ever desyncs, show a clear message
            // instead of a blank pane.
            d.draw_text_ex(
                font,
                "(no capture in progress)",
                Vector2::new(32.0, y),
                crate::font::MONOGRAM_SIZE as f32,
                0.0,
                palette::engine_color(Pal::White),
            );
            return;
        };

        let rows: Vec<(&str, &str)> = self
            .actions
            .iter()
            .map(|(i, name)| {
                let bound = state.staging.overrides[i]
                    .and_then(keymap::display_label)
                    .unwrap_or("--");
                (name, bound)
            })
            .collect();
        let focus = self
            .actions
            .iter()
            .position(|(i, _)| i == state.action_index)
            .unwrap_or(0);
        let screen = CaptureScreen {
            ask: "Press key for",
            short_ask: "Key",
            rows: &rows,
            focus,
            footer: "ESC CANCEL  -  BKSP UNDO  -  DEL RESET",
            stacked: &["ESC CANCEL", "BKSP UNDO", "DEL RESET"],
        };
        draw_capture_screen(d, font, screen, y, res);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserved_keys_are_skipped_in_capture_filter() {
        // The raw read in `update` filters reserved keys out, but the
        // `is_reserved_key` predicate is the contract. Sanity-check it
        // covers the menu's must-not-bind keys.
        assert!(is_reserved_key(KeyboardKey::KEY_ESCAPE));
        assert!(is_reserved_key(KeyboardKey::KEY_ENTER));
        assert!(is_reserved_key(KeyboardKey::KEY_DELETE));
        assert!(is_reserved_key(KeyboardKey::KEY_F5));
        assert!(is_reserved_key(KeyboardKey::KEY_LEFT_SHIFT));
        assert!(!is_reserved_key(KeyboardKey::KEY_W));
        // The arrows navigate the menu but stay bindable to actions.
        assert!(!is_reserved_key(KeyboardKey::KEY_UP));
        assert!(!is_reserved_key(KeyboardKey::KEY_LEFT));
        assert!(!is_reserved_key(KeyboardKey::KEY_SPACE));
    }
}
