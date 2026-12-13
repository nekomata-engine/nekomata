//! Sheet view: a reusable viewport onto the project's sprite sheet.
//!
//! Owns zoom, pan, the `sprite_size` grid with its 1-based index
//! overlay, hit-testing the mouse against cells, and drawing
//! highlighted cells (each with an optional label). The widget doesn't
//! own the texture: the caller passes it in every frame, so reloading
//! `sprites.png` keeps zoom, pan and whatever selection the caller
//! holds.
//!
//! Input comes back as [`SheetEvent`]s: a click on one cell, a click
//! off the sheet, or a finished drag between two cells. A drag can be
//! read as a rectangle ([`cell_rect`], what the tilepicker copies) or
//! as a run of cells in drag order ([`cell_run`]).

use crate::tools::theme;
use sola_raylib::prelude::*;

const PAN_SPEED: f32 = 400.0; // pixels/second, dt-scaled
const ZOOM_STEP: f32 = 0.5;
const ZOOM_MIN: f32 = 0.5;
const ZOOM_MAX: f32 = 20.;
const BG_COLORS: [Color; 3] = [Color::GRAY, Color::BLACK, Color::WHITE];

/// Initial zoom factor. Picked so a typical 128x128 sprite sheet reads
/// at a comfortable size in the viewport on first open; user pans/zooms
/// from there. The `0` key reset returns to this zoom and re-centers.
const DEFAULT_ZOOM: f32 = 4.0;

/// One `sprite_size`×`sprite_size` cell of the sheet, 0-based.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Cell {
    pub col: i32,
    pub row: i32,
}

impl Cell {
    pub const fn new(col: i32, row: i32) -> Self {
        Self { col, row }
    }

    /// The 1-based `spr` index of this cell on a sheet `cols` cells wide.
    pub fn index(self, cols: i32) -> i32 {
        self.row * cols + self.col + 1
    }

    /// The cell a 1-based `spr` index names on a sheet `cols` cells wide,
    /// or `None` for an index below 1 or a sheet with no columns.
    pub fn from_index(index: i64, cols: i32) -> Option<Self> {
        if index < 1 || cols <= 0 {
            return None;
        }
        let i = i32::try_from(index - 1).ok()?;
        Some(Self::new(i % cols, i / cols))
    }
}

/// A rectangle of cells drawn outlined on the sheet, with an optional
/// label in its top-left corner (e.g. a play-order number).
pub(super) struct Highlight {
    pub cell: Cell,
    /// Size in cells (1×1 for a single cell).
    pub w: i32,
    pub h: i32,
    pub color: Color,
    pub label: Option<String>,
}

/// What the user did on the sheet this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SheetEvent {
    /// LMB pressed on a cell. Not emitted when LMB is the drag button.
    Clicked(Cell),
    /// LMB pressed inside the viewport but off the sheet.
    ClickedOff,
    /// The drag button was pressed on `start` and released over `end`
    /// (clamped to the sheet). A press and release on one cell gives
    /// `start == end`.
    Dragged { start: Cell, end: Cell },
}

pub(super) struct SheetView {
    /// Screen rect the sheet is drawn and clipped into.
    pub rect: Rectangle,
    /// Cell size, in pixels, of the sheet (the project's
    /// `_config().sprite_size`).
    pub sprite_size: i32,
    pub zoom: f32,
    /// Screen position of the sheet's top-left corner.
    pub pos: Vector2,
    pub show_overlay: bool,
    bg_idx: usize,
    drag_button: MouseButton,
    /// Cell where a drag started, while the drag button is held after
    /// pressing on the sheet.
    drag_start: Option<Cell>,
    /// True while a MMB pan is in progress (press started inside the
    /// viewport, button still held). Pressing MMB on panel chrome or
    /// outside the panel never starts a pan.
    mmb_panning: bool,
    /// True while a space+LMB pan is in progress. Latched on the LMB
    /// press frame when space is held; cleared when either is released.
    /// While set, LMB picking is suppressed so the same drag doesn't
    /// also pick a cell.
    space_panning: bool,
    /// Set after the first frame the view sees a texture and centers
    /// on it. The view is built before the sheet is loaded, so the
    /// centering has to happen lazily once dims are known. Reset (`0`
    /// key) clears it so the next frame re-centers. A reloaded sheet
    /// doesn't clear it, so zoom and pan survive the reload.
    auto_centered: bool,
}

