//! The art compose (ADR 0035, ADR 0033): how the **sprite sheet** and
//! every **image** come out of their source pixels, on every platform.
//! [`compose`] is the one entry point; the **palette edits**
//! ([`crate::palette_edits`]) and the **cell edits**
//! ([`crate::cell_edits`]) are its two steps.

use crate::palette::Palette;
use crate::palette_edits::Slot;
use sola_raylib::prelude::Color;

/// The source pixels of one piece of art.
#[derive(Clone, Copy)]
pub(crate) struct Source<'a> {
    /// The file the pixels come from, as warnings name it
    /// (`sprites.png`, `images/title.png`).
    pub(crate) name: &'a str,
    /// Row-major pixels, `width` wide.
    pub(crate) pixels: &'a [Color],
    pub(crate) width: i32,
}

/// The cell edits file's text and the sheet's cell size. Only the sprite
/// sheet has cell edits.
#[derive(Clone, Copy)]
pub(crate) struct CellEditsText<'a> {
    pub(crate) text: &'a str,
    pub(crate) sprite_size: i32,
}

/// The palettes every piece of art of one load composes with: the
/// **source palette**, and the **palette** the palette edits make of it,
/// read once.
pub(crate) struct Palettes {
    source: Palette,
    applied: crate::palette_edits::Applied,
    /// A warning for each problem of the palette: `palette.png`'s own (see
    /// [`crate::assets::read_source_palette`]), the source palette's
    /// duplicate colors and the palette edits file's. They are the same
    /// for every art composed with these palettes, so the caller logs
    /// them once.
    pub(crate) warnings: Vec<String>,
}

impl Palettes {
    /// The `source` palette (`palette.png`, or Pico-8's without one) with
    /// the palette edits file's text (`None` with no file). A file that
    /// doesn't read leaves the source palette.
    pub(crate) fn new(source: Palette, palette_edits: Option<&str>) -> Self {
        let (slots, warnings) = match palette_edits {
            Some(text) => crate::palette_edits::read(text, source.len()),
            None => (None, Vec::new()),
        };
        let mut palettes = Self::from_slots(source, slots.as_deref());
        palettes.warnings.splice(0..0, warnings);
        palettes
    }

    /// The `source` palette with the palette edits' `slots` as read
    /// (`None`: no palette edits).
    pub(crate) fn from_slots(source: Palette, slots: Option<&[Slot]>) -> Self {
        let applied = match slots {
            Some(slots) => crate::palette_edits::apply(&source, slots),
            None => crate::palette_edits::Applied {
                palette: source.clone(),
                moved_to: (1..=source.len() as i32).map(Some).collect(),
            },
        };
        Self {
            warnings: crate::palette_edits::duplicates_warning(&source)
                .into_iter()
                .collect(),
            source,
            applied,
        }
    }

    /// The **palette** the game draws with: the source palette with the
    /// palette edits applied. The active palette is this, so slot lookups
    /// and pixel reads follow the edits.
    pub(crate) fn palette(&self) -> &Palette {
        &self.applied.palette
    }

    /// Takes the palette, dropping the rest.
    pub(crate) fn into_palette(self) -> Palette {
        self.applied.palette
    }
}

/// The art as the game draws it.
pub(crate) struct Composed {
    /// Row-major, as wide as the source.
    pub(crate) pixels: Vec<Color>,
    /// Each pixel's **palette slot**, `None` for a transparent or
    /// **off-palette pixel**: the slot the art compose put it in, which
    /// a pixel read by RGB can't tell apart when two slots share a color.
    /// Only the palette editor's preview reads it.
    #[cfg(desktop)]
    pub(crate) slots: Vec<Option<i32>>,
    /// A warning for each problem of this art: its **off-palette pixels**
    /// (one warning for them all) and the cell edits file's problems.
    pub(crate) warnings: Vec<String>,
}

