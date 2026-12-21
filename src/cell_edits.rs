//! The **sprite sheet**'s **cell edits** (ADR 0033): read from the
//! optional `sprites/edits.lua` and applied to the **source image**
//! (`sprites.png`) once, when the sheet loads, on every platform, after
//! the **palette edits** ([`crate::art::compose`] runs both). [`apply`]
//! is the whole of it for the engine; the sheet editor opens the file
//! with the same [`read`], so the two can't disagree.

use crate::data_file::{integer, key_name};
use crate::palette::Palette;
use sola_raylib::prelude::Color;

/// The cell edits file, relative to the project root.
pub(crate) const FILE: &str = "sprites/edits.lua";

/// A cell of the sheet by its position: 0-based row and column. Cells
/// order as the sheet reads, row by row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CellPos {
    pub(crate) row: i32,
    pub(crate) col: i32,
}

/// One cell's edit, on top of its source pixels.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CellEdit {
    pub(crate) flip_x: bool,
    pub(crate) flip_y: bool,
    /// Clockwise quarter turns, `0..=3`, after the flips.
    pub(crate) turns: u8,
    /// Palette slots drawn as other slots, before the flips and turns.
    pub(crate) remap: std::collections::BTreeMap<i32, i32>,
    /// Palette slots drawn transparent, before the flips and turns.
    pub(crate) transparent: std::collections::BTreeSet<i32>,
    /// The cell draws nothing. No other field is set alongside it.
    pub(crate) empty: bool,
}

impl CellEdit {
    /// The edit of a cell that draws nothing.
    pub(crate) fn empty() -> Self {
        CellEdit {
            empty: true,
            ..CellEdit::default()
        }
    }
}

/// Every cell edit of the sheet, by cell.
pub(crate) type CellEdits = std::collections::BTreeMap<CellPos, CellEdit>;

/// The sheet with its cell edits applied, as [`apply`] returns it.
pub(crate) struct Applied {
    pub(crate) pixels: Vec<Color>,
    /// Each pixel's palette slot after the remaps and flips, `None` for a
    /// transparent or off-palette pixel.
    pub(crate) slots: Vec<Option<i32>>,
    /// A warning for each problem the file has.
    pub(crate) warnings: Vec<String>,
}

/// The sprite sheet: the source image's `pixels` (row-major, `width`
/// wide, cut into `sprite_size` cells) with the cell edits in `text` (the
/// file's text) applied. `slots` holds each pixel's **palette slot**, or
/// `None` for a transparent or **off-palette pixel**, which no remap or
/// transparent slot catches; remaps draw in `palette`'s colors. A
/// problem never fails the compose. [`crate::art::compose`] is its one
/// caller.
pub(crate) fn apply(
    pixels: &[Color],
    slots: &[Option<i32>],
    width: i32,
    sprite_size: i32,
    text: &str,
    palette: &Palette,
) -> Applied {
    let mut out = Applied {
        pixels: pixels.to_vec(),
        slots: slots.to_vec(),
        warnings: Vec::new(),
    };
    let (edits, warnings) = read(text);
    out.warnings = warnings;
    if width <= 0 || sprite_size <= 0 {
        return out;
    }
    let sz = sprite_size as usize;
    let (cols, rows) = (width as usize / sz, pixels.len() / width as usize / sz);
    for (pos, edit) in &edits {
        if pos.col as usize >= cols || pos.row as usize >= rows {
            out.warnings.push(format!(
                "{FILE}: `{},{}` is past the {cols}x{rows} cells of sprites.png; skipped",
                pos.col, pos.row
            ));
            continue;
        }
        let recolor = recoloring(*pos, edit, palette, &mut out.warnings);
        let at: Vec<usize> = cell_pixels(*pos, sprite_size, width).collect();
        let cell: Vec<(Color, Option<i32>)> =
            at.iter().map(|&p| recolor(pixels[p], slots[p])).collect();
        for (i, &to) in at.iter().enumerate() {
            // Undo the turns, then the flips: where the pixel came from.
            let (x, y) = (i % sz, i / sz);
            let (mut sx, mut sy) = (x, y);
            for _ in 0..edit.turns {
                (sx, sy) = (sy, sz - 1 - sx);
            }
            if edit.flip_x {
                sx = sz - 1 - sx;
            }
            if edit.flip_y {
                sy = sz - 1 - sy;
            }
            (out.pixels[to], out.slots[to]) = cell[sy * sz + sx];
        }
    }
    out
}

