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

use super::editor_file::Fingerprint;
use super::encoder::geometry::{self, Curve, Scale, Snap};
use crate::palette::Palette;
use crate::palette_edits::Slot;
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
    /// Slot `slot` shows its source slot's color again.
    ResetColor(i32),
    Undo,
}

/// One of a color's red, green and blue channels, each set by an
/// **encoder**.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Channel {
    R,
    G,
    B,
}

impl Channel {
    pub(crate) const ALL: [Channel; 3] = [Channel::R, Channel::G, Channel::B];

    /// How the encoder's sweep maps onto the channel: 0 to 255, Shift
    /// snapping to a doubled hex digit (`00`, `11`, … `ff`).
    pub(crate) fn scale() -> Scale {
        Scale {
            curve: Curve::Linear {
                min: 0.0,
                max: 255.0,
            },
            snap: Snap::Step(17.0),
            per_unit: 1.0,
        }
    }

    /// The channel of `color`.
    pub(crate) fn get(self, (r, g, b): (u8, u8, u8)) -> u8 {
        match self {
            Channel::R => r,
            Channel::G => g,
            Channel::B => b,
        }
    }

    /// `color` with the channel set to `v`.
    pub(crate) fn set(self, (r, g, b): (u8, u8, u8), v: u8) -> (u8, u8, u8) {
        match self {
            Channel::R => (v, g, b),
            Channel::G => (r, v, b),
            Channel::B => (r, g, v),
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Channel::R => "R",
            Channel::G => "G",
            Channel::B => "B",
        }
    }
}

/// The drag in progress: the edits before it, and the unsnapped sweep
/// position of the encoder being turned, so a slow snapped drag keeps
/// moving.
struct Gesture {
    before: Edits,
    turning: Option<(i32, Channel, f32)>,
}

/// The first lines of every palette edits file the tab writes.
const HEADER: &str = "\
-- Palette edits written by the nekomata palette editor (ADR 0035).
-- Hand edits that aren't plain data are lost when the tools save.
";

/// Everything one undo step takes back: the palette's slots. (The cell
/// edits join them when slot moves renumber those.)
#[derive(Debug, Clone, PartialEq)]
struct Edits {
    slots: Vec<Slot>,
}

/// The palette edits as the tab edits them, with the undo history. Every
/// slot is kept in its normal form ([`normal`]): no `color` that is its
/// source slot's own.
pub(crate) struct PaletteDoc {
    /// The **source palette** the slots name.
    source: Palette,
    edits: Edits,
    /// Why the file can't be edited (it isn't plain data, or the reader
    /// skips part of it), if so.
    read_only: Option<String>,
    /// The edits before each finished change, oldest first.
    undo: Vec<Edits>,
    gesture: Option<Gesture>,
}

impl PaletteDoc {
    /// Opens the palette edits file's `text` against the `source`
    /// palette, or the source palette when there's no file, with the
    /// reader's warnings.
    pub(crate) fn open(source: Palette, text: Option<&str>) -> (Self, Vec<String>) {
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
        let doc = PaletteDoc {
            source,
            edits: Edits { slots },
            read_only,
            undo: Vec::new(),
            gesture: None,
        };
        (doc, warnings)
    }

