//! Confirm-clear dialog under the Top view's Clear Save Data row.
//! Defaults to "No, cancel" so accidental Enter presses don't wipe
//! the player's save.

use super::PauseAction;
use super::PauseMenu;
use super::View;
use super::inputs::MenuInputs;
use super::rows::{BODY_Y, Rows};
use super::{draw_indicator, item_x_for};
use crate::palette;
use crate::palette::Pal;
use crate::ui_scale::UiScreen;
use sola_raylib::prelude::*;

pub(super) const CONFIRM_COUNT: usize = 2;

const PROMPT: &str = "Wipe save data and restart the game?";

/// The question, in lines that fit across `screen`. The rows leave room for
/// two. At one to one it always takes one line, cut off in a narrow game.
pub(super) fn prompt_lines(screen: UiScreen, measure: impl Fn(&str) -> f32) -> Vec<String> {
    if screen.is_scaled() {
        crate::render::wrap_to_width(measure, PROMPT, screen.res.w - 16.0)
    } else {
        vec![PROMPT.to_owned()]
    }
}

impl PauseMenu {
    pub(super) fn handle_confirm_clear(&mut self, inputs: MenuInputs) -> Option<PauseAction> {
        if inputs.btn2 {
            self.view = View::Top;
            return None;
        }
        if inputs.up || inputs.down {
            self.confirm_selected = (self.confirm_selected + 1) % CONFIRM_COUNT;
        }
        if inputs.btn1 {
            let confirmed = self.confirm_selected == 1;
            self.view = View::Top;
            if confirmed {
                return Some(PauseAction::ClearSave);
            }
        }
        None
    }

    pub(super) fn draw_confirm_clear<D: RaylibDraw>(
        &self,
        d: &mut D,
        font: &Font,
        rows: Rows,
        screen: UiScreen,
    ) {
        let res = screen.res;
        let size = crate::font::MONOGRAM_SIZE as f32;
        let item_x = item_x_for(res);

        let measure = |text: &str| font.measure_text(text, size, 0.0).x;
        for (i, line) in prompt_lines(screen, measure).iter().enumerate() {
            let x = ((res.w - measure(line)) * 0.5).round();
            d.draw_text_ex(
                font,
                line,
                Vector2::new(x, BODY_Y + i as f32 * size),
                size,
                0.0,
                palette::engine_color(Pal::White),
            );
        }

        let labels = ["No, cancel", "Yes, clear save data"];
        for (i, text) in labels.iter().enumerate() {
            let y = rows.y(i);
            d.draw_text_ex(
                font,
                text,
                Vector2::new(item_x, y),
                size,
                0.0,
                palette::engine_color(Pal::White),
            );
            if i == self.confirm_selected {
                draw_indicator(d, self.time, item_x, y + size * 0.5);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_question_says_the_game_restarts_and_fits_the_default_resolution() {
        assert!(PROMPT.contains("restart the game"), "{PROMPT}");
        let font = crate::font::bundled_for_measuring();
        let width = font
            .measure_text(PROMPT, crate::font::MONOGRAM_SIZE as f32, 0.0)
            .x;
        let room = crate::config::Resolution::DEFAULT.w;
        assert!(width <= room, "{width} px in {room}");
    }
}