/// The sheet indices of the pixels of the cell at `pos`, `size` pixels
/// square, on a sheet `width` pixels wide (row-major): the cell's pixels
/// in reading order.
pub(crate) fn cell_pixels(pos: CellPos, size: i32, width: i32) -> impl Iterator<Item = usize> {
    let (size, width) = (size.max(0) as usize, width.max(0) as usize);
    let (x0, y0) = (pos.col as usize * size, pos.row as usize * size);
    (0..size * size).map(move |i| (y0 + i / size) * width + x0 + i % size)
}

/// The pixel transparent cells and slots draw.
const CLEAR: Color = Color::new(0, 0, 0, 0);

/// How `edit` recolors one pixel of the cell at `pos`, given its slot:
/// its remaps and transparent slots, or everything clear for an empty
/// cell; the pixel and its slot after. A remap to a slot `palette` lacks
/// is dropped with a warning.
fn recoloring<'a>(
    pos: CellPos,
    edit: &'a CellEdit,
    palette: &'a Palette,
    warnings: &mut Vec<String>,
) -> impl Fn(Color, Option<i32>) -> (Color, Option<i32>) + 'a {
    let slots = palette.len() as i32;
    for (from, to) in &edit.remap {
        if *to > slots {
            warnings.push(format!(
                "{FILE}: `{},{}` remaps slot {from} to {to}, past the palette's {slots} slots; ignored",
                pos.col, pos.row
            ));
        }
    }
    move |c: Color, slot: Option<i32>| {
        if edit.empty {
            return (CLEAR, None);
        }
        let Some(slot) = slot else {
            return (c, None);
        };
        if edit.transparent.contains(&slot) {
            return (CLEAR, None);
        }
        match edit.remap.get(&slot) {
            Some(&to) if to <= slots => {
                let t = palette.lookup(to);
                (Color::new(t.r, t.g, t.b, c.a), Some(to))
            }
            _ => (c, Some(slot)),
        }
    }
}

/// Reads the cell edits file's `text`: its cell edits, and a warning for
/// each problem found.
///
/// The file runs in an empty Lua state (no standard library, a bound on
/// its work) and must return a table. A file that fails to run or returns
/// something else edits nothing. Otherwise each entry that reads applies;
/// one that doesn't is skipped with a warning naming it.
pub(crate) fn read(text: &str) -> (CellEdits, Vec<String>) {
    let mut edits = CellEdits::new();
    let mut warnings = Vec::new();
    if let Err(e) = read_into(text, &mut edits, &mut warnings) {
        warnings.push(format!("{FILE}: {e}; no cell edits applied"));
        return (CellEdits::new(), warnings);
    }
    (edits, warnings)
}

/// Runs `text` and reads the table it returns into `edits`. An error
/// means the file as a whole doesn't read.
fn read_into(text: &str, edits: &mut CellEdits, warnings: &mut Vec<String>) -> Result<(), String> {
    crate::data_file::read_table(FILE, text, |root| {
        for pair in root.pairs::<mlua::Value, mlua::Value>() {
            let (key, value) = pair.map_err(|e| e.to_string())?;
            let name = key_name(&key);
            let entry = cell_pos(&key)
                .ok_or_else(|| "isn't a cell (\"col,row\")".to_owned())
                .and_then(|pos| read_edit(&value).map(|edit| (pos, edit)));
            match entry {
                Ok((pos, edit)) => {
                    edits.insert(pos, edit);
                }
                Err(why) => warnings.push(format!("{FILE}: `{name}` {why}; skipped")),
            }
        }
        Ok(())
    })
}

