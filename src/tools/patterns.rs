//! Patterns tab: the pattern editor (layout A, a pattern grid). Lists the
//! project's pattern files (`patterns/*.lua`), opens the picked one as a
//! [`Document`] and shows it on a pattern grid: a header row (the picker,
//! a read-only or unsaved mark, the PLAY badge and the pattern's options as encoders),
//! one column per track (notes, step volumes and step commands) under a
//! header naming the track and its linked patch, and the Step panel for
//! the cursor's step. Arrows and clicks move the cursor, which is on one of
//! a track's four parts, the note, the volume, or the command column's type
//! and value ([`CursorPart`]): Left/Right step through them, a click picks
//! the one under the pointer. Space plays the pattern from the top
//! and stops it, Shift+Space plays from the cursor row and Ctrl+Space loops
//! the selected rows, through the pattern player on the music bus.
//! Shift+arrows (Shift+Left/Right a whole track at a time), Shift-click and
//! a drag select a block of steps, and
//! `Ctrl+A` the cursor's track, then every track; `Ctrl+C` / `Ctrl+V` copy
//! and paste it (or the cursor's step). The Step panel's step volume
//! encoder sets the cursor's note or tie. Over a selection of two or more
//! notes and ties with a step volume it is endless: a turn adds the same
//! change to each, kept in 0..=1 (a selection of bare ties alone moves
//! those ties). The piano auditions
//! the cursor track's patch; `Esc` toggles edit mode, where it writes notes
//! on the note part (`Backspace` a rest, the backtick a tie) and three
//! digits on the volume part type the step's volume (`080` is 0.8; `Enter`
//! writes fewer, `Backspace` takes one back, `Esc` cancels); on the command
//! type part letters narrow the types the step allows and write the one
//! left, on the value part two hex digits type the value, and `Delete`
//! clears the command (a note, rest or tie typed over a step keeps a
//! command its kind allows). `Enter` inserts and `Delete`
//! deletes a step, `/` toggles the step slide (the selection's notes and
//! ties, or the cursor's; the Step panel's slide toggle too, in play mode
//! as well), Ctrl+arrows change what the cursor part holds (the
//! selection's, or the cursor's: the note part transposes, the volume part
//! moves the step volume, the command type part cycles the allowed types,
//! the value part moves the value) and Ctrl+E sets the track's end (each selected track's) at the
//! cursor row (rows past a track's end are shown dim and take the cursor;
//! steps a shorter end cut off come back when the track grows again, until
//! another pattern opens), and every change is saved to the file at once. A file
//! that isn't plain pattern data opens read-only with its reason; a link
//! to a patch that doesn't load (missing, or not plain data) is drawn as an
//! error. A linked patch saved in the instrument editor, or edited by hand,
//! reloads into the playing preview.
//!
//! The files are handled by [`editor_file`]: a pattern file changed
//! outside the editor is read again, once any drag has ended.
//!
//! The picker lists the pattern files; `+` beside it (or `Ctrl+N`, or the
//! empty state's button) saves `pattern_<n>` at once, and `x` deletes the
//! open one after a second click. `Ctrl+R` renames the file.
//! The track headers ([`track_header`]) rename, mute, solo, relink, open
//! and remove tracks, and `+` adds one from the patches in `instruments/`.
//! `F1`–`F8` jump to a track, `Shift` mutes it and `Ctrl` solos it; mute
//! and solo only change the preview, never the file.

mod geometry;
mod instrument_watch;
mod knobs;
mod playback;
mod toolbar;
mod track_header;

use super::audition;
use super::editor_file::{self, EditorFiles, Event};
use super::encoder::{self, Action, Encoders, Entry, TextEntry};
use super::instrument_doc;
use super::patch_rename;
use super::pattern_doc::{self, Command, Document, Pattern, PatternKind, Selection, Step};
use super::piano::{self, Piano};
use super::{HINT_Y, PANEL_H, PANEL_W, PANEL_X, PANEL_Y};
use crate::pattern::PatternHandle;
use crate::step_command::{CommandType, StepCommand};
use crate::tools::theme;
use geometry::Grid;
use instrument_watch::InstrumentWatch;
use knobs::{DEFAULT_STEP_VOLUME, EDIT_STEP, Knob};
use sola_raylib::prelude::*;
use std::path::{Path, PathBuf};
use toolbar::Toolbar;

const SMALL: f32 = (crate::font::MONOGRAM_SIZE * 2) as f32;
/// Half of [`SMALL`]: two lines fit a grid row.
const TINY: f32 = crate::font::MONOGRAM_SIZE as f32;

/// The header row: picker, marks and the option encoders.
const HEADER_Y: f32 = PANEL_Y + 34.0;
const KNOB_RADIUS: f32 = 18.0;
const KNOB_Y: f32 = HEADER_Y + 30.0;
/// Track headers sit between the header row and the grid.
const TRACK_HEADER_Y: f32 = HEADER_Y + 66.0;
const TRACK_HEADER_H: f32 = 50.0;

/// The pattern grid: a row-number gutter, then 112px per track.
const GRID: Grid = Grid {
    origin: Vector2 {
        x: PANEL_X + 10.0,
        y: TRACK_HEADER_Y + TRACK_HEADER_H + 4.0,
    },
    gutter: 40.0,
    col_w: 112.0,
    row_h: 24.0,
    rows_visible: ((HINT_Y - 8.0 - (TRACK_HEADER_Y + TRACK_HEADER_H + 4.0)) / 24.0) as usize,
};

/// The Step panel, right of the grid.
const STEP_X: f32 =
    GRID.origin.x + GRID.gutter + GRID.col_w * pattern_doc::MAX_TRACKS as f32 + 14.0;
const STEP_W: f32 = PANEL_X + PANEL_W - 10.0 - STEP_X;

/// An editing key, as [`State::press`] takes it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Key {
    /// `Esc`: edit mode on or off.
    ToggleEdit,
    /// A piano key, as the MIDI note it plays.
    Piano(i32),
    /// `Backspace`.
    Rest,
    /// The backtick key.
    Tie,
    /// `/`: toggles the step slide of the selected notes and ties, or the
    /// cursor's.
    Slide,
    /// `Ctrl+Z`.
    Undo,
    /// `Ctrl+Shift+Z`.
    Redo,
    /// `Enter`: wrapping insert at the cursor.
    Insert,
    /// `Delete`: deletes the cursor step.
    Delete,
    /// `Ctrl+arrows`: changes what the cursor part holds, in the selection
    /// or at the cursor, by `fine` small steps (`Ctrl+Right` is +1) and
    /// `coarse` large ones (`Ctrl+Up` is +1); see [`State::nudge`].
    Nudge { fine: i32, coarse: i32 },
    /// `Ctrl+E`: the cursor row becomes the last step of each selected
    /// track, or the cursor's track.
    SetEnd,
    /// `Ctrl+C`: copies the selection, or the cursor's step.
    Copy,
    /// `Ctrl+V`: pastes the copied steps at the selection's top-left
    /// corner, or the cursor.
    Paste,
    /// `Ctrl+I`: on a command part, interpolates the command values
    /// between the selection's ends; else the step volumes of the
    /// selected notes and ties.
    Interpolate,
    /// `Ctrl+A`: selects the cursor's track, then every track.
    SelectAll,
    /// A digit typed on the volume part: one of a step volume's three.
    Digit(u8),
    /// An upper-case ASCII letter typed on the command type part: it
    /// narrows the commands the step allows.
    Letter(u8),
    /// A hex digit (`0..=15`) typed on the command value part: one of a
    /// value's two.
    Hex(u8),
}

pub(super) struct State {
    /// The pattern files in the project's `patterns/` folder, and the
    /// open one.
    files: EditorFiles<PatternKind>,
    /// The project's `instruments/` folder.
    patches_dir: Option<PathBuf>,
    /// The cursor's (track, row).
    cursor: (usize, usize),
    /// The part of the cursor's cell it's on.
    part: CursorPart,
    /// What's been typed on the cursor part so far: a step volume's digits
    /// (written on the third, or `Enter`), the letters narrowing a command
    /// type, or a command value's hex digits (written on the second).
    typing: Option<String>,
    /// Where a selection started (Shift+arrows, Shift-click or a drag):
    /// the selection runs from here to the cursor.
    anchor: Option<(usize, usize)>,
    /// Whether a mouse drag over the grid is selecting cells.
    dragging: bool,
    /// The steps `Ctrl+C` copied.
    clip: Option<pattern_doc::Clip>,
    /// The rows `Ctrl+Space` loops, while that preview plays.
    loop_rows: Option<(usize, usize)>,
    /// Edit mode: the piano and the editing keys write to the grid. Off
    /// when a pattern opens; never on for a read-only file.
    editing: bool,
    /// Rows the cursor moves down after a step is written.
    edit_step: usize,
    /// The step volume every new note gets.
    step_volume: f32,
    piano: Piano,
    /// Sustained piano voices, by the key holding them.
    piano_voices: Vec<(KeyboardKey, u32)>,
    /// The first grid row on screen.
    first_row: usize,
    /// The pattern playing in the preview.
    playing: Option<PatternHandle>,
    can_play: bool,
    /// The patches the open pattern links, re-read when their files change.
    patches: InstrumentWatch,
    /// The header encoders' mouse state.
    knobs: Encoders<Knob>,
    /// The knob being dragged and its unsnapped sweep position, so a slow
    /// snapped drag still leaves its value.
    turning: Option<(Knob, f32)>,
    /// A drag of the step volume knob over a selection of notes.
    selection_drag: Option<SelectionDrag>,
    /// The pattern a steps per beat turn started on: the grid it converts
    /// from, and what it counts lost notes against.
    regrid_start: Option<Pattern>,
    /// The text box a double-click opened over a knob.
    entry: Option<TextEntry<Knob>>,
    toast: Option<String>,
    /// Tracks muted and soloed in the preview, by column. Never saved.
    muted: [bool; pattern_doc::MAX_TRACKS],
    soloed: [bool; pattern_doc::MAX_TRACKS],
    /// A pattern or track name being typed, and the text so far.
    naming: Option<(Naming, String)>,
    /// The open patch menu.
    menu: Option<Menu>,
    /// The patch "open in Instrument editor" asked for, for the tools window.
    open_patch: Option<String>,
    /// Whether the empty state's New pattern button was clicked.
    new_pattern_clicked: bool,
    /// The delete button's two-click confirmation.
    delete: editor_file::ConfirmDelete,
    /// Whether the pattern picker's list is open.
    picker_open: bool,
}

/// The toolbar: the header's one row of controls.
fn toolbar() -> Toolbar {
    toolbar::layout(toolbar_metrics())
}

fn toolbar_metrics() -> toolbar::Metrics {
    // Monogram's glyphs are half the text size wide.
    let width = |s: &str| s.len() as f32 * SMALL / 2.0;
    toolbar::Metrics {
        left: PANEL_X + 10.0,
        centre_y: KNOB_Y,
        glyph_w: SMALL / 2.0,
        knob_radius: KNOB_RADIUS,
        label_dx: KNOB_LABEL_DX,
        // Each knob's label, or its widest value.
        knob_text: Knob::HEADER.map(|k| width(k.label()).max(width("240.5"))),
    }
}

/// The step Shift snaps a selection's volume change to: the snap of the
/// step volume knob over one note.
const CHANGE_SNAP: f32 = 0.05;

/// A drag of the step volume knob over two or more notes: it adds the
/// same change to each, worked out from the volumes the drag started on.
struct SelectionDrag {
    start: Pattern,
    /// The unsnapped change the drag has turned, in -1..=1.
    raw: f32,
    /// The change applied and shown, at the volume column's resolution.
    shown: f32,
}

/// The parts of a grid cell the cursor can be on, left to right: each
/// track has four, the note, the volume, and the command column's type
/// and value (`C-4 │ 80 / KIL03`).
#[derive(Debug, Clone, Copy, PartialEq)]
enum CursorPart {
    Note,
    Volume,
    CommandType,
    CommandValue,
}

impl CursorPart {
    /// Every part, in the order Left/Right steps through them.
    const ALL: [CursorPart; 4] = [
        CursorPart::Note,
        CursorPart::Volume,
        CursorPart::CommandType,
        CursorPart::CommandValue,
    ];

    /// Whether it's one of the command column's parts.
    fn is_command(self) -> bool {
        matches!(self, CursorPart::CommandType | CursorPart::CommandValue)
    }
}

/// Where a cell's volume part starts, right of the note and its slide
/// mark.
const VOLUME_PART_X: f32 = 56.0;
/// Where a cell's volume is written, inside its volume part.
const VOLUME_X: f32 = 60.0;
/// Where a command's value is written, after its three-letter type at
/// [`TINY`] size.
const COMMAND_VALUE_X: f32 = VOLUME_X + 1.5 * TINY;
/// Where the command value part starts, a pixel before its text.
const COMMAND_VALUE_PART_X: f32 = COMMAND_VALUE_X - 1.0;

/// The part of `cell` at `at`. A cell showing a command (`two_line`) has
/// the volume over the command, whose type and value parts sit side by
/// side; otherwise the volume takes the cell's right side, and the
/// keyboard reaches the empty command column.
fn part_at(cell: Rectangle, at: Vector2, two_line: bool) -> CursorPart {
    let (x, y) = (at.x - cell.x, at.y - cell.y);
    if x < VOLUME_PART_X {
        CursorPart::Note
    } else if !two_line || y < cell.height / 2.0 {
        CursorPart::Volume
    } else if x < COMMAND_VALUE_PART_X {
        CursorPart::CommandType
    } else {
        CursorPart::CommandValue
    }
}

/// Where `part` of `cell` sits: the cursor draws around it. `two_line` as
/// in [`part_at`].
fn part_rect(cell: Rectangle, part: CursorPart, two_line: bool) -> Rectangle {
    let half = cell.height / 2.0;
    let right = |from: f32, to: f32, y: f32, h: f32| {
        Rectangle::new(cell.x + from, cell.y + y, to - from, h)
    };
    match part {
        CursorPart::Note => right(0.0, VOLUME_PART_X, 0.0, cell.height),
        CursorPart::Volume if two_line => right(VOLUME_PART_X, cell.width, 0.0, half),
        CursorPart::Volume => right(VOLUME_PART_X, cell.width, 0.0, cell.height),
        CursorPart::CommandType => right(VOLUME_PART_X, COMMAND_VALUE_PART_X, half, half),
        CursorPart::CommandValue => right(COMMAND_VALUE_PART_X, cell.width, half, half),
    }
}

/// The toast for an edit on a row past its track's end.
const PAST_END: &str = "past the track end: Ctrl+E sets the end";
/// The toast for a command value edit on a step without a command.
const NO_COMMAND: &str = "no command here: pick its type first";

/// What a grid cell shows in its command column ([`State::grid_command`]).
struct GridCommand {
    kind: String,
    value: String,
    /// The part being typed in, drawn in the accent colour.
    typing: Option<CursorPart>,
}

/// What a typed name renames.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Naming {
    Pattern,
    Track(usize),
}

impl Naming {
    /// Whether the name box takes typed character `c`: a pattern name is a
    /// file name (letters, digits, `_` and `-`), a track name lowercase
    /// letters, digits and `_`.
    fn takes(self, c: char) -> bool {
        match self {
            Naming::Pattern => editor_file::takes_char(c),
            Naming::Track(_) => c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_',
        }
    }
}

/// What the patch menu picks a patch for.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Menu {
    AddTrack,
    SetPatch(usize),
}

impl State {
    /// `project_dir` is the project root; pattern files live in its
    /// `patterns/` folder and the patches they link in `instruments/`.
    /// `can_play` is false without an audio device.
    pub fn new(project_dir: Option<&Path>, can_play: bool) -> Self {
        let dir = project_dir.map(|d| d.join("patterns"));
        let patches_dir = project_dir.map(|d| d.join("instruments"));
        let mut state = Self {
            files: EditorFiles::new(PatternKind, dir),
            patches: InstrumentWatch::default(),
            patches_dir,
            cursor: (0, 0),
            part: CursorPart::Note,
            typing: None,
            anchor: None,
            dragging: false,
            clip: None,
            loop_rows: None,
            editing: false,
            edit_step: EDIT_STEP,
            step_volume: DEFAULT_STEP_VOLUME,
            piano: Piano::new(),
            piano_voices: Vec::new(),
            first_row: 0,
            playing: None,
            can_play,
            knobs: Encoders::new(),
            turning: None,
            selection_drag: None,
            regrid_start: None,
            entry: None,
            toast: None,
            muted: [false; pattern_doc::MAX_TRACKS],
            soloed: [false; pattern_doc::MAX_TRACKS],
            naming: None,
            menu: None,
            open_patch: None,
            new_pattern_clicked: false,
            delete: editor_file::ConfirmDelete::default(),
            picker_open: false,
        };
        state.sync(0.0);
        state
    }

    fn doc(&self) -> Option<&Document> {
        self.files.doc()
    }

    fn pattern(&self) -> Option<&Pattern> {
        self.doc().map(Document::pattern)
    }

    /// Runs `command` on the open document and writes the file once no
    /// gesture is open and the pattern differs from it. A playing preview
    /// hears the change from its next step.
    fn run(&mut self, command: Command) {
        let before = self.pattern().cloned();
        self.apply_command(command);
        if let Some(before) = before
            && self.playing.is_some()
            && self.pattern() != Some(&before)
        {
            self.edited(&before);
        }
    }

    /// Runs `command` through the open file ([`EditorFiles::run`]); a
    /// refusal, a failed write or an outside change saved over is the
    /// toast.
    fn apply_command(&mut self, command: Command) {
        let outcome = self.files.run(command);
        if let Some(msg) = outcome.message(self.files.open_name().unwrap_or_default()) {
            self.toast = Some(msg);
        }
    }

    /// Applies an editing key. While a volume is being typed, `Enter`
    /// writes it, `Backspace` takes a digit back and `Esc` cancels it (any
    /// other key drops it first). Outside edit mode only `Esc`, copy, undo
    /// and redo do anything: the piano and the editing keys never write in
    /// play mode, but the encoders and track management do, so undo and
    /// redo work there too.
    fn press(&mut self, key: Key) {
        // A volume, command type or value being typed takes `Enter`,
        // `Backspace` and `Esc`; any other key drops it.
        if let Some(typed) = self.typing.as_mut() {
            match key {
                Key::Digit(_) | Key::Letter(_) | Key::Hex(_) => {}
                Key::Insert => return self.write_typed(),
                // An emptied entry stays open, so another Backspace never
                // writes a rest over the step.
                Key::Rest => {
                    typed.pop();
                    return;
                }
                Key::ToggleEdit => {
                    self.typing = None;
                    return;
                }
                _ => self.typing = None,
            }
        }
        let step = match key {
            Key::ToggleEdit => {
                self.editing = !self.editing && self.doc().is_some();
                if let Some(read_only) = self.files.read_only() {
                    self.toast = Some(read_only.refusal());
                }
                return;
            }
            Key::Copy => return self.copy(),
            Key::SelectAll => return self.select_all(),
            Key::Undo => return self.run(Command::Undo),
            Key::Redo => return self.run(Command::Redo),
            // The piano only plays in play mode; the editing keys say why
            // they did nothing.
            Key::Piano(_) if !self.editing => return,
            _ if !self.editing => {
                self.toast = match self.files.read_only() {
                    Some(read_only) => Some(read_only.refusal()),
                    None if self.doc().is_some() => {
                        Some("play mode: Esc switches to edit mode".into())
                    }
                    None => None,
                };
                return;
            }
            Key::Digit(digit) => return self.type_digit(digit),
            Key::Letter(letter) => return self.type_letter(letter),
            Key::Hex(digit) => return self.type_hex(digit),
            Key::Paste => return self.paste(),
            Key::Interpolate => return self.interpolate(),
            Key::Slide => return self.toggle_slide(),
            Key::Nudge { fine, coarse } => return self.nudge(fine, coarse),
            Key::Rest if self.selection().is_some() => {
                let selection = self.selection().unwrap_or(Selection::cell(self.cursor));
                return self.run(Command::Fill {
                    selection,
                    step: Step::REST,
                });
            }
            Key::Piano(midi) => Step::note(midi, self.step_volume),
            Key::Rest => Step::REST,
            Key::Tie => Step::TIE,
            Key::Delete if self.part.is_command() => {
                return self.change_commands(|step| step.cmd().map(|_| None), None);
            }
            Key::Insert | Key::Delete | Key::SetEnd => {
                return self.press_in_place(key);
            }
        };
        let (track, row) = self.cursor;
        let len = self.track_len(track);
        let Some(old) = self.cursor_step() else {
            self.toast = Some(PAST_END.into());
            return;
        };
        // The step keeps its command, as an M8 keeps its FX column, unless
        // the new kind doesn't allow it.
        let step = match old.cmd() {
            Some(cmd) => step.with_cmd(Some(cmd)).unwrap_or_else(|| {
                let (kind, name) = (step.kind(), cmd.kind.info().name);
                self.toast = Some(format!("{cmd} dropped: a {kind} doesn't take {name}"));
                step
            }),
            None => step,
        };
        self.run(Command::Set { track, row, step });
        self.cursor.1 = (row + self.edit_step).min(len - 1);
        self.clamp_cursor();
    }

    /// A digit typed on the volume part (edit mode): the third writes the
    /// volume. A rest, and a row past the track's end, take none.
    fn type_digit(&mut self, digit: u8) {
        let (track, row) = self.cursor;
        let step = self
            .pattern()
            .and_then(|p| p.tracks.get(track))
            .and_then(|t| t.steps.get(row));
        match step {
            None => self.toast = Some(PAST_END.into()),
            Some(Step::Rest { .. }) => {
                self.toast = Some("a rest has no volume: write a note".into())
            }
            Some(_) => {
                let typed = self.typing.get_or_insert_default();
                typed.push(char::from(b'0' + digit));
                if typed.len() == 3 {
                    self.write_typed_volume();
                }
            }
        }
    }

    /// Writes the volume typed so far to the cursor's step, as one undo
    /// (above 100 is 100), and moves the cursor down by the edit step.
    fn write_typed_volume(&mut self) {
        let Some(typed) = self.typing.take() else {
            return;
        };
        // Nothing typed (every digit taken back) writes nothing.
        let Ok(hundredths) = typed.parse::<u16>() else {
            return;
        };
        if !self.editing {
            return;
        }
        let volume = f32::from(hundredths.min(100)) / 100.0;
        let (track, row) = self.cursor;
        self.run(Command::SetVolume { track, row, volume });
        let len = self.track_len(track);
        self.cursor.1 = (row + self.edit_step).min(len.saturating_sub(1));
        self.clamp_cursor();
    }

    /// The volume being typed as the grid shows it, the digits still to
    /// come as `_`: `08_`.
    fn typed_volume(&self) -> Option<String> {
        self.typed_on(CursorPart::Volume, 3)
    }

    /// The command value being typed as the grid shows it: `A_`.
    fn typed_command_value(&self) -> Option<String> {
        self.typed_on(CursorPart::CommandValue, 2)
    }

    /// What's typed on `part`, when the cursor is on it, padded with `_`
    /// to `width`.
    fn typed_on(&self, part: CursorPart, width: usize) -> Option<String> {
        let typed = self.typing.as_ref().filter(|_| self.part == part)?;
        Some(format!("{typed:_<width$}"))
    }

    /// `Enter` while typing: writes what's typed on the cursor part.
    fn write_typed(&mut self) {
        match self.part {
            CursorPart::Volume | CursorPart::Note => self.write_typed_volume(),
            CursorPart::CommandType => {
                let first = self.typed_types().and_then(|t| t.first().copied());
                self.typing = None;
                if let Some(kind) = first {
                    self.write_command_type(kind);
                }
            }
            CursorPart::CommandValue => self.write_typed_command_value(),
        }
    }

    /// The cursor's step, `None` past its track's end.
    fn cursor_step(&self) -> Option<Step> {
        let (track, row) = self.cursor;
        self.pattern()?.tracks.get(track)?.steps.get(row).copied()
    }

