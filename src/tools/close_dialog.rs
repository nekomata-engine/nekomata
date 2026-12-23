//! The dialog `Esc` opens before it closes the tools window: `Enter`
//! closes the window, `Esc` stays. While it is open it takes the keys and
//! the mouse, so the tab under it hears nothing. Closing the window by its
//! title bar never asks.

use super::{CANVAS_H, CANVAS_W, theme};
use sola_raylib::prelude::*;

const QUESTION: &str = "Close the tools window?";
const KEYS: &str = "Enter: close  Esc: stay";

const TEXT_SIZE: f32 = (crate::font::MONOGRAM_SIZE * 2) as f32;
const PANEL_W: f32 = 420.0;
const PANEL_H: f32 = 120.0;

/// The dialog's keys pressed this frame.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Keys {
    pub escape: bool,
    pub enter: bool,
}

impl Keys {
    pub fn read(rl: &RaylibHandle) -> Self {
        Self {
            escape: rl.is_key_pressed(KeyboardKey::KEY_ESCAPE),
            enter: rl.is_key_pressed(KeyboardKey::KEY_ENTER)
                || rl.is_key_pressed(KeyboardKey::KEY_KP_ENTER),
        }
    }
}

/// What the tools window does after a frame's keys.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Outcome {
    /// Nothing: the keys changed nothing here.
    None,
    /// The dialog just opened.
    Opened,
    /// The dialog just closed and the window stays.
    Stay,
    /// The window closes.
    Close,
}

#[derive(Debug, Default)]
pub(super) struct CloseDialog {
    open: bool,
}

impl CloseDialog {
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Hears a frame's keys. `escape_taken` says `Esc` has something else
    /// to do (the tab cancels typing or goes up a level) or a mouse
    /// button is down, so it opens nothing.
    pub fn update(&mut self, keys: Keys, escape_taken: bool) -> Outcome {
        if self.open {
            // Staying loses nothing, so it wins over an Enter in the same
            // frame.
            if keys.escape {
                self.open = false;
                return Outcome::Stay;
            }
            if keys.enter {
                return Outcome::Close;
            }
        } else if keys.escape && !escape_taken {
            self.open = true;
            return Outcome::Opened;
        }
        Outcome::None
    }

    /// Draws the dialog, if open, over the dimmed canvas.
    pub fn draw(&self, d: &mut RaylibDrawHandle, font: &Font) {
        if !self.open {
            return;
        }
        d.draw_rectangle_rec(
            Rectangle::new(0.0, 0.0, CANVAS_W, CANVAS_H),
            Color::new(0, 0, 0, 160),
        );
        let panel = Rectangle::new(
            (CANVAS_W - PANEL_W) * 0.5,
            (CANVAS_H - PANEL_H) * 0.5,
            PANEL_W,
            PANEL_H,
        );
        d.gui_panel(panel, "");
        for (line, y, color) in [(QUESTION, 28.0, theme::TEXT), (KEYS, 68.0, theme::TEXT_DIM)] {
            let w = font.measure_text(line, TEXT_SIZE, 0.0).x;
            let x = panel.x + ((panel.width - w) * 0.5).floor();
            d.draw_text_ex(
                font,
                line,
                Vector2::new(x, panel.y + y),
                TEXT_SIZE,
                0.0,
                color,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The least room left and right of a line.
    const PADDING: f32 = 20.0;
    const ESC: Keys = Keys {
        escape: true,
        enter: false,
    };
    const ENTER: Keys = Keys {
        escape: false,
        enter: true,
    };

    fn opened() -> CloseDialog {
        let mut dialog = CloseDialog::default();
        assert_eq!(dialog.update(ESC, false), Outcome::Opened);
        assert!(dialog.is_open());
        dialog
    }

    #[test]
    fn esc_asks_and_the_dialog_waits_for_an_answer() {
        let mut dialog = opened();
        assert_eq!(dialog.update(Keys::default(), false), Outcome::None);
        assert!(dialog.is_open());
    }

    #[test]
    fn enter_in_the_dialog_closes_the_window() {
        assert_eq!(opened().update(ENTER, false), Outcome::Close);
    }

    #[test]
    fn esc_in_the_dialog_stays_and_the_next_esc_asks_again() {
        let mut dialog = opened();
        assert_eq!(dialog.update(ESC, false), Outcome::Stay);
        assert!(!dialog.is_open());
        assert_eq!(dialog.update(ESC, false), Outcome::Opened);
    }

    #[test]
    fn an_esc_the_tab_takes_asks_nothing() {
        let mut dialog = CloseDialog::default();
        assert_eq!(dialog.update(ESC, true), Outcome::None);
        assert!(!dialog.is_open());
    }

    #[test]
    fn a_mouse_button_pressed_over_the_dialog_does_not_block_its_keys() {
        assert_eq!(opened().update(ESC, true), Outcome::Stay);
        assert_eq!(opened().update(ENTER, true), Outcome::Close);
    }

    #[test]
    fn enter_without_the_dialog_never_closes_the_window() {
        let mut dialog = CloseDialog::default();
        assert_eq!(dialog.update(ENTER, false), Outcome::None);
        assert!(!dialog.is_open());
    }

    #[test]
    fn esc_and_enter_in_one_frame_stay() {
        let both = Keys {
            escape: true,
            enter: true,
        };
        assert_eq!(opened().update(both, false), Outcome::Stay);
    }

    #[test]
    fn the_dialog_text_fits_its_panel() {
        let font = crate::font::bundled_for_measuring();
        for line in [QUESTION, KEYS] {
            let w = font.measure_text(line, TEXT_SIZE, 0.0).x;
            assert!(w + 2.0 * PADDING <= PANEL_W, "{line}");
        }
    }
}