/// Composes `source` with the `palettes` and, for the sheet, the cell
/// edits.
///
/// Each source pixel is matched by RGB to its **source slot** (the lowest
/// of two with one color) and drawn in that slot's current color, alpha
/// kept. A pixel matching no source slot, or a deleted one, is
/// off-palette: it draws as painted. Then the cell edits apply (recolor,
/// then flip, then turn); their slots name current palette slots, and no
/// remap catches an off-palette pixel. With no palette edits only the
/// cell edits change pixels, as before ADR 0035. No problem fails the
/// compose.
pub(crate) fn compose(
    source: Source<'_>,
    palettes: &Palettes,
    cell_edits: Option<CellEditsText<'_>>,
) -> Composed {
    let mut warnings = Vec::new();
    let lowest_slot = lowest_slots(&palettes.source);
    let palette = palettes.palette();
    let moved_to = &palettes.applied.moved_to;
    let mut off_palette = 0usize;
    let (pixels, slots): (Vec<Color>, Vec<Option<i32>>) = source
        .pixels
        .iter()
        .map(|c| {
            if c.a == 0 {
                return (*c, None);
            }
            let now = lowest_slot
                .get(&(c.r, c.g, c.b))
                .and_then(|&s| moved_to[s as usize - 1]);
            match now {
                Some(slot) => {
                    let to = palette.lookup(slot);
                    (Color::new(to.r, to.g, to.b, c.a), Some(slot))
                }
                None => {
                    off_palette += 1;
                    (*c, None)
                }
            }
        })
        .unzip();
    if off_palette > 0 {
        warnings.push(format!(
            "{}: {off_palette} off-palette pixel{} (in no palette slot) draw as painted",
            source.name,
            if off_palette == 1 { "" } else { "s" }
        ));
    }
    let (pixels, slots) = match cell_edits {
        Some(cells) => {
            let out = crate::cell_edits::apply(
                &pixels,
                &slots,
                source.width,
                cells.sprite_size,
                cells.text,
                palette,
            );
            warnings.extend(out.warnings);
            (out.pixels, out.slots)
        }
        None => (pixels, slots),
    };
    #[cfg(not(desktop))]
    let _ = slots;
    Composed {
        pixels,
        #[cfg(desktop)]
        slots,
        warnings,
    }
}

