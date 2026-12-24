//! The palette editor's document: the **palette edits** as the tab sees
//! them (ADR 0035). No drawing: [`PaletteDoc`] holds the palette's slots,
//! their undo history and the commands that change them, and
//! [`PaletteDoc::text`] turns them back into file text. [`PaletteEditor`]
//! ties a document to `palette/edits.lua` and the **source palette**
//! (`palette.png`, read and never written), saving every finished change
//! and reopening when something else writes either file.
//!
//! A file is opened with the game's own reader ([`crate::palette_edits::read`]),
//! so the tab and the game can't disagree about the palette. One that
//! isn't plain data (checked by the restricted loader, never run for
//! that), or has an entry the reader skips, opens read-only and is never
//! overwritten.
//!
//! The document also holds the **cell edits** (`sprites/edits.lua`),
//! because their `remap` and `transparent` slot numbers follow the slots
//! when slots are inserted, deleted or moved ([`renumber`]): one gesture
//! rewrites both files and one undo restores both. The cell edits file
//! opens as the sheet editor opens it; while it is read-only no slot's
//! number changes. Slot numbers in the game's Lua code can't follow, so
//! [`PaletteDoc::take_renumbered`] says when they now name other colors.

use super::color_space::ramp_between;
use super::editor_file::Fingerprint;
use super::encoder::geometry;
use super::palette_dials::{Channel, Dials};
use crate::cell_edits::CellEdits;
use crate::palette::Palette;
use crate::palette_edits::{MAX_SLOTS, Slot};
use sola_raylib::prelude::Color;
use std::path::{Path, PathBuf};

/// A command on the document. Each one is a whole **gesture**, except a
/// drag's [`Command::Begin`] … [`Command::End`], which is one: one undo
/// step when it changes anything.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Command {
    /// Give palette slot `slot` the color `to`.
    Recolor {
        slot: i32,
        to: (u8, u8, u8),
    },
    /// A drag starts: one undo step until [`Command::End`].
    Begin,
    /// Turn slot `slot`'s `channel` encoder by `travel` of its sweep.
    /// Outside a drag (a wheel tick) it is a gesture of its own.
    Turn {
        slot: i32,
        channel: Channel,
        travel: f32,
        fine: bool,
        snap: bool,
    },
    /// The drag ends.
    End,
    /// Slot `slot`'s `channel` takes the value `to`.
    SetChannel {
        slot: i32,
        channel: Channel,
        to: f32,
    },
    /// Slot `slot` shows its source slot's color again.
    ResetColor(i32),
    /// Slot `slot`'s `channel` takes its source slot's value again, the
    /// others kept.
    ResetChannel {
        slot: i32,
        channel: Channel,
    },
    /// A slot with no source pixels joins the end of the palette.
    Add,
    /// A slot with no source pixels goes right after slot `after`.
    Insert {
        after: i32,
    },
    /// Slot `slot` leaves the palette; its source pixels draw as painted,
    /// off the palette.
    Delete(i32),
    /// Slot `slot` moves to number `to` (past the end: last), the slots
    /// between shifting to make room.
    Move {
        slot: i32,
        to: i32,
    },
    /// The slots strictly between `from` and `to`, in either order, make
    /// a **color ramp** from one's color to the other's; both keep theirs.
    Ramp {
        from: i32,
        to: i32,
    },
    Undo,
}

/// The drag in progress: the edits before it, and the unsnapped sweep
/// position of the encoder being turned, so a slow snapped drag keeps
/// moving.
struct Gesture {
    before: Snapshot,
    turning: Option<(i32, Channel, f32)>,
    /// Whether it moved slots.
    renumbers: bool,
}

/// One finished change, as undo takes it back: the edits before it, and
/// whether it moved slots.
struct Step {
    before: Snapshot,
    renumbers: bool,
}

/// The first lines of every palette edits file the tab writes.
const HEADER: &str = "\
-- Palette edits written by the nekomata palette editor (ADR 0035).
-- Hand edits that aren't plain data are lost when the tools save.
";

/// Everything one undo step takes back: the palette's slots, and the
/// **cell edits**, whose slot numbers follow the slots when they move.
#[derive(Debug, Clone, PartialEq)]
struct Snapshot {
    slots: Vec<Slot>,
    cells: CellEdits,
}

/// The palette edits as the tab edits them, with the undo history. Every
/// slot is kept in its normal form ([`normal`]): no `color` that is its
/// source slot's own.
pub(crate) struct PaletteDoc {
    /// The **source palette** the slots name.
    source: Palette,
    current: Snapshot,
    /// Why the file can't be edited (it isn't plain data, or the reader
    /// skips part of it), if so.
    read_only: Option<String>,
    /// Why the cell edits file can't be rewritten, by the sheet editor's
    /// rule, if so: slots then can't move.
    cells_read_only: Option<String>,
    /// Each finished change, oldest first.
    undo: Vec<Step>,
    gesture: Option<Gesture>,
    /// Whether the last finished change or undo moved slots.
    renumbered: bool,
    /// The selected slot and its encoders' values since they last set its
    /// color: a grey keeps the hue it had. Never saved.
    dials: Option<(i32, Dials)>,
}

impl PaletteDoc {
    /// Opens the palette edits file's `text` against the `source`
    /// palette, or the source palette when there's no file, and the cell
    /// edits file's `cells`, with the readers' warnings. The cell edits
    /// open as the sheet editor opens them, read-only included.
    pub(crate) fn open(
        source: Palette,
        text: Option<&str>,
        cells: Option<&str>,
    ) -> (Self, Vec<String>) {
        let unedited = (1..=source.len() as i32)
            .map(|from| Slot {
                from: Some(from),
                color: None,
            })
            .collect();
        let (slots, warnings, read_only) = match text {
            None => (unedited, Vec::new(), None),
            Some(text) => {
                let (slots, warnings) = crate::palette_edits::read(text, source.len());
                // A file the reader skips part of would lose that part on save.
                let read_only = super::restricted_loader::read_plain(text)
                    .err()
                    .or_else(|| warnings.first().cloned());
                (slots.unwrap_or(unedited), warnings, read_only)
            }
        };
        let slots = slots.into_iter().map(|s| normal(&source, s)).collect();
        let (sheet, cell_warnings) = super::sheet_doc::SheetDoc::open(cells);
        let mut warnings = warnings;
        warnings.extend(cell_warnings);
        let doc = PaletteDoc {
            source,
            current: Snapshot {
                slots,
                cells: sheet.edits().clone(),
            },
            read_only,
            cells_read_only: sheet.read_only().map(str::to_owned),
            undo: Vec::new(),
            gesture: None,
            renumbered: false,
            dials: None,
        };
        (doc, warnings)
    }

    /// Runs `command`: `Ok(true)` when it changed the palette (the file
    /// should get it), the refusal when it can't run.
    pub(crate) fn run(&mut self, command: Command) -> Result<bool, String> {
        self.writable()?;
        let changed = self.execute(command)?;
        self.dials = self.dials_after(command);
        Ok(changed)
    }

    fn execute(&mut self, command: Command) -> Result<bool, String> {
        match command {
            Command::Begin => {
                self.begin();
                Ok(false)
            }
            Command::Turn {
                slot,
                channel,
                travel,
                fine,
                snap,
            } => {
                let alone = self.gesture.is_none();
                if alone {
                    self.begin();
                }
                self.turn(slot, channel, travel, fine, snap);
                Ok(alone && self.end_gesture())
            }
            Command::End => Ok(self.end_gesture()),
            Command::Undo => Ok(match self.undo.pop() {
                Some(step) => {
                    self.gesture = None;
                    self.current = step.before;
                    self.renumbered = step.renumbers;
                    true
                }
                None => false,
            }),
            _ => self.gesture(|doc| doc.apply(command)),
        }
    }

    /// The remembered dials once `command` ran: an encoder or a ramp
    /// from or to the slot keeps them, a moved slot takes them along, and
    /// any other change drops them.
    fn dials_after(&self, command: Command) -> Option<(i32, Dials)> {
        let (slot, dials) = self.dials?;
        match command {
            Command::Begin
            | Command::Turn { .. }
            | Command::End
            | Command::SetChannel { .. }
            | Command::ResetChannel { .. } => Some((slot, dials)),
            Command::Ramp { from, to } if slot == from || slot == to => Some((slot, dials)),
            Command::Move { slot: moved, .. } if moved == slot => {
                Some((self.selected_after(command, slot), dials))
            }
            _ => None,
        }
    }

    /// Slot `slot` is the selected one: what another slot's encoders
    /// remembered is dropped.
    pub(crate) fn select(&mut self, slot: i32) {
        self.dials = self.dials.filter(|(s, _)| *s == slot);
    }

    /// What slot `slot`'s encoders show, `None` past the palette.
    pub(crate) fn dials(&self, slot: i32) -> Option<Dials> {
        match self.dials {
            Some((s, dials)) if s == slot => Some(dials),
            _ => self.color(slot).map(Dials::of),
        }
    }

    /// Sets slot `slot`'s `channel` to `value`.
    fn dial(&mut self, slot: i32, channel: Channel, value: f32) -> Result<(), String> {
        let dials = self
            .dials(slot)
            .ok_or_else(|| format!("there's no slot {slot}"))?
            .set(channel, value);
        self.recolor(slot, Some(dials.rgb()))?;
        self.dials = Some((slot, dials));
        Ok(())
    }

    /// The refusal while the file is read-only.
    fn writable(&self) -> Result<(), String> {
        match &self.read_only {
            Some(reason) => Err(format!("read-only: {reason}")),
            None => Ok(()),
        }
    }

