//! The sheet editor's document: the **sprite sheet**'s **cell edits** as
//! the tab sees them (ADR 0033). No drawing: [`SheetDoc`] holds the cell
//! edits, their undo history and the commands that change them, [`write()`]
//! turns them back into file text, and [`SheetEditor`] ties a document to
//! `sprites/edits.lua`, saving every finished change and reopening the
//! file when something else writes it.
//!
//! A file is opened with the game's own reader ([`crate::cell_edits::read`]),
//! so the tab and the game can't disagree about the edits. One that isn't
//! plain data (checked by the restricted loader, never run for that) opens
//! read-only and is never overwritten.

use super::editor_file::Fingerprint;
use crate::cell_edits::{CellEdit, CellEdits, CellPos};
use std::path::{Path, PathBuf};

/// A command on the document. Each one is a whole **gesture**: one undo
/// step when it changes anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Command {
    /// Mirror the cell as it shows, left to right.
    FlipX(CellPos),
    /// Mirror the cell as it shows, top to bottom.
    FlipY(CellPos),
    /// Turn the cell as it shows a quarter turn clockwise.
    TurnCw(CellPos),
    /// Turn the cell as it shows a quarter turn counter-clockwise.
    TurnCcw(CellPos),
    /// Draw the cell's palette `slot` as `to`.
    Recolor {
        cell: CellPos,
        slot: i32,
        to: Recolor,
    },
    /// The cell draws nothing.
    Clear(CellPos),
    /// The cell shows its source pixels again: its cell edit goes.
    Reset(CellPos),
    Undo,
}

impl Command {
    /// The cell the command edits; `None` for [`Command::Undo`].
    fn cell(self) -> Option<CellPos> {
        match self {
            Command::FlipX(c)
            | Command::FlipY(c)
            | Command::TurnCw(c)
            | Command::TurnCcw(c)
            | Command::Clear(c)
            | Command::Reset(c)
            | Command::Recolor { cell: c, .. } => Some(c),
            Command::Undo => None,
        }
    }
}

/// What a recolored slot draws as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Recolor {
    /// A palette slot: the slot itself takes its recolor away.
    Slot(i32),
    Transparent,
}

/// The first lines of every cell edits file the tab writes.
const HEADER: &str = "\
-- Cell edits written by the nekomata sheet editor (ADR 0033).
-- Hand edits that aren't plain data are lost when the tools save.
";

/// The cell edits as the tab edits them, with the undo history. Every
/// cell edit is kept in its normal form ([`normal`]): its orientation as
/// a horizontal flip and clockwise turns, and no cell edit that changes
/// nothing.
pub(crate) struct SheetDoc {
    edits: CellEdits,
    /// Why the file can't be edited (it isn't plain data), if so.
    read_only: Option<String>,
    /// The cell edits before each finished change, oldest first.
    undo: Vec<CellEdits>,
}

impl SheetDoc {
    /// Opens the cell edits file's `text`, or no cell edits when there's
    /// no file, with the reader's warnings. A file that isn't plain data,
    /// or has an entry the reader skips, shows its edits but opens
    /// read-only, so a save never loses anything.
    pub(crate) fn open(text: Option<&str>) -> (Self, Vec<String>) {
        let Some(text) = text else {
            return (Self::new(CellEdits::new(), None), Vec::new());
        };
        let (edits, warnings) = crate::cell_edits::read(text);
        // A file the reader skips part of would lose that part on save.
        let read_only = super::restricted_loader::read_plain(text)
            .err()
            .or_else(|| warnings.first().cloned());
        let edits = edits
            .into_iter()
            .filter_map(|(pos, edit)| Some((pos, normal(edit)?)))
            .collect();
        (Self::new(edits, read_only), warnings)
    }

    fn new(edits: CellEdits, read_only: Option<String>) -> Self {
        SheetDoc {
            edits,
            read_only,
            undo: Vec::new(),
        }
    }