    /// The command types the letters typed on the type part leave for the
    /// cursor's step, in the order Ctrl+Up cycles them. `None` when no
    /// letters are typed there.
    fn command_choices(&self) -> Option<Vec<&'static str>> {
        let types = self.typed_types()?;
        Some(types.into_iter().map(|t| t.info().name).collect())
    }

    /// [`State::command_choices`], as types.
    fn typed_types(&self) -> Option<Vec<CommandType>> {
        let typed = self
            .typing
            .as_deref()
            .filter(|_| self.part == CursorPart::CommandType)?;
        let kind = self.cursor_step()?.kind();
        Some(CommandType::matching(typed, kind).collect())
    }

    /// A letter typed on the command type part (edit mode): it narrows the
    /// commands the cursor's step allows, and writes the one left. A
    /// letter that leaves none is refused.
    fn type_letter(&mut self, letter: u8) {
        let Some(step) = self.cursor_step() else {
            self.toast = Some(PAST_END.into());
            return;
        };
        let typed = format!(
            "{}{}",
            self.typing.as_deref().unwrap_or_default(),
            char::from(letter)
        );
        let choices: Vec<CommandType> = CommandType::matching(&typed, step.kind()).collect();
        match choices[..] {
            [] => {
                let kind = step.kind();
                self.toast = Some(format!("no command starting {typed} goes on a {kind}"));
            }
            [one] => {
                self.typing = None;
                self.write_command_type(one);
            }
            _ => self.typing = Some(typed),
        }
    }

    /// Gives the cursor's step a command of type `kind`, keeping the value
    /// it had (`00` for a new command). The cursor stays, for the value.
    fn write_command_type(&mut self, kind: CommandType) {
        let Some(step) = self.cursor_step() else {
            return;
        };
        let value = step.cmd().map_or(0, |c| c.value);
        let (track, row) = self.cursor;
        let cmd = Some(StepCommand { kind, value });
        self.run(Command::SetCmd { track, row, cmd });
    }

    /// A hex digit typed on the command value part (edit mode): the second
    /// writes the value. A step needs a command type first.
    fn type_hex(&mut self, digit: u8) {
        match self.cursor_step() {
            None => self.toast = Some(PAST_END.into()),
            Some(step) if step.cmd().is_none() => self.toast = Some(NO_COMMAND.into()),
            Some(_) => {
                let typed = self.typing.get_or_insert_default();
                typed.push_str(&format!("{digit:X}"));
                if typed.len() == 2 {
                    self.write_typed_command_value();
                }
            }
        }
    }

    /// Writes the command value typed so far to the cursor's step, as one
    /// undo, and moves the cursor down by the edit step.
    fn write_typed_command_value(&mut self) {
        let Some(typed) = self.typing.take() else {
            return;
        };
        let (Ok(value), true) = (u8::from_str_radix(&typed, 16), self.editing) else {
            return;
        };
        let Some(cmd) = self.cursor_step().and_then(|s| s.cmd()) else {
            return;
        };
        let (track, row) = self.cursor;
        let cmd = Some(StepCommand { value, ..cmd });
        self.run(Command::SetCmd { track, row, cmd });
        let len = self.track_len(track);
        self.cursor.1 = (row + self.edit_step).min(len.saturating_sub(1));
        self.clamp_cursor();
    }

    /// Gives each step of the selection, or the cursor's step, the command
    /// `map` returns for it ([`pattern_doc::command_changes`]), as one
    /// undo. With nothing to change, `refusal` (if any) is the toast; a
    /// row past the track's end says so instead.
    fn change_commands(
        &mut self,
        map: impl Fn(&Step) -> Option<Option<StepCommand>>,
        refusal: Option<&str>,
    ) {
        let selection = self.selection().unwrap_or(Selection::cell(self.cursor));
        let Some(pattern) = self.pattern() else {
            return;
        };
        let sets = pattern_doc::command_changes(pattern, selection, map);
        if sets.is_empty() {
            if let Some(refusal) = refusal {
                let past_end = self.selection().is_none() && self.cursor_step().is_none();
                self.toast = Some(if past_end { PAST_END } else { refusal }.into());
            }
            return;
        }
        self.run(Command::Begin);
        for command in sets {
            self.run(command);
        }
        self.run(Command::End);
    }

    /// `Ctrl+Up/Down` on the command type part: cycles the command of each
    /// selected step that has one by `by` through the types its step
    /// allows; at the cursor alone, a step without one gets the first
    /// (Up) or last (Down) type it allows, value `00`.
    fn cycle_command_type(&mut self, by: i32) {
        if by == 0 {
            return;
        }
        let alone = self.selection().is_none();
        self.change_commands(
            |step| {
                let cmd = step.cmd();
                if cmd.is_none() && !alone {
                    return None;
                }
                let kind = CommandType::cycle(cmd.map(|c| c.kind), step.kind(), by)?;
                let value = cmd.map_or(0, |c| c.value);
                Some(Some(StepCommand { kind, value }))
            },
            Some(if alone {
                NO_COMMAND
            } else {
                "no commands in the selection"
            }),
        );
    }

    /// `Ctrl+arrows` on the command value part: moves the value of each
    /// selected command, or the cursor's, by `by`, kept in `00..=FF`.
    fn nudge_command_value(&mut self, by: i32) {
        let refusal = if self.selection().is_some() {
            "no commands in the selection"
        } else {
            NO_COMMAND
        };
        self.change_commands(|step| step.cmd().map(|c| Some(c.nudged(by))), Some(refusal));
    }

    /// The Step panel's two lines about the cursor step's command: the
    /// command, then its help (or the types the typed letters leave, then
    /// what `Enter` picks).
    fn command_lines(&self) -> [String; 2] {
        if let (Some(names), Some(typed)) = (self.command_choices(), self.typing.as_deref()) {
            let first = names.first().copied().unwrap_or("-");
            return [
                format!("{typed}: {}", names.join(" ")),
                format!("enter: {first}"),
            ];
        }
        match self.cursor_step().map(|s| s.cmd()) {
            None => ["cmd --".into(), PAST_END.into()],
            Some(Some(cmd)) => [format!("cmd {cmd}"), cmd.kind.help().into()],
            Some(None) => ["cmd --".into(), "type a letter, or ctrl+up/down".into()],
        }
    }

    /// Whether grid cell `cell` shows the command column: its step has a
    /// command, or the cursor is on one of its command parts.
    fn shows_command(&self, cell: (usize, usize)) -> bool {
        let step = self
            .pattern()
            .and_then(|p| p.tracks.get(cell.0))
            .and_then(|t| t.steps.get(cell.1));
        step.is_some_and(|s| s.cmd().is_some()) || (self.cursor == cell && self.part.is_command())
    }

    /// What grid cell `cell` shows in its command column, as the type and
    /// the value, with the part being typed in (if any): the command, what's
    /// typed over it, or dashes where the cursor waits on an empty one.
    fn grid_command(&self, cell: (usize, usize), step: Step) -> Option<GridCommand> {
        let here = self.cursor == cell;
        let cmd = step.cmd();
        let mut shown = match cmd {
            Some(cmd) => GridCommand {
                kind: cmd.kind.info().name.into(),
                value: format!("{:02X}", cmd.value),
                typing: None,
            },
            None if here && self.part.is_command() => GridCommand {
                kind: "---".into(),
                value: "--".into(),
                typing: None,
            },
            None => return None,
        };
        if here {
            if let Some(kind) = self.typed_on(CursorPart::CommandType, 3) {
                shown.kind = kind;
                shown.typing = Some(CursorPart::CommandType);
            }
            if let Some(value) = self.typed_command_value() {
                shown.value = value;
                shown.typing = Some(CursorPart::CommandValue);
            }
        }
        Some(shown)
    }

    /// `Ctrl+arrows` (edit mode): changes what the cursor part holds by
    /// `fine` small and `coarse` large steps, over the selection when there
    /// is one, as one undo. The note part transposes by a semitone and an
    /// octave, the volume part moves the step volume by 1 and 10. The
    /// cursor stays where it is.
    fn nudge(&mut self, fine: i32, coarse: i32) {
        match self.part {
            CursorPart::Note => self.transpose(fine + coarse * 12),
            CursorPart::Volume => self.nudge_volume(fine + coarse * 10),
            CursorPart::CommandType => self.cycle_command_type(coarse),
            CursorPart::CommandValue => self.nudge_command_value(fine + coarse * 16),
        }
    }

    /// Transposes the selected notes, or the cursor note, by `semitones`,
    /// as one undo.
    fn transpose(&mut self, semitones: i32) {
        let selection = self.selection().unwrap_or(Selection::cell(self.cursor));
        self.run(Command::Begin);
        for track in selection.first_track..=selection.last_track {
            for row in selection.first_row..=selection.last_row {
                self.run(Command::Transpose {
                    track,
                    row,
                    semitones,
                });
            }
        }
        self.run(Command::End);
    }

    /// Moves the step volume of the selected notes (and ties), or the
    /// cursor's, by `hundredths` (the volume column's units), each kept in
    /// 0..=100, as one undo. A rest takes none.
    fn nudge_volume(&mut self, hundredths: i32) {
        let selection = self.selection().unwrap_or(Selection::cell(self.cursor));
        let Some(pattern) = self.pattern() else {
            return;
        };
        if pattern_doc::volume_cells(pattern, selection).is_empty() {
            self.toast = Some(if self.selection().is_some() {
                "no notes in the selection".into()
            } else if self.cursor.1 >= self.track_len(self.cursor.0) {
                PAST_END.into()
            } else {
                "a rest has no volume: write a note".into()
            });
            return;
        }
        let change = hundredths as f32 / 100.0;
        self.change_volumes(selection, |volume| volume + change);
    }

    /// An editing key that leaves the cursor where it is. Set-end acts on
    /// each selected track when there is a selection, as one gesture (one
    /// undo).
    fn press_in_place(&mut self, key: Key) {
        let (track, row) = self.cursor;
        if let Some(selection) = self.selection()
            && key == Key::SetEnd
        {
            self.run(Command::Begin);
            for track in selection.first_track..=selection.last_track {
                self.run(Command::SetEnd { track, row });
            }
            self.run(Command::End);
            return;
        }
        let command = match key {
            Key::Insert => Command::Insert { track, row },
            Key::Delete => Command::Delete { track, row },
            Key::SetEnd => Command::SetEnd { track, row },
            _ => return,
        };
        self.run(command);
    }

    /// The step count of track `track` (0 without one).
    fn track_len(&self, track: usize) -> usize {
        self.pattern()
            .and_then(|p| p.tracks.get(track))
            .map_or(0, |t| t.steps.len())
    }

    /// Moves the cursor `parts` parts right (a track's note, volume,
    /// command type and value, then the next track's note) and `rows` rows
    /// down. `extend` (Shift) grows the selection as in
    /// [`State::move_cursor`] and, since a selection is whole cells, moves
    /// `parts` whole tracks instead, keeping the part.
    fn step_cursor(&mut self, parts: isize, rows: isize, extend: bool) {
        const PER_TRACK: usize = CursorPart::ALL.len();
        let (track, row) = self.cursor;
        let parts = if extend {
            parts * PER_TRACK as isize
        } else {
            parts
        };
        let last = (self.track_count() * PER_TRACK).saturating_sub(1);
        let part = CursorPart::ALL.iter().position(|&p| p == self.part);
        let at = track * PER_TRACK + part.unwrap_or(0);
        let at = match at.checked_add_signed(parts) {
            // Shift moves whole tracks: past either end, the cursor stays.
            Some(to) if extend && to > last => at,
            None if extend => at,
            to => to.unwrap_or(0).min(last),
        };
        let cell = (at / PER_TRACK, row.saturating_add_signed(rows));
        self.move_cursor(cell, extend);
        self.part = CursorPart::ALL[at % PER_TRACK];
    }

    /// The selected cells: from the anchor to the cursor. `None` without
    /// a selection (the cursor's step alone).
    fn selection(&self) -> Option<Selection> {
        self.anchor.map(|a| Selection::between(a, self.cursor))
    }

    /// Moves the cursor to `cell` (kept on a track, and on a row a track
    /// can have: it may sit past its track's end). `extend` (Shift)
    /// grows the selection from where the cursor was; a plain move drops
    /// it.
    fn move_cursor(&mut self, cell: (usize, usize), extend: bool) {
        self.typing = None;
        if extend {
            self.anchor.get_or_insert(self.cursor);
        } else {
            self.anchor = None;
        }
        self.cursor = cell;
        self.clamp_cursor();
    }

    /// A mouse press on `part` of grid cell `cell`: moves the cursor there
    /// (Shift extends the selection) and starts a drag.
    fn press_cell(&mut self, cell: (usize, usize), part: CursorPart, extend: bool) {
        if cell != self.cursor || !extend {
            self.move_cursor(cell, extend);
        }
        self.part = part;
        self.typing = None;
        self.dragging = true;
    }

    /// The mouse dragged to `cell` with the button held: the selection
    /// runs from the pressed cell (or the Shift-click's anchor) to it.
    fn drag_to(&mut self, cell: (usize, usize)) {
        if self.dragging && cell != self.cursor {
            self.move_cursor(cell, true);
        }
    }

    fn release_drag(&mut self) {
        self.dragging = false;
    }

    /// Selects the cursor's track from row 0 to its end; when that (or
    /// everything) is the selection already, every track to the longest
    /// one's end.
    fn select_all(&mut self) {
        let Some(pattern) = self.pattern() else {
            return;
        };
        let track = self.cursor.0;
        let last_row = |len: usize| len.saturating_sub(1);
        let one = Selection::between((track, 0), (track, last_row(self.track_len(track))));
        let longest = pattern
            .tracks
            .iter()
            .map(|t| t.steps.len())
            .max()
            .unwrap_or(0);
        let last_track = pattern.tracks.len().saturating_sub(1);
        let all = ((0, 0), (last_track, last_row(longest)));
        let selected = self.selection();
        let (anchor, cursor) =
            if selected == Some(one) || selected == Some(Selection::between(all.0, all.1)) {
                all
            } else {
                (
                    (one.first_track, one.first_row),
                    (one.last_track, one.last_row),
                )
            };
        self.anchor = Some(anchor);
        self.cursor = cursor;
    }

    /// Copies the selection, or the cursor's step.
    fn copy(&mut self) {
        let selection = self.selection().unwrap_or(Selection::cell(self.cursor));
        if let Some(pattern) = self.pattern() {
            self.clip = Some(pattern_doc::copy(pattern, selection));
        }
    }

    /// Pastes the copied steps at the selection's top-left corner, or the
    /// cursor, as one gesture.
    fn paste(&mut self) {
        let Some(clip) = self.clip.clone() else {
            return;
        };
        let at = self
            .selection()
            .map_or(self.cursor, |s| (s.first_track, s.first_row));
        for command in pattern_doc::paste(&clip, at) {
            self.run(command);
        }
    }

    /// The value `knob` shows; `None` for an option without an editable
    /// pattern.
    fn knob_value(&self, knob: Knob) -> Option<f32> {
        match knob {
            Knob::Octave => Some(self.piano.octave() as f32),
            Knob::Bpm => self.pattern().map(|p| p.bpm),
            Knob::StepsPerBeat => self.pattern().map(|p| p.steps_per_beat),
            Knob::EditStep => Some(self.edit_step as f32),
            Knob::DefaultVolume => Some(self.step_volume),
            Knob::StepVolume if self.volume_selection().is_some() => {
                Some(self.selection_drag.as_ref().map_or(0.0, |n| n.shown))
            }
            Knob::StepVolume => self.knob_step_volume(),
        }
    }

    /// The step the step volume knob sets: a selection's one note (or tie
    /// with a step volume), else the cursor's step.
    fn volume_cell(&self) -> (usize, usize) {
        match self.selected_volume_steps() {
            Some((_, steps)) if steps.len() == 1 => steps[0],
            _ => self.cursor,
        }
    }

    /// The selection and the (track, row) of each step in it a volume
    /// change moves: its notes and its ties with a step volume.
    fn selected_volume_steps(&self) -> Option<(Selection, Vec<(usize, usize)>)> {
        let selection = self.selection()?;
        Some((
            selection,
            pattern_doc::volume_cells(self.pattern()?, selection),
        ))
    }

    /// The selection and its step count when it holds two or more steps a
    /// volume change moves: the step volume knob then adds the same change
    /// to each.
    fn volume_selection(&self) -> Option<(Selection, usize)> {
        let (selection, steps) = self.selected_volume_steps()?;
        (steps.len() >= 2).then_some((selection, steps.len()))
    }

    /// The Step panel's line under the step volume knob, outside a
    /// selection of two or more steps a volume change moves.
    fn step_volume_label(&self) -> String {
        if matches!(self.selected_volume_steps(), Some((_, steps)) if steps.is_empty()) {
            return "no notes".into();
        }
        let (track, row) = self.volume_cell();
        let step = self
            .pattern()
            .and_then(|p| p.tracks.get(track))
            .and_then(|t| t.steps.get(row));
        match step {
            None | Some(Step::Rest { .. }) => "no step volume".into(),
            // A bare note plays at 1; a bare tie follows the note it holds.
            Some(step) => match step.plays_volume() {
                Some(v) => format!("step vol {}", Knob::StepVolume.format(v)),
                None => "step vol --".into(),
            },
        }
    }

    /// Gives every note in `selection`, and every tie with a step volume,
    /// the volume `map` makes of its own, as one gesture.
    fn change_volumes(&mut self, selection: Selection, map: impl Fn(f32) -> f32) {
        let Some(pattern) = self.pattern() else {
            return;
        };
        let sets = pattern_doc::volume_changes(pattern, selection, map);
        self.run(Command::Begin);
        for command in sets {
            self.run(command);
        }
        self.run(Command::End);
    }

    /// Applies what the mouse did to the step volume knob over a selection
    /// of notes: an endless knob whose turn adds to every note, each kept
    /// in 0..=1. A drag is one undo; right-click sets them all to the
    /// default step volume.
    fn selection_knob(&mut self, selection: Selection, action: Action) {
        match action {
            Action::Begin => self.begin_selection_drag(),
            Action::Turn {
                travel, fine, snap, ..
            } => {
                // A wheel tick comes without Begin: a gesture of its own.
                let alone = self.selection_drag.is_none();
                if alone {
                    self.begin_selection_drag();
                }
                let Some(drag) = self.selection_drag.as_mut() else {
                    return;
                };
                let travel = if fine {
                    travel / encoder::geometry::FINE_DIVISOR
                } else {
                    travel
                };
                drag.raw = (drag.raw + travel).clamp(-1.0, 1.0);
                drag.shown = if snap {
                    (drag.raw / CHANGE_SNAP).round() * CHANGE_SNAP
                } else {
                    (drag.raw * 100.0).round() / 100.0
                };
                let shown = drag.shown;
                let Some(drag) = self.selection_drag.as_ref() else {
                    return;
                };
                let sets = pattern_doc::volume_changes(&drag.start, selection, |v| v + shown);
                for command in sets {
                    self.run(command);
                }
                if alone {
                    self.end_selection_drag();
                }
            }
            Action::End => self.end_selection_drag(),
            Action::Reset => {
                let to = self.step_volume;
                self.change_volumes(selection, |_| to);
            }
            Action::Type => self.entry = Some(TextEntry::new(Knob::StepVolume, "0")),
        }
    }

    fn begin_selection_drag(&mut self) {
        let Some(start) = self.pattern().cloned() else {
            return;
        };
        self.run(Command::Begin);
        self.selection_drag = Some(SelectionDrag {
            start,
            raw: 0.0,
            shown: 0.0,
        });
    }

    fn end_selection_drag(&mut self) {
        if self.selection_drag.take().is_some() {
            self.run(Command::End);
        }
    }

    /// Sets `knob` to `value` (already fitted): a saved option runs its
    /// command, the editor state just changes.
    fn set_knob(&mut self, knob: Knob, value: f32) {
        match knob {
            Knob::Octave => self.piano.shift(value as i32 - self.piano.octave()),
            Knob::Bpm => self.run(Command::SetBpm(value)),
            Knob::StepsPerBeat => self.regrid(value),
            Knob::EditStep => self.edit_step = value as usize,
            Knob::DefaultVolume => self.step_volume = value,
            Knob::StepVolume => {
                let (track, row) = self.volume_cell();
                self.run(Command::SetVolume {
                    track,
                    row,
                    volume: value,
                });
            }
        }
    }

    /// Moves the pattern onto a grid of `steps_per_beat` steps a beat,
    /// keeping the tempo and where each note falls in its beat. Counted
    /// from where a knob turn started, notes merged or pushed off the end
    /// are reported; undo brings them back.
    fn regrid(&mut self, steps_per_beat: f32) {
        let start = self
            .regrid_start
            .clone()
            .or_else(|| self.pattern().cloned());
        self.run(Command::Regrid(steps_per_beat));
        if let Some((_, lost)) = start.and_then(|p| pattern_doc::regrid(&p, steps_per_beat))
            && lost > 0
        {
            let notes = if lost == 1 { "note" } else { "notes" };
            self.toast = Some(format!(
                "{lost} {notes} merged on the new grid: Ctrl+Z brings them back"
            ));
        }
    }

    /// The step volume the note or tie the knob sets (a selection's one,
    /// else the cursor's) plays at: its own, or without one 1 (a note) or
    /// the held note's (a tie). `None` on a read-only
    /// file, on a rest and past the track's end: they have no step volume
    /// to set. Like the header's encoders, it works in play mode too.
    fn knob_step_volume(&self) -> Option<f32> {
        let (track, row) = self.volume_cell();
        let track = self.pattern()?.tracks.get(track)?;
        match track.steps.get(row)? {
            Step::Rest { .. } => None,
            _ => Some(pattern_doc::plays_at(track, row)),
        }
    }

    /// The steps the slide toggle acts on: the selection, or the cursor's.
    fn slide_target(&self) -> Selection {
        self.selection().unwrap_or(Selection::cell(self.cursor))
    }

    /// Whether every note and tie the slide toggle acts on slides; `None`
    /// when there's none (rests only, or past the track's end).
    fn slide_state(&self) -> Option<bool> {
        pattern_doc::slide_state(self.pattern()?, self.slide_target())
    }

    /// Toggles the step slide over the selection, or the cursor's step,
    /// as one undo: on unless every note and tie there already slides.
    fn toggle_slide(&mut self) {
        let Some(pattern) = self.pattern() else {
            return;
        };
        let commands = pattern_doc::toggle_slide(pattern, self.slide_target());
        if commands.is_empty() {
            self.toast = Some("only notes and ties slide".into());
        }
        for command in commands {
            self.run(command);
        }
    }

    /// Interpolates over the selection, one undo: the command values on a
    /// command part ([`pattern_doc::interpolate_commands`]), else the
    /// selected notes' and ties' step volumes.
    fn interpolate(&mut self) {
        let Some(pattern) = self.pattern() else {
            return;
        };
        let commands = match self.selection() {
            Some(selection) if self.part.is_command() => {
                pattern_doc::interpolate_commands(pattern, selection)
            }
            Some(selection) => pattern_doc::interpolate(pattern, selection),
            None => Vec::new(),
        };
        if commands.is_empty() {
            self.toast = Some(if self.part.is_command() {
                "select from a command to a later one of the same type to interpolate".into()
            } else {
                "select a note and a later note or tie to interpolate".into()
            });
        }
        for command in commands {
            self.run(command);
        }
    }

    /// Applies what the mouse did to a header knob. A drag of a saved
    /// option is one gesture: saved on release, one undo.
    fn knob(&mut self, knob: Knob, action: Action) {
        if knob == Knob::StepVolume
            && let Some((selection, _)) = self.volume_selection()
        {
            return self.selection_knob(selection, action);
        }
        let Some(current) = self.knob_value(knob) else {
            return;
        };
        let scale = knob.scale();
        match action {
            Action::Begin => {
                self.turning = Some((knob, scale.to_n(current)));
                if knob == Knob::StepsPerBeat {
                    self.regrid_start = self.pattern().cloned();
                }
                if knob.saved() {
                    self.run(Command::Begin);
                }
            }
            Action::Turn {
                travel, fine, snap, ..
            } => {
                let n = match self.turning {
                    Some((k, n)) if k == knob => n,
                    _ => scale.to_n(current),
                };
                let n = encoder::geometry::turned(n, travel, fine);
                if let Some((k, held)) = &mut self.turning
                    && *k == knob
                {
                    *held = n;
                }
                if let Some(v) = knob.fit(scale.value_at(n, snap)) {
                    self.set_knob(knob, v);
                }
            }
            Action::End => {
                self.turning = None;
                self.regrid_start = None;
                if knob.saved() {
                    self.run(Command::End);
                }
            }
            Action::Reset => self.set_knob(knob, knob.default_value()),
            Action::Type => {
                self.entry = Some(TextEntry::new(knob, &knob.format(current)));
            }
        }
    }

    /// Applies a value typed into a knob's text box.
    fn type_knob(&mut self, knob: Knob, typed: &str) {
        self.entry = None;
        if knob == Knob::StepVolume
            && let Some((selection, _)) = self.volume_selection()
        {
            // Over a selection a typed value is a change, in the volume
            // column's units: `-20` lowers every note by 0.2.
            return match typed.trim().parse::<f32>() {
                Ok(change) if change.is_finite() => {
                    let change = (change / 100.0).clamp(-1.0, 1.0);
                    self.change_volumes(selection, |v| v + change);
                }
                _ => self.toast = Some(format!("`{}` isn't a volume change", typed.trim())),
            };
        }
        if self.knob_value(knob).is_none() {
            return;
        }
        match knob.parse(typed) {
            Some(v) => self.set_knob(knob, v),
            None => self.toast = Some(format!("`{}` isn't a {} value", typed.trim(), knob.label())),
        }
    }

    /// Turns `opts.loop` on or off.
    fn toggle_loop(&mut self) {
        if let Some(looping) = self.pattern().map(|p| p.looping) {
            self.run(Command::SetLoop(!looping));
        }
    }

    /// Plays the cursor track's patch at `midi` for the piano `key`; a
    /// sustained (ADSR) voice is held until the key comes up.
    fn audition(&mut self, key: KeyboardKey, midi: i32) -> Option<String> {
        if !self.can_play {
            return None;
        }
        let track = self.pattern()?.tracks.get(self.cursor.0)?;
        let path = self
            .patches_dir
            .as_ref()?
            .join(format!("{}.lua", track.patch));
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Some(format!("patch `{}` is missing", track.patch));
        };
        let project = path.parent().and_then(Path::parent);
        let patch = match instrument_doc::load_in(&text, project) {
            Ok(patch) => patch,
            Err(r) => return Some(format!("patch `{}` is read-only: {r}", track.patch)),
        };
        let id = audition::note_on(&instrument_doc::InstrumentDoc {
            freq: super::pitch::midi_to_hz(midi as f32),
            ..patch.clone()
        });
        if patch.sustains() {
            self.piano_voices.push((key, id));
        }
        None
    }

    /// Advances the folder's rescan clock by `dt` and opens the picked
    /// file, or re-reads it when it changed outside the editor
    /// ([`EditorFiles::poll`]).
    fn sync(&mut self, dt: f32) {
        let event = self.files.poll(dt);
        match event {
            Event::Nothing => return,
            Event::Closed => self.stop(),
            Event::Reread | Event::Opened => {}
        }
        let other_file = event != Event::Reread;
        if other_file || self.doc().is_none() {
            self.editing = false;
            self.typing = None;
        }
        if other_file {
            // An armed delete was for the file that was open.
            self.delete.disarm();
            self.stop();
            self.anchor = None;
            self.dragging = false;
            self.cursor = (0, 0);
            self.first_row = 0;
            self.clear_mutes();
        }
        self.clamp_cursor();
    }

    #[cfg(test)]
    fn rescan(&mut self) {
        self.files.rescan();
    }

    /// Keeps the cursor on a track, on a row a track can have (past its
    /// end, so `Ctrl+E` can lengthen it), and on screen.
    fn clamp_cursor(&mut self) {
        let tracks = self.pattern().map_or(0, |p| p.tracks.len());
        let (track, row) = self.cursor;
        let track = track.min(tracks.saturating_sub(1));
        self.cursor = (track, row.min(pattern_doc::MAX_ROWS - 1));
        self.first_row = GRID.first_row_showing(self.cursor.1, self.first_row);
    }
}