    /// Runs `change` as one gesture: whether it changed anything, or its
    /// refusal.
    fn gesture(
        &mut self,
        change: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<bool, String> {
        self.begin();
        let applied = change(self);
        let changed = self.end_gesture();
        applied.map(|()| changed)
    }

    fn begin(&mut self) {
        self.gesture = Some(Gesture {
            before: self.current.clone(),
            turning: None,
            renumbers: false,
        });
    }

    fn turn(&mut self, slot: i32, channel: Channel, travel: f32, fine: bool, snap: bool) {
        let Some(dials) = self.dials(slot) else {
            return;
        };
        let Some(gesture) = &mut self.gesture else {
            return;
        };
        let scale = channel.scale();
        let from = match gesture.turning {
            Some((s, c, n)) if (s, c) == (slot, channel) => n,
            _ => scale.to_n(dials.get(channel)),
        };
        let n = geometry::turned(from, travel, fine);
        gesture.turning = Some((slot, channel, n));
        let _ = self.dial(slot, channel, scale.value_at(n, snap));
    }

    /// Ends the gesture; whether it changed anything (one undo step).
    fn end_gesture(&mut self) -> bool {
        match self.gesture.take() {
            Some(g) if g.before != self.current => {
                self.renumbered = g.renumbers;
                self.undo.push(Step {
                    before: g.before,
                    renumbers: g.renumbers,
                });
                true
            }
            _ => false,
        }
    }

    fn apply(&mut self, command: Command) -> Result<(), String> {
        match command {
            Command::Recolor { slot, to } => self.recolor(slot, Some(to)),
            Command::ResetColor(slot) => self.recolor(slot, None),
            Command::SetChannel { slot, channel, to } => self.dial(slot, channel, to),
            Command::ResetChannel { slot, channel } => {
                let source = self
                    .source_color(slot)
                    .ok_or_else(|| format!("slot {slot} has no source color"))?;
                self.dial(slot, channel, Dials::of(source).get(channel))
            }
            Command::Add => self.insert(self.current.slots.len()),
            Command::Insert { after } => {
                self.index(after)?;
                self.insert(after as usize)
            }
            Command::Delete(slot) => self.delete(slot),
            Command::Move { slot, to } => self.move_slot(slot, to),
            Command::Ramp { from, to } => self.ramp(from, to),
            Command::Begin | Command::Turn { .. } | Command::End | Command::Undo => Ok(()),
        }
    }

    /// Gives slot `slot` the color `color`, `None` for its source slot's.
    fn recolor(&mut self, slot: i32, color: Option<(u8, u8, u8)>) -> Result<(), String> {
        let source = &self.source;
        let Some(s) = usize::try_from(slot)
            .ok()
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| self.current.slots.get_mut(i))
        else {
            return Err(format!("there's no slot {slot}"));
        };
        if s.from.is_none() && color.is_none() {
            return Err(format!("slot {slot} was added, so it has no source color"));
        }
        s.color = color;
        *s = normal(source, *s);
        Ok(())
    }

    /// The 0-based index of slot `slot`, refused past the palette.
    fn index(&self, slot: i32) -> Result<usize, String> {
        usize::try_from(slot)
            .ok()
            .and_then(|s| s.checked_sub(1))
            .filter(|&i| i < self.current.slots.len())
            .ok_or_else(|| format!("there's no slot {slot}"))
    }

    fn delete(&mut self, slot: i32) -> Result<(), String> {
        let index = self.index(slot)?;
        if self.current.slots.len() == 1 {
            return Err("the palette keeps at least one slot".into());
        }
        let mut slots = self.current.slots.clone();
        slots.remove(index);
        let moved_to: Vec<Option<i32>> = (1..=self.current.slots.len() as i32)
            .map(|s| match s.cmp(&slot) {
                std::cmp::Ordering::Less => Some(s),
                std::cmp::Ordering::Equal => None,
                std::cmp::Ordering::Greater => Some(s - 1),
            })
            .collect();
        self.reslot(slots, &moved_to)
    }

    fn move_slot(&mut self, slot: i32, to: i32) -> Result<(), String> {
        let from = self.index(slot)?;
        let len = self.current.slots.len();
        let to = usize::try_from(to).unwrap_or(1).clamp(1, len) - 1;
        let mut order: Vec<usize> = (0..len).collect();
        let moving = order.remove(from);
        order.insert(to, moving);
        let slots = order.iter().map(|&i| self.current.slots[i]).collect();
        let mut moved_to = vec![None; len];
        for (new, &old) in order.iter().enumerate() {
            moved_to[old] = Some(new as i32 + 1);
        }
        self.reslot(slots, &moved_to)
    }

    /// Recolors the slots strictly between `from` and `to` as a **color
    /// ramp** between those two's colors; refused with no slot between.
    fn ramp(&mut self, from: i32, to: i32) -> Result<(), String> {
        let (first, last) = (from.min(to), from.max(to));
        let color = |slot| {
            self.color(slot)
                .ok_or_else(|| format!("there's no slot {slot}"))
        };
        let (start, end) = (color(first)?, color(last)?);
        let between = first + 1..last;
        if between.is_empty() {
            return Err(format!("no slot between {from} and {to} to make a ramp of"));
        }
        let colors = ramp_between(start, end, between.len());
        for (slot, color) in between.zip(colors) {
            self.recolor(slot, Some(color))?;
        }
        Ok(())
    }

    /// A slot with no source pixels at 0-based `index`, in the color of
    /// the slot before it (or black at the start).
    fn insert(&mut self, index: usize) -> Result<(), String> {
        let slots = &self.current.slots;
        if slots.len() >= MAX_SLOTS {
            return Err(format!("the palette holds at most {MAX_SLOTS} slots"));
        }
        let color = self.color(index as i32).unwrap_or((0, 0, 0));
        let mut new = slots.clone();
        new.insert(
            index,
            Slot {
                from: None,
                color: Some(color),
            },
        );
        let moved_to = (1..=slots.len() as i32)
            .map(|s| Some(if s as usize > index { s + 1 } else { s }))
            .collect::<Vec<_>>();
        self.reslot(new, &moved_to)
    }

    /// Replaces the palette's slots with `slots`, where `moved_to[i]` is
    /// the new number of slot `i + 1` (`None`: deleted). The cell edits
    /// follow: every `remap` key and value and `transparent` entry names
    /// its color's new slot, and one naming a deleted slot goes. Refused
    /// while the cell edits file is read-only, unless no slot's number
    /// changes.
    pub(super) fn reslot(
        &mut self,
        slots: Vec<Slot>,
        moved_to: &[Option<i32>],
    ) -> Result<(), String> {
        let renumbers = moved_to
            .iter()
            .enumerate()
            .any(|(i, to)| *to != Some(i as i32 + 1));
        if renumbers {
            if let Some(reason) = &self.cells_read_only {
                return Err(format!(
                    "{} is read-only ({reason}), so slots can't move",
                    crate::cell_edits::FILE
                ));
            }
            self.current.cells = renumber(&self.current.cells, moved_to);
            if let Some(g) = &mut self.gesture {
                g.renumbers = true;
            }
        }
        self.current.slots = slots;
        Ok(())
    }

    /// Imports the palette file `bytes` of extension `ext` (no dot) by
    /// position, as one gesture: its color `i` becomes slot `i`'s, the
    /// slot keeping its source slot; extra colors become new slots, and
    /// slots past its end are deleted. `Ok(true)` when it changed the
    /// palette; the refusal, changing nothing, when the file doesn't read
    /// or the palette can't take it.
    pub(crate) fn import(&mut self, bytes: &[u8], ext: &str) -> Result<bool, String> {
        self.writable()?;
        let colors = super::palette_import::read(bytes, ext)?;
        if colors.is_empty() {
            return Err("the file holds no colors".into());
        }
        if colors.len() > MAX_SLOTS {
            return Err(format!(
                "the file holds {} colors; a palette holds at most {MAX_SLOTS}",
                colors.len()
            ));
        }
        let old = self.current.slots.len();
        if colors.len() < old
            && let Some(reason) = &self.cells_read_only
        {
            return Err(format!(
                "{} is read-only ({reason}), so the import can't delete slots {}-{old}",
                crate::cell_edits::FILE,
                colors.len() + 1
            ));
        }
        let slots = colors
            .iter()
            .enumerate()
            .map(|(i, &color)| {
                let from = self.current.slots.get(i).and_then(|s| s.from);
                normal(
                    &self.source,
                    Slot {
                        from,
                        color: Some(color),
                    },
                )
            })
            .collect();
        let moved_to: Vec<Option<i32>> = (1..=old as i32)
            .map(|s| (s as usize <= colors.len()).then_some(s))
            .collect();
        let changed = self.gesture(|doc| doc.reslot(slots, &moved_to))?;
        self.dials = None;
        Ok(changed)
    }

    /// Slot `slot`, `None` past the palette.
    fn slot(&self, slot: i32) -> Option<Slot> {
        let i = usize::try_from(slot).ok()?.checked_sub(1)?;
        self.current.slots.get(i).copied()
    }

    /// Slot `slot`'s current color, `None` past the palette.
    pub(crate) fn color(&self, slot: i32) -> Option<(u8, u8, u8)> {
        let slot = self.slot(slot)?;
        slot.color.or_else(|| {
            let c = self.source.lookup(slot.from?);
            Some((c.r, c.g, c.b))
        })
    }

    /// The color slot `slot`'s source slot has in the source palette;
    /// `None` for a slot with no source slot, or past the palette.
    pub(crate) fn source_color(&self, slot: i32) -> Option<(u8, u8, u8)> {
        let c = self.source.lookup(self.slot(slot)?.from?);
        Some((c.r, c.g, c.b))
    }

    /// The palette's slots, as the file lists them.
    pub(crate) fn slots(&self) -> &[Slot] {
        &self.current.slots
    }

    /// The Lua that names slot `slot`: its `gfx.COLOR_*` name while the
    /// palette is Pico-8's, otherwise its number.
    pub(crate) fn snippet(&self, slot: i32) -> String {
        let name = usize::try_from(slot)
            .ok()
            .and_then(|s| s.checked_sub(1))
            .and_then(|i| crate::palette::COLOR_NAMES.get(i));
        match name {
            Some(name) if self.is_pico8() => format!("gfx.{name}"),
            _ => slot.to_string(),
        }
    }

    /// The slot selected after `command` ran with slot `selected`
    /// selected: an inserted or added slot, the moved slot where it went,
    /// otherwise `selected`, always on the palette.
    pub(crate) fn selected_after(&self, command: Command, selected: i32) -> i32 {
        let slots = self.current.slots.len() as i32;
        let selected = match command {
            Command::Insert { after } => after + 1,
            Command::Add => slots,
            Command::Move { slot, to } if slot == selected => to,
            _ => selected,
        };
        selected.clamp(1, slots.max(1))
    }

    /// For each slot (index 0 is slot 1), whether another slot has its
    /// current color.
    pub(crate) fn duplicates(&self) -> Vec<bool> {
        let palette = self.palette();
        let key = |c: &Color| (c.r, c.g, c.b);
        let mut count = std::collections::HashMap::new();
        for c in palette.colors() {
            *count.entry(key(c)).or_insert(0) += 1;
        }
        palette
            .colors()
            .iter()
            .map(|c| count[&key(c)] > 1)
            .collect()
    }

    /// Whether the palette is Pico-8's 16 colors in order, so the
    /// `gfx.COLOR_*` names name its slots.
    pub(crate) fn is_pico8(&self) -> bool {
        self.palette().colors() == Palette::pico8().colors()
    }

    /// The **source palette** the slots name.
    pub(crate) fn source(&self) -> &Palette {
        &self.source
    }

