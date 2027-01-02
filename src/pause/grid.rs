//! Layout for the input screens' per-action lists. Thirteen rows don't
//! fit one column at the default 320x180, so the list wraps into side
//! by side columns when the screen is wide enough, and otherwise scrolls
//! a one-column window that keeps the focused row in view. A game picks
//! its actions' names, so one too long for the screen is cut with an
//! ellipsis.

use crate::config::Resolution;
use crate::input::ACTION_NAMES;
use crate::palette::{self, Pal};
use sola_raylib::prelude::*;

/// Which rows of a `count`-row list are drawn, and where.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ListGrid {
    /// Columns drawn side by side.
    pub cols: usize,
    /// Rows per column.
    pub rows: usize,
    /// First list row drawn (non-zero only when scrolling).
    first: usize,
    count: usize,
}

impl ListGrid {
    /// Lays out `count` rows on a screen with room for `rows_fit` rows
    /// and `cols_fit` columns. When everything fits, the list fills the
    /// fewest columns that hold it, top to bottom then left to right.
    /// Otherwise it is one column scrolled so `focus` stays visible.
    pub fn new(count: usize, rows_fit: usize, cols_fit: usize, focus: usize) -> Self {
        let rows_fit = rows_fit.max(1);
        let cols_fit = cols_fit.max(1);
        if count <= rows_fit.saturating_mul(cols_fit) {
            let cols = count.div_ceil(rows_fit).max(1);
            let rows = count.div_ceil(cols);
            return Self {
                cols,
                rows,
                first: 0,
                count,
            };
        }
        let first = focus
            .saturating_sub(rows_fit / 2)
            .min(count.saturating_sub(rows_fit));
        Self {
            cols: 1,
            rows: rows_fit,
            first,
            count,
        }
    }

    /// `(column, row)` of list row `i`, or `None` when it's scrolled out
    /// of view.
    pub fn cell(&self, i: usize) -> Option<(usize, usize)> {
        if i < self.first || i >= self.count {
            return None;
        }
        let k = i - self.first;
        let (col, row) = (k / self.rows, k % self.rows);
        (col < self.cols).then_some((col, row))
    }

    /// Whether every row is on screen.
    #[cfg(test)]
    pub fn shows_all(&self) -> bool {
        (0..self.count).all(|i| self.cell(i).is_some())
    }
}

/// Gap between side by side list columns.
pub(super) const COL_GAP: f32 = 12.0;

/// Horizontal room for list columns: inside the menu border with a
/// little air on each side.
pub(super) fn list_width(res: Resolution) -> f32 {
    res.w - 16.0
}

/// Width of the widest name the engine gives an action. No name is cut
/// shorter than this, so the engine's own always show whole.
pub(super) fn min_name_width(measure: impl Fn(&str) -> f32) -> f32 {
    ACTION_NAMES.map(measure).into_iter().fold(0.0, f32::max)
}

/// `text`, with its end cut for an ellipsis when it is wider than `width`.
pub(super) fn shorten(text: &str, width: f32, measure: impl Fn(&str) -> f32) -> String {
    if measure(text) <= width {
        return text.to_owned();
    }
    let mut kept = text.to_owned();
    while kept.pop().is_some() {
        let cut = format!("{}…", kept.trim_end());
        if measure(&cut) <= width {
            return cut;
        }
    }
    String::new()
}

/// One Key Config / Pad Config screen: the prompt, one "NAME: binding"
/// row per action shown with the action awaiting input highlighted, and the
/// hotkey footer.
pub(super) struct CaptureScreen<'a> {
    /// What the screen asks for: `Press key for`.
    pub ask: &'a str,
    /// The same in one word, for a name that leaves no room for `ask`.
    pub short_ask: &'a str,
    /// Each action's name and what it is bound to.
    pub rows: &'a [(&'a str, &'a str)],
    /// The row of the action awaiting input.
    pub focus: usize,
    pub hints: Hints,
}

/// A capture screen's hotkeys: on one line when it fits, else `stacked`.
#[derive(Clone, Copy)]
pub(super) struct Hints {
    pub one_line: &'static str,
    pub stacked: &'static [&'static str],
}

impl Hints {
    fn fit_one_line(self, res: Resolution, measure: impl Fn(&str) -> f32) -> bool {
        measure(self.one_line) + 16.0 <= res.w
    }

