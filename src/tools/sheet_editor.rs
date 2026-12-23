//! The **sheet editor** tab: shows the **sprite sheet** with a 1-based
//! index overlay and edits its cells through **cell edits** (ADR 0033).
//! LMB picks a single cell and copies its `spr` index; RMB drag selects
//! a cell-aligned rect and copies `sx,sy,sw,sh` ready for `sspr`. With
//! one cell picked, F / Shift+F flip it, T / Shift+T turn it, the palette
//! strip recolors a slot of it, Delete or Backspace clears it and Shift
//! with either resets it; Ctrl+Z undoes one. G shows the source image instead of the
//! composed sheet. The viewport itself (zoom, pan, grid, hit-testing,
//! and its keys WASD, Q/E, R, B, 0, Space) is the shared [`SheetView`];
//! the cell edits file is [`SheetEditor`]'s.

use super::sheet_doc::{Command, Recolor, SheetEditor};
use super::sheet_view::{Cell, Highlight, SheetEvent, SheetView, cell_rect};
use super::{HINT_Y, PANEL_H, PANEL_W, PANEL_X, PANEL_Y};
use crate::cell_edits::{CellEdit, CellPos};
use crate::palette::Palette;
use crate::tools::theme;
use sola_raylib::prelude::*;
use std::path::Path;

/// Viewport rect. The image + overlay are clipped to this so panning
/// doesn't bleed onto the surrounding UI. VIEW_Y sits below two header
/// text lines (meta + cursor readout) at the top of the panel.
const VIEW_X: f32 = PANEL_X + 2.0;
const VIEW_Y: f32 = PANEL_Y + 90.0;
const VIEW_W: f32 = PANEL_W - 4.0;
const VIEW_H: f32 = STRIP_Y - VIEW_Y - 8.0;

/// The palette strip, between the viewport and the hint line: a swatch
/// per palette slot, then the transparent swatch.
const STRIP_X: f32 = 30.0;
const STRIP_Y: f32 = HINT_Y - 34.0;
const SWATCH: f32 = 22.0;
const SWATCH_GAP: f32 = 4.0;

/// 2× the game-canvas font size: 12 px reads as tiny in the desktop-sized
/// tools window, and the bitmap font scales crisply at whole multiples.
const SMALL: f32 = (crate::font::MONOGRAM_SIZE * 2) as f32;

/// What the view shows with G down.
const SHOWING_SOURCE: &str = "showing sprites.png, before its cell edits";

/// A finalized pick on the sprite sheet. `spr_idx` is `Some` only when
/// the selection covers exactly one sprite_size×sprite_size cell. Multi-cell
/// drag rects leave it `None` because no single `spr` index maps to them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Selection {
    pub sx: i32,
    pub sy: i32,
    pub sw: i32,
    pub sh: i32,
    pub spr_idx: Option<i32>,
}

impl Selection {
    /// The selection covering the cells from `start` to `end`, on a
    /// sheet `cols` cells wide with `sz`-pixel cells.
    fn from_cells(start: Cell, end: Cell, sz: i32, cols: i32) -> Self {
        let (top_left, cw, ch) = cell_rect(start, end);
        let spr_idx = (cw == 1 && ch == 1 && cols > 0).then(|| top_left.index(cols));
        Self {
            sx: top_left.col * sz,
            sy: top_left.row * sz,
            sw: cw * sz,
            sh: ch * sz,
            spr_idx,
        }
    }
}

pub(super) struct State {
    pub view: SheetView,
    pub selection: Option<Selection>,
    /// The cell edits file and its document.
    editor: SheetEditor,
    /// The project's palette, for the strip and the recolors.
    palette: Palette,
    /// The strip's first pick: the slot a second pick recolors.
    recoloring: Option<i32>,
    /// Show the source image rather than the composed sheet.
    show_source: bool,
    /// An edit was saved since [`State::take_changed`] last asked.
    changed: bool,
    /// What opening the cell edits file found, for the first toast.
    opened: Option<String>,
}