/// Each color of `palette` to its lowest slot.
fn lowest_slots(palette: &Palette) -> std::collections::HashMap<(u8, u8, u8), i32> {
    let mut slots = std::collections::HashMap::new();
    for (i, c) in palette.colors().iter().enumerate() {
        slots.entry((c.r, c.g, c.b)).or_insert(i as i32 + 1);
    }
    slots
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Art drawn as text, one char per pixel, in Pico-8's colors: `.`
    /// transparent, `k` black (slot 1), `r` red (slot 9), `g` green (slot
    /// 12), `b` blue (slot 13), `w` white (slot 8), `x` a color in no
    /// slot. Returns the pixels and the width.
    pub(crate) fn art(rows: &[&str]) -> (Vec<Color>, i32) {
        let pixels = rows
            .iter()
            .flat_map(|row| row.chars())
            .map(|c| match c {
                '.' => Color::new(0, 0, 0, 0),
                'k' => Color::new(0, 0, 0, 255),
                'r' => Color::new(255, 0, 77, 255),
                'g' => Color::new(0, 228, 54, 255),
                'b' => Color::new(41, 173, 255, 255),
                'w' => Color::new(255, 241, 232, 255),
                'x' => Color::new(1, 2, 3, 255),
                // The colors palette edits recolor to in these tests.
                'Y' => Color::new(0x11, 0x22, 0x33, 255),
                'Z' => Color::new(0xaa, 0xbb, 0xcc, 255),
                other => panic!("no color for {other:?}"),
            })
            .collect();
        (pixels, rows[0].len() as i32)
    }

    /// The art compose's result in a test: the art, and the palette it
    /// composed with.
    pub(crate) struct Out {
        pub(crate) pixels: Vec<Color>,
        pub(crate) slots: Vec<Option<i32>>,
        pub(crate) warnings: Vec<String>,
        pub(crate) palette: Palette,
        pub(crate) palette_warnings: Vec<String>,
    }

    /// Composes the art `rows` (Pico-8 source palette) with the palette
    /// edits `palette_edits` and, in 2-pixel cells, the cell edits
    /// `cell_edits`.
    pub(crate) fn composed(
        rows: &[&str],
        palette_edits: Option<&str>,
        cell_edits: Option<&str>,
    ) -> Out {
        composed_with(rows, &Palette::pico8(), palette_edits, cell_edits)
    }

    pub(crate) fn composed_with(
        rows: &[&str],
        source_palette: &Palette,
        palette_edits: Option<&str>,
        cell_edits: Option<&str>,
    ) -> Out {
        let (pixels, width) = art(rows);
        let source = Source {
            name: "sprites.png",
            pixels: &pixels,
            width,
        };
        let cell_edits = cell_edits.map(|text| CellEditsText {
            text,
            sprite_size: 2,
        });
        let palettes = Palettes::new(source_palette.clone(), palette_edits);
        let art = compose(source, &palettes, cell_edits);
        Out {
            pixels: art.pixels,
            slots: art.slots,
            warnings: art.warnings,
            palette: palettes.palette().clone(),
            palette_warnings: palettes.warnings,
        }
    }

    /// Pico-8's palette with slot 9 recolored to `color`: the list of all
    /// 16 source slots in order.
    fn recolor_red(color: &str) -> String {
        let slots: Vec<String> = (1..=16)
            .map(|i| match i {
                9 => format!("{{ from = 9, color = \"{color}\" }}"),
                _ => format!("{{ from = {i} }}"),
            })
            .collect();
        format!("return {{ {} }}", slots.join(", "))
    }

    #[test]
    fn a_recolor_reaches_every_pixel_of_its_source_slot() {
        let out = composed(&["rgrk", "r.br"], Some(&recolor_red("112233")), None);
        assert_eq!(out.pixels, art(&["YgYk", "Y.bY"]).0);
        assert_eq!(out.palette.lookup(9), Color::new(0x11, 0x22, 0x33, 255));
        assert!(out.warnings.is_empty(), "{:?}", out.warnings);
        assert!(
            out.palette_warnings.is_empty(),
            "{:?}",
            out.palette_warnings
        );
    }

    #[test]
    fn with_no_palette_edits_the_art_and_palette_are_the_source() {
        let rows = ["rgkb", "bk.b"];
        let out = composed(&rows, None, None);
        assert_eq!(out.pixels, art(&rows).0);
        assert_eq!(out.palette.colors(), Palette::pico8().colors());
        assert!(out.warnings.is_empty(), "{:?}", out.warnings);
        assert!(
            out.palette_warnings.is_empty(),
            "{:?}",
            out.palette_warnings
        );
    }

    #[test]
    fn with_no_palette_edits_off_palette_pixels_still_draw_as_painted_with_one_warning() {
        let rows = ["rxkx", "x..r"];
        let out = composed(&rows, None, None);
        assert_eq!(out.pixels, art(&rows).0);
        assert_eq!(out.warnings.len(), 1, "{:?}", out.warnings);
        assert!(
            out.warnings[0].starts_with("sprites.png") && out.warnings[0].contains("3 off-palette"),
            "{:?}",
            out.warnings
        );
    }

    #[test]
    fn with_no_palette_edits_a_duplicate_source_color_still_warns_once() {
        let mut colors = Palette::pico8().colors().to_vec();
        colors[2] = colors[0];
        let source = Palette::from_colors(colors);
        let out = composed_with(&["kr"], &source, None, None);
        assert_eq!(out.pixels, art(&["kr"]).0);
        assert_eq!(out.palette_warnings.len(), 1, "{:?}", out.palette_warnings);
        assert!(
            out.palette_warnings[0].contains("slot 3 as 1"),
            "{:?}",
            out.palette_warnings
        );
    }

    #[test]
    fn a_reorder_changes_slot_numbers_but_not_how_the_art_looks() {
        // Red (source 9) is now slot 1, black (source 1) slot 9.
        let slots: Vec<String> = (1..=16)
            .map(|i| match i {
                1 => "{ from = 9 }".to_owned(),
                9 => "{ from = 1 }".to_owned(),
                _ => format!("{{ from = {i} }}"),
            })
            .collect();
        let text = format!("return {{ {} }}", slots.join(", "));
        let rows = ["rgkb", "bk.r"];
        let out = composed(&rows, Some(&text), None);
        assert_eq!(out.pixels, art(&rows).0);
        assert_eq!(out.palette.lookup(1), art(&["r"]).0[0]);
        assert_eq!(out.palette.lookup(9), art(&["k"]).0[0]);
        assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    }

    #[test]
    fn a_deleted_source_slot_draws_as_painted_with_one_warning() {
        // Only black and green are kept; red and blue are deleted.
        let out = composed(
            &["rgkb", "bk.r"],
            Some(r#"return { { from = 1, color = "aabbcc" }, { from = 12 } }"#),
            None,
        );
        assert_eq!(out.pixels, art(&["rgZb", "bZ.r"]).0);
        assert_eq!(out.palette.len(), 2);
        assert_eq!(out.warnings.len(), 1, "{:?}", out.warnings);
        assert!(
            out.warnings[0].starts_with("sprites.png") && out.warnings[0].contains("4 off-palette"),
            "{:?}",
            out.warnings
        );
    }

    #[test]
    fn a_slot_with_no_source_pixels_adds_a_color() {
        let text = format!(
            "return {{ {}, {{ color = \"112233\" }} }}",
            (1..=16)
                .map(|i| format!("{{ from = {i} }}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let rows = ["rgkb"];
        let out = composed(&rows, Some(&text), None);
        assert_eq!(out.pixels, art(&rows).0);
        assert_eq!(out.palette.len(), 17);
        assert_eq!(out.palette.lookup(17), art(&["Y"]).0[0]);
    }

    #[test]
    fn an_off_palette_pixel_draws_as_painted_with_one_warning() {
        let out = composed(&["rxkx", "x..r"], Some(&recolor_red("112233")), None);
        assert_eq!(out.pixels, art(&["Yxkx", "x..Y"]).0);
        assert_eq!(out.warnings.len(), 1, "{:?}", out.warnings);
        assert!(
            out.warnings[0].contains("3 off-palette"),
            "{:?}",
            out.warnings
        );
    }

    #[test]
    fn a_duplicate_source_color_warns_once_and_its_pixels_follow_the_lower_slot() {
        // Source slot 3 has slot 1's color (black).
        let mut colors = Palette::pico8().colors().to_vec();
        colors[2] = colors[0];
        let source = Palette::from_colors(colors);
        let text = format!(
            "return {{ {} }}",
            (1..=16)
                .map(|i| match i {
                    1 => "{ from = 1, color = \"112233\" }".to_owned(),
                    3 => "{ from = 3, color = \"aabbcc\" }".to_owned(),
                    _ => format!("{{ from = {i} }}"),
                })
                .collect::<Vec<_>>()
                .join(", ")
        );
        let out = composed_with(&["kr"], &source, Some(&text), None);
        assert_eq!(out.pixels, art(&["Yr"]).0);
        assert_eq!(out.palette_warnings.len(), 1, "{:?}", out.palette_warnings);
        assert!(
            out.palette_warnings[0].contains("slot 3 as 1"),
            "{:?}",
            out.palette_warnings
        );
    }

    #[test]
    fn cell_edits_apply_after_palette_edits_and_name_current_slots() {
        // Red (source 9) is now slot 1; green (source 12) slot 2, blue
        // (source 13) slot 3. The cell edits remap slot 1 to slot 3 and
        // knock out slot 2, then flip.
        let out = composed(
            &["rg", "bk"],
            Some(
                r#"return { { from = 9, color = "112233" }, { from = 12 }, { from = 13 }, { from = 1 } }"#,
            ),
            Some(
                r#"return { ["0,0"] = { remap = { [1] = 3 }, transparent = { 2 }, flip_x = true } }"#,
            ),
        );
        assert_eq!(out.pixels, art(&[".b", "kb"]).0);
        assert_eq!(out.slots, [None, Some(3), Some(4), Some(3)]);
        assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    }

    #[test]
    fn a_cell_edit_remap_skips_off_palette_pixels_even_of_a_slot_color() {
        // Blue (source 13) is deleted; red (source 9) is recolored to
        // blue's RGB. The deleted blue pixel is off-palette: the remap of
        // slot 1 doesn't catch it, though its RGB is slot 1's.
        let out = composed(
            &["rb", "rb"],
            Some(r#"return { { from = 9, color = "29adff" }, { from = 12 } }"#),
            Some(r#"return { ["0,0"] = { remap = { [1] = 2 } } }"#),
        );
        assert_eq!(out.pixels, art(&["gb", "gb"]).0);
    }

    #[test]
    fn an_image_with_no_cell_edits_recolors_the_same_way() {
        let (pixels, width) = art(&["rgr", "kr."]);
        let source = Source {
            name: "images/title.png",
            pixels: &pixels,
            width,
        };
        let palettes = Palettes::new(Palette::pico8(), Some(&recolor_red("112233")));
        let out = compose(source, &palettes, None);
        assert_eq!(out.pixels, art(&["YgY", "kY."]).0);
    }

    #[test]
    fn a_palette_edits_file_that_does_not_read_changes_nothing_with_a_warning() {
        let rows = ["rgkb"];
        for text in ["return 3", "return {", "error('no')", "while true do end"] {
            let out = composed(&rows, Some(text), None);
            assert_eq!(out.pixels, art(&rows).0, "{text}");
            assert_eq!(out.palette.colors(), Palette::pico8().colors(), "{text}");
            assert_eq!(
                out.palette_warnings.len(),
                1,
                "{text}: {:?}",
                out.palette_warnings
            );
            assert!(
                out.palette_warnings[0].starts_with(crate::palette_edits::FILE),
                "{:?}",
                out.palette_warnings
            );
        }
    }

    #[test]
    fn bad_entries_are_skipped_with_a_warning_each_and_the_others_apply() {
        let out = composed(
            &["rg"],
            Some(
                r#"return {
                  { from = 9, color = "112233" },
                  { from = 9 },
                  { from = 17 },
                  { color = "12345" },
                  { colour = "123456" },
                  {},
                  "red",
                  { from = 12 },
                  name = "mine",
                }"#,
            ),
            None,
        );
        assert_eq!(out.pixels, art(&["Yg"]).0);
        assert_eq!(out.palette.len(), 2);
        assert_eq!(out.palette.lookup(2), art(&["g"]).0[0]);
        assert_eq!(out.palette_warnings.len(), 7, "{:?}", out.palette_warnings);
    }

    #[test]
    fn slots_past_256_are_dropped_with_one_warning() {
        let text = format!(
            "return {{ {{ from = 9 }}, {} }}",
            vec!["{ color = \"112233\" }"; 300].join(", ")
        );
        let out = composed(&["r"], Some(&text), None);
        assert_eq!(out.palette.len(), 256);
        assert_eq!(out.palette_warnings.len(), 1, "{:?}", out.palette_warnings);
        assert!(
            out.palette_warnings[0].contains("45"),
            "{:?}",
            out.palette_warnings
        );
    }

    #[test]
    fn slot_lookups_and_pixel_reads_resolve_through_the_returned_palette() {
        // Red (source 9) recolored and moved to slot 2.
        let out = composed(
            &["r"],
            Some(r#"return { { from = 1 }, { from = 9, color = "aabbcc" } }"#),
            None,
        );
        crate::palette::set_active(out.palette.clone());
        let px = out.pixels[0];
        assert_eq!(crate::palette::index_of(px.r, px.g, px.b), Some(2));
        assert_eq!(crate::palette::color(2), art(&["Z"]).0[0]);
        crate::palette::set_active(Palette::pico8());
    }
}