/// The cell a key names: the string `"col,row"`, both 0-based, in plain
/// digits as the sheet editor writes them, so no two keys name one cell.
fn cell_pos(key: &mlua::Value) -> Option<CellPos> {
    let mlua::Value::String(s) = key else {
        return None;
    };
    let s = s.to_str().ok()?;
    let (col, row) = s.split_once(',')?;
    let number = |part: &str| {
        let n: i32 = part.parse().ok()?;
        (n >= 0 && n.to_string() == part).then_some(n)
    };
    Some(CellPos {
        col: number(col)?,
        row: number(row)?,
    })
}

/// One entry's value as a cell edit, or why it isn't one.
fn read_edit(value: &mlua::Value) -> Result<CellEdit, String> {
    let mlua::Value::Table(table) = value else {
        return Err("isn't a table".into());
    };
    let mut edit = CellEdit::default();
    for pair in table.pairs::<mlua::Value, mlua::Value>() {
        let (key, value) = pair.map_err(|e| e.to_string())?;
        let name = key_name(&key);
        match name.as_str() {
            "flip_x" => edit.flip_x = boolean(&name, &value)?,
            "flip_y" => edit.flip_y = boolean(&name, &value)?,
            "turns" => match integer(&value) {
                Some(t @ 0..=3) => edit.turns = t as u8,
                _ => return Err("has `turns` that isn't 0, 1, 2 or 3".into()),
            },
            "remap" => edit.remap = remap(&value)?,
            "transparent" => edit.transparent = slot_list(&value)?,
            "empty" => edit.empty = boolean(&name, &value)?,
            _ => return Err(format!("has an unknown key `{name}`")),
        }
    }
    if edit.empty && edit != CellEdit::empty() {
        return Err("is `empty` and sets other keys".into());
    }
    Ok(edit)
}

/// A `remap` value: a table from slot to slot.
fn remap(value: &mlua::Value) -> Result<std::collections::BTreeMap<i32, i32>, String> {
    let bad = || "has a `remap` that isn't a table of slot = slot".to_owned();
    let mlua::Value::Table(table) = value else {
        return Err(bad());
    };
    let mut map = std::collections::BTreeMap::new();
    for pair in table.pairs::<mlua::Value, mlua::Value>() {
        let (from, to) = pair.map_err(|e| e.to_string())?;
        match (slot(&from), slot(&to)) {
            (Some(from), Some(to)) => map.insert(from, to),
            _ => return Err(bad()),
        };
    }
    Ok(map)
}

/// A `transparent` value: a list of slots.
fn slot_list(value: &mlua::Value) -> Result<std::collections::BTreeSet<i32>, String> {
    let bad = || "has a `transparent` that isn't a list of slots".to_owned();
    let mlua::Value::Table(table) = value else {
        return Err(bad());
    };
    let mut set = std::collections::BTreeSet::new();
    for pair in table.pairs::<mlua::Value, mlua::Value>() {
        let (_, v) = pair.map_err(|e| e.to_string())?;
        set.insert(slot(&v).ok_or_else(bad)?);
    }
    Ok(set)
}

/// A palette slot: an integer from 1.
fn slot(value: &mlua::Value) -> Option<i32> {
    integer(value)
        .filter(|s| (1..=i32::MAX as i64).contains(s))
        .map(|s| s as i32)
}