/// Patterns and tracks: creating and renaming pattern files, adding,
/// renaming, removing and relinking tracks, and the preview's mute and
/// solo (never saved).
impl State {
    /// Saves a new, empty pattern at once as the next free `pattern_<n>`,
    /// creating `patterns/` if needed, and opens it. Returns the toast.
    fn create_pattern(&mut self) -> String {
        match self.files.create() {
            Ok(name) => {
                self.sync(0.0);
                format!("created patterns/{name}.lua")
            }
            Err(reason) => reason,
        }
    }

    #[cfg(test)]
    fn select_pattern(&mut self, name: &str) {
        self.files.pick_name(name);
        self.sync(0.0);
    }

    /// The delete button: the first click asks for a second, which deletes
    /// the open pattern's file within [`editor_file::ConfirmDelete::SECS`] and opens
    /// the next pattern. There is no undo.
    fn press_delete(&mut self) {
        let Some(name) = self.files.open_name().map(str::to_string) else {
            return;
        };
        if !self.delete.press() {
            self.toast = Some(format!("click x again to delete patterns/{name}.lua"));
            return;
        }
        self.stop();
        if let Err(reason) = self.files.delete() {
            self.toast = Some(reason);
            return;
        }
        self.sync(0.0);
        self.toast = Some(format!("deleted patterns/{name}.lua"));
    }

    /// A click at `mouse` on a toolbar button: `+` (new pattern), `x`
    /// (delete), the mode (switches play and edit mode, as `Esc`) or LOOP;
    /// whether it hit one.
    fn click_header(&mut self, mouse: Vector2) -> bool {
        let bar = toolbar();
        let hit = |r: Rectangle| r.check_collision_point_rec(mouse);
        if hit(bar.new) {
            self.toast = Some(self.create_pattern());
        } else if hit(bar.delete) {
            self.press_delete();
        } else if hit(bar.mode) {
            // The button always switches the mode: a volume being typed
            // is dropped, where `Esc` would only cancel it.
            self.typing = None;
            self.press(Key::ToggleEdit);
        } else if hit(bar.looping) {
            self.toggle_loop();
        } else {
            return false;
        }
        true
    }

    /// Why the open file isn't being saved: it's read-only, or the last
    /// write failed. `None` while every change is on disk.
    fn file_mark(&self) -> Option<&'static str> {
        if self.files.read_only().is_some() {
            Some("read-only")
        } else if self.files.is_unsaved() {
            Some("unsaved")
        } else {
            None
        }
    }

    /// Counts down an unconfirmed delete.
    fn tick_delete(&mut self, dt: f32) {
        self.delete.tick(dt);
    }

    /// Renames the open pattern's file to `patterns/<new>.lua`, keeping it
    /// open with its undo. Returns why it can't, or `None`.
    fn rename_pattern(&mut self, new: &str) -> Option<String> {
        if self.files.open_name()? == new {
            return None;
        }
        self.files.rename(new).err()
    }

    /// The patches a track can link: the stems of `instruments/*.lua`.
    fn patch_names(&self) -> Vec<String> {
        self.patches_dir
            .as_deref()
            .map(file_names)
            .unwrap_or_default()
    }

    fn track_count(&self) -> usize {
        self.pattern().map_or(0, |p| p.tracks.len())
    }

    /// Adds a track linking `patch` and moves the cursor to it.
    fn add_track(&mut self, patch: &str) {
        let before = self.track_count();
        self.run(Command::AddTrack {
            patch: patch.to_string(),
        });
        if self.track_count() > before {
            self.typing = None;
            self.cursor = (before, 0);
            self.clamp_cursor();
        }
    }

    /// Renames track `track`. Returns why it can't, or `None`.
    fn rename_track(&mut self, track: usize, name: &str) -> Option<String> {
        let pattern = self.pattern()?;
        if pattern.tracks.get(track)?.name == name {
            return None;
        }
        if let Some(problem) = pattern_doc::track_name_problem(pattern, track, name) {
            return Some(problem);
        }
        self.run(Command::RenameTrack {
            track,
            name: name.to_string(),
        });
        None
    }

    /// Removes track `track`. Mute and solo start over: they're by column.
    fn remove_track(&mut self, track: usize) {
        let before = self.track_count();
        self.run(Command::RemoveTrack { track });
        if self.track_count() < before {
            self.clear_mutes();
            self.clamp_cursor();
        }
    }

    /// Links track `track` to `patch`.
    fn set_patch(&mut self, track: usize, patch: &str) {
        self.run(Command::SetPatch {
            track,
            patch: patch.to_string(),
        });
    }

    /// Asks the tools window to open track `track`'s patch in the Instrument
    /// editor.
    fn open_patch(&mut self, track: usize) {
        self.open_patch = self
            .pattern()
            .and_then(|p| p.tracks.get(track))
            .map(|t| t.patch.clone());
    }

    /// The patch "open in Instrument editor" asked for, once.
    pub(super) fn take_open_patch(&mut self) -> Option<String> {
        self.open_patch.take()
    }

    /// The patch editor renamed patch `old` to `new`, rewriting the links
    /// in pattern files `rewritten`. When the open pattern is one of them,
    /// its links are rewritten the same way, its undo history included,
    /// so it stays open with its undo and never writes the old link back.
    pub(super) fn patch_renamed(&mut self, old: &str, new: &str, rewritten: &[String]) {
        for name in rewritten {
            self.files.rewritten_on_disk(
                name,
                Command::RewriteInstrumentLink {
                    old: old.to_string(),
                    new: new.to_string(),
                },
            );
        }
    }

    /// `F1`–`F8`: the cursor jumps to track `track`, keeping its row.
    fn select_track(&mut self, track: usize) {
        if track < self.track_count() {
            self.typing = None;
            self.cursor.0 = track;
            self.clamp_cursor();
        }
    }

    /// Whether track `track` sounds in the preview: when any track is
    /// soloed, only the soloed ones; else every track not muted.
    fn audible(&self, track: usize) -> bool {
        if self.soloed.contains(&true) {
            self.soloed.get(track) == Some(&true)
        } else {
            self.muted.get(track) != Some(&true)
        }
    }

    fn toggle_mute(&mut self, track: usize) {
        if track < self.track_count() {
            self.muted[track] = !self.muted[track];
            self.apply_mutes();
        }
    }

    fn toggle_solo(&mut self, track: usize) {
        if track < self.track_count() {
            self.soloed[track] = !self.soloed[track];
            self.apply_mutes();
        }
    }

    fn clear_mutes(&mut self) {
        self.muted = [false; pattern_doc::MAX_TRACKS];
        self.soloed = [false; pattern_doc::MAX_TRACKS];
    }
}

/// The file stems of every `*.lua` file in `dir`, sorted. A missing folder
/// has none.
fn file_names(dir: &Path) -> Vec<String> {
    patch_rename::lua_files(dir)
        .into_iter()
        .map(|(stem, _)| stem)
        .collect()
}

fn track_lens(pattern: &Pattern) -> Vec<usize> {
    pattern.tracks.iter().map(|t| t.steps.len()).collect()
}

/// A note as the grid shows it: three characters, a natural with a dash
/// (`C-4`), a sharp with its `#` (`C#4`).
fn grid_note(midi: i32) -> String {
    let name = pattern_doc::note_name(midi);
    if name.as_bytes().get(1) == Some(&b'#') {
        name
    } else {
        format!("{}-{}", &name[..1], &name[1..])
    }
}

/// A step's volume as the grid's volume column shows it: `80` for 0.8.
/// A bare note shows `100`, the patch's level it plays at (ADR 0020); a
/// bare tie (and a rest) `--`.
fn grid_volume(step: Step) -> String {
    match step.plays_volume() {
        Some(v) => format!("{:.0}", (v * 100.0).clamp(0.0, 100.0)),
        None => "--".into(),
    }
}

/// Follows the preview. Runs every frame, whichever tab shows; the mixer
/// keeps the pattern's time (ADR 0017).
pub(super) fn tick(state: &mut State) {
    reload_patches(state);
    let Some(p) = &state.playing else { return };
    let ended = crate::pattern_registry::poll();
    if ended.contains(&p.id()) {
        state.playing = None;
    }
}

/// Re-reads the linked patches whose files changed (a save in the patch
/// editor, or a hand edit) and swaps them into the playing preview, so the
/// next note sounds the new patch. A patch that stops loading keeps its
/// last good sound while playing and is marked on its track headers.
fn reload_patches(state: &mut State) {
    let (Some(dir), Some(pattern)) = (&state.patches_dir, state.pattern()) else {
        return;
    };
    let tracks: Vec<(String, String)> = pattern
        .tracks
        .iter()
        .map(|t| (t.name.clone(), t.patch.clone()))
        .collect();
    let reloaded = state
        .patches
        .refresh(dir, tracks.iter().map(|(_, patch)| patch.as_str()));
    let Some(handle) = state.playing else { return };
    for (patch, opts) in reloaded {
        for (track, _) in tracks.iter().filter(|(_, p)| *p == patch) {
            crate::pattern_registry::set_track_patch(handle, track, opts);
        }
    }
}

pub(super) fn handle_input(rl: &mut RaylibHandle, state: &mut State, dt: f32) -> Option<String> {
    let n = state.files.names().len() as i32;
    if n > 0 {
        let at = state.files.picked().map_or(0, |i| i as i32);
        let step = i32::from(rl.is_key_pressed(KeyboardKey::KEY_PAGE_DOWN))
            - i32::from(rl.is_key_pressed(KeyboardKey::KEY_PAGE_UP));
        if step != 0 {
            state.files.pick(Some((at + step).rem_euclid(n) as usize));
        }
    }
    state.tick_delete(dt);
    state.sync(dt);
    // The picker's open list sits over the grid: clicks there are its.
    if state.picker_open {
        return state.toast.take();
    }
    if state.naming.is_some() {
        return type_name(rl, state).or_else(|| state.toast.take());
    }
    if state.menu.is_some() {
        menu_input(rl, state);
        return state.toast.take();
    }
    // A knob's text box takes the keys while it's open.
    if state.entry.is_some() {
        return state.toast.take();
    }
    knob_input(rl, state);
    let mouse = rl.get_mouse_position();
    if rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT)
        && !state.click_header(mouse)
        && slide_toggle_rect().check_collision_point_rec(mouse)
    {
        state.toggle_slide();
    }

    let ctrl = rl.is_key_down(KeyboardKey::KEY_LEFT_CONTROL)
        || rl.is_key_down(KeyboardKey::KEY_RIGHT_CONTROL);
    let shift =
        rl.is_key_down(KeyboardKey::KEY_LEFT_SHIFT) || rl.is_key_down(KeyboardKey::KEY_RIGHT_SHIFT);
    track_input(rl, state, ctrl, shift);
    if rl.is_key_pressed(KeyboardKey::KEY_ESCAPE) {
        state.press(Key::ToggleEdit);
    }
    if ctrl && rl.is_key_pressed(KeyboardKey::KEY_Z) {
        state.press(if shift { Key::Redo } else { Key::Undo });
    }
    if ctrl && rl.is_key_pressed(KeyboardKey::KEY_E) {
        state.press(Key::SetEnd);
    }
    if ctrl && rl.is_key_pressed(KeyboardKey::KEY_C) {
        state.press(Key::Copy);
    }
    if ctrl && rl.is_key_pressed(KeyboardKey::KEY_V) {
        state.press(Key::Paste);
    }
    if ctrl && rl.is_key_pressed(KeyboardKey::KEY_I) {
        state.press(Key::Interpolate);
    }
    if ctrl && rl.is_key_pressed(KeyboardKey::KEY_A) {
        state.press(Key::SelectAll);
    }
    cursor_input(rl, state, ctrl, shift);
    let toast = edit_input(rl, state, ctrl);

    if rl.is_key_pressed(KeyboardKey::KEY_SPACE) {
        let msg = if ctrl {
            state.play_loop()
        } else if shift {
            state.play(state.cursor.1)
        } else if state.playing.is_some() {
            state.stop();
            None
        } else {
            state.play(0)
        };
        if msg.is_some() {
            return msg;
        }
    }
    toast.or_else(|| state.toast.take())
}

/// How far right of a header knob's centre its label and value start.
const KNOB_LABEL_DX: f32 = 26.0;
/// The centre of header knob `i`, in `Knob::HEADER` order.
fn knob_center(i: usize) -> Vector2 {
    toolbar().knobs[i]
}

/// The centre of the Step panel's step volume knob.
fn step_knob_center() -> Vector2 {
    Vector2::new(STEP_X + 24.0, TRACK_HEADER_Y + 56.0)
}

/// The Step panel's slide toggle, under the step volume readout.
fn slide_toggle_rect() -> Rectangle {
    Rectangle::new(STEP_X + 52.0, TRACK_HEADER_Y + 68.0, 110.0, 24.0)
}

/// Drag, wheel, right-click and double-click on the header knobs and the
/// Step panel's.
fn knob_input(rl: &RaylibHandle, state: &mut State) {
    let layout: Vec<(Knob, Vector2)> = Knob::HEADER
        .into_iter()
        .enumerate()
        .map(|(i, k)| (k, knob_center(i)))
        .chain([(Knob::StepVolume, step_knob_center())])
        .collect();
    for (knob, action) in state.knobs.update(rl, &layout, KNOB_RADIUS) {
        state.knob(knob, action);
    }
}

/// The digit keys, top row and keypad, by the digit they type.
const DIGIT_KEYS: [(KeyboardKey, u8); 20] = [
    (KeyboardKey::KEY_ZERO, 0),
    (KeyboardKey::KEY_ONE, 1),
    (KeyboardKey::KEY_TWO, 2),
    (KeyboardKey::KEY_THREE, 3),
    (KeyboardKey::KEY_FOUR, 4),
    (KeyboardKey::KEY_FIVE, 5),
    (KeyboardKey::KEY_SIX, 6),
    (KeyboardKey::KEY_SEVEN, 7),
    (KeyboardKey::KEY_EIGHT, 8),
    (KeyboardKey::KEY_NINE, 9),
    (KeyboardKey::KEY_KP_0, 0),
    (KeyboardKey::KEY_KP_1, 1),
    (KeyboardKey::KEY_KP_2, 2),
    (KeyboardKey::KEY_KP_3, 3),
    (KeyboardKey::KEY_KP_4, 4),
    (KeyboardKey::KEY_KP_5, 5),
    (KeyboardKey::KEY_KP_6, 6),
    (KeyboardKey::KEY_KP_7, 7),
    (KeyboardKey::KEY_KP_8, 8),
    (KeyboardKey::KEY_KP_9, 9),
];

/// The piano (audition, and a note in edit mode), `[` / `]` for its
/// octave (as in the instrument editor), `Backspace` for a rest and the
/// backtick for a tie. On the volume part the digits type the step's
/// volume instead, and no key plays the piano. Ctrl leaves the keys to
/// shortcuts (Ctrl+Z).
fn edit_input(rl: &RaylibHandle, state: &mut State, ctrl: bool) -> Option<String> {
    state.piano_voices.retain(|&(key, id)| {
        let held = rl.is_key_down(key);
        if !held {
            audition::note_off(id);
        }
        held
    });
    if ctrl {
        return None;
    }
    if rl.is_key_pressed(piano::OCTAVE_DOWN) {
        state.piano.shift(-1);
    }
    if rl.is_key_pressed(piano::OCTAVE_UP) {
        state.piano.shift(1);
    }
    let pressed = |key| rl.is_key_pressed(key) || rl.is_key_pressed_repeat(key);
    if pressed(KeyboardKey::KEY_BACKSPACE) {
        state.press(Key::Rest);
    }
    if pressed(KeyboardKey::KEY_GRAVE) {
        state.press(Key::Tie);
    }
    if rl.is_key_pressed(KeyboardKey::KEY_SLASH) {
        state.press(Key::Slide);
    }
    if pressed(KeyboardKey::KEY_ENTER) || pressed(KeyboardKey::KEY_KP_ENTER) {
        state.press(Key::Insert);
    }
    if pressed(KeyboardKey::KEY_DELETE) {
        state.press(Key::Delete);
    }
    match state.part {
        CursorPart::Note => {}
        CursorPart::Volume => {
            for (key, digit) in DIGIT_KEYS {
                if rl.is_key_pressed(key) {
                    state.press(Key::Digit(digit));
                }
            }
            return None;
        }
        CursorPart::CommandType => {
            for letter in b'A'..=b'Z' {
                if rl.is_key_pressed(letter_key(letter)) {
                    state.press(Key::Letter(letter));
                }
            }
            return None;
        }
        CursorPart::CommandValue => {
            for (key, digit) in DIGIT_KEYS {
                if rl.is_key_pressed(key) {
                    state.press(Key::Hex(digit));
                }
            }
            for letter in b'A'..=b'F' {
                if rl.is_key_pressed(letter_key(letter)) {
                    state.press(Key::Hex(letter - b'A' + 10));
                }
            }
            return None;
        }
    }
    let mut toast = None;
    for key in piano::KEYS {
        if rl.is_key_pressed(key)
            && let Some(midi) = state.piano.note(key)
        {
            toast = toast.or(state.audition(key, midi));
            state.press(Key::Piano(midi));
        }
    }
    toast
}

/// The key of upper-case ASCII letter `letter`.
fn letter_key(letter: u8) -> KeyboardKey {
    use KeyboardKey::*;
    const LETTERS: [KeyboardKey; 26] = [
        KEY_A, KEY_B, KEY_C, KEY_D, KEY_E, KEY_F, KEY_G, KEY_H, KEY_I, KEY_J, KEY_K, KEY_L, KEY_M,
        KEY_N, KEY_O, KEY_P, KEY_Q, KEY_R, KEY_S, KEY_T, KEY_U, KEY_V, KEY_W, KEY_X, KEY_Y, KEY_Z,
    ];
    LETTERS[usize::from(letter - b'A')]
}

const F_KEYS: [KeyboardKey; pattern_doc::MAX_TRACKS] = [
    KeyboardKey::KEY_F1,
    KeyboardKey::KEY_F2,
    KeyboardKey::KEY_F3,
    KeyboardKey::KEY_F4,
    KeyboardKey::KEY_F5,
    KeyboardKey::KEY_F6,
    KeyboardKey::KEY_F7,
    KeyboardKey::KEY_F8,
];

/// The empty pattern's patch list sits under this.
fn first_track_anchor() -> Rectangle {
    Rectangle::new(PANEL_X + 10.0, TRACK_HEADER_Y, 180.0, 26.0)
}

/// Patterns and tracks: `Ctrl+N` a new pattern, `Ctrl+R` renames it,
/// `F1`–`F8` jump to a track (`Shift` mutes it, `Ctrl` solos it), and the
/// track headers' parts take clicks.
fn track_input(rl: &RaylibHandle, state: &mut State, ctrl: bool, shift: bool) {
    if ctrl && rl.is_key_pressed(KeyboardKey::KEY_N) {
        state.toast = Some(state.create_pattern());
    }
    if ctrl
        && rl.is_key_pressed(KeyboardKey::KEY_R)
        && let Some(name) = state.files.open_name()
    {
        state.naming = Some((Naming::Pattern, name.to_string()));
    }
    for (i, key) in F_KEYS.into_iter().enumerate() {
        if rl.is_key_pressed(key) {
            if shift {
                state.toggle_mute(i);
            } else if ctrl {
                state.toggle_solo(i);
            } else {
                state.select_track(i);
            }
        }
    }
    if !rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT) {
        return;
    }
    let Some(tracks) = state.pattern().map(|p| p.tracks.len()) else {
        return;
    };
    let mouse = rl.get_mouse_position();
    if tracks == 0 {
        let patches = state.patch_names();
        if let Some(i) = track_header::menu_item_at(first_track_anchor(), patches.len(), mouse) {
            state.add_track(&patches[i]);
        }
        return;
    }
    if tracks < pattern_doc::MAX_TRACKS
        && track_header::add_rect(tracks).check_collision_point_rec(mouse)
    {
        state.menu = Some(Menu::AddTrack);
        return;
    }
    use track_header::Part;
    match track_header::part_at(mouse, tracks) {
        Some((t, Part::Name)) => {
            let name = state.pattern().map(|p| p.tracks[t].name.clone());
            state.naming = name.map(|n| (Naming::Track(t), n));
        }
        Some((t, Part::Mute)) => state.toggle_mute(t),
        Some((t, Part::Solo)) => state.toggle_solo(t),
        Some((t, Part::Instrument)) => state.menu = Some(Menu::SetPatch(t)),
        Some((t, Part::Open)) => state.open_patch(t),
        Some((t, Part::Remove)) => state.remove_track(t),
        None => {}
    }
}

/// Where the open patch menu hangs from.
fn menu_anchor(state: &State, menu: Menu) -> Rectangle {
    match menu {
        Menu::AddTrack => track_header::add_rect(state.track_count()),
        Menu::SetPatch(t) => track_header::rect(t, track_header::Part::Instrument),
    }
}

/// While the patch menu is open: a click on a patch picks it, any other
/// click or `Esc` closes the menu.
fn menu_input(rl: &RaylibHandle, state: &mut State) {
    let Some(menu) = state.menu else { return };
    if rl.is_key_pressed(KeyboardKey::KEY_ESCAPE) {
        state.menu = None;
        return;
    }
    if !rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT) {
        return;
    }
    state.menu = None;
    let patches = state.patch_names();
    let anchor = menu_anchor(state, menu);
    let Some(i) = track_header::menu_item_at(anchor, patches.len(), rl.get_mouse_position()) else {
        return;
    };
    match menu {
        Menu::AddTrack => state.add_track(&patches[i]),
        Menu::SetPatch(t) => state.set_patch(t, &patches[i]),
    }
}

/// Edits the name being typed: `Enter` renames, `Esc` cancels. A name
/// that's refused stays open to be fixed, with the reason as the toast.
fn type_name(rl: &mut RaylibHandle, state: &mut State) -> Option<String> {
    let (target, typed) = state.naming.as_mut()?;
    while let Some(c) = rl.get_char_pressed() {
        if target.takes(c) {
            typed.push(c);
        }
    }
    if rl.is_key_pressed(KeyboardKey::KEY_BACKSPACE)
        || rl.is_key_pressed_repeat(KeyboardKey::KEY_BACKSPACE)
    {
        typed.pop();
    }
    if rl.is_key_pressed(KeyboardKey::KEY_ESCAPE) {
        state.naming = None;
        return None;
    }
    if !rl.is_key_pressed(KeyboardKey::KEY_ENTER) && !rl.is_key_pressed(KeyboardKey::KEY_KP_ENTER) {
        return None;
    }
    let (target, typed) = (*target, typed.clone());
    let problem = match target {
        Naming::Pattern => state.rename_pattern(&typed),
        Naming::Track(t) => state.rename_track(t, &typed),
    };
    if problem.is_none() {
        state.naming = None;
    }
    problem
}