impl SheetView {
    /// `drag_button` is the mouse button whose drag reports
    /// [`SheetEvent::Dragged`]. With `MOUSE_BUTTON_LEFT`, LMB presses
    /// no longer report [`SheetEvent::Clicked`] (a one-cell drag is the
    /// click).
    pub fn new(rect: Rectangle, sprite_size: i32, drag_button: MouseButton) -> Self {
        Self {
            rect,
            sprite_size,
            zoom: DEFAULT_ZOOM,
            pos: Vector2::new(rect.x + 40.0, rect.y + 40.0),
            show_overlay: true,
            bg_idx: 0,
            drag_button,
            drag_start: None,
            mmb_panning: false,
            space_panning: false,
            auto_centered: false,
        }
    }

    /// Whether `mouse` is inside the view's screen rect.
    pub fn contains(&self, mouse: Vector2) -> bool {
        mouse.x >= self.rect.x
            && mouse.x < self.rect.x + self.rect.width
            && mouse.y >= self.rect.y
            && mouse.y < self.rect.y + self.rect.height
    }

    /// Number of whole cell columns on a sheet `sheet_w` pixels wide.
    pub fn cols(&self, sheet_w: i32) -> i32 {
        if self.sprite_size <= 0 {
            return 0;
        }
        sheet_w / self.sprite_size
    }

    /// Whether `cell` lies on a `sheet_w`×`sheet_h` sheet.
    pub fn fits(&self, cell: Cell, sheet_w: i32, sheet_h: i32) -> bool {
        // Rows count the same way as columns, down the height.
        let rows = self.cols(sheet_h);
        cell.col >= 0 && cell.row >= 0 && cell.col < self.cols(sheet_w) && cell.row < rows
    }

    /// `sprites.png` was reloaded and is now `sheet_w`×`sheet_h`. Zoom
    /// and pan stay; a drag that started on a cell the new sheet lacks
    /// is dropped.
    pub fn sheet_reloaded(&mut self, sheet_w: i32, sheet_h: i32) {
        if self
            .drag_start
            .is_some_and(|c| !self.fits(c, sheet_w, sheet_h))
        {
            self.drag_start = None;
        }
    }

    /// The cell under `mouse`, or `None` off the sheet.
    pub fn cell_at(&self, mouse: Vector2, sheet_w: i32, sheet_h: i32) -> Option<Cell> {
        if self.sprite_size <= 0 || self.zoom <= 0.0 {
            return None;
        }
        let cell = self.sprite_size as f32 * self.zoom;
        let col = ((mouse.x - self.pos.x) / cell).floor() as i32;
        let row = ((mouse.y - self.pos.y) / cell).floor() as i32;
        let cols = sheet_w / self.sprite_size;
        let rows = sheet_h / self.sprite_size;
        if col < 0 || row < 0 || col >= cols || row >= rows {
            return None;
        }
        Some(Cell::new(col, row))
    }

    /// Like [`Self::cell_at`] but clamps to the nearest cell instead of
    /// returning `None`, so a drag can end outside the sheet.
    pub fn cell_at_clamped(&self, mouse: Vector2, sheet_w: i32, sheet_h: i32) -> Cell {
        let size = self.sprite_size.max(1);
        let cell = (size as f32 * self.zoom).max(f32::EPSILON);
        let col = ((mouse.x - self.pos.x) / cell).floor() as i32;
        let row = ((mouse.y - self.pos.y) / cell).floor() as i32;
        let cols = (sheet_w / size).max(1);
        let rows = (sheet_h / size).max(1);
        Cell::new(col.clamp(0, cols - 1), row.clamp(0, rows - 1))
    }

