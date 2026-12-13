//! TilePicker tool: visualises `<project>/sprites.png` with a 1-based
//! index overlay. LMB picks a single tile and copies its `spr` index;
//! RMB drag selects a tile-aligned rect and copies `sx,sy,sw,sh` ready
//! for `sspr`. The current selection is shown persistently in the
//! header and highlighted on the sheet. The viewport itself (zoom, pan,
//! grid, hit-testing) is the shared [`SheetView`].

use super::sheet_view::{Cell, Highlight, SheetEvent, SheetView, cell_rect};
use super::{HINT_Y, PANEL_H, PANEL_W, PANEL_X, PANEL_Y};
use crate::tools::theme;
use sola_raylib::prelude::*;
use std::path::Path;

/// Viewport rect. The image + overlay are clipped to this so panning
/// doesn't bleed onto the surrounding UI. VIEW_Y sits below two header
/// text lines (meta + cursor readout) at the top of the panel.
const VIEW_X: f32 = PANEL_X + 2.0;
const VIEW_Y: f32 = PANEL_Y + 90.0;
const VIEW_W: f32 = PANEL_W - 4.0;
const VIEW_H: f32 = HINT_Y - VIEW_Y - 8.0;

/// A finalized pick on the sprite sheet. `spr_idx` is `Some` only when
/// the selection covers exactly one sprite_size×sprite_size cell. Multi-tile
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
}

impl State {
    pub fn new(sprite_size: i32) -> Self {
        Self {
            view: SheetView::new(
                Rectangle::new(VIEW_X, VIEW_Y, VIEW_W, VIEW_H),
                sprite_size,
                MouseButton::MOUSE_BUTTON_RIGHT,
            ),
            selection: None,
        }
    }

    /// `sprites.png` was reloaded and is now `sheet_w`×`sheet_h`. Zoom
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

/// Returns an optional toast message (e.g. "copied spr 7")
/// for the wrapper to display. The persistent selection readout in the
/// header is the durable channel; the toast is a transient
/// confirmation that something hit the clipboard.
pub(super) fn handle_input(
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
            // box doesn't linger over a tile the user already noted.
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
    texture: Option<&Texture2D>,
    sprites_path: Option<&Path>,
) {
    // 2× the game-canvas font size for desktop-sized tools text. See
    // jukebox::draw for the rationale.
    const SMALL: f32 = (crate::font::MONOGRAM_SIZE * 2) as f32;
    let view = &state.view;

    d.gui_panel(
        Rectangle::new(PANEL_X, PANEL_Y, PANEL_W, PANEL_H),
        "TilePicker",
    );

    if let Some(tex) = texture {
        let tw = tex.width / view.sprite_size;
        let th = tex.height / view.sprite_size;
        d.draw_text_ex(
            font,
            &format!(
                "{}x{}px  |  {}x{} tiles ({} total)  |  zoom {:.1}x  overlay: {}  |  {}",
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
        d.draw_text_ex(
            font,
            &cursor_readout(view, mouse, tex.width, tex.height),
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

    // The finalized selection sits behind the view's in-progress drag
    // preview so both show mid-drag over an old selection.
    let sz = view.sprite_size;
    let highlights: Vec<Highlight> = state
        .selection
        .filter(|_| sz > 0)
        .map(|sel| Highlight {
            cell: Cell::new(sel.sx / sz, sel.sy / sz),
            w: sel.sw / sz,
            h: sel.sh / sz,
            color: theme::SELECTION,
            label: None,
        })
        .into_iter()
        .collect();
    view.draw(d, font, texture, &highlights);

    d.draw_text_ex(
        font,
        "WASD/MMB/space+drag: pan  QE/wheel: zoom  R: overlay  B: bg  0: reset  LMB: spr  RMB drag: sspr",
        Vector2::new(30.0, HINT_Y),
        SMALL,
        0.0,
        theme::TEXT_MUTED,
    );
}

/// Format the current selection for the header readout. Single-tile
/// selections show both the `spr` index and the `sspr` source rect so
/// the user can grab either; multi-tile rects show only the source rect.
fn selection_readout(sel: Option<Selection>) -> String {
    match sel {
        None => "selection: (LMB tile, RMB drag rect)".to_owned(),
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

    /// The tilepicker's view with its sheet at `(x, y)` and `zoom`.
    fn view_at(x: f32, y: f32, zoom: f32) -> SheetView {
        let mut view = State::new(16).view;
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
        let mut state = State::new(16);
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
        let mut state = State::new(16);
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
    fn a_kept_tile_renumbers_when_the_sheet_width_changes() {
        // Cell (1,1) is spr 10 on an 8-wide sheet, spr 6 on a 4-wide one.
        let mut state = State::new(16);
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
    fn selection_readout_single_tile_shows_spr_and_sspr() {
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
    fn selection_readout_multi_tile_shows_only_sspr() {
        let s = selection_readout(Some(Selection {
            sx: 0,
            sy: 16,
            sw: 48,
            sh: 32,
            spr_idx: None,
        }));
        assert!(s.contains("sspr 0,16,48,32"), "got: {s}");
        // The "spr N = sspr ..." form is for single-tile picks; the
        // multi-tile readout must omit both the spr index and the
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