/// Arrows move the cursor a step, or to the next part (a track's note,
/// its volume, the next track's note); a click on a cell puts it on the
/// part under the pointer. With Shift, either extends the selection; a drag selects from
/// the pressed cell to the one under the mouse.
fn cursor_input(rl: &RaylibHandle, state: &mut State, ctrl: bool, shift: bool) {
    let Some(lens) = state.pattern().map(track_lens) else {
        return;
    };
    if lens.is_empty() {
        return;
    }
    let pressed = |key| rl.is_key_pressed(key) || rl.is_key_pressed_repeat(key);
    let arrow = |key, delta: isize| if pressed(key) { delta } else { 0 };
    let across = arrow(KeyboardKey::KEY_RIGHT, 1) + arrow(KeyboardKey::KEY_LEFT, -1);
    let rows = arrow(KeyboardKey::KEY_DOWN, 1) + arrow(KeyboardKey::KEY_UP, -1);
    if ctrl {
        // Left/Right are the small step, Up/Down the large one (Up adds).
        let (fine, coarse) = (across as i32, -(rows as i32));
        if (fine, coarse) != (0, 0) {
            state.press(Key::Nudge { fine, coarse });
        }
    } else if (across, rows) != (0, 0) {
        state.step_cursor(across, rows, shift);
    }
    let mouse = rl.get_mouse_position();
    // Every row the grid shows takes a click, past a track's end too.
    let rows = grid_rows(&lens, state.cursor.1);
    let reach = vec![rows; lens.len()];
    if rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT)
        && let Some(cell) = GRID.cell_at(mouse, state.first_row, &reach)
    {
        let rect = GRID.cell_rect(cell.0, cell.1, state.first_row);
        let part = part_at(rect, mouse, state.shows_command(cell));
        state.press_cell(cell, part, shift);
    } else if rl.is_mouse_button_down(MouseButton::MOUSE_BUTTON_LEFT) {
        state.drag_to(GRID.cell_at_clamped(mouse, state.first_row, lens.len(), rows));
    } else {
        state.release_drag();
    }
    // The wheel scrolls the grid; over the header it turns the knobs.
    let wheel = rl.get_mouse_wheel_move();
    if wheel != 0.0 && rl.get_mouse_position().y >= TRACK_HEADER_Y {
        let rows = grid_rows(&lens, state.cursor.1);
        let most = rows.saturating_sub(GRID.rows_visible);
        let scrolled = state.first_row as f32 - wheel.signum() * 3.0;
        state.first_row = (scrolled.max(0.0) as usize).min(most);
    }
}

/// The empty rows the grid shows past the longest track's end, so a
/// click there can move the cursor for `Ctrl+E` to lengthen a track.
const ROWS_PAST_END: usize = 16;

/// The rows the grid shows: [`ROWS_PAST_END`] past the longest track's
/// end, and down to the cursor, but no further than a track can go.
fn grid_rows(lens: &[usize], cursor_row: usize) -> usize {
    let longest = lens.iter().copied().max().unwrap_or(0);
    (longest + ROWS_PAST_END)
        .max(cursor_row + 1)
        .min(pattern_doc::MAX_ROWS)
}

/// Opens a pattern picked with the mouse during [`draw`], creates one
/// when a New pattern button was clicked, or deletes the open one.
pub(super) fn after_draw(state: &mut State) {
    if std::mem::take(&mut state.new_pattern_clicked) {
        state.toast = Some(state.create_pattern());
    }
    state.sync(0.0);
}

pub(super) fn draw(d: &mut RaylibDrawHandle, font: &Font, state: &mut State) {
    draw_tab(d, font, state);
    if state.files.dir().is_none() || state.files.names().is_empty() {
        return;
    }
    // While the pattern is renamed (Ctrl+R), the typed name takes the
    // picker's place.
    match &state.naming {
        Some((Naming::Pattern, typed)) => draw_name_box(d, font, typed),
        // Last, so its open list covers the grid.
        _ => draw_picker(d, state),
    }
}

/// The new name being typed for the pattern, in the picker's place.
fn draw_name_box(d: &mut RaylibDrawHandle, font: &Font, typed: &str) {
    let bar = toolbar();
    let r = Rectangle::new(
        bar.picker.x,
        bar.picker.y,
        bar.delete.x + bar.delete.width - bar.picker.x,
        bar.picker.height,
    );
    d.draw_rectangle_rec(r, theme::SURFACE_HIGH);
    d.draw_rectangle_lines_ex(r, 2.0, theme::ACCENT);
    // Monogram's glyphs are half the text size wide; the end of a long
    // name stays in view.
    let fits = ((r.width - 16.0) / (SMALL / 2.0)) as usize;
    let shown = format!("{typed}_");
    let skip = shown.chars().count().saturating_sub(fits);
    let shown: String = shown.chars().skip(skip).collect();
    text(d, font, &shown, r.x + 8.0, r.y + 4.0, theme::TEXT);
}

/// The pattern picker, a dropdown of the files in `patterns/`, outlined
/// red when the open file isn't being saved.
fn draw_picker(d: &mut RaylibDrawHandle, state: &mut State) {
    let picker = toolbar().picker;
    let mut active = state.files.picked().map_or(0, |i| i as i32);
    if d.gui_dropdown_box(
        picker,
        &state.files.names().join(";"),
        &mut active,
        state.picker_open,
    ) {
        state.picker_open = !state.picker_open;
    }
    state.files.pick(usize::try_from(active).ok());
    // A file the editor isn't saving (read-only, or a failed write).
    if !state.picker_open && state.file_mark().is_some() {
        d.draw_rectangle_lines_ex(picker, 2.0, theme::DANGER);
    }
}

fn draw_tab(d: &mut RaylibDrawHandle, font: &Font, state: &mut State) {
    d.gui_panel(
        Rectangle::new(PANEL_X, PANEL_Y, PANEL_W, PANEL_H),
        "Patterns",
    );
    let x = PANEL_X + 10.0;
    if state.files.dir().is_none() {
        text(
            d,
            font,
            "no project. Run `nekomata tools path/to/project`.",
            x,
            HEADER_Y,
            theme::TEXT_DIM,
        );
        return;
    }
    if state.files.names().is_empty() {
        text(
            d,
            font,
            "no patterns yet: pattern files live in patterns/*.lua",
            x,
            HEADER_Y,
            theme::TEXT_MUTED,
        );
        if d.gui_button(
            Rectangle::new(x, HEADER_Y + 36.0, 180.0, 32.0),
            "New pattern",
        ) {
            state.new_pattern_clicked = true;
        }
        return;
    }

    draw_header(d, font, state);

    let Some(opened) = state.files.opened() else {
        return;
    };
    match opened {
        Err(read_only) => {
            let y = TRACK_HEADER_Y;
            text(
                d,
                font,
                "read-only: this file isn't plain pattern data.",
                x,
                y,
                theme::DANGER,
            );
            text(d, font, &read_only.reason, x, y + 26.0, theme::DANGER);
        }
        Ok(doc) if doc.pattern().tracks.is_empty() => {
            text(
                d,
                font,
                "no tracks yet: pick the first track's patch",
                x,
                TRACK_HEADER_Y,
                theme::TEXT_MUTED,
            );
            draw_patch_items(d, font, &state.patch_names(), first_track_anchor(), None);
        }
        Ok(doc) => {
            let pattern = doc.pattern().clone();
            draw_grid(d, font, state, &pattern);
            draw_step_panel(d, font, state, &pattern);
            draw_track_keys(d, font);
        }
    }

    let hint = match (state.editing, state.can_play) {
        (true, _) => HINT_EDIT,
        (false, true) => HINT_PLAY,
        (false, false) => HINT_SILENT,
    };
    let hint = if state.naming.is_some() {
        "type the new name   enter: rename   esc: cancel"
    } else if state.menu.is_some() {
        "click a patch to link it   esc: close"
    } else {
        hint
    };
    text(d, font, hint, x, HINT_Y, theme::TEXT_MUTED);
    if let Some(menu) = state.menu {
        let current = match menu {
            Menu::SetPatch(t) => state.pattern().and_then(|p| p.tracks.get(t)),
            Menu::AddTrack => None,
        }
        .map(|t| t.patch.clone());
        let anchor = menu_anchor(state, menu);
        draw_patch_items(d, font, &state.patch_names(), anchor, current.as_deref());
    }
}

/// The patch menu's items under `anchor`, `current` (the linked patch)
/// marked. No patches: a line saying so.
fn draw_patch_items(
    d: &mut RaylibDrawHandle,
    font: &Font,
    patches: &[String],
    anchor: Rectangle,
    current: Option<&str>,
) {
    if patches.is_empty() {
        let r = track_header::menu_item_rect(anchor, 0);
        d.draw_rectangle_rec(r, theme::SURFACE_HIGH);
        text(
            d,
            font,
            "no instruments: make one in Instruments",
            r.x + 4.0,
            r.y,
            theme::TEXT_MUTED,
        );
        return;
    }
    let mouse = d.get_mouse_position();
    for (i, patch) in patches.iter().enumerate() {
        let r = track_header::menu_item_rect(anchor, i);
        let hovered = r.check_collision_point_rec(mouse);
        let fill = if hovered {
            theme::SELECTION
        } else {
            theme::SURFACE_HIGH
        };
        d.draw_rectangle_rec(r, fill);
        // Dark ink on the selection fill; the linked patch in the accent.
        let color = if hovered {
            theme::ON_SELECTION
        } else if current == Some(patch.as_str()) {
            theme::ACCENT
        } else {
            theme::TEXT
        };
        text(d, font, &clip(patch, 14), r.x + 4.0, r.y, color);
    }
}

/// One track's header: number and name (or the name being typed), M and
/// S, the linked patch (red when it doesn't load), `^` and `x`.
fn draw_track_header(
    d: &mut RaylibDrawHandle,
    font: &Font,
    state: &State,
    t: usize,
    track: &pattern_doc::Track,
) {
    use track_header::{Part, rect};
    let name = rect(t, Part::Name);
    d.draw_rectangle_rec(
        Rectangle::new(name.x, TRACK_HEADER_Y, GRID.col_w - 4.0, TRACK_HEADER_H),
        theme::SURFACE_HIGH,
    );
    let hover = |d: &RaylibDrawHandle, r: Rectangle| hovered(d, state, r);
    if hover(d, name) {
        d.draw_rectangle_rec(name, theme::BORDER);
    }
    match &state.naming {
        Some((Naming::Track(n), typed)) if *n == t => {
            let typed = format!("{typed}_");
            text(d, font, &typed, name.x + 2.0, name.y - 2.0, theme::ACCENT);
        }
        _ => {
            let color = if state.audible(t) {
                theme::TEXT
            } else {
                theme::TEXT_MUTED
            };
            let label = clip(&format!("{} {}", t + 1, track.name), 6);
            text(d, font, &label, name.x + 2.0, name.y - 2.0, color);
        }
    }
    for (part, label, on, lit) in [
        (Part::Mute, "M", state.muted[t], theme::DANGER),
        (Part::Solo, "S", state.soloed[t], theme::ACCENT),
    ] {
        let r = rect(t, part);
        let over = hover(d, r);
        if on {
            d.draw_rectangle_rec(r, lit);
            if over {
                d.draw_rectangle_lines_ex(r, 1.0, theme::TEXT);
            }
        } else {
            draw_control(d, r, over);
        }
        let ink = match (on, over) {
            (true, _) => theme::ON_ACCENT,
            (false, true) => theme::TEXT,
            (false, false) => theme::TEXT_DIM,
        };
        text(d, font, label, r.x + 2.0, r.y - 2.0, ink);
    }
    let patch = rect(t, Part::Instrument);
    let over = hover(d, patch);
    let (label, color) = if state.patches.error(&track.patch).is_some() {
        (format!("!{}", track.patch), theme::DANGER)
    } else if over {
        (track.patch.clone(), theme::TEXT)
    } else {
        (track.patch.clone(), theme::TEXT_DIM)
    };
    draw_control(d, patch, over);
    text(
        d,
        font,
        &clip(&label, 6),
        patch.x + 2.0,
        patch.y - 2.0,
        color,
    );
    for (part, label) in [(Part::Open, "^"), (Part::Remove, "x")] {
        let r = rect(t, part);
        let over = hover(d, r);
        draw_control(d, r, over);
        let ink = if over { theme::TEXT } else { theme::TEXT_DIM };
        text(d, font, label, r.x + 2.0, r.y - 2.0, ink);
    }
}

/// How a toolbar button reads.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Look {
    /// A plain button, as raygui draws one.
    Plain,
    /// Switched on (LOOP, a playing preview): the accent fill.
    On,
    /// Edit mode, or a delete waiting for its second click.
    Danger,
}

/// A toolbar button in the tools window's raygui style: a surface fill,
/// a border that turns accent under the mouse, its label centred.
fn draw_button(
    d: &mut RaylibDrawHandle,
    font: &Font,
    r: Rectangle,
    label: &str,
    look: Look,
    hovered: bool,
) {
    let (fill, border, ink) = match look {
        Look::Plain => (theme::SURFACE, theme::BORDER, theme::TEXT),
        Look::On => (theme::ACCENT, theme::ACCENT, theme::ON_ACCENT),
        Look::Danger => (theme::DANGER, theme::DANGER, theme::ON_ACCENT),
    };
    let border = match (hovered, look) {
        (true, Look::Plain) => theme::ACCENT,
        (true, Look::On | Look::Danger) => theme::TEXT,
        _ => border,
    };
    d.draw_rectangle_rec(r, fill);
    d.draw_rectangle_lines_ex(r, 1.0, border);
    let w = label.chars().count() as f32 * SMALL / 2.0;
    text(
        d,
        font,
        label,
        r.x + ((r.width - w) / 2.0).round(),
        r.y + ((r.height - SMALL) / 2.0).round(),
        ink,
    );
}

/// Whether the mouse is over header control `r`, and nothing (the patch
/// menu, the pattern picker's list) is open over it.
fn hovered(d: &RaylibDrawHandle, state: &State, r: Rectangle) -> bool {
    state.menu.is_none()
        && !state.picker_open
        && r.check_collision_point_rec(d.get_mouse_position())
}

/// A header control's frame: filled, with a brighter border, while the
/// mouse is over it.
fn draw_control(d: &mut RaylibDrawHandle, r: Rectangle, hovered: bool) {
    if hovered {
        d.draw_rectangle_rec(r, theme::BORDER);
        d.draw_rectangle_lines_ex(r, 1.0, theme::TEXT_DIM);
    } else {
        d.draw_rectangle_lines_ex(r, 1.0, theme::BORDER);
    }
}

/// The `+` slot right of the last track, while a track can be added.
fn draw_add_track(d: &mut RaylibDrawHandle, font: &Font, state: &State, tracks: usize) {
    if tracks >= pattern_doc::MAX_TRACKS {
        return;
    }
    let r = track_header::add_rect(tracks);
    let over = hovered(d, state, r);
    draw_control(d, r, over);
    let ink = if over { theme::TEXT } else { theme::TEXT_DIM };
    text(d, font, "+", r.x + 9.0, r.y + 12.0, ink);
}

/// The hint line under the grid, by mode: the keys used most. The rest
/// are in the Step panel's [`KEY_REFERENCE`].
const HINT_EDIT: &str = "esc: play  bksp: rest  `: tie  /: slide  enter: ins  del: del  ctrl+arrows: change  ctrl+z: undo";
const HINT_PLAY: &str =
    "esc: edit  shift+arrows: select  space: play  shift+space: from cursor  ctrl+z: undo";
const HINT_SILENT: &str =
    "esc: edit  arrows/click: cursor  PgUp/Dn: pattern  ctrl+z: undo  (no audio)";

/// The shortcuts at the foot of the Step panel, one per line so each
/// fits its width.
const KEY_REFERENCE: [&str; 11] = [
    "F1-F8: track",
    "shift+F1-8: mute",
    "ctrl+F1-8: solo",
    "ctrl+a: select all",
    "ctrl+c/v: copy/paste",
    "ctrl+e: track end",
    "ctrl+i: ramp vol/cmd",
    "ctrl+space: loop sel",
    "ctrl+n/r: new/rename",
    "ctrl+shift+z: redo",
    "[ ]: piano octave",
];

/// The height of a key reference line.
const KEY_LINE_H: f32 = 24.0;

/// The shortcuts, at the foot of the Step panel.
fn draw_track_keys(d: &mut RaylibDrawHandle, font: &Font) {
    let mut y = HINT_Y - 18.0 - KEY_LINE_H * KEY_REFERENCE.len() as f32;
    for line in KEY_REFERENCE {
        text(d, font, line, STEP_X, y, theme::TEXT_MUTED);
        y += KEY_LINE_H;
    }
}

fn text(d: &mut RaylibDrawHandle, font: &Font, s: &str, x: f32, y: f32, color: Color) {
    d.draw_text_ex(font, s, Vector2::new(x, y), SMALL, 0.0, color);
}

/// The toolbar: `+` and `x` beside the picker (drawn last, over the
/// grid), the mode button, the octave knob, the pattern's options and
/// the editor's settings, split by dividers.
fn draw_header(d: &mut RaylibDrawHandle, font: &Font, state: &mut State) {
    if !state.files.is_open() {
        return;
    }
    let bar = toolbar();
    let row = |x: f32| {
        (
            Vector2::new(x, bar.mode.y),
            Vector2::new(x, bar.mode.y + bar.mode.height),
        )
    };
    for x in bar.dividers {
        let (top, bottom) = row(x);
        d.draw_line_ex(top, bottom, 1.0, theme::BORDER);
    }
    let over = |d: &RaylibDrawHandle, r: Rectangle| hovered(d, state, r);

    let delete = if state.delete.is_armed() { "?" } else { "x" };
    let delete_look = if state.delete.is_armed() {
        Look::Danger
    } else {
        Look::Plain
    };
    draw_button(d, font, bar.new, "+", Look::Plain, over(d, bar.new));
    draw_button(
        d,
        font,
        bar.delete,
        delete,
        delete_look,
        over(d, bar.delete),
    );

    // The mode: EDIT in red, PLAY lit while the preview plays.
    let (mode, look) = if state.editing {
        ("EDIT", Look::Danger)
    } else if state.playing.is_some() {
        ("PLAY", Look::On)
    } else {
        ("PLAY", Look::Plain)
    };
    draw_button(d, font, bar.mode, mode, look, over(d, bar.mode));

    let Some(pattern_looping) = state.pattern().map(|p| p.looping) else {
        return;
    };
    for (i, knob) in Knob::HEADER.into_iter().enumerate() {
        let Some(value) = state.knob_value(knob) else {
            continue;
        };
        let center = bar.knobs[i];
        let n = knob.scale().to_n(value);
        let selected = state.knobs.dragging() == Some(knob);
        encoder::draw(d, center, KNOB_RADIUS, n, theme::ACCENT, true, selected);
        let kx = center.x + KNOB_LABEL_DX;
        text(d, font, knob.label(), kx, KNOB_Y - 24.0, theme::TEXT_MUTED);
        text(d, font, &knob.format(value), kx, KNOB_Y - 2.0, theme::TEXT);
    }
    let look = if pattern_looping {
        Look::On
    } else {
        Look::Plain
    };
    draw_button(d, font, bar.looping, "LOOP", look, over(d, bar.looping));

    if let Some(entry) = &mut state.entry {
        let i = Knob::HEADER
            .iter()
            .position(|k| *k == entry.key)
            .unwrap_or(0);
        // The Step panel's box sits right of its knob, inside the panel.
        let (c, left) = match entry.key {
            Knob::StepVolume => (step_knob_center(), KNOB_RADIUS),
            _ => (knob_center(i), 44.0),
        };
        let bounds = Rectangle::new(c.x - left, c.y + KNOB_RADIUS + 4.0, 88.0, 30.0);
        match entry.draw(d, bounds) {
            None => {}
            Some(Entry::Cancel) => state.entry = None,
            Some(Entry::Commit(typed)) => {
                let knob = entry.key;
                state.type_knob(knob, &typed);
            }
        }
    }
}

/// Track headers, the row gutter, the steps, beat lines, the cursor and
/// the playhead.
fn draw_grid(d: &mut RaylibDrawHandle, font: &Font, state: &State, pattern: &Pattern) {
    let rows = grid_rows(&track_lens(pattern), state.cursor.1);
    let shown = state.first_row..(state.first_row + GRID.rows_visible).min(rows);
    let selection = state.selection();
    let grid_w = GRID.gutter + GRID.col_w * pattern.tracks.len() as f32;
    let grid_h = GRID.row_h * GRID.rows_visible as f32;
    // Edit mode turns the border and the cursor red.
    let (border, border_w, cursor) = if state.editing {
        (theme::DANGER, 2.0, theme::DANGER)
    } else {
        (theme::BORDER, 1.0, theme::ACCENT)
    };
    // Row numbers and beat lines.
    for row in shown.clone() {
        let r = GRID.cell_rect(0, row, state.first_row);
        let on_beat = knobs::on_beat(row, pattern.steps_per_beat);
        let color = if on_beat {
            theme::TEXT_DIM
        } else {
            theme::TEXT_MUTED
        };
        text(
            d,
            font,
            &format!("{row:02}"),
            GRID.origin.x + 8.0,
            r.y,
            color,
        );
        if on_beat && row != state.first_row {
            d.draw_line_ex(
                Vector2::new(GRID.origin.x, r.y),
                Vector2::new(GRID.origin.x + grid_w, r.y),
                1.0,
                theme::BORDER,
            );
        }
    }

    for (t, track) in pattern.tracks.iter().enumerate() {
        let col_x = GRID.origin.x + GRID.gutter + t as f32 * GRID.col_w;
        draw_track_header(d, font, state, t, track);
        if t > 0 {
            d.draw_line_ex(
                Vector2::new(col_x, GRID.origin.y),
                Vector2::new(col_x, GRID.origin.y + grid_h),
                1.0,
                theme::BORDER,
            );
        }

        let playhead = state.playhead(track.steps.len(), pattern.looping);
        for row in shown.clone() {
            let r = GRID.cell_rect(t, row, state.first_row);
            // Past the track's end: dim, empty, still a place for the cursor.
            if row >= track.steps.len() {
                d.draw_rectangle_rec(r, theme::BG);
            }
            if playhead == Some(row) {
                d.draw_rectangle_rec(r, theme::SURFACE_HIGH);
            }
            if selection.is_some_and(|s| s.contains((t, row))) {
                d.draw_rectangle_rec(
                    r,
                    Color {
                        a: 0x50,
                        ..theme::SELECTION
                    },
                );
            }
            let two_line = state.shows_command((t, row));
            if state.cursor == (t, row) {
                d.draw_rectangle_lines_ex(part_rect(r, state.part, two_line), 2.0, cursor);
            }
            let Some(&step) = track.steps.get(row) else {
                continue;
            };
            let typed = (state.cursor == (t, row))
                .then(|| state.typed_volume())
                .flatten();
            let command = state.grid_command((t, row), step);
            draw_step(d, font, step, typed.as_deref(), command.as_ref(), r);
        }
    }
    // The border last, so the dim rows past a track's end don't cover it.
    d.draw_rectangle_lines_ex(
        Rectangle::new(GRID.origin.x, GRID.origin.y, grid_w, grid_h),
        border_w,
        border,
    );
    draw_add_track(d, font, state, pattern.tracks.len());
}

/// Where a cell's slide mark sits: after the note, before the volume.
const SLIDE_MARK_X: f32 = 46.0;

/// One cell: the note column (with its slide mark), then the volume
/// column, or the volume being typed there (`typed`). A cell showing the
/// command column (`command`: the step's command, or the cursor on it)
/// shows it under its volume, both at half size, so a track's column
/// keeps its width.
fn draw_step(
    d: &mut RaylibDrawHandle,
    font: &Font,
    step: Step,
    typed: Option<&str>,
    command: Option<&GridCommand>,
    r: Rectangle,
) {
    let note_x = r.x + 8.0;
    let mid_y = r.y + r.height / 2.0;
    // A sliding note or tie gets a `/` before the volume column.
    if step.slides() {
        text(d, font, "/", r.x + SLIDE_MARK_X, r.y, theme::ACCENT);
    }
    let volume_x = r.x + VOLUME_X;
    let size = if command.is_some() { TINY } else { SMALL };
    let draw_volume = |d: &mut RaylibDrawHandle| {
        let (volume, color) = match typed {
            Some(typed) => (typed.to_string(), theme::ACCENT),
            None => (grid_volume(step), theme::TEXT_DIM),
        };
        d.draw_text_ex(font, &volume, Vector2::new(volume_x, r.y), size, 0.0, color);
    };
    if let Some(command) = command {
        let ink = |part| {
            if command.typing == Some(part) {
                theme::ACCENT
            } else if step.cmd().is_some() {
                theme::TEXT
            } else {
                theme::TEXT_MUTED
            }
        };
        let y = r.y + TINY;
        for (s, x, part) in [
            (&command.kind, volume_x, CursorPart::CommandType),
            (
                &command.value,
                r.x + COMMAND_VALUE_X,
                CursorPart::CommandValue,
            ),
        ] {
            d.draw_text_ex(font, s, Vector2::new(x, y), TINY, 0.0, ink(part));
        }
    }
    match step {
        Step::Note { midi, .. } => {
            text(d, font, &grid_note(midi), note_x, r.y, theme::TEXT);
            draw_volume(d);
        }
        // A dim `···`.
        Step::Rest { .. } => {
            for i in 0..3 {
                d.draw_rectangle_rec(
                    Rectangle::new(note_x + 4.0 + i as f32 * 10.0, mid_y, 2.0, 2.0),
                    theme::TEXT_MUTED,
                );
            }
        }
        // A `│` through the cell: the note before holds.
        Step::Tie { .. } => {
            d.draw_line_ex(
                Vector2::new(note_x + 16.0, r.y),
                Vector2::new(note_x + 16.0, r.y + r.height),
                2.0,
                theme::TEXT_DIM,
            );
            draw_volume(d);
        }
    }
}

