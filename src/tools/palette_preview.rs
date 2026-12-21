//! The palette editor's cell preview (ADR 0035): one cell of the sprite
//! sheet, **before** (the **source palette** and the **cell edits**) and
//! **after** (the **palette edits** as well), both from the art compose
//! ([`crate::art::compose`]). [`Preview`] does no drawing, so it is
//! tested without a window; [`draw`] and [`slot_at`] are the palette
//! editor tab's side of it.

use super::theme;
use crate::art::Palettes;
use crate::palette::Palette;
use crate::palette_edits::Slot;
use sola_raylib::prelude::*;

/// Which way the arrows step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Dir {
    Prev,
    Next,
}

/// The cell after (or before) `from` among those `drawn` marks, wrapping
/// at the ends: `from` itself when it's the only one, `None` when none
/// draws anything. Cells are in reading order, 0-based.
pub(super) fn next_drawn(drawn: &[bool], from: usize, dir: Dir) -> Option<usize> {
    let n = drawn.len();
    (1..=n)
        .map(|k| match dir {
            Dir::Next => (from + k) % n,
            Dir::Prev => (from + n - k) % n,
        })
        .find(|&i| drawn[i])
}

/// What the preview composes the sprite sheet from: the **source
/// image**'s pixels (`sprites.png`) and the cell edits file's text.
pub(super) struct SheetSource {
    /// Row-major, `width` wide.
    pub pixels: Vec<Color>,
    pub width: i32,
    /// The cell edits file's text, `None` with no file.
    pub cell_edits: Option<String>,
}

impl SheetSource {
    /// Reads `sprites.png` and the cell edits file; `None` without a
    /// `sprites.png` that decodes.
    pub(super) fn read(vfs: &dyn crate::vfs::VirtualFs) -> Option<Self> {
        let files = crate::assets::SheetFiles::read(vfs)?;
        Some(Self {
            pixels: files.source.get_image_data().to_vec(),
            width: files.source.width,
            cell_edits: files.cell_edits,
        })
    }
}

/// The preview: the sheet, the current cell, and the sheet as last
/// composed both ways.
pub(super) struct Preview {
    sprite_size: i32,
    sheet: Option<SheetSource>,
    /// The current cell, 0-based in reading order. Kept across sheet
    /// reloads until the tools window closes.
    cell: Option<usize>,
    composed: Option<Composed>,
}

/// The whole sheet composed before and after, for the palettes in `key`.
struct Composed {
    /// The source palette's colors and the palette edits' slots.
    key: (Vec<Color>, Vec<Slot>),
    before: crate::art::Composed,
    after: crate::art::Composed,
    /// Which cells draw something (after the cell edits), in reading
    /// order.
    drawn: Vec<bool>,
}

/// One image of the current cell.
pub(super) struct CellImage {
    /// Row-major, `size` wide, as the game draws them (alpha 0 is
    /// transparent).
    pub pixels: Vec<Color>,
    /// Which pixels are **off-palette**: in no slot of the palette the
    /// image is drawn with, whatever their color.
    pub off_palette: Vec<bool>,
}

/// What the preview shows: the current cell's sprite index and its
/// before and after images.
pub(super) struct View {
    pub index: i32,
    /// The cell's width and height in pixels.
    pub size: i32,
    pub before: CellImage,
    pub after: CellImage,
    /// The palette slot a click on each pixel selects, in either image:
    /// the slot the art compose puts it in now, with the palette edits.
    /// `None` for an off-palette or transparent pixel.
    pub selects: Vec<Option<i32>>,
}

impl Preview {
    pub(super) fn new(sprite_size: i32) -> Self {
        Self {
            sprite_size,
            sheet: None,
            cell: None,
            composed: None,
        }
    }

    /// Takes the sheet as (re)loaded, `None` with no `sprites.png`. The
    /// next [`update`](Self::update) composes it; the current cell is
    /// kept while it still draws something.
    pub(super) fn set_sheet(&mut self, sheet: Option<SheetSource>) {
        self.sheet = sheet;
        self.composed = None;
    }

