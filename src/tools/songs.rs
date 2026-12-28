//! Songs tab: the song editor (ADR 0028). Lists the project's song files
//! (`songs/*.lua`), opens the picked one as a [`Document`] and edits it on
//! two screens: the arrangement screen ([`arrangement`], layout A of
//! #318), and the phrase screen (layout C), which edits one **phrase** at
//! full width. `Enter` goes one level down, song cell -> chain pane ->
//! phrase screen, and `Esc` one level up; `Esc` on the song grid is the
//! tools window's.
//!
//! Both screens' headers end with SPACE: the [space](crate::spaces) open in
//! the Sends tab, which the song is heard through, since songs carry no
//! sends. A click on it opens the Sends tab. Beside the SONG label, `<` and
//! `>` open the song file before and after, as `Ctrl+PageUp` and
//! `Ctrl+PageDown` do; they are dimmed while there is only one.
//! `Ctrl+Shift+R`, or a click on the file's name, renames the open song
//! file, keeping its undo history, and New (`Ctrl+Shift+N`) opens that
//! rename on the new file. Game code that loads the file by its old name
//! isn't changed, so the toast says to fix it. `Del`, after `<` and `>`,
//! or `Ctrl+Shift+Delete` deletes the open song file: the first press
//! asks, a second within [`ConfirmDelete::SECS`] deletes it and opens the
//! next one. There is no undo, and game code still loading the file isn't
//! changed, so the toast says to fix it too.
//!
//! # Arrangement screen
//!
//! - **Header**: the song file (`Ctrl+PageUp` / `Ctrl+PageDown`,
//!   `Ctrl+Shift+N`, `Ctrl+Shift+Delete`), the song's bpm as an encoder, what plays (for the
//!   song, its play time and tempo), Bounce, CLEAR UNUSED and SPACE.
//!   Bounce prints the open song to `bounces/<song>/mix.wav`, as
//!   `nekomata bounce --song` does with no other option, and toasts what
//!   was written or why nothing was. CLEAR UNUSED counts the song's **unused** chains and
//!   phrases (`2 ch 5 ph`, or a dimmed `none`); a click removes them all
//!   as one edit, toasts the counts and logs their names. A phrase screen
//!   left without its phrase shows the song's first.
//! - **Song grid** (left): 8 tracks by rows, each **song cell** a chain's
//!   name or empty, and each track's playing row. It scrolls past the last
//!   filled row. The row-number column shows each row's **row markers**
//!   (ADR 0036): `[` loop start, `]` loop back, `■` stop. `Ctrl+L`,
//!   `Ctrl+B` and `Ctrl+E` toggle them on the cursor's row, and a click on
//!   a marker's slot toggles it on that row. `Enter` on a song cell opens
//!   its chain in the chain pane; on an empty one it makes a new chain
//!   (`01`, `02`, ...) holding a new phrase. `Delete` clears song cells in
//!   place, `Insert` adds an empty row at the cursor and `Ctrl+Delete`
//!   deletes the selection's rows, `Shift+arrows` select a rectangle,
//!   `Ctrl+C` / `Ctrl+X` / `Ctrl+V` copy, cut (clearing) and paste
//!   (overwriting down and right, cut short at track 8), and `Alt+Up` /
//!   `Alt+Down` move the song cells a row, swapping with what they pass.
//!   A row's markers move with it when rows are added or deleted, and
//!   when song cells across all 8 tracks move.
//! - **Chain pane** (right): the chain under the cursor, one line per
//!   **chain entry** (phrase and transpose) and an empty line for a new
//!   one; `Left` / `Right` pick the column. `Enter` opens the chain
//!   entry's phrase on the phrase screen; on the empty line it adds a
//!   chain entry with a new phrase. `Insert` copies the chain entry,
//!   `Delete` removes it (its phrase stays), `Shift+Up/Down` select, and
//!   `Ctrl+C` / `Ctrl+X` / `Ctrl+V` and `Alt+Up/Down` work as on the grid
//!   (pasting cut short at line 16).
//! - **Song overview** (bottom): the song in time order from the row it
//!   plays from (the top while nothing plays), a lane per track, its rows
//!   lined up in time across the lanes, each row's start marked and each
//!   loop bracketed ([`song_time`](super::song_time)). The ruler gives the
//!   play time at each bar; while the song plays the playhead is drawn and
//!   the view follows it, through a loop back and a jump. A click moves the song grid's cursor, the chain pane and
//!   the phrase screen to the step playing there; the wheel scrolls it.
//!
//! On a song cell and a chain entry's phrase, `Ctrl+Left/Right` step
//! through the names by 1 and `Ctrl+Up/Down` by 5, and typing (letters,
//! digits, `_`) searches by prefix: `Up` / `Down` choose among several
//! matches, `Enter` picks, `Backspace` takes a letter back, `Esc` cancels.
//! On the transpose, `Ctrl+Left/Right` change it by 1 semitone and
//! `Ctrl+Up/Down` by 12. `Ctrl+D` clones (on song cells each distinct
//! chain, on chain entries their phrases), `Ctrl+Shift+D` deep-clones
//! (song cells' phrases too), and `Ctrl+R` renames the chain or phrase
//! everywhere it's named. `Space` plays the song from the top on the grid
//! (`Shift+Space` from the cursor's row) and the chain alone on the chain
//! pane; while the song plays the grid's cursor follows the song's row. A
//! refused action changes nothing and logs one line.
//!
//! # Phrase screen
//!
//! - **Header**: the song file (`Ctrl+PageUp` / `Ctrl+PageDown` pick
//!   another, `Ctrl+Shift+N` saves a new `song_<n>`, `Ctrl+Shift+Delete`
//!   deletes it), the phrase on
//!   screen, the phrase's steps per beat and length and the song's bpm as
//!   encoders, the phrase's starting instrument (a click picks the next
//!   instrument, a right-click the one before), PLAY while the phrase
//!   plays, and SPACE.
//! - **Chain** (left): the chain the phrase was opened from, its chain
//!   entry lit. A click, or `PageUp` / `PageDown`, puts another of its
//!   chain entries on screen. `F` turns Follow on or off: with it, while
//!   the song plays, the screen tracks the chain entry the track plays.
//!   `Ctrl+N` makes the next `01`, `02`, ... phrase and adds a chain entry
//!   playing it after the one on screen, and `Ctrl+R` renames the phrase
//!   on screen, which renames every chain entry that plays it.
//! - **Step list** (middle): one row per step, each a
//!   [step cell](super::step_cell) (note, volume, command column) and the
//!   instrument the step plays, dimmed where it keeps the one before. The
//!   cursor is on a part of a row: Left/Right step through the note, the
//!   volume, the command's type and value, and the instrument.
//! - **Step panel** (bottom): the cursor step in words.
//!
//! Writing is always on: the piano writes
//! a note (and plays it on the instrument the step plays), `Backspace` a
//! rest, the backtick a tie; three digits on the volume part type the
//! step volume; letters on the command type part narrow the commands the
//! step allows, two hex digits on the value part type the value, and
//! `Delete` there clears the command; `Enter` inserts and `Delete`
//! deletes a step. `Ctrl+arrows` change what the cursor part holds: the
//! note part transposes, the volume part moves the step volume, the
//! command parts cycle the type and move the value, and the instrument
//! part picks the step's instrument (an instrument file the song doesn't
//! link yet is linked under its own name); `Delete` there clears it.
//! `Ctrl+I` interpolates the column under the cursor: between the nearest
//! step at or above the cursor holding a value there (a command of one
//! type in a command column; a note or a tie's step volume on the volume
//! part) and the next below, the steps between take values ramping from
//! one to the other, as one undo ([`step_cell::interpolate`]).
//! `Ctrl+Z` / `Ctrl+Shift+Z` undo and redo, over every edit of the song
//! file. `Ctrl+D` (clone) is refused here. `Space` plays the phrase alone,
//! as `song.play` would, at the song's bpm, and stops it. As on the
//! arrangement screen, a refused action changes nothing and logs one line;
//! only a refused file name is a toast, and its box stays open.
//!
//! Every change saves the whole file at once ([`editor_file`]); a file
//! that isn't plain song data, or doesn't compile, opens read-only with
//! its reason, still drawn.

mod arrangement;

use super::audition;
use super::bounce::song::{SongOptions, bounce_song};
use super::editor_file::{self, ConfirmDelete, EditorFiles, Event, Outcome};
use super::encoder::geometry::{Curve, Scale, Snap};
use super::encoder::{self, Action, Encoders, Entry, TextEntry};
use super::instrument_doc;
use super::piano::{self, Piano};
use super::song_doc::{self, Command, Document, Phrase, Song, SongKind};
use super::step_cell::{
    self, CELL_W, CursorPart, DIGIT_KEYS, Fill, Letter, NO_COMMAND, draw_step, letter_key, part_at,
    part_rect,
};
use super::{HINT_Y, PANEL_W, PANEL_X, PANEL_Y};
use crate::song::{MAX_NAME_LEN, SongHandle};
use crate::spaces::Space;
use crate::step_command::{CommandType, StepCommand};
use crate::tools::step_doc::Step;
use crate::tools::theme;
use arrangement::Arrangement;
use sola_raylib::prelude::*;
use std::path::{Path, PathBuf};

const SMALL: f32 = (crate::font::MONOGRAM_SIZE * 2) as f32;
/// A glyph's width at [`SMALL`]: monogram's are half its size.
const CHAR_W: f32 = SMALL / 2.0;
const ROW_H: f32 = 24.0;

/// The header: field labels on top, their values and encoders below.
const HEADER_Y: f32 = PANEL_Y + 8.0;
const KNOB_RADIUS: f32 = 16.0;
const KNOB_Y: f32 = HEADER_Y + 30.0;
/// How far right of an encoder's centre its label and value start.
const KNOB_LABEL_DX: f32 = 24.0;

/// The phrase list, left: 18 characters wide.
const LIST_X: f32 = PANEL_X + 10.0;
const LIST_Y: f32 = PANEL_Y + 66.0;
const LIST_W: f32 = 18.0 * CHAR_W;

/// The step list: a step-number gutter, the step cell, the instrument.
const GRID_X: f32 = LIST_X + LIST_W + 12.0;
const GUTTER: f32 = 40.0;
const CELL_X: f32 = GRID_X + GUTTER;
const INSTRUMENT_X: f32 = CELL_X + CELL_W;
/// The instrument column: 20 characters.
const INSTRUMENT_W: f32 = 20.0 * CHAR_W + 12.0;
/// The step list's column titles; its rows start one row below.
const GRID_Y: f32 = LIST_Y;
const ROWS_Y: f32 = GRID_Y + ROW_H;
/// The step panel along the bottom: five lines.
const DETAIL_H: f32 = 5.0 * ROW_H + 12.0;
const DETAIL_Y: f32 = HINT_Y - 8.0 - DETAIL_H;
/// How many steps the list shows.
const ROWS_VISIBLE: usize = ((DETAIL_Y - 8.0 - ROWS_Y) / ROW_H) as usize;

/// The part of a step row the cursor is on: one of the step cell's, or
/// the instrument right of it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Part {
    Cell(CursorPart),
    Instrument,
}

impl Part {
    /// Every part, in the order Left/Right steps through them: the step
    /// cell's (note, volume, each command column's type and value), then
    /// the instrument.
    const ALL: [Part; CursorPart::ALL.len() + 1] = {
        let mut all = [Part::Instrument; CursorPart::ALL.len() + 1];
        let mut i = 0;
        while i < CursorPart::ALL.len() {
            all[i] = Part::Cell(CursorPart::ALL[i]);
            i += 1;
        }
        all
    };

    /// The command column it's a part of, if it's one.
    fn column(self) -> Option<usize> {
        match self {
            Part::Cell(part) => part.column(),
            Part::Instrument => None,
        }
    }
}

/// An encoder of the phrase screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Knob {
    /// The phrase's steps per beat.
    StepsPerBeat,
    /// The phrase's length in steps.
    Length,
    /// The song's bpm.
    Bpm,
    /// The piano's octave: editor state, never saved.
    Octave,
}

impl Knob {
    /// The header's encoders, left to right.
    const ALL: [Knob; 4] = [Knob::StepsPerBeat, Knob::Length, Knob::Bpm, Knob::Octave];

    fn label(self) -> &'static str {
        match self {
            Knob::StepsPerBeat => "steps/beat",
            Knob::Length => "length",
            Knob::Bpm => "bpm",
            Knob::Octave => "octave",
        }
    }

    fn scale(self) -> Scale {
        let linear = |min, max| Scale {
            curve: Curve::Linear { min, max },
            snap: Snap::Step(1.0),
            per_unit: 1.0,
        };
        match self {
            Knob::StepsPerBeat => linear(1.0, 7.0),
            Knob::Length => linear(1.0, song_doc::MAX_PHRASE_STEPS as f32),
            Knob::Bpm => linear(40.0, 200.0),
            Knob::Octave => linear(1.0, 7.0),
        }
    }

    /// The value right-click resets to.
    fn default_value(self) -> f32 {
        match self {
            Knob::StepsPerBeat => song_doc::DEFAULT_STEPS_PER_BEAT,
            Knob::Length => song_doc::NEW_PHRASE_STEPS as f32,
            Knob::Bpm => song_doc::DEFAULT_BPM,
            Knob::Octave => 4.0,
        }
    }

    /// `value` made one the knob holds, or `None`: whole, in range, and
    /// positive.
    fn fit(self, value: f32) -> Option<f32> {
        if !value.is_finite() {
            return None;
        }
        let v = value.round();
        let v = match self {
            Knob::StepsPerBeat => v.max(1.0),
            Knob::Length => v.clamp(1.0, song_doc::MAX_PHRASE_STEPS as f32),
            Knob::Bpm => v,
            Knob::Octave => v.clamp(0.0, 7.0),
        };
        (v > 0.0 || self == Knob::Octave).then_some(v)
    }

    /// Whether the knob changes the file (a drag is then one undo).
    fn saved(self) -> bool {
        self != Knob::Octave
    }
}

/// An editing key, as [`State::press`] takes it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Key {
    /// A piano key, as the MIDI note it plays.
    Piano(i32),
    /// `Backspace`.
    Rest,
    /// The backtick key.
    Tie,
    /// `Ctrl+Z`.
    Undo,
    /// `Ctrl+Shift+Z`.
    Redo,
    /// `Enter`: wrapping insert at the cursor.
    Insert,
    /// `Delete`: deletes the cursor step; on the command or instrument
    /// part, clears that.
    Delete,
    /// `Ctrl+arrows`: changes what the cursor part holds by `fine` small
    /// steps (`Ctrl+Right` is +1) and `coarse` large ones (`Ctrl+Up` is
    /// +1).
    Nudge { fine: i32, coarse: i32 },
    /// A digit typed on the volume part.
    Digit(u8),
    /// An upper-case letter typed on the command type part.
    Letter(u8),
    /// A hex digit typed on the command value part.
    Hex(u8),
    /// `Ctrl+D`: clone, which the phrase screen refuses.
    Clone,
    /// `Ctrl+I`: interpolates the cursor part's column between the steps
    /// around the cursor.
    Interpolate,
}

/// What a step's (or a phrase's) instrument can be set to.
#[derive(Debug, Clone, PartialEq)]
enum Choice {
    /// None: a step keeps the instrument before it.
    Keep,
    /// An instrument the song links, by name.
    Linked(String),
    /// An instrument file the song doesn't link yet.
    File(String),
}

/// Which screen the tab shows: the arrangement screen's song grid or
/// chain pane, or the phrase screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Grid,
    Chain,
    Phrase,
}

/// What plays: the song, a chain alone, or the phrase on screen alone.
#[derive(Debug, Clone, PartialEq)]
enum Plays {
    Song,
    Chain(String),
    Phrase,
}

/// The toast for a key with no phrase on screen.
const NO_PHRASE: &str = "no phrase: Ctrl+N makes one";