/// The cursor step's details.
fn draw_step_panel(d: &mut RaylibDrawHandle, font: &Font, state: &State, pattern: &Pattern) {
    let x = STEP_X;
    let mut y = TRACK_HEADER_Y;
    d.draw_rectangle_lines_ex(
        Rectangle::new(x - 6.0, y - 4.0, STEP_W, HINT_Y - 12.0 - y),
        1.0,
        theme::BORDER,
    );
    text(d, font, "Step", x, y, theme::TEXT);
    y += 32.0;
    let (t, row) = state.cursor;
    let Some(track) = pattern.tracks.get(t) else {
        return;
    };
    let step = track.steps.get(row).copied();
    let volume = step.and_then(|s| s.volume());
    let what = step_what(step, state.patches.sustains(&track.patch));
    draw_slide_toggle(d, font, state);
    // Over a selection of two or more steps the encoder is endless and
    // shows the change it adds to each.
    if let Some((_, notes)) = state.volume_selection() {
        let change = state.knob_value(Knob::StepVolume).unwrap_or(0.0);
        let selected = state.knobs.dragging() == Some(Knob::StepVolume);
        encoder::draw_endless(
            d,
            step_knob_center(),
            KNOB_RADIUS,
            change,
            theme::ACCENT,
            true,
            selected,
        );
        let readout = if state.selection_drag.is_some() {
            format!("{notes} notes {}", signed_hundredths(change))
        } else {
            format!("{notes} notes")
        };
        text(d, font, &readout, x + 56.0, y + 12.0, theme::TEXT_DIM);
        return;
    }
    // The encoder turns over a note, in play mode too; it shows the step
    // volume the note plays at (1, its patch's level, until it gets one).
    let turning = state.knob_value(Knob::StepVolume);
    let shown = turning.or(volume).unwrap_or(0.0);
    let selected = state.knobs.dragging() == Some(Knob::StepVolume);
    let knob = Knob::StepVolume;
    let n = knob.scale().to_n(shown);
    let enabled = turning.is_some();
    encoder::draw(
        d,
        step_knob_center(),
        KNOB_RADIUS,
        n,
        theme::ACCENT,
        enabled,
        selected,
    );
    text(
        d,
        font,
        &state.step_volume_label(),
        x + 56.0,
        y + 12.0,
        theme::TEXT_DIM,
    );
    y += 64.0;
    for line in [
        format!("track {} {}", t + 1, track.name),
        format!("row {row:02} of {}", track.steps.len()),
        what,
    ] {
        text(d, font, &clip(&line, 18), x, y, theme::TEXT_DIM);
        y += DETAIL_LINE_H;
    }
    // The command column's two lines take the slide help's place while
    // the step has a command or the cursor is on it.
    if step.is_some_and(|s| s.cmd().is_some()) || state.part.is_command() {
        let [command, help] = state.command_lines();
        text(d, font, &clip(&command, 22), x, y, theme::TEXT_DIM);
        y += DETAIL_LINE_H;
        d.draw_text_ex(
            font,
            &help,
            Vector2::new(x, y),
            TINY,
            0.0,
            theme::TEXT_MUTED,
        );
        return;
    }
    for line in slide_help(step) {
        text(d, font, line, x, y, theme::TEXT_MUTED);
        y += DETAIL_LINE_H;
    }
}

/// The height of a line of the Step panel's details.
const DETAIL_LINE_H: f32 = 24.0;

/// The Step panel's name for a step: its note, `rest`, `tie`, or `-` past
/// the track's end. A sliding tie on a patch that doesn't sustain
/// (`sustains`, `Some(false)`: not ADSR) says its glide may be silent,
/// as ties are (ADR 0016).
fn step_what(step: Option<Step>, sustains: Option<bool>) -> String {
    match step {
        Some(Step::Note { midi, .. }) => pattern_doc::note_name(midi),
        Some(Step::Rest { .. }) => "rest".into(),
        Some(tie @ Step::Tie { .. }) if tie.slides() && sustains == Some(false) => {
            "tie: may be silent".into()
        }
        Some(Step::Tie { .. }) => "tie".into(),
        None => "-".into(),
    }
}

/// What a step slide does on the cursor's step (ADR 0016), under its
/// details: a note glides from the track's previous note over the patch's
/// `slide_ms`, a tie glides legato to the next note over one step, and a
/// rest has none.
fn slide_help(step: Option<Step>) -> &'static [&'static str] {
    match step {
        Some(Step::Note { .. }) => &["slide: glide from the", "last note, slide_ms"],
        Some(Step::Tie { .. }) => &["slide: legato glide", "to next note, 1 step"],
        Some(Step::Rest { .. }) => &["rests have no slide"],
        None => &[],
    }
}

/// The Step panel's slide toggle: a box, filled while every note and tie
/// it acts on slides, and dim when there's none to slide.
fn draw_slide_toggle(d: &mut RaylibDrawHandle, font: &Font, state: &State) {
    let r = slide_toggle_rect();
    let on = state.slide_state();
    let over = on.is_some() && hovered(d, state, r);
    let ink = match on {
        None => theme::TEXT_MUTED,
        Some(_) if over => theme::TEXT,
        Some(_) => theme::TEXT_DIM,
    };
    let check = Rectangle::new(r.x + 4.0, r.y + 5.0, 14.0, 14.0);
    if on == Some(true) {
        d.draw_rectangle_rec(check, theme::ACCENT);
    }
    d.draw_rectangle_lines_ex(check, 1.0, ink);
    text(d, font, "slide", r.x + 26.0, r.y, ink);
}

/// A step volume change in the volume column's units: `+15`, `-20`, `0`.
fn signed_hundredths(change: f32) -> String {
    let n = (change * 100.0).round() as i32;
    if n > 0 {
        format!("+{n}")
    } else {
        n.to_string()
    }
}

