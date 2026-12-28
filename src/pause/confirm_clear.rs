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
use sola_raylib::prelude::*;

pub(super) const CONFIRM_COUNT: usize = 2;

const PROMPT: &str = "Wipe save data and restart the game?";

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
        res: crate::config::Resolution,
    ) {
        let size = crate::font::MONOGRAM_SIZE as f32;
        let item_x = item_x_for(res);

        let prompt_m = font.measure_text(PROMPT, size, 0.0);
        let prompt_x = ((res.w - prompt_m.x) * 0.5).round();
        d.draw_text_ex(
            font,
            PROMPT,
            Vector2::new(prompt_x, BODY_Y),
            size,
            0.0,
            palette::engine_color(Pal::White),
        );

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