    /// The sheet pixel under `mouse`, or `None` off the sheet.
    pub fn pixel_at(&self, mouse: Vector2, sheet_w: i32, sheet_h: i32) -> Option<(i32, i32)> {
        if self.zoom <= 0.0 {
            return None;
        }
        let x = ((mouse.x - self.pos.x) / self.zoom).floor() as i32;
        let y = ((mouse.y - self.pos.y) / self.zoom).floor() as i32;
        if x < 0 || y < 0 || x >= sheet_w || y >= sheet_h {
            return None;
        }
        Some((x, y))
    }

    /// The drag in progress as (start, current end), for previews.
    pub fn pending_drag(&self, mouse: Vector2, sheet_w: i32, sheet_h: i32) -> Option<(Cell, Cell)> {
        let start = self.drag_start?;
        Some((start, self.cell_at_clamped(mouse, sheet_w, sheet_h)))
    }

    /// Zoom to `new_zoom`, keeping the sheet pixel under `mouse` fixed
    /// on screen.
    fn zoom_at(&mut self, mouse: Vector2, new_zoom: f32) {
        let wx = (mouse.x - self.pos.x) / self.zoom;
        let wy = (mouse.y - self.pos.y) / self.zoom;
        self.pos = Vector2::new(mouse.x - wx * new_zoom, mouse.y - wy * new_zoom);
        self.zoom = new_zoom;
    }

    /// Centers a `tex_w × tex_h` sheet at the current zoom.
    fn center_on(&mut self, tex_w: i32, tex_h: i32) {
        let img_w = tex_w as f32 * self.zoom;
        let img_h = tex_h as f32 * self.zoom;
        self.pos = Vector2::new(
            self.rect.x + (self.rect.width - img_w) * 0.5,
            self.rect.y + (self.rect.height - img_h) * 0.5,
        );
    }

    /// Handles pan (WASD, MMB drag, space+LMB drag), zoom (QE, wheel
    /// anchored on the cursor), `R` overlay, `B` background, `0` reset,
    /// and cell picking. Returns at most one event per frame.
    pub fn update(
        &mut self,
        rl: &mut RaylibHandle,
        texture: Option<&Texture2D>,
        dt: f32,
    ) -> Option<SheetEvent> {
        // WASD moves the camera, so the image translates opposite.
        let pan = PAN_SPEED * dt;
        if rl.is_key_down(KeyboardKey::KEY_A) {
            self.pos.x += pan;
        }
        if rl.is_key_down(KeyboardKey::KEY_D) {
            self.pos.x -= pan;
        }
        if rl.is_key_down(KeyboardKey::KEY_W) {
            self.pos.y += pan;
        }
        if rl.is_key_down(KeyboardKey::KEY_S) {
            self.pos.y -= pan;
        }
        if rl.is_key_pressed(KeyboardKey::KEY_Q) {
            self.zoom = (self.zoom - ZOOM_STEP).max(ZOOM_MIN);
        }
        if rl.is_key_pressed(KeyboardKey::KEY_E) {
            self.zoom = (self.zoom + ZOOM_STEP).min(ZOOM_MAX);
        }
        if rl.is_key_pressed(KeyboardKey::KEY_R) {
            self.show_overlay = !self.show_overlay;
        }
        if rl.is_key_pressed(KeyboardKey::KEY_B) {
            self.bg_idx = (self.bg_idx + 1) % BG_COLORS.len();
        }
        if rl.is_key_pressed(KeyboardKey::KEY_ZERO) {
            self.auto_centered = false;
        }

        let tex = texture?;
        if self.sprite_size <= 0 {
            return None;
        }
        if !self.auto_centered {
            self.zoom = DEFAULT_ZOOM;
            self.center_on(tex.width, tex.height);
            self.auto_centered = true;
        }
        let mouse = rl.get_mouse_position();
        let in_view = self.contains(mouse);
        let space_held = rl.is_key_down(KeyboardKey::KEY_SPACE);

        // MMB drag-pan. Latch on press-in-viewport so a press starting
        // outside the panel can't grab the image when the mouse wanders in.
        if rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_MIDDLE) && in_view {
            self.mmb_panning = true;
        }
        if self.mmb_panning {
            if rl.is_mouse_button_down(MouseButton::MOUSE_BUTTON_MIDDLE) {
                let delta = rl.get_mouse_delta();
                self.pos.x += delta.x;
                self.pos.y += delta.y;
            } else {
                self.mmb_panning = false;
            }
        }

