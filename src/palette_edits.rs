//! The **palette edits** (ADR 0035): read from the optional
//! `palette/edits.lua` and applied to the **source palette** once, when
//! the art loads, on every platform. The file lists the whole
//! **palette** in order; each slot names the **source slot** it came from
//! and, optionally, a new color, or is a new color with no source pixels:
//!
//! ```lua
//! return {
//!   { from = 1 },                     -- source slot 1, unchanged, now slot 1
//!   { from = 9, color = "29adff" },   -- source slot 9, recolored, now slot 2
//!   { color = "ffffff" },             -- a slot with no source pixels
//! }
//! ```
//!
//! Source slots not listed are deleted. [`crate::art::compose`] applies
//! it to the art.

use crate::data_file::{integer, key_name};
use crate::palette::Palette;
use sola_raylib::prelude::Color;

/// The palette edits file, relative to the project root.
pub(crate) const FILE: &str = "palette/edits.lua";

/// The most slots a palette holds.
pub(crate) const MAX_SLOTS: usize = 256;

/// One slot of the palette, as the file lists it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Slot {
    /// The 1-based source slot whose pixels draw in this slot, or `None`
    /// for a slot added with no source pixels. A slot sets at least one
    /// of `from` and `color`.
    pub(crate) from: Option<i32>,
    /// The slot's color, `None` to keep its source slot's.
    pub(crate) color: Option<(u8, u8, u8)>,
}

/// The palette edits applied to a source palette.
pub(crate) struct Applied {
    /// The palette the game draws with.
    pub(crate) palette: Palette,
    /// For each source slot (index 0 is slot 1), the palette slot it is
    /// now, or `None` when it was deleted.
    pub(crate) moved_to: Vec<Option<i32>>,
}

/// Reads the palette edits file's `text` against a source palette of
/// `source_slots` slots: its slots in order, and a warning for each
/// problem found. `None` when the file as a whole doesn't read (it fails
/// to run or doesn't return a table); the palette is then the source
/// palette. Otherwise each entry that reads applies, and one that doesn't
/// (a bad key or value, a source slot past the source palette or listed
/// again, a slot past [`MAX_SLOTS`]) is skipped with a warning.
pub(crate) fn read(text: &str, source_slots: usize) -> (Option<Vec<Slot>>, Vec<String>) {
    let mut warnings = Vec::new();
    match crate::data_file::read_table(FILE, text, |root| {
        read_slots(root, source_slots, &mut warnings)
    }) {
        Ok(slots) => (Some(slots), warnings),
        Err(e) => {
            warnings.push(format!("{FILE}: {e}; the palette is palette.png's"));
            (None, warnings)
        }
    }
}

/// The palette `slots` make of `source`.
pub(crate) fn apply(source: &Palette, slots: &[Slot]) -> Applied {
    let mut moved_to = vec![None; source.len()];
    let colors = slots
        .iter()
        .enumerate()
        .map(|(i, slot)| {
            if let Some(from) = slot.from {
                moved_to[from as usize - 1] = Some(i as i32 + 1);
            }
            match (slot.color, slot.from) {
                (Some((r, g, b)), _) => Color::new(r, g, b, 255),
                (None, Some(from)) => source.lookup(from),
                (None, None) => unreachable!("a slot names a source slot or a color"),
            }
        })
        .collect();
    Applied {
        palette: Palette::from_colors(colors),
        moved_to,
    }
}

/// A warning when `source` has two slots of one color, whose pixels then
/// belong to the lower slot.
pub(crate) fn duplicates_warning(source: &Palette) -> Option<String> {
    let colors = source.colors();
    let pairs: Vec<String> = colors
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let first = source.slot_of(c.r, c.g, c.b)?;
            (first != i as i32 + 1).then(|| format!("{} as {first}", i + 1))
        })
        .collect();
    (!pairs.is_empty()).then(|| {
        format!(
            "palette.png has slots of the same color (slot {}); their pixels belong to the lower slot",
            pairs.join(", slot ")
        )
    })
}

/// The slots of the file's returned table, in order.
fn read_slots(
    root: mlua::Table,
    source_slots: usize,
    warnings: &mut Vec<String>,
) -> Result<Vec<Slot>, String> {
    let mut entries = std::collections::BTreeMap::new();
    for pair in root.pairs::<mlua::Value, mlua::Value>() {
        let (key, value) = pair.map_err(|e| e.to_string())?;
        match integer(&key).filter(|i| *i >= 1) {
            Some(i) if matches!(key, mlua::Value::Integer(_)) => {
                entries.insert(i, value);
            }
            _ => warnings.push(format!(
                "{FILE}: `{}` isn't a slot of the list; skipped",
                key_name(&key)
            )),
        }
    }
    let mut slots = Vec::new();
    let mut listed = std::collections::BTreeSet::new();
    let mut past_max = 0;
    for (i, value) in entries {
        let slot = read_slot(&value, source_slots).and_then(|slot| match slot.from {
            Some(from) if !listed.insert(from) => Err(format!("lists source slot {from} again")),
            _ => Ok(slot),
        });
        match slot {
            Ok(_) if slots.len() == MAX_SLOTS => past_max += 1,
            Ok(slot) => slots.push(slot),
            Err(why) => warnings.push(format!("{FILE}: entry [{i}] {why}; skipped")),
        }
    }
    if past_max > 0 {
        warnings.push(format!(
            "{FILE}: lists more than {MAX_SLOTS} slots; the {past_max} past slot {MAX_SLOTS} are dropped"
        ));
    }
    Ok(slots)
}

/// One entry of the list as a slot, or why it isn't one.
fn read_slot(value: &mlua::Value, source_slots: usize) -> Result<Slot, String> {
    let mlua::Value::Table(table) = value else {
        return Err("isn't a table".into());
    };
    let mut slot = Slot {
        from: None,
        color: None,
    };
    for pair in table.pairs::<mlua::Value, mlua::Value>() {
        let (key, value) = pair.map_err(|e| e.to_string())?;
        match key_name(&key).as_str() {
            "from" => {
                let from = integer(&value)
                    .filter(|n| *n >= 1)
                    .ok_or("has a `from` that isn't a source slot")?;
                if from as usize > source_slots {
                    return Err(format!(
                        "has `from = {from}`, past palette.png's {source_slots} slots"
                    ));
                }
                slot.from = Some(from as i32);
            }
            "color" => {
                slot.color =
                    Some(hex_color(&value).ok_or("has a `color` that isn't an \"rrggbb\" string")?);
            }
            name => return Err(format!("has an unknown key `{name}`")),
        }
    }
    if slot.from.is_none() && slot.color.is_none() {
        return Err("has no `from` and no `color`".into());
    }
    Ok(slot)
}

/// A color written `"rrggbb"`, in hex digits of either case.
fn hex_color(value: &mlua::Value) -> Option<(u8, u8, u8)> {
    let mlua::Value::String(s) = value else {
        return None;
    };
    let s = s.to_str().ok()?;
    if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
    Some((channel(0)?, channel(2)?, channel(4)?))
}