    /// The lines to draw, from [`Hints::top`] down, [`HINT_LINE_H`] apart.
    pub fn lines(self, res: Resolution, measure: impl Fn(&str) -> f32) -> Vec<&'static str> {
        if self.fit_one_line(res, measure) {
            vec![self.one_line]
        } else {
            self.stacked.to_vec()
        }
    }

    fn top(self, res: Resolution, measure: impl Fn(&str) -> f32) -> f32 {
        if self.fit_one_line(res, measure) {
            return res.h - SIZE - 8.0;
        }
        let n = self.stacked.len() as f32;
        res.h - (SIZE * n + 2.0 * (n - 1.0)) - 4.0
    }
}

/// Text height of the menu's font.
const SIZE: f32 = crate::font::MONOGRAM_SIZE as f32;
/// From one stacked hint to the next.
const HINT_LINE_H: f32 = SIZE + 2.0;
/// From one action's row to the next.
const ROW_H: f32 = SIZE + 2.0;

impl CaptureScreen<'_> {
    /// The question, on a screen `width` wide.
    fn prompt(&self, width: f32, measure: impl Fn(&str) -> f32) -> String {
        let name = self.rows[self.focus].0;
        let full = format!("{}: {name}", self.ask);
        if measure(&full) <= width {
            full
        } else {
            let room = width - 16.0;
            shorten(&format!("{}: {name}", self.short_ask), room, measure)
        }
    }

    /// The rows' text. Only the name is ever cut, never the binding.
    fn row_texts(&self, width: f32, measure: impl Fn(&str) -> f32) -> Vec<String> {
        let min = min_name_width(&measure);
        self.rows
            .iter()
            .map(|(name, bound)| {
                let bound = format!(": {bound}");
                let room = (width - measure(&bound)).max(min);
                shorten(name, room, &measure) + &bound
            })
            .collect()
    }

    /// Where the rows go, on a screen whose prompt is at height `y`: they
    /// fill whatever height the hints leave.
    pub(super) fn list(&self, y: f32, res: Resolution, measure: impl Fn(&str) -> f32) -> List {
        let rows = self.row_texts(list_width(res), &measure);
        let row_w = rows.iter().map(|row| measure(row)).fold(0.0, f32::max);
        let top = y + ROW_H * 1.5;
        let grid = ListGrid::new(
            rows.len(),
            rows_between(top, self.hints.top(res, &measure) - 2.0, ROW_H),
            cols_across(list_width(res), row_w, COL_GAP),
            self.focus,
        );
        List {
            rows,
            row_w,
            top,
            grid,
        }
    }
}

/// A capture screen's list, laid out.
pub(super) struct List {
    rows: Vec<String>,
    /// The widest row's width.
    row_w: f32,
    /// The first row's height on the screen.
    top: f32,
    pub grid: ListGrid,
}

pub(super) fn draw_capture_screen<D: RaylibDraw>(
    d: &mut D,
    font: &Font,
    screen: CaptureScreen<'_>,
    y: f32,
    res: Resolution,
) {
    let size = SIZE;
    let color = palette::engine_color(Pal::White);

    let measure = |text: &str| font.measure_text(text, size, 0.0).x;
    let centred = |text: &str| ((res.w - measure(text)) * 0.5).round();
    let prompt = screen.prompt(res.w, measure);
    d.draw_text_ex(
        font,
        &prompt,
        Vector2::new(centred(&prompt), y),
        size,
        0.0,
        color,
    );

    let mut hint_y = screen.hints.top(res, measure);
    for line in screen.hints.lines(res, measure) {
        let at = Vector2::new(centred(line), hint_y);
        d.draw_text_ex(font, line, at, size, 0.0, color);
        hint_y += HINT_LINE_H;
    }

    let List {
        rows,
        row_w,
        top,
        grid,
    } = screen.list(y, res, measure);
    let total_w = row_w * grid.cols as f32 + COL_GAP * (grid.cols as f32 - 1.0);
    let left = ((res.w - total_w) * 0.5).round();
    for (i, row) in rows.iter().enumerate() {
        let Some((col, r)) = grid.cell(i) else {
            continue;
        };
        let x = left + col as f32 * (row_w + COL_GAP);
        let ry = top + r as f32 * ROW_H;
        // Highlight the row awaiting input so the eye snaps to it
        // without parsing the prompt.
        if i == screen.focus {
            d.draw_rectangle(
                x as i32 - 4,
                ry as i32 - 1,
                row_w as i32 + 8,
                ROW_H as i32,
                color.alpha(0.25),
            );
        }
        d.draw_text_ex(font, row, Vector2::new(x, ry), size, 0.0, color);
    }
}