    /// Runs `command`: `Ok(true)` when it changed the cell edits (the
    /// file should get them), the refusal when it can't run.
    pub(crate) fn run(&mut self, command: Command) -> Result<bool, String> {
        if let Some(reason) = &self.read_only {
            return Err(format!("read-only: {reason}"));
        }
        if command == Command::Undo {
            return Ok(match self.undo.pop() {
                Some(before) => {
                    self.edits = before;
                    true
                }
                None => false,
            });
        }
        let before = self.edits.clone();
        self.apply(command)?;
        if self.edits == before {
            return Ok(false);
        }
        self.undo.push(before);
        Ok(true)
    }

    fn apply(&mut self, command: Command) -> Result<(), String> {
        let Some(cell) = command.cell() else {
            return Ok(());
        };
        let mut edit = self.edits.get(&cell).cloned().unwrap_or_default();
        let empty_before = edit.empty;
        match command {
            Command::Reset(_) => {
                self.edits.remove(&cell);
                return Ok(());
            }
            Command::Clear(_) => edit = CellEdit::empty(),
            _ if empty_before => {
                return Err("the cell is clear; reset it first".into());
            }
            // Mirroring what shows: X(R^t F^f) = R^-t F^(f+1), and a
            // vertical mirror is a horizontal one turned twice.
            Command::FlipX(_) => {
                edit.flip_x = !edit.flip_x;
                edit.turns = (4 - edit.turns) % 4;
            }
            Command::FlipY(_) => {
                edit.flip_x = !edit.flip_x;
                edit.turns = (6 - edit.turns) % 4;
            }
            Command::TurnCw(_) => edit.turns = (edit.turns + 1) % 4,
            Command::TurnCcw(_) => edit.turns = (edit.turns + 3) % 4,
            Command::Recolor { slot, to, .. } => {
                edit.remap.remove(&slot);
                edit.transparent.remove(&slot);
                match to {
                    Recolor::Slot(to) if to != slot => {
                        edit.remap.insert(slot, to);
                    }
                    Recolor::Transparent => {
                        edit.transparent.insert(slot);
                    }
                    Recolor::Slot(_) => {}
                }
            }
            Command::Undo => {}
        }
        match normal(edit) {
            Some(edit) => self.edits.insert(cell, edit),
            None => self.edits.remove(&cell),
        };
        Ok(())
    }

    /// Whether there's a change to take back.
    #[cfg(test)]
    pub(crate) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub(crate) fn edits(&self) -> &CellEdits {
        &self.edits
    }

    /// The cell edit of `cell`, if it has one.
    pub(crate) fn edit(&self, cell: CellPos) -> Option<&CellEdit> {
        self.edits.get(&cell)
    }

    /// Why the file opened read-only, if it did.
    pub(crate) fn read_only(&self) -> Option<&str> {
        self.read_only.as_deref()
    }
}

/// `edit` in normal form: its flips and turns as a horizontal flip then
/// clockwise turns (a vertical flip is a horizontal one turned twice), or
/// `None` when it changes nothing.
fn normal(mut edit: CellEdit) -> Option<CellEdit> {
    if edit.flip_y {
        edit.flip_y = false;
        edit.flip_x = !edit.flip_x;
        edit.turns = (edit.turns + 2) % 4;
    }
    (edit != CellEdit::default()).then_some(edit)
}

/// The text of the cell edits file holding `edits`, in reading order. A
/// cell edit in [`normal`] form that is a vertical flip is written as one.
pub(crate) fn write(edits: &CellEdits) -> String {
    let mut text = format!("{HEADER}return {{\n");
    for (pos, edit) in edits {
        let mut fields = Vec::new();
        if edit.empty {
            fields.push("empty = true".to_owned());
        }
        match (edit.flip_x, edit.turns) {
            (true, 2) => fields.push("flip_y = true".to_owned()),
            (flip_x, turns) => {
                if flip_x {
                    fields.push("flip_x = true".to_owned());
                }
                if turns != 0 {
                    fields.push(format!("turns = {turns}"));
                }
            }
        }
        if !edit.remap.is_empty() {
            let pairs: Vec<String> = edit
                .remap
                .iter()
                .map(|(f, t)| format!("[{f}] = {t}"))
                .collect();
            fields.push(format!("remap = {{ {} }}", pairs.join(", ")));
        }
        if !edit.transparent.is_empty() {
            let slots: Vec<String> = edit.transparent.iter().map(i32::to_string).collect();
            fields.push(format!("transparent = {{ {} }}", slots.join(", ")));
        }
        text.push_str(&format!(
            "  [\"{},{}\"] = {{ {} }},\n",
            pos.col,
            pos.row,
            fields.join(", ")
        ));
    }
    text.push_str("}\n");
    text
}

