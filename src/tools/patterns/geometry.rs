//! Where the Patterns tab's grid puts its cells, as pure functions so the
//! mouse math is tested without a window.

use sola_raylib::prelude::{Rectangle, Vector2};

/// The pattern grid's placement: a row-number gutter, then one column per
/// track, rows from `first_row` down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Grid {
    /// The grid's top-left corner, gutter included.
    pub origin: Vector2,
    pub gutter: f32,
    pub col_w: f32,
    pub row_h: f32,
    /// How many rows fit on screen.
    pub rows_visible: usize,
}

impl Grid {
    /// The cell (track, row) under `mouse`, or `None` when the mouse is on
    /// the gutter, off the grid, or past the end of that track (`lens`
    /// holds each track's length).
    pub(crate) fn cell_at(
        &self,
        mouse: Vector2,
        first_row: usize,
        lens: &[usize],
    ) -> Option<(usize, usize)> {
        let x = mouse.x - self.origin.x - self.gutter;
        let y = mouse.y - self.origin.y;
        if x < 0.0 || y < 0.0 || self.col_w <= 0.0 || self.row_h <= 0.0 {
            return None;
        }
        let track = (x / self.col_w) as usize;
        let shown = (y / self.row_h) as usize;
        if shown >= self.rows_visible {
            return None;
        }
        let row = first_row + shown;
        (row < *lens.get(track)?).then_some((track, row))
    }

    /// The cell nearest `mouse` among `tracks` tracks of `rows` rows, for
    /// a drag that leaves the grid: the mouse is held to the tracks and to
    /// the rows on screen.
    pub(crate) fn cell_at_clamped(
        &self,
        mouse: Vector2,
        first_row: usize,
        tracks: usize,
        rows: usize,
    ) -> (usize, usize) {
        let x = (mouse.x - self.origin.x - self.gutter).max(0.0);
        let y = (mouse.y - self.origin.y).max(0.0);
        let track = (x / self.col_w.max(1.0)) as usize;
        let shown = ((y / self.row_h.max(1.0)) as usize).min(self.rows_visible.saturating_sub(1));
        let row = (first_row + shown).min(rows.saturating_sub(1));
        (track.min(tracks.saturating_sub(1)), row)
    }

    /// The rectangle of cell (`track`, `row`) with `first_row` at the top.
    /// Rows above `first_row` land above the grid.
    pub(crate) fn cell_rect(&self, track: usize, row: usize, first_row: usize) -> Rectangle {
        let shown = row as f32 - first_row as f32;
        Rectangle::new(
            self.origin.x + self.gutter + track as f32 * self.col_w,
            self.origin.y + shown * self.row_h,
            self.col_w,
            self.row_h,
        )
    }

    /// The first row to show so the cursor's row is on screen: unchanged
    /// while it is, else scrolled just far enough.
    pub(crate) fn first_row_showing(&self, cursor_row: usize, first_row: usize) -> usize {
        let visible = self.rows_visible.max(1);
        if cursor_row < first_row {
            cursor_row
        } else if cursor_row >= first_row + visible {
            cursor_row + 1 - visible
        } else {
            first_row
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRID: Grid = Grid {
        origin: Vector2 { x: 30.0, y: 200.0 },
        gutter: 40.0,
        col_w: 112.0,
        row_h: 22.0,
        rows_visible: 20,
    };

    fn at(x: f32, y: f32) -> Vector2 {
        Vector2::new(x, y)
    }

    #[test]
    fn a_click_in_a_cell_picks_its_track_and_row() {
        let lens = [16, 16, 16];
        assert_eq!(GRID.cell_at(at(71.0, 201.0), 0, &lens), Some((0, 0)));
        // Second track, third row.
        assert_eq!(
            GRID.cell_at(at(70.0 + 112.0, 200.0 + 44.0), 0, &lens),
            Some((1, 2))
        );
        assert_eq!(
            GRID.cell_at(at(70.0 + 335.9, 200.0 + 21.9), 0, &lens),
            Some((2, 0))
        );
    }

    #[test]
    fn the_gutter_and_outside_the_grid_are_no_cell() {
        let lens = [16, 16];
        assert_eq!(GRID.cell_at(at(69.0, 210.0), 0, &lens), None, "gutter");
        assert_eq!(
            GRID.cell_at(at(70.0 + 224.0, 210.0), 0, &lens),
            None,
            "right of the tracks"
        );
        assert_eq!(GRID.cell_at(at(100.0, 199.0), 0, &lens), None, "above");
        assert_eq!(
            GRID.cell_at(at(100.0, 200.0 + 440.0), 0, &lens),
            None,
            "below the rows shown"
        );
        assert_eq!(
            GRID.cell_at(at(10.0, 210.0), 0, &lens),
            None,
            "left of the grid"
        );
    }

    #[test]
    fn a_scrolled_grid_counts_rows_from_the_first_row_shown() {
        let lens = [64];
        assert_eq!(
            GRID.cell_at(at(100.0, 200.0 + 22.0), 30, &lens),
            Some((0, 31))
        );
    }

    #[test]
    fn a_cells_rectangle_is_where_a_click_finds_it() {
        let lens = [64, 64, 64];
        for (track, row, first) in [(0, 0, 0), (2, 7, 0), (1, 40, 30)] {
            let r = GRID.cell_rect(track, row, first);
            assert_eq!((r.width, r.height), (112.0, 22.0));
            let centre = at(r.x + r.width / 2.0, r.y + r.height / 2.0);
            assert_eq!(GRID.cell_at(centre, first, &lens), Some((track, row)));
        }
    }

    #[test]
    fn scrolling_follows_the_cursor_only_when_it_leaves_the_rows_shown() {
        // 20 rows shown.
        assert_eq!(GRID.first_row_showing(5, 0), 0, "already shown");
        assert_eq!(GRID.first_row_showing(19, 0), 0, "last row shown");
        assert_eq!(GRID.first_row_showing(20, 0), 1, "one past the bottom");
        assert_eq!(GRID.first_row_showing(63, 0), 44, "far below");
        assert_eq!(GRID.first_row_showing(3, 10), 3, "above");
        assert_eq!(GRID.first_row_showing(12, 10), 10, "inside");
    }

    #[test]
    fn a_row_past_a_shorter_tracks_end_is_no_cell() {
        let lens = [16, 4];
        assert_eq!(
            GRID.cell_at(at(70.0 + 120.0, 200.0 + 22.0 * 4.0), 0, &lens),
            None
        );
        assert_eq!(
            GRID.cell_at(at(80.0, 200.0 + 22.0 * 4.0), 0, &lens),
            Some((0, 4))
        );
    }

    #[test]
    fn a_drag_off_the_grid_clamps_to_its_nearest_cell() {
        // 3 tracks, 16 rows, 20 rows shown.
        let cell = |x, y, first| GRID.cell_at_clamped(at(x, y), first, 3, 16);
        assert_eq!(cell(100.0, 210.0, 0), (0, 0), "inside");
        assert_eq!(cell(10.0, 100.0, 0), (0, 0), "above and left");
        assert_eq!(
            cell(2000.0, 2000.0, 0),
            (2, 15),
            "below and right: the last row"
        );
        assert_eq!(cell(70.0 + 112.0, 200.0 + 44.0, 0), (1, 2));
        // Scrolled: rows above the first shown clamp to it.
        assert_eq!(cell(100.0, 100.0, 4), (0, 4));
    }
}