impl State {
    /// The tab for the project in `project` (none: nothing to save to),
    /// cut into `sprite_size` cells, its strip showing `palette`.
    pub fn new(sprite_size: i32, project: Option<&Path>, palette: Palette) -> Self {
        // The sheet's own load logs the reader's warnings; the tab only
        // toasts the first.
        let (editor, warnings) = SheetEditor::open(project);
        Self {
            view: SheetView::new(
                Rectangle::new(VIEW_X, VIEW_Y, VIEW_W, VIEW_H),
                sprite_size,
                MouseButton::MOUSE_BUTTON_RIGHT,
            ),
            selection: None,
            editor,
            palette,
            recoloring: None,
            show_source: false,
            changed: false,
            opened: warnings.into_iter().next(),
        }
    }

    /// `palette.png` changed: the strip shows `palette`.
    pub fn palette_reloaded(&mut self, palette: Palette) {
        self.palette = palette;
        self.recoloring = None;
    }

    /// **Live reload** of the cell edits file: the toast when something
    /// else wrote it and the tab reopened it, or the first problem the
    /// file had when the tab opened it.
    pub fn poll(&mut self) -> Option<String> {
        if let Some(opened) = self.opened.take() {
            return Some(opened);
        }
        let warnings = self.editor.poll()?;
        Some(match warnings.first() {
            Some(first) => first.clone(),
            None => format!("reloaded {}", crate::cell_edits::FILE),
        })
    }

    /// The single cell picked, the one the edits act on.
    fn cell(&self) -> Option<CellPos> {
        let sel = self.selection?;
        sel.spr_idx?;
        let sz = self.view.sprite_size;
        (sz > 0).then(|| CellPos {
            row: sel.sy / sz,
            col: sel.sx / sz,
        })
    }

    /// Runs `command` on the cell edits; the toast when it was refused or
    /// didn't save.
    fn run(&mut self, command: Command) -> Option<String> {
        match self.editor.run(command) {
            Ok(changed) => {
                self.changed |= changed;
                None
            }
            Err(toast) => Some(toast),
        }
    }

    /// Whether an edit was saved since the last ask, so the sheet should
    /// load again now rather than wait for the file's mtime to move.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// The sheet was reloaded and is now `sheet_w`×`sheet_h`. Zoom
    /// and pan stay. A selection still on the sheet stays, renumbered
    /// for the new width; one that no longer fits is cleared.
    pub fn sheet_reloaded(&mut self, sheet_w: i32, sheet_h: i32) {
        self.view.sheet_reloaded(sheet_w, sheet_h);
        let sz = self.view.sprite_size;
        let cols = self.view.cols(sheet_w);
        self.selection = self.selection.filter(|_| sz > 0).and_then(|sel| {
            let start = Cell::new(sel.sx / sz, sel.sy / sz);
            let end = Cell::new((sel.sx + sel.sw) / sz - 1, (sel.sy + sel.sh) / sz - 1);
            self.view
                .fits(end, sheet_w, sheet_h)
                .then(|| Selection::from_cells(start, end, sz, cols))
        });
    }
}

/// A swatch of the palette strip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Swatch {
    /// A 1-based palette slot.
    Slot(i32),
    Transparent,
}

/// The strip's swatches for a palette of `slots` slots: each one's
/// rectangle, the slots in order and then the transparent swatch. They
/// shrink to fit the panel when the palette is long.
fn swatches(slots: i32) -> impl Iterator<Item = (Swatch, Rectangle)> {
    let count = slots.max(0) + 1;
    let room = PANEL_W - 2.0 * STRIP_X;
    let step = (SWATCH + SWATCH_GAP).min(room / count as f32);
    let size = step - SWATCH_GAP.min(step / 4.0);
    (0..count).map(move |i| {
        let swatch = if i < slots {
            Swatch::Slot(i + 1)
        } else {
            Swatch::Transparent
        };
        let rect = Rectangle::new(STRIP_X + i as f32 * step, STRIP_Y, size, size);
        (swatch, rect)
    })
}

/// Returns an optional toast message (e.g. "copied spr 7")
/// for the wrapper to display. The persistent selection readout in the
/// header is the durable channel; the toast is a transient
/// confirmation that something hit the clipboard, or says why an edit
/// didn't happen.
pub(super) fn handle_input(
    rl: &mut RaylibHandle,
    state: &mut State,
    texture: Option<&Texture2D>,
    dt: f32,
) -> Option<String> {
    let edited = texture.and_then(|_| edit_input(rl, state));
    let picked = pick_input(rl, state, texture, dt);
    edited.or(picked)
}