        // Space + LMB drag-pan, latched at press time so the same drag
        // can't double as a pick.
        if rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT) && space_held && in_view {
            self.space_panning = true;
        }
        if self.space_panning {
            if space_held && rl.is_mouse_button_down(MouseButton::MOUSE_BUTTON_LEFT) {
                let delta = rl.get_mouse_delta();
                self.pos.x += delta.x;
                self.pos.y += delta.y;
            } else {
                self.space_panning = false;
            }
        }

        // Wheel zoom, anchored on the cursor.
        let wheel = rl.get_mouse_wheel_move();
        if wheel != 0.0 && in_view {
            let new_zoom = (self.zoom + wheel * ZOOM_STEP).clamp(ZOOM_MIN, ZOOM_MAX);
            if new_zoom != self.zoom {
                self.zoom_at(mouse, new_zoom);
            }
        }

        let drag_is_left = self.drag_button == MouseButton::MOUSE_BUTTON_LEFT;
        if !drag_is_left
            && rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT)
            && !space_held
            && in_view
        {
            return Some(match self.cell_at(mouse, tex.width, tex.height) {
                Some(cell) => SheetEvent::Clicked(cell),
                None => SheetEvent::ClickedOff,
            });
        }

        // The drag press must land on the sheet so a stray press on the
        // panel chrome doesn't start a phantom drag.
        if rl.is_mouse_button_pressed(self.drag_button)
            && in_view
            && !(drag_is_left && space_held)
            && let Some(cell) = self.cell_at(mouse, tex.width, tex.height)
        {
            self.drag_start = Some(cell);
        }

        // Release finalizes the drag wherever the mouse ended up.
        if rl.is_mouse_button_released(self.drag_button)
            && let Some(start) = self.drag_start.take()
        {
            let end = self.cell_at_clamped(mouse, tex.width, tex.height);
            return Some(SheetEvent::Dragged { start, end });
        }

        None
    }

    /// Draws the background, the sheet, the grid and index overlay,
    /// then `highlights` in order, then the drag in progress, all
    /// clipped to the view rect.
    pub fn draw(
        &self,
        d: &mut RaylibDrawHandle,
        font: &Font,
        texture: Option<&Texture2D>,
        highlights: &[Highlight],
    ) {
        let r = self.rect;
        let (x, y, w, h) = (r.x as i32, r.y as i32, r.width as i32, r.height as i32);
        d.draw_rectangle(x, y, w, h, BG_COLORS[self.bg_idx]);

        let Some(tex) = texture else {
            return;
        };
        let mouse = d.get_mouse_position();
        let mut clip = d.begin_scissor_mode(x, y, w, h);
        clip.draw_texture_ex(tex, self.pos, 0., self.zoom, Color::WHITE);
        if self.show_overlay {
            self.draw_overlay(&mut clip, font, tex);
        }
        for hl in highlights {
            self.draw_highlight(&mut clip, font, hl);
        }
        if let Some((start, end)) = self.pending_drag(mouse, tex.width, tex.height)
            && self.sprite_size > 0
        {
            let (cell, cw, ch) = cell_rect(start, end);
            self.draw_highlight(
                &mut clip,
                font,
                &Highlight {
                    cell,
                    w: cw,
                    h: ch,
                    color: theme::ACCENT,
                    label: None,
                },
            );
        }
    }

    fn draw_highlight<T: RaylibDraw>(&self, d: &mut T, font: &Font, hl: &Highlight) {
        let sz = self.sprite_size as f32 * self.zoom;
        let x = self.pos.x + hl.cell.col as f32 * sz;
        let y = self.pos.y + hl.cell.row as f32 * sz;
        let thick = (self.zoom * 0.75).max(2.0);
        d.draw_rectangle_lines_ex(
            Rectangle::new(x, y, hl.w as f32 * sz, hl.h as f32 * sz),
            thick,
            hl.color,
        );
        if let Some(label) = &hl.label {
            let size = (crate::font::MONOGRAM_SIZE * 2) as f32;
            let at = Vector2::new(x + thick + 2.0, y + thick);
            let m = font.measure_text(label, size, 0.0);
            d.draw_rectangle_v(at, m, theme::BG);
            d.draw_text_ex(font, label, at, size, 0.0, hl.color);
        }
    }

    fn draw_overlay<T: RaylibDraw>(&self, d: &mut T, font: &Font, tex: &Texture2D) {
        let cols = tex.width / self.sprite_size;
        let rows = tex.height / self.sprite_size;
        if cols <= 0 || rows <= 0 {
            return;
        }
        let cell = self.sprite_size as f32 * self.zoom;
        // Semi-transparent cyan. Readable on any bg without a per-bg palette.
        let overlay = Color::new(0, 180, 200, 220);

        // 2× the design size: the same crisp integer scale as the rest
        // of the tools panel text. monogram is bitmap with POINT filter
        // so any integer multiple stays crisp.
        let size = (crate::font::MONOGRAM_SIZE * 2) as f32;
        for row in 0..rows {
            for col in 0..cols {
                let idx = Cell::new(col, row).index(cols);
                let x = self.pos.x + col as f32 * cell + 2.0;
                let y = self.pos.y + row as f32 * cell + 2.0;
                d.draw_text_ex(
                    font,
                    &idx.to_string(),
                    Vector2::new(x, y),
                    size,
                    0.0,
                    overlay,
                );
            }
        }

        let thick = (2.0 * self.zoom / 4.0).max(1.0);
        let w = tex.width as f32 * self.zoom;
        let h = tex.height as f32 * self.zoom;
        for r in 0..=rows {
            let y = self.pos.y + r as f32 * cell;
            d.draw_line_ex(
                Vector2::new(self.pos.x, y),
                Vector2::new(self.pos.x + w, y),
                thick,
                overlay,
            );
        }
        for c in 0..=cols {
            let x = self.pos.x + c as f32 * cell;
            d.draw_line_ex(
                Vector2::new(x, self.pos.y),
                Vector2::new(x, self.pos.y + h),
                thick,
                overlay,
            );
        }
    }
}

