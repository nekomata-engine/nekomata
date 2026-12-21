//! The **sprite sheet**'s **cell edits** (ADR 0033): read from the
//! optional `sprites/edits.lua` and applied to the **source image**
//! (`sprites.png`) once, when the sheet loads, on every platform.
//! [`compose`] is the whole of it for the engine; the sheet editor opens
//! the file with the same [`read`], so the two can't disagree.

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

/// Lua instructions the file may run before it counts as stuck, in
/// steps of [`HOOK_STEP`].
const HOOK_STEP: u32 = 10_000;
const MAX_HOOK_STEPS: u32 = 100;

/// The sprite sheet: the source image's `source` pixels (row-major,
/// `width` wide, cut into `sprite_size` cells) with the cell edits in
/// `text` (the file's text, `None` with no file) applied, slots resolved
/// through `palette`. Returns the composed pixels and a warning for each
/// problem the file has; a problem never fails the compose.
pub(crate) fn compose(
    source: &[Color],
    width: i32,
    sprite_size: i32,
    text: Option<&str>,
    palette: &Palette,
) -> (Vec<Color>, Vec<String>) {
    let mut pixels = source.to_vec();
    let Some(text) = text else {
        return (pixels, Vec::new());
    };
    let (edits, mut warnings) = read(text);
    if width <= 0 || sprite_size <= 0 {
        return (pixels, warnings);
    }
    let sz = sprite_size as usize;
    let width = width as usize;
    let (cols, rows) = (width / sz, source.len() / width / sz);
    for (pos, edit) in &edits {
        if pos.col as usize >= cols || pos.row as usize >= rows {
            warnings.push(format!(
                "{FILE}: `{},{}` is past the {cols}x{rows} cells of sprites.png; skipped",
                pos.col, pos.row
            ));
            continue;
        }
        let (x0, y0) = (pos.col as usize * sz, pos.row as usize * sz);
        let recolor = recoloring(*pos, edit, palette, &mut warnings);
        let cell: Vec<Color> = (0..sz * sz)
            .map(|i| recolor(source[(y0 + i / sz) * width + x0 + i % sz]))
            .collect();
        for y in 0..sz {
            for x in 0..sz {
                // Undo the turns, then the flips: where the pixel came from.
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
                pixels[(y0 + y) * width + x0 + x] = cell[sy * sz + sx];
            }
        }
    }
    (pixels, warnings)
}

/// The pixel transparent cells and slots draw.
const CLEAR: Color = Color::new(0, 0, 0, 0);

/// How `edit` recolors one source pixel of the cell at `pos`: its remaps
/// and transparent slots, or everything clear for an empty cell. A remap
/// to a slot `palette` lacks is dropped with a warning.
fn recoloring<'a>(
    pos: CellPos,
    edit: &'a CellEdit,
    palette: &'a Palette,
    warnings: &mut Vec<String>,
) -> impl Fn(Color) -> Color + 'a {
    let slots = palette.len() as i32;
    for (from, to) in &edit.remap {
        if *to > slots {
            warnings.push(format!(
                "{FILE}: `{},{}` remaps slot {from} to {to}, past the palette's {slots} slots; ignored",
                pos.col, pos.row
            ));
        }
    }
    move |c: Color| {
        if edit.empty {
            return CLEAR;
        }
        if c.a == 0 {
            return c;
        }
        let Some(slot) = palette.slot_of(c.r, c.g, c.b) else {
            return c;
        };
        if edit.transparent.contains(&slot) {
            return CLEAR;
        }
        match edit.remap.get(&slot) {
            Some(&to) if to <= slots => {
                let t = palette.lookup(to);
                Color::new(t.r, t.g, t.b, c.a)
            }
            _ => c,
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
    let lua = mlua::Lua::new_with(mlua::StdLib::NONE, mlua::LuaOptions::new())
        .map_err(|e| e.to_string())?;
    let steps = std::cell::Cell::new(0u32);
    lua.set_hook(
        mlua::HookTriggers::new().every_nth_instruction(HOOK_STEP),
        move |_, _| {
            steps.set(steps.get() + 1);
            if steps.get() > MAX_HOOK_STEPS {
                Err(mlua::Error::runtime("it runs too long"))
            } else {
                Ok(mlua::VmState::Continue)
            }
        },
    )
    .map_err(|e| e.to_string())?;
    let value: mlua::Value = lua
        .load(text)
        .set_name(format!("={FILE}"))
        .eval()
        .map_err(|e| e.to_string())?;
    let mlua::Value::Table(root) = value else {
        return Err("it doesn't return a table".into());
    };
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

fn integer(value: &mlua::Value) -> Option<i64> {
    match value {
        mlua::Value::Integer(i) => Some(*i),
        mlua::Value::Number(n) if n.fract() == 0.0 => Some(*n as i64),
        _ => None,
    }
}

/// A table key as the warnings name it.
fn key_name(key: &mlua::Value) -> String {
    match key {
        mlua::Value::String(s) => s.to_string_lossy(),
        mlua::Value::Integer(i) => format!("[{i}]"),
        other => format!("[{}]", other.type_name()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sheet drawn as text, one char per pixel: `.` transparent, `k`
    /// black (slot 1), `r` red (slot 9), `g` green (slot 12), `b` blue
    /// (slot 13), `x` a color in no palette slot. Returns the pixels and
    /// the width.
    fn sheet(rows: &[&str]) -> (Vec<Color>, i32) {
        let pixels = rows
            .iter()
            .flat_map(|row| row.chars())
            .map(|c| match c {
                '.' => Color::new(0, 0, 0, 0),
                'k' => Color::new(0, 0, 0, 255),
                'r' => Color::new(255, 0, 77, 255),
                'g' => Color::new(0, 228, 54, 255),
                'b' => Color::new(41, 173, 255, 255),
                'x' => Color::new(1, 2, 3, 255),
                other => panic!("no color for {other:?}"),
            })
            .collect();
        (pixels, rows[0].len() as i32)
    }

    /// Composes the sheet `rows` (2-pixel cells, Pico-8 palette) with
    /// the file `text`.
    fn composed(rows: &[&str], text: Option<&str>) -> (Vec<Color>, Vec<String>) {
        let (pixels, width) = sheet(rows);
        compose(&pixels, width, 2, text, &Palette::pico8())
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