/// The edit keys and the palette strip, acting on the picked cell.
fn edit_input(rl: &RaylibHandle, state: &mut State) -> Option<String> {
    let ctrl = rl.is_key_down(KeyboardKey::KEY_LEFT_CONTROL)
        || rl.is_key_down(KeyboardKey::KEY_RIGHT_CONTROL);
    let shift =
        rl.is_key_down(KeyboardKey::KEY_LEFT_SHIFT) || rl.is_key_down(KeyboardKey::KEY_RIGHT_SHIFT);
    if ctrl && rl.is_key_pressed(KeyboardKey::KEY_Z) {
        return state.run(Command::Undo);
    }
    if rl.is_key_pressed(KeyboardKey::KEY_G) {
        state.show_source = !state.show_source;
        return Some(if state.show_source {
            SHOWING_SOURCE.to_owned()
        } else {
            "showing the sprite sheet".to_owned()
        });
    }
    let swatch = rl
        .is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT)
        .then(|| rl.get_mouse_position())
        .and_then(|mouse| {
            swatches(state.palette.len() as i32)
                .find(|(_, rect)| rect.check_collision_point_rec(mouse))
                .map(|(swatch, _)| swatch)
        });
    let key = |k| rl.is_key_pressed(k);
    let delete = key(KeyboardKey::KEY_DELETE) || key(KeyboardKey::KEY_BACKSPACE);
    let wants_edit =
        swatch.is_some() || key(KeyboardKey::KEY_F) || key(KeyboardKey::KEY_T) || delete;
    if !wants_edit || ctrl {
        return None;
    }
    let Some(cell) = state.cell() else {
        state.recoloring = None;
        return Some("pick one cell (left click) to edit it".to_owned());
    };
    let command = if key(KeyboardKey::KEY_F) {
        if shift {
            Command::FlipY(cell)
        } else {
            Command::FlipX(cell)
        }
    } else if key(KeyboardKey::KEY_T) {
        if shift {
            Command::TurnCcw(cell)
        } else {
            Command::TurnCw(cell)
        }
    } else if delete {
        if shift {
            Command::Reset(cell)
        } else {
            Command::Clear(cell)
        }
    } else {
        match (state.recoloring.take(), swatch?) {
            (None, Swatch::Slot(slot)) => {
                state.recoloring = Some(slot);
                return Some(format!("slot {slot}: pick what it draws as"));
            }
            (None, Swatch::Transparent) => {
                return Some("pick a slot first, then what it draws as".to_owned());
            }
            (Some(slot), Swatch::Slot(to)) => Command::Recolor {
                cell,
                slot,
                to: Recolor::Slot(to),
            },
            (Some(slot), Swatch::Transparent) => Command::Recolor {
                cell,
                slot,
                to: Recolor::Transparent,
            },
        }
    };
    state.run(command)
}

/// Picking on the sheet: a cell's `spr` index or a rect's `sspr` source,
/// copied to the clipboard.
fn pick_input(
    rl: &mut RaylibHandle,
    state: &mut State,
    texture: Option<&Texture2D>,
    dt: f32,
) -> Option<String> {
    let event = state.view.update(rl, texture, dt)?;
    let tex = texture?;
    let sz = state.view.sprite_size;
    let cols = state.view.cols(tex.width);
    match event {
        SheetEvent::Clicked(cell) => {
            state.selection = Some(Selection::from_cells(cell, cell, sz, cols));
            let idx = cell.index(cols);
            let ok = rl.set_clipboard_text(&idx.to_string()).is_ok();
            let msg = if ok {
                format!("copied spr {idx}")
            } else {
                format!("spr {idx} (clipboard unavailable)")
            };
            crate::msg::info!("{msg}");
            Some(msg)
        }
        SheetEvent::ClickedOff => {
            // Click landed inside the viewport but off the sheet.
            // Treat it as "clear the active selection" so the yellow
            // box doesn't linger over a cell the user already noted.
            state.selection = None;
            None
        }
        SheetEvent::Dragged { start, end } => {
            let sel = Selection::from_cells(start, end, sz, cols);
            state.selection = Some(sel);
            let snippet = format!("{},{},{},{}", sel.sx, sel.sy, sel.sw, sel.sh);
            let ok = rl.set_clipboard_text(&snippet).is_ok();
            let msg = if ok {
                format!("copied sspr {snippet}")
            } else {
                format!("sspr {snippet} (clipboard unavailable)")
            };
            crate::msg::info!("{msg}");
            Some(msg)
        }
    }
}