/// The cell edits file as the tab edits it: a document saved at every
/// finished change and reopened when something else writes the file.
pub(crate) struct SheetEditor {
    /// The file and how it looked when last read or written; `None` with
    /// no project open.
    file: Option<(PathBuf, Fingerprint)>,
    doc: SheetDoc,
}

impl SheetEditor {
    /// Opens the cell edits file of the project in `project`, if any;
    /// the reader's warnings.
    pub(crate) fn open(project: Option<&Path>) -> (Self, Vec<String>) {
        let mut editor = SheetEditor {
            file: project.map(|root| {
                let path = root.join(crate::cell_edits::FILE);
                let seen = Fingerprint::of(&path);
                (path, seen)
            }),
            doc: SheetDoc::open(None).0,
        };
        let warnings = editor.reopen();
        (editor, warnings)
    }

    /// Reads the file into a fresh document; the reader's warnings.
    fn reopen(&mut self) -> Vec<String> {
        let Some((path, seen)) = &mut self.file else {
            return Vec::new();
        };
        *seen = Fingerprint::of(path);
        let text = std::fs::read_to_string(&*path).ok();
        let (doc, warnings) = SheetDoc::open(text.as_deref());
        self.doc = doc;
        warnings
    }

    pub(crate) fn doc(&self) -> &SheetDoc {
        &self.doc
    }