pub(super) struct State {
    /// The song files in the project's `songs/` folder, and the open one.
    files: EditorFiles<SongKind>,
    /// The project's `instruments/` folder.
    instruments_dir: Option<PathBuf>,
    /// The phrase on screen, by name.
    phrase: Option<String>,
    /// The cursor's step.
    cursor: usize,
    part: Part,
    /// What's been typed on the cursor part so far: a step volume's
    /// digits, the letters narrowing a command type, or a command value's
    /// hex digits.
    typing: Option<String>,
    /// The first step on screen.
    first_step: usize,
    piano: Piano,
    /// Sustained piano voices, by the key holding them.
    piano_voices: Vec<(KeyboardKey, u32)>,
    /// What plays: the song, a chain or the phrase alone.
    playing: Option<SongHandle>,
    plays: Option<Plays>,
    screen: Screen,
    /// The arrangement screen's cursors, clipboards and typing.
    arr: Arrangement,
    /// A read-only file's song as it reads, still drawn.
    read_only_song: Option<Song>,
    can_play: bool,
    knobs: Encoders<Knob>,
    /// The knob being dragged and its unsnapped sweep position.
    turning: Option<(Knob, f32)>,
    /// The text box a double-click opened over a knob.
    entry: Option<TextEntry<Knob>>,
    /// The phrase's new name being typed (`Ctrl+R`).
    naming: Option<String>,
    /// The open song file's new name being typed (`Ctrl+Shift+R`, a click
    /// on its name, or New), on either screen.
    file_naming: Option<String>,
    /// The two-press delete of the open song file (`Del`,
    /// `Ctrl+Shift+Delete`).
    delete: ConfirmDelete,
    toast: Option<String>,
}

impl State {
    /// `project_dir` is the project root; song files live in its `songs/`
    /// folder and the instruments they link in `instruments/`. `can_play`
    /// is false without an audio device.
    pub fn new(project_dir: Option<&Path>, can_play: bool) -> Self {
        let mut state = Self {
            files: EditorFiles::new(SongKind, project_dir.map(|d| d.join("songs"))),
            instruments_dir: project_dir.map(|d| d.join("instruments")),
            phrase: None,
            cursor: 0,
            part: Part::Cell(CursorPart::Note),
            typing: None,
            first_step: 0,
            piano: Piano::new(),
            piano_voices: Vec::new(),
            playing: None,
            plays: None,
            screen: Screen::Grid,
            arr: Arrangement::default(),
            read_only_song: None,
            can_play,
            knobs: Encoders::new(),
            turning: None,
            entry: None,
            naming: None,
            file_naming: None,
            delete: ConfirmDelete::default(),
            toast: None,
        };
        state.sync(0.0);
        state
    }

    /// Opens song file `name`, as picking it in the list does.
    pub(super) fn select(&mut self, name: &str) {
        self.files.rescan();
        self.files.pick_name(name);
        self.sync(0.0);
    }

    /// The open file's name, and whether it's read-only.
    #[cfg(test)]
    pub(super) fn open_file(&self) -> Option<(&str, bool)> {
        Some((self.files.open_name()?, self.files.read_only().is_some()))
    }

    /// What the tab's encoders ask of the tools window: see [`encoder::Grip`].
    pub(super) fn grip(&self) -> encoder::Grip {
        self.knobs.grip()
    }

    /// Whether the tab takes typed text: a phrase or file name, a step volume, a
    /// command or a knob's value. `Esc` cancels it.
    pub fn is_typing(&self) -> bool {
        self.typing.is_some() || self.has_open_box()
    }

    /// Whether a name, a search or a knob's value is being typed, which the
    /// header's clicks leave alone.
    fn has_open_box(&self) -> bool {
        self.naming.is_some()
            || self.file_naming.is_some()
            || self.entry.is_some()
            || self.arr.search.is_some()
            || self.arr.renaming.is_some()
    }

    /// Whether `Esc` is the tab's own: it goes up a level from the chain
    /// pane and the phrase screen, and drops a selection on the song grid.
    /// On the song grid with nothing to drop, `Esc` does what it does on
    /// the other tabs.
    pub fn takes_escape(&self) -> bool {
        self.screen != Screen::Grid || self.arr.anchor.is_some()
    }

    fn doc(&self) -> Option<&Document> {
        self.files.doc()
    }

    fn song(&self) -> Option<&Song> {
        self.doc().map(Document::song)
    }

    /// The phrase on screen.
    fn phrase(&self) -> Option<&Phrase> {
        self.song()?.phrase(self.phrase.as_deref()?)
    }

    fn phrase_name(&self) -> Option<String> {
        self.phrase().map(|p| p.name.clone())
    }

    fn cursor_step(&self) -> Option<Step> {
        Some(self.phrase()?.steps.get(self.cursor)?.step)
    }

    /// Runs `command` on the open song and saves it. A refusal is logged; a
    /// failed write or an outside change saved over is the toast.
    fn run(&mut self, command: Command) {
        self.went_through(command);
    }

    /// [`Self::run`], returning whether the command went through.
    fn went_through(&mut self, command: Command) -> bool {
        let outcome = self.files.run(command);
        let done = match &outcome {
            Outcome::Refused(reason) => {
                arrangement::refuse(reason);
                false
            }
            other => {
                if let Some(msg) = other.message(self.files.open_name().unwrap_or_default()) {
                    self.toast = Some(msg);
                }
                true
            }
        };
        self.clamp_cursor();
        done
    }

    /// Reads the open file again if it changed, or opens another, and
    /// keeps a phrase on screen.
    fn sync(&mut self, dt: f32) {
        self.delete.tick(dt);
        let event = self.files.poll(dt);
        if matches!(event, Event::Opened | Event::Closed) {
            // An armed delete was for the file that was open.
            self.delete.disarm();
        }
        match event {
            Event::Nothing => {}
            Event::Closed => {
                self.stop();
                self.file_naming = None;
                self.phrase = None;
            }
            Event::Opened => {
                self.stop();
                self.typing = None;
                self.naming = None;
                self.file_naming = None;
                self.phrase = None;
                self.cursor = 0;
                self.first_step = 0;
                self.screen = Screen::Grid;
                self.arr = Arrangement::default();
            }
            Event::Reread => {
                self.typing = None;
                self.arr.search = None;
                self.arr.renaming = None;
            }
        }
        if event != Event::Nothing {
            self.read_only_song = self
                .files
                .read_only()
                .and_then(|r| song_doc::read(&r.text).ok());
        }
        self.clamp_cursor();
        self.clamp_arrangement();
        self.follow_playhead();
    }

    /// Keeps a phrase on screen while the song has one, and the cursor on
    /// one of its steps.
    fn clamp_cursor(&mut self) {
        if self.phrase().is_none() {
            self.phrase = self
                .song()
                .and_then(|s| s.phrases.first())
                .map(|p| p.name.clone());
            self.cursor = 0;
        }
        let len = self.phrase().map_or(0, |p| p.steps.len());
        self.cursor = self.cursor.min(len.saturating_sub(1));
        if self.cursor < self.first_step {
            self.first_step = self.cursor;
        } else if self.cursor >= self.first_step + ROWS_VISIBLE {
            self.first_step = self.cursor + 1 - ROWS_VISIBLE;
        }
    }

    /// Puts phrase `name` on screen, at its first step.
    fn show_phrase(&mut self, name: &str) {
        if self.phrase.as_deref() != Some(name) {
            if self.plays == Some(Plays::Phrase) {
                self.stop();
            }
            self.typing = None;
            self.phrase = Some(name.to_string());
            self.cursor = 0;
            self.first_step = 0;
        }
        self.clamp_cursor();
    }

    /// Puts the phrase `by` places on in the list on screen, wrapping.
    fn step_phrase(&mut self, by: i32) {
        let Some(song) = self.song() else { return };
        let names: Vec<String> = song.phrases.iter().map(|p| p.name.clone()).collect();
        if names.is_empty() {
            return;
        }
        let at = self
            .phrase
            .as_ref()
            .and_then(|n| names.iter().position(|m| m == n))
            .unwrap_or(0) as i32;
        let next = (at + by).rem_euclid(names.len() as i32) as usize;
        self.show_phrase(&names[next]);
    }

    /// Opens the song file `by` places on, wrapping.
    fn step_song(&mut self, by: i32) {
        let n = self.files.names().len() as i32;
        if n > 0 {
            let at = self.files.picked().map_or(0, |i| i as i32);
            self.files.pick(Some((at + by).rem_euclid(n) as usize));
            self.sync(0.0);
        }
    }

    /// Whether there is another song file for the header's `<` and `>` to
    /// open.
    fn has_other_songs(&self) -> bool {
        self.files.names().len() > 1
    }

    /// A click at `point`: opens the song file before or after when it's on
    /// the header's `<` or `>`, and says whether it was. The click does
    /// nothing while a name, a search or a knob's value is being typed, or
    /// with no other song file.
    fn click_song_button(&mut self, point: Vector2) -> bool {
        let Some(by) = song_button_at(point) else {
            return false;
        };
        if !self.has_open_box() && self.has_other_songs() {
            self.step_song(by);
        }
        true
    }

    /// A click at `point`: starts renaming the open song file when it's on
    /// the file's name in the header, and says whether it was. The click
    /// does nothing while a name, a search or a knob's value is being typed.
    fn click_song_name(&mut self, point: Vector2) -> bool {
        let on_name = song_name_field().check_collision_point_rec(point);
        if on_name && !self.has_open_box() {
            self.start_file_rename();
        }
        on_name
    }

    /// A click at `point`: presses [`Self::press_delete`] when it's on the
    /// header's `Del`, and says whether it was. The click does nothing
    /// while a name, a search or a knob's value is being typed.
    fn click_song_delete(&mut self, point: Vector2) -> bool {
        let on_delete = song_delete_button().check_collision_point_rec(point);
        if on_delete && !self.has_open_box() {
            self.press_delete();
        }
        on_delete
    }

    /// `Del` or `Ctrl+Shift+Delete`: the first press asks for a second,
    /// which deletes the open song file within [`ConfirmDelete::SECS`] and
    /// opens the one now in its place; after the last one the tab shows
    /// its "no song files" line. There is no undo, and game code loading
    /// the file isn't changed, so the toast says to fix it.
    fn press_delete(&mut self) {
        if self.refuses_mid_turn("delete the song file") {
            self.delete.disarm();
            return;
        }
        let name = match self.files.deletable() {
            Ok(name) => name,
            Err(_) => {
                self.delete.disarm();
                self.toast = Some(self.no_song());
                return;
            }
        };
        if !self.delete.press() {
            self.toast = Some(format!("press Del again to delete songs/{name}.lua"));
            return;
        }
        self.toast = Some(match self.files.delete() {
            Ok(_) => {
                self.sync(0.0);
                format!(
                    "deleted songs/{name}.lua\n\
                     fix require(\"songs.{name}\") in game code by hand"
                )
            }
            Err(reason) => reason,
        });
    }

    /// **Bounces** the open song, as saved, to `bounces/<song>/mix.wav`:
    /// the toast says what was written, or why nothing was. Renders on an
    /// engine of its own, so it needs no audio device.
    fn press_bounce(&mut self) {
        if self.refuses_mid_turn("bounce the song") {
            return;
        }
        let project = self.files.dir().and_then(Path::parent);
        let (Some(project), Some(name)) = (project, self.files.open_name()) else {
            self.toast = Some(self.no_song());
            return;
        };
        self.toast = Some(if self.files.is_unsaved() {
            format!("not bounced: songs/{name}.lua couldn't be saved with its latest edits")
        } else {
            match bounce_song(project, name, &SongOptions::default()) {
                Ok(report) => report.summary(),
                Err(why) => format!("not bounced: {why}"),
            }
        });
    }

    /// Saves a new song file, opens it and starts renaming it, the box
    /// holding its whole name: Enter on it unchanged, or Escape, keeps the
    /// name.
    fn new_song(&mut self) {
        if self.refuses_mid_turn("new song") {
            return;
        }
        match self.files.create() {
            Ok(name) => {
                self.sync(0.0);
                self.toast = Some(format!("saved songs/{name}.lua"));
                self.file_naming = Some(name);
            }
            Err(e) => self.toast = Some(e),
        }
    }

    /// Starts renaming the open song file, the name box holding its whole
    /// name. A read-only file can be renamed too.
    fn start_file_rename(&mut self) {
        if self.refuses_mid_turn("rename the song file") {
            return;
        }
        match self.files.open_name() {
            Some(name) => {
                self.file_naming = Some(name.to_string());
                self.typing = None;
            }
            None => self.toast = Some(self.no_song()),
        }
    }

    /// Refuses `action` while a knob turns: until it's let go, its edit is
    /// open and the open file can't change, and a name box would take the
    /// input that lets it go.
    fn refuses_mid_turn(&self, action: &str) -> bool {
        let turning = self.turning.is_some();
        if turning {
            arrangement::refuse(&format!("{action}: let go of the knob first"));
        }
        turning
    }

    /// A character typed into the file name box.
    fn type_file_name_char(&mut self, c: char) {
        if let Some(typed) = self.file_naming.as_mut()
            && editor_file::takes_char(c)
        {
            typed.push(c);
        }
    }

    /// `Enter` in the file name box: renames the open file to what's typed,
    /// keeping its undo history, and closes the box; the unchanged name just
    /// closes it. A refused name keeps the box open, so it can be fixed, and
    /// the toast says why.
    fn finish_file_naming(&mut self) {
        let (Some(new), Some(old)) = (self.file_naming.take(), self.files.open_name()) else {
            return;
        };
        if new == old {
            return;
        }
        let old = old.to_string();
        self.toast = Some(match self.files.rename(&new) {
            Ok(()) => editor_file::plain_move_toast("songs", &old, &new),
            Err(reason) => {
                self.file_naming = Some(new);
                reason
            }
        });
    }

    /// `Ctrl+N`: makes the next `01`, `02`, ... phrase, puts it in the
    /// open chain after the chain entry on screen, and shows it. It starts
    /// on the instrument the phrase on screen starts on, else the song's
    /// first, else the project's first instrument file. With no chain
    /// open it is refused: a phrase placed nowhere can't be reached here.
    fn new_phrase(&mut self) {
        if !self.files.is_open() {
            arrangement::refuse(&self.no_song());
            return;
        }
        let (Some(opened), Some(_)) = (self.arr.opened.clone(), self.opened_chain()) else {
            arrangement::refuse("new phrase: no chain open to put it in");
            return;
        };
        let instrument = self
            .phrase()
            .and_then(|p| p.instrument_at(0))
            .map(|(name, _)| name.to_string())
            .or_else(|| self.new_phrase_instrument(Some(&opened.chain)));
        let at = opened.entry + 1;
        let added = self.went_through(Command::NewEntry {
            chain: opened.chain.clone(),
            at,
            instrument,
        });
        let phrase = self
            .opened_chain()
            .and_then(|c| c.entries.get(at))
            .map(|e| e.phrase.clone());
        if let (true, Some(phrase)) = (added, phrase) {
            self.open_entry(at, &phrase);
        }
    }

    /// Why there's nothing to edit: no project, no song file, or a
    /// read-only one.
    fn no_song(&self) -> String {
        match self.files.read_only() {
            Some(read_only) => read_only.refusal(),
            None if self.files.dir().is_none() => "no project: nowhere to save a song".into(),
            None => "no song open: Ctrl+Shift+N makes one".into(),
        }
    }