pub(super) fn draw(
    d: &mut RaylibDrawHandle,
    font: &Font,
    state: &State,
    sheet: Option<&Texture2D>,
    source: Option<&Texture2D>,
    sprites_path: Option<&Path>,
) {
    let view = &state.view;
    let texture = if state.show_source { source } else { sheet };

    d.gui_panel(
        Rectangle::new(PANEL_X, PANEL_Y, PANEL_W, PANEL_H),
        "Sheet editor",
    );

    if let Some(tex) = texture {
        let tw = tex.width / view.sprite_size;
        let th = tex.height / view.sprite_size;
        d.draw_text_ex(
            font,
            &format!(
                "{}x{}px  |  {}x{} cells ({} total)  |  zoom {:.1}x  overlay: {}  |  {}",
                tex.width,
                tex.height,
                tw,
                th,
                tw * th,
                view.zoom,
                if view.show_overlay { "on" } else { "off" },
                selection_readout(state.selection),
            ),
            Vector2::new(30.0, PANEL_Y + 30.0),
            SMALL,
            0.0,
            theme::TEXT,
        );
        let mouse = d.get_mouse_position();
        let mut second = cursor_readout(view, mouse, tex.width, tex.height);
        if let Some(cell) = state.cell() {
            second.push_str("  |  ");
            second.push_str(&edit_readout(state.editor.doc().edit(cell)));
        }
        if state.show_source {
            second.push_str(&format!("  |  {SHOWING_SOURCE} (G)"));
        }
        if let Some(reason) = state.editor.doc().read_only() {
            second.push_str(&format!("  |  read-only: {reason}"));
        }
        d.draw_text_ex(
            font,
            &second,
            Vector2::new(30.0, PANEL_Y + 56.0),
            SMALL,
            0.0,
            theme::TEXT,
        );
    } else {
        let msg = match sprites_path {
            Some(p) => format!("no sprites.png at {}", p.display()),
            None => "no project loaded (pass a path: `nekomata tools path/to/project`)".to_string(),
        };
        d.draw_text_ex(
            font,
            &msg,
            Vector2::new(30.0, PANEL_Y + 30.0),
            SMALL,
            0.0,
            theme::TEXT,
        );
    }

    // Edited cells are outlined, under the finalized selection, which
    // sits behind the view's in-progress drag preview so both show
    // mid-drag over an old selection.
    let sz = view.sprite_size;
    let edited = state.editor.doc().edits().keys().map(|pos| Highlight {
        cell: Cell::new(pos.col, pos.row),
        w: 1,
        h: 1,
        color: theme::ACCENT,
        label: None,
    });
    let selected = state.selection.filter(|_| sz > 0).map(|sel| Highlight {
        cell: Cell::new(sel.sx / sz, sel.sy / sz),
        w: sel.sw / sz,
        h: sel.sh / sz,
        color: theme::SELECTION,
        label: None,
    });
    let highlights: Vec<Highlight> = edited.chain(selected).collect();
    view.draw(d, font, texture, &highlights);

    if texture.is_some() {
        draw_strip(d, font, state);
    }

    d.draw_text_ex(
        font,
        "WASD/MMB/space+drag: pan  QE/wheel: zoom  R: overlay  B: bg  0: reset  LMB: spr  RMB drag: sspr",
        Vector2::new(30.0, HINT_Y),
        SMALL,
        0.0,
        theme::TEXT_MUTED,
    );
}

