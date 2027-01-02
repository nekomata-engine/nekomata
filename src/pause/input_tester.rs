//! Input Tester scene under Input. Lists each shown action's keyboard and
//! gamepad bindings and lights up an action's row while it is held.
//! Action buttons here are *not* consumed — they're the thing being
//! tested — so the only way out is the universal toggle key (Esc / P /
//! gamepad Start), which climbs back to the Input sub-menu.

use super::PauseAction;
use super::PauseMenu;
use super::grid::{COL_GAP, ListGrid, list_width, min_name_width, rows_between, shorten};
use super::inputs::{Maps, MenuInputs};
use crate::bindings::Bindings;
use crate::config::Resolution;
use crate::input::{GamepadFamily, binding_columns};
use crate::palette;
use crate::palette::Pal;
use crate::shown_actions::ShownActions;
use sola_raylib::prelude::*;

/// Space between the name, keyboard and gamepad columns of one row.
const CELL_GAP: f32 = 6.0;

/// One line of the Tester's table.
#[derive(Debug, PartialEq)]
struct TesterRow {
    /// Index of the action, to look up whether it is held.
    action: usize,
    name: String,
    key: String,
    buttons: String,
}

/// The table for the actions the game shows.
fn tester_rows(
    actions: &ShownActions,
    bindings: &Bindings,
    family: GamepadFamily,
) -> Vec<TesterRow> {
    let columns = binding_columns(bindings, family);
    actions
        .iter()
        .map(|(action, name)| {
            let (key, buttons) = columns[action].clone();
            TesterRow {
                action,
                name: name.to_owned(),
                key,
                buttons,
            }
        })
        .collect()
}

/// Where the table's rows go: side by side blocks, each with its three
/// columns as wide as that block's widest entries.
struct TesterLayout {
    grid: ListGrid,
    /// Column widths (name, key, buttons) of each block.
    blocks: Vec<[f32; 3]>,
}

impl TesterLayout {
    /// Lays `rows` out in the fewest blocks that show every row, if they
    /// fit across `width`, with names shortened where that is enough;
    /// otherwise in one block (rows past the bottom are cut), its names
    /// shortened to fit.
    fn fit(
        rows: &mut [TesterRow],
        rows_fit: usize,
        width: f32,
        measure: impl Fn(&str) -> f32,
    ) -> Self {
        let min_name = min_name_width(&measure);
        let grid = ListGrid::new(rows.len(), rows_fit, usize::MAX, 0);
        let mut layout = Self {
            grid,
            blocks: rows
                .chunks(grid.rows)
                .map(|block| column_widths(block, &measure))
                .collect(),
        };
        if layout.width() > width && layout.name_room(width) < min_name {
            layout = Self {
                grid: ListGrid::new(rows.len(), rows_fit, 1, 0),
                // As wide as the widest rows, the cut ones included.
                blocks: vec![column_widths(rows, &measure)],
            };
        }
        if layout.width() <= width {
            return layout;
        }
        let room = layout.name_room(width).max(min_name);
        for row in rows.iter_mut() {
            row.name = shorten(&row.name, room, &measure);
        }
        for block in &mut layout.blocks {
            block[0] = block[0].min(room);
        }
        layout
    }

    fn block_width([name, key, buttons]: &[f32; 3]) -> f32 {
        name + CELL_GAP + key + CELL_GAP + buttons
    }

    fn width(&self) -> f32 {
        let gaps = COL_GAP * (self.blocks.len() as f32 - 1.0);
        self.blocks.iter().map(Self::block_width).sum::<f32>() + gaps
    }

    /// How wide each block's names can be for the table to fit `width`,
    /// with the same room in every block.
    fn name_room(&self, width: f32) -> f32 {
        let names: f32 = self.blocks.iter().map(|block| block[0]).sum();
        (width - (self.width() - names)) / self.blocks.len() as f32
    }
}

fn column_widths(rows: &[TesterRow], measure: impl Fn(&str) -> f32) -> [f32; 3] {
    let widest = |column: fn(&TesterRow) -> &str| {
        rows.iter()
            .map(|row| measure(column(row)))
            .fold(0.0_f32, f32::max)
    };
    [
        widest(|row| &row.name),
        widest(|row| &row.key),
        widest(|row| &row.buttons),
    ]
}

/// From one row to the next.
const LINE_H: f32 = crate::font::MONOGRAM_SIZE as f32;

fn footer_y(res: Resolution) -> f32 {
    res.h - crate::font::MONOGRAM_SIZE as f32 - 4.0
}

/// How many rows fit between `body_y` and the footer.
fn rows_fit(body_y: f32, res: Resolution) -> usize {
    rows_between(body_y, footer_y(res) - 2.0, LINE_H)
}