    /// The **palette** the game draws with.
    pub(crate) fn palette(&self) -> Palette {
        crate::palette_edits::apply(&self.source, &self.current.slots).palette
    }

    /// Why the file opened read-only, if it did.
    pub(crate) fn read_only(&self) -> Option<&str> {
        self.read_only.as_deref()
    }

    /// Whether there's a change to take back.
    pub(crate) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// The text of the cell edits file holding the cell edits, as the
    /// sheet editor writes it.
    pub(crate) fn cells_text(&self) -> String {
        super::sheet_doc::write(&self.current.cells)
    }

    /// Whether the last finished change (or undo) moved slots, so slot
    /// numbers in the game's Lua code now name other colors; asking
    /// clears it.
    pub(crate) fn take_renumbered(&mut self) -> bool {
        std::mem::take(&mut self.renumbered)
    }

    /// The text of the palette edits file holding the palette: every
    /// slot in order.
    pub(crate) fn text(&self) -> String {
        let mut text = format!("{HEADER}return {{\n");
        for slot in &self.current.slots {
            let mut fields = Vec::new();
            if let Some(from) = slot.from {
                fields.push(format!("from = {from}"));
            }
            if let Some(color) = slot.color {
                fields.push(format!("color = \"{}\"", format_hex(color)));
            }
            text.push_str(&format!("  {{ {} }},\n", fields.join(", ")));
        }
        text.push_str("}\n");
        text
    }
}

/// A color typed as `rrggbb`, with or without a leading `#`.
pub(crate) fn parse_hex(text: &str) -> Option<(u8, u8, u8)> {
    let text = text.trim();
    crate::palette::hex_rgb(text.strip_prefix('#').unwrap_or(text))
}

/// The color typed into the hex field, or why the text isn't one.
pub(crate) fn typed_hex(typed: &str) -> Result<(u8, u8, u8), String> {
    parse_hex(typed).ok_or_else(|| {
        format!(
            "`{}` isn't a color: type six hex digits, rrggbb",
            typed.trim()
        )
    })
}

/// A color as the file and the hex field write it: lowercase `rrggbb`.
pub(crate) fn format_hex((r, g, b): (u8, u8, u8)) -> String {
    format!("{r:02x}{g:02x}{b:02x}")
}

/// `cells` with every slot number `n` renumbered to `moved_to[n - 1]`:
/// `remap` keys and values and `transparent` entries. An entry naming a
/// slot that is `None` there (deleted) goes, and so does a cell edit left
/// changing nothing. A number past `moved_to` (a slot the palette never
/// had, which the game ignores) stays as written.
pub(super) fn renumber(cells: &CellEdits, moved_to: &[Option<i32>]) -> CellEdits {
    let to = |n: i32| match usize::try_from(n - 1).ok().and_then(|i| moved_to.get(i)) {
        Some(&to) => to,
        None => Some(n),
    };
    cells
        .iter()
        .filter_map(|(pos, edit)| {
            let mut edit = edit.clone();
            edit.remap = edit
                .remap
                .iter()
                .filter_map(|(&from, &into)| Some((to(from)?, to(into)?)))
                .collect();
            edit.transparent = edit.transparent.iter().filter_map(|&n| to(n)).collect();
            (edit != crate::cell_edits::CellEdit::default()).then_some((*pos, edit))
        })
        .collect()
}

/// `slot` in normal form: no `color` that is its source slot's.
fn normal(source: &Palette, mut slot: Slot) -> Slot {
    if let (Some(from), Some((r, g, b))) = (slot.from, slot.color) {
        let c = source.lookup(from);
        if (c.r, c.g, c.b) == (r, g, b) {
            slot.color = None;
        }
    }
    slot
}

/// The project's palette files as the tab edits them: a document on
/// `palette.png` (read, never written), the palette edits file and the
/// cell edits file, saved at every finished change (the cell edits file
/// only when slots moved) and reopened when something else writes any of
/// them.
pub(crate) struct PaletteEditor {
    /// `None` with no project open.
    files: Option<Files>,
    doc: PaletteDoc,
    /// Whether a save changed the palette since [`PaletteEditor::take_changed`].
    changed: bool,
}

/// Where the project's palette files are, and how they looked when last
/// read or written.
struct Files {
    root: PathBuf,
    palette_edits: PathBuf,
    /// The cell edits file, rewritten when slots move.
    cells: PathBuf,
    /// The cell edits text as last read or written.
    cells_text: String,
    seen: [Fingerprint; 3],
}

impl Files {
    fn new(root: &Path) -> Self {
        let palette_edits = root.join(crate::palette_edits::FILE);
        let cells = root.join(crate::cell_edits::FILE);
        Files {
            seen: fingerprints(root, &palette_edits, &cells),
            root: root.to_path_buf(),
            palette_edits,
            cells,
            cells_text: String::new(),
        }
    }

    fn fingerprints(&self) -> [Fingerprint; 3] {
        fingerprints(&self.root, &self.palette_edits, &self.cells)
    }
}

/// How the three files look now: the palette edits file, `palette.png`
/// and the cell edits file.
fn fingerprints(root: &Path, palette_edits: &Path, cells: &Path) -> [Fingerprint; 3] {
    [palette_edits, &root.join("palette.png"), cells].map(Fingerprint::of)
}

/// Writes `text` to `path`, making its folder; the toast if it fails.
fn write_file(path: &Path, file: &str, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(path, text).map_err(|e| format!("couldn't save {file}: {e}"))
}

impl PaletteEditor {
    /// Opens the palette files of the project in `project`, if any; the
    /// warnings about them.
    pub(crate) fn open(project: Option<&Path>) -> (Self, Vec<String>) {
        let mut editor = PaletteEditor {
            files: project.map(Files::new),
            doc: PaletteDoc::open(Palette::pico8(), None, None).0,
            changed: false,
        };
        let warnings = editor.reopen();
        (editor, warnings)
    }

    /// Reads the three files into a fresh document; the warnings about
    /// them.
    fn reopen(&mut self) -> Vec<String> {
        let Some(files) = &mut self.files else {
            return Vec::new();
        };
        files.seen = files.fingerprints();
        let vfs = crate::vfs::FsBacked::from_project_dir(files.root.clone());
        let (source, source_warnings) = crate::assets::read_source_palette(&vfs);
        let text = std::fs::read_to_string(&files.palette_edits).ok();
        let cells = std::fs::read_to_string(&files.cells).ok();
        let (doc, mut warnings) = PaletteDoc::open(source, text.as_deref(), cells.as_deref());
        files.cells_text = doc.cells_text();
        warnings.splice(0..0, source_warnings);
        self.doc = doc;
        warnings
    }

    pub(crate) fn doc(&self) -> &PaletteDoc {
        &self.doc
    }

    /// Slot `slot` is the selected one: see [`PaletteDoc::select`].
    pub(crate) fn select(&mut self, slot: i32) {
        self.doc.select(slot);
    }

    /// Runs `command` on the document and saves the file when it finished
    /// a change: whether it did. The error is the toast: a refusal, or a
    /// failed write.
    pub(crate) fn run(&mut self, command: Command) -> Result<bool, String> {
        let changed = self.doc.run(command)?;
        self.save(changed)
    }

    /// Imports the palette file `bytes` of extension `ext` and saves, as
    /// [`PaletteEditor::run`] does: see [`PaletteDoc::import`].
    pub(crate) fn import(&mut self, bytes: &[u8], ext: &str) -> Result<bool, String> {
        let changed = self.doc.import(bytes, ext)?;
        self.save(changed)
    }

    /// Saves the files when the document `changed`: whether it did.
    fn save(&mut self, changed: bool) -> Result<bool, String> {
        if !changed {
            return Ok(false);
        }
        self.changed = true;
        let Some(files) = &mut self.files else {
            return Ok(true);
        };
        // The cell edits file only when slots moved and renumbered it.
        let cells_text = self.doc.cells_text();
        let cells = if cells_text == files.cells_text {
            Ok(())
        } else {
            files.cells_text.clone_from(&cells_text);
            write_file(&files.cells, crate::cell_edits::FILE, &cells_text)
        };
        let palette = write_file(
            &files.palette_edits,
            crate::palette_edits::FILE,
            &self.doc.text(),
        );
        files.seen = files.fingerprints();
        palette.and(cells).map(|()| true)
    }

    /// Whether the last finished change or undo moved slots: see
    /// [`PaletteDoc::take_renumbered`].
    pub(crate) fn take_renumbered(&mut self) -> bool {
        self.doc.take_renumbered()
    }