    /// A character typed into the phrase name box: a name character, up
    /// to [`MAX_NAME_LEN`].
    fn type_name_char(&mut self, c: char) {
        if let Some(typed) = self.naming.as_mut()
            && (c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
            && typed.len() < MAX_NAME_LEN
        {
            typed.push(c);
        }
    }

    /// `Enter` in the phrase name box: renames the phrase on screen to
    /// what's typed, and every chain entry that plays it. A refusal is
    /// logged.
    fn finish_naming(&mut self) {
        let (Some(new), Some(old)) = (self.naming.take(), self.phrase_name()) else {
            return;
        };
        if old != new
            && self.went_through(Command::RenamePhrase {
                old,
                new: new.clone(),
            })
        {
            self.phrase = Some(new);
            self.clamp_cursor();
        }
    }

    /// Applies an editing key. While a volume or command is being typed,
    /// `Enter` writes it and `Backspace` takes a character back; any other
    /// key drops it first.
    fn press(&mut self, key: Key) {
        if let Some(typed) = self.typing.as_mut() {
            match key {
                Key::Digit(_) | Key::Letter(_) | Key::Hex(_) => {}
                Key::Insert => return self.write_typed(),
                Key::Rest => {
                    typed.pop();
                    return;
                }
                _ => self.typing = None,
            }
        }
        match key {
            Key::Undo | Key::Redo => {
                self.run(if key == Key::Undo {
                    Command::Undo
                } else {
                    Command::Redo
                });
                return;
            }
            Key::Clone => {
                arrangement::refuse("clone: there is no clone on the phrase screen");
                return;
            }
            _ => {}
        }
        if let Some(read_only) = self.files.read_only() {
            arrangement::refuse(&read_only.refusal());
            return;
        }
        let Some(phrase) = self.phrase_name() else {
            self.toast = Some(if self.song().is_some() {
                NO_PHRASE.into()
            } else {
                self.no_song()
            });
            return;
        };
        let at = self.cursor;
        let step = match key {
            Key::Undo | Key::Redo | Key::Clone => unreachable!("handled above"),
            Key::Digit(digit) => return self.type_digit(digit),
            Key::Letter(letter) => return self.type_letter(letter),
            Key::Hex(digit) => return self.type_hex(digit),
            Key::Nudge { fine, coarse } => return self.nudge(fine, coarse),
            Key::Interpolate => return self.interpolate(phrase),
            Key::Insert => return self.run(Command::Insert { phrase, at }),
            Key::Delete => {
                return match self.part {
                    Part::Instrument => self.set_step_instrument(Choice::Keep),
                    Part::Cell(part) if let Some(column) = part.column() => {
                        self.run(Command::SetCmd {
                            phrase,
                            at,
                            column,
                            cmd: None,
                        })
                    }
                    Part::Cell(_) => self.run(Command::Delete { phrase, at }),
                };
            }
            Key::Piano(midi) => Step::note(midi, 1.0),
            Key::Rest => Step::REST,
            Key::Tie => Step::TIE,
        };
        let Some(old) = self.cursor_step() else {
            return;
        };
        // The step keeps its commands, each in its column, but those the
        // new kind doesn't allow.
        let mut kept = step;
        let mut dropped = Vec::new();
        for (column, cmd) in old.cmds().0.into_iter().enumerate() {
            let Some(cmd) = cmd else { continue };
            match kept.with_cmd(column, Some(cmd)) {
                Some(with) => kept = with,
                None => dropped.push(cmd),
            }
        }
        if let Some(first) = dropped.first() {
            let names: Vec<String> = dropped.iter().map(|c| c.to_string()).collect();
            let (kind, name) = (step.kind(), first.kind.info().name);
            self.toast = Some(match dropped.len() {
                1 => format!("{} dropped: a {kind} doesn't take {name}", names[0]),
                _ => format!("{} dropped: a {kind} doesn't take them", names.join(" ")),
            });
        }
        let step = kept;
        self.run(Command::Set { phrase, at, step });
        self.move_down();
    }

    /// The cursor moves down a step after a write, staying on the last.
    fn move_down(&mut self) {
        self.cursor += 1;
        self.clamp_cursor();
    }

    /// A digit typed on the volume part: the third writes the volume. A
    /// rest takes none.
    fn type_digit(&mut self, digit: u8) {
        if self.part != Part::Cell(CursorPart::Volume) {
            return;
        }
        match self.cursor_step() {
            None => {}
            Some(Step::Rest { .. }) => {
                self.toast = Some("a rest has no volume: write a note".into())
            }
            Some(_) => {
                let typed = self.typing.get_or_insert_default();
                typed.push(char::from(b'0' + digit));
                if typed.len() == 3 {
                    self.write_typed();
                }
            }
        }
    }

    /// A letter typed on the command type part: it narrows the commands
    /// the step allows, and writes the one left.
    fn type_letter(&mut self, letter: u8) {
        let Some(step) = self.cursor_step() else {
            return;
        };
        if !matches!(self.part, Part::Cell(CursorPart::CommandType(_))) {
            return;
        }
        match step_cell::type_letter(self.typing.as_deref(), step, letter) {
            Letter::Refused(toast) => self.toast = Some(toast),
            Letter::Picked(kind) => {
                self.typing = None;
                self.write_command_type(kind);
            }
            Letter::Narrowed(typed) => self.typing = Some(typed),
        }
    }

    /// A hex digit typed on the command value part: the second writes the
    /// value. The step needs a command type first.
    fn type_hex(&mut self, digit: u8) {
        let Part::Cell(CursorPart::CommandValue(column)) = self.part else {
            return;
        };
        match self.cursor_step() {
            None => {}
            Some(step) if step.cmd(column).is_none() => self.toast = Some(NO_COMMAND.into()),
            Some(_) => {
                let typed = self.typing.get_or_insert_default();
                typed.push_str(&format!("{digit:X}"));
                if typed.len() == 2 {
                    self.write_typed();
                }
            }
        }
    }

    /// Writes what's typed on the cursor part, as one undo.
    fn write_typed(&mut self) {
        let Some(typed) = self.typing.take() else {
            return;
        };
        let (Some(phrase), Some(step)) = (self.phrase_name(), self.cursor_step()) else {
            return;
        };
        let at = self.cursor;
        match self.part {
            Part::Cell(CursorPart::Volume) => {
                let Ok(hundredths) = typed.parse::<u16>() else {
                    return;
                };
                let volume = f32::from(hundredths.min(100)) / 100.0;
                self.run(Command::SetVolume { phrase, at, volume });
                self.move_down();
            }
            Part::Cell(CursorPart::CommandType(_)) => {
                if let Some(&kind) = step_cell::typed_types(&typed, step).first() {
                    self.write_command_type(kind);
                }
            }
            Part::Cell(CursorPart::CommandValue(column)) => {
                let (Ok(value), Some(cmd)) = (u8::from_str_radix(&typed, 16), step.cmd(column))
                else {
                    return;
                };
                let cmd = Some(StepCommand { value, ..cmd });
                self.run(Command::SetCmd {
                    phrase,
                    at,
                    column,
                    cmd,
                });
                self.move_down();
            }
            Part::Cell(CursorPart::Note) | Part::Instrument => {}
        }
    }

    /// Gives the cursor's command column a command of type `kind`, keeping
    /// the value it had (`00` for a new command).
    fn write_command_type(&mut self, kind: CommandType) {
        let (Some(phrase), Some(step), Some(column)) =
            (self.phrase_name(), self.cursor_step(), self.part.column())
        else {
            return;
        };
        let value = step.cmd(column).map_or(0, |c| c.value);
        let at = self.cursor;
        let cmd = Some(StepCommand::within(kind, value));
        self.run(Command::SetCmd {
            phrase,
            at,
            column,
            cmd,
        });
    }

    /// `Ctrl+arrows`: changes what the cursor part holds by `fine` small
    /// and `coarse` large steps.
    fn nudge(&mut self, fine: i32, coarse: i32) {
        let (Some(phrase), Some(step)) = (self.phrase_name(), self.cursor_step()) else {
            return;
        };
        let at = self.cursor;
        match self.part {
            Part::Cell(CursorPart::Note) => self.run(Command::Transpose {
                phrase,
                at,
                semitones: fine + coarse * 12,
            }),
            Part::Cell(CursorPart::Volume) => match step.plays_volume() {
                None if matches!(step, Step::Rest { .. }) => {
                    self.toast = Some("a rest has no volume: write a note".into())
                }
                held => {
                    let hundredths = fine + coarse * 10;
                    let volume = held.unwrap_or(1.0) + hundredths as f32 / 100.0;
                    self.run(Command::SetVolume { phrase, at, volume });
                }
            },
            Part::Cell(CursorPart::CommandType(column)) => {
                if coarse == 0 {
                    return;
                }
                let cmd = step.cmd(column);
                if let Some(kind) = CommandType::cycle(cmd.map(|c| c.kind), step.kind(), coarse) {
                    let value = cmd.map_or(0, |c| c.value);
                    let cmd = Some(StepCommand::within(kind, value));
                    self.run(Command::SetCmd {
                        phrase,
                        at,
                        column,
                        cmd,
                    });
                }
            }
            Part::Cell(CursorPart::CommandValue(column)) => match step.cmd(column) {
                None => self.toast = Some(NO_COMMAND.into()),
                Some(cmd) => {
                    let cmd = Some(cmd.nudged(fine + coarse * 16));
                    self.run(Command::SetCmd {
                        phrase,
                        at,
                        column,
                        cmd,
                    });
                }
            },
            Part::Instrument => {
                let by = fine + coarse;
                let named = self
                    .phrase()
                    .and_then(|p| p.steps.get(at)?.instrument.clone());
                if let Some(choice) = self.choice_after(named.as_deref(), by) {
                    self.set_step_instrument(choice);
                }
            }
        }
    }

    /// `Ctrl+I`: fills the steps between the anchors around the cursor
    /// with values ramping between theirs, in the column under the cursor
    /// ([`step_cell::interpolate`]), as one undo. With nothing to fill it
    /// changes nothing, and the toast says why.
    fn interpolate(&mut self, phrase: String) {
        let Part::Cell(part) = self.part else {
            self.toast = Some("Ctrl+I: pick the volume or a command column".into());
            return;
        };
        let steps: Vec<Step> = self
            .phrase()
            .map(|p| p.steps.iter().map(|s| s.step).collect())
            .unwrap_or_default();
        let fills = match step_cell::interpolate(&steps, self.cursor, part) {
            Ok(fills) => fills,
            Err(toast) => {
                self.toast = Some(toast);
                return;
            }
        };
        self.run(Command::Begin);
        for fill in fills {
            let phrase = phrase.clone();
            self.run(match fill {
                Fill::Volume { at, volume } => Command::SetVolume { phrase, at, volume },
                Fill::Cmd { at, column, cmd } => Command::SetCmd {
                    phrase,
                    at,
                    column,
                    cmd: Some(cmd),
                },
            });
        }
        self.run(Command::End);
    }

    /// What an instrument can be set to, in order: keep the one before,
    /// each instrument the song links, then each instrument file in
    /// `instruments/` it doesn't link yet.
    fn choices(&self) -> Vec<Choice> {
        let Some(song) = self.song() else {
            return Vec::new();
        };
        let mut out = vec![Choice::Keep];
        out.extend(
            song.instruments
                .iter()
                .map(|l| Choice::Linked(l.name.clone())),
        );
        let files = self
            .instruments_dir
            .as_deref()
            .map(super::instrument_rename::lua_files)
            .unwrap_or_default();
        out.extend(
            files
                .into_iter()
                .map(|(stem, _)| stem)
                .filter(|f| song.linked_as(f).is_none() && song.link(f).is_none())
                .map(Choice::File),
        );
        out
    }

    /// The choice `by` places from the instrument named `now`, wrapping.
    fn choice_after(&self, now: Option<&str>, by: i32) -> Option<Choice> {
        let choices = self.choices();
        if by == 0 || choices.is_empty() {
            return None;
        }
        let at = match now {
            None => 0,
            Some(name) => choices
                .iter()
                .position(|c| *c == Choice::Linked(name.to_string()))
                .unwrap_or(0),
        } as i32;
        let next = (at + by).rem_euclid(choices.len() as i32) as usize;
        Some(choices[next].clone())
    }

    /// Links `choice`'s file if the song doesn't yet, as part of the same
    /// gesture, and returns the instrument's name.
    fn link(&mut self, choice: Choice) -> Option<String> {
        match choice {
            Choice::Keep => None,
            Choice::Linked(name) => Some(name),
            Choice::File(file) => {
                self.run(Command::Link { file: file.clone() });
                Some(file)
            }
        }
    }

    /// Sets the cursor step's instrument, as one undo.
    fn set_step_instrument(&mut self, choice: Choice) {
        let Some(phrase) = self.phrase_name() else {
            return;
        };
        let at = self.cursor;
        self.run(Command::Begin);
        let name = self.link(choice);
        self.run(Command::SetStepInstrument { phrase, at, name });
        self.run(Command::End);
    }

    /// Steps the phrase's starting instrument `by` places through the
    /// instruments (the header's INSTRUMENT field), as one undo. It never
    /// steps to none: a phrase always starts on an instrument.
    fn cycle_phrase_instrument(&mut self, by: i32) {
        let Some(phrase) = self.phrase() else {
            self.toast = Some(NO_PHRASE.into());
            return;
        };
        let (name, now) = (phrase.name.clone(), phrase.instrument.clone());
        let choices: Vec<Choice> = self
            .choices()
            .into_iter()
            .filter(|c| *c != Choice::Keep)
            .collect();
        if by == 0 || choices.is_empty() {
            return;
        }
        let at = now
            .and_then(|n| choices.iter().position(|c| *c == Choice::Linked(n.clone())))
            .map_or(if by > 0 { -1 } else { 0 }, |i| i as i32);
        let choice = choices[(at + by).rem_euclid(choices.len() as i32) as usize].clone();
        self.run(Command::Begin);
        let instrument = self.link(choice);
        self.run(Command::SetPhraseInstrument {
            phrase: name,
            name: instrument,
        });
        self.run(Command::End);
    }

    /// Moves the cursor by `parts` across and `steps` down.
    fn step_cursor(&mut self, parts: isize, steps: isize) {
        if parts != 0 {
            let at = Part::ALL.iter().position(|p| *p == self.part).unwrap_or(0) as isize;
            let to = (at + parts).clamp(0, Part::ALL.len() as isize - 1) as usize;
            self.part = Part::ALL[to];
        }
        self.cursor = self.cursor.saturating_add_signed(steps);
        self.clamp_cursor();
    }

    /// A knob's value, `None` when it has nothing to set.
    fn knob_value(&self, knob: Knob) -> Option<f32> {
        match knob {
            Knob::StepsPerBeat => self.phrase().map(|p| p.steps_per_beat),
            Knob::Length => self.phrase().map(|p| p.steps.len() as f32),
            Knob::Bpm => self.song().map(|s| s.bpm),
            Knob::Octave => Some(self.piano.octave() as f32),
        }
    }

    /// Sets what `knob` holds to `value`.
    fn set_knob(&mut self, knob: Knob, value: f32) {
        let Some(value) = knob.fit(value) else { return };
        let phrase = self.phrase_name();
        match (knob, phrase) {
            (Knob::Octave, _) => self.piano.shift(value as i32 - self.piano.octave()),
            (Knob::Bpm, _) => self.run(Command::SetBpm(value)),
            (Knob::StepsPerBeat, Some(phrase)) => self.run(Command::SetStepsPerBeat {
                phrase,
                steps_per_beat: value,
            }),
            (Knob::Length, Some(phrase)) => self.run(Command::SetLength {
                phrase,
                len: value as usize,
            }),
            _ => {}
        }
    }

    /// What the mouse did to `knob`.
    fn knob(&mut self, knob: Knob, action: Action) {
        let Some(current) = self.knob_value(knob) else {
            return;
        };
        let scale = knob.scale();
        match action {
            Action::Begin => {
                self.turning = Some((knob, scale.to_n(current)));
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
                self.set_knob(knob, scale.value_at(n, snap));
            }
            Action::End => {
                self.turning = None;
                if knob.saved() {
                    self.run(Command::End);
                }
            }
            Action::Reset => self.set_knob(knob, knob.default_value()),
            Action::Type => {
                let shown = instrument_doc::format_number(current);
                self.entry = Some(TextEntry::new(knob, &shown));
            }
        }
    }

    /// Applies a value typed into a knob's text box.
    fn type_knob(&mut self, knob: Knob, typed: &str) {
        self.entry = None;
        match typed.trim().parse::<f32>().ok().and_then(|v| knob.fit(v)) {
            Some(v) => self.set_knob(knob, v),
            None => self.toast = Some(format!("`{}` isn't a {} value", typed.trim(), knob.label())),
        }
    }

    /// Plays the phrase on screen alone, as `song.play` would: the song's
    /// bpm, a one-row song of a chain holding just the phrase, looping.
    /// Returns why it can't.
    fn play(&mut self) -> Option<String> {
        self.stop();
        if !self.can_play {
            return Some("no audio device".into());
        }
        let (song, phrase) = (self.song()?, self.phrase.clone()?);
        let load = self.instrument_loader()?;
        let spec = match song_doc::audition_spec(song, &phrase, load) {
            Ok(spec) => spec,
            Err(e) => return Some(e),
        };
        match crate::song::compile(spec) {
            Ok(compiled) => {
                let handle = crate::song_registry::add(compiled);
                crate::song_registry::play(handle);
                self.playing = Some(handle);
                self.plays = Some(Plays::Phrase);
                None
            }
            Err(e) => Some(format!("can't play: {}", e.message)),
        }
    }

    /// Reads an instrument file of the project by name, for playing, or
    /// says why it can't.
    fn instrument_loader(
        &self,
    ) -> Option<impl Fn(&str) -> Result<crate::audio_engine::InstrumentOpts, String> + use<>> {
        let dir = self.instruments_dir.clone()?;
        Some(move |file: &str| {
            let text = std::fs::read_to_string(dir.join(format!("{file}.lua")))
                .map_err(|_| format!("can't play: instrument `{file}` is missing"))?;
            instrument_doc::load_in(&text, dir.parent())
                .map(|doc| doc.to_opts())
                .map_err(|r| format!("can't play: instrument `{file}` is read-only: {r}"))
        })
    }

    /// Stops what plays.
    fn stop(&mut self) {
        if let Some(handle) = self.playing.take() {
            crate::song_registry::stop(handle);
        }
        self.plays = None;
    }

    /// The step of the phrase on screen that plays now: playing alone, or
    /// in the chain entry it was opened from.
    fn playhead(&self) -> Option<usize> {
        match self.plays.as_ref()? {
            Plays::Phrase => crate::song_registry::position(self.playing?, 0).map(|p| p.step),
            Plays::Song | Plays::Chain(_) => self.opened_playhead(),
        }
    }

    /// Plays `midi` on the instrument the cursor step plays, held while
    /// `key` is.
    fn audition(&mut self, key: KeyboardKey, midi: i32) -> Option<String> {
        if !self.can_play {
            return None;
        }
        let name = self.phrase()?.instrument_at(self.cursor)?.0.to_string();
        let file = self.song()?.link(&name)?.to_string();
        let path = self.instruments_dir.as_ref()?.join(format!("{file}.lua"));
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Some(format!("instrument `{file}` is missing"));
        };
        let project = path.parent().and_then(Path::parent);
        let doc = match instrument_doc::load_in(&text, project) {
            Ok(doc) => doc,
            Err(r) => return Some(format!("instrument `{file}` is read-only: {r}")),
        };
        let id = audition::note_on(&instrument_doc::InstrumentDoc {
            freq: super::pitch::midi_to_hz(midi as f32),
            ..doc.clone()
        });
        if doc.sustains() {
            self.piano_voices.push((key, id));
        }
        None
    }

