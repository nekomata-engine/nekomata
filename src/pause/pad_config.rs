//! Pad Config capture flow. Mirror of `key_config.rs` for gamepad
//! buttons, covering every action the game shows. Sequential, Pico-8 style: one
//! action highlighted at a time, the next bindable gamepad button
//! press is captured (see `pad_map::BINDABLE_BUTTONS`; Start, Guide and
//! the stick clicks are reserved). The left stick keeps firing the
//! directions whatever the player binds.
//!
//! Gestures:
//!   - Captured button advances to next action.
//!   - Backspace or a stick click (L3/R3) undoes the previous capture.
//!     The stick clicks are reserved, so a pad-only player can undo.
//!   - Delete (keyboard) or Start (gamepad) resets every override and
//!     bails out.
//!   - Esc cancels without persisting (handled centrally in `pause.rs`
//!     as the universal "climb one level" gesture).

use super::PauseAction;
use super::PauseMenu;
use super::View;
use super::capture;
use super::grid::{CaptureScreen, Hints, draw_capture_screen};
use super::inputs::{MenuInputs, PadConfigInputs};
use crate::input::{GamepadFamily, button_label};
use crate::pad_map::PadMap;
use crate::palette;
use crate::palette::Pal;
use sola_raylib::prelude::*;

/// Guide is silently refused by the capture; the hints name the useful
/// gestures rather than the rejected ones. A stick click (L3 or R3) undoes
/// like BKSP, and Start on the gamepad resets (parallels keyboard DEL).
pub(super) const HINTS: Hints = Hints {
    one_line: "ESC CANCEL  -  BKSP/L3 UNDO  -  DEL/START RESET",
    stacked: &["ESC CANCEL", "BKSP/L3 UNDO", "DEL/START RESET"],
};

impl PauseMenu {
    pub(super) fn handle_pad_config(
        &mut self,
        _inputs: MenuInputs,
        pc: PadConfigInputs,
    ) -> Option<PauseAction> {
        // DEL: Pico-8-style "reset to defaults" + exit. Single emit so
        // the session writes once. Keyboard-only gesture.
        if pc.delete {
            self.view = View::InputTester;
            self.pad_config = None;
            return Some(PauseAction::SetGamepadMap(PadMap::default()));
        }
        // Undo (BKSP or a stick click): clear the last capture. No-op at
        // the first action.
        if pc.undo {
            if let Some(state) = self.pad_config.as_mut() {
                capture::undo(
                    &mut state.staging.overrides,
                    &mut state.action_index,
                    &self.actions,
                );
            }
            return None;
        }
        let btn = pc.captured_button?;
        let state = self.pad_config.as_mut()?;
        let complete = capture::bind(
            &mut state.staging.overrides,
            &mut state.action_index,
            btn,
            &self.actions,
        );
        if complete {
            // Drop the player on the Tester so they can verify their new
            // bindings live.
            let staged = state.staging.clone();
            self.view = View::InputTester;
            self.pad_config = None;
            return Some(PauseAction::SetGamepadMap(staged));
        }
        None
    }

    pub(super) fn draw_pad_config<D: RaylibDraw>(
        &self,
        d: &mut D,
        font: &Font,
        family: GamepadFamily,
        y: f32,
        res: crate::config::Resolution,
    ) {
        let Some(state) = self.pad_config.as_ref() else {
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
                let bound =
                    state.staging.overrides[i].map_or("--", |button| button_label(button, family));
                (name, bound)
            })
            .collect();
        let screen = CaptureScreen {
            ask: "Press button for",
            short_ask: "Button",
            rows: &rows,
            focus: self.actions.position(state.action_index),
            hints: HINTS,
        };
        draw_capture_screen(d, font, screen, y, res);
    }
}