fn boolean(name: &str, value: &mlua::Value) -> Result<bool, String> {
    match value {
        mlua::Value::Boolean(b) => Ok(*b),
        _ => Err(format!("has `{name}` that isn't true or false")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::art::tests::art as sheet;

    /// Composes the sheet `rows` (2-pixel cells, Pico-8 palette, no
    /// palette edits) with the cell edits file `text`: the pixels and the
    /// file's warnings.
    fn composed(rows: &[&str], text: Option<&str>) -> (Vec<Color>, Vec<String>) {
        let out = crate::art::tests::composed(rows, None, text);
        let warnings = out.warnings.into_iter().filter(|w| w.starts_with(FILE));
        (out.pixels, warnings.collect())
    }

    #[test]
    fn with_no_file_the_sheet_is_the_source_image() {
        let rows = ["rgkb", "bk.x"];
        let (pixels, warnings) = composed(&rows, None);
        assert_eq!(pixels, sheet(&rows).0);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn a_horizontal_flip_mirrors_only_its_cell() {
        let (pixels, warnings) = composed(
            &["rgkb", "bk.x"],
            Some(r#"return { ["0,0"] = { flip_x = true } }"#),
        );
        assert_eq!(pixels, sheet(&["grkb", "kb.x"]).0);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn a_vertical_flip_mirrors_its_cell_top_to_bottom() {
        let (pixels, _) = composed(
            &["rgkb", "bk.x"],
            Some(r#"return { ["1,0"] = { flip_y = true } }"#),
        );
        assert_eq!(pixels, sheet(&["rg.x", "bkkb"]).0);
    }

    #[test]
    fn a_quarter_turn_rotates_its_cell_clockwise() {
        let (pixels, _) = composed(&["rg", "bk"], Some(r#"return { ["0,0"] = { turns = 1 } }"#));
        assert_eq!(pixels, sheet(&["br", "kg"]).0);
        let (pixels, _) = composed(&["rg", "bk"], Some(r#"return { ["0,0"] = { turns = 2 } }"#));
        assert_eq!(pixels, sheet(&["kb", "gr"]).0);
        let (pixels, _) = composed(&["rg", "bk"], Some(r#"return { ["0,0"] = { turns = 3 } }"#));
        assert_eq!(pixels, sheet(&["gk", "rb"]).0);
    }

    #[test]
    fn a_flip_applies_before_the_turn() {
        // Flipped: g r / k b. Then turned clockwise.
        let (pixels, _) = composed(
            &["rg", "bk"],
            Some(r#"return { ["0,0"] = { flip_x = true, turns = 1 } }"#),
        );
        assert_eq!(pixels, sheet(&["kg", "br"]).0);
    }

    #[test]
    fn turns_outside_0_to_3_skip_the_entry_with_a_warning() {
        let (pixels, warnings) =
            composed(&["rg", "bk"], Some(r#"return { ["0,0"] = { turns = 4 } }"#));
        assert_eq!(pixels, sheet(&["rg", "bk"]).0);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0].contains("0,0") && warnings[0].contains("turns"),
            "{warnings:?}"
        );
    }

    #[test]
    fn a_remap_draws_one_slot_as_another() {
        let (pixels, warnings) = composed(
            &["rg", "bk"],
            Some(r#"return { ["0,0"] = { remap = { [9] = 12 } } }"#),
        );
        assert_eq!(pixels, sheet(&["gg", "bk"]).0);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn remaps_look_each_pixel_up_once_and_never_chain() {
        // Red becomes green and green becomes blue; red never reaches blue.
        let (pixels, _) = composed(
            &["rg", "bk"],
            Some(r#"return { ["0,0"] = { remap = { [9] = 12, [12] = 13 } } }"#),
        );
        assert_eq!(pixels, sheet(&["gb", "bk"]).0);
    }

    #[test]
    fn a_transparent_slot_knocks_its_pixels_out() {
        let (pixels, _) = composed(
            &["rg", "bk"],
            Some(r#"return { ["0,0"] = { transparent = { 9, 1 } } }"#),
        );
        assert_eq!(pixels, sheet(&[".g", "b."]).0);
    }

    #[test]
    fn pixels_in_no_slot_and_transparent_pixels_are_left_alone() {
        // `.` has black's RGB, but no alpha: it isn't slot 1.
        let (pixels, _) = composed(
            &["k.", "xr"],
            Some(r#"return { ["0,0"] = { remap = { [1] = 9, [9] = 12 } } }"#),
        );
        assert_eq!(pixels, sheet(&["r.", "xg"]).0);
    }

    #[test]
    fn a_remap_applies_before_the_flip_and_turn() {
        let (pixels, _) = composed(
            &["rg", "bk"],
            Some(r#"return { ["0,0"] = { remap = { [9] = 13 }, flip_y = true } }"#),
        );
        assert_eq!(pixels, sheet(&["bk", "bg"]).0);
    }

    #[test]
    fn a_remap_to_a_slot_past_the_palette_is_ignored_with_a_warning() {
        let (pixels, warnings) = composed(
            &["rg", "bk"],
            Some(r#"return { ["0,0"] = { remap = { [9] = 17, [12] = 13 } } }"#),
        );
        assert_eq!(pixels, sheet(&["rb", "bk"]).0);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("17"), "{warnings:?}");
    }

    #[test]
    fn an_empty_cell_draws_nothing() {
        let (pixels, _) = composed(
            &["rgkb", "bk.x"],
            Some(r#"return { ["1,0"] = { empty = true } }"#),
        );
        assert_eq!(pixels, sheet(&["rg..", "bk.."]).0);
    }

    #[test]
    fn an_empty_cell_with_other_keys_is_skipped_with_a_warning() {
        let (pixels, warnings) = composed(
            &["rg", "bk"],
            Some(r#"return { ["0,0"] = { empty = true, flip_x = true } }"#),
        );
        assert_eq!(pixels, sheet(&["rg", "bk"]).0);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
    }

    #[test]
    fn a_cell_past_the_source_image_is_skipped_with_one_warning() {
        // The sheet is 2 cells wide and 1 tall; a 3-pixel-wide strip
        // leaves no whole cell past column 0.
        let (pixels, warnings) = composed(
            &["rgkb", "bk.x"],
            Some(r#"return { ["2,0"] = { flip_x = true }, ["0,1"] = { empty = true } }"#),
        );
        assert_eq!(pixels, sheet(&["rgkb", "bk.x"]).0);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(
            warnings[0].contains("2,0") && warnings[1].contains("0,1"),
            "{warnings:?}"
        );
        let (pixels, warnings) = composed(
            &["rgk", "bk."],
            Some(r#"return { ["1,0"] = { empty = true } }"#),
        );
        assert_eq!(pixels, sheet(&["rgk", "bk."]).0);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
    }

    #[test]
    fn a_bad_entry_is_skipped_and_the_others_apply() {
        let (pixels, warnings) = composed(
            &["rgkb", "bk.x"],
            Some(
                r#"return {
                  ["0,0"] = { flip_x = true },
                  ["1,0"] = { spin = 2 },
                  ["a,b"] = { empty = true },
                  ["1,0 "] = "flip",
                }"#,
            ),
        );
        assert_eq!(pixels, sheet(&["grkb", "kb.x"]).0);
        assert_eq!(warnings.len(), 3, "{warnings:?}");
    }

    #[test]
    fn a_file_that_does_not_read_edits_nothing() {
        let cases = ["return 3", "return {", "error('no')", "while true do end"];
        for text in cases {
            let (pixels, warnings) = composed(&["rg", "bk"], Some(text));
            assert_eq!(pixels, sheet(&["rg", "bk"]).0, "{text}");
            assert_eq!(warnings.len(), 1, "{text}: {warnings:?}");
            assert!(warnings[0].starts_with(FILE), "{warnings:?}");
        }
    }

    #[test]
    fn a_cell_key_must_be_written_as_the_editor_writes_it() {
        // Padded or signed keys would name a cell twice; only "col,row"
        // in plain digits does.
        let (pixels, warnings) = composed(
            &["rg", "bk"],
            Some(
                r#"return { [" 0,0"] = { flip_x = true }, ["+0,0"] = { flip_y = true }, ["00,0"] = { turns = 1 } }"#,
            ),
        );
        assert_eq!(pixels, sheet(&["rg", "bk"]).0);
        assert_eq!(warnings.len(), 3, "{warnings:?}");
    }
}