    /// The header and file mark: why the open file isn't being saved.
    fn file_mark(&self) -> Option<&'static str> {
        if self.files.read_only().is_some() {
            Some("read-only")
        } else if self.files.is_unsaved() {
            Some("unsaved")
        } else {
            None
        }
    }
}

// ------------------------------------------------------------------ input

/// Where each header field sits: the song, the phrase, the encoders, the
/// instrument and PLAY.
const SONG_X: f32 = PANEL_X + 10.0;
/// How much of the song name and its mark the header shows.
const SONG_CHARS: usize = 17;
const PHRASE_X: f32 = SONG_X + (SONG_CHARS + 1) as f32 * CHAR_W;
/// The `<` and `>` buttons, on the label row after `SONG`, and how far
/// through the song files each one steps.
const SONG_BUTTONS: [(&str, i32); 2] = [("<", -1), (">", 1)];
const SONG_BUTTONS_X: f32 = SONG_X + 5.0 * CHAR_W;
const SONG_BUTTON_W: f32 = 3.0 * CHAR_W;
const SONG_BUTTON_H: f32 = 22.0;
const SONG_BUTTON_GAP: f32 = 4.0;
/// The `Del` button's width, after `<` and `>` on the label row.
const SONG_DELETE_W: f32 = 5.0 * CHAR_W;
const KNOB_X: f32 = PHRASE_X + 10.0 * CHAR_W + KNOB_RADIUS;
/// Each encoder's distance from the first, in [`Knob::ALL`] order, then the
/// INSTRUMENT field's: `steps/beat` needs the widest gap, the shorter
/// labels after it less, which leaves room for SPACE.
const KNOB_DX: [f32; 5] = [0.0, 165.0, 290.0, 415.0, 540.0];
const INSTRUMENT_FIELD_X: f32 = KNOB_X + KNOB_DX[4];

/// The centre of header knob `i`, in [`Knob::ALL`] order; `i` one past
/// the last is where the INSTRUMENT field would put its encoder.
fn knob_center(i: usize) -> Vector2 {
    Vector2::new(KNOB_X + KNOB_DX[i], KNOB_Y)
}

/// The rectangle of [`SONG_BUTTONS`]' button `i`, the same on both screens.
fn song_button(i: usize) -> Rectangle {
    let x = SONG_BUTTONS_X + i as f32 * (SONG_BUTTON_W + SONG_BUTTON_GAP);
    Rectangle::new(x, HEADER_Y, SONG_BUTTON_W, SONG_BUTTON_H)
}

/// The `Del` button after the song buttons, the same on both screens: it
/// deletes the open song file on a second press.
fn song_delete_button() -> Rectangle {
    let after = song_button(SONG_BUTTONS.len() - 1);
    let x = after.x + SONG_BUTTON_W + SONG_BUTTON_GAP;
    Rectangle::new(x, HEADER_Y, SONG_DELETE_W, SONG_BUTTON_H)
}

/// The open song file's name in the header, under the label row, the same
/// on both screens. A click on it renames the file.
fn song_name_field() -> Rectangle {
    let y = HEADER_Y + 24.0;
    Rectangle::new(SONG_X, y, SONG_CHARS as f32 * CHAR_W, ROW_H)
}

/// How far the song button under `point` steps, if one is there.
fn song_button_at(point: Vector2) -> Option<i32> {
    SONG_BUTTONS
        .iter()
        .enumerate()
        .find(|(i, _)| song_button(*i).check_collision_point_rec(point))
        .map(|(_, (_, by))| *by)
}

/// The INSTRUMENT field, which a click steps through the instruments.
fn instrument_field() -> Rectangle {
    Rectangle::new(INSTRUMENT_FIELD_X, HEADER_Y, 16.0 * CHAR_W, 56.0)
}

/// The SPACE field at the header's right end, on both screens: the space
/// the song is heard through, since songs carry no sends. A click opens
/// the Sends tab.
const SPACE_X: f32 = INSTRUMENT_FIELD_X + 16.0 * CHAR_W + 4.0;
/// How much of the space's name the field shows.
const SPACE_CHARS: usize = 10;

fn space_field() -> Rectangle {
    Rectangle::new(SPACE_X, HEADER_Y, SPACE_CHARS as f32 * CHAR_W, 56.0)
}

/// Whether this frame's click lands on the SPACE field, to open the Sends
/// tab. Never while a name or a knob's value is being typed.
pub(super) fn clicks_space(rl: &RaylibHandle, state: &State) -> bool {
    state.files.dir().is_some()
        && !state.files.names().is_empty()
        && !state.is_typing()
        && rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT)
        && space_field().check_collision_point_rec(rl.get_mouse_position())
}

/// The phrase list's line `i`.
fn list_line(i: usize) -> Rectangle {
    Rectangle::new(LIST_X, LIST_Y + 2.0 + (i + 1) as f32 * ROW_H, LIST_W, ROW_H)
}

/// The rectangle of the step list's row `shown` (from the top).
fn row_rect(shown: usize) -> Rectangle {
    Rectangle::new(CELL_X, ROWS_Y + shown as f32 * ROW_H, CELL_W, ROW_H)
}

pub(super) fn handle_input(rl: &mut RaylibHandle, state: &mut State, dt: f32) -> Option<String> {
    state.sync(dt);
    if state.file_naming.is_some() {
        leave(state);
        type_file_name(rl, state);
        return state.toast.take();
    }
    if state.screen != Screen::Phrase {
        return arrangement::handle_input(rl, state);
    }
    let ctrl = rl.is_key_down(KeyboardKey::KEY_LEFT_CONTROL)
        || rl.is_key_down(KeyboardKey::KEY_RIGHT_CONTROL);
    let shift =
        rl.is_key_down(KeyboardKey::KEY_LEFT_SHIFT) || rl.is_key_down(KeyboardKey::KEY_RIGHT_SHIFT);
    if state.naming.is_some() {
        type_name(rl, state);
        return state.toast.take();
    }
    if state.entry.is_some() {
        return state.toast.take();
    }
    let layout: Vec<(Knob, Vector2)> = Knob::ALL
        .into_iter()
        .enumerate()
        .map(|(i, k)| (k, knob_center(i)))
        .collect();
    for (knob, action) in state.knobs.update(rl, &layout, KNOB_RADIUS) {
        state.knob(knob, action);
    }
    if rl.is_key_pressed(KeyboardKey::KEY_ESCAPE) && state.typing.take().is_none() {
        state.leave_phrase_screen();
        return state.toast.take();
    }
    // F toggles Follow, except where letters type a command.
    if !ctrl && rl.is_key_pressed(KeyboardKey::KEY_F) && state.part.column().is_none() {
        state.arr.follow = !state.arr.follow;
    }
    let pressed = |key| rl.is_key_pressed(key) || rl.is_key_pressed_repeat(key);
    let pages = i32::from(pressed(KeyboardKey::KEY_PAGE_DOWN))
        - i32::from(pressed(KeyboardKey::KEY_PAGE_UP));
    if pages != 0 {
        if ctrl {
            state.step_song(pages);
        } else if !state.step_entry(pages) {
            state.step_phrase(pages);
        }
    }
    if ctrl {
        if rl.is_key_pressed(KeyboardKey::KEY_Z) {
            state.press(if shift { Key::Redo } else { Key::Undo });
        }
        if rl.is_key_pressed(KeyboardKey::KEY_N) {
            if shift {
                state.new_song();
            } else {
                state.new_phrase();
            }
        }
        if rl.is_key_pressed(KeyboardKey::KEY_R) {
            if shift {
                state.start_file_rename();
            } else {
                match state.phrase_name() {
                    Some(name) => state.naming = Some(name),
                    None => state.toast = Some(NO_PHRASE.into()),
                }
            }
        }
        if rl.is_key_pressed(KeyboardKey::KEY_D) {
            state.press(Key::Clone);
        }
        // Not on a key repeat: a held chord would confirm its own delete.
        if shift && rl.is_key_pressed(KeyboardKey::KEY_DELETE) {
            state.press_delete();
        }
        if rl.is_key_pressed(KeyboardKey::KEY_I) {
            state.press(Key::Interpolate);
        }
    }
    // A dragged encoder holds the mouse.
    if state.knobs.dragging().is_none() {
        mouse_input(rl, state);
    }
    cursor_input(rl, state, ctrl);
    let toast = edit_input(rl, state, ctrl);
    if rl.is_key_pressed(KeyboardKey::KEY_SPACE) {
        if state.playing.is_some() {
            state.stop();
        } else if let Some(msg) = state.play() {
            return Some(msg);
        }
    }
    toast.or_else(|| state.toast.take())
}

/// Clicks on the header's song buttons, song name and INSTRUMENT field, the
/// phrase list and the step list, and the wheel over the step list.
fn mouse_input(rl: &RaylibHandle, state: &mut State) {
    let mouse = rl.get_mouse_position();
    let left = rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT);
    let right = rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_RIGHT);
    if left
        && (state.click_song_button(mouse)
            || state.click_song_delete(mouse)
            || state.click_song_name(mouse))
    {
        return;
    }
    if instrument_field().check_collision_point_rec(mouse) {
        if left {
            state.cycle_phrase_instrument(1);
        } else if right {
            state.cycle_phrase_instrument(-1);
        }
        return;
    }
    if !left {
        let wheel = rl.get_mouse_wheel_move();
        if wheel != 0.0 && mouse.x >= GRID_X && mouse.y >= ROWS_Y {
            let len = state.phrase().map_or(0, |p| p.steps.len());
            let most = len.saturating_sub(ROWS_VISIBLE);
            state.first_step = if wheel > 0.0 {
                state.first_step.saturating_sub(3)
            } else {
                (state.first_step + 3).min(most)
            };
        }
        return;
    }
    // The chain the phrase came from: a click opens one of its entries.
    if let Some(entries) = state.opened_entries() {
        let hit = (0..entries.len()).find(|&i| list_line(i + 1).check_collision_point_rec(mouse));
        if let Some(i) = hit {
            state.open_entry(i, &entries[i]);
            return;
        }
    }
    let names: Vec<String> = match state.opened_entries() {
        Some(_) => Vec::new(),
        None => state
            .song()
            .map(|s| s.phrases.iter().map(|p| p.name.clone()).collect())
            .unwrap_or_default(),
    };
    if let Some(name) = names
        .iter()
        .enumerate()
        .find(|(i, _)| list_line(*i).check_collision_point_rec(mouse))
        .map(|(_, name)| name.clone())
    {
        state.show_phrase(&name);
        return;
    }
    let len = state.phrase().map_or(0, |p| p.steps.len());
    for shown in 0..ROWS_VISIBLE.min(len.saturating_sub(state.first_step)) {
        let r = row_rect(shown);
        let instrument = Rectangle::new(INSTRUMENT_X, r.y, INSTRUMENT_W, ROW_H);
        if r.check_collision_point_rec(mouse) || instrument.check_collision_point_rec(mouse) {
            state.typing = None;
            state.cursor = state.first_step + shown;
            state.part = if instrument.check_collision_point_rec(mouse) {
                Part::Instrument
            } else {
                Part::Cell(part_at(r, mouse))
            };
            state.clamp_cursor();
            return;
        }
    }
}

/// Arrows move the cursor; with Ctrl they change what it's on.
fn cursor_input(rl: &RaylibHandle, state: &mut State, ctrl: bool) {
    let pressed = |key| rl.is_key_pressed(key) || rl.is_key_pressed_repeat(key);
    let arrow = |key, delta: isize| if pressed(key) { delta } else { 0 };
    let across = arrow(KeyboardKey::KEY_RIGHT, 1) + arrow(KeyboardKey::KEY_LEFT, -1);
    let steps = arrow(KeyboardKey::KEY_DOWN, 1) + arrow(KeyboardKey::KEY_UP, -1);
    if ctrl {
        let (fine, coarse) = (across as i32, -(steps as i32));
        if (fine, coarse) != (0, 0) {
            state.press(Key::Nudge { fine, coarse });
        }
    } else if (across, steps) != (0, 0) {
        state.typing = None;
        state.step_cursor(across, steps);
    }
}

/// The tab hears no more held keys, since another tab, the close dialog or
/// the file name box takes the input: every voice a piano key holds goes into its release, since
/// the key comes up where this tab no longer hears it.
pub(super) fn leave(state: &mut State) {
    for (_, id) in state.piano_voices.drain(..) {
        audition::note_off(id);
    }
}