    /// The sheet's columns and rows of whole cells.
    fn grid(&self, sheet: &SheetSource) -> (usize, usize) {
        let size = self.sprite_size.max(1);
        let height = sheet.pixels.len() as i32 / sheet.width.max(1);
        ((sheet.width / size) as usize, (height / size) as usize)
    }

    /// The sheet indices of cell `cell`'s pixels (reading order,
    /// 0-based), in the cell's reading order.
    fn cell_pixels(&self, sheet: &SheetSource, cell: usize) -> impl Iterator<Item = usize> {
        let (cols, _) = self.grid(sheet);
        let pos = crate::cell_edits::CellPos {
            row: (cell / cols.max(1)) as i32,
            col: (cell % cols.max(1)) as i32,
        };
        crate::cell_edits::cell_pixels(pos, self.sprite_size, sheet.width)
    }

    /// Composes the sheet against the `source` palette and the palette
    /// edits' `slots`, when either (or the sheet) changed since the last
    /// call.
    pub(super) fn update(&mut self, source: &Palette, slots: &[Slot]) {
        let key = (source.colors().to_vec(), slots.to_vec());
        if self.composed.as_ref().is_some_and(|c| c.key == key) {
            return;
        }
        let Some(sheet) = &self.sheet else {
            return;
        };
        let art = crate::art::Source {
            name: "sprites.png",
            pixels: &sheet.pixels,
            width: sheet.width,
        };
        let cells = sheet
            .cell_edits
            .as_deref()
            .map(|text| crate::art::CellEditsText {
                text,
                sprite_size: self.sprite_size,
            });
        let compose = |slots| {
            let palettes = Palettes::from_slots(source.clone(), slots);
            crate::art::compose(art, &palettes, cells)
        };
        let before = compose(None);
        let after = compose(Some(slots));
        let (cols, rows) = self.grid(sheet);
        let drawn = (0..cols * rows)
            .map(|i| self.cell_pixels(sheet, i).any(|p| after.pixels[p].a > 0))
            .collect::<Vec<_>>();
        self.cell = match self.cell {
            Some(c) if drawn.get(c) == Some(&true) => Some(c),
            Some(c) => next_drawn(&drawn, c, Dir::Next),
            None => drawn.iter().position(|&d| d),
        };
        self.composed = Some(Composed {
            key,
            before,
            after,
            drawn,
        });
    }

    /// Steps to the previous or next cell that draws something.
    pub(super) fn step(&mut self, dir: Dir) {
        if let (Some(c), Some(composed)) = (self.cell, &self.composed) {
            self.cell = next_drawn(&composed.drawn, c, dir).or(self.cell);
        }
    }

    /// The current cell's images, or why there are none.
    pub(super) fn view(&self) -> Result<View, &'static str> {
        let (Some(sheet), Some(composed)) = (&self.sheet, &self.composed) else {
            return Err("No sprites.png to preview.");
        };
        let Some(cell) = self.cell.filter(|&c| composed.drawn.get(c) == Some(&true)) else {
            return Err("sprites.png draws nothing to preview.");
        };
        let pixels: Vec<usize> = self.cell_pixels(sheet, cell).collect();
        let image = |art: &crate::art::Composed| CellImage {
            pixels: pixels.iter().map(|&p| art.pixels[p]).collect(),
            off_palette: pixels
                .iter()
                .map(|&p| art.pixels[p].a > 0 && art.slots[p].is_none())
                .collect(),
        };
        Ok(View {
            index: cell as i32 + 1,
            size: self.sprite_size,
            before: image(&composed.before),
            after: image(&composed.after),
            selects: pixels.iter().map(|&p| composed.after.slots[p]).collect(),
        })
    }
}