/// The palette strip: a swatch per slot, then the transparent one (a
/// checkerboard). The slot picked to recolor is outlined.
fn draw_strip(d: &mut RaylibDrawHandle, font: &Font, state: &State) {
    let mut end = STRIP_X;
    for (swatch, rect) in swatches(state.palette.len() as i32) {
        match swatch {
            Swatch::Slot(slot) => d.draw_rectangle_rec(rect, state.palette.lookup(slot)),
            Swatch::Transparent => {
                let (hw, hh) = (rect.width / 2.0, rect.height / 2.0);
                d.draw_rectangle_rec(rect, theme::TEXT_DIM);
                d.draw_rectangle_rec(Rectangle::new(rect.x, rect.y, hw, hh), theme::SURFACE_HIGH);
                d.draw_rectangle_rec(
                    Rectangle::new(rect.x + hw, rect.y + hh, hw, hh),
                    theme::SURFACE_HIGH,
                );
            }
        }
        let picked = matches!(swatch, Swatch::Slot(s) if state.recoloring == Some(s));
        let (thick, color) = if picked {
            (3.0, theme::SELECTION)
        } else {
            (1.0, theme::BORDER)
        };
        d.draw_rectangle_lines_ex(rect, thick, color);
        end = rect.x + rect.width;
    }
    let hint = match state.recoloring {
        Some(slot) => format!("slot {slot} draws as: pick a swatch (itself: no recolor)"),
        None => "F/T: flip/turn  Del: clear  G: source  swatches: recolor".to_owned(),
    };
    d.draw_text_ex(
        font,
        &hint,
        Vector2::new(end + 12.0, STRIP_Y),
        SMALL,
        0.0,
        theme::TEXT_DIM,
    );
}

/// The picked cell's cell edit for the header readout.
fn edit_readout(edit: Option<&CellEdit>) -> String {
    let Some(edit) = edit else {
        return "edit: none".to_owned();
    };
    if edit.empty {
        return "edit: clear".to_owned();
    }
    // As the file has it: a horizontal flip turned twice is a vertical one.
    let mut parts = Vec::new();
    match (edit.flip_x, edit.turns) {
        (true, 2) => parts.push("flip top to bottom".to_owned()),
        (flip_x, turns) => {
            if flip_x {
                parts.push("flip left to right".to_owned());
            }
            if turns != 0 {
                parts.push(format!("turn {}", u32::from(turns) * 90));
            }
        }
    }
    for (from, to) in &edit.remap {
        parts.push(format!("{from}->{to}"));
    }
    for slot in &edit.transparent {
        parts.push(format!("{slot}->clear"));
    }
    format!("edit: {}", parts.join(", "))
}

/// Format the current selection for the header readout. Single-cell
/// selections show both the `spr` index and the `sspr` source rect so
/// the user can grab either; multi-cell rects show only the source rect.
fn selection_readout(sel: Option<Selection>) -> String {
    match sel {
        None => "selection: (LMB cell, RMB drag rect)".to_owned(),
        Some(Selection {
            sx,
            sy,
            sw,
            sh,
            spr_idx: Some(idx),
        }) => format!("selected: spr {idx} = sspr {sx},{sy},{sw},{sh}"),
        Some(Selection {
            sx,
            sy,
            sw,
            sh,
            spr_idx: None,
        }) => format!("selected: sspr {sx},{sy},{sw},{sh}"),
    }
}