/// How many `line_h` rows fit between `top` and `bottom`.
pub(super) fn rows_between(top: f32, bottom: f32, line_h: f32) -> usize {
    ((bottom - top) / line_h).floor().max(0.0) as usize
}

/// How many `col_w`-wide columns, `gap` apart, fit across `width`.
pub(super) fn cols_across(width: f32, col_w: f32, gap: f32) -> usize {
    (((width + gap) / (col_w + gap)).floor().max(1.0)) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_that_fits_one_column_stays_in_one() {
        let g = ListGrid::new(7, 7, 2, 0);
        assert_eq!((g.cols, g.rows), (1, 7));
        assert!(g.shows_all());
        assert_eq!(g.cell(6), Some((0, 6)));
    }

    #[test]
    fn thirteen_rows_wrap_into_two_columns_of_seven() {
        let g = ListGrid::new(13, 7, 2, 0);
        assert_eq!((g.cols, g.rows), (2, 7));
        assert!(g.shows_all());
        assert_eq!(g.cell(0), Some((0, 0)));
        assert_eq!(g.cell(6), Some((0, 6)));
        assert_eq!(g.cell(7), Some((1, 0)));
        assert_eq!(g.cell(12), Some((1, 5)));
    }

    #[test]
    fn a_list_too_big_for_the_screen_scrolls_to_keep_the_focus_visible() {
        // A narrow, short game: one column of five rows.
        let top = ListGrid::new(13, 5, 1, 0);
        assert_eq!(top.cell(0), Some((0, 0)));
        assert_eq!(top.cell(5), None);

        let mid = ListGrid::new(13, 5, 1, 6);
        assert_eq!(mid.cell(6), Some((0, 2)), "focus sits mid-window");
        assert_eq!(mid.cell(3), None);

        let end = ListGrid::new(13, 5, 1, 12);
        assert_eq!(end.cell(12), Some((0, 4)), "window stops at the end");
        assert_eq!(end.cell(8), Some((0, 0)));
        assert!(!end.shows_all());
    }

    /// The bundled font is 6 pixels a character.
    fn measure(text: &str) -> f32 {
        text.chars().count() as f32 * 6.0
    }

    fn asking<'a>(rows: &'a [(&'a str, &'a str)]) -> CaptureScreen<'a> {
        CaptureScreen {
            ask: "Press key for",
            short_ask: "Key",
            rows,
            focus: 0,
            hints: Hints {
                one_line: "",
                stacked: &[],
            },
        }
    }

    #[test]
    fn a_name_that_fits_is_asked_for_and_listed_whole() {
        let rows = [("Left arm", "D"), ("BTN1", "--")];
        let screen = asking(&rows);
        assert_eq!(screen.prompt(320.0, measure), "Press key for: Left arm");
        assert_eq!(
            screen.row_texts(304.0, measure),
            ["Left arm: D", "BTN1: --"]
        );
    }

    #[test]
    fn a_long_name_shortens_the_question_before_itself() {
        let prompt = |name| asking(&[(name, "--")]).prompt(128.0, measure);
        assert_eq!(prompt("SELECT"), "Press key for: SELECT");
        assert_eq!(prompt("Left arm"), "Key: Left arm");
        assert_eq!(prompt("Left shoulder button"), "Key: Left shoulde…");
    }

    #[test]
    fn a_long_name_is_cut_in_its_row_and_the_binding_stays() {
        let rows = [
            ("Pick up the lantern", "Backslash"),
            ("SELECT", "Backslash"),
        ];
        let texts = asking(&rows).row_texts(96.0, measure);
        assert_eq!(texts, ["Pick…: Backslash", "SELECT: Backslash"]);
    }

    #[test]
    fn cutting_a_name_counts_characters_not_bytes() {
        assert_eq!(shorten("éééé", 18.0, measure), "éé…");
        assert_eq!(shorten("éééé", 1.0, measure), "");
    }

    #[test]
    fn rows_and_columns_count_whole_cells_only() {
        assert_eq!(rows_between(57.0, 158.0, 14.0), 7);
        assert_eq!(rows_between(50.0, 40.0, 14.0), 0);
        assert_eq!(cols_across(304.0, 100.0, 16.0), 2);
        assert_eq!(cols_across(120.0, 100.0, 16.0), 1);
        assert_eq!(cols_across(50.0, 100.0, 16.0), 1, "never zero");
    }
}