    /// Whether a save changed the palette since the last call, so the
    /// tools window shows it at once, even within one mtime tick.
    pub(crate) fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// **Live reload**: when something else wrote (or removed) any of the
    /// files since the tab last read or wrote them, the tab reopens them,
    /// dropping the undo history, and returns the warnings. A change
    /// during a drag waits for it to end, and the drag's save then
    /// overwrites it.
    pub(crate) fn poll(&mut self) -> Option<Vec<String>> {
        let files = self.files.as_ref()?;
        if self.doc.gesture.is_some() || files.fingerprints() == files.seen {
            return None;
        }
        Some(self.reopen())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::tests::art;

    const RED: i32 = 9;
    const Y: (u8, u8, u8) = (0x11, 0x22, 0x33);
    const Z: (u8, u8, u8) = (0xaa, 0xbb, 0xcc);

    fn color((r, g, b): (u8, u8, u8)) -> Color {
        Color::new(r, g, b, 255)
    }

    fn doc() -> PaletteDoc {
        PaletteDoc::open(Palette::pico8(), None, None).0
    }

    fn run(doc: &mut PaletteDoc, commands: &[Command]) {
        for &c in commands {
            doc.run(c).expect("the command runs");
        }
    }

    /// Source art in Pico-8's colors (see [`art`]) in 2-pixel cells.
    const ROWS: [&str; 2] = ["rgkb", "bk.x"];

    /// What the game draws from the palette edits text `text` and the cell
    /// edits text `cells`.
    fn composed(text: Option<&str>, cells: Option<&str>) -> crate::art::tests::Out {
        crate::art::tests::composed(&ROWS, text, cells)
    }

    /// The art the game draws from the document's saved text.
    fn game_art(doc: &PaletteDoc) -> Vec<Color> {
        let out = composed(Some(&doc.text()), None);
        assert!(
            out.palette_warnings.is_empty(),
            "{:?}",
            out.palette_warnings
        );
        out.pixels
    }

    #[test]
    fn a_new_document_is_the_source_palette_and_draws_the_art_as_painted() {
        let doc = doc();
        assert_eq!(game_art(&doc), art(&ROWS).0);
        assert_eq!(
            composed(Some(&doc.text()), None).palette.colors(),
            Palette::pico8().colors()
        );
    }

    #[test]
    fn a_recolor_reaches_every_pixel_of_the_slot() {
        let mut doc = doc();
        run(&mut doc, &[Command::Recolor { slot: RED, to: Y }]);
        assert_eq!(game_art(&doc), art(&["Ygkb", "bk.x"]).0);
    }

    #[test]
    fn undo_takes_back_one_command() {
        let mut doc = doc();
        run(
            &mut doc,
            &[
                Command::Recolor { slot: RED, to: Y },
                Command::Recolor { slot: RED, to: Z },
            ],
        );
        assert_eq!(doc.run(Command::Undo), Ok(true));
        assert_eq!(game_art(&doc), art(&["Ygkb", "bk.x"]).0);
        assert_eq!(doc.run(Command::Undo), Ok(true));
        assert_eq!(game_art(&doc), art(&ROWS).0);
        assert_eq!(doc.run(Command::Undo), Ok(false));
    }

    #[test]
    fn a_command_that_changes_nothing_is_no_undo_step() {
        let mut doc = doc();
        // Slot 9 is already red.
        assert_eq!(
            doc.run(Command::Recolor {
                slot: RED,
                to: (255, 0, 77)
            }),
            Ok(false)
        );
        assert_eq!(doc.run(Command::ResetColor(RED)), Ok(false));
        assert!(!doc.can_undo());
    }

    #[test]
    fn reset_to_source_color_takes_the_slot_back_to_its_source_color() {
        let mut doc = doc();
        run(
            &mut doc,
            &[
                Command::Recolor { slot: RED, to: Y },
                Command::Recolor { slot: 12, to: Z },
                Command::ResetColor(RED),
            ],
        );
        assert_eq!(game_art(&doc), art(&["rZkb", "bk.x"]).0);
        assert!(!doc.text().contains("from = 9,"), "{}", doc.text());
    }

    #[test]
    fn resetting_a_channel_takes_only_it_back_to_the_source_color() {
        let mut doc = doc();
        run(
            &mut doc,
            &[
                Command::Recolor { slot: RED, to: Y },
                Command::ResetChannel {
                    slot: RED,
                    channel: Channel::G,
                },
            ],
        );
        // Red is ff004d: only the green channel, 00, comes back.
        assert_eq!(doc.color(RED), Some((0x11, 0x00, 0x33)));
        doc.run(Command::Undo).unwrap();
        assert_eq!(doc.color(RED), Some(Y));
    }

    #[test]
    fn an_added_slot_has_no_channel_to_reset() {
        let mut doc = doc();
        run(&mut doc, &[Command::Add]);
        let refusal = doc
            .run(Command::ResetChannel {
                slot: 17,
                channel: Channel::R,
            })
            .unwrap_err();
        assert!(refusal.contains("no source color"), "{refusal}");
    }

    #[test]
    fn a_typed_hex_color_reads_with_or_without_a_hash() {
        assert_eq!(typed_hex("aaBBcc"), Ok(Z));
        assert_eq!(typed_hex(" #112233 "), Ok(Y));
        for bad in ["12345", "1234567", "gg0000", "", "#"] {
            let refusal = typed_hex(bad).unwrap_err();
            assert!(refusal.contains("rrggbb"), "{bad}: {refusal}");
        }
    }

    #[test]
    fn a_typed_channel_value_sets_only_that_channel() {
        let mut doc = doc();
        let set = |channel, to| Command::SetChannel {
            slot: RED,
            channel,
            to,
        };
        run(&mut doc, &[Command::Recolor { slot: RED, to: Y }]);
        assert_eq!(doc.run(set(Channel::G, 255.0)), Ok(true));
        assert_eq!(doc.color(RED), Some((0x11, 0xff, 0x33)));
        run(&mut doc, &[Command::Undo, Command::Undo]);
        // Red is ff004d; its hue turned to green's.
        run(&mut doc, &[set(Channel::H, 120.0)]);
        assert_eq!(doc.color(RED), Some((0, 255, 0)));
    }

    /// Red with its saturation turned down to grey, in one drag.
    fn greyed() -> PaletteDoc {
        let mut doc = doc();
        run(
            &mut doc,
            &[Command::Begin, turn(Channel::S, -1.0), Command::End],
        );
        assert_eq!(doc.color(RED), Some((255, 255, 255)));
        doc
    }

    /// The hue slot `slot` shows, in whole degrees.
    fn hue(doc: &PaletteDoc, slot: i32) -> String {
        Channel::H.shown(doc.dials(slot).unwrap().get(Channel::H))
    }

    #[test]
    fn a_hue_lost_to_grey_comes_back_in_a_later_drag() {
        for (channel, travel) in [
            (Channel::S, -1.0),
            (Channel::V, -1.0),
            (Channel::Lightness, -1.0),
            (Channel::Lightness, 1.0),
        ] {
            let mut doc = doc();
            let drag = |travel| [Command::Begin, turn(channel, travel), Command::End];
            run(&mut doc, &drag(travel));
            let (r, g, b) = doc.color(RED).unwrap();
            assert!(r == g && g == b, "{channel:?} {travel}");
            assert_eq!(hue(&doc, RED), "342");
            run(&mut doc, &drag(-travel / 2.0));
            let hue = Dials::of(doc.color(RED).unwrap()).get(Channel::H);
            // Lightness keeps OKLab's hue, which drifts a little from HSV's.
            assert!((325.0..360.0).contains(&hue), "{channel:?} {travel}: {hue}");
        }
    }

    #[test]
    fn a_color_set_another_way_or_another_selection_forgets_the_hue() {
        for command in [
            Command::Recolor {
                slot: RED,
                to: (255, 255, 255),
            },
            turn(Channel::R, -0.0),
            Command::Add,
            Command::Insert { after: 1 },
            Command::Delete(1),
            Command::Move { slot: 1, to: 2 },
        ] {
            let mut doc = greyed();
            run(&mut doc, &[command]);
            assert!(doc.dials.is_none_or(|(_, d)| d.get(Channel::H) == 0.0));
        }

        let mut doc = greyed();
        doc.select(RED);
        assert_eq!(hue(&doc, RED), "342");
        doc.select(1);
        doc.select(RED);
        assert_eq!(hue(&doc, RED), "0");
    }

    #[test]
    fn undo_a_reset_and_an_import_forget_the_hue() {
        // Two greys, so the color undo goes back to has no hue of its own.
        let mut doc = greyed();
        run(&mut doc, &[turn(Channel::V, -0.5), Command::Undo]);
        assert_eq!(doc.color(RED), Some((255, 255, 255)));
        assert_eq!(hue(&doc, RED), "0");

        let mut doc = greyed();
        run(&mut doc, &[Command::ResetColor(RED)]);
        assert!(doc.dials.is_none());

        let mut doc = greyed();
        let file = pico8_hex(&[(RED, (255, 255, 255))]).join("\n");
        assert_eq!(doc.import(file.as_bytes(), "hex"), Ok(false));
        assert_eq!(hue(&doc, RED), "0");
    }

    #[test]
    fn a_ramp_keeps_the_remembered_hue_of_its_ends_only() {
        for (from, to, kept) in [
            (RED, 3, "342"),
            (3, RED, "342"),
            // Between the ends, the ramp sets its color.
            (8, 10, "0"),
        ] {
            let mut doc = greyed();
            run(&mut doc, &[Command::Ramp { from, to }]);
            let remembered = doc.dials.map_or(0.0, |(_, d)| d.get(Channel::H));
            assert_eq!(Channel::H.shown(remembered), kept, "{from} {to}");
        }
    }

    #[test]
    fn a_moved_slot_takes_its_remembered_hue_along() {
        let mut doc = greyed();
        run(&mut doc, &[Command::Move { slot: RED, to: 3 }]);
        assert_eq!(hue(&doc, 3), "342");
        assert_eq!(hue(&doc, RED), hue(&self::doc(), RED - 1));
    }

    #[test]
    fn a_drag_of_any_encoder_back_to_its_start_is_no_undo_step() {
        for slot in 1..=16 {
            for channel in Channel::HSV.into_iter().chain([Channel::Lightness]) {
                for travel in [0.13, -0.13] {
                    let mut doc = doc();
                    let n = channel.scale().to_n(doc.dials(slot).unwrap().get(channel));
                    if !(0.0..=1.0).contains(&(n + travel)) {
                        continue;
                    }
                    let turn = |travel| Command::Turn {
                        slot,
                        channel,
                        travel,
                        fine: false,
                        snap: false,
                    };
                    run(&mut doc, &[Command::Begin, turn(travel), turn(-travel)]);
                    assert_eq!(doc.run(Command::End), Ok(false), "{slot} {channel:?}");
                    assert!(!doc.can_undo());
                }
            }
        }
    }

    #[test]
    fn snapped_hsv_and_lightness_turns_land_on_their_steps() {
        for (channel, travel, value) in [
            // Red is hue 341.9, saturation and value 100, lightness 63.2.
            (Channel::H, -0.01, 345.0),
            (Channel::S, -0.09, 90.0),
            (Channel::V, -0.09, 90.0),
            (Channel::Lightness, 0.01, 65.0),
        ] {
            let mut doc = doc();
            let snapped = Command::Turn {
                slot: RED,
                channel,
                travel,
                fine: false,
                snap: true,
            };
            run(&mut doc, &[snapped]);
            assert_eq!(doc.dials(RED).unwrap().get(channel), value, "{channel:?}");
        }
    }

    #[test]
    fn resetting_hsv_or_lightness_takes_only_it_back_to_the_source_color() {
        let reset = |channel| Command::ResetChannel { slot: RED, channel };
        let mut doc = doc();
        run(
            &mut doc,
            &[
                turn(Channel::H, -0.5),
                turn(Channel::V, -0.5),
                reset(Channel::H),
            ],
        );
        assert_eq!(hue(&doc, RED), "342");
        assert_eq!(doc.dials(RED).unwrap().get(Channel::V), 50.0);
        run(&mut doc, &[reset(Channel::V)]);
        assert_eq!(doc.color(RED), Some((255, 0, 77)));

        run(
            &mut doc,
            &[turn(Channel::Lightness, 0.2), reset(Channel::Lightness)],
        );
        assert_eq!(doc.color(RED), Some((255, 0, 77)));

        run(&mut doc, &[Command::Add]);
        for channel in Channel::HSV.into_iter().chain([Channel::Lightness]) {
            let refusal = doc
                .run(Command::ResetChannel { slot: 17, channel })
                .unwrap_err();
            assert!(refusal.contains("no source color"), "{refusal}");
        }
    }

    #[test]
    fn the_file_holds_only_the_color_an_encoder_set() {
        let doc = greyed();
        assert!(
            doc.text().contains("{ from = 9, color = \"ffffff\" },"),
            "{}",
            doc.text()
        );
    }

    #[test]
    fn the_selection_follows_an_inserted_added_or_moved_slot() {
        let mut doc = doc();
        let ran = |doc: &mut PaletteDoc, command, selected| {
            doc.run(command).unwrap();
            doc.selected_after(command, selected)
        };
        assert_eq!(ran(&mut doc, Command::Insert { after: 3 }, 3), 4);
        assert_eq!(ran(&mut doc, Command::Add, 1), 18);
        assert_eq!(ran(&mut doc, Command::Move { slot: 5, to: 2 }, 5), 2);
        // Moving another slot leaves the selection where it was.
        assert_eq!(ran(&mut doc, Command::Move { slot: 1, to: 3 }, 7), 7);
        // Past the end of the palette, the selection stays on it.
        assert_eq!(ran(&mut doc, Command::Move { slot: 2, to: 99 }, 2), 18);
        assert_eq!(ran(&mut doc, Command::Delete(18), 18), 17);
    }

    #[test]
    fn c_copies_a_color_name_while_the_palette_is_pico8_s_and_a_number_otherwise() {
        let mut doc = doc();
        assert_eq!(doc.snippet(RED), "gfx.COLOR_RED");
        assert_eq!(doc.snippet(16), "gfx.COLOR_PEACH");
        run(&mut doc, &[Command::Recolor { slot: 2, to: Y }]);
        assert_eq!(doc.snippet(RED), "9");
        run(&mut doc, &[Command::Undo, Command::Add]);
        assert_eq!(doc.snippet(17), "17");
    }

    #[test]
    fn a_recolor_to_the_source_color_keeps_no_color_in_the_file() {
        let mut doc = doc();
        run(
            &mut doc,
            &[
                Command::Recolor { slot: RED, to: Y },
                Command::Recolor {
                    slot: RED,
                    to: (255, 0, 77),
                },
            ],
        );
        assert!(doc.text().contains("  { from = 9 },\n"), "{}", doc.text());
    }

    #[test]
    fn the_file_text_lists_every_slot_in_order() {
        let source =
            Palette::from_colors(vec![Color::new(0, 0, 0, 255), Color::new(255, 0, 77, 255)]);
        let (mut doc, _) = PaletteDoc::open(source, None, None);
        run(&mut doc, &[Command::Recolor { slot: 2, to: Y }]);
        assert_eq!(
            doc.text(),
            "\
-- Palette edits written by the nekomata palette editor (ADR 0035).
-- Hand edits that aren't plain data are lost when the tools save.
return {
  { from = 1 },
  { from = 2, color = \"112233\" },
}
"
        );
    }

    #[test]
    fn a_saved_document_opens_as_it_was() {
        let mut doc = doc();
        run(&mut doc, &[Command::Recolor { slot: RED, to: Y }]);
        let (reopened, warnings) = PaletteDoc::open(Palette::pico8(), Some(&doc.text()), None);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(reopened.text(), doc.text());
        assert_eq!(reopened.read_only(), None);
        assert_eq!(game_art(&reopened), game_art(&doc));
    }

    #[test]
    fn a_hand_written_file_opens_in_normal_form() {
        // Slot 9's color is its source color, written in capitals.
        let text = r#"return { [2] = { color = "AABBCC" }, [1] = { from = 9, color = "FF004D" } }"#;
        let (doc, warnings) = PaletteDoc::open(Palette::pico8(), Some(text), None);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(
            doc.text()
                .ends_with("return {\n  { from = 9 },\n  { color = \"aabbcc\" },\n}\n"),
            "{}",
            doc.text()
        );
        assert_eq!(
            composed(Some(&doc.text()), None).pixels,
            composed(Some(text), None).pixels
        );
    }

    #[test]
    fn a_file_that_is_not_plain_data_opens_read_only_with_its_palette() {
        let text = r#"local c = "112233" return { { from = 1 }, { from = 9, color = c } }"#;
        let (mut doc, _) = PaletteDoc::open(Palette::pico8(), Some(text), None);
        assert!(doc.read_only().is_some());
        // The tab shows the palette the game draws with.
        assert_eq!(doc.palette().lookup(2), color(Y));
        let refusal = doc.run(Command::Recolor { slot: 1, to: Z }).unwrap_err();
        assert!(refusal.starts_with("read-only"), "{refusal}");
        assert!(doc.run(Command::Undo).is_err());
    }

    #[test]
    fn a_file_with_an_entry_the_reader_skips_opens_read_only() {
        // Saving would drop the skipped entry, so the editor never does.
        let text = r#"return { { from = 1 }, { from = 9, hue = 3 } }"#;
        let (mut doc, warnings) = PaletteDoc::open(Palette::pico8(), Some(text), None);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            doc.read_only().is_some_and(|r| r.contains("hue")),
            "{:?}",
            doc.read_only()
        );
        assert!(doc.run(Command::ResetColor(1)).is_err());
    }

    #[test]
    fn a_file_that_does_not_read_opens_read_only_on_the_source_palette() {
        let (doc, warnings) = PaletteDoc::open(Palette::pico8(), Some("return 3"), None);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(doc.read_only().is_some());
        assert_eq!(doc.palette().colors(), Palette::pico8().colors());
    }

    fn turn(channel: Channel, travel: f32) -> Command {
        Command::Turn {
            slot: RED,
            channel,
            travel,
            fine: false,
            snap: false,
        }
    }

    #[test]
    fn an_encoder_drag_is_one_undo_step_saved_when_it_ends() {
        let mut doc = doc();
        assert_eq!(doc.run(Command::Begin), Ok(false));
        // Red is ff004d: green up from 00 to the top of its sweep.
        for _ in 0..4 {
            assert_eq!(doc.run(turn(Channel::G, 0.5)), Ok(false));
        }
        assert_eq!(doc.run(Command::End), Ok(true));
        assert_eq!(doc.palette().lookup(RED), Color::new(255, 255, 77, 255));
        assert_eq!(doc.run(Command::Undo), Ok(true));
        assert_eq!(doc.palette().lookup(RED), Color::new(255, 0, 77, 255));
        assert!(!doc.can_undo());
    }

    #[test]
    fn a_turn_outside_a_drag_is_a_gesture_of_its_own() {
        let mut doc = doc();
        // Halfway down blue's sweep, from 4d (77) to 0.
        assert_eq!(doc.run(turn(Channel::B, -1.0)), Ok(true));
        assert_eq!(doc.palette().lookup(RED), Color::new(255, 0, 0, 255));
        assert!(doc.can_undo());
    }

    #[test]
    fn a_drag_that_ends_where_it_began_is_no_undo_step() {
        let mut doc = doc();
        run(
            &mut doc,
            &[
                Command::Begin,
                turn(Channel::R, -0.5),
                turn(Channel::R, 0.5),
            ],
        );
        assert_eq!(doc.run(Command::End), Ok(false));
        assert!(!doc.can_undo());
    }

    #[test]
    fn a_snapped_turn_lands_on_a_doubled_hex_digit() {
        let mut doc = doc();
        let snapped = Command::Turn {
            slot: RED,
            channel: Channel::B,
            travel: 0.01,
            fine: false,
            snap: true,
        };
        run(&mut doc, &[snapped]);
        // 4d (77) turned a little snaps to the nearest doubled digit, 55.
        assert_eq!(doc.palette().lookup(RED).b, 0x55);
    }

    #[test]
    fn each_slot_keeps_its_source_color_beside_its_current_one() {
        let mut doc = doc();
        run(&mut doc, &[Command::Recolor { slot: RED, to: Y }]);
        assert_eq!(doc.color(RED), Some(Y));
        assert_eq!(doc.source_color(RED), Some((255, 0, 77)));
    }

    #[test]
    fn two_slots_of_one_current_color_are_both_duplicates() {
        let mut doc = doc();
        assert!(doc.duplicates().iter().all(|d| !d));
        // Slot 12 (green) becomes red.
        run(
            &mut doc,
            &[Command::Recolor {
                slot: 12,
                to: (255, 0, 77),
            }],
        );
        let duplicates: Vec<i32> = (1..=16)
            .filter(|&s| doc.duplicates()[s as usize - 1])
            .collect();
        assert_eq!(duplicates, [RED, 12]);
    }

    #[test]
    fn the_palette_is_pico8s_until_a_slot_changes() {
        let mut doc = doc();
        assert!(doc.is_pico8());
        run(&mut doc, &[Command::Recolor { slot: RED, to: Y }]);
        assert!(!doc.is_pico8());
        let other = Palette::from_colors(vec![Color::new(1, 2, 3, 255)]);
        assert!(!PaletteDoc::open(other, None, None).0.is_pico8());
    }

    #[test]
    fn a_ramp_recolors_only_the_slots_between_its_ends() {
        let mut doc = doc();
        let ends = [(3, (0x7e, 0x25, 0x53)), (7, (0xff, 0xec, 0x27))];
        for (slot, to) in ends {
            run(&mut doc, &[Command::Recolor { slot, to }]);
        }
        let before = doc.palette();
        assert_eq!(doc.run(Command::Ramp { from: 3, to: 7 }), Ok(true));
        // Worked out apart from this code, from OKLab's published matrices.
        let between = [(0x9f, 0x59, 0x59), (0xc0, 0x89, 0x57), (0xe0, 0xba, 0x4c)];
        for (slot, want) in (4..=6).zip(between) {
            let (r, g, b) = doc.color(slot).unwrap();
            let off = r
                .abs_diff(want.0)
                .max(g.abs_diff(want.1))
                .max(b.abs_diff(want.2));
            assert!(off <= 1, "slot {slot}: {:x?}", doc.color(slot));
        }
        for slot in (1..=3).chain(7..=16) {
            assert_eq!(doc.palette().lookup(slot), before.lookup(slot), "{slot}");
        }
    }

    #[test]
    fn a_ramp_is_the_same_from_either_end() {
        let [mut up, mut down] = [doc(), doc()];
        run(&mut up, &[Command::Ramp { from: 2, to: 11 }]);
        run(&mut down, &[Command::Ramp { from: 11, to: 2 }]);
        assert_eq!(up.palette().colors(), down.palette().colors());
        assert_ne!(up.palette().colors(), doc().palette().colors());
    }

    #[test]
    fn a_ramp_from_black_to_white_is_greys_of_even_lightness() {
        let mut doc = doc();
        let white = (255, 255, 255);
        run(
            &mut doc,
            &[
                Command::Recolor { slot: 5, to: white },
                Command::Ramp { from: 1, to: 5 },
            ],
        );
        for (slot, lightness) in [(2, 25.0), (3, 50.0), (4, 75.0)] {
            let (r, g, b) = doc.color(slot).unwrap();
            assert!(r == g && g == b, "slot {slot}: {r} {g} {b}");
            let shown = doc.dials(slot).unwrap().get(Channel::Lightness);
            assert!((shown - lightness).abs() < 0.5, "slot {slot}: {shown}");
        }
    }

    #[test]
    fn a_ramp_recolors_an_added_slot() {
        let mut doc = doc();
        run(&mut doc, &[Command::Insert { after: 1 }]);
        let inserted = doc.color(2);
        assert_eq!(doc.run(Command::Ramp { from: 1, to: 3 }), Ok(true));
        assert_ne!(doc.color(2), inserted);
        assert_eq!(doc.source_color(2), None);
        assert_eq!(doc.palette().len(), 17);
    }

    #[test]
    fn one_undo_takes_back_a_whole_ramp() {
        let mut doc = doc();
        run(&mut doc, &[Command::Ramp { from: 1, to: 16 }]);
        assert_eq!(doc.run(Command::Undo), Ok(true));
        assert_eq!(doc.palette().colors(), Palette::pico8().colors());
        assert!(!doc.can_undo());
    }

    #[test]
    fn a_ramp_that_changes_no_color_is_no_undo_step() {
        let mut doc = doc();
        run(&mut doc, &[Command::Ramp { from: 1, to: 5 }]);
        assert_eq!(doc.run(Command::Ramp { from: 1, to: 5 }), Ok(false));
        assert_eq!(doc.run(Command::Undo), Ok(true));
        assert!(!doc.can_undo());
    }

    #[test]
    fn a_ramp_needs_a_slot_between_two_slots_on_the_palette() {
        let mut doc = doc();
        for (from, to, reason) in [
            (3, 4, "no slot between"),
            (4, 3, "no slot between"),
            (3, 3, "no slot between"),
            (3, 17, "no slot 17"),
            (0, 3, "no slot 0"),
        ] {
            let refusal = doc.run(Command::Ramp { from, to }).unwrap_err();
            assert!(refusal.contains(reason), "{from} {to}: {refusal}");
        }
        assert!(!doc.can_undo());
    }

    #[test]
    fn a_ramp_is_refused_while_the_palette_edits_file_is_read_only() {
        let text = "local c = 1 return { { from = c }, { from = 2 }, { from = 3 } }";
        let (mut doc, _) = PaletteDoc::open(Palette::pico8(), Some(text), None);
        let ramp = doc.run(Command::Ramp { from: 1, to: 3 }).unwrap_err();
        assert!(ramp.starts_with("read-only"), "{ramp}");
        assert_eq!(doc.run(Command::Recolor { slot: 1, to: Y }), Err(ramp));
    }

    /// The art the game draws from both of the document's saved texts.
    fn game_art_with_cells(doc: &PaletteDoc) -> Vec<Color> {
        composed(Some(&doc.text()), Some(&doc.cells_text())).pixels
    }

    #[test]
    fn an_added_slot_goes_at_the_end_with_no_source_pixels() {
        let mut doc = doc();
        assert_eq!(doc.run(Command::Add), Ok(true));
        assert_eq!(doc.palette().len(), 17);
        assert_eq!(doc.source_color(17), None);
        // It starts as the color of the slot before it.
        assert_eq!(doc.color(17), doc.color(16));
        assert_eq!(game_art(&doc), art(&ROWS).0);
        assert_eq!(doc.run(Command::Undo), Ok(true));
        assert_eq!(doc.palette().len(), 16);
    }

    #[test]
    fn an_inserted_slot_goes_after_the_selected_one() {
        let mut doc = doc();
        let orange = doc.color(10);
        assert_eq!(doc.run(Command::Insert { after: RED }), Ok(true));
        assert_eq!(doc.palette().len(), 17);
        assert_eq!(doc.source_color(10), None);
        assert_eq!(doc.color(10), doc.color(RED));
        assert_eq!(doc.color(11), orange);
        // The art keeps its colors.
        assert_eq!(game_art_with_cells(&doc), art(&ROWS).0);
        assert!(doc.take_renumbered());
    }

    /// A document on a palette of `n` slots, every one its own gray.
    fn doc_of(n: usize) -> PaletteDoc {
        let colors = (0..n)
            .map(|i| Color::new(i as u8, i as u8, 7, 255))
            .collect();
        PaletteDoc::open(Palette::from_colors(colors), None, None).0
    }

    #[test]
    fn adding_or_inserting_is_refused_at_256_slots() {
        let mut doc = doc_of(256);
        for command in [Command::Add, Command::Insert { after: 1 }] {
            let refusal = doc.run(command).unwrap_err();
            assert!(refusal.contains("256"), "{refusal}");
        }
        assert_eq!(doc.palette().len(), 256);
        assert!(!doc.can_undo());
        let mut doc = doc_of(255);
        assert_eq!(doc.run(Command::Add), Ok(true));
    }

    #[test]
    fn a_deleted_slots_pixels_draw_as_painted_off_the_palette() {
        let mut doc = doc();
        assert_eq!(doc.run(Command::Delete(RED)), Ok(true));
        assert_eq!(doc.palette().len(), 15);
        assert_eq!(doc.color(RED), Some((255, 163, 0)));
        let out = composed(Some(&doc.text()), Some(&doc.cells_text()));
        assert_eq!(out.pixels, art(&ROWS).0);
        assert!(
            out.warnings.iter().any(|w| w.contains("2 off-palette")),
            "{:?}",
            out.warnings
        );
        assert!(doc.take_renumbered());
        assert_eq!(doc.run(Command::Undo), Ok(true));
        assert_eq!(doc.palette().len(), 16);
        assert_eq!(doc.color(RED), Some((255, 0, 77)));
        assert!(doc.take_renumbered());
    }

    #[test]
    fn the_last_slot_left_is_never_deleted() {
        let mut doc = doc_of(1);
        assert!(doc.run(Command::Delete(1)).is_err());
        assert_eq!(doc.palette().len(), 1);
    }

    #[test]
    fn a_moved_slot_keeps_the_art_looking_the_same() {
        let mut doc = doc();
        assert_eq!(doc.run(Command::Move { slot: RED, to: 1 }), Ok(true));
        assert_eq!(doc.color(1), Some((255, 0, 77)));
        assert_eq!(doc.color(2), Some((0, 0, 0)));
        assert_eq!(doc.color(10), Some((255, 163, 0)));
        assert_eq!(game_art_with_cells(&doc), art(&ROWS).0);
        assert!(doc.take_renumbered());
        assert!(!doc.take_renumbered());
        assert_eq!(doc.run(Command::Undo), Ok(true));
        assert_eq!(doc.color(1), Some((0, 0, 0)));
    }

    #[test]
    fn a_move_onto_its_own_place_is_no_undo_step() {
        let mut doc = doc();
        assert_eq!(doc.run(Command::Move { slot: RED, to: RED }), Ok(false));
        assert!(!doc.can_undo());
        assert!(!doc.take_renumbered());
    }

    #[test]
    fn a_move_past_the_end_goes_last() {
        let mut doc = doc();
        run(&mut doc, &[Command::Move { slot: 1, to: 99 }]);
        assert_eq!(doc.color(16), Some((0, 0, 0)));
        assert_eq!(doc.palette().len(), 16);
    }

    #[test]
    fn a_recolor_moves_no_slot_numbers() {
        let mut doc = doc();
        run(&mut doc, &[Command::Recolor { slot: RED, to: Y }]);
        assert!(!doc.take_renumbered());
    }

    /// Cell `0,0` (`rg`/`bk`) draws red as green and blue transparent.
    const CELLS: &str = r#"return { ["0,0"] = { remap = { [9] = 12 }, transparent = { 13 } } }"#;

    fn doc_with_cells(cells: &str) -> PaletteDoc {
        let (doc, warnings) = PaletteDoc::open(Palette::pico8(), None, Some(cells));
        assert!(warnings.is_empty(), "{warnings:?}");
        doc
    }

    #[test]
    fn a_move_renumbers_the_cell_edits_and_the_art_looks_the_same() {
        let mut doc = doc_with_cells(CELLS);
        let before = composed(None, Some(CELLS)).pixels;
        assert_eq!(before, art(&["ggkb", ".k.x"]).0);
        // Black goes last: every other slot's number drops by one.
        run(&mut doc, &[Command::Move { slot: 1, to: 16 }]);
        assert!(
            doc.cells_text()
                .contains(r#"["0,0"] = { remap = { [8] = 11 }, transparent = { 12 } }"#),
            "{}",
            doc.cells_text()
        );
        assert_eq!(game_art_with_cells(&doc), before);
    }

    #[test]
    fn a_delete_drops_the_cell_edit_entries_naming_its_slot() {
        let cells = r#"return { ["0,0"] = { remap = { [9] = 12, [1] = 13 } }, ["1,0"] = { transparent = { 12 } } }"#;
        let mut doc = doc_with_cells(cells);
        run(&mut doc, &[Command::Delete(12)]);
        assert!(
            doc.cells_text()
                .ends_with("return {\n  [\"0,0\"] = { remap = { [1] = 12 } },\n}\n"),
            "{}",
            doc.cells_text()
        );
        // Red no longer draws green; black draws blue, now slot 12.
        assert_eq!(game_art_with_cells(&doc), art(&["rgkb", "bb.x"]).0);
    }

    #[test]
    fn a_cell_edit_naming_a_slot_past_the_palette_keeps_it() {
        // The game ignores a remap to slot 40, but the file keeps it.
        let mut doc = doc_with_cells(r#"return { ["0,0"] = { remap = { [9] = 40 } } }"#);
        run(&mut doc, &[Command::Move { slot: RED, to: 1 }]);
        assert!(
            doc.cells_text().contains("remap = { [1] = 40 }"),
            "{}",
            doc.cells_text()
        );
    }

    #[test]
    fn one_undo_takes_back_both_files() {
        let mut doc = doc_with_cells(CELLS);
        let cells = doc.cells_text();
        let palette = doc.text();
        run(&mut doc, &[Command::Move { slot: 1, to: 16 }]);
        assert_ne!(doc.cells_text(), cells);
        assert_eq!(doc.run(Command::Undo), Ok(true));
        assert_eq!(doc.cells_text(), cells);
        assert_eq!(doc.text(), palette);
    }

    #[test]
    fn a_ramp_leaves_the_cell_edits_alone() {
        let mut doc = doc_with_cells(CELLS);
        let cells = doc.cells_text();
        run(&mut doc, &[Command::Ramp { from: 8, to: 14 }]);
        assert_eq!(doc.cells_text(), cells);
        assert!(!doc.take_renumbered());
    }

    #[test]
    fn a_saved_document_opens_as_it_was_with_its_cell_edits() {
        let mut doc = doc_with_cells(CELLS);
        run(&mut doc, &[Command::Move { slot: 1, to: 16 }, Command::Add]);
        let (reopened, warnings) =
            PaletteDoc::open(Palette::pico8(), Some(&doc.text()), Some(&doc.cells_text()));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(reopened.text(), doc.text());
        assert_eq!(reopened.cells_text(), doc.cells_text());
    }

    #[test]
    fn slots_never_move_while_the_cell_edits_file_is_read_only() {
        let cells = r#"local c = { [9] = 12 } return { ["0,0"] = { remap = c } }"#;
        let (mut doc, _) = PaletteDoc::open(Palette::pico8(), None, Some(cells));
        for command in [
            Command::Move { slot: 1, to: 2 },
            Command::Delete(RED),
            Command::Insert { after: 1 },
        ] {
            let refusal = doc.run(command).unwrap_err();
            assert!(refusal.contains("sprites/edits.lua"), "{refusal}");
        }
        assert!(!doc.can_undo());
        // Changes that keep every slot's number still run.
        assert_eq!(doc.run(Command::Add), Ok(true));
        assert_eq!(doc.run(Command::Recolor { slot: RED, to: Y }), Ok(true));
    }

    #[test]
    fn a_hex_color_reads_with_or_without_a_hash_in_either_case() {
        assert_eq!(parse_hex("29adff"), Some((0x29, 0xad, 0xff)));
        assert_eq!(parse_hex(" #29ADFF "), Some((0x29, 0xad, 0xff)));
        assert_eq!(parse_hex("29adf"), None);
        assert_eq!(parse_hex("29adfg"), None);
        assert_eq!(format_hex((0x29, 0xad, 0xff)), "29adff");
    }

    /// Pico-8's colors as `rrggbb`, with slot `n`'s color swapped for
    /// `to` where `(n, to)` is in `changes`.
    fn pico8_hex(changes: &[(i32, (u8, u8, u8))]) -> Vec<String> {
        (1..=16)
            .map(|slot| {
                let c = Palette::pico8().lookup(slot);
                let color = changes
                    .iter()
                    .find(|(n, _)| *n == slot)
                    .map_or((c.r, c.g, c.b), |&(_, to)| to);
                format_hex(color)
            })
            .collect()
    }

    #[test]
    fn a_hex_file_recolors_each_slot_by_position_and_adds_its_extra_colors() {
        let mut doc = doc();
        let mut lines = pico8_hex(&[(RED, Y)]);
        lines.push(format_hex(Z));
        let file = lines.join("\n") + "\n";
        assert_eq!(doc.import(file.as_bytes(), "hex"), Ok(true));
        assert_eq!(doc.palette().len(), 17);
        let text = doc.text();
        assert!(
            text.contains("  { from = 9, color = \"112233\" },\n"),
            "{text}"
        );
        assert!(text.contains("  { from = 12 },\n"), "{text}");
        assert!(text.ends_with("  { color = \"aabbcc\" },\n}\n"), "{text}");
        assert_eq!(game_art(&doc), art(&["Ygkb", "bk.x"]).0);
    }

    /// The colors `hex` as `r g b` decimal lines.
    fn decimal_lines(hex: &[String]) -> String {
        hex.iter()
            .map(|h| {
                let (r, g, b) = parse_hex(h).unwrap();
                format!("{r:>3} {g:>3} {b:>3}\n")
            })
            .collect()
    }

    #[test]
    fn a_gimp_palette_imports_its_colors_and_skips_its_header_and_names() {
        let mut doc = doc();
        let colors = decimal_lines(&pico8_hex(&[(12, Z)]));
        let colors = colors.replacen('\n', "\tblack\n", 1);
        let file = format!("GIMP Palette\nName: test\nColumns: 4\n# a comment\n{colors}");
        assert_eq!(doc.import(file.as_bytes(), "gpl"), Ok(true));
        assert_eq!(doc.palette().len(), 16);
        assert!(
            doc.text()
                .contains("  { from = 12, color = \"aabbcc\" },\n")
        );
        assert_eq!(game_art(&doc), art(&["rZkb", "bk.x"]).0);
    }

    #[test]
    fn a_jasc_palette_imports_its_colors() {
        let mut doc = doc();
        let colors = decimal_lines(&pico8_hex(&[(13, Y)]));
        let file = format!("JASC-PAL\r\n0100\r\n16\r\n{}", colors.replace('\n', "\r\n"));
        assert_eq!(doc.import(file.as_bytes(), "PAL"), Ok(true));
        assert_eq!(doc.palette().len(), 16);
        assert_eq!(game_art(&doc), art(&["rgkY", "Yk.x"]).0);
    }

    #[test]
    fn a_jasc_palette_that_lists_fewer_colors_than_it_says_is_refused() {
        let mut doc = doc();
        let file = "JASC-PAL\n0100\n3\n0 0 0\n1 2 3\n";
        let refusal = doc.import(file.as_bytes(), "pal").unwrap_err();
        assert!(refusal.contains("3 colors"), "{refusal}");
        assert!(!doc.can_undo());
    }

    #[test]
    fn a_paint_net_palette_imports_its_colors_ignoring_alpha() {
        let mut doc = doc();
        let colors: String = pico8_hex(&[(1, Z)])
            .iter()
            .map(|h| format!("FF{}\n", h.to_uppercase()))
            .collect();
        let file = format!(";paint.net Palette File\n;Colors: 16\n{colors}");
        assert_eq!(doc.import(file.as_bytes(), "txt"), Ok(true));
        assert!(doc.text().contains("  { from = 1, color = \"aabbcc\" },\n"));
        assert_eq!(game_art(&doc), art(&["rgZb", "bZ.x"]).0);
    }

    /// A PNG of `rows` of RGBA pixels.
    fn png_of(rows: &[&[[u8; 4]]]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, rows[0].len() as u32, rows.len() as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().unwrap();
        writer
            .write_image_data(rows.concat().as_flattened())
            .unwrap();
        writer.finish().unwrap();
        out
    }

    #[test]
    fn a_png_gives_its_distinct_opaque_colors_in_reading_order() {
        let mut doc = doc();
        let rgba = |h: &String| {
            let (r, g, b) = parse_hex(h).unwrap();
            [r, g, b, 255]
        };
        // Pico-8's first twelve colors, red now Y, over two rows, with
        // a repeat and two pixels that aren't opaque.
        let hex = pico8_hex(&[(RED, Y)]);
        let mut top: Vec<[u8; 4]> = hex[..6].iter().map(rgba).collect();
        top.push([9, 9, 9, 0]);
        top.push(rgba(&hex[0]));
        let mut bottom: Vec<[u8; 4]> = hex[6..12].iter().map(rgba).collect();
        bottom.push([9, 9, 9, 128]);
        bottom.push(rgba(&hex[3]));
        assert_eq!(doc.import(&png_of(&[&top, &bottom]), "png"), Ok(true));
        assert_eq!(doc.palette().len(), 12);
        // Blue (slot 13) is gone: its pixels draw as painted.
        assert_eq!(game_art(&doc), art(&["Ygkb", "bk.x"]).0);
        assert_eq!(doc.color(13), None);
    }

    #[test]
    fn a_shorter_import_deletes_the_slots_past_its_end_and_their_cell_edits() {
        let mut doc = doc_with_cells(CELLS);
        let file = pico8_hex(&[(RED, Y)])[..12].join("\n");
        assert_eq!(doc.import(file.as_bytes(), "hex"), Ok(true));
        assert!(
            doc.cells_text()
                .ends_with("return {\n  [\"0,0\"] = { remap = { [9] = 12 } },\n}\n"),
            "{}",
            doc.cells_text()
        );
        // Red draws green still; blue, deleted, is no longer transparent.
        assert_eq!(game_art_with_cells(&doc), art(&["ggkb", "bk.x"]).0);
        assert!(doc.take_renumbered());
    }

    #[test]
    fn one_undo_takes_back_a_whole_import_and_its_cell_edits() {
        let mut doc = doc_with_cells(CELLS);
        let (palette, cells) = (doc.text(), doc.cells_text());
        let file = pico8_hex(&[(RED, Y), (1, Z)])[..4].join("\n");
        assert_eq!(doc.import(file.as_bytes(), "hex"), Ok(true));
        assert_eq!(doc.run(Command::Undo), Ok(true));
        assert_eq!(doc.text(), palette);
        assert_eq!(doc.cells_text(), cells);
        assert!(!doc.can_undo());
    }

    #[test]
    fn importing_the_palette_it_already_has_is_no_undo_step() {
        let mut doc = doc();
        let file = pico8_hex(&[]).join("\n");
        assert_eq!(doc.import(file.as_bytes(), "hex"), Ok(false));
        assert!(!doc.can_undo());
    }

    #[test]
    fn a_file_that_does_not_import_is_refused_and_changes_nothing() {
        let too_many = vec!["000000"; MAX_SLOTS + 1].join("\n");
        let refusals = [
            (b"000000".as_slice(), "aco", ".aco"),
            (b"000000\nnot a color\n", "hex", "line 2"),
            (b"Name: x\n0 0 0\n", "gpl", "GIMP Palette"),
            (b"0 0 0\n", "pal", "JASC-PAL"),
            (b"FF000000\nFF00\n", "txt", "line 2"),
            (b"\x89PNG not really", "png", "PNG"),
            (b"\xff\xfe", "hex", "text"),
            (b"\n\n", "hex", "no colors"),
            (too_many.as_bytes(), "hex", "257 colors"),
        ];
        for (bytes, ext, says) in refusals {
            let mut doc = doc();
            let refusal = doc.import(bytes, ext).unwrap_err();
            assert!(refusal.contains(says), "{ext}: {refusal}");
            assert!(doc.is_pico8());
            assert!(!doc.can_undo());
        }
    }

    #[test]
    fn a_palette_of_256_colors_imports() {
        let mut doc = doc();
        let file = vec!["000000"; MAX_SLOTS].join("\n");
        assert_eq!(doc.import(file.as_bytes(), "hex"), Ok(true));
        assert_eq!(doc.palette().len(), MAX_SLOTS);
    }

    #[test]
    fn an_import_is_refused_while_the_palette_edits_file_is_read_only() {
        let (mut doc, _) = PaletteDoc::open(Palette::pico8(), Some("local t = {} return t"), None);
        let file = pico8_hex(&[(RED, Y)]).join("\n");
        let refusal = doc.import(file.as_bytes(), "hex").unwrap_err();
        assert!(refusal.starts_with("read-only"), "{refusal}");
    }

    #[test]
    fn an_import_that_would_delete_slots_is_refused_while_the_cell_edits_file_is_read_only() {
        let cells = r#"local c = { [9] = 12 } return { ["0,0"] = { remap = c } }"#;
        let (mut doc, _) = PaletteDoc::open(Palette::pico8(), None, Some(cells));
        let short = pico8_hex(&[(RED, Y)])[..12].join("\n");
        let refusal = doc.import(short.as_bytes(), "hex").unwrap_err();
        assert!(refusal.contains("sprites/edits.lua"), "{refusal}");
        assert!(doc.is_pico8());
        // One that deletes nothing still imports.
        let mut long = pico8_hex(&[(RED, Y)]);
        long.push(format_hex(Z));
        assert_eq!(doc.import(long.join("\n").as_bytes(), "hex"), Ok(true));
    }

    mod editor {
        use super::*;
        use std::fs;
        use std::time::{Duration, SystemTime};
        use tempfile::TempDir;

        fn edits_file(dir: &TempDir) -> std::path::PathBuf {
            dir.path().join(crate::palette_edits::FILE)
        }

        /// Writes `path` as something else would, a tick later than the
        /// editor last saw it.
        fn write_outside(path: &std::path::Path, bytes: &[u8]) {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
            crate::vfs::touch(path, SystemTime::now() + Duration::from_secs(5));
        }

        /// A 1-pixel-high PNG of `colors`.
        fn png(colors: &[[u8; 4]]) -> Vec<u8> {
            let mut out = Vec::new();
            let mut enc = png::Encoder::new(&mut out, colors.len() as u32, 1);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc.write_header().unwrap();
            writer.write_image_data(colors.as_flattened()).unwrap();
            writer.finish().unwrap();
            out
        }

        #[test]
        fn a_project_without_the_file_opens_on_the_source_palette_and_the_first_edit_writes_it() {
            let dir = TempDir::new().unwrap();
            let (mut editor, warnings) = PaletteEditor::open(Some(dir.path()));
            assert!(warnings.is_empty(), "{warnings:?}");
            assert!(editor.doc().is_pico8());
            assert!(!edits_file(&dir).exists());
            editor.run(Command::Recolor { slot: RED, to: Y }).unwrap();
            let text = fs::read_to_string(edits_file(&dir)).unwrap();
            assert_eq!(text, editor.doc().text());
            assert!(editor.take_changed());
            assert!(!editor.take_changed());
        }

        #[test]
        fn the_source_palette_is_the_projects_palette_png() {
            let dir = TempDir::new().unwrap();
            fs::write(
                dir.path().join("palette.png"),
                png(&[[1, 2, 3, 255], [4, 5, 6, 255]]),
            )
            .unwrap();
            let (editor, _) = PaletteEditor::open(Some(dir.path()));
            assert_eq!(editor.doc().palette().len(), 2);
            assert_eq!(editor.doc().source_color(2), Some((4, 5, 6)));
        }

        #[test]
        fn a_palette_png_past_256_colors_opens_its_first_256_and_saves_an_editable_file() {
            let dir = TempDir::new().unwrap();
            let colors: Vec<[u8; 4]> = (0..300u32)
                .map(|i| [(i % 256) as u8, (i / 256) as u8, 7, 255])
                .collect();
            fs::write(dir.path().join("palette.png"), png(&colors)).unwrap();
            let (mut editor, warnings) = PaletteEditor::open(Some(dir.path()));
            assert_eq!(warnings.len(), 1, "{warnings:?}");
            assert!(warnings[0].contains("300 colors"), "{warnings:?}");
            assert_eq!(editor.doc().palette().len(), MAX_SLOTS);
            assert!(editor.run(Command::Add).is_err());
            editor.run(Command::Recolor { slot: 1, to: Y }).unwrap();
            let (editor, _) = PaletteEditor::open(Some(dir.path()));
            assert_eq!(editor.doc().read_only(), None);
            assert_eq!(editor.doc().palette().len(), MAX_SLOTS);
            assert_eq!(editor.doc().color(1), Some(Y));
        }

        #[test]
        fn a_translucent_palette_png_slot_opens_opaque_with_a_warning() {
            let dir = TempDir::new().unwrap();
            fs::write(
                dir.path().join("palette.png"),
                png(&[[1, 2, 3, 255], [4, 5, 6, 128]]),
            )
            .unwrap();
            let (editor, warnings) = PaletteEditor::open(Some(dir.path()));
            assert_eq!(warnings.len(), 1, "{warnings:?}");
            assert!(warnings[0].contains("alpha is ignored"), "{warnings:?}");
            assert_eq!(editor.doc().palette().lookup(2), Color::new(4, 5, 6, 255));
        }

        #[test]
        fn a_drag_saves_the_file_once_when_it_ends() {
            let dir = TempDir::new().unwrap();
            let (mut editor, _) = PaletteEditor::open(Some(dir.path()));
            editor.run(Command::Begin).unwrap();
            editor.run(turn(Channel::G, 0.5)).unwrap();
            assert!(!edits_file(&dir).exists());
            assert_eq!(editor.run(Command::End), Ok(true));
            assert!(edits_file(&dir).exists());
        }

        #[test]
        fn a_change_made_outside_reopens_the_file() {
            let dir = TempDir::new().unwrap();
            let (mut editor, _) = PaletteEditor::open(Some(dir.path()));
            editor.run(Command::Recolor { slot: RED, to: Y }).unwrap();
            assert_eq!(editor.poll(), None);
            write_outside(
                &edits_file(&dir),
                br#"return { { from = 9, color = "aabbcc" } }"#,
            );
            assert_eq!(editor.poll(), Some(Vec::new()));
            assert_eq!(editor.doc().palette().len(), 1);
            assert_eq!(editor.doc().color(1), Some(Z));
            assert!(!editor.doc().can_undo());
        }

        #[test]
        fn a_new_palette_png_reopens_the_file_on_it() {
            let dir = TempDir::new().unwrap();
            let (mut editor, _) = PaletteEditor::open(Some(dir.path()));
            write_outside(&dir.path().join("palette.png"), &png(&[[1, 2, 3, 255]]));
            assert_eq!(editor.poll(), Some(Vec::new()));
            assert_eq!(editor.doc().source_color(1), Some((1, 2, 3)));
        }

        #[test]
        fn a_file_that_is_not_plain_data_is_never_overwritten() {
            let dir = TempDir::new().unwrap();
            let text = "local t = {} return t\n";
            write_outside(&edits_file(&dir), text.as_bytes());
            let (mut editor, _) = PaletteEditor::open(Some(dir.path()));
            assert!(editor.run(Command::ResetColor(1)).is_err());
            assert_eq!(fs::read_to_string(edits_file(&dir)).unwrap(), text);
        }

        fn cells_file(dir: &TempDir) -> std::path::PathBuf {
            dir.path().join(crate::cell_edits::FILE)
        }

        #[test]
        fn a_move_saves_both_files_and_one_undo_restores_both() {
            let dir = TempDir::new().unwrap();
            write_outside(&cells_file(&dir), CELLS.as_bytes());
            let (mut editor, warnings) = PaletteEditor::open(Some(dir.path()));
            assert!(warnings.is_empty(), "{warnings:?}");
            assert_eq!(editor.run(Command::Move { slot: 1, to: 16 }), Ok(true));
            let saved = |dir: &TempDir| {
                let palette = fs::read_to_string(edits_file(dir)).unwrap();
                let cells = fs::read_to_string(cells_file(dir)).unwrap();
                composed(Some(&palette), Some(&cells)).pixels
            };
            assert_eq!(saved(&dir), composed(None, Some(CELLS)).pixels);
            assert!(
                fs::read_to_string(cells_file(&dir))
                    .unwrap()
                    .contains("[8] = 11")
            );
            assert_eq!(editor.poll(), None);
            assert_eq!(editor.run(Command::Undo), Ok(true));
            assert!(
                fs::read_to_string(cells_file(&dir))
                    .unwrap()
                    .contains("[9] = 12")
            );
            assert_eq!(saved(&dir), composed(None, Some(CELLS)).pixels);
        }

        #[test]
        fn a_change_that_keeps_slot_numbers_leaves_the_cell_edits_file_alone() {
            let dir = TempDir::new().unwrap();
            let (mut editor, _) = PaletteEditor::open(Some(dir.path()));
            editor.run(Command::Recolor { slot: RED, to: Y }).unwrap();
            editor.run(Command::Move { slot: 1, to: 2 }).unwrap();
            // No cell edits to renumber: no file is written for them.
            assert!(!cells_file(&dir).exists());
        }

        #[test]
        fn a_cell_edits_file_changed_outside_reopens_the_palette() {
            let dir = TempDir::new().unwrap();
            let (mut editor, _) = PaletteEditor::open(Some(dir.path()));
            editor.run(Command::Recolor { slot: RED, to: Y }).unwrap();
            write_outside(&cells_file(&dir), CELLS.as_bytes());
            assert_eq!(editor.poll(), Some(Vec::new()));
            assert!(editor.doc().cells_text().contains("[9] = 12"));
            assert!(!editor.doc().can_undo());
        }

        #[test]
        fn a_cell_edits_file_that_is_not_plain_data_is_never_overwritten() {
            let dir = TempDir::new().unwrap();
            let text = "local c = { [9] = 12 } return { [\"0,0\"] = { remap = c } }\n";
            write_outside(&cells_file(&dir), text.as_bytes());
            let (mut editor, _) = PaletteEditor::open(Some(dir.path()));
            assert!(editor.run(Command::Delete(1)).is_err());
            assert_eq!(editor.run(Command::Add), Ok(true));
            assert_eq!(fs::read_to_string(cells_file(&dir)).unwrap(), text);
        }

        #[test]
        fn an_import_saves_both_files() {
            let dir = TempDir::new().unwrap();
            write_outside(&cells_file(&dir), CELLS.as_bytes());
            let (mut editor, _) = PaletteEditor::open(Some(dir.path()));
            let file = pico8_hex(&[(RED, Y)])[..12].join("\n");
            assert_eq!(editor.import(file.as_bytes(), "hex"), Ok(true));
            let palette = fs::read_to_string(edits_file(&dir)).unwrap();
            let cells = fs::read_to_string(cells_file(&dir)).unwrap();
            assert_eq!(
                composed(Some(&palette), Some(&cells)).pixels,
                art(&["ggkb", "bk.x"]).0
            );
            assert!(editor.take_changed());
            assert_eq!(editor.poll(), None);
        }

        #[test]
        fn with_no_project_edits_change_the_document_only() {
            let (mut editor, _) = PaletteEditor::open(None);
            editor.run(Command::Recolor { slot: RED, to: Y }).unwrap();
            assert_eq!(editor.doc().color(RED), Some(Y));
        }
    }
}