/// The piano and the editing keys.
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
    if pressed(KeyboardKey::KEY_ENTER) || pressed(KeyboardKey::KEY_KP_ENTER) {
        state.press(Key::Insert);
    }
    if pressed(KeyboardKey::KEY_DELETE) {
        state.press(Key::Delete);
    }
    match state.part {
        Part::Cell(CursorPart::Note) => {}
        Part::Cell(CursorPart::Volume) => {
            for (key, digit) in DIGIT_KEYS {
                if rl.is_key_pressed(key) {
                    state.press(Key::Digit(digit));
                }
            }
            return None;
        }
        Part::Cell(CursorPart::CommandType(_)) => {
            for letter in b'A'..=b'Z' {
                if rl.is_key_pressed(letter_key(letter)) {
                    state.press(Key::Letter(letter));
                }
            }
            return None;
        }
        Part::Cell(CursorPart::CommandValue(_)) => {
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
        Part::Instrument => return None,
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

/// A key that closes a name box.
enum BoxKey {
    Enter,
    Escape,
}

/// A name box's keys: `Backspace` takes back the last character of `typed`,
/// and `Enter` or `Esc` is returned.
fn box_key(rl: &RaylibHandle, typed: Option<&mut String>) -> Option<BoxKey> {
    let pressed = |key| rl.is_key_pressed(key);
    if (pressed(KeyboardKey::KEY_BACKSPACE) || rl.is_key_pressed_repeat(KeyboardKey::KEY_BACKSPACE))
        && let Some(typed) = typed
    {
        typed.pop();
    }
    if pressed(KeyboardKey::KEY_ESCAPE) {
        Some(BoxKey::Escape)
    } else if pressed(KeyboardKey::KEY_ENTER) || pressed(KeyboardKey::KEY_KP_ENTER) {
        Some(BoxKey::Enter)
    } else {
        None
    }
}

/// The phrase's new name, typed: `Enter` renames, `Esc` cancels.
fn type_name(rl: &mut RaylibHandle, state: &mut State) {
    while let Some(c) = rl.get_char_pressed() {
        state.type_name_char(c);
    }
    match box_key(rl, state.naming.as_mut()) {
        Some(BoxKey::Escape) => state.naming = None,
        Some(BoxKey::Enter) => state.finish_naming(),
        None => {}
    }
}

/// The open file's new name, typed: `Enter` renames, `Esc` cancels.
fn type_file_name(rl: &mut RaylibHandle, state: &mut State) {
    while let Some(c) = rl.get_char_pressed() {
        state.type_file_name_char(c);
    }
    match box_key(rl, state.file_naming.as_mut()) {
        Some(BoxKey::Escape) => state.file_naming = None,
        Some(BoxKey::Enter) => state.finish_file_naming(),
        None => {}
    }
}

/// Follows what plays. Runs every frame, whichever tab shows.
pub(super) fn tick(state: &mut State) {
    let ended = crate::song_registry::poll();
    if state.playing.is_some_and(|h| ended.contains(&h)) {
        state.playing = None;
        state.plays = None;
    }
}

// ---------------------------------------------------------------- drawing

fn text(d: &mut RaylibDrawHandle, font: &Font, s: &str, x: f32, y: f32, color: Color) {
    d.draw_text_ex(font, s, Vector2::new(x, y), SMALL, 0.0, color);
}

/// `s` cut to `max` characters.
fn clip(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

/// The hint line's keys.
const HINT: &str = "ctrl+arrows: change  space: play  pgup/pgdn: chain entry  f: follow  \
                    ctrl+r: rename  esc: chain";
/// The hint line while the song file's name is typed, on both screens.
const FILE_NAME_HINT: &str = "a-z A-Z 0-9 _ -  enter: rename the song file  esc: cancel";

pub(super) fn draw(d: &mut RaylibDrawHandle, font: &Font, state: &mut State, space: &Space) {
    d.gui_panel(
        Rectangle::new(PANEL_X, PANEL_Y, PANEL_W, super::PANEL_H),
        "",
    );
    let Some(dir) = state.files.dir() else {
        text(
            d,
            font,
            "no project: run `nekomata tools <project>` to edit its songs",
            LIST_X,
            LIST_Y,
            theme::TEXT_MUTED,
        );
        return;
    };
    if state.files.names().is_empty() {
        let line = format!("no song files in {}: Ctrl+Shift+N makes one", dir.display());
        text(d, font, &line, LIST_X, LIST_Y, theme::TEXT_MUTED);
        return;
    }
    draw_space(d, font, space);
    if state.screen != Screen::Phrase {
        return arrangement::draw(d, font, state);
    }
    draw_header(d, font, state);
    if state.file_naming.is_some() {
        let y = HINT_Y;
        text(
            d,
            font,
            FILE_NAME_HINT,
            PANEL_X + 10.0,
            y,
            theme::TEXT_MUTED,
        );
    }
    if let Some(read_only) = state.files.read_only() {
        let reason = format!("read-only: {}", read_only.reason);
        text(d, font, &clip(&reason, 96), LIST_X, LIST_Y, theme::DANGER);
        return;
    }
    draw_list(d, font, state);
    draw_steps(d, font, state);
    draw_detail(d, font, state);
    if state.file_naming.is_none() {
        text(d, font, HINT, PANEL_X + 10.0, HINT_Y, theme::TEXT_MUTED);
    }
}

/// The header's SPACE field, the same on both screens.
fn draw_space(d: &mut RaylibDrawHandle, font: &Font, space: &Space) {
    let field = space_field();
    let hovered = field.check_collision_point_rec(d.get_mouse_position());
    let label = if hovered {
        theme::ACCENT
    } else {
        theme::TEXT_MUTED
    };
    text(d, font, "SPACE", field.x, HEADER_Y, label);
    let name = clip(space.label(), SPACE_CHARS);
    text(d, font, &name, field.x, HEADER_Y + 24.0, theme::TEXT);
}

/// What the file name box shows of `typed`: its end, where the typing is,
/// and the caret.
fn name_box_text(typed: &str) -> String {
    let skip = (typed.chars().count() + 1).saturating_sub(SONG_CHARS);
    let end: String = typed.chars().skip(skip).collect();
    format!("{end}_")
}

/// The header's SONG field, the same on both screens: the `<`, `>` and
/// `Del` buttons, and the open file's name and mark, lit under the mouse, or the
/// new name being typed.
fn draw_song_field(d: &mut RaylibDrawHandle, font: &Font, state: &State) {
    text(d, font, "SONG", SONG_X, HEADER_Y, theme::TEXT_MUTED);
    let mouse = d.get_mouse_position();
    for (i, (label, _)) in SONG_BUTTONS.into_iter().enumerate() {
        let r = song_button(i);
        let color = if !state.has_other_songs() {
            theme::BORDER
        } else if r.check_collision_point_rec(mouse) {
            theme::ACCENT
        } else {
            theme::TEXT
        };
        d.draw_rectangle_rec(r, theme::SURFACE_HIGH);
        d.draw_rectangle_lines_ex(r, 1.0, theme::BORDER);
        text(d, font, label, r.x + CHAR_W, r.y - 1.0, color);
    }
    let r = song_delete_button();
    let color = if state.delete.is_armed() {
        theme::DANGER
    } else if r.check_collision_point_rec(mouse) && !state.has_open_box() {
        theme::ACCENT
    } else {
        theme::TEXT
    };
    d.draw_rectangle_rec(r, theme::SURFACE_HIGH);
    d.draw_rectangle_lines_ex(r, 1.0, theme::BORDER);
    text(d, font, "Del", r.x + CHAR_W, r.y - 1.0, color);
    let field = song_name_field();
    if let Some(typed) = &state.file_naming {
        let r = Rectangle::new(field.x - 4.0, field.y - 2.0, field.width + 8.0, ROW_H + 4.0);
        d.draw_rectangle_rec(r, theme::SURFACE_HIGH);
        d.draw_rectangle_lines_ex(r, 2.0, theme::ACCENT);
        text(
            d,
            font,
            &name_box_text(typed),
            field.x,
            field.y,
            theme::TEXT,
        );
        return;
    }
    let name = state.files.open_name().unwrap_or("-");
    let name = match state.file_mark() {
        Some(mark) => format!("{name} ({mark})"),
        None => name.to_string(),
    };
    let name = clip(&name, SONG_CHARS);
    let color = if field.check_collision_point_rec(mouse) && !state.has_open_box() {
        theme::ACCENT
    } else {
        theme::TEXT
    };
    text(d, font, &name, field.x, field.y, color);
}

/// The header: song, phrase, encoders, instrument and PLAY.
fn draw_header(d: &mut RaylibDrawHandle, font: &Font, state: &mut State) {
    let label_y = HEADER_Y;
    let value_y = HEADER_Y + 24.0;
    draw_song_field(d, font, state);
    text(d, font, "PHRASE", PHRASE_X, label_y, theme::TEXT_MUTED);
    match &state.naming {
        Some(typed) => {
            let r = Rectangle::new(PHRASE_X - 4.0, value_y - 2.0, 11.0 * CHAR_W, ROW_H + 4.0);
            d.draw_rectangle_rec(r, theme::SURFACE_HIGH);
            d.draw_rectangle_lines_ex(r, 2.0, theme::ACCENT);
            text(
                d,
                font,
                &format!("{typed}_"),
                PHRASE_X,
                value_y,
                theme::TEXT,
            );
        }
        None => {
            let name = state.phrase.clone().unwrap_or_else(|| "--".into());
            text(d, font, &name, PHRASE_X, value_y, theme::ACCENT);
        }
    }
    for (i, knob) in Knob::ALL.into_iter().enumerate() {
        let Some(value) = state.knob_value(knob) else {
            continue;
        };
        let center = knob_center(i);
        let n = knob.scale().to_n(value);
        let selected = state.knobs.dragging() == Some(knob);
        encoder::draw(d, center, KNOB_RADIUS, n, theme::ACCENT, true, selected);
        let kx = center.x + KNOB_LABEL_DX;
        text(d, font, knob.label(), kx, label_y, theme::TEXT_MUTED);
        let shown = instrument_doc::format_number(value);
        text(d, font, &shown, kx, value_y, theme::TEXT);
    }
    let field = instrument_field();
    text(d, font, "INSTRUMENT", field.x, label_y, theme::TEXT_MUTED);
    let instrument = state
        .phrase()
        .map(|p| p.instrument.clone().unwrap_or_else(|| "--".into()));
    if let Some(instrument) = instrument {
        text(
            d,
            font,
            &clip(&instrument, 15),
            field.x,
            value_y,
            theme::TEXT,
        );
    }
    if let Some(entry) = &mut state.entry {
        let i = Knob::ALL.iter().position(|k| *k == entry.key).unwrap_or(0);
        let c = knob_center(i);
        let bounds = Rectangle::new(c.x - 44.0, c.y + KNOB_RADIUS + 4.0, 88.0, 30.0);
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

/// The left pane: the chain the phrase was opened from, or (with no
/// chain) the song's phrases.
fn draw_list(d: &mut RaylibDrawHandle, font: &Font, state: &State) {
    let h = DETAIL_Y + DETAIL_H - LIST_Y + 2.0;
    let pane = Rectangle::new(LIST_X, LIST_Y - 2.0, LIST_W, h);
    d.draw_rectangle_rec(pane, theme::SURFACE_HIGH);
    d.draw_rectangle_lines_ex(pane, 1.0, theme::BORDER);
    if let (Some(opened), Some(chain)) = (&state.arr.opened, state.opened_chain()) {
        let title = format!("CHAIN {}", opened.chain);
        text(
            d,
            font,
            &title,
            LIST_X + 6.0,
            LIST_Y + 2.0,
            theme::TEXT_MUTED,
        );
        let r = list_line(0);
        let place = format!("T{} r{:02}", opened.track + 1, opened.row);
        text(d, font, &place, r.x + 6.0, r.y, theme::TEXT_MUTED);
        let follow = if state.arr.follow { "follow" } else { "" };
        let x = r.x + r.width - 7.0 * CHAR_W;
        text(d, font, follow, x, r.y, theme::ACCENT);
        for (i, entry) in chain.entries.iter().enumerate() {
            let r = list_line(i + 1);
            let on = i == opened.entry;
            if on {
                d.draw_rectangle_rec(r, theme::BG);
            }
            text(
                d,
                font,
                &format!("{i:02}"),
                r.x + 6.0,
                r.y,
                theme::TEXT_MUTED,
            );
            let color = if on { theme::ACCENT } else { theme::TEXT };
            text(d, font, &entry.phrase, r.x + 4.0 * CHAR_W, r.y, color);
            if entry.transpose != 0 {
                let t = format!("{:+3}", entry.transpose);
                let x = r.x + r.width - 4.0 * CHAR_W;
                text(d, font, &t, x, r.y, theme::ACCENT);
            }
        }
        return;
    }
    text(
        d,
        font,
        "PHRASES",
        LIST_X + 6.0,
        LIST_Y + 2.0,
        theme::TEXT_MUTED,
    );
    if state.playing.is_some() {
        let x = LIST_X + LIST_W - 6.0 - 4.0 * CHAR_W;
        text(d, font, "PLAY", x, LIST_Y + 2.0, theme::ACCENT);
    }
    let Some(song) = state.song() else { return };
    let fits = ((h / ROW_H) as usize).saturating_sub(2);
    for (i, phrase) in song.phrases.iter().enumerate().take(fits) {
        let r = list_line(i);
        let on = state.phrase.as_deref() == Some(phrase.name.as_str());
        if on {
            d.draw_rectangle_rec(r, theme::BG);
        }
        let color = if on { theme::ACCENT } else { theme::TEXT };
        text(d, font, &phrase.name, r.x + 6.0, r.y, color);
        let len = format!("{:>3}", phrase.steps.len());
        let x = r.x + r.width - 4.0 * CHAR_W;
        text(d, font, &len, x, r.y, theme::TEXT_MUTED);
    }
}

/// The step list: titles, step numbers, beat lines, cells, instruments,
/// the cursor and the playhead.
fn draw_steps(d: &mut RaylibDrawHandle, font: &Font, state: &State) {
    let titles = [
        ("NOTE", CELL_X + 8.0),
        ("VO", CELL_X + step_cell::VOLUME_X),
        ("INSTRUMENT", INSTRUMENT_X + 8.0),
    ];
    for (title, x) in titles {
        text(d, font, title, x, GRID_Y, theme::TEXT_MUTED);
    }
    for (column, key) in crate::step_command::COLUMN_KEYS.iter().enumerate() {
        let x = CELL_X + step_cell::column_x(column) + step_cell::COMMAND_X;
        text(d, font, &key.to_uppercase(), x, GRID_Y, theme::TEXT_MUTED);
    }
    let Some(phrase) = state.phrase() else {
        text(d, font, NO_PHRASE, CELL_X, ROWS_Y, theme::TEXT_MUTED);
        return;
    };
    let width = GUTTER + CELL_W + INSTRUMENT_W;
    let playhead = state.playhead();
    let shown = (state.first_step..phrase.steps.len()).take(ROWS_VISIBLE);
    for (row, at) in shown.enumerate() {
        let r = row_rect(row);
        let line = Rectangle::new(GRID_X, r.y, width, ROW_H);
        let on_beat = super::step_cell::on_beat(at, phrase.steps_per_beat);
        if on_beat && row > 0 {
            d.draw_line_ex(
                Vector2::new(GRID_X, r.y),
                Vector2::new(GRID_X + width, r.y),
                1.0,
                theme::BORDER,
            );
        }
        if playhead == Some(at) {
            d.draw_rectangle_rec(line, theme::SURFACE_HIGH);
        }
        let number = if on_beat {
            theme::TEXT_DIM
        } else {
            theme::TEXT_MUTED
        };
        text(d, font, &format!("{at:02}"), GRID_X + 8.0, r.y, number);
        let step = &phrase.steps[at];
        let here = state.cursor == at;
        let typed = state.typing.as_deref().filter(|_| here);
        let volume = typed
            .filter(|_| state.part == Part::Cell(CursorPart::Volume))
            .map(|t| format!("{t:_<3}"));
        let command_typed = match (typed, state.part) {
            (Some(t), Part::Cell(part)) if part.column().is_some() => Some((part, t)),
            _ => None,
        };
        let commands = step_cell::grid_commands(step.step, command_typed);
        draw_step(d, font, step.step, volume.as_deref(), &commands, r);
        // The instrument it plays: named here, else dimmed.
        let (name, color) = match (&step.instrument, phrase.instrument_at(at)) {
            (Some(name), _) => (name.clone(), theme::TEXT),
            (None, Some((name, _))) => (name.to_string(), theme::TEXT_MUTED),
            (None, None) => ("--".into(), theme::TEXT_MUTED),
        };
        text(d, font, &clip(&name, 20), INSTRUMENT_X + 8.0, r.y, color);
        if here {
            let cursor = match state.part {
                Part::Cell(part) => part_rect(r, part),
                Part::Instrument => Rectangle::new(INSTRUMENT_X, r.y, INSTRUMENT_W, ROW_H),
            };
            d.draw_rectangle_lines_ex(cursor, 2.0, theme::ACCENT);
        }
    }
    d.draw_rectangle_lines_ex(
        Rectangle::new(GRID_X, ROWS_Y, width, ROW_H * ROWS_VISIBLE as f32),
        1.0,
        theme::BORDER,
    );
}

/// The step panel: the cursor step in words.
fn draw_detail(d: &mut RaylibDrawHandle, font: &Font, state: &State) {
    let w = PANEL_X + PANEL_W - 10.0 - GRID_X;
    let r = Rectangle::new(GRID_X, DETAIL_Y, w, DETAIL_H);
    d.draw_rectangle_rec(r, theme::SURFACE_HIGH);
    d.draw_rectangle_lines_ex(r, 1.0, theme::BORDER);
    for (i, line) in detail_lines(state).iter().enumerate() {
        let color = if i == 0 { theme::ACCENT } else { theme::TEXT };
        text(
            d,
            font,
            &clip(line, 80),
            r.x + 8.0,
            r.y + 6.0 + i as f32 * ROW_H,
            color,
        );
    }
}

/// The step panel's lines for the cursor step.
fn detail_lines(state: &State) -> Vec<String> {
    let Some(phrase) = state.phrase() else {
        return Vec::new();
    };
    let at = state.cursor;
    let Some(step) = phrase.steps.get(at) else {
        return Vec::new();
    };
    let spb = phrase.steps_per_beat.max(f32::MIN_POSITIVE);
    let beat = (at as f32 / spb).floor() as usize + 1;
    let beats = instrument_doc::format_number(phrase.steps.len() as f32 / spb);
    let note = match step.step {
        Step::Note { midi, .. } => step_cell::grid_note(midi),
        Step::Rest { .. } => "rest".into(),
        Step::Tie { .. } => "tie".into(),
    };
    let instrument = match (&step.instrument, phrase.instrument_at(at)) {
        (Some(name), _) => format!("{name} (set here)"),
        (None, Some((name, Some(from)))) => format!("{name} (from step {from:02})"),
        (None, Some((name, None))) => format!("{name} (from the phrase)"),
        (None, None) => "-- (none: Ctrl+Up on the instrument picks one)".into(),
    };
    let typed = state
        .typing
        .as_deref()
        .filter(|_| matches!(state.part, Part::Cell(CursorPart::CommandType(_))));
    // The command column under the cursor, else the first.
    let column = state.part.column().unwrap_or(0);
    let [cmd, help] = step_cell::command_lines(Some(step.step), column, typed, "");
    vec![
        format!("step {at:02}  beat {beat} of {beats}"),
        format!("note {note}  volume {}", step_cell::grid_volume(step.step)),
        format!("instrument {instrument}"),
        cmd,
        help,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use arrangement::Arrange;

    /// A temporary project folder, removed on drop.
    struct TempDir(tempfile::TempDir);

    impl TempDir {
        fn path(&self) -> &Path {
            self.0.path()
        }
    }

    const BASS: &str = "return { model = synth.VA }\n";

    /// A project with instruments `bass` and `lead`, and `songs/tune.lua`
    /// holding `text`, opened in the tab.
    fn opened(text: &str) -> (TempDir, State) {
        let dir = TempDir(tempfile::tempdir().unwrap());
        let instruments = dir.path().join("instruments");
        std::fs::create_dir_all(&instruments).unwrap();
        std::fs::write(instruments.join("bass.lua"), BASS).unwrap();
        std::fs::write(instruments.join("lead.lua"), BASS).unwrap();
        std::fs::create_dir_all(dir.path().join("songs")).unwrap();
        std::fs::write(dir.path().join("songs/tune.lua"), text).unwrap();
        let state = State::new(Some(dir.path()), false);
        (dir, state)
    }

    fn on_disk(dir: &TempDir) -> String {
        std::fs::read_to_string(dir.path().join("songs/tune.lua")).unwrap()
    }

    fn new_song_text() -> String {
        song_doc::save(&song_doc::new_song())
    }

    fn steps(state: &State) -> Vec<Step> {
        state
            .phrase()
            .unwrap()
            .steps
            .iter()
            .map(|s| s.step)
            .collect()
    }

    /// Runs `act` and returns the warnings it logged.
    fn logged(act: impl FnOnce()) -> Vec<String> {
        crate::msg::take_warnings();
        act();
        crate::msg::take_warnings()
    }

    /// `Enter` three times on the first song cell: a new chain `01`
    /// holding new phrase `01`, its chain pane, then the phrase screen.
    fn enter_phrase_screen(state: &mut State) {
        for _ in 0..3 {
            state.arrange(Arrange::Enter);
        }
        assert_eq!(state.screen, Screen::Phrase);
    }

    /// Chain `name`'s phrases, by chain entry.
    fn chain_phrases(state: &State, name: &str) -> Vec<String> {
        let chain = state.song().unwrap().chain(name).unwrap();
        chain.entries.iter().map(|e| e.phrase.clone()).collect()
    }

    /// A song with chain `c` playing phrases `a` and `b` (on `bass`) in
    /// the first song cell.
    const CHAINED: &str = "return { instruments = { bass = require(\"instruments.bass\") }, \
        phrases = { a = { instrument = \"bass\", steps = \"C4\" }, \
                    b = { instrument = \"bass\", steps = \"D4, E4\" } }, \
        chains = { c = { \"a\", \"b\" } }, rows = { { \"c\" } } }";

    /// [`CHAINED`] with chain `d` playing phrase `x`, placed nowhere.
    fn with_draft() -> String {
        CHAINED
            .replace(
                "steps = \"D4, E4\" } }",
                "steps = \"D4, E4\" }, \
                x = { instrument = \"bass\", steps = \"G4\" } }",
            )
            .replace(
                "c = { \"a\", \"b\" } }",
                "c = { \"a\", \"b\" }, d = { \"x\" } }",
            )
    }

    #[test]
    fn clearing_unused_saves_without_them_and_says_what_went() {
        let (dir, mut state) = opened(&with_draft());
        assert_eq!(state.song().unwrap().chains.len(), 2);
        state.clear_unused();
        let song = song_doc::load(&on_disk(&dir)).unwrap();
        assert!(song.chain("d").is_none());
        assert!(song.phrase("x").is_none());
        assert_eq!(chain_phrases(&state, "c"), ["a", "b"]);
        assert_eq!(state.toast.as_deref(), Some("removed 1 chain, 1 phrase"));
    }

    #[test]
    fn clearing_the_unused_phrase_on_screen_shows_the_first_phrase_and_stops_it() {
        let (_dir, mut state) = opened(&with_draft());
        state.show_phrase("x");
        state.plays = Some(Plays::Phrase);
        state.clear_unused();
        assert_eq!(state.phrase.as_deref(), Some("a"));
        assert_eq!(state.plays, None);
    }

    #[test]
    fn clearing_unused_with_nothing_unused_changes_nothing_and_logs_nothing() {
        let (dir, mut state) = opened(CHAINED);
        let warnings = logged(|| state.clear_unused());
        assert!(warnings.is_empty());
        assert_eq!(on_disk(&dir), CHAINED, "not rewritten");
        assert_eq!(state.toast, None);
    }

    #[test]
    fn a_new_phrase_goes_in_the_open_chain_after_the_phrase_on_screen() {
        let (dir, mut state) = opened(CHAINED);
        state.arrange(Arrange::Enter);
        state.arrange(Arrange::Enter);
        assert_eq!(state.phrase.as_deref(), Some("a"));
        state.new_phrase();
        assert_eq!(chain_phrases(&state, "c"), ["a", "01", "b"]);
        assert_eq!(state.phrase.as_deref(), Some("01"));
        assert_eq!(state.arr.opened.as_ref().unwrap().entry, 1, "lit");
        let song = song_doc::load(&on_disk(&dir)).unwrap();
        let p = song.phrase("01").unwrap();
        assert_eq!(p.instrument.as_deref(), Some("bass"), "a's instrument");
        state.new_phrase();
        assert_eq!(chain_phrases(&state, "c"), ["a", "01", "02", "b"]);
    }

    #[test]
    fn a_new_phrase_in_a_full_chain_or_with_no_chain_open_is_refused_and_logged() {
        let sixteen = format!("c = {{ {} }}", ["\"a\""; 16].join(", "));
        let full = CHAINED.replace("c = { \"a\", \"b\" }", &sixteen);
        let (dir, mut state) = opened(&full);
        state.arrange(Arrange::Enter);
        state.arrange(Arrange::Enter);
        let before = on_disk(&dir);
        let warnings = logged(|| state.new_phrase());
        assert_eq!(warnings, ["songs: chain c already has 16 chain entries"]);
        assert_eq!(on_disk(&dir), before);
        assert_eq!(state.toast, None);
        // The chain gone (an outside edit): nothing to place it in.
        state.arr.opened = None;
        let warnings = logged(|| state.new_phrase());
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(on_disk(&dir), before);
        assert_eq!(state.toast, None);
    }

    #[test]
    fn a_new_chain_with_no_instrument_anywhere_is_refused_and_logged() {
        let (dir, mut state) = opened(&new_song_text());
        for file in ["bass", "lead"] {
            std::fs::remove_file(dir.path().join(format!("instruments/{file}.lua"))).unwrap();
        }
        let warnings = logged(|| state.arrange(Arrange::Enter));
        assert_eq!(warnings, [format!("songs: {}", song_doc::NO_INSTRUMENT)]);
        assert_eq!(on_disk(&dir), new_song_text());
    }

    #[test]
    fn writing_steps_instruments_and_commands_saves_and_reopens_unchanged() {
        let (dir, mut state) = opened(&new_song_text());
        enter_phrase_screen(&mut state);
        state.press(Key::Piano(60));
        assert_eq!(state.cursor, 1, "the cursor moves down a step");
        state.press(Key::Tie);
        state.press(Key::Rest);
        // The volume and a command on step 0.
        state.cursor = 0;
        state.part = Part::Cell(CursorPart::Volume);
        for digit in [0, 5, 0] {
            state.press(Key::Digit(digit));
        }
        state.cursor = 0;
        state.part = Part::Cell(CursorPart::CommandType(0));
        state.press(Key::Letter(b'P'));
        state.press(Key::Letter(b'S'));
        state.part = Part::Cell(CursorPart::CommandValue(0));
        state.press(Key::Hex(0));
        state.press(Key::Hex(5));
        // Step 0 plays `lead` (linked now), step 2 changes to `bass`.
        state.cursor = 0;
        state.part = Part::Instrument;
        state.press(Key::Nudge { fine: 0, coarse: 1 });
        state.cursor = 2;
        state.press(Key::Nudge { fine: 0, coarse: 1 });
        state.press(Key::Nudge { fine: 0, coarse: 1 });
        let text = on_disk(&dir);
        let p = &song_doc::load(&text).unwrap().phrases[0];
        assert_eq!(
            p.steps[0].step,
            Step::Note {
                midi: 60,
                volume: Some(0.5),
                cmds: crate::step_command::StepCommands::one(Some(StepCommand {
                    kind: CommandType::Psl,
                    value: 5
                })),
            }
        );
        assert_eq!(p.steps[1].step, Step::TIE);
        assert_eq!(p.steps[0].instrument.as_deref(), Some("bass"));
        assert_eq!(p.steps[2].instrument.as_deref(), Some("lead"));

        // Reopened, it reads and saves the same.
        let state = State::new(Some(dir.path()), false);
        assert_eq!(state.song(), Some(&song_doc::load(&text).unwrap()));
        assert_eq!(song_doc::save(state.song().unwrap()), text);
    }

    #[test]
    fn the_phrase_instrument_cycles_through_instruments_and_never_to_none() {
        let (_dir, mut state) = opened(&new_song_text());
        enter_phrase_screen(&mut state);
        assert_eq!(
            state.phrase().unwrap().instrument.as_deref(),
            Some("bass"),
            "the project's first instrument, linked"
        );
        assert_eq!(
            state.choices(),
            [
                Choice::Keep,
                Choice::Linked("bass".into()),
                Choice::File("lead".into())
            ]
        );
        state.cycle_phrase_instrument(1);
        assert_eq!(state.phrase().unwrap().instrument.as_deref(), Some("lead"));
        assert_eq!(state.song().unwrap().link("lead"), Some("lead"));
        state.cycle_phrase_instrument(1);
        assert_eq!(state.phrase().unwrap().instrument.as_deref(), Some("bass"));
        state.cycle_phrase_instrument(-1);
        assert_eq!(state.phrase().unwrap().instrument.as_deref(), Some("lead"));
    }

    #[test]
    fn clearing_the_only_instrument_a_phrase_names_is_refused_and_logged() {
        let text = CHAINED.replace(
            "a = { instrument = \"bass\", steps = \"C4\" }",
            "a = { steps = { { note = \"C4\", instrument = \"bass\" } } }",
        );
        let (dir, mut state) = opened(&text);
        assert_eq!(state.phrase.as_deref(), Some("a"));
        state.part = Part::Instrument;
        let before = on_disk(&dir);
        let warnings = logged(|| state.press(Key::Delete));
        assert_eq!(warnings, ["songs: phrase 'a' names no instrument"]);
        assert_eq!(on_disk(&dir), before);
        assert_eq!(state.toast, None);
    }

    /// Types `text` into the phrase name box and presses `Enter`.
    fn rename(state: &mut State, text: &str) {
        state.naming = Some(String::new());
        for c in text.chars() {
            state.type_name_char(c);
        }
        state.finish_naming();
    }

    #[test]
    fn renaming_a_phrase_renames_its_chain_entries_on_disk() {
        let text = CHAINED.replace("c = { \"a\", \"b\" }", "c = { \"a\", \"a\" }");
        let (dir, mut state) = opened(&text);
        assert_eq!(state.phrase.as_deref(), Some("a"));
        rename(&mut state, "intro");
        assert_eq!(state.naming, None);
        assert_eq!(state.phrase.as_deref(), Some("intro"));
        let song = song_doc::load(&on_disk(&dir)).unwrap();
        let plays: Vec<&str> = song.chains[0]
            .entries
            .iter()
            .map(|e| e.phrase.as_str())
            .collect();
        assert_eq!(plays, ["intro", "intro"]);
    }

    #[test]
    fn a_refused_rename_is_logged_not_shown() {
        let (dir, mut state) = opened(CHAINED);
        let before = on_disk(&dir);
        let warnings = logged(|| rename(&mut state, "b"));
        assert_eq!(warnings, ["songs: a phrase named b already exists"]);
        assert_eq!(state.toast, None);
        assert_eq!(on_disk(&dir), before);
        assert_eq!(state.phrase.as_deref(), Some("a"));
    }

    /// Types `text` into the open file's name box in place of what it
    /// holds, and presses `Enter`.
    fn rename_file(state: &mut State, text: &str) {
        state.start_file_rename();
        state.file_naming = Some(String::new());
        for c in text.chars() {
            state.type_file_name_char(c);
        }
        state.finish_file_naming();
    }

    #[test]
    fn renaming_the_file_keeps_its_undo_and_warns_about_game_code() {
        let (dir, mut state) = opened(CHAINED);
        state.set_knob(Knob::Bpm, 90.0);
        rename_file(&mut state, "Boss-1 theme!");
        assert_eq!(state.files.open_name(), Some("Boss-1theme"));
        assert_eq!(state.file_naming, None);
        let toast = state.toast.take().unwrap();
        assert!(toast.contains("require(\"songs.tune\")"), "{toast}");
        assert!(!dir.path().join("songs/tune.lua").exists());
        state.press(Key::Undo);
        let text = std::fs::read_to_string(dir.path().join("songs/Boss-1theme.lua")).unwrap();
        assert_eq!(
            song_doc::load(&text).unwrap().bpm,
            song_doc::load(CHAINED).unwrap().bpm,
            "undo reaches the renamed file"
        );
    }

    #[test]
    fn a_new_song_opens_with_its_rename_holding_its_whole_name() {
        let (dir, mut state) = opened(CHAINED);
        state.arrange(Arrange::Enter);
        state.arrange(Arrange::Enter);
        assert_eq!(state.screen, Screen::Phrase);
        state.new_song();
        assert_eq!(state.files.open_name(), Some("song_1"));
        assert_eq!(state.file_naming.as_deref(), Some("song_1"));
        assert!(state.is_typing(), "Esc is the name box's");
        // Enter on the unchanged name keeps it, and the toast New left.
        state.finish_file_naming();
        assert_eq!(state.file_naming, None);
        assert_eq!(state.toast.as_deref(), Some("saved songs/song_1.lua"));
        assert!(dir.path().join("songs/song_1.lua").exists());
    }

    #[test]
    fn a_refused_file_name_keeps_the_box_open_and_says_why() {
        let (dir, mut state) = opened(CHAINED);
        state.new_song();
        rename_file(&mut state, "Tune");
        assert_eq!(state.file_naming.as_deref(), Some("Tune"), "to be fixed");
        let toast = state.toast.take().unwrap();
        assert!(toast.contains("Tune already exists"), "{toast}");
        rename_file(&mut state, "");
        assert_eq!(state.file_naming.as_deref(), Some(""));
        assert!(state.toast.is_some());
        assert_eq!(state.files.open_name(), Some("song_1"));
        assert_eq!(on_disk(&dir), CHAINED);
    }

    #[test]
    fn a_read_only_song_file_can_be_renamed() {
        let text = "local x = 1\nreturn { bpm = x }\n";
        let (dir, mut state) = opened(text);
        rename_file(&mut state, "verse");
        assert_eq!(state.files.open_name(), Some("verse"));
        let moved = std::fs::read_to_string(dir.path().join("songs/verse.lua")).unwrap();
        assert_eq!(moved, text);
    }

    #[test]
    fn new_and_rename_wait_until_a_turning_knob_is_let_go() {
        let (dir, mut state) = opened(CHAINED);
        state.knob(Knob::Bpm, Action::Begin);
        let warnings = logged(|| {
            state.new_song();
            state.start_file_rename();
        });
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert_eq!(state.file_naming, None);
        assert_eq!(state.files.open_name(), Some("tune"));
        assert!(!dir.path().join("songs/song_1.lua").exists());
        state.knob(Knob::Bpm, Action::End);
        state.new_song();
        assert_eq!(state.file_naming.as_deref(), Some("song_1"));
    }

    #[test]
    fn the_name_box_shows_the_end_of_a_long_name_in_any_script() {
        assert_eq!(name_box_text("verse"), "verse_");
        assert_eq!(name_box_text("a_song_name_of_20_ch"), "ng_name_of_20_ch_");
        assert_eq!(name_box_text("夜のテーマ曲"), "夜のテーマ曲_");
    }

    #[test]
    fn with_no_song_open_there_is_nothing_to_rename() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = State::new(Some(dir.path()), false);
        state.start_file_rename();
        assert_eq!(state.file_naming, None);
        assert_eq!(
            state.toast.as_deref(),
            Some("no song open: Ctrl+Shift+N makes one")
        );
    }

    #[test]
    fn a_click_on_the_song_name_starts_renaming_the_file() {
        let (_dir, mut state) = opened(CHAINED);
        assert!(!state.click_song_name(Vector2::new(PHRASE_X, HEADER_Y)));
        assert_eq!(state.file_naming, None);
        assert!(state.click_song_name(center(song_name_field())));
        assert_eq!(state.file_naming.as_deref(), Some("tune"));
        // While a knob's value is typed, the click does nothing.
        state.file_naming = None;
        state.entry = Some(TextEntry::new(Knob::Bpm, "120"));
        assert!(state.click_song_name(center(song_name_field())));
        assert_eq!(state.file_naming, None);
    }

    #[test]
    fn a_typed_phrase_name_stops_at_8_characters() {
        let (_dir, mut state) = opened(CHAINED);
        state.naming = Some(String::new());
        for c in "abcdefghij".chars() {
            state.type_name_char(c);
        }
        assert_eq!(state.naming.as_deref(), Some("abcdefgh"));
    }

    #[test]
    fn undo_takes_back_every_kind_of_edit_on_screen() {
        let (dir, mut state) = opened(&new_song_text());
        let mut seen = vec![on_disk(&dir)];
        let mut check = |state: &State| {
            let now = on_disk(&dir);
            assert_ne!(seen.last(), Some(&now));
            seen.push(now);
            let _ = state;
        };
        enter_phrase_screen(&mut state);
        check(&state);
        state.new_phrase();
        check(&state);
        state.press(Key::Piano(62));
        check(&state);
        state.cursor = 0;
        state.press(Key::Insert);
        check(&state);
        state.press(Key::Delete);
        check(&state);
        state.set_knob(Knob::Length, 8.0);
        check(&state);
        state.set_knob(Knob::StepsPerBeat, 3.0);
        check(&state);
        state.set_knob(Knob::Bpm, 90.0);
        check(&state);
        state.cycle_phrase_instrument(1);
        check(&state);
        rename(&mut state, "hook");
        check(&state);
        let seen = seen.clone();
        for before in seen.iter().rev().skip(1) {
            state.press(Key::Undo);
            assert_eq!(&on_disk(&dir), before);
        }
    }

    #[test]
    fn a_file_that_isnt_plain_data_opens_read_only_and_logs_each_refused_edit() {
        let (dir, mut state) = opened("local x = 1\nreturn { bpm = x }\n");
        assert!(state.files.read_only().is_some());
        for key in [Key::Piano(60), Key::Undo, Key::Redo] {
            let warnings = logged(|| state.press(key));
            assert_eq!(warnings.len(), 1, "{key:?}: {warnings:?}");
            assert!(
                warnings[0].starts_with("songs: read-only: "),
                "{warnings:?}"
            );
        }
        assert_eq!(state.toast, None);
        assert_eq!(on_disk(&dir), "local x = 1\nreturn { bpm = x }\n");
    }

    #[test]
    fn the_cursor_walks_every_command_column_left_to_right() {
        let (_dir, mut state) = opened(CHAINED);
        state.part = Part::Cell(CursorPart::Note);
        let mut walked = vec![state.part];
        for _ in 0..9 {
            state.step_cursor(1, 0);
            walked.push(state.part);
        }
        use CursorPart::*;
        assert_eq!(
            walked,
            [
                Part::Cell(Note),
                Part::Cell(Volume),
                Part::Cell(CommandType(0)),
                Part::Cell(CommandValue(0)),
                Part::Cell(CommandType(1)),
                Part::Cell(CommandValue(1)),
                Part::Cell(CommandType(2)),
                Part::Cell(CommandValue(2)),
                Part::Instrument,
                Part::Instrument,
            ]
        );
    }

    #[test]
    fn edits_land_in_the_command_column_under_the_cursor() {
        let text = CHAINED.replace(
            "steps = \"C4\"",
            "steps = { { note = \"C4\", cmd = \"TBR20\" } }",
        );
        let (dir, mut state) = opened(&text);
        let texts = |state: &State| steps(state)[0].cmds().0.map(|c| c.map(|c| c.to_string()));
        // Typed: the type, then the value, in the third column.
        state.part = Part::Cell(CursorPart::CommandType(2));
        state.press(Key::Letter(b'T'));
        state.press(Key::Letter(b'B'));
        state.part = Part::Cell(CursorPart::CommandValue(2));
        state.cursor = 0;
        state.press(Key::Hex(8));
        state.press(Key::Hex(0));
        assert_eq!(
            texts(&state),
            [Some("TBR20".into()), None, Some("TBR80".into())]
        );
        // The first column's TBR loses to the third's, and shows it.
        let shadowed = step_cell::grid_commands(steps(&state)[0], None).map(|c| c.shadowed);
        assert_eq!(shadowed, [true, false, false]);
        // Cycled, in the second column.
        state.cursor = 0;
        state.part = Part::Cell(CursorPart::CommandType(1));
        state.press(Key::Nudge { fine: 0, coarse: 1 });
        assert_eq!(texts(&state)[1].as_deref(), Some("ARP00"));
        // Nudged, the value in the second column.
        state.part = Part::Cell(CursorPart::CommandValue(1));
        state.press(Key::Nudge { fine: 0, coarse: 3 });
        assert_eq!(texts(&state)[1].as_deref(), Some("ARP30"));
        // Cleared, the first column only.
        state.part = Part::Cell(CursorPart::CommandValue(0));
        state.press(Key::Delete);
        assert_eq!(
            texts(&state),
            [None, Some("ARP30".into()), Some("TBR80".into())]
        );
        assert!(
            on_disk(&dir).contains("{ note = \"C4\", cmd2 = \"ARP30\", cmd3 = \"TBR80\" }"),
            "{}",
            on_disk(&dir)
        );
        // The step panel speaks of the column under the cursor.
        state.part = Part::Cell(CursorPart::CommandType(2));
        assert_eq!(detail_lines(&state)[3], "cmd3 TBR80");
    }

    #[test]
    fn a_ply_stays_a_play_mode_however_it_is_written() {
        let text = CHAINED.replace(
            "steps = \"C4\"",
            "steps = { { note = \"C4\", cmd = \"TBR80\" } }",
        );
        let (_dir, mut state) = opened(&text);
        let cmd = |state: &State| steps(state)[0].cmds().0[0].map(|c| c.to_string());
        // Typed over TBR80, PLY keeps the value as far as its last mode.
        state.part = Part::Cell(CursorPart::CommandType(0));
        state.press(Key::Letter(b'P'));
        state.press(Key::Letter(b'L'));
        assert_eq!(cmd(&state).as_deref(), Some("PLY05"));
        state.part = Part::Cell(CursorPart::CommandValue(0));
        state.press(Key::Nudge { fine: 0, coarse: 1 });
        assert_eq!(cmd(&state).as_deref(), Some("PLY05"), "nudged, still 05");
        state.press(Key::Hex(0));
        state.press(Key::Hex(9));
        assert_eq!(cmd(&state).as_deref(), Some("PLY05"), "PLY09 is refused");
        state.press(Key::Hex(0));
        state.press(Key::Hex(2));
        assert_eq!(cmd(&state).as_deref(), Some("PLY02"));
        assert_eq!(detail_lines(&state)[4], "play forward loop");
    }

    /// Phrase `a` with commands in its second and third columns and one
    /// in its first, and phrase `b` fading a note out over ties.
    const RAMPS: &str = "return { instruments = { bass = require(\"instruments.bass\") }, \
        phrases = { a = { instrument = \"bass\", steps = { \
            { note = \"C4\", cmd2 = \"TBR10\", cmd3 = \"PSL00\" }, \"&\", \"-\", \
            { note = \"D4\", cmd = \"DEL01\" }, \
            { note = \"E4\", cmd2 = \"TBR40\", cmd3 = \"PSL08\" } } }, \
          b = { instrument = \"bass\", steps = { \"C4\", \"&\", \"&\", \"-\", \
            { note = \"&\", volume = 0.4 } } } }, \
        chains = { c = { \"a\", \"b\" } }, rows = { { \"c\" } } }";

    #[test]
    fn ctrl_i_ramps_the_command_column_under_the_cursor_as_one_undo() {
        let (dir, mut state) = opened(RAMPS);
        state.arrange(Arrange::Enter);
        state.arrange(Arrange::Enter);
        let texts = |state: &State| -> Vec<[Option<String>; 3]> {
            steps(state)
                .iter()
                .map(|s| s.cmds().0.map(|c| c.map(|c| c.to_string())))
                .collect()
        };
        let before = texts(&state);
        state.cursor = 2;
        state.part = Part::Cell(CursorPart::CommandValue(1));
        state.press(Key::Interpolate);
        // 0x10 to 0x40 over four steps, the rest included: TBR takes any
        // step. The first and third columns don't change.
        let column = |state: &State, c: usize| -> Vec<Option<String>> {
            texts(state).into_iter().map(|t| t[c].clone()).collect()
        };
        let tbr = ["TBR10", "TBR1C", "TBR28", "TBR34", "TBR40"].map(|t| Some(t.to_string()));
        assert_eq!(column(&state, 1), tbr);
        assert_eq!(
            column(&state, 0),
            before.iter().map(|t| t[0].clone()).collect::<Vec<_>>()
        );
        assert_eq!(
            column(&state, 2),
            before.iter().map(|t| t[2].clone()).collect::<Vec<_>>()
        );
        assert!(
            on_disk(&dir).contains("cmd2 = \"TBR28\""),
            "{}",
            on_disk(&dir)
        );
        // The cursor on the top anchor, the type part: PSL takes only a
        // note, so the tie and the rest are skipped.
        state.cursor = 0;
        state.part = Part::Cell(CursorPart::CommandType(2));
        state.press(Key::Interpolate);
        let psl = [Some("PSL00"), None, None, Some("PSL06"), Some("PSL08")];
        assert_eq!(column(&state, 2), psl.map(|t| t.map(String::from)));
        // One undo each.
        state.press(Key::Undo);
        assert_eq!(column(&state, 1), tbr);
        assert_eq!(
            column(&state, 2),
            before.iter().map(|t| t[2].clone()).collect::<Vec<_>>()
        );
        state.press(Key::Undo);
        assert_eq!(texts(&state), before);
    }

    #[test]
    fn ctrl_i_ramps_the_step_volume_across_ties_as_one_undo() {
        let (_dir, mut state) = opened(RAMPS);
        state.arrange(Arrange::Enter);
        state.arrange(Arrange::Enter);
        state.phrase = Some("b".into());
        state.cursor = 1;
        state.part = Part::Cell(CursorPart::Volume);
        state.press(Key::Interpolate);
        // From the bare note's 1 to the last tie's 0.4; the rest has none.
        let volumes: Vec<Option<f32>> = steps(&state).iter().map(Step::volume).collect();
        assert_eq!(volumes, [None, Some(0.85), Some(0.7), None, Some(0.4)]);
        state.press(Key::Undo);
        let volumes: Vec<Option<f32>> = steps(&state).iter().map(Step::volume).collect();
        assert_eq!(volumes, [None, None, None, None, Some(0.4)]);
    }

    #[test]
    fn ctrl_i_without_two_anchors_of_one_type_changes_nothing_and_says_why() {
        let (dir, mut state) = opened(RAMPS);
        state.arrange(Arrange::Enter);
        state.arrange(Arrange::Enter);
        let before = on_disk(&dir);
        let toast = |state: &mut State, at, part| {
            state.cursor = at;
            state.part = Part::Cell(part);
            state.press(Key::Interpolate);
            state.toast.take().unwrap()
        };
        // The last anchor has none below; the first column has one only.
        assert_eq!(
            toast(&mut state, 4, CursorPart::CommandValue(1)),
            "Ctrl+I needs a command at or above the cursor and one below, in this column"
        );
        assert_eq!(
            toast(&mut state, 1, CursorPart::CommandType(0)),
            "Ctrl+I needs a command at or above the cursor and one below, in this column"
        );
        // Neighbouring notes: nothing between.
        assert_eq!(
            toast(&mut state, 3, CursorPart::Volume),
            "Ctrl+I: no step between takes a value"
        );
        assert_eq!(
            toast(&mut state, 0, CursorPart::Note),
            "Ctrl+I: pick the volume or a command column"
        );
        assert_eq!(on_disk(&dir), before);
    }

    #[test]
    fn ctrl_i_between_two_command_types_changes_nothing_and_says_why() {
        let text = RAMPS.replace("cmd2 = \"TBR40\"", "cmd2 = \"CUT40\"");
        let (_dir, mut state) = opened(&text);
        state.arrange(Arrange::Enter);
        state.arrange(Arrange::Enter);
        state.cursor = 1;
        state.part = Part::Cell(CursorPart::CommandValue(1));
        state.press(Key::Interpolate);
        assert_eq!(
            state.toast.take().as_deref(),
            Some("Ctrl+I: TBR above, CUT below: it needs one type")
        );
    }

    #[test]
    fn a_new_kind_keeps_each_column_it_allows() {
        let text = CHAINED.replace(
            "steps = \"C4\"",
            "steps = { { note = \"C4\", cmd = \"PSL05\", cmd3 = \"KIL02\" } }",
        );
        let (_dir, mut state) = opened(&text);
        state.press(Key::Rest);
        assert_eq!(
            steps(&state)[0].cmds().0.map(|c| c.map(|c| c.to_string())),
            [None, None, Some("KIL02".into())]
        );
        assert_eq!(
            state.toast.take().as_deref(),
            Some("PSL05 dropped: a rest doesn't take PSL")
        );
    }

    #[test]
    fn a_note_keeps_the_command_its_step_had() {
        let text = CHAINED.replace(
            "steps = \"C4\"",
            "steps = { { note = \"C4\", cmd = \"PSL05\" } }",
        );
        let (_dir, mut state) = opened(&text);
        state.press(Key::Piano(64));
        assert_eq!(
            steps(&state)[0].cmd(0),
            Some(StepCommand {
                kind: CommandType::Psl,
                value: 5
            })
        );
        state.press(Key::Rest);
        assert_eq!(steps(&state)[0], Step::REST);
        assert!(state.toast.take().unwrap().contains("dropped"));
    }

    #[test]
    fn clone_is_refused_here_and_changes_nothing() {
        let (dir, mut state) = opened(&new_song_text());
        enter_phrase_screen(&mut state);
        let before = on_disk(&dir);
        let warnings = logged(|| state.press(Key::Clone));
        assert_eq!(warnings.len(), 1);
        assert_eq!(on_disk(&dir), before);
        assert_eq!(state.toast, None, "refusals are logged, not shown");
    }

    /// `opened(CHAINED)` with a second song file, `other`, holding `text`.
    fn opened_with_other(text: &str) -> (TempDir, State) {
        let (dir, _) = opened(CHAINED);
        std::fs::write(dir.path().join("songs/other.lua"), text).unwrap();
        let state = State::new(Some(dir.path()), false);
        assert_eq!(state.files.open_name(), Some("other"));
        (dir, state)
    }

    fn center(r: Rectangle) -> Vector2 {
        Vector2::new(r.x + r.width / 2.0, r.y + r.height / 2.0)
    }

    #[test]
    fn a_point_on_a_song_button_steps_its_way_and_elsewhere_not_at_all() {
        assert_eq!(song_button_at(center(song_button(0))), Some(-1));
        assert_eq!(song_button_at(center(song_button(1))), Some(1));
        let between = song_button(0).x + SONG_BUTTON_W + SONG_BUTTON_GAP / 2.0;
        for (x, y) in [
            (SONG_X, HEADER_Y + 10.0),
            (between, HEADER_Y + 10.0),
            (SONG_BUTTONS_X + 4.0, HEADER_Y + 30.0),
            (PHRASE_X, HEADER_Y + 10.0),
        ] {
            assert_eq!(song_button_at(Vector2::new(x, y)), None, "{x}, {y}");
        }
    }

    #[test]
    fn the_song_buttons_open_the_song_file_before_and_after_and_wrap() {
        let (_dir, mut state) = opened_with_other(&new_song_text());
        for (button, name) in [(1, "tune"), (1, "other"), (0, "tune"), (0, "other")] {
            assert!(state.click_song_button(center(song_button(button))));
            assert_eq!(state.files.open_name(), Some(name));
        }
        assert!(!state.click_song_button(Vector2::new(PHRASE_X, HEADER_Y)));
        assert_eq!(state.files.open_name(), Some("other"));
    }

    #[test]
    fn a_song_button_leaves_a_file_whose_song_cant_be_drawn() {
        let (_dir, mut state) = opened_with_other("return { 1, 2, 3 }\n");
        assert!(state.view().is_none());
        state.click_song_button(center(song_button(1)));
        assert_eq!(state.files.open_name(), Some("tune"));
        assert!(state.view().is_some());
    }

    #[test]
    fn the_song_buttons_do_nothing_while_typing() {
        let (_dir, mut state) = opened_with_other(CHAINED);
        let next = center(song_button(1));
        state.naming = Some("a".into());
        state.click_song_button(next);
        assert_eq!(state.files.open_name(), Some("other"));
        state.naming = None;
        state.start_file_rename();
        state.click_song_button(next);
        assert_eq!(state.files.open_name(), Some("other"));
        state.file_naming = None;
        state.entry = Some(TextEntry::new(Knob::Bpm, "120"));
        state.click_song_button(next);
        assert_eq!(state.files.open_name(), Some("other"));
        state.entry = None;
        state.arrange(Arrange::Rename);
        assert!(state.arr.renaming.is_some());
        state.click_song_button(next);
        assert_eq!(state.files.open_name(), Some("other"));
        state.arrange(Arrange::Escape);
        state.arrange(Arrange::Char('c'));
        assert!(state.arr.search.is_some());
        state.click_song_button(next);
        assert_eq!(state.files.open_name(), Some("other"));
        state.arrange(Arrange::Escape);
        state.click_song_button(next);
        assert_eq!(state.files.open_name(), Some("tune"));
    }

    /// Where `opened`'s song bounces to.
    fn bounced(dir: &TempDir) -> PathBuf {
        dir.path().join("bounces/tune/mix.wav")
    }

    /// A song of one chain and phrase, made in the tab, with a note on its
    /// first step.
    fn with_note() -> (TempDir, State) {
        let (dir, mut state) = opened(&new_song_text());
        state.arrange(Arrange::Enter);
        state.arrange(Arrange::Enter);
        state.press(Key::Piano(60));
        (dir, state)
    }

    #[test]
    fn bounce_prints_the_open_song_with_its_latest_edits_as_the_command_does() {
        let (dir, mut state) = with_note();
        state.press_bounce();
        let toast = state.toast.take().unwrap();
        assert!(
            toast.starts_with("bounced to bounces/tune/mix.wav (stereo, "),
            "{toast}"
        );
        let from_the_tab = std::fs::read(bounced(&dir)).unwrap();
        bounce_song(dir.path(), "tune", &SongOptions::default()).unwrap();
        assert!(from_the_tab == std::fs::read(bounced(&dir)).unwrap());
    }

    #[test]
    fn a_bounce_that_writes_nothing_says_why_in_the_toast() {
        let (dir, mut state) = opened(&new_song_text());
        state.press_bounce();
        assert_eq!(
            state.toast.take().unwrap(),
            "not bounced: songs/tune.lua: it makes no sound"
        );
        let (dir_2, mut state) = with_note();
        std::fs::create_dir_all(bounced(&dir_2).parent().unwrap()).unwrap();
        std::fs::write(bounced(&dir_2), "mine").unwrap();
        state.press_bounce();
        assert_eq!(
            state.toast.take().unwrap(),
            "skipped bounces/tune/mix.wav: it wasn't written by a bounce"
        );
        assert_eq!(std::fs::read(bounced(&dir_2)).unwrap(), b"mine");
        assert!(!bounced(&dir).exists());
    }

    #[test]
    fn a_song_whose_edits_arent_saved_isnt_bounced_without_them() {
        let (dir, mut state) = with_note();
        // A folder in the file's place: the next edit can't be saved.
        let file = dir.path().join("songs/tune.lua");
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        state.press(Key::Piano(62));
        state.toast = None;
        state.press_bounce();
        assert_eq!(
            state.toast.take().unwrap(),
            "not bounced: songs/tune.lua couldn't be saved with its latest edits"
        );
    }

    fn song_file(dir: &TempDir, name: &str) -> bool {
        dir.path().join(format!("songs/{name}.lua")).exists()
    }

    #[test]
    fn deleting_the_song_file_takes_a_second_press_and_opens_the_next() {
        let (dir, mut state) = opened_with_other(CHAINED);
        state.press_delete();
        assert!(song_file(&dir, "other"), "the first press only asks");
        assert_eq!(
            state.toast.take().as_deref(),
            Some("press Del again to delete songs/other.lua")
        );
        state.press_delete();
        assert!(!song_file(&dir, "other"));
        assert_eq!(
            state.toast.take().as_deref(),
            Some(
                "deleted songs/other.lua\n\
                 fix require(\"songs.other\") in game code by hand"
            )
        );
        assert_eq!(state.files.open_name(), Some("tune"));
        assert!(state.view().is_some());
    }

    #[test]
    fn an_unconfirmed_song_file_delete_lapses() {
        let (dir, mut state) = opened_with_other(CHAINED);
        state.press_delete();
        state.sync(ConfirmDelete::SECS + 0.1);
        state.press_delete();
        assert!(song_file(&dir, "other"), "asked again");
        assert!(state.toast.take().is_some_and(|t| t.contains("again")));
        state.press_delete();
        assert!(!song_file(&dir, "other"));
    }

    #[test]
    fn opening_another_song_file_forgets_a_delete_press() {
        let (dir, mut state) = opened_with_other(CHAINED);
        state.press_delete();
        state.step_song(1);
        assert_eq!(state.files.open_name(), Some("tune"));
        state.press_delete();
        assert!(song_file(&dir, "tune"), "asked again, for tune");
    }

    #[test]
    fn deleting_the_last_song_file_leaves_none_open() {
        let (dir, mut state) = opened(CHAINED);
        enter_phrase_screen(&mut state);
        state.press_delete();
        state.press_delete();
        assert!(!song_file(&dir, "tune"));
        assert!(state.files.names().is_empty(), "the tab says no song files");
        assert_eq!(state.files.open_name(), None);
        assert_eq!(state.phrase, None);
        state.press_delete();
        assert_eq!(
            state.toast.as_deref(),
            Some("no song open: Ctrl+Shift+N makes one")
        );
    }

    #[test]
    fn a_click_on_del_presses_delete_unless_a_box_is_open() {
        let (dir, mut state) = opened(CHAINED);
        let del = center(song_delete_button());
        assert_eq!(song_button_at(del), None);
        assert!(!song_name_field().check_collision_point_rec(del));
        state.entry = Some(TextEntry::new(Knob::Bpm, "120"));
        assert!(state.click_song_delete(del));
        assert!(!state.delete.is_armed());
        state.entry = None;
        assert!(state.click_song_delete(del));
        assert!(state.click_song_delete(del));
        assert!(!song_file(&dir, "tune"));
        assert!(!state.click_song_delete(Vector2::new(PHRASE_X, HEADER_Y)));
    }

    #[test]
    fn the_song_buttons_do_nothing_with_one_song_file() {
        let (_dir, mut state) = opened(CHAINED);
        assert!(!state.has_other_songs());
        enter_phrase_screen(&mut state);
        assert!(state.click_song_button(center(song_button(1))));
        assert_eq!(state.screen, Screen::Phrase, "the file wasn't reopened");
    }

    #[test]
    fn page_keys_step_through_the_phrases() {
        let (_dir, mut state) = opened(CHAINED);
        state.step_phrase(1);
        assert_eq!(state.phrase.as_deref(), Some("b"));
        state.cursor = 1;
        state.step_phrase(1);
        assert_eq!(state.phrase.as_deref(), Some("a"));
        assert_eq!(state.cursor, 0);
    }

    #[test]
    fn every_hint_line_and_column_fits_the_panel() {
        let font = crate::font::bundled_for_measuring();
        let width = |s: &str| font.measure_text(s, SMALL, 0.0).x;
        assert!(width(HINT) <= PANEL_W - 20.0, "{}", width(HINT));
        const { assert!(INSTRUMENT_X + INSTRUMENT_W <= PANEL_X + PANEL_W - 10.0) };
        assert!(
            instrument_field().x + instrument_field().width <= PANEL_X + PANEL_W,
            "the header fits"
        );
        const { assert!(ROWS_VISIBLE >= 14, "about 16 steps on screen") };
    }

    #[test]
    fn each_header_label_ends_before_the_next_field() {
        let font = crate::font::bundled_for_measuring();
        let width = |s: &str| font.measure_text(s, SMALL, 0.0).x;
        assert!(SONG_X + width(&"m".repeat(SONG_CHARS)) < PHRASE_X);
        assert!(SONG_X + width("SONG") < song_button(0).x);
        assert!(song_button(0).x + SONG_BUTTON_W < song_button(1).x);
        assert!(song_button(1).x + SONG_BUTTON_W < song_delete_button().x);
        let delete = song_delete_button();
        assert!(delete.x + CHAR_W + width("Del") < delete.x + delete.width);
        assert!(delete.x + delete.width < PHRASE_X);
        const { assert!(SONG_BUTTON_H < 24.0, "the name is drawn 24 below the label") };
        assert!(PHRASE_X + width("12345678") <= knob_center(0).x - KNOB_RADIUS);
        for (i, knob) in Knob::ALL.into_iter().enumerate() {
            let end = knob_center(i).x + KNOB_LABEL_DX + width(knob.label());
            let next = knob_center(i + 1).x - KNOB_RADIUS;
            assert!(
                end <= next,
                "{knob:?} ends at {end}, the next starts at {next}"
            );
        }
        assert_eq!(
            knob_center(Knob::ALL.len()).x - KNOB_RADIUS,
            INSTRUMENT_FIELD_X - KNOB_RADIUS
        );
        let instrument = instrument_field().x + width(&"m".repeat(15));
        assert!(
            instrument < space_field().x,
            "the instrument ends before SPACE"
        );
        let space = space_field().x + width(&"m".repeat(SPACE_CHARS));
        assert!(space <= PANEL_X + PANEL_W - 10.0, "SPACE ends at {space}");
    }

    /// Renders `song` from its start on a mixer of its own.
    fn render(song: crate::song::Song, frames: usize) -> Vec<f32> {
        use crate::audio_engine::{AudioEngine, Event};
        let e = AudioEngine::new_for_test();
        let song = Box::into_raw(Box::new(song));
        let player = Box::new(crate::song_player::SongPlayer::new(1, unsafe { &*song }));
        e.post(Event::SongStart {
            slot: 0,
            player: Box::into_raw(player),
            song,
        });
        e.render_for_test(frames)
    }

    #[test]
    fn leaving_the_tab_releases_the_piano_voices_it_holds() {
        use crate::audio_engine::{Event, engine};
        let _guard = crate::audio_engine::lock_engine_for_test();
        let stop = || {
            engine().post(Event::StopOwner {
                owner: audition::AUDITION_OWNER,
            })
        };
        let sounding = || {
            for _ in 0..200 {
                let _ = engine().active_owners();
            }
            engine().active_owners().contains(&audition::AUDITION_OWNER)
        };
        stop();
        let (dir, _) = opened(&new_song_text());
        for name in ["bass", "lead"] {
            std::fs::write(
                dir.path().join(format!("instruments/{name}.lua")),
                "return { shape = synth.ADSR, sustain = 0.8, release = 1 }",
            )
            .unwrap();
        }
        let mut state = State::new(Some(dir.path()), true);
        enter_phrase_screen(&mut state);
        state.press(Key::Piano(48));
        state.cursor = 0;
        assert_eq!(state.audition(KeyboardKey::KEY_Z, 48), None);
        assert!(
            !state.piano_voices.is_empty(),
            "the piano key holds a voice"
        );
        assert!(sounding());

        leave(&mut state);
        assert!(state.piano_voices.is_empty(), "nothing held on return");
        let silent = !sounding();
        stop();
        assert!(silent, "the held voice was released");
    }

    #[test]
    fn the_audition_plays_the_phrase_as_song_play_would() {
        use crate::game::{EngineLink, Game};
        let _guard = crate::audio_engine::lock_engine_for_test();
        let (dir, _) = opened(&new_song_text());
        std::fs::write(dir.path().join("main.lua"), "").unwrap();
        let band = Path::new("examples/band/instruments");
        for name in ["bass", "lead"] {
            let text = std::fs::read_to_string(band.join(format!("{name}.lua"))).unwrap();
            std::fs::write(dir.path().join(format!("instruments/{name}.lua")), text).unwrap();
        }
        let mut state = State::new(Some(dir.path()), true);
        enter_phrase_screen(&mut state);
        for midi in [45, 48, 52] {
            state.press(Key::Piano(midi));
        }
        state.cursor = 2;
        state.part = Part::Instrument;
        state.press(Key::Nudge { fine: 0, coarse: 2 });
        state.set_knob(Knob::Bpm, 140.0);
        assert_eq!(state.play(), None);
        let handle = state.playing.unwrap();
        let ours = crate::song_registry::compiled(handle).unwrap();
        crate::song_registry::stop_all();

        // The same phrase, alone in a song the game compiles.
        let vfs: std::rc::Rc<dyn crate::vfs::VirtualFs> = std::rc::Rc::new(
            crate::vfs::FsBacked::from_project_dir(dir.path().to_path_buf()),
        );
        let mut game = Game::build(&vfs, false, crate::config::declared_lua_vm(&vfs), |_| {
            Ok(EngineLink::headless(crate::game_id::GameId::resolve(
                Some("com.nekomata.test"),
                None,
                None,
            )))
        })
        .unwrap();
        let id: u64 = game
            .frame()
            .lua
            .load(
                "local s = require('songs.tune')
                 return song.compile({ bpm = s.bpm, instruments = s.instruments,
                   phrases = { ['01'] = s.phrases['01'] }, chains = { ['01'] = { '01' } },
                   rows = { { '01', loop_back = true } } })",
            )
            .eval()
            .unwrap();
        let theirs = crate::song_registry::compiled(SongHandle::new(id)).unwrap();
        crate::song_registry::stop_all();
        let frames = 2 * crate::synth::SAMPLE_RATE as usize;
        let (a, b) = (render(ours, frames), render(theirs, frames));
        assert!(a.iter().any(|s| s.abs() > 0.01), "the phrase sounds");
        assert!(a == b, "sample for sample");
    }
}