/// `s` cut to `max` characters.
fn clip(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::playback::{compile_preview, loop_rows};
    use super::*;
    use crate::audio_engine::Bus;

    /// A throwaway folder, removed on drop even when the test fails.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("nekomata-patterns-{tag}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_grid_writes_naturals_with_a_dash_and_sharps_with_a_hash() {
        assert_eq!(grid_note(60), "C-4");
        assert_eq!(grid_note(61), "C#4");
        assert_eq!(grid_note(69), "A-4");
        assert_eq!(grid_note(35), "B-1");
    }

    fn text_width(s: &str) -> f32 {
        crate::font::bundled_for_measuring()
            .measure_text(s, SMALL, 0.0)
            .x
    }

    #[test]
    fn a_step_command_and_its_volume_fit_the_cell_at_half_size() {
        let tiny = |s| {
            crate::font::bundled_for_measuring()
                .measure_text(s, TINY, 0.0)
                .x
        };
        assert!(VOLUME_X + tiny("ARP37").max(tiny("100")) <= GRID.col_w);
        const { assert!(2.0 * TINY <= GRID.row_h, "volume over command") };
    }

    #[test]
    fn every_key_reference_line_fits_the_step_panel() {
        for line in KEY_REFERENCE {
            assert!(text_width(line) <= STEP_W - 6.0, "{line}");
        }
    }

    #[test]
    fn the_key_reference_sits_below_the_step_details() {
        // The Step panel's details end 32 + 64 + 3 lines and two of slide
        // help below the track header row.
        let details_end = TRACK_HEADER_Y + 32.0 + 64.0 + 5.0 * DETAIL_LINE_H;
        let keys_top = HINT_Y - 18.0 - KEY_LINE_H * KEY_REFERENCE.len() as f32;
        assert!(keys_top >= details_end, "{keys_top} < {details_end}");
    }

    #[test]
    fn every_hint_line_fits_the_panel() {
        for hint in [
            HINT_EDIT,
            HINT_PLAY,
            HINT_SILENT,
            "type the new name   enter: rename   esc: cancel",
            "click a patch to link it   esc: close",
        ] {
            assert!(text_width(hint) <= PANEL_W - 20.0, "{hint}");
        }
    }

    fn centre(r: Rectangle) -> Vector2 {
        Vector2::new(r.x + r.width / 2.0, r.y + r.height / 2.0)
    }

    #[test]
    fn a_click_on_the_mode_badge_switches_play_and_edit_mode() {
        let (_dir, mut state) = opened("badge", PATTERN);
        assert!(state.click_header(centre(toolbar().mode)));
        assert!(state.editing);
        state.click_header(centre(toolbar().mode));
        assert!(!state.editing);
    }

    #[test]
    fn redo_puts_an_undone_edit_back_in_play_mode_too() {
        let (dir, mut state) = opened("redo", PATTERN);
        let bpm = |dir: &TempDir| pattern_doc::load(&on_disk(dir)).unwrap().bpm;
        // PATTERN plays at 100; right-click resets bpm to 120.
        state.knob(Knob::Bpm, Action::Reset);
        assert_eq!(bpm(&dir), 120.0);
        state.press(Key::Undo);
        assert_eq!(bpm(&dir), 100.0);
        state.press(Key::Redo);
        assert_eq!(bpm(&dir), 120.0);
    }

    #[test]
    fn the_octave_knob_sets_the_piano_octave_and_never_the_file() {
        let (dir, mut state) = opened("octave", PATTERN);
        assert_eq!(state.knob_value(Knob::Octave), Some(4.0));
        state.knob(Knob::Octave, wheel(5.0, false));
        assert_eq!(state.piano.octave(), 5);
        state.type_knob(Knob::Octave, "2");
        assert_eq!(state.piano.octave(), 2);
        state.knob(Knob::Octave, Action::Reset);
        assert_eq!(state.piano.octave(), 4);
        assert_eq!(on_disk(&dir), PATTERN);
        assert!(!state.click_header(Vector2::new(0.0, 0.0)));
    }

    #[test]
    fn the_toolbar_fits_the_panel_without_overlaps() {
        let m = toolbar_metrics();
        let bar = toolbar();
        assert!(bar.right_edge(&m) <= PANEL_X + PANEL_W - 10.0);
        for pair in bar.spans(&m).windows(2) {
            assert!(
                pair[0].1 <= pair[1].0,
                "{:?} overlaps {:?}",
                pair[0],
                pair[1]
            );
        }
    }

    #[test]
    fn the_toolbar_buttons_make_patterns_delete_them_and_toggle_loop() {
        let (dir, mut state) = opened("toolbar-buttons", PATTERN);
        let bar = toolbar();
        let looping = state.pattern().unwrap().looping;
        assert!(state.click_header(centre(bar.looping)));
        assert_eq!(state.pattern().unwrap().looping, !looping);
        state.click_header(centre(bar.new));
        assert_eq!(state.files.picked_name(), Some("pattern_1"));
        state.click_header(centre(bar.delete));
        state.click_header(centre(bar.delete));
        assert_eq!(read(&dir, "patterns/pattern_1.lua"), None);
    }

    #[test]
    fn only_a_file_the_editor_isnt_saving_is_marked() {
        let (_dir, state) = opened("mark-saved", PATTERN);
        assert_eq!(state.file_mark(), None);
        let text = PATTERN.replace("opts = {", "opts = { tempo = 1,");
        let (_dir, state) = opened("mark-read-only", &text);
        assert_eq!(state.file_mark(), Some("read-only"));
    }

    #[test]
    fn a_volume_change_reads_signed_in_the_volume_columns_units() {
        assert_eq!(signed_hundredths(0.15), "+15");
        assert_eq!(signed_hundredths(-0.2), "-20");
        assert_eq!(signed_hundredths(0.0), "0");
    }

    #[test]
    fn the_volume_column_shows_hundredths_or_dashes() {
        let tie = |volume| Step::Tie {
            cmd: None,
            volume,
            slide: None,
        };
        assert_eq!(grid_volume(Step::note(60, 0.8)), "80");
        assert_eq!(grid_volume(Step::note(60, 0.05)), "5");
        assert_eq!(grid_volume(tie(Some(1.0))), "100");
        // A bare note plays at 1, its patch's level; a bare tie follows
        // the note it holds.
        assert_eq!(grid_volume(Step::note(60, 1.0)), "100");
        assert_eq!(grid_volume(Step::TIE), "--");
    }

    const PATTERN: &str = r#"return {
  tracks = { lead = "C4, -, E4, &", bass = "C2" },
  opts = { bpm = 100, instruments = { lead = require("instruments.lead"), bass = require("instruments.bass") } },
}"#;

    #[test]
    fn the_preview_plays_each_track_with_its_linked_patch_on_the_music_bus() {
        let dir = TempDir::new("preview");
        std::fs::write(dir.0.join("lead.lua"), "return { volume = 0.25 }").unwrap();
        std::fs::write(dir.0.join("bass.lua"), "return { volume = 0.75 }").unwrap();
        let pattern = pattern_doc::load(PATTERN).unwrap();
        let compiled = compile_preview(&pattern, &dir.0).unwrap();
        assert_eq!(compiled.bpm, 100.0);
        assert_eq!(compiled.bus, Bus::Music);
        let lead = compiled.tracks.iter().find(|t| t.name == "lead").unwrap();
        assert_eq!(lead.patch.volume, Some(0.25));
        assert_eq!(lead.steps.len(), 4);
        let bass = compiled.tracks.iter().find(|t| t.name == "bass").unwrap();
        assert_eq!(bass.patch.volume, Some(0.75));
    }

    /// A project holding `patterns/song.lua` with `text`, opened in the
    /// tab without audio.
    fn opened(tag: &str, text: &str) -> (TempDir, State) {
        let dir = TempDir::new(tag);
        std::fs::create_dir_all(dir.0.join("patterns")).unwrap();
        std::fs::write(dir.0.join("patterns/song.lua"), text).unwrap();
        let state = State::new(Some(&dir.0), false);
        (dir, state)
    }

    fn on_disk(dir: &TempDir) -> String {
        std::fs::read_to_string(dir.0.join("patterns/song.lua")).unwrap()
    }

    fn steps(state: &State, track: usize) -> Vec<Step> {
        state.pattern().unwrap().tracks[track].steps.clone()
    }

    #[test]
    fn play_mode_never_changes_the_file() {
        let (dir, mut state) = opened("play-mode", PATTERN);
        state.press(Key::Piano(64));
        assert_eq!(state.toast, None, "the piano just plays");
        for key in [Key::Rest, Key::Tie, Key::Slide, Key::SetEnd] {
            state.press(key);
            assert!(
                state.toast.take().is_some_and(|t| t.contains("edit mode")),
                "{key:?} says why it did nothing"
            );
        }
        assert!(!state.editing);
        assert_eq!(on_disk(&dir), PATTERN);
        assert_eq!(state.cursor, (0, 0));
    }

    #[test]
    fn in_edit_mode_the_piano_writes_a_note_and_the_cursor_moves_by_the_edit_step() {
        let (dir, mut state) = opened("edit-note", PATTERN);
        state.press(Key::ToggleEdit);
        assert!(state.editing);
        state.press(Key::Piano(64));
        assert_eq!(
            steps(&state, 0)[0],
            Step::Note {
                midi: 64,
                volume: None,
                slide: None,
                cmd: None
            }
        );
        assert_eq!(state.cursor, (0, 1));
        // Autosaved: the file holds the edit.
        assert_eq!(
            pattern_doc::load(&on_disk(&dir)).unwrap(),
            *state.pattern().unwrap()
        );
        // At the default step volume, 1, it is saved bare.
        assert!(on_disk(&dir).contains(r#""E4""#), "{}", on_disk(&dir));
    }

    #[test]
    fn backspace_writes_a_rest_and_backtick_a_tie() {
        let (_dir, mut state) = opened("rest-tie", PATTERN);
        state.press(Key::ToggleEdit);
        state.press(Key::Rest);
        state.press(Key::Tie);
        assert_eq!(steps(&state, 0)[..2], [Step::REST, Step::TIE]);
        assert_eq!(state.cursor, (0, 2));
    }

    #[test]
    fn slash_toggles_the_cursor_steps_slide_and_saves() {
        let (dir, mut state) = opened("slide", PATTERN);
        state.press(Key::ToggleEdit);
        state.press(Key::Slide);
        assert!(steps(&state, 0)[0].slides());
        assert_eq!(state.cursor, (0, 0), "the cursor stays");
        assert!(on_disk(&dir).contains(r#"{ note = "C4", slide = true }"#));
        state.press(Key::Slide);
        assert!(!on_disk(&dir).contains("slide"), "off removes the key");
        // A rest says why nothing changed.
        state.move_cursor((0, 1), false);
        state.press(Key::Slide);
        assert!(
            state
                .toast
                .take()
                .is_some_and(|t| t.contains("notes and ties"))
        );
        assert_eq!(steps(&state, 0)[1], Step::REST);
    }

    #[test]
    fn slash_over_a_selection_slides_its_notes_and_ties_as_one_undo() {
        let (dir, mut state) = opened("slide-selection", PATTERN);
        state.press(Key::ToggleEdit);
        state.move_cursor((0, 3), true);
        assert_eq!(state.slide_state(), Some(false));
        state.press(Key::Slide);
        assert_eq!(
            steps(&state, 0)
                .iter()
                .map(Step::slides)
                .collect::<Vec<_>>(),
            [true, false, true, true]
        );
        assert_eq!(steps(&state, 0)[1], Step::REST);
        assert_eq!(state.slide_state(), Some(true));
        state.press(Key::Undo);
        assert_eq!(
            steps(&state, 0),
            pattern_doc::load(PATTERN).unwrap().tracks[0].steps
        );
        assert_eq!(
            pattern_doc::load(&on_disk(&dir)).unwrap(),
            *state.pattern().unwrap()
        );
    }

    #[test]
    fn the_slide_toggle_has_nothing_to_act_on_over_rests() {
        let (_dir, mut state) = opened("slide-state", PATTERN);
        state.move_cursor((0, 1), false);
        assert_eq!(state.slide_state(), None);
        // Past the track's end.
        state.move_cursor((1, 3), false);
        assert_eq!(state.slide_state(), None);
    }

    #[test]
    fn the_step_panel_says_a_sliding_tie_on_a_patch_without_sustain_may_be_silent() {
        let tie = Some(Step::Tie {
            volume: None,
            slide: Some(true),
            cmd: None,
        });
        assert_eq!(step_what(tie, Some(false)), "tie: may be silent");
        assert_eq!(step_what(tie, Some(true)), "tie");
        assert_eq!(step_what(tie, None), "tie");
        assert_eq!(step_what(Some(Step::TIE), Some(false)), "tie");
    }

    #[test]
    fn the_slide_mark_sits_between_the_note_and_the_volume() {
        // The note column starts 8 in, the volume column 60 in.
        assert!(8.0 + text_width("C#4") <= SLIDE_MARK_X);
        assert!(SLIDE_MARK_X + text_width("/") <= VOLUME_X);
    }

    #[test]
    fn every_slide_line_fits_the_step_panel() {
        let steps = [
            Some(Step::Note {
                midi: 60,
                volume: None,
                slide: None,
                cmd: None,
            }),
            Some(Step::TIE),
            Some(Step::REST),
        ];
        for step in steps {
            for line in slide_help(Some(step).flatten()) {
                assert!(text_width(line) <= STEP_W - 6.0, "{line}");
            }
        }
        assert!(text_width("tie: may be silent") <= STEP_W - 6.0);
        let toggle = slide_toggle_rect();
        assert!(toggle.x + toggle.width <= STEP_X + STEP_W);
        assert!(toggle.y + toggle.height <= TRACK_HEADER_Y + 32.0 + 64.0);
    }

    #[test]
    fn the_cursor_stays_on_the_last_step_of_its_track() {
        let (_dir, mut state) = opened("last-step", PATTERN);
        state.press(Key::ToggleEdit);
        for _ in 0..6 {
            state.press(Key::Rest);
        }
        assert_eq!(state.cursor, (0, 3));
    }

    #[test]
    fn undo_takes_back_one_edit_and_saves() {
        let (dir, mut state) = opened("undo", PATTERN);
        state.press(Key::ToggleEdit);
        state.press(Key::Piano(64));
        state.press(Key::Tie);
        state.press(Key::Undo);
        assert_eq!(steps(&state, 0)[1], Step::REST);
        assert_eq!(
            steps(&state, 0)[0],
            Step::Note {
                midi: 64,
                volume: None,
                slide: None,
                cmd: None
            }
        );
        assert_eq!(
            pattern_doc::load(&on_disk(&dir)).unwrap(),
            *state.pattern().unwrap()
        );
    }

    #[test]
    fn undo_works_in_play_mode_too() {
        let (dir, mut state) = opened("undo-play", PATTERN);
        state.type_knob(Knob::Bpm, "90");
        state.toggle_loop();
        assert!(!state.editing);
        state.press(Key::Undo);
        assert!(state.pattern().unwrap().looping, "the loop toggle undone");
        state.press(Key::Undo);
        assert_eq!(state.pattern().unwrap().bpm, 100.0);
        assert_eq!(
            pattern_doc::load(&on_disk(&dir)).unwrap(),
            pattern_doc::load(PATTERN).unwrap()
        );
        // The piano still never writes in play mode.
        state.press(Key::Piano(64));
        assert_eq!(
            steps(&state, 0),
            pattern_doc::load(PATTERN).unwrap().tracks[0].steps
        );
    }

    #[test]
    fn a_track_name_box_takes_only_what_a_track_name_can_hold() {
        let typed = |naming, s: &str| -> String {
            s.chars().filter(|&c| Naming::takes(naming, c)).collect()
        };
        assert_eq!(typed(Naming::Track(0), "Bass-2_x 9"), "ass2_x9");
        assert_eq!(typed(Naming::Pattern, "Bass-2_x 9"), "Bass-2_x9");
    }

    #[test]
    fn esc_toggles_edit_mode_but_a_read_only_file_never_enters_it() {
        let (_dir, mut state) = opened("toggle", PATTERN);
        state.press(Key::ToggleEdit);
        state.press(Key::ToggleEdit);
        assert!(!state.editing);
        let (dir, mut state) = opened("read-only", "return { tracks = 1 + 1 }");
        state.press(Key::ToggleEdit);
        assert!(!state.editing);
        let refusal = state.toast.take().unwrap();
        assert!(refusal.starts_with("read-only: "), "{refusal}");
        state.press(Key::Rest);
        assert_eq!(state.toast.take(), Some(refusal), "says why");
        assert_eq!(on_disk(&dir), "return { tracks = 1 + 1 }");
    }

    fn note(midi: i32) -> Step {
        Step::Note {
            cmd: None,
            midi,
            volume: None,
            slide: None,
        }
    }

    #[test]
    fn enter_inserts_and_delete_deletes_at_the_cursor_without_moving_it() {
        let (dir, mut state) = opened("insert-delete", PATTERN);
        state.press(Key::Insert);
        state.press(Key::Delete);
        assert_eq!(on_disk(&dir), PATTERN, "play mode does nothing");

        state.press(Key::ToggleEdit);
        state.cursor = (0, 1);
        state.press(Key::Insert);
        assert_eq!(
            steps(&state, 0),
            [note(60), Step::TIE, Step::REST, note(64)]
        );
        assert_eq!(state.cursor, (0, 1));
        state.press(Key::Delete);
        state.press(Key::Delete);
        assert_eq!(
            steps(&state, 0),
            [note(60), note(64), Step::REST, Step::REST]
        );
        assert_eq!(state.cursor, (0, 1));
        assert_eq!(
            pattern_doc::load(&on_disk(&dir)).unwrap(),
            *state.pattern().unwrap()
        );
    }

    #[test]
    fn ctrl_arrows_transpose_the_cursor_note() {
        let (_dir, mut state) = opened("transpose", PATTERN);
        state.press(Key::ToggleEdit);
        state.press(Key::Nudge { fine: 1, coarse: 0 });
        state.press(Key::Nudge { fine: 0, coarse: 1 });
        assert_eq!(steps(&state, 0)[0], note(73));
        assert_eq!(state.cursor, (0, 0));
        state.press(Key::Undo);
        assert_eq!(steps(&state, 0)[0], note(61));
        state.press(Key::Nudge {
            fine: -1,
            coarse: -1,
        });
        assert_eq!(steps(&state, 0)[0], note(48), "down a semitone, an octave");
    }

    #[test]
    fn on_the_volume_part_ctrl_arrows_change_the_step_volume_by_1_or_10() {
        let (dir, mut state) = opened("nudge-volume", PATTERN);
        state.press(Key::ToggleEdit);
        state.step_cursor(1, 0, false);
        assert_eq!(state.part, CursorPart::Volume);
        let volume = |state: &State| match steps(state, 0)[0] {
            Step::Note { midi, volume, .. } => (midi, volume),
            step => panic!("{step:?}"),
        };
        // A bare note plays at 100.
        state.press(Key::Nudge {
            fine: -1,
            coarse: 0,
        });
        assert_eq!(volume(&state), (60, Some(0.99)), "never transposes");
        state.press(Key::Nudge {
            fine: 0,
            coarse: -1,
        });
        assert_eq!(volume(&state), (60, Some(0.89)));
        state.press(Key::Nudge { fine: 1, coarse: 0 });
        assert_eq!(volume(&state), (60, Some(0.9)));
        assert_eq!(state.cursor, (0, 0), "the cursor stays");
        assert!(on_disk(&dir).contains(r#"{ note = "C4", volume = 0.9 }"#));
        state.press(Key::Undo);
        assert_eq!(volume(&state), (60, Some(0.89)), "one undo takes one nudge");
    }

    #[test]
    fn ctrl_arrows_keep_the_step_volume_in_its_range() {
        let (_dir, mut state) = opened("nudge-volume-range", PATTERN);
        state.press(Key::ToggleEdit);
        state.step_cursor(1, 0, false);
        state.press(Key::Nudge { fine: 0, coarse: 1 });
        assert_eq!(steps(&state, 0)[0], note(60), "100 is the top");
        for _ in 0..11 {
            state.press(Key::Nudge {
                fine: 0,
                coarse: -1,
            });
        }
        assert!(matches!(
            steps(&state, 0)[0],
            Step::Note {
                midi: 60,
                volume: Some(0.0),
                ..
            }
        ));
        state.press(Key::Undo);
        assert!(
            matches!(
                steps(&state, 0)[0],
                Step::Note { midi: 60, volume: Some(v), .. } if v == 0.1
            ),
            "a nudge past 0 changed nothing, so undo takes back the last real one"
        );
    }

    #[test]
    fn on_the_volume_part_ctrl_arrows_change_every_selected_volume_as_one_undo() {
        let (_dir, mut state) = opened("nudge-volume-selection", PATTERN);
        state.press(Key::ToggleEdit);
        state.step_cursor(1, 0, false);
        state.step_cursor(0, 2, true);
        state.press(Key::Nudge {
            fine: 0,
            coarse: -1,
        });
        let v = |volume| Step::Note {
            cmd: None,
            midi: 0,
            volume,
            slide: None,
        };
        let volumes: Vec<_> = steps(&state, 0)
            .into_iter()
            .map(|step| match step {
                Step::Note { volume, .. } => v(volume),
                other => other,
            })
            .collect();
        assert_eq!(volumes, [v(Some(0.9)), Step::REST, v(Some(0.9)), Step::TIE]);
        state.press(Key::Undo);
        assert_eq!(
            steps(&state, 0),
            [note(60), Step::REST, note(64), Step::TIE]
        );
    }

    #[test]
    fn a_rest_takes_no_ctrl_arrow_volume_change() {
        let (_dir, mut state) = opened("nudge-volume-rest", PATTERN);
        state.press(Key::ToggleEdit);
        state.move_cursor((0, 1), false);
        state.step_cursor(1, 0, false);
        state.press(Key::Nudge { fine: 1, coarse: 0 });
        assert_eq!(steps(&state, 0)[1], Step::REST);
        assert_eq!(
            state.toast.take().as_deref(),
            Some("a rest has no volume: write a note")
        );
        state.press(Key::Undo);
        assert_eq!(
            steps(&state, 0),
            [note(60), Step::REST, note(64), Step::TIE],
            "nothing to undo"
        );
    }

    #[test]
    fn ctrl_e_sets_the_track_end_at_the_cursor_row() {
        let (dir, mut state) = opened("set-end", PATTERN);
        state.press(Key::ToggleEdit);
        state.cursor = (1, 0);
        state.step_cursor(0, 2, false);
        assert_eq!(state.cursor, (1, 2), "the cursor goes past a track's end");
        state.press(Key::SetEnd);
        assert_eq!(steps(&state, 1), [note(36), Step::REST, Step::REST]);
        state.cursor = (0, 1);
        state.press(Key::SetEnd);
        assert_eq!(steps(&state, 0), [note(60), Step::REST]);
        state.press(Key::Undo);
        assert_eq!(steps(&state, 0).len(), 4);
        assert_eq!(
            pattern_doc::load(&on_disk(&dir)).unwrap(),
            *state.pattern().unwrap()
        );
    }

    #[test]
    fn lengthening_a_shortened_track_brings_back_the_cut_steps() {
        let (_dir, mut state) = opened("end-restores", PATTERN);
        state.press(Key::ToggleEdit);
        // lead is C4, -, E4, &.
        let lead = steps(&state, 0);
        state.cursor = (0, 0);
        state.press(Key::SetEnd);
        assert_eq!(steps(&state, 0), lead[..1]);
        state.cursor = (0, 5);
        state.press(Key::SetEnd);
        let mut longer = lead.clone();
        longer.extend([Step::REST, Step::REST]);
        assert_eq!(steps(&state, 0), longer, "cut steps back, then rests");
        // One undo per Ctrl+E.
        state.press(Key::Undo);
        assert_eq!(steps(&state, 0), lead[..1]);
    }

    #[test]
    fn an_outside_change_keeps_the_cursor_and_preview_but_another_pattern_resets_them() {
        let _guard = crate::audio_engine::lock_engine_for_test();
        let dir = song_project("reread-keeps");
        std::fs::write(dir.0.join("patterns/other.lua"), PATTERN).unwrap();
        let mut state = State::new(Some(&dir.0), true);
        state.select_pattern("song");
        state.cursor = (0, 2);
        assert_eq!(state.play(0), None);

        let song = dir.0.join("patterns/song.lua");
        let text = std::fs::read_to_string(&song).unwrap();
        std::fs::write(&song, text.replace("bpm = 120", "bpm = 90")).unwrap();
        state.sync(0.0);
        assert_eq!(state.pattern().unwrap().bpm, 90.0, "read again");
        assert_eq!(state.cursor, (0, 2));
        assert!(state.playing.is_some());

        state.select_pattern("other");
        assert_eq!(state.cursor, (0, 0));
        assert!(state.playing.is_none());
        crate::pattern_registry::stop_all();
    }

    #[test]
    fn the_cut_steps_follow_a_renamed_track() {
        let (_dir, mut state) = opened("end-renames", PATTERN);
        state.press(Key::ToggleEdit);
        // lead is C4, -, E4, &.
        let lead = steps(&state, 0);
        state.cursor = (0, 0);
        state.press(Key::SetEnd);
        assert_eq!(state.rename_track(0, "melody"), None);
        // bass takes the name lead had: lead's cut steps aren't its own.
        assert_eq!(state.rename_track(1, "lead"), None);
        state.cursor = (1, 3);
        state.press(Key::SetEnd);
        assert_eq!(steps(&state, 1)[1..], [Step::REST, Step::REST, Step::REST]);
        state.cursor = (0, 3);
        state.press(Key::SetEnd);
        assert_eq!(steps(&state, 0), lead, "the cut steps come back");
    }

    #[test]
    fn the_cut_steps_come_back_after_an_undone_rename() {
        let (_dir, mut state) = opened("end-undo-rename", PATTERN);
        state.press(Key::ToggleEdit);
        // lead is C4, -, E4, &.
        let lead = steps(&state, 0);
        state.cursor = (0, 0);
        state.press(Key::SetEnd);
        assert_eq!(state.rename_track(0, "melody"), None);
        state.press(Key::Undo);
        assert_eq!(state.pattern().unwrap().tracks[0].name, "lead");
        state.cursor = (0, 3);
        state.press(Key::SetEnd);
        assert_eq!(steps(&state, 0), lead, "the cut steps come back");
    }

    #[test]
    fn the_cut_steps_come_back_after_an_undone_removal() {
        let (_dir, mut state) = opened("end-undo-remove", PATTERN);
        state.press(Key::ToggleEdit);
        // lead is C4, -, E4, &.
        let lead = steps(&state, 0);
        state.cursor = (0, 0);
        state.press(Key::SetEnd);
        state.remove_track(0);
        state.press(Key::Undo);
        state.cursor = (0, 3);
        state.press(Key::SetEnd);
        assert_eq!(steps(&state, 0), lead, "the cut steps come back");
    }

    #[test]
    fn the_cut_steps_survive_an_outside_change() {
        let (dir, mut state) = opened("end-reread", PATTERN);
        state.press(Key::ToggleEdit);
        // lead is C4, -, E4, &.
        let lead = steps(&state, 0);
        state.cursor = (0, 0);
        state.press(Key::SetEnd);
        let mut outside = pattern_doc::load(&on_disk(&dir)).unwrap();
        outside.bpm = 90.0;
        std::fs::write(dir.0.join("patterns/song.lua"), pattern_doc::save(&outside)).unwrap();
        state.sync(0.0);
        assert_eq!(state.pattern().unwrap().bpm, 90.0, "read again");
        state.cursor = (0, 3);
        state.press(Key::SetEnd);
        assert_eq!(steps(&state, 0), lead, "the cut steps come back");
    }

    #[test]
    fn the_cut_steps_are_forgotten_when_another_pattern_opens() {
        let (dir, mut state) = opened("end-forgets", PATTERN);
        std::fs::write(dir.0.join("patterns/other.lua"), PATTERN).unwrap();
        state.rescan();
        state.press(Key::ToggleEdit);
        state.cursor = (0, 0);
        state.press(Key::SetEnd);
        state.select_pattern("other");
        state.select_pattern("song");
        state.press(Key::ToggleEdit);
        state.cursor = (0, 3);
        state.press(Key::SetEnd);
        assert_eq!(steps(&state, 0)[1..], [Step::REST, Step::REST, Step::REST]);
    }

    #[test]
    fn the_grid_shows_rows_past_the_longest_track_up_to_the_last_row() {
        assert_eq!(grid_rows(&[4, 1], 0), 4 + ROWS_PAST_END);
        assert_eq!(grid_rows(&[4], 30), 31, "down to the cursor");
        assert_eq!(grid_rows(&[60], 0), pattern_doc::MAX_ROWS);
    }

    #[test]
    fn the_cursor_stops_at_the_last_row_a_track_can_have() {
        let (_dir, mut state) = opened("max-rows", PATTERN);
        state.step_cursor(0, 1000, false);
        assert_eq!(state.cursor, (0, pattern_doc::MAX_ROWS - 1));
        state.step_cursor(5, 0, false);
        assert_eq!(state.cursor.0, 1);
    }

    #[test]
    fn a_step_past_the_track_end_isnt_written() {
        let (dir, mut state) = opened("past-end", PATTERN);
        state.press(Key::ToggleEdit);
        state.cursor = (1, 3);
        state.press(Key::Piano(64));
        assert_eq!(on_disk(&dir), PATTERN);
        assert_eq!(state.cursor, (1, 3));
        assert!(state.toast.take().is_some_and(|t| t.contains("Ctrl+E")));
    }

    fn wheel(ticks: f32, snap: bool) -> Action {
        Action::Turn {
            travel: encoder::geometry::wheel_travel(ticks),
            fine: false,
            snap,
            tick: true,
        }
    }

    #[test]
    fn edit_step_0_overwrites_in_place() {
        let (_dir, mut state) = opened("edit-step-0", PATTERN);
        state.knob(Knob::EditStep, wheel(-10.0, false));
        assert_eq!(state.edit_step, 0);
        state.press(Key::ToggleEdit);
        state.press(Key::Piano(64));
        state.press(Key::Piano(67));
        assert_eq!(state.cursor, (0, 0));
        assert_eq!(
            steps(&state, 0)[0],
            Step::Note {
                midi: 67,
                volume: None,
                slide: None,
                cmd: None
            }
        );
    }

    #[test]
    fn the_edit_step_moves_the_cursor_that_many_rows() {
        let (_dir, mut state) = opened("edit-step-2", PATTERN);
        state.knob(Knob::EditStep, Action::Type);
        state.type_knob(Knob::EditStep, "2");
        state.press(Key::ToggleEdit);
        state.press(Key::Rest);
        assert_eq!(state.cursor, (0, 2));
    }

    #[test]
    fn new_notes_take_the_default_step_volume() {
        let (dir, mut state) = opened("note-vol", PATTERN);
        state.type_knob(Knob::DefaultVolume, "0.5");
        state.press(Key::ToggleEdit);
        state.press(Key::Piano(64));
        assert_eq!(
            steps(&state, 0)[0],
            Step::Note {
                midi: 64,
                volume: Some(0.5),
                slide: None,
                cmd: None
            }
        );
        assert!(on_disk(&dir).contains(r#"{ note = "E4", volume = 0.5 }"#));
        // Right-click puts it back to 1.
        state.knob(Knob::DefaultVolume, Action::Reset);
        assert_eq!(state.step_volume, 1.0);
    }

    #[test]
    fn changing_the_edit_step_or_default_step_volume_never_touches_the_file() {
        let (dir, mut state) = opened("editor-state", PATTERN);
        for knob in [Knob::EditStep, Knob::DefaultVolume] {
            state.knob(knob, Action::Begin);
            state.knob(knob, wheel(-3.0, false));
            state.knob(knob, Action::End);
            state.knob(knob, wheel(2.0, true));
            state.knob(knob, Action::Reset);
            state.type_knob(knob, "0");
        }
        assert_eq!(state.edit_step, 0);
        assert_eq!(state.step_volume, 0.0);
        assert_eq!(on_disk(&dir), PATTERN);
        // Nothing to undo either.
        state.press(Key::ToggleEdit);
        state.press(Key::Undo);
        assert_eq!(on_disk(&dir), PATTERN);
    }

    #[test]
    fn a_bpm_drag_saves_once_and_one_undo_takes_it_back() {
        let (dir, mut state) = opened("bpm-drag", PATTERN);
        state.knob(Knob::Bpm, Action::Begin);
        // 100 bpm is 0.375 of the 40-200 sweep; an eighth more is 120.
        state.knob(Knob::Bpm, wheel(2.0, false));
        assert_eq!(on_disk(&dir), PATTERN, "not saved mid-drag");
        state.knob(Knob::Bpm, wheel(4.25, false));
        state.knob(Knob::Bpm, Action::End);
        assert_eq!(state.pattern().unwrap().bpm, 120.0);
        let saved = pattern_doc::load(&on_disk(&dir)).unwrap();
        assert_eq!(saved.bpm, 120.0);
        state.press(Key::ToggleEdit);
        state.press(Key::Undo);
        assert_eq!(pattern_doc::load(&on_disk(&dir)).unwrap().bpm, 100.0);
    }

    #[test]
    fn changing_steps_per_beat_moves_the_notes_onto_the_new_grid() {
        let text = r#"return {
  tracks = { kick = "C2, -, -, -, C2, -, -, -", hat = "C4, D4, E4, F4" },
  opts = { instruments = { kick = require("instruments.kick"), hat = require("instruments.hat") } },
}"#;
        let (_dir, mut state) = opened("regrid", text);
        state.type_knob(Knob::StepsPerBeat, "3");
        let kick: Vec<bool> = steps(&state, 0)
            .iter()
            .map(|s| matches!(s, Step::Note { .. }))
            .collect();
        assert_eq!(kick, [true, false, false, true, false, false]);
        assert_eq!(state.pattern().unwrap().bpm, 120.0, "the tempo stays");
        // hat's E4 and F4 met on one row.
        assert!(
            state
                .toast
                .take()
                .is_some_and(|t| t.starts_with("1 note merged"))
        );
        state.press(Key::Undo);
        assert_eq!(steps(&state, 1).len(), 4);
    }

    #[test]
    fn steps_per_beat_saves_whole_numbers_only() {
        let (dir, mut state) = opened("spb", PATTERN);
        // A small turn stays on 4: nothing changes, nothing is written.
        state.knob(Knob::StepsPerBeat, wheel(1.0, false));
        assert_eq!(state.pattern().unwrap().steps_per_beat, 4.0);
        assert_eq!(on_disk(&dir), PATTERN);
        state.knob(Knob::StepsPerBeat, wheel(5.0, false));
        assert!(on_disk(&dir).contains("steps_per_beat = 5,"));
        state.type_knob(Knob::StepsPerBeat, "2.5");
        assert!(on_disk(&dir).contains("steps_per_beat = 3,"));
        state.type_knob(Knob::StepsPerBeat, "fast");
        assert!(state.toast.is_some(), "a non-number is refused");
        assert!(on_disk(&dir).contains("steps_per_beat = 3,"));
        state.knob(Knob::Bpm, Action::Reset);
        assert!(on_disk(&dir).contains("bpm = 120,"));
    }

    #[test]
    fn the_loop_toggle_saves_opts_loop() {
        let (dir, mut state) = opened("loop", PATTERN);
        state.toggle_loop();
        assert!(on_disk(&dir).contains("loop = false,"));
        state.toggle_loop();
        assert!(on_disk(&dir).contains("loop = true,"));
    }

    #[test]
    fn the_option_knobs_never_rewrite_a_read_only_file() {
        let text = "return { tracks = 1 + 1 }";
        let (dir, mut state) = opened("knobs-read-only", text);
        state.knob(Knob::Bpm, wheel(3.0, false));
        state.knob(Knob::StepsPerBeat, Action::Reset);
        state.type_knob(Knob::Bpm, "90");
        state.toggle_loop();
        assert_eq!(on_disk(&dir), text);
    }

    #[test]
    fn shift_moves_extend_a_selection_from_where_the_cursor_was_and_plain_moves_drop_it() {
        let (_dir, mut state) = opened("select", PATTERN);
        assert_eq!(state.selection(), None);
        state.move_cursor((0, 1), true);
        state.move_cursor((1, 1), true);
        // bass has one step: the cursor may still sit past its end.
        assert_eq!(state.cursor, (1, 1));
        assert_eq!(
            state.selection(),
            Some(pattern_doc::Selection::between((0, 0), (1, 1)))
        );
        state.move_cursor((0, 2), false);
        assert_eq!(state.selection(), None);
        assert_eq!(state.cursor, (0, 2));
    }

    /// The step command of step `row` of track `track`, as a file writes it.
    fn cmd_at(state: &State, track: usize, row: usize) -> Option<String> {
        steps(state, track)[row].cmd().map(|c| c.to_string())
    }

    /// PATTERN opened in edit mode with the cursor on `part` of `cell`.
    fn editing_on(tag: &str, cell: (usize, usize), part: CursorPart) -> (TempDir, State) {
        let (dir, mut state) = opened(tag, PATTERN);
        state.press(Key::ToggleEdit);
        state.move_cursor(cell, false);
        state.part = part;
        (dir, state)
    }

    fn letters(state: &mut State, text: &str) {
        for c in text.bytes() {
            state.press(Key::Letter(c));
        }
    }

    #[test]
    fn left_and_right_step_through_each_tracks_note_volume_and_command_parts() {
        use CursorPart::*;
        let (_dir, mut state) = opened("parts", PATTERN);
        let mut seen = vec![(state.cursor, state.part)];
        for _ in 0..8 {
            state.step_cursor(1, 0, false);
            seen.push((state.cursor, state.part));
        }
        let at = |track, part| ((track, 0), part);
        assert_eq!(
            seen,
            [
                at(0, Note),
                at(0, Volume),
                at(0, CommandType),
                at(0, CommandValue),
                at(1, Note),
                at(1, Volume),
                at(1, CommandType),
                at(1, CommandValue),
                at(1, CommandValue),
            ],
            "the last track's command value is the end"
        );
        state.step_cursor(-4, 1, false);
        assert_eq!(
            (state.cursor, state.part),
            ((0, 1), CommandValue),
            "up and down keep the part"
        );
        state.step_cursor(-9, 0, false);
        assert_eq!((state.cursor, state.part), ((0, 1), Note));
    }

    #[test]
    fn a_letter_naming_one_allowed_command_writes_it_and_saves() {
        let (dir, mut state) = editing_on("cmd-letter", (0, 1), CursorPart::CommandType);
        letters(&mut state, "K");
        assert_eq!(cmd_at(&state, 0, 1).as_deref(), Some("KIL00"));
        assert!(on_disk(&dir).contains(r#"{ note = "-", cmd = "KIL00" }"#));
        assert_eq!(state.cursor, (0, 1), "the cursor stays for the value");
    }

    #[test]
    fn typed_letters_narrow_the_commands_the_step_allows_until_one_is_left() {
        let (_dir, mut state) = editing_on("cmd-narrow", (0, 0), CursorPart::CommandType);
        letters(&mut state, "P");
        assert_eq!(
            cmd_at(&state, 0, 0),
            None,
            "PIT, PSL, PBN and PVB start with P"
        );
        assert_eq!(
            state.command_choices(),
            Some(vec!["PIT", "PSL", "PBN", "PVB"])
        );
        letters(&mut state, "S");
        assert_eq!(cmd_at(&state, 0, 0).as_deref(), Some("PSL00"));
        assert_eq!(state.command_choices(), None);
        // Enter takes the first left; a new type keeps the value.
        state.part = CursorPart::CommandValue;
        state.press(Key::Nudge { fine: 3, coarse: 0 });
        state.part = CursorPart::CommandType;
        letters(&mut state, "R");
        assert_eq!(state.command_choices(), Some(vec!["RET", "RES"]));
        state.press(Key::Insert);
        assert_eq!(cmd_at(&state, 0, 0).as_deref(), Some("RET03"));
    }

    #[test]
    fn a_letter_no_allowed_command_starts_with_is_refused() {
        let (dir, mut state) = editing_on("cmd-refuse", (0, 1), CursorPart::CommandType);
        // P only names commands a rest doesn't take.
        letters(&mut state, "P");
        assert_eq!(
            state.toast.take().as_deref(),
            Some("no command starting P goes on a rest")
        );
        letters(&mut state, "Z");
        assert!(state.toast.take().is_some());
        assert_eq!(cmd_at(&state, 0, 1), None);
        assert_eq!(on_disk(&dir), PATTERN);
        // Backspace takes a letter back, Esc cancels: neither writes a rest.
        state.move_cursor((0, 0), false);
        letters(&mut state, "PB");
        assert_eq!(cmd_at(&state, 0, 0).as_deref(), Some("PBN00"));
        letters(&mut state, "T");
        state.press(Key::Rest);
        state.press(Key::Rest);
        state.press(Key::ToggleEdit);
        assert!(state.editing, "Esc cancelled the letters");
        assert_eq!(
            steps(&state, 0)[0].kind(),
            crate::step_command::StepKind::Note
        );
    }

    #[test]
    fn ctrl_up_and_down_cycle_only_the_commands_the_step_allows() {
        let (_dir, mut state) = editing_on("cmd-cycle", (0, 1), CursorPart::CommandType);
        let up = Key::Nudge { fine: 0, coarse: 1 };
        let down = Key::Nudge {
            fine: 0,
            coarse: -1,
        };
        let mut seen = Vec::new();
        for _ in 0..11 {
            state.press(up);
            seen.push(cmd_at(&state, 0, 1).unwrap());
        }
        assert_eq!(
            seen,
            [
                "DEL00", "KIL00", "HOP00", "TPO00", "HAR00", "TBR00", "MOR00", "CUT00", "RES00",
                "AUX00", "DEL00"
            ],
            "a rest skips the note commands and wraps"
        );
        state.press(down);
        assert_eq!(cmd_at(&state, 0, 1).as_deref(), Some("AUX00"));
        state.press(Key::Nudge { fine: 1, coarse: 0 });
        assert_eq!(
            cmd_at(&state, 0, 1).as_deref(),
            Some("AUX00"),
            "no Left/Right"
        );
        state.move_cursor((0, 0), false);
        state.press(down);
        assert_eq!(cmd_at(&state, 0, 0).as_deref(), Some("AUX00"));
    }

    #[test]
    fn two_hex_digits_set_the_value_and_move_down_by_the_edit_step() {
        let (dir, mut state) = editing_on("cmd-hex", (0, 0), CursorPart::CommandValue);
        state.press(Key::Hex(3));
        assert_eq!(
            state.toast.take().as_deref(),
            Some("no command here: pick its type first"),
            "a value needs a type"
        );
        state.part = CursorPart::CommandType;
        letters(&mut state, "D");
        state.part = CursorPart::CommandValue;
        state.press(Key::Hex(0xA));
        assert_eq!(state.typed_command_value().as_deref(), Some("A_"));
        state.press(Key::Hex(3));
        assert_eq!(cmd_at(&state, 0, 0).as_deref(), Some("DELA3"));
        assert!(on_disk(&dir).contains(r#"{ note = "C4", cmd = "DELA3" }"#));
        assert_eq!(state.cursor, (0, state.edit_step));
        // Enter writes one digit as the value.
        state.move_cursor((0, 0), false);
        state.press(Key::Hex(7));
        state.press(Key::Insert);
        assert_eq!(cmd_at(&state, 0, 0).as_deref(), Some("DEL07"));
    }

    #[test]
    fn ctrl_arrows_on_the_value_add_one_and_sixteen_clamped_to_a_byte() {
        let (_dir, mut state) = editing_on("cmd-nudge", (0, 1), CursorPart::CommandValue);
        state.press(Key::Nudge { fine: 1, coarse: 0 });
        assert!(state.toast.take().is_some(), "no command to change");
        assert_eq!(cmd_at(&state, 0, 1), None);
        state.part = CursorPart::CommandType;
        letters(&mut state, "K");
        state.part = CursorPart::CommandValue;
        let nudge = |state: &mut State, fine, coarse| {
            state.press(Key::Nudge { fine, coarse });
            cmd_at(state, 0, 1).unwrap()
        };
        assert_eq!(nudge(&mut state, 1, 0), "KIL01");
        assert_eq!(nudge(&mut state, 0, 1), "KIL11");
        assert_eq!(nudge(&mut state, -1, 0), "KIL10");
        assert_eq!(nudge(&mut state, 0, -2), "KIL00", "clamped at 00");
        for _ in 0..17 {
            nudge(&mut state, 0, 1);
        }
        assert_eq!(
            cmd_at(&state, 0, 1).as_deref(),
            Some("KILFF"),
            "clamped at FF"
        );
    }

    #[test]
    fn ctrl_arrows_change_every_selected_command_value_as_one_undo() {
        let (_dir, mut state) = editing_on("cmd-nudge-sel", (0, 0), CursorPart::CommandType);
        letters(&mut state, "D");
        state.move_cursor((0, 2), false);
        letters(&mut state, "K");
        state.move_cursor((0, 0), false);
        state.part = CursorPart::CommandValue;
        state.step_cursor(0, 3, true);
        state.press(Key::Nudge { fine: 0, coarse: 1 });
        let cmds = |state: &State| (0..4).map(|r| cmd_at(state, 0, r)).collect::<Vec<_>>();
        let s = |t: &str| Some(t.to_string());
        assert_eq!(cmds(&state), [s("DEL10"), None, s("KIL10"), None]);
        state.press(Key::Undo);
        assert_eq!(cmds(&state), [s("DEL00"), None, s("KIL00"), None]);
        state.press(Key::Redo);
        assert_eq!(cmds(&state), [s("DEL10"), None, s("KIL10"), None]);
    }

    #[test]
    fn delete_on_a_command_part_clears_the_command_and_keeps_the_step() {
        let (dir, mut state) = editing_on("cmd-delete", (0, 0), CursorPart::CommandType);
        letters(&mut state, "D");
        state.move_cursor((0, 1), false);
        letters(&mut state, "K");
        state.press(Key::Delete);
        assert_eq!(cmd_at(&state, 0, 1), None);
        assert_eq!(steps(&state, 0)[2], note(64), "no step moved up");
        state.part = CursorPart::CommandValue;
        state.move_cursor((0, 0), false);
        state.step_cursor(0, 1, true);
        state.press(Key::Undo);
        state.press(Key::Delete);
        assert_eq!((cmd_at(&state, 0, 0), cmd_at(&state, 0, 1)), (None, None));
        state.press(Key::Undo);
        assert_eq!(cmd_at(&state, 0, 0).as_deref(), Some("DEL00"));
        assert_eq!(cmd_at(&state, 0, 1).as_deref(), Some("KIL00"), "one undo");
        assert!(on_disk(&dir).contains(r#"cmd = "KIL00""#));
    }

    #[test]
    fn a_note_rest_or_tie_typed_over_a_step_keeps_a_command_it_allows() {
        let (_dir, mut state) = editing_on("cmd-keep", (0, 0), CursorPart::CommandType);
        letters(&mut state, "D");
        state.part = CursorPart::Note;
        state.press(Key::Piano(62));
        assert_eq!(
            cmd_at(&state, 0, 0).as_deref(),
            Some("DEL00"),
            "M8 keeps it"
        );
        state.move_cursor((0, 0), false);
        state.press(Key::Rest);
        assert_eq!(
            steps(&state, 0)[0].kind(),
            crate::step_command::StepKind::Rest
        );
        assert_eq!(cmd_at(&state, 0, 0).as_deref(), Some("DEL00"));
        // PSL goes on a note only: a tie typed over it drops it, and says so.
        state.move_cursor((0, 2), false);
        state.part = CursorPart::CommandType;
        letters(&mut state, "PS");
        state.part = CursorPart::Note;
        state.press(Key::Tie);
        assert_eq!(steps(&state, 0)[2], Step::TIE);
        assert_eq!(
            state.toast.take().as_deref(),
            Some("PSL00 dropped: a tie doesn't take PSL")
        );
    }

    #[test]
    fn the_step_panel_shows_the_cursor_commands_help_line() {
        let (_dir, mut state) = editing_on("cmd-help", (0, 1), CursorPart::CommandType);
        assert_eq!(
            state.command_lines(),
            [
                "cmd --".to_string(),
                "type a letter, or ctrl+up/down".into()
            ]
        );
        letters(&mut state, "K");
        state.part = CursorPart::CommandValue;
        state.press(Key::Hex(0));
        state.press(Key::Hex(3));
        state.move_cursor((0, 1), false);
        assert_eq!(
            state.command_lines(),
            [
                "cmd KIL03".to_string(),
                "stop the voice dead after xx ticks".into()
            ]
        );
        state.move_cursor((0, 0), false);
        state.part = CursorPart::CommandType;
        letters(&mut state, "T");
        assert_eq!(
            state.command_lines(),
            ["T: TPO TBR".to_string(), "enter: TPO".into()]
        );
    }

    #[test]
    fn every_command_help_line_fits_the_step_panel_at_half_size() {
        let tiny = |s| {
            crate::font::bundled_for_measuring()
                .measure_text(s, TINY, 0.0)
                .x
        };
        for info in crate::step_command::COMMANDS {
            assert!(tiny(info.help) <= STEP_W - 6.0, "{}", info.help);
        }
    }

    #[test]
    fn a_playing_pattern_plays_an_edited_command() {
        let _guard = crate::audio_engine::lock_engine_for_test();
        let dir = song_project("live-cmd");
        let mut state = State::new(Some(&dir.0), true);
        assert_eq!(state.play(0), None);
        state.press(Key::ToggleEdit);
        state.part = CursorPart::CommandType;
        letters(&mut state, "K");
        let compiled = crate::pattern_registry::compiled(state.playing.unwrap()).unwrap();
        assert_eq!(
            compiled.tracks[0].steps[0]
                .cmd()
                .map(|c| c.to_string())
                .as_deref(),
            Some("KIL00")
        );
        state.stop();
        crate::pattern_registry::stop_all();
    }

    #[test]
    fn shift_left_and_right_extend_the_selection_a_whole_track_keeping_the_part() {
        let (_dir, mut state) = opened("parts-shift", PATTERN);
        state.step_cursor(1, 0, false);
        state.step_cursor(1, 0, true);
        assert_eq!((state.cursor, state.part), ((1, 0), CursorPart::Volume));
        assert_eq!(
            state.selection(),
            Some(pattern_doc::Selection::between((0, 0), (1, 0)))
        );
        state.step_cursor(1, 0, true);
        assert_eq!(state.cursor, (1, 0), "the last track is the end");
        state.step_cursor(-1, 0, true);
        assert_eq!((state.cursor, state.part), ((0, 0), CursorPart::Volume));
    }

    #[test]
    fn a_click_picks_the_part_under_the_pointer() {
        let cell = Rectangle::new(100.0, 50.0, GRID.col_w, GRID.row_h);
        let at = |x, y| Vector2::new(x, y);
        let (top, bottom) = (52.0, 70.0);
        for two_line in [false, true] {
            assert_eq!(part_at(cell, at(108.0, bottom), two_line), CursorPart::Note);
            assert_eq!(
                part_at(cell, at(100.0 + SLIDE_MARK_X, top), two_line),
                CursorPart::Note,
                "the slide mark"
            );
            assert_eq!(part_at(cell, at(162.0, top), two_line), CursorPart::Volume);
        }
        assert_eq!(
            part_at(cell, at(162.0, bottom), false),
            CursorPart::Volume,
            "a cell without a command is all volume on the right"
        );
        assert_eq!(
            part_at(cell, at(100.0 + VOLUME_X + 6.0, bottom), true),
            CursorPart::CommandType,
            "on the command's type"
        );
        assert_eq!(
            part_at(cell, at(100.0 + COMMAND_VALUE_X + 6.0, bottom), true),
            CursorPart::CommandValue,
            "on its value"
        );
        // The parts tile the cell, and the cursor draws around each.
        let rect = |part, two_line| part_rect(cell, part, two_line);
        let (note, vol) = (
            rect(CursorPart::Note, false),
            rect(CursorPart::Volume, false),
        );
        assert_eq!((note.x, note.x + note.width), (cell.x, vol.x));
        assert_eq!(vol.x + vol.width, cell.x + cell.width);
        assert_eq!(vol.height, cell.height);
        let vol = rect(CursorPart::Volume, true);
        let kind = rect(CursorPart::CommandType, true);
        let value = rect(CursorPart::CommandValue, true);
        assert_eq!(vol.y + vol.height, kind.y);
        assert_eq!((kind.x, kind.x + kind.width), (vol.x, value.x));
        assert_eq!(value.x + value.width, cell.x + cell.width);
        assert_eq!(kind.y + kind.height, cell.y + cell.height);
        let (_dir, mut state) = opened("click-part", PATTERN);
        state.press_cell((1, 0), CursorPart::Volume, false);
        assert_eq!((state.cursor, state.part), ((1, 0), CursorPart::Volume));
    }

    #[test]
    fn a_mouse_drag_selects_from_the_pressed_cell_to_the_cell_under_the_mouse() {
        let (_dir, mut state) = opened("drag", PATTERN);
        state.press_cell((1, 0), CursorPart::Note, false);
        assert_eq!(state.selection(), None, "a click alone selects nothing");
        state.drag_to((0, 2));
        assert_eq!(state.cursor, (0, 2));
        assert_eq!(
            state.selection(),
            Some(pattern_doc::Selection::between((1, 0), (0, 2)))
        );
        state.release_drag();
        state.drag_to((0, 3));
        assert_eq!(state.cursor, (0, 2), "the drag ended at the release");
        // A new press drops the selection.
        state.press_cell((0, 1), CursorPart::Note, false);
        assert_eq!(state.selection(), None);
    }

    #[test]
    fn a_copied_selection_pastes_at_the_cursor_and_one_undo_takes_it_back() {
        let (dir, mut state) = opened("paste", PATTERN);
        // Copying works in play mode; pasting needs edit mode.
        state.move_cursor((0, 2), true);
        state.press(Key::Copy);
        state.move_cursor((0, 1), false);
        state.press(Key::Paste);
        assert_eq!(on_disk(&dir), PATTERN);
        state.press(Key::ToggleEdit);
        state.press(Key::Paste);
        let c4 = Step::Note {
            midi: 60,
            volume: None,
            slide: None,
            cmd: None,
        };
        let e4 = Step::Note {
            midi: 64,
            volume: None,
            slide: None,
            cmd: None,
        };
        // Rows 0-2 land on rows 1-3; the third is clipped at the track's end.
        assert_eq!(steps(&state, 0), [c4, c4, Step::REST, e4]);
        assert_eq!(
            pattern_doc::load(&on_disk(&dir)).unwrap(),
            *state.pattern().unwrap()
        );
        state.press(Key::Undo);
        assert_eq!(steps(&state, 0), [c4, Step::REST, e4, Step::TIE]);
    }

    #[test]
    fn backspace_over_a_selection_writes_rests_across_it() {
        let (_dir, mut state) = opened("clear", PATTERN);
        state.press(Key::ToggleEdit);
        state.move_cursor((0, 2), false);
        state.move_cursor((0, 3), true);
        state.press(Key::Rest);
        assert_eq!(steps(&state, 0)[2..], [Step::REST, Step::REST]);
        assert_eq!(state.cursor, (0, 3), "the cursor stays");
        assert_eq!(
            steps(&state, 1),
            [Step::Note {
                midi: 36,
                volume: None,
                slide: None,
                cmd: None
            }]
        );
        assert!(state.selection().is_some(), "the selection stays");
    }

    #[test]
    fn ctrl_arrows_transpose_every_selected_note_as_one_undo() {
        let (dir, mut state) = opened("transpose-selection", PATTERN);
        state.press(Key::ToggleEdit);
        state.move_cursor((1, 3), true);
        state.press(Key::Nudge { fine: 2, coarse: 0 });
        let n = |midi| Step::Note {
            cmd: None,
            midi,
            volume: None,
            slide: None,
        };
        // Rests, ties and rows past bass's end stay as they are.
        assert_eq!(steps(&state, 0), [n(62), Step::REST, n(66), Step::TIE]);
        assert_eq!(steps(&state, 1), [n(38)]);
        assert_eq!(
            pattern_doc::load(&on_disk(&dir)).unwrap(),
            *state.pattern().unwrap()
        );
        state.press(Key::Undo);
        assert_eq!(steps(&state, 0), [n(60), Step::REST, n(64), Step::TIE]);
        assert_eq!(steps(&state, 1), [n(36)]);
    }

    #[test]
    fn ctrl_e_sets_every_selected_tracks_end_as_one_undo() {
        let (_dir, mut state) = opened("set-end-selection", PATTERN);
        state.press(Key::ToggleEdit);
        state.move_cursor((0, 1), false);
        state.move_cursor((1, 1), true);
        state.press(Key::SetEnd);
        assert_eq!(steps(&state, 0).len(), 2);
        assert_eq!(steps(&state, 1).len(), 2);
        state.press(Key::Undo);
        assert_eq!(steps(&state, 0).len(), 4);
        assert_eq!(steps(&state, 1).len(), 1);
    }

    #[test]
    fn a_selection_past_a_tracks_end_copies_and_fills_only_its_steps() {
        let (_dir, mut state) = opened("select-past-end", PATTERN);
        state.press(Key::ToggleEdit);
        state.move_cursor((1, 0), false);
        state.move_cursor((1, 5), true);
        assert_eq!(state.cursor, (1, 5));
        state.press(Key::Rest);
        assert_eq!(steps(&state, 1), [Step::REST], "no track grows");
    }

    #[test]
    fn a_selection_loop_plays_only_its_rows() {
        let pattern = pattern_doc::load(PATTERN).unwrap();
        let looped = loop_rows(&pattern, 1, 2);
        assert!(looped.looping);
        let e4 = Step::Note {
            midi: 64,
            volume: None,
            slide: None,
            cmd: None,
        };
        assert_eq!(looped.tracks[0].steps, [Step::REST, e4]);
        // bass ends before row 1: it rests through the loop.
        assert_eq!(looped.tracks[1].steps, [Step::REST, Step::REST]);
        assert_eq!(looped.tracks[1].patch, "bass");
    }

    /// A project with `patterns/song.lua` (one `lead` track) and its patch.
    fn song_project(tag: &str) -> TempDir {
        let dir = TempDir::new(tag);
        std::fs::create_dir_all(dir.0.join("patterns")).unwrap();
        std::fs::create_dir_all(dir.0.join("instruments")).unwrap();
        std::fs::write(
            dir.0.join("patterns/song.lua"),
            r#"return {
  tracks = { lead = "C4, E4, G4, C5" },
  opts = { bpm = 120, instruments = { lead = require("instruments.lead") } },
}"#,
        )
        .unwrap();
        std::fs::write(
            dir.0.join("instruments/lead.lua"),
            "return { volume = 0.25 }",
        )
        .unwrap();
        dir
    }

    fn playing_lead_volume(state: &State) -> Option<f32> {
        let compiled = crate::pattern_registry::compiled(state.playing?)?;
        compiled
            .tracks
            .iter()
            .find(|t| t.name == "lead")?
            .patch
            .volume
    }

    #[test]
    fn a_saved_patch_reloads_into_the_playing_pattern() {
        let _guard = crate::audio_engine::lock_engine_for_test();
        let dir = song_project("reload");
        let mut state = State::new(Some(&dir.0), true);
        assert_eq!(state.play(0), None);
        tick(&mut state);
        assert_eq!(playing_lead_volume(&state), Some(0.25));

        std::fs::write(
            dir.0.join("instruments/lead.lua"),
            "return { volume = 0.5 }",
        )
        .unwrap();
        tick(&mut state);
        assert!(state.playing.is_some(), "playback carries on");
        assert_eq!(playing_lead_volume(&state), Some(0.5));
        assert_eq!(state.patches.error("lead"), None);

        state.stop();
        crate::pattern_registry::stop_all();
    }

    #[test]
    fn a_patch_that_stops_loading_is_an_error_until_it_is_fixed() {
        let _guard = crate::audio_engine::lock_engine_for_test();
        let dir = song_project("broken");
        let mut state = State::new(Some(&dir.0), true);
        assert_eq!(state.play(0), None);
        tick(&mut state);

        let lead = dir.0.join("instruments/lead.lua");
        std::fs::remove_file(&lead).unwrap();
        tick(&mut state);
        assert_eq!(state.patches.error("lead"), Some("missing"));
        assert!(state.playing.is_some(), "playback carries on");
        assert_eq!(
            playing_lead_volume(&state),
            Some(0.25),
            "with the last good patch"
        );

        std::fs::write(&lead, "return { volume = 2 * 0.5 }").unwrap();
        tick(&mut state);
        assert_eq!(
            state.patches.error("lead"),
            Some("read-only: `*` on line 1 isn't plain data")
        );

        std::fs::write(&lead, "return { volume = 0.75 }").unwrap();
        tick(&mut state);
        assert_eq!(state.patches.error("lead"), None);
        assert_eq!(playing_lead_volume(&state), Some(0.75));

        state.stop();
        crate::pattern_registry::stop_all();
    }

    /// A two-part instrument, a held saw over a delayed, pinned hi-hat
    /// whose level an ADSR modulator holds.
    const TWO_PART_LEAD: &str = "return {
  volume = 0.5,
  parts = {
    { model = synth.VA, shape = synth.AHD },
    { model = synth.HI_HAT, pin = 8000, delay = 20,
      mods = { { shape = synth.ADSR, dest = synth.LEVEL } } },
  },
}";

    #[test]
    fn a_saved_two_part_instrument_plays_in_the_preview_and_reloads_on_save() {
        let _guard = crate::audio_engine::lock_engine_for_test();
        let dir = song_project("two-part");
        let lead = dir.0.join("instruments/lead.lua");
        std::fs::write(&lead, TWO_PART_LEAD).unwrap();
        let mut state = State::new(Some(&dir.0), true);
        assert_eq!(state.play(0), None);
        tick(&mut state);
        let playing = |state: &State| {
            let compiled = crate::pattern_registry::compiled(state.playing.unwrap()).unwrap();
            let track = compiled.tracks.iter().find(|t| t.name == "lead").unwrap();
            track.patch
        };
        let patch = playing(&state);
        assert_eq!(patch.volume, Some(0.5));
        let hat = patch.parts[1].expect("the second part plays");
        assert_eq!((hat.pin_hz, hat.delay_ms), (Some(8000.0), Some(20.0)));
        assert_eq!(
            state.patches.sustains("lead"),
            Some(true),
            "its ADSR modulator holds"
        );

        // A longer file: Windows can stamp both writes with one time, and
        // the reload sees a save by its time or length.
        std::fs::write(&lead, TWO_PART_LEAD.replace("delay = 20", "delay = 140")).unwrap();
        tick(&mut state);
        assert_eq!(playing(&state).parts[1].unwrap().delay_ms, Some(140.0));
        assert_eq!(state.patches.error("lead"), None);

        state.stop();
        crate::pattern_registry::stop_all();
    }

    #[test]
    fn an_instrument_linking_a_word_file_plays_in_the_preview() {
        let _guard = crate::audio_engine::lock_engine_for_test();
        let dir = song_project("words");
        std::fs::create_dir_all(dir.0.join("words")).unwrap();
        std::fs::write(
            dir.0.join("words/hello.lua"),
            "return \"a7e832cccd6cdffce6378707\"",
        )
        .unwrap();
        std::fs::write(
            dir.0.join("instruments/lead.lua"),
            "return { model = synth.SPEECH, words = { require(\"words.hello\") } }",
        )
        .unwrap();
        let mut state = State::new(Some(&dir.0), true);
        assert_eq!(state.play(0), None);
        tick(&mut state);
        assert_eq!(state.patches.error("lead"), None);
        let compiled = crate::pattern_registry::compiled(state.playing.unwrap()).unwrap();
        let lead = compiled.tracks.iter().find(|t| t.name == "lead").unwrap();
        assert!(
            lead.patch.parts[0].unwrap().words.is_some(),
            "it speaks the word"
        );

        state.stop();
        crate::pattern_registry::stop_all();
    }

    fn read(dir: &TempDir, rel: &str) -> Option<String> {
        std::fs::read_to_string(dir.0.join(rel)).ok()
    }

    #[test]
    fn a_new_pattern_is_saved_at_once_as_the_next_free_pattern_n() {
        let dir = TempDir::new("new-pattern");
        let mut state = State::new(Some(&dir.0), false);
        assert!(state.files.names().is_empty(), "the empty state shows");

        assert_eq!(state.create_pattern(), "created patterns/pattern_1.lua");
        let empty = pattern_doc::save(&pattern_doc::new_pattern());
        assert_eq!(read(&dir, "patterns/pattern_1.lua"), Some(empty));
        assert_eq!(state.files.picked_name(), Some("pattern_1"));
        assert!(state.pattern().unwrap().tracks.is_empty());

        assert_eq!(state.create_pattern(), "created patterns/pattern_2.lua");
        assert_eq!(state.files.picked_name(), Some("pattern_2"));
        assert_eq!(state.files.names(), ["pattern_1", "pattern_2"]);
    }

    #[test]
    fn deleting_a_pattern_takes_a_second_click_and_opens_the_next() {
        let dir = TempDir::new("delete-pattern");
        let mut state = State::new(Some(&dir.0), false);
        state.create_pattern();
        state.create_pattern();
        state.select_pattern("pattern_1");

        // The first click only asks.
        state.press_delete();
        assert!(read(&dir, "patterns/pattern_1.lua").is_some());
        assert!(state.toast.take().is_some_and(|t| t.contains("again")));

        state.press_delete();
        assert_eq!(read(&dir, "patterns/pattern_1.lua"), None);
        assert_eq!(state.files.names(), ["pattern_2"]);
        assert_eq!(state.files.picked_name(), Some("pattern_2"));
    }

    #[test]
    fn an_unconfirmed_delete_lapses() {
        let dir = TempDir::new("delete-lapses");
        let mut state = State::new(Some(&dir.0), false);
        state.create_pattern();
        state.press_delete();
        state.tick_delete(editor_file::ConfirmDelete::SECS + 0.1);
        state.press_delete();
        assert!(
            read(&dir, "patterns/pattern_1.lua").is_some(),
            "asked again"
        );
    }

    #[test]
    fn deleting_the_last_pattern_leaves_the_empty_state() {
        let dir = TempDir::new("delete-last");
        let mut state = State::new(Some(&dir.0), false);
        state.create_pattern();
        state.press_delete();
        state.press_delete();
        assert!(state.files.names().is_empty());
        assert!(!state.files.is_open());
    }

    /// `song_project` plus a `bass` patch.
    fn two_patch_project(tag: &str) -> (TempDir, State) {
        let dir = song_project(tag);
        std::fs::write(
            dir.0.join("instruments/bass.lua"),
            "return { volume = 0.5 }",
        )
        .unwrap();
        let state = State::new(Some(&dir.0), false);
        (dir, state)
    }

    fn track_names(state: &State) -> Vec<String> {
        let tracks = &state.pattern().unwrap().tracks;
        tracks.iter().map(|t| t.name.clone()).collect()
    }

    #[test]
    fn the_track_picker_lists_the_patches_and_adds_a_track_outside_edit_mode() {
        let (dir, mut state) = two_patch_project("add-track");
        assert_eq!(state.patch_names(), ["bass", "lead"]);
        state.add_track("bass");
        state.add_track("bass");
        assert_eq!(track_names(&state), ["lead", "bass", "bass_2"]);
        assert_eq!(state.cursor, (2, 0), "the cursor moves to the new track");
        assert_eq!(
            pattern_doc::load(&read(&dir, "patterns/song.lua").unwrap()).unwrap(),
            *state.pattern().unwrap()
        );
    }

    #[test]
    fn tracks_are_renamed_and_removed_and_relinked_and_saved() {
        let (dir, mut state) = two_patch_project("track-edits");
        state.add_track("bass");
        assert_eq!(state.rename_track(1, "low"), None);
        assert_eq!(
            state.rename_track(1, "lead").as_deref(),
            Some("a track named lead already exists")
        );
        state.set_patch(0, "bass");
        state.remove_track(1);
        let pattern = state.pattern().unwrap();
        assert_eq!(track_names(&state), ["lead"]);
        assert_eq!(pattern.tracks[0].patch, "bass");
        assert_eq!(
            pattern_doc::load(&read(&dir, "patterns/song.lua").unwrap()).unwrap(),
            *pattern
        );
    }

    #[test]
    fn a_read_only_pattern_takes_no_track_edits() {
        let (dir, mut state) = opened("read-only-tracks", "return { tracks = 1 + 1 }");
        state.add_track("lead");
        state.remove_track(0);
        assert_eq!(
            read(&dir, "patterns/song.lua").as_deref(),
            Some("return { tracks = 1 + 1 }")
        );
    }

    #[test]
    fn f_keys_jump_mute_and_solo_but_never_change_the_file() {
        let (dir, mut state) = opened("mute-solo", PATTERN);
        let before = std::fs::metadata(dir.0.join("patterns/song.lua"))
            .and_then(|m| m.modified())
            .unwrap();
        state.select_track(1);
        assert_eq!(state.cursor, (1, 0));
        state.select_track(5);
        assert_eq!(state.cursor, (1, 0), "no sixth track");

        state.toggle_mute(0);
        assert_eq!([state.audible(0), state.audible(1)], [false, true]);
        state.toggle_solo(0);
        assert_eq!([state.audible(0), state.audible(1)], [true, false]);
        state.toggle_solo(1);
        assert_eq!([state.audible(0), state.audible(1)], [true, true]);
        state.toggle_solo(0);
        state.toggle_solo(1);
        state.toggle_mute(0);
        assert_eq!([state.audible(0), state.audible(1)], [true, true]);
        state.toggle_mute(7);

        assert_eq!(on_disk(&dir), PATTERN);
        let after = std::fs::metadata(dir.0.join("patterns/song.lua"))
            .and_then(|m| m.modified())
            .unwrap();
        assert_eq!(before, after);
    }

    #[test]
    fn muted_tracks_are_silent_in_the_preview() {
        let _guard = crate::audio_engine::lock_engine_for_test();
        let dir = song_project("mute-preview");
        let mut state = State::new(Some(&dir.0), true);
        let lead_steps = |state: &State| {
            let compiled = crate::pattern_registry::compiled(state.playing.unwrap()).unwrap();
            compiled.tracks[0].steps.clone()
        };
        let rests = vec![crate::pattern::Step::REST; 4];
        state.toggle_mute(0);
        assert_eq!(state.play(0), None);
        assert_eq!(lead_steps(&state), rests);
        // Unmuting while it plays brings the notes back.
        state.toggle_mute(0);
        assert_eq!(
            lead_steps(&state),
            state.pattern().unwrap().tracks[0].engine_steps()
        );
        state.toggle_solo(0);
        assert_ne!(lead_steps(&state), rests, "the soloed track plays");

        // A looped row range: muted, then unmuted to its own rows.
        state.toggle_solo(0);
        state.toggle_mute(0);
        state.move_cursor((0, 1), false);
        assert_eq!(state.play_loop(), None);
        assert_eq!(lead_steps(&state), vec![crate::pattern::Step::REST]);
        state.toggle_mute(0);
        let looped = loop_rows(state.pattern().unwrap(), 1, 1);
        assert_eq!(lead_steps(&state), looped.tracks[0].engine_steps());

        state.stop();
        crate::pattern_registry::stop_all();
    }

    #[test]
    fn edits_reach_the_playing_preview_and_muted_tracks_stay_silent() {
        let _guard = crate::audio_engine::lock_engine_for_test();
        let dir = song_project("live-edit");
        let mut state = State::new(Some(&dir.0), true);
        let lead_steps = |state: &State| {
            let compiled = crate::pattern_registry::compiled(state.playing.unwrap()).unwrap();
            compiled.tracks[0].steps.clone()
        };
        assert_eq!(state.play(0), None);
        state.press(Key::ToggleEdit);
        state.press(Key::Rest);
        assert_eq!(lead_steps(&state)[0], crate::pattern::Step::REST);
        state.press(Key::Undo);
        assert_eq!(
            lead_steps(&state),
            state.pattern().unwrap().tracks[0].engine_steps(),
            "undo is heard too"
        );

        // A muted track takes the edit but stays silent.
        state.toggle_mute(0);
        state.move_cursor((0, 1), false);
        state.press(Key::Tie);
        assert_eq!(steps(&state, 0)[1], Step::TIE);
        assert_eq!(lead_steps(&state), vec![crate::pattern::Step::REST; 4]);

        // A loop plays its own rows of the edited pattern.
        state.toggle_mute(0);
        state.move_cursor((0, 2), false);
        assert_eq!(state.play_loop(), None);
        state.press(Key::Rest);
        assert_eq!(lead_steps(&state), vec![crate::pattern::Step::REST]);

        state.stop();
        crate::pattern_registry::stop_all();
    }

    #[test]
    fn a_note_written_on_a_rest_while_playing_sounds_on_its_next_pass() {
        let _guard = crate::audio_engine::lock_engine_for_test();
        crate::pattern_registry::stop_all();
        let dir = song_project("live-note");
        let mut state = State::new(Some(&dir.0), true);
        state.press(Key::ToggleEdit);
        state.move_cursor((0, 1), false);
        state.press(Key::Rest);
        assert_eq!(state.play(0), None);
        let id = state.playing.unwrap().id();
        // 120 bpm, 4 steps a beat: a step is an eighth of a second.
        let held = |frames| crate::pattern_registry::tests::held_after(id, frames);
        assert_eq!(held(1).len(), 1, "row 0 plays");
        state.move_cursor((0, 1), false);
        state.press(Key::Piano(62));
        assert_eq!(
            held(crate::synth::SAMPLE_RATE as usize / 8 + 1),
            vec![crate::pattern::midi_to_freq(62)],
            "row 1, a rest until now, plays the new note"
        );

        state.stop();
        crate::pattern_registry::stop_all();
    }

    #[test]
    fn a_patch_renamed_in_the_patch_editor_relinks_the_open_pattern_and_keeps_its_undo() {
        let (dir, mut state) = two_patch_project("patch-renamed");
        state.press(Key::ToggleEdit);
        state.press(Key::Rest);
        let renamed = patch_rename::rename(&dir.0, "lead", "melody").unwrap();
        state.patch_renamed("lead", "melody", &renamed.patterns);
        state.sync(0.0);
        assert_eq!(state.pattern().unwrap().tracks[0].patch, "melody");
        assert_eq!(steps(&state, 0)[0], Step::REST, "the edit is still there");
        assert_eq!(
            pattern_doc::load(&on_disk(&dir)).unwrap(),
            *state.pattern().unwrap()
        );
        // Undo takes back the edit, but never the new link.
        state.press(Key::Undo);
        assert_ne!(steps(&state, 0)[0], Step::REST);
        assert!(on_disk(&dir).contains("require(\"instruments.melody\")"));
        assert!(!on_disk(&dir).contains("instruments.lead"));
    }

    #[test]
    fn open_in_patch_editor_asks_for_the_tracks_patch() {
        let (_dir, mut state) = two_patch_project("open-patch");
        state.add_track("bass");
        state.open_patch(1);
        assert_eq!(state.take_open_patch().as_deref(), Some("bass"));
        assert_eq!(state.take_open_patch(), None);
    }

    #[test]
    fn a_missing_or_read_only_patch_is_why_the_preview_cant_play() {
        let dir = TempDir::new("missing");
        std::fs::write(dir.0.join("lead.lua"), "return { volume = 0.25 }").unwrap();
        let pattern = pattern_doc::load(PATTERN).unwrap();
        assert_eq!(
            compile_preview(&pattern, &dir.0).unwrap_err(),
            "can't play: instrument `bass` is missing"
        );
        std::fs::write(dir.0.join("bass.lua"), "return { volume = 2 * 0.5 }").unwrap();
        assert_eq!(
            compile_preview(&pattern, &dir.0).unwrap_err(),
            "can't play: instrument `bass` is read-only: `*` on line 1 isn't plain data"
        );
    }

    /// Three notes and a tie on `lead`, none with a step volume.
    const RAMP: &str = r#"return {
  tracks = { lead = "C4, E4, G4, &" },
  opts = { instruments = { lead = require("instruments.lead") } },
}"#;

    fn volume(state: &State, row: usize) -> Option<f32> {
        match steps(state, 0)[row] {
            Step::Note { volume, .. } | Step::Tie { volume, .. } => volume,
            Step::Rest { .. } => panic!("row {row} is a rest"),
        }
    }

    #[test]
    fn the_step_volume_encoder_sets_the_cursor_notes_volume() {
        let (dir, mut state) = opened("step-vol", RAMP);
        state.press(Key::ToggleEdit);
        // A note without one starts from 1, its patch's level.
        assert_eq!(state.knob_value(Knob::StepVolume), Some(1.0));
        state.type_knob(Knob::StepVolume, "0.5");
        assert_eq!(volume(&state, 0), Some(0.5));
        assert!(on_disk(&dir).contains(r#"{ note = "C4", volume = 0.5 }"#));

        // A drag is one undo.
        state.knob(Knob::StepVolume, Action::Begin);
        state.knob(Knob::StepVolume, wheel(-3.0, false));
        state.knob(Knob::StepVolume, wheel(-3.0, false));
        state.knob(Knob::StepVolume, Action::End);
        assert!(volume(&state, 0).unwrap() < 0.5);
        state.press(Key::Undo);
        assert_eq!(volume(&state, 0), Some(0.5));
        assert!(on_disk(&dir).contains(r#"{ note = "C4", volume = 0.5 }"#));
    }

    #[test]
    fn the_step_volume_encoder_works_in_play_mode_too() {
        let (dir, mut state) = opened("step-vol-play", RAMP);
        assert!(!state.editing);
        assert_eq!(state.knob_value(Knob::StepVolume), Some(1.0));
        state.type_knob(Knob::StepVolume, "0.4");
        assert_eq!(volume(&state, 0), Some(0.4));
        assert!(on_disk(&dir).contains(r#"{ note = "C4", volume = 0.4 }"#));
    }

    #[test]
    fn a_read_only_file_has_no_step_volume_encoder() {
        let text = RAMP.replace("opts = {", "opts = { tempo = 1,");
        let (dir, mut state) = opened("step-vol-read-only", &text);
        assert_eq!(state.knob_value(Knob::StepVolume), None);
        state.type_knob(Knob::StepVolume, "0.4");
        assert_eq!(on_disk(&dir), text);
    }

    #[test]
    fn the_step_volume_encoder_sets_a_ties_volume() {
        let (dir, mut state) = opened("step-vol-tie", RAMP);
        state.press(Key::ToggleEdit);
        state.move_cursor((0, 2), false);
        state.type_knob(Knob::StepVolume, "0.6");
        // A tie without one starts from what the note it holds plays at.
        state.move_cursor((0, 3), false);
        assert_eq!(state.step_volume_label(), "step vol --");
        assert_eq!(state.knob_value(Knob::StepVolume), Some(0.6));
        state.type_knob(Knob::StepVolume, "0.25");
        assert_eq!(volume(&state, 3), Some(0.25));
        assert_eq!(state.step_volume_label(), "step vol 0.25");
        assert!(on_disk(&dir).contains(r#"{ note = "&", volume = 0.25 }"#));
    }

    /// Types `digits` on the volume part.
    fn type_volume(state: &mut State, digits: &str) {
        for d in digits.bytes() {
            state.press(Key::Digit(d - b'0'));
        }
    }

    #[test]
    fn three_digits_on_the_volume_part_write_the_volume_and_move_by_the_edit_step() {
        let (dir, mut state) = opened("typed-vol", RAMP);
        state.press(Key::ToggleEdit);
        state.step_cursor(1, 0, false);
        type_volume(&mut state, "08");
        assert_eq!(
            volume(&state, 0),
            None,
            "not written before the third digit"
        );
        assert_eq!(state.cursor, (0, 0));
        type_volume(&mut state, "0");
        assert_eq!(volume(&state, 0), Some(0.8));
        assert!(on_disk(&dir).contains(r#"{ note = "C4", volume = 0.8 }"#));
        assert_eq!((state.cursor, state.part), ((0, 1), CursorPart::Volume));

        // A tie takes one too, and each write is one undo.
        state.move_cursor((0, 3), false);
        type_volume(&mut state, "045");
        assert!(on_disk(&dir).contains(r#"{ note = "&", volume = 0.45 }"#));
        state.press(Key::Undo);
        assert_eq!(volume(&state, 3), None);
        assert_eq!(volume(&state, 0), Some(0.8));
    }

    #[test]
    fn a_typed_volume_sets_only_the_cursors_step_never_the_selection() {
        let (_dir, mut state) = opened("typed-vol-sel", RAMP);
        state.press(Key::ToggleEdit);
        state.step_cursor(1, 0, false);
        state.step_cursor(0, 2, true);
        type_volume(&mut state, "050");
        assert_eq!(
            [volume(&state, 0), volume(&state, 1), volume(&state, 2)],
            [None, None, Some(0.5)]
        );
    }

    #[test]
    fn a_partial_volume_shows_its_digits_and_enter_backspace_and_esc_act_on_them() {
        let (_dir, mut state) = opened("typed-vol-partial", RAMP);
        state.press(Key::ToggleEdit);
        state.step_cursor(1, 0, false);
        type_volume(&mut state, "08");
        assert_eq!(state.typed_volume(), Some("08_".into()));
        // Backspace takes a digit back, not the step.
        state.press(Key::Rest);
        assert_eq!(state.typed_volume(), Some("0__".into()));
        type_volume(&mut state, "8");
        // Enter writes what's typed, and inserts nothing.
        state.press(Key::Insert);
        assert_eq!(volume(&state, 0), Some(0.08));
        assert_eq!(steps(&state, 0).len(), 4);
        assert_eq!(state.typed_volume(), None);
        assert_eq!(state.cursor, (0, 1));

        // Esc cancels, staying in edit mode.
        type_volume(&mut state, "5");
        state.press(Key::ToggleEdit);
        assert!(state.editing);
        assert_eq!(state.typed_volume(), None);
        assert_eq!(volume(&state, 1), None);

        // Above 100 is 100: the patch's level, a bare note.
        type_volume(&mut state, "250");
        assert_eq!(volume(&state, 1), None);
    }

    #[test]
    fn a_half_typed_volume_is_dropped_when_the_cursor_jumps_or_the_mode_button_is_clicked() {
        let (dir, mut state) = opened("typed-vol-jump", PATTERN);
        state.press(Key::ToggleEdit);
        state.step_cursor(1, 0, false);
        type_volume(&mut state, "5");
        state.select_track(1);
        assert_eq!(state.typed_volume(), None, "F2 drops it");

        // The mode button switches the mode, typing or not.
        type_volume(&mut state, "5");
        assert!(state.click_header(centre(toolbar().mode)));
        assert!(!state.editing);
        assert_eq!(state.typed_volume(), None);
        assert_eq!(on_disk(&dir), PATTERN);
    }

    #[test]
    fn backspace_past_the_first_typed_digit_never_writes_a_rest() {
        let (_dir, mut state) = opened("typed-vol-bksp", RAMP);
        state.press(Key::ToggleEdit);
        state.step_cursor(1, 0, false);
        type_volume(&mut state, "5");
        state.press(Key::Rest);
        state.press(Key::Rest);
        assert_eq!(state.typed_volume(), Some("___".into()));
        assert!(matches!(steps(&state, 0)[0], Step::Note { .. }));
        // Enter with nothing typed writes nothing; Esc closes the entry.
        state.press(Key::Insert);
        assert_eq!(state.typed_volume(), None);
        assert_eq!(volume(&state, 0), None);
        assert_eq!(steps(&state, 0).len(), 4);
    }

    #[test]
    fn a_volume_typed_on_a_rest_or_in_play_mode_is_refused() {
        let text = RAMP.replace("G4, &", "G4, -");
        let (dir, mut state) = opened("typed-vol-rest", &text);
        state.step_cursor(1, 0, false);
        state.press(Key::Digit(5));
        assert!(state.toast.take().is_some_and(|t| t.contains("edit mode")));
        state.press(Key::ToggleEdit);
        state.move_cursor((0, 3), false);
        type_volume(&mut state, "050");
        assert!(state.toast.take().is_some_and(|t| t.contains("rest")));
        assert_eq!(state.typed_volume(), None);
        assert_eq!(state.cursor, (0, 3));
        assert_eq!(on_disk(&dir), text);
    }

    #[test]
    fn rests_have_no_step_volume_encoder() {
        let text = RAMP.replace("G4, &", "G4, -");
        let (dir, mut state) = opened("step-vol-rest", &text);
        state.press(Key::ToggleEdit);
        state.move_cursor((0, 3), false);
        assert_eq!(state.knob_value(Knob::StepVolume), None);
        state.type_knob(Knob::StepVolume, "0.5");
        assert_eq!(on_disk(&dir), text);
    }

    #[test]
    fn ctrl_i_interpolates_the_selected_notes_as_one_undo() {
        let (_dir, mut state) = opened("interpolate", RAMP);
        state.press(Key::ToggleEdit);
        state.type_knob(Knob::StepVolume, "0.2");
        state.move_cursor((0, 2), false);
        state.type_knob(Knob::StepVolume, "0.6");
        // Rows 0-2.
        state.move_cursor((0, 0), false);
        state.move_cursor((0, 2), true);
        state.press(Key::Interpolate);
        assert_eq!(volume(&state, 1), Some(0.4));
        state.press(Key::Undo);
        assert_eq!(volume(&state, 1), None);
        assert_eq!(volume(&state, 2), Some(0.6));
    }

    /// RAMP in edit mode with `CUT00` on row 0 and `CUT30` on row 3, rows
    /// 0-3 selected and the cursor on `part`.
    fn cut_ends_selected(tag: &str, part: CursorPart) -> (TempDir, State) {
        let (dir, mut state) = opened(tag, RAMP);
        state.press(Key::ToggleEdit);
        for (row, high) in [(0, 0), (3, 3)] {
            state.move_cursor((0, row), false);
            state.part = CursorPart::CommandType;
            letters(&mut state, "CU");
            state.part = CursorPart::CommandValue;
            state.press(Key::Hex(high));
            state.press(Key::Hex(0));
        }
        // On the tie "C" already wrote CUT: the "U" after it was refused.
        state.toast = None;
        state.move_cursor((0, 0), false);
        state.move_cursor((0, 3), true);
        state.part = part;
        (dir, state)
    }

    #[test]
    fn ctrl_i_on_a_command_part_interpolates_the_command_values_as_one_undo() {
        for part in [CursorPart::CommandType, CursorPart::CommandValue] {
            let (_dir, mut state) = cut_ends_selected("interpolate-cmd", part);
            state.press(Key::Interpolate);
            let cmds: Vec<_> = (0..4).map(|row| cmd_at(&state, 0, row)).collect();
            assert_eq!(
                cmds,
                ["CUT00", "CUT10", "CUT20", "CUT30"].map(|c| Some(c.into()))
            );
            assert_eq!(volume(&state, 1), None, "the volumes stay");
            state.press(Key::Undo);
            assert_eq!(cmd_at(&state, 0, 1), None);
            assert_eq!(cmd_at(&state, 0, 3).as_deref(), Some("CUT30"));
        }
    }

    #[test]
    fn ctrl_i_on_a_command_part_without_one_type_at_both_ends_says_so() {
        let (dir, mut state) = cut_ends_selected("interpolate-cmd-none", CursorPart::CommandValue);
        state.move_cursor((0, 0), false);
        state.move_cursor((0, 2), true);
        let before = on_disk(&dir);
        state.press(Key::Interpolate);
        assert_eq!(
            state.toast.take().as_deref(),
            Some("select from a command to a later one of the same type to interpolate")
        );
        assert_eq!(on_disk(&dir), before);
    }

    /// RAMP with step volumes 0.2 and 0.9 on rows 0 and 1 (row 2 has
    /// none: its patch plays at 1), rows 0-3 selected.
    fn ramp_selected(tag: &str) -> (TempDir, State) {
        let (dir, mut state) = opened(tag, RAMP);
        state.type_knob(Knob::StepVolume, "0.2");
        state.move_cursor((0, 1), false);
        state.type_knob(Knob::StepVolume, "0.9");
        state.move_cursor((0, 0), false);
        state.move_cursor((0, 3), true);
        (dir, state)
    }

    fn volumes(state: &State) -> [Option<f32>; 3] {
        [volume(state, 0), volume(state, 1), volume(state, 2)]
    }

    #[test]
    fn over_a_selection_the_step_volume_knob_adds_to_every_note() {
        let (dir, mut state) = ramp_selected("step-vol-relative");
        // Relative: it shows the change, 0 before a turn.
        assert_eq!(state.knob_value(Knob::StepVolume), Some(0.0));
        state.knob(Knob::StepVolume, Action::Begin);
        state.knob(Knob::StepVolume, wheel(10.0, false));
        assert_eq!(state.knob_value(Knob::StepVolume), Some(0.2));
        // Each note stops at 1 (bare) on its own.
        assert_eq!(volumes(&state), [Some(0.4), None, None]);
        // Turning back works from the drag's start: row 1 isn't stuck at 1.
        state.knob(Knob::StepVolume, wheel(-7.5, false));
        state.knob(Knob::StepVolume, Action::End);
        assert_eq!(volumes(&state), [Some(0.25), Some(0.95), None]);
        assert!(on_disk(&dir).contains(r#"{ note = "E4", volume = 0.95 }"#));
        assert_eq!(state.knob_value(Knob::StepVolume), Some(0.0));
        // The drag is one undo.
        state.press(Key::Undo);
        assert_eq!(volumes(&state), [Some(0.2), Some(0.9), None]);
    }

    #[test]
    fn a_lone_wheel_tick_over_a_selection_is_one_undo() {
        let (_dir, mut state) = ramp_selected("step-vol-wheel");
        state.knob(Knob::StepVolume, wheel(-5.0, false));
        assert_eq!(volumes(&state), [Some(0.1), Some(0.8), Some(0.9)]);
        assert_eq!(state.knob_value(Knob::StepVolume), Some(0.0));
        state.press(Key::Undo);
        assert_eq!(volumes(&state), [Some(0.2), Some(0.9), None]);
    }

    #[test]
    fn ctrl_turns_a_selection_finely_and_shift_snaps_the_change_to_fives() {
        let (_dir, mut state) = ramp_selected("step-vol-fine-snap");
        let turn = |ticks: f32, fine, snap| Action::Turn {
            travel: encoder::geometry::wheel_travel(ticks),
            fine,
            snap,
            tick: true,
        };
        state.knob(Knob::StepVolume, Action::Begin);
        // Ten fine ticks are one plain tick: +0.02.
        state.knob(Knob::StepVolume, turn(10.0, true, false));
        assert_eq!(state.knob_value(Knob::StepVolume), Some(0.02));
        // Snapped, +0.06 shows as +0.05.
        state.knob(Knob::StepVolume, turn(2.0, false, true));
        assert_eq!(state.knob_value(Knob::StepVolume), Some(0.05));
        state.knob(Knob::StepVolume, Action::End);
        assert_eq!(volumes(&state), [Some(0.25), Some(0.95), None]);
    }

    #[test]
    fn a_value_typed_over_a_selection_is_a_change_in_the_volume_columns_units() {
        let (_dir, mut state) = ramp_selected("step-vol-typed");
        state.type_knob(Knob::StepVolume, "-20");
        assert_eq!(volumes(&state), [Some(0.0), Some(0.7), Some(0.8)]);
        state.type_knob(Knob::StepVolume, "+5");
        assert_eq!(volumes(&state), [Some(0.05), Some(0.75), Some(0.85)]);
        state.press(Key::Undo);
        assert_eq!(volumes(&state), [Some(0.0), Some(0.7), Some(0.8)]);
        state.type_knob(Knob::StepVolume, "loud");
        assert!(state.toast.take().is_some());
    }

    #[test]
    fn right_click_over_a_selection_sets_every_note_to_the_default_step_volume() {
        let (_dir, mut state) = ramp_selected("step-vol-reset");
        state.type_knob(Knob::DefaultVolume, "0.6");
        state.knob(Knob::StepVolume, Action::Reset);
        assert_eq!(volumes(&state), [Some(0.6), Some(0.6), Some(0.6)]);
        state.press(Key::Undo);
        assert_eq!(volumes(&state), [Some(0.2), Some(0.9), None]);
    }

    #[test]
    fn a_selection_with_one_note_sets_that_notes_volume() {
        let (dir, mut state) = opened("step-vol-one", RAMP);
        // Rows 2-3, the cursor on the tie: G4 is the one note.
        state.move_cursor((0, 2), false);
        state.move_cursor((0, 3), true);
        assert_eq!(state.knob_value(Knob::StepVolume), Some(1.0));
        state.type_knob(Knob::StepVolume, "0.5");
        assert_eq!(volume(&state, 2), Some(0.5));
        assert!(on_disk(&dir).contains(r#"{ note = "G4", volume = 0.5 }"#));
    }

    #[test]
    fn the_step_panel_names_the_volume_the_knob_sets() {
        let text = RAMP.replace("G4, &", "G4, &, -");
        let (_dir, mut state) = opened("step-vol-label", &text);
        // A bare note plays at 1, its patch's level.
        assert_eq!(state.step_volume_label(), "step vol 1.00");
        state.type_knob(Knob::StepVolume, "0.5");
        assert_eq!(state.step_volume_label(), "step vol 0.50");
        // A selection holding one note names that note's volume.
        state.move_cursor((0, 4), false);
        assert_eq!(state.step_volume_label(), "no step volume");
        state.move_cursor((0, 2), true);
        assert_eq!(state.step_volume_label(), "step vol 1.00");
        // A selection holding just a tie names the tie's.
        state.move_cursor((0, 3), false);
        state.move_cursor((0, 3), true);
        assert_eq!(state.step_volume_label(), "step vol --");
        state.move_cursor((0, 4), false);
        state.move_cursor((0, 4), true);
        assert_eq!(state.step_volume_label(), "no notes");
    }

    #[test]
    fn a_selection_without_notes_turns_the_step_volume_knob_off() {
        let text = RAMP.replace("G4, &", "G4, -");
        let (dir, mut state) = opened("step-vol-no-notes", &text);
        state.move_cursor((0, 3), false);
        state.move_cursor((0, 3), true);
        assert!(state.selection().is_some());
        assert_eq!(state.knob_value(Knob::StepVolume), None);
        state.knob(Knob::StepVolume, wheel(5.0, false));
        assert_eq!(on_disk(&dir), text);
    }

    #[test]
    fn ctrl_a_selects_the_cursors_track_then_the_whole_pattern() {
        let text = r#"return {
  tracks = { lead = "C4, E4, G4, &", bass = "C2, -" },
  opts = { instruments = { lead = require("instruments.lead"), bass = require("instruments.bass") } },
}"#;
        let (_dir, mut state) = opened("select-all", text);
        state.move_cursor((1, 1), false);
        state.press(Key::SelectAll);
        assert_eq!(state.selection(), Some(Selection::between((1, 0), (1, 1))));
        state.press(Key::SelectAll);
        assert_eq!(state.selection(), Some(Selection::between((0, 0), (1, 3))));
        state.press(Key::SelectAll);
        assert_eq!(state.selection(), Some(Selection::between((0, 0), (1, 3))));
    }

    #[test]
    fn ctrl_i_without_two_notes_selected_says_so() {
        let (dir, mut state) = opened("interpolate-none", RAMP);
        state.press(Key::ToggleEdit);
        state.press(Key::Interpolate);
        assert!(state.toast.take().is_some());
        assert_eq!(on_disk(&dir), RAMP);
    }
}