const SMALL: f32 = (crate::font::MONOGRAM_SIZE * 2) as f32;
/// The side of each image's box.
const IMAGE: f32 = 128.0;
const GAP: f32 = 16.0;
/// The preview's width: two images side by side.
pub(super) const WIDTH: f32 = 2.0 * IMAGE + GAP;
const IMAGE_DY: f32 = SMALL + 6.0;
const ARROWS_DY: f32 = IMAGE_DY + IMAGE + 12.0;
const ARROW_W: f32 = 40.0;
const ARROW_H: f32 = 30.0;
/// How tall the preview is drawn.
pub(super) const HEIGHT: f32 = ARROWS_DY + ARROW_H;

/// How many screen pixels a cell pixel of a `size`-pixel cell takes.
fn scale(size: i32) -> f32 {
    (IMAGE / size.max(1) as f32).floor().max(1.0)
}

/// Where the before (`0`) or after (`1`) image of a `size`-pixel cell
/// sits, for a preview drawn at `at`.
fn image_rect(at: Vector2, which: usize, size: i32) -> Rectangle {
    let side = scale(size) * size as f32;
    let x = at.x + which as f32 * (IMAGE + GAP) + (IMAGE - side) / 2.0;
    Rectangle::new(x, at.y + IMAGE_DY + (IMAGE - side) / 2.0, side, side)
}

/// The slot a click at `mouse` on the preview drawn at `at` selects, if
/// it lands on a pixel that is in a slot.
pub(super) fn slot_at(preview: &Preview, at: Vector2, mouse: Vector2) -> Option<i32> {
    let view = preview.view().ok()?;
    let k = scale(view.size);
    (0..2).find_map(|which| {
        let rect = image_rect(at, which, view.size);
        if !rect.check_collision_point_rec(mouse) {
            return None;
        }
        let x = (((mouse.x - rect.x) / k) as i32).min(view.size - 1);
        let y = (((mouse.y - rect.y) / k) as i32).min(view.size - 1);
        view.selects[(y * view.size + x) as usize]
    })
}