    /// Runs `command` on the document and saves the file when it changed
    /// the cell edits: whether it did. The error is the toast: a refusal,
    /// or a failed write.
    pub(crate) fn run(&mut self, command: Command) -> Result<bool, String> {
        if !self.doc.run(command)? {
            return Ok(false);
        }
        let Some((path, seen)) = &mut self.file else {
            return Ok(true);
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let written = std::fs::write(&*path, write(self.doc.edits()));
        *seen = Fingerprint::of(path);
        written
            .map(|()| true)
            .map_err(|e| format!("couldn't save {}: {e}", crate::cell_edits::FILE))
    }

    /// **Live reload**: when something else wrote (or removed) the file
    /// since the tab last read or wrote it, the tab reopens it, dropping
    /// the undo history, and returns the reader's warnings.
    pub(crate) fn poll(&mut self) -> Option<Vec<String>> {
        let (path, seen) = self.file.as_ref()?;
        if Fingerprint::of(path) == *seen {
            return None;
        }
        Some(self.reopen())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::{CellEditsText, Source, compose};
    use crate::palette::Palette;
    use sola_raylib::prelude::Color;

    const A: CellPos = CellPos { row: 0, col: 0 };
    const B: CellPos = CellPos { row: 0, col: 1 };

    fn doc() -> SheetDoc {
        SheetDoc::open(None).0
    }

    fn run(doc: &mut SheetDoc, commands: &[Command]) {
        for &c in commands {
            doc.run(c).expect("the command runs");
        }
    }

    /// A 4x2 sheet of two 2-pixel cells, every pixel a different color
    /// (`r g k b` / `b k x .` in Pico-8 slots, `x` in none).
    fn source() -> Vec<Color> {
        [
            (255, 0, 77, 255),
            (0, 228, 54, 255),
            (0, 0, 0, 255),
            (41, 173, 255, 255),
            (29, 43, 83, 255),
            (126, 37, 83, 255),
            (1, 2, 3, 255),
            (0, 0, 0, 0),
        ]
        .into_iter()
        .map(|(r, g, b, a)| Color::new(r, g, b, a))
        .collect()
    }

    /// The sheet the game composes from the cell edits file `text`.
    fn composed(text: &str) -> crate::art::Composed {
        let source = source();
        let source = Source {
            name: "sprites.png",
            pixels: &source,
            width: 4,
        };
        let cells = CellEditsText {
            text,
            sprite_size: 2,
        };
        let palettes = crate::art::Palettes::new(Palette::pico8(), None);
        compose(source, &palettes, Some(cells))
    }

    /// The sheet the game composes from the document's saved text.
    fn game_sheet(doc: &SheetDoc) -> Vec<Color> {
        let out = composed(&write(doc.edits()));
        // The `x` pixel's off-palette warning is the source's, not the file's.
        let file: Vec<_> = out
            .warnings
            .iter()
            .filter(|w| w.starts_with(crate::cell_edits::FILE))
            .collect();
        assert!(file.is_empty(), "{file:?}");
        out.pixels
    }

    /// The sheet composed from a hand-written file `text`.
    fn sheet_of(text: &str) -> Vec<Color> {
        composed(text).pixels
    }

    #[test]
    fn a_new_document_has_no_cell_edits_and_writes_an_empty_table() {
        let doc = doc();
        assert!(doc.edits().is_empty());
        assert_eq!(game_sheet(&doc), source());
    }

    #[test]
    fn a_flip_edits_only_its_cell() {
        let mut doc = doc();
        run(&mut doc, &[Command::FlipX(A)]);
        assert_eq!(doc.edits().len(), 1);
        assert_eq!(
            game_sheet(&doc),
            sheet_of(r#"return { ["0,0"] = { flip_x = true } }"#)
        );
    }

    #[test]
    fn flips_and_turns_act_on_the_cell_as_it_shows() {
        // Turned, then flipped left to right: the flip mirrors the turned
        // cell, not the source.
        let mut doc = doc();
        run(&mut doc, &[Command::TurnCw(A), Command::FlipX(A)]);
        let turned = sheet_of(r#"return { ["0,0"] = { turns = 1 } }"#);
        let mirrored: Vec<Color> = [turned[1], turned[0], turned[2], turned[3]]
            .into_iter()
            .chain([turned[5], turned[4]])
            .chain(turned[6..].iter().copied())
            .collect();
        assert_eq!(game_sheet(&doc), mirrored);
        // And a vertical flip of a turned cell.
        let mut doc = SheetDoc::open(None).0;
        run(&mut doc, &[Command::TurnCcw(A), Command::FlipY(A)]);
        let turned = sheet_of(r#"return { ["0,0"] = { turns = 3 } }"#);
        let mut flipped = turned.clone();
        flipped.swap(0, 4);
        flipped.swap(1, 5);
        assert_eq!(game_sheet(&doc), flipped);
    }

    #[test]
    fn undoing_every_orientation_leaves_no_cell_edit() {
        let cases: [&[Command]; 4] = [
            &[Command::FlipX(A), Command::FlipX(A)],
            &[Command::FlipY(A), Command::FlipY(A)],
            &[Command::TurnCw(A); 4],
            &[
                Command::TurnCw(A),
                Command::FlipX(A),
                Command::TurnCw(A),
                Command::FlipX(A),
            ],
        ];
        for commands in cases {
            let mut doc = doc();
            run(&mut doc, commands);
            assert!(doc.edits().is_empty(), "{commands:?}: {:?}", doc.edits());
        }
    }

    #[test]
    fn a_vertical_flip_is_saved_as_one() {
        let mut doc = doc();
        run(&mut doc, &[Command::FlipY(B)]);
        assert!(
            write(doc.edits()).contains(r#"["1,0"] = { flip_y = true }"#),
            "{}",
            write(doc.edits())
        );
    }

    #[test]
    fn undo_takes_back_one_command() {
        let mut doc = doc();
        run(&mut doc, &[Command::FlipX(A), Command::TurnCw(B)]);
        assert_eq!(doc.run(Command::Undo), Ok(true));
        assert_eq!(
            game_sheet(&doc),
            sheet_of(r#"return { ["0,0"] = { flip_x = true } }"#)
        );
        assert_eq!(doc.run(Command::Undo), Ok(true));
        assert!(doc.edits().is_empty());
        assert_eq!(doc.run(Command::Undo), Ok(false));
    }

    #[test]
    fn a_saved_document_opens_as_it_was() {
        let mut doc = doc();
        run(
            &mut doc,
            &[Command::FlipY(A), Command::TurnCw(A), Command::FlipX(B)],
        );
        let (reopened, warnings) = SheetDoc::open(Some(&write(doc.edits())));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(reopened.edits(), doc.edits());
        assert_eq!(reopened.read_only(), None);
    }

    #[test]
    fn a_recolor_remaps_a_slot_or_knocks_it_out() {
        let mut doc = doc();
        let recolor = |slot, to| Command::Recolor { cell: A, slot, to };
        run(
            &mut doc,
            &[
                recolor(9, Recolor::Slot(13)),
                recolor(12, Recolor::Transparent),
            ],
        );
        assert_eq!(
            game_sheet(&doc),
            sheet_of(r#"return { ["0,0"] = { remap = { [9] = 13 }, transparent = { 12 } } }"#)
        );
        // A slot recolored again replaces what it drew as.
        run(&mut doc, &[recolor(9, Recolor::Transparent)]);
        assert_eq!(
            game_sheet(&doc),
            sheet_of(r#"return { ["0,0"] = { transparent = { 9, 12 } } }"#)
        );
        // Back to themselves: no cell edit left.
        run(
            &mut doc,
            &[recolor(9, Recolor::Slot(9)), recolor(12, Recolor::Slot(12))],
        );
        assert!(doc.edits().is_empty(), "{:?}", doc.edits());
    }

    #[test]
    fn a_cleared_cell_draws_nothing_until_it_is_reset() {
        let mut doc = doc();
        run(&mut doc, &[Command::FlipX(A), Command::Clear(A)]);
        assert_eq!(
            game_sheet(&doc),
            sheet_of(r#"return { ["0,0"] = { empty = true } }"#)
        );
        assert!(
            doc.run(Command::TurnCw(A))
                .is_err_and(|e| e.contains("reset"))
        );
        run(&mut doc, &[Command::Reset(A)]);
        assert!(doc.edits().is_empty());
        assert_eq!(game_sheet(&doc), source());
    }

    #[test]
    fn a_command_that_changes_nothing_is_no_undo_step() {
        let mut doc = doc();
        assert_eq!(doc.run(Command::Reset(A)), Ok(false));
        let recolor = Command::Recolor {
            cell: A,
            slot: 9,
            to: Recolor::Slot(9),
        };
        assert_eq!(doc.run(recolor), Ok(false));
        assert!(!doc.can_undo());
    }

    #[test]
    fn a_file_that_is_not_plain_data_opens_read_only_with_its_edits() {
        let text = r#"local e = { flip_x = true } return { ["0,0"] = e }"#;
        let (mut doc, warnings) = SheetDoc::open(Some(text));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(doc.read_only().is_some_and(|r| !r.is_empty()));
        assert_eq!(game_sheet(&doc), sheet_of(text));
        assert!(
            doc.run(Command::FlipX(B))
                .is_err_and(|e| e.starts_with("read-only"))
        );
    }

    #[test]
    fn a_hand_written_file_opens_in_normal_form() {
        // flip_x + flip_y is a half turn.
        let (doc, _) = SheetDoc::open(Some(
            r#"return { ["0,0"] = { flip_x = true, flip_y = true } }"#,
        ));
        assert_eq!(
            game_sheet(&doc),
            sheet_of(r#"return { ["0,0"] = { turns = 2 } }"#)
        );
        assert!(
            write(doc.edits()).contains("turns = 2"),
            "{}",
            write(doc.edits())
        );
    }

    #[test]
    fn the_file_text_is_every_cell_edit_in_reading_order() {
        let mut doc = doc();
        let recolor = |cell, slot, to| Command::Recolor { cell, slot, to };
        let below = CellPos { row: 1, col: 0 };
        run(
            &mut doc,
            &[
                Command::Clear(below),
                recolor(B, 9, Recolor::Slot(3)),
                recolor(B, 1, Recolor::Transparent),
                Command::TurnCw(B),
                Command::FlipX(A),
            ],
        );
        assert_eq!(
            write(doc.edits()),
            "\
-- Cell edits written by the nekomata sheet editor (ADR 0033).
-- Hand edits that aren't plain data are lost when the tools save.
return {
  [\"0,0\"] = { flip_x = true },
  [\"1,0\"] = { turns = 1, remap = { [9] = 3 }, transparent = { 1 } },
  [\"0,1\"] = { empty = true },
}
"
        );
    }

    #[test]
    fn a_file_with_an_entry_the_reader_skips_opens_read_only() {
        // Saving would drop the skipped entry, so the editor never does.
        let text = r#"return { ["0,0"] = { flip_x = true }, ["1,0"] = { spin = 1 } }"#;
        let (mut doc, warnings) = SheetDoc::open(Some(text));
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            doc.read_only().is_some_and(|r| r.contains("spin")),
            "{:?}",
            doc.read_only()
        );
        assert!(doc.run(Command::FlipX(B)).is_err());
    }

    mod editor {
        use super::*;
        use std::fs;
        use tempfile::TempDir;

        fn edits_file(dir: &TempDir) -> std::path::PathBuf {
            dir.path().join(crate::cell_edits::FILE)
        }

        #[test]
        fn a_project_without_the_file_opens_empty_and_the_first_edit_writes_it() {
            let dir = TempDir::new().unwrap();
            let (mut editor, warnings) = SheetEditor::open(Some(dir.path()));
            assert!(warnings.is_empty(), "{warnings:?}");
            assert!(editor.doc().edits().is_empty());
            assert!(!edits_file(&dir).exists());
            editor.run(Command::FlipX(A)).unwrap();
            let text = fs::read_to_string(edits_file(&dir)).unwrap();
            assert_eq!(text, write(editor.doc().edits()));
        }

        #[test]
        fn a_change_made_outside_reopens_the_file() {
            let dir = TempDir::new().unwrap();
            let (mut editor, _) = SheetEditor::open(Some(dir.path()));
            editor.run(Command::FlipX(A)).unwrap();
            assert_eq!(editor.poll(), None);
            fs::write(edits_file(&dir), r#"return { ["1,0"] = { turns = 3 } }"#).unwrap();
            crate::vfs::touch(
                &edits_file(&dir),
                std::time::SystemTime::now() + std::time::Duration::from_secs(5),
            );
            assert_eq!(editor.poll(), Some(Vec::new()));
            assert!(editor.doc().edit(A).is_none());
            assert_eq!(editor.doc().edit(B).map(|e| e.turns), Some(3));
            assert!(!editor.doc().can_undo());
        }

        #[test]
        fn a_file_that_is_not_plain_data_is_never_overwritten() {
            let dir = TempDir::new().unwrap();
            let text = "local t = {} return t\n";
            fs::create_dir_all(edits_file(&dir).parent().unwrap()).unwrap();
            fs::write(edits_file(&dir), text).unwrap();
            let (mut editor, _) = SheetEditor::open(Some(dir.path()));
            assert!(editor.run(Command::FlipX(A)).is_err());
            assert_eq!(fs::read_to_string(edits_file(&dir)).unwrap(), text);
        }

        #[test]
        fn with_no_project_edits_change_the_document_only() {
            let (mut editor, _) = SheetEditor::open(None);
            editor.run(Command::FlipX(A)).unwrap();
            assert_eq!(editor.doc().edits().len(), 1);
        }
    }
}
