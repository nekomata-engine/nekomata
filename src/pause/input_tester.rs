//! Input Tester scene under Input. Lists each action's keyboard and
//! gamepad bindings and lights up an action's row while it is held.
//! Action buttons here are *not* consumed — they're the thing being
//! tested — so the only way out is the universal toggle key (Esc / P /
//! gamepad Start), which climbs back to the Input sub-menu.

use super::PauseAction;
use super::PauseMenu;
use super::grid::{COL_GAP, ListGrid, list_width, rows_between};
use super::inputs::{Maps, MenuInputs};
use crate::input::{GamepadFamily, binding_columns};
use crate::palette;
use crate::palette::Pal;
use sola_raylib::prelude::*;

/// Space between the name, keyboard and gamepad columns of one row.
const CELL_GAP: f32 = 6.0;

impl PauseMenu {
    pub(super) fn handle_input_tester(&mut self, _inputs: MenuInputs) -> Option<PauseAction> {
        // Action buttons aren't consumed here: they're being tested.
        // Only the toggle key (handled centrally) returns to InputMenu.
        None
    }

    pub(super) fn draw_input_tester<D: RaylibDraw>(
        &self,
        d: &mut D,
        font: &Font,
        maps: Maps<'_>,
        gamepad_family: GamepadFamily,
        body_y: f32,
        res: crate::config::Resolution,
    ) {
        let size = crate::font::MONOGRAM_SIZE as f32;
        let white = palette::engine_color(Pal::White);
        let black = palette::engine_color(Pal::Black);

        // Action buttons aren't consumed by the Tester, so the only
        // way back is toggle. Mention both Esc and Start so gamepad-
        // only players see a path out.
        let footer = "ESC OR START TO BACK";
        let footer_m = font.measure_text(footer, size, 0.0);
        let footer_x = ((res.w - footer_m.x) * 0.5).round();
        let footer_y = res.h - size - 4.0;
        d.draw_text_ex(
            font,
            footer,
            Vector2::new(footer_x, footer_y),
            size,
            0.0,
            white,
        );

        // Action / keyboard / gamepad, so "where's BTN1 on my
        // keyboard?" reads at a glance. The rows wrap into side by side
        // blocks when the game is wide enough (two blocks of seven at
        // the default 320x180); each block's three columns are as wide
        // as that block's widest entries.
        let columns = binding_columns(&maps.bindings, gamepad_family);
        let line_h = size;
        let rows_fit = rows_between(body_y, footer_y - 2.0, line_h);
        let block_widths = |rows: &[(&'static str, String, String)]| {
            let widest = |pick: for<'r> fn(&'r (&'static str, String, String)) -> &'r str| {
                rows.iter()
                    .map(|row| font.measure_text(pick(row), size, 0.0).x)
                    .fold(0.0_f32, f32::max)
            };
            [widest(|r| r.0), widest(|r| &r.1), widest(|r| &r.2)]
        };
        let block_w = |w: &[f32; 3]| w[0] + CELL_GAP + w[1] + CELL_GAP + w[2];
        // Fewest blocks that show every row, if they fit across;
        // otherwise one block (rows past the bottom are cut).
        let wanted = ListGrid::new(columns.len(), rows_fit, usize::MAX, 0);
        let widths: Vec<[f32; 3]> = columns.chunks(wanted.rows).map(block_widths).collect();
        let total_w =
            widths.iter().map(block_w).sum::<f32>() + COL_GAP * (widths.len() as f32 - 1.0);
        let (grid, widths, total_w) = if total_w <= list_width(res) {
            (wanted, widths, total_w)
        } else {
            let one = block_widths(&columns);
            (
                ListGrid::new(columns.len(), rows_fit, 1, 0),
                vec![one],
                block_w(&one),
            )
        };
        let left = ((res.w - total_w) * 0.5).round();
        let block_x: Vec<f32> = widths
            .iter()
            .scan(left, |x, w| {
                let this = *x;
                *x += block_w(w) + COL_GAP;
                Some(this)
            })
            .collect();

        for (i, (name, kb, gp)) in columns.iter().enumerate() {
            let Some((col, row)) = grid.cell(i) else {
                continue;
            };
            let [name_w, kb_w, _] = widths[col];
            let block_w = block_w(&widths[col]);
            let x = block_x[col];
            let y = body_y + row as f32 * line_h;
            // A held action's row lights up: white bar, black text.
            let held = self.tester_input.get(i).copied().unwrap_or(false);
            let ink = if held {
                d.draw_rectangle(
                    x as i32 - 2,
                    y as i32,
                    block_w as i32 + 4,
                    line_h as i32,
                    white,
                );
                black
            } else {
                white
            };
            let cells = [
                (x, *name),
                (x + name_w + CELL_GAP, kb.as_str()),
                (x + name_w + kb_w + CELL_GAP * 2.0, gp.as_str()),
            ];
            for (cx, text) in cells {
                d.draw_text_ex(font, text, Vector2::new(cx, y), size, 0.0, ink);
            }
        }
    }
}