/// Header text for the cursor's current position. Three states: outside
/// the viewport entirely, inside it but off the image, or over a real
/// sheet pixel.
fn cursor_readout(view: &SheetView, mouse: Vector2, sheet_w: i32, sheet_h: i32) -> String {
    if !view.contains(mouse) {
        return "cursor: -".to_owned();
    }
    match view.pixel_at(mouse, sheet_w, sheet_h) {
        Some((x, y)) => format!("cursor: ({x}, {y})"),
        None => "cursor: (off sheet)".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sheet editor's view with its sheet at `(x, y)` and `zoom`.
    fn view_at(x: f32, y: f32, zoom: f32) -> SheetView {
        let mut view = State::new(16, None, Palette::pico8()).view;
        view.pos = Vector2::new(x, y);
        view.zoom = zoom;
        view
    }

    #[test]
    fn single_cell_selection_has_spr_index() {
        // 8 columns: cell (1, 2) is spr 18 at pixel (16, 32).
        let sel = Selection::from_cells(Cell::new(1, 2), Cell::new(1, 2), 16, 8);
        assert_eq!(
            sel,
            Selection {
                sx: 16,
                sy: 32,
                sw: 16,
                sh: 16,
                spr_idx: Some(18),
            }
        );
    }

    #[test]
    fn dragged_selection_spans_both_cells_in_any_direction() {
        let a = Selection::from_cells(Cell::new(3, 2), Cell::new(1, 0), 16, 8);
        let b = Selection::from_cells(Cell::new(1, 0), Cell::new(3, 2), 16, 8);
        assert_eq!(a, b);
        assert_eq!(
            a,
            Selection {
                sx: 16,
                sy: 0,
                sw: 48,
                sh: 48,
                spr_idx: None,
            }
        );
    }

    #[test]
    fn a_selection_inside_a_resized_sheet_is_kept() {
        let mut state = State::new(16, None, Palette::pico8());
        // Cells (1,0)-(2,1) on a 128x128 sheet.
        state.selection = Some(Selection::from_cells(
            Cell::new(1, 0),
            Cell::new(2, 1),
            16,
            8,
        ));
        state.sheet_reloaded(48, 32);
        assert_eq!(
            state.selection,
            Some(Selection {
                sx: 16,
                sy: 0,
                sw: 32,
                sh: 32,
                spr_idx: None,
            })
        );
    }

    #[test]
    fn a_selection_outside_a_resized_sheet_is_cleared() {
        let mut state = State::new(16, None, Palette::pico8());
        state.selection = Some(Selection::from_cells(
            Cell::new(1, 0),
            Cell::new(2, 1),
            16,
            8,
        ));
        // One cell too narrow, then one too short.
        state.sheet_reloaded(32, 128);
        assert_eq!(state.selection, None);
        state.selection = Some(Selection::from_cells(
            Cell::new(1, 0),
            Cell::new(2, 1),
            16,
            8,
        ));
        state.sheet_reloaded(128, 16);
        assert_eq!(state.selection, None);
    }

    #[test]
    fn a_kept_cell_renumbers_when_the_sheet_width_changes() {
        // Cell (1,1) is spr 10 on an 8-wide sheet, spr 6 on a 4-wide one.
        let mut state = State::new(16, None, Palette::pico8());
        state.selection = Some(Selection::from_cells(
            Cell::new(1, 1),
            Cell::new(1, 1),
            16,
            8,
        ));
        state.sheet_reloaded(64, 64);
        assert_eq!(state.selection.and_then(|s| s.spr_idx), Some(6));
    }

    #[test]
    fn selection_readout_no_selection_hints_at_controls() {
        let s = selection_readout(None);
        assert!(s.contains("LMB"), "got: {s}");
        assert!(s.contains("RMB"), "got: {s}");
    }

    #[test]
    fn selection_readout_single_cell_shows_spr_and_sspr() {
        let s = selection_readout(Some(Selection {
            sx: 16,
            sy: 0,
            sw: 16,
            sh: 16,
            spr_idx: Some(2),
        }));
        assert!(s.contains("spr 2"), "got: {s}");
        assert!(s.contains("sspr 16,0,16,16"), "got: {s}");
    }

    #[test]
    fn selection_readout_multi_cell_shows_only_sspr() {
        let s = selection_readout(Some(Selection {
            sx: 0,
            sy: 16,
            sw: 48,
            sh: 32,
            spr_idx: None,
        }));
        assert!(s.contains("sspr 0,16,48,32"), "got: {s}");
        // The "spr N = sspr ..." form is for single-cell picks; the
        // multi-cell readout must omit both the spr index and the
        // equals sign.
        assert!(!s.contains(" = "), "should not show a spr index: {s}");
        assert!(s.starts_with("selected: sspr"), "got: {s}");
    }

    #[test]
    fn cursor_readout_outside_viewport_shows_dash() {
        let view = view_at(VIEW_X, VIEW_Y, 1.0);
        let s = cursor_readout(&view, Vector2::zero(), 32, 32);
        assert_eq!(s, "cursor: -");
    }

    #[test]
    fn cursor_readout_off_sheet_says_so() {
        // In the viewport but past the sheet's right edge.
        let view = view_at(VIEW_X, VIEW_Y, 1.0);
        let s = cursor_readout(&view, Vector2::new(VIEW_X + 40.0, VIEW_Y + 1.0), 32, 32);
        assert!(s.contains("off sheet"), "got: {s}");
    }

    #[test]
    fn cursor_readout_on_image_shows_pixel_coords() {
        let view = view_at(VIEW_X, VIEW_Y, 2.0);
        let s = cursor_readout(&view, Vector2::new(VIEW_X + 48.0, VIEW_Y + 24.0), 64, 64);
        // 48/2=24, 24/2=12.
        assert_eq!(s, "cursor: (24, 12)");
    }
}