/// Draws the preview at `at` (its top-left), [`WIDTH`] wide: the two
/// images with their off-palette pixels marked, and the arrows with the
/// sprite index between them; or the message when there's no cell. A
/// click on an arrow steps.
pub(super) fn draw(d: &mut RaylibDrawHandle, font: &Font, preview: &mut Preview, at: Vector2) {
    let text = |d: &mut RaylibDrawHandle, s: &str, at: Vector2, color: Color| {
        d.draw_text_ex(font, s, at, SMALL, 0.0, color);
    };
    let view = match preview.view() {
        Ok(view) => view,
        Err(message) => {
            let mut line = String::new();
            let mut y = at.y + IMAGE_DY;
            for word in message.split(' ') {
                let wider = format!("{line} {word}");
                if !line.is_empty() && font.measure_text(&wider, SMALL, 0.0).x > WIDTH {
                    text(d, &line, Vector2::new(at.x, y), theme::TEXT_DIM);
                    y += SMALL + 4.0;
                    line = word.to_owned();
                } else if line.is_empty() {
                    line = word.to_owned();
                } else {
                    line = wider;
                }
            }
            text(d, &line, Vector2::new(at.x, y), theme::TEXT_DIM);
            return;
        }
    };
    let k = scale(view.size);
    for (which, (label, image)) in [("before", &view.before), ("after", &view.after)]
        .into_iter()
        .enumerate()
    {
        let rect = image_rect(at, which, view.size);
        text(
            d,
            label,
            Vector2::new(at.x + which as f32 * (IMAGE + GAP), at.y),
            theme::TEXT_DIM,
        );
        for (i, (&c, &off)) in image.pixels.iter().zip(&image.off_palette).enumerate() {
            let (x, y) = ((i as i32 % view.size) as f32, (i as i32 / view.size) as f32);
            let px = Rectangle::new(rect.x + x * k, rect.y + y * k, k, k);
            if c.a < 255 {
                // A checker behind transparency.
                let dark = (x as i32 + y as i32) % 2 == 0;
                let back = if dark {
                    theme::SURFACE
                } else {
                    theme::SURFACE_HIGH
                };
                d.draw_rectangle_rec(px, back);
            }
            d.draw_rectangle_rec(px, c);
            if off && k >= 3.0 {
                d.draw_line_ex(
                    Vector2::new(px.x, px.y),
                    Vector2::new(px.x + k, px.y + k),
                    (k / 4.0).max(1.0),
                    theme::DANGER,
                );
                d.draw_line_ex(
                    Vector2::new(px.x + k, px.y),
                    Vector2::new(px.x, px.y + k),
                    (k / 4.0).max(1.0),
                    theme::DANGER,
                );
            } else if off {
                d.draw_rectangle_rec(px, theme::DANGER);
            }
        }
        d.draw_rectangle_lines_ex(
            Rectangle::new(
                rect.x - 1.0,
                rect.y - 1.0,
                rect.width + 2.0,
                rect.height + 2.0,
            ),
            1.0,
            theme::BORDER,
        );
    }
    let y = at.y + ARROWS_DY;
    let index = format!("spr {}", view.index);
    let index_w = font.measure_text(&index, SMALL, 0.0).x;
    text(
        d,
        &index,
        Vector2::new(at.x + (WIDTH - index_w) / 2.0, y + (ARROW_H - SMALL) / 2.0),
        theme::TEXT,
    );
    let prev = Rectangle::new(at.x, y, ARROW_W, ARROW_H);
    let next = Rectangle::new(at.x + WIDTH - ARROW_W, y, ARROW_W, ARROW_H);
    if d.gui_button(prev, "<") {
        preview.step(Dir::Prev);
    }
    if d.gui_button(next, ">") {
        preview.step(Dir::Next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::tests::art;

    const DRAWN: [bool; 5] = [false, true, false, true, false];

    #[test]
    fn next_skips_cells_that_draw_nothing() {
        assert_eq!(next_drawn(&DRAWN, 1, Dir::Next), Some(3));
    }

    #[test]
    fn previous_skips_cells_that_draw_nothing() {
        assert_eq!(next_drawn(&DRAWN, 3, Dir::Prev), Some(1));
    }

    #[test]
    fn next_wraps_from_the_last_drawn_cell_to_the_first() {
        assert_eq!(next_drawn(&DRAWN, 3, Dir::Next), Some(1));
        assert_eq!(next_drawn(&DRAWN, 4, Dir::Next), Some(1));
    }

    #[test]
    fn previous_wraps_from_the_first_drawn_cell_to_the_last() {
        assert_eq!(next_drawn(&DRAWN, 1, Dir::Prev), Some(3));
        assert_eq!(next_drawn(&DRAWN, 0, Dir::Prev), Some(3));
    }

    #[test]
    fn the_only_drawn_cell_steps_to_itself() {
        assert_eq!(next_drawn(&[false, true, false], 1, Dir::Next), Some(1));
        assert_eq!(next_drawn(&[false, true, false], 1, Dir::Prev), Some(1));
    }

    #[test]
    fn a_sheet_that_draws_nothing_has_no_cell_to_step_to() {
        assert_eq!(next_drawn(&[false, false], 0, Dir::Next), None);
        assert_eq!(next_drawn(&[], 0, Dir::Prev), None);
    }

    /// A preview of the art `rows` (Pico-8's colors, see
    /// [`crate::art::tests::art`]) in 2-pixel cells, with the cell edits
    /// `cell_edits` and palette edits `edits`.
    fn preview(rows: &[&str], cell_edits: Option<&str>, edits: &str) -> Preview {
        let (pixels, width) = art(rows);
        let mut preview = Preview::new(2);
        preview.set_sheet(Some(SheetSource {
            pixels,
            width,
            cell_edits: cell_edits.map(str::to_owned),
        }));
        update(&mut preview, edits);
        preview
    }

    /// Composes `preview` with Pico-8's source palette and the palette
    /// edits file text `edits`.
    fn update(preview: &mut Preview, edits: &str) {
        let (slots, warnings) = crate::palette_edits::read(edits, 16);
        assert!(warnings.is_empty(), "{warnings:?}");
        preview.update(&Palette::pico8(), &slots.expect("the edits read"));
    }

    /// No palette edits: Pico-8's 16 slots, in order.
    const UNEDITED: &str = "return { { from = 1 }, { from = 2 }, { from = 3 }, { from = 4 },
        { from = 5 }, { from = 6 }, { from = 7 }, { from = 8 }, { from = 9 }, { from = 10 },
        { from = 11 }, { from = 12 }, { from = 13 }, { from = 14 }, { from = 15 },
        { from = 16 } }";

    /// Pico-8's palette with red (slot 9) recolored to `Y` (112233).
    fn red_recolored() -> String {
        UNEDITED.replace("{ from = 9 }", r#"{ from = 9, color = "112233" }"#)
    }

    fn index(preview: &Preview) -> i32 {
        preview.view().map(|v| v.index).unwrap_or(0)
    }

    #[test]
    fn the_preview_opens_on_the_first_cell_that_draws_something() {
        let p = preview(&["....rg", "....gr"], None, UNEDITED);
        assert_eq!(index(&p), 3);
    }

    #[test]
    fn a_cell_a_cell_edit_clears_draws_nothing() {
        let p = preview(
            &["rgrg", "grgr"],
            Some(r#"return { ["0,0"] = { empty = true } }"#),
            UNEDITED,
        );
        assert_eq!(index(&p), 2);
    }

    #[test]
    fn the_arrows_step_through_the_cells_that_draw_something() {
        let mut p = preview(&["rg..rg..", "gr..gr.."], None, UNEDITED);
        p.step(Dir::Next);
        assert_eq!(index(&p), 3);
        p.step(Dir::Next);
        assert_eq!(index(&p), 1);
        p.step(Dir::Prev);
        assert_eq!(index(&p), 3);
    }

    #[test]
    fn no_sheet_or_a_sheet_that_draws_nothing_shows_a_message() {
        let mut p = Preview::new(2);
        update(&mut p, UNEDITED);
        assert!(p.view().is_err_and(|m| m.contains("sprites.png")));
        let p = preview(&["....", "...."], None, UNEDITED);
        assert!(p.view().is_err_and(|m| m.contains("draws nothing")));
    }

    #[test]
    fn before_is_in_the_source_palette_and_after_has_the_palette_edits() {
        let p = preview(&["rg", "kr"], None, &red_recolored());
        let view = p.view().unwrap();
        assert_eq!(view.size, 2);
        assert_eq!(view.before.pixels, art(&["rg", "kr"]).0);
        assert_eq!(view.after.pixels, art(&["Yg", "kY"]).0);
    }

    #[test]
    fn both_images_have_the_cell_edits() {
        let p = preview(
            &["rg", "kr"],
            Some(r#"return { ["0,0"] = { flip_x = true } }"#),
            &red_recolored(),
        );
        let view = p.view().unwrap();
        assert_eq!(view.before.pixels, art(&["gr", "rk"]).0);
        assert_eq!(view.after.pixels, art(&["gY", "Yk"]).0);
    }

    #[test]
    fn after_follows_an_edit_made_after_the_sheet_loaded() {
        let mut p = preview(&["rg", "kr"], None, UNEDITED);
        assert_eq!(p.view().unwrap().after.pixels, art(&["rg", "kr"]).0);
        update(&mut p, &red_recolored());
        assert_eq!(p.view().unwrap().after.pixels, art(&["Yg", "kY"]).0);
    }

    #[test]
    fn off_palette_pixels_are_marked_in_both_images_and_select_nothing() {
        let p = preview(&["xr", ".r"], None, UNEDITED);
        let view = p.view().unwrap();
        assert_eq!(view.before.off_palette, [true, false, false, false]);
        assert_eq!(view.after.off_palette, [true, false, false, false]);
        assert_eq!(view.selects, [None, Some(9), None, Some(9)]);
    }

    #[test]
    fn a_pixel_selects_the_slot_its_color_is_now() {
        // Red (source slot 9) moved to slot 2; black deleted.
        let p = preview(
            &["rk", "gg"],
            None,
            "return { { from = 12 }, { from = 9 } }",
        );
        let view = p.view().unwrap();
        assert_eq!(view.selects, [Some(2), None, Some(1), Some(1)]);
        // A deleted slot's pixel is off-palette once the edits apply.
        assert_eq!(view.before.off_palette, [false; 4]);
        assert_eq!(view.after.off_palette, [false, true, false, false]);
    }

    #[test]
    fn a_deleted_slot_s_pixel_is_off_palette_though_a_slot_now_has_its_color() {
        // An import of three colors whose third is red: red's source
        // slot 9 is deleted, and slot 3 is recolored to red's RGB.
        let p = preview(
            &["rk", "rk"],
            None,
            r#"return { { from = 1 }, { from = 2 }, { from = 3, color = "ff004d" } }"#,
        );
        let view = p.view().unwrap();
        assert_eq!(view.after.pixels, art(&["rk", "rk"]).0);
        assert_eq!(view.after.off_palette, [true, false, true, false]);
        assert_eq!(view.before.off_palette, [false; 4]);
        assert_eq!(view.selects, [None, Some(1), None, Some(1)]);
    }

    #[test]
    fn a_pixel_selects_its_own_slot_when_another_slot_has_its_color() {
        // Red (slot 9) recolored to black, slot 1's color.
        let p = preview(
            &["rk", "kr"],
            None,
            &UNEDITED.replace("{ from = 9 }", r#"{ from = 9, color = "000000" }"#),
        );
        let view = p.view().unwrap();
        assert_eq!(view.after.pixels, art(&["kk", "kk"]).0);
        assert_eq!(view.selects, [Some(9), Some(1), Some(1), Some(9)]);
    }

    #[test]
    fn a_pixel_a_cell_edit_remaps_selects_the_slot_it_is_drawn_in() {
        let p = preview(
            &["rk", "k."],
            Some(r#"return { ["0,0"] = { remap = { [9] = 12 }, flip_x = true } }"#),
            UNEDITED,
        );
        let view = p.view().unwrap();
        assert_eq!(view.after.pixels, art(&["kg", ".k"]).0);
        assert_eq!(view.selects, [Some(1), Some(12), None, Some(1)]);
    }

    #[test]
    fn a_reloaded_sheet_keeps_the_current_cell_while_it_draws_something() {
        let mut p = preview(&["rg..rgrg", "gr..grgr"], None, UNEDITED);
        p.step(Dir::Next);
        assert_eq!(index(&p), 3);
        let reload = |p: &mut Preview, rows: &[&str]| {
            let (pixels, width) = art(rows);
            p.set_sheet(Some(SheetSource {
                pixels,
                width,
                cell_edits: None,
            }));
            update(p, UNEDITED);
        };
        reload(&mut p, &["kk..rgrg", "kk..grgr"]);
        assert_eq!(index(&p), 3);
        // Cell 3 now draws nothing: the next one that does.
        reload(&mut p, &["kk....rg", "kk....gr"]);
        assert_eq!(index(&p), 4);
    }

    #[test]
    fn a_click_on_either_image_selects_the_pixel_s_slot() {
        let p = preview(&["xr", ".r"], None, UNEDITED);
        let at = Vector2::new(100.0, 50.0);
        for which in 0..2 {
            let rect = image_rect(at, which, 2);
            let half = rect.width / 2.0;
            let pixel =
                |x: f32, y: f32| Vector2::new(rect.x + x * half + 1.0, rect.y + y * half + 1.0);
            assert_eq!(slot_at(&p, at, pixel(1.0, 0.0)), Some(9));
            assert_eq!(slot_at(&p, at, pixel(0.0, 0.0)), None, "off-palette");
            assert_eq!(slot_at(&p, at, pixel(0.0, 1.0)), None, "transparent");
        }
        assert_eq!(slot_at(&p, at, Vector2::new(at.x - 5.0, at.y)), None);
    }

    #[test]
    fn a_16_pixel_cell_fills_its_image_box() {
        let rect = image_rect(Vector2::zero(), 1, 16);
        assert_eq!(rect.width, IMAGE);
        assert!(rect.x + rect.width <= WIDTH);
    }
}