/// Two cells → the top-left cell and size in cells of the rectangle
/// spanning both, inclusive (one cell gives 1×1).
pub(super) fn cell_rect(a: Cell, b: Cell) -> (Cell, i32, i32) {
    (
        Cell::new(a.col.min(b.col), a.row.min(b.row)),
        (a.col - b.col).abs() + 1,
        (a.row - b.row).abs() + 1,
    )
}

/// The cells of the rectangle spanning `start` and `end`, row by row,
/// in the drag's direction: rows run from `start`'s row toward `end`'s,
/// and within a row columns run from `start`'s column toward `end`'s.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used by the animation editor's sheet drawer")
)]
pub(super) fn cell_run(start: Cell, end: Cell) -> Vec<Cell> {
    let col_step = if end.col < start.col { -1 } else { 1 };
    let row_step = if end.row < start.row { -1 } else { 1 };
    let cols = (end.col - start.col).abs() + 1;
    let rows = (end.row - start.row).abs() + 1;
    let mut run = Vec::with_capacity((cols * rows) as usize);
    for r in 0..rows {
        for c in 0..cols {
            run.push(Cell::new(
                start.col + c * col_step,
                start.row + r * row_step,
            ));
        }
    }
    run
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view_at(x: f32, y: f32, zoom: f32, sprite_size: i32) -> SheetView {
        let mut v = SheetView::new(
            Rectangle::new(0.0, 0.0, 800.0, 600.0),
            sprite_size,
            MouseButton::MOUSE_BUTTON_RIGHT,
        );
        v.pos = Vector2::new(x, y);
        v.zoom = zoom;
        v
    }

    fn cells(v: &[(i32, i32)]) -> Vec<Cell> {
        v.iter().map(|&(c, r)| Cell::new(c, r)).collect()
    }

    #[test]
    fn run_left_to_right_is_row_major() {
        let run = cell_run(Cell::new(1, 0), Cell::new(3, 1));
        assert_eq!(
            run,
            cells(&[(1, 0), (2, 0), (3, 0), (1, 1), (2, 1), (3, 1)])
        );
    }

    #[test]
    fn run_right_to_left_counts_columns_down() {
        let run = cell_run(Cell::new(3, 2), Cell::new(1, 2));
        assert_eq!(run, cells(&[(3, 2), (2, 2), (1, 2)]));
    }

    #[test]
    fn run_bottom_up_starts_on_the_start_row() {
        let run = cell_run(Cell::new(0, 1), Cell::new(1, 0));
        assert_eq!(run, cells(&[(0, 1), (1, 1), (0, 0), (1, 0)]));
    }

    #[test]
    fn run_up_and_left_reverses_both() {
        let run = cell_run(Cell::new(1, 1), Cell::new(0, 0));
        assert_eq!(run, cells(&[(1, 1), (0, 1), (1, 0), (0, 0)]));
    }

    #[test]
    fn run_of_one_cell_is_that_cell() {
        assert_eq!(cell_run(Cell::new(4, 2), Cell::new(4, 2)), cells(&[(4, 2)]));
    }

    #[test]
    fn cell_index_is_one_based_row_major() {
        // 8 columns: (0,0) is spr 1, (7,0) is 8, (0,1) is 9.
        assert_eq!(Cell::new(0, 0).index(8), 1);
        assert_eq!(Cell::new(7, 0).index(8), 8);
        assert_eq!(Cell::new(0, 1).index(8), 9);
        assert_eq!(Cell::new(2, 3).index(8), 27);
    }

    #[test]
    fn cell_at_inside_image() {
        // 16-px cells at zoom 2 → 32 screen-px per cell. Mouse one
        // pixel inside cell (1, 0).
        let v = view_at(100.0, 50.0, 2.0, 16);
        assert_eq!(
            v.cell_at(Vector2::new(133.0, 51.0), 128, 64),
            Some(Cell::new(1, 0))
        );
    }

    #[test]
    fn cell_at_returns_none_outside_image() {
        let v = view_at(100.0, 50.0, 1.0, 16);
        assert!(v.cell_at(Vector2::new(50.0, 50.0), 128, 64).is_none());
        // Just past the right edge of a 128-px-wide sheet at zoom 1.
        assert!(v.cell_at(Vector2::new(229.0, 55.0), 128, 64).is_none());
        // Just past the bottom edge.
        assert!(v.cell_at(Vector2::new(105.0, 114.0), 128, 64).is_none());
    }

    #[test]
    fn cell_at_respects_sprite_size() {
        // 8-px cells at zoom 1: pixel (15, 0) is column 1.
        let v = view_at(0.0, 0.0, 1.0, 8);
        assert_eq!(
            v.cell_at(Vector2::new(15.0, 0.0), 64, 32),
            Some(Cell::new(1, 0))
        );
        // 32-px cells: same pixel is column 0.
        let v = view_at(0.0, 0.0, 1.0, 32);
        assert_eq!(
            v.cell_at(Vector2::new(15.0, 0.0), 128, 64),
            Some(Cell::new(0, 0))
        );
    }

    #[test]
    fn cell_at_ignores_a_partial_last_column() {
        // A 20-px-wide sheet of 16-px cells has one whole column; the
        // 4-px sliver past it is not a cell.
        let v = view_at(0.0, 0.0, 1.0, 16);
        assert!(v.cell_at(Vector2::new(17.0, 1.0), 20, 16).is_none());
        assert_eq!(v.cols(20), 1);
    }

    #[test]
    fn cell_at_clamped_pulls_back_when_outside() {
        // 16-px cells × zoom 2, 4×2 cell sheet (64×32).
        let v = view_at(0.0, 0.0, 2.0, 16);
        assert_eq!(
            v.cell_at_clamped(Vector2::new(-50.0, -50.0), 64, 32),
            Cell::new(0, 0)
        );
        assert_eq!(
            v.cell_at_clamped(Vector2::new(9999.0, 9999.0), 64, 32),
            Cell::new(3, 1)
        );
    }

    #[test]
    fn a_sprite_index_finds_its_cell_and_back() {
        assert_eq!(Cell::from_index(1, 16), Some(Cell::new(0, 0)));
        assert_eq!(Cell::from_index(18, 16), Some(Cell::new(1, 1)));
        assert_eq!(Cell::new(1, 1).index(16), 18);
        assert_eq!(Cell::from_index(0, 16), None);
        assert_eq!(Cell::from_index(-3, 16), None);
        assert_eq!(Cell::from_index(5, 0), None);
    }

    #[test]
    fn cell_rect_handles_any_drag_direction() {
        let rect = |a: (i32, i32), b: (i32, i32)| {
            let (c, w, h) = cell_rect(Cell::new(a.0, a.1), Cell::new(b.0, b.1));
            (c.col, c.row, w, h)
        };
        assert_eq!(rect((1, 1), (3, 4)), (1, 1, 3, 4));
        assert_eq!(rect((3, 4), (1, 1)), (1, 1, 3, 4));
        assert_eq!(rect((5, 0), (2, 2)), (2, 0, 4, 3));
        assert_eq!(rect((0, 5), (4, 1)), (0, 1, 5, 5));
        // A click without dragging is 1×1, not 0×0.
        assert_eq!(rect((2, 3), (2, 3)), (2, 3, 1, 1));
    }

    #[test]
    fn pixel_at_inside_and_outside_image() {
        // Zoom 4: mouse 10,6 past the origin → sheet pixel (2, 1).
        let v = view_at(100.0, 50.0, 4.0, 16);
        assert_eq!(v.pixel_at(Vector2::new(110.0, 56.0), 32, 32), Some((2, 1)));
        let v = view_at(0.0, 0.0, 1.0, 16);
        assert!(v.pixel_at(Vector2::new(-1.0, 0.0), 32, 32).is_none());
        assert!(v.pixel_at(Vector2::new(32.0, 0.0), 32, 32).is_none());
        assert!(v.pixel_at(Vector2::new(0.0, 32.0), 32, 32).is_none());
    }

    #[test]
    fn zooming_keeps_the_pixel_under_the_cursor() {
        // Sheet pixel (10, 5) sits under (110, 55) at zoom 1; after
        // zooming in to 2 and back out to 1 it still does.
        let mut v = view_at(100.0, 50.0, 1.0, 16);
        let mouse = Vector2::new(110.0, 55.0);
        v.zoom_at(mouse, 2.0);
        assert_eq!(v.zoom, 2.0);
        assert_eq!(v.pos, Vector2::new(90.0, 45.0));
        v.zoom_at(mouse, 1.0);
        assert_eq!(v.pos, Vector2::new(100.0, 50.0));
    }

    #[test]
    fn contains_is_the_view_rect() {
        let v = SheetView::new(
            Rectangle::new(10.0, 20.0, 100.0, 50.0),
            16,
            MouseButton::MOUSE_BUTTON_RIGHT,
        );
        assert!(v.contains(Vector2::new(10.0, 20.0)));
        assert!(v.contains(Vector2::new(109.0, 69.0)));
        assert!(!v.contains(Vector2::new(110.0, 20.0)));
        assert!(!v.contains(Vector2::new(10.0, 70.0)));
    }
}