/// Whether a menu on a screen of `res` shows all of `actions`, with the
/// engine's bindings.
#[cfg(test)]
pub(super) fn shows_every_action(
    actions: &ShownActions,
    res: Resolution,
    measure: impl Fn(&str) -> f32,
) -> bool {
    let mut rows = tester_rows(actions, &Bindings::default(), GamepadFamily::Xbox);
    let rows_fit = rows_fit(super::BODY_Y, res);
    let layout = TesterLayout::fit(&mut rows, rows_fit, list_width(res), measure);
    layout.grid.shows_all() && layout.width() <= list_width(res)
}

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
        res: Resolution,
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
        let footer_y = footer_y(res);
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
        // the default 320x180).
        let line_h = LINE_H;
        let mut rows = tester_rows(&self.actions, &maps.bindings, gamepad_family);
        let layout = TesterLayout::fit(&mut rows, rows_fit(body_y, res), list_width(res), |text| {
            font.measure_text(text, size, 0.0).x
        });
        let left = ((res.w - layout.width()) * 0.5).round();
        let block_x: Vec<f32> = layout
            .blocks
            .iter()
            .scan(left, |x, block| {
                let this = *x;
                *x += TesterLayout::block_width(block) + COL_GAP;
                Some(this)
            })
            .collect();

        for (i, line) in rows.iter().enumerate() {
            let Some((col, row)) = layout.grid.cell(i) else {
                continue;
            };
            let [name_w, key_w, _] = layout.blocks[col];
            let block_w = TesterLayout::block_width(&layout.blocks[col]);
            let x = block_x[col];
            let y = body_y + row as f32 * line_h;
            // A held action's row lights up: white bar, black text.
            let held = self.tester_input[line.action];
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
                (x, &line.name),
                (x + name_w + CELL_GAP, &line.key),
                (x + name_w + key_w + CELL_GAP * 2.0, &line.buttons),
            ];
            for (cx, text) in cells {
                d.draw_text_ex(font, text, Vector2::new(cx, y), size, 0.0, ink);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::ACTION_NAMES;

    /// The bundled font is 6 pixels a character.
    fn measure(text: &str) -> f32 {
        text.chars().count() as f32 * 6.0
    }

    /// The table of a game with the engine's bindings.
    fn rows(actions: ShownActions) -> Vec<TesterRow> {
        tester_rows(&actions, &Bindings::default(), GamepadFamily::Xbox)
    }

    fn row(action: usize, name: &str, key: &str, buttons: &str) -> TesterRow {
        TesterRow {
            action,
            name: name.into(),
            key: key.into(),
            buttons: buttons.into(),
        }
    }

    #[test]
    fn the_tester_lists_the_named_actions_with_their_own_bindings() {
        assert_eq!(
            rows(ShownActions::named(r#"BTN1 = "Jump", LEFT = "Walk left""#)),
            [
                row(0, "Walk left", "A", "Left"),
                row(4, "Jump", "J", "A"),
                row(5, "BTN2", "K", "B"),
            ]
        );
    }

    #[test]
    fn a_game_without_names_keeps_its_layout_at_every_width() {
        for (width, blocks) in [(304.0, 2), (184.0, 2), (144.0, 1), (60.0, 1)] {
            let mut rows = rows(ShownActions::default());
            let layout = TesterLayout::fit(&mut rows, 8, width, measure);
            assert_eq!(layout.blocks.len(), blocks, "{width}");
            let names: Vec<&str> = rows.iter().map(|row| row.name.as_str()).collect();
            assert_eq!(names, ACTION_NAMES, "{width}");
        }
    }

    /// Six actions in a 160x90 game: two blocks fit, though they leave less
    /// room than an engine name takes.
    #[test]
    fn short_names_keep_blocks_that_fit() {
        let mut rows = rows(ShownActions::named(
            r#"LEFT = "Left", RIGHT = "Right", BTN1 = "Jump", BTN2 = "Run", BTN3 = "Hit",
               BTN4 = "Use""#,
        ));
        let layout = TesterLayout::fit(&mut rows, 3, 144.0, measure);
        assert_eq!(layout.blocks.len(), 2);
        assert!(layout.grid.shows_all());
        assert_eq!(rows[1].name, "Right");
    }

    #[test]
    fn long_names_are_cut_so_that_every_action_stays_on_the_screen() {
        let named: Vec<String> = ACTION_NAMES
            .iter()
            .map(|action| format!("{action} = 'Reach for the lantern'"))
            .collect();
        let mut rows = rows(ShownActions::named(&named.join(", ")));
        let layout = TesterLayout::fit(&mut rows, 8, 304.0, measure);
        assert!(layout.grid.shows_all());
        assert!(layout.width() <= 304.0, "{}", layout.width());
        for row in &rows {
            assert!(row.name.starts_with("Reach"), "{row:?}");
            assert!(row.name.ends_with('…'), "{row:?}");
        }
    }
}