    /// Runs `command`: `Ok(true)` when it changed the palette (the file
    /// should get it), the refusal when it can't run.
    pub(crate) fn run(&mut self, command: Command) -> Result<bool, String> {
        if let Some(reason) = &self.read_only {
            return Err(format!("read-only: {reason}"));
        }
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
                Some(before) => {
                    self.gesture = None;
                    self.edits = before;
                    true
                }
                None => false,
            }),
            _ => {
                self.begin();
                let applied = self.apply(command);
                let changed = self.end_gesture();
                applied.map(|()| changed)
            }
        }
    }

    fn begin(&mut self) {
        self.gesture = Some(Gesture {
            before: self.edits.clone(),
            turning: None,
        });
    }

    fn turn(&mut self, slot: i32, channel: Channel, travel: f32, fine: bool, snap: bool) {
        let Some(color) = self.color(slot) else {
            return;
        };
        let Some(gesture) = &mut self.gesture else {
            return;
        };
        let scale = Channel::scale();
        let from = match gesture.turning {
            Some((s, c, n)) if (s, c) == (slot, channel) => n,
            _ => scale.to_n(f32::from(channel.get(color))),
        };
        let n = geometry::turned(from, travel, fine);
        gesture.turning = Some((slot, channel, n));
        let v = scale.value_at(n, snap) as u8;
        let _ = self.apply(Command::Recolor {
            slot,
            to: channel.set(color, v),
        });
    }

    /// Ends the gesture; whether it changed anything (one undo step).
    fn end_gesture(&mut self) -> bool {
        match self.gesture.take() {
            Some(g) if g.before != self.edits => {
                self.undo.push(g.before);
                true
            }
            _ => false,
        }
    }

    fn apply(&mut self, command: Command) -> Result<(), String> {
        let (slot, color) = match command {
            Command::Recolor { slot, to } => (slot, Some(to)),
            Command::ResetColor(slot) => (slot, None),
            Command::Begin | Command::Turn { .. } | Command::End | Command::Undo => {
                return Ok(());
            }
        };
        let source = &self.source;
        let Some(s) = usize::try_from(slot)
            .ok()
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| self.edits.slots.get_mut(i))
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

    /// Slot `slot`'s current color, `None` past the palette.
    pub(crate) fn color(&self, slot: i32) -> Option<(u8, u8, u8)> {
        let slot = *self
            .edits
            .slots
            .get(usize::try_from(slot).ok()?.checked_sub(1)?)?;
        slot.color.or_else(|| {
            let c = self.source.lookup(slot.from?);
            Some((c.r, c.g, c.b))
        })
    }

    /// The color slot `slot`'s source slot has in the source palette;
    /// `None` for a slot with no source slot, or past the palette.
    pub(crate) fn source_color(&self, slot: i32) -> Option<(u8, u8, u8)> {
        let slot = *self
            .edits
            .slots
            .get(usize::try_from(slot).ok()?.checked_sub(1)?)?;
        let c = self.source.lookup(slot.from?);
        Some((c.r, c.g, c.b))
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
        crate::palette_edits::apply(&self.source, &self.edits.slots).palette
    }

    /// Why the file opened read-only, if it did.
    pub(crate) fn read_only(&self) -> Option<&str> {
        self.read_only.as_deref()
    }

    /// Whether there's a change to take back.
    pub(crate) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// The text of the palette edits file holding the palette: every
    /// slot in order.
    pub(crate) fn text(&self) -> String {
        let mut text = format!("{HEADER}return {{\n");
        for slot in &self.edits.slots {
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
    let hex = text.strip_prefix('#').unwrap_or(text);
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some((channel(0)?, channel(2)?, channel(4)?))
}

/// A color as the file and the hex field write it: lowercase `rrggbb`.
pub(crate) fn format_hex((r, g, b): (u8, u8, u8)) -> String {
    format!("{r:02x}{g:02x}{b:02x}")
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
/// `palette.png` (read, never written) and the palette edits file, saved
/// at every finished change and reopened when something else writes
/// either file.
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
    edits: PathBuf,
    seen: (Fingerprint, Fingerprint),
}

impl Files {
    fn new(root: &Path) -> Self {
        let edits = root.join(crate::palette_edits::FILE);
        let seen = (
            Fingerprint::of(&edits),
            Fingerprint::of(&root.join("palette.png")),
        );
        Files {
            root: root.to_path_buf(),
            edits,
            seen,
        }
    }

    fn fingerprints(&self) -> (Fingerprint, Fingerprint) {
        (
            Fingerprint::of(&self.edits),
            Fingerprint::of(&self.root.join("palette.png")),
        )
    }
}

impl PaletteEditor {
    /// Opens the palette files of the project in `project`, if any; the
    /// warnings about them.
    pub(crate) fn open(project: Option<&Path>) -> (Self, Vec<String>) {
        let mut editor = PaletteEditor {
            files: project.map(Files::new),
            doc: PaletteDoc::open(Palette::pico8(), None).0,
            changed: false,
        };
        let warnings = editor.reopen();
        (editor, warnings)
    }

    /// Reads both files into a fresh document; the warnings about them.
    fn reopen(&mut self) -> Vec<String> {
        let Some(files) = &mut self.files else {
            return Vec::new();
        };
        files.seen = files.fingerprints();
        let vfs = crate::vfs::FsBacked::from_project_dir(files.root.clone());
        let (palette, warning) = crate::assets::PaletteFiles::read(&vfs);
        let text = std::fs::read_to_string(&files.edits).ok();
        let (doc, mut warnings) = PaletteDoc::open(palette.source, text.as_deref());
        warnings.splice(0..0, warning);
        self.doc = doc;
        warnings
    }

    pub(crate) fn doc(&self) -> &PaletteDoc {
        &self.doc
    }

    /// Runs `command` on the document and saves the file when it finished
    /// a change: whether it did. The error is the toast: a refusal, or a
    /// failed write.
    pub(crate) fn run(&mut self, command: Command) -> Result<bool, String> {
        if !self.doc.run(command)? {
            return Ok(false);
        }
        self.changed = true;
        let Some(files) = &mut self.files else {
            return Ok(true);
        };
        if let Some(dir) = files.edits.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let written = std::fs::write(&files.edits, self.doc.text());
        files.seen = files.fingerprints();
        written
            .map(|()| true)
            .map_err(|e| format!("couldn't save {}: {e}", crate::palette_edits::FILE))
    }

    /// Whether a save changed the palette since the last call, so the
    /// tools window shows it at once, even within one mtime tick.
    pub(crate) fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// **Live reload**: when something else wrote (or removed) either
    /// file since the tab last read or wrote them, the tab reopens them,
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
    use crate::art::{CellEditsText, Source, compose};

    const RED: i32 = 9;
    const Y: (u8, u8, u8) = (0x11, 0x22, 0x33);
    const Z: (u8, u8, u8) = (0xaa, 0xbb, 0xcc);

    fn color((r, g, b): (u8, u8, u8)) -> Color {
        Color::new(r, g, b, 255)
    }

    fn doc() -> PaletteDoc {
        PaletteDoc::open(Palette::pico8(), None).0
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
    fn composed(text: Option<&str>, cells: Option<&str>) -> crate::art::Composed {
        let (pixels, width) = art(&ROWS);
        let source = Source {
            name: "sprites.png",
            pixels: &pixels,
            width,
        };
        let cells = cells.map(|text| CellEditsText {
            text,
            sprite_size: 2,
        });
        compose(source, &Palette::pico8(), text, cells)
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
        let (mut doc, _) = PaletteDoc::open(source, None);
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
        let (reopened, warnings) = PaletteDoc::open(Palette::pico8(), Some(&doc.text()));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(reopened.text(), doc.text());
        assert_eq!(reopened.read_only(), None);
        assert_eq!(game_art(&reopened), game_art(&doc));
    }

    #[test]
    fn a_hand_written_file_opens_in_normal_form() {
        // Slot 9's color is its source color, written in capitals.
        let text = r#"return { [2] = { color = "AABBCC" }, [1] = { from = 9, color = "FF004D" } }"#;
        let (doc, warnings) = PaletteDoc::open(Palette::pico8(), Some(text));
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
        let (mut doc, _) = PaletteDoc::open(Palette::pico8(), Some(text));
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
        let (mut doc, warnings) = PaletteDoc::open(Palette::pico8(), Some(text));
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
        let (doc, warnings) = PaletteDoc::open(Palette::pico8(), Some("return 3"));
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
        assert!(!PaletteDoc::open(other, None).0.is_pico8());
    }

    #[test]
    fn a_hex_color_reads_with_or_without_a_hash_in_either_case() {
        assert_eq!(parse_hex("29adff"), Some((0x29, 0xad, 0xff)));
        assert_eq!(parse_hex(" #29ADFF "), Some((0x29, 0xad, 0xff)));
        assert_eq!(parse_hex("29adf"), None);
        assert_eq!(parse_hex("29adfg"), None);
        assert_eq!(format_hex((0x29, 0xad, 0xff)), "29adff");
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

        #[test]
        fn with_no_project_edits_change_the_document_only() {
            let (mut editor, _) = PaletteEditor::open(None);
            editor.run(Command::Recolor { slot: RED, to: Y }).unwrap();
            assert_eq!(editor.doc().color(RED), Some(Y));
        }
    }
}
