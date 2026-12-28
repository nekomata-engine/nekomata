//! The Songs tab's arrangement screen (ADR 0028, layout A of #318): the
//! **song grid** (rows by 8 tracks, each **song cell** naming a chain or
//! empty) with the **chain pane** beside it (the chain under the cursor,
//! one line per **chain entry**), the song's `bpm`, Bounce and CLEAR
//! UNUSED above, and the **song overview** along the bottom: the song in time
//! order, its rows lined up across a lane per track, laid out by
//! [`TimeLayout`]. The grid's row-number column shows each row's **row
//! markers** (ADR 0036): `[` loop start, `]` loop back and `■` stop,
//! each in its own slot a click toggles. The keys are in the tab's module docs ([`super`]).
//!
//! What a key does is [`State::arrange`], plain Rust, so every key is
//! tested without a window; only [`handle_input`] and [`draw`] touch
//! raylib. A refused edit changes nothing, shows nothing, and writes one
//! line to the log; Bounce, which edits nothing, always toasts.

use super::super::encoder::{self, Entry};
use super::super::song_doc::{self, Cells, ChainEntry, Command, Song};
use super::super::song_time::{TimeLayout, scrolled};
use super::super::step_doc::Step;
use super::super::theme;
use super::super::{HINT_Y, PANEL_W, PANEL_X, PANEL_Y};
use super::{
    CHAR_W, Choice, FILE_NAME_HINT, HEADER_Y, KNOB_LABEL_DX, KNOB_RADIUS, KNOB_Y, Key, Knob,
    PHRASE_X, Plays, ROW_H, SPACE_X, Screen, State, clip, draw_song_field, text,
};
use crate::song::Marker;
use crate::song::{MAX_CHAIN_ENTRIES, MAX_NAME_LEN, MAX_TRACKS, RowMarkers, is_valid_name};
use crate::song_player::TrackPosition;
use sola_raylib::prelude::*;
use std::ops::Range;

/// What a name search or rename names: a chain (on a song cell) or a
/// phrase (on a chain entry).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NameKind {
    Chain,
    Phrase,
}

/// The chain pane's column the cursor is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Column {
    #[default]
    Phrase,
    Transpose,
}

/// A type-to-search on a song cell or a chain entry's phrase: the letters
/// typed, and the match picked in the list.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Search {
    pub kind: NameKind,
    pub typed: String,
    /// The picked match, from 0.
    pub at: usize,
    /// The first match the list shows.
    pub top: usize,
}

/// How many matches the search list shows; it scrolls for the rest.
const SEARCH_ROWS: usize = 4;

/// A rename being typed (`Ctrl+R`).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Renaming {
    pub kind: NameKind,
    pub old: String,
    pub typed: String,
}

/// The chain entry the phrase screen was opened from.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Opened {
    pub chain: String,
    pub entry: usize,
    pub row: usize,
    pub track: usize,
}

/// The arrangement screen's editor state: cursors, selections,
/// clipboards, and what's being typed. Never saved.
#[derive(Debug, Default)]
pub(super) struct Arrangement {
    /// The song grid's cursor.
    pub row: usize,
    pub track: usize,
    /// The other corner of the song grid's selection (`Shift+arrows`).
    pub anchor: Option<(usize, usize)>,
    /// The first row the grid shows.
    pub first_row: usize,
    /// The chain pane's cursor: a chain entry, or the empty line after the
    /// last.
    pub line: usize,
    pub column: Column,
    /// The other end of the chain pane's selection (`Shift+Up/Down`).
    pub line_anchor: Option<usize>,
    pub search: Option<Search>,
    pub renaming: Option<Renaming>,
    /// One clipboard per kind: song cells, and chain entries.
    pub cells_clip: Option<Vec<Vec<Option<String>>>>,
    pub entries_clip: Option<Vec<ChainEntry>>,
    pub opened: Option<Opened>,
    /// The phrase screen tracks the playing chain entry while the song
    /// plays.
    pub follow: bool,
    /// The row the song last played from.
    pub played_from: usize,
    /// The song overview's playhead, in beats, while the song plays.
    pub playhead: Option<f64>,
    /// The first beat the song overview shows.
    pub first_beat: f64,
}

/// An arrangement screen key, as [`State::arrange`] takes it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Arrange {
    Enter,
    Escape,
    /// Arrows: `rows` down and `across` right; with `Shift` they select.
    Arrow {
        rows: isize,
        across: isize,
        shift: bool,
    },
    /// `Ctrl+arrows`: `fine` is Left/Right (Right +1), `coarse` Up/Down
    /// (Up +1).
    Pick {
        fine: i32,
        coarse: i32,
    },
    /// `Alt+Up` / `Alt+Down`.
    Move {
        up: bool,
    },
    Delete,
    /// `Ctrl+Delete`: on the song grid, deletes the selection's rows.
    DeleteRows,
    Insert,
    /// `Ctrl+L`, `Ctrl+B`, `Ctrl+E`: on the song grid, toggle a row marker
    /// on the cursor's row.
    Marker(Marker),
    Copy,
    Cut,
    Paste,
    /// `Ctrl+D`, and `Ctrl+Shift+D` (deep).
    Clone {
        deep: bool,
    },
    /// `Ctrl+R`.
    Rename,
    /// A typed character.
    Char(char),
    Backspace,
    /// `Space` (from the top), `Shift+Space` (from the cursor's row).
    Play {
        from_cursor: bool,
    },
}

/// What a CLEAR UNUSED click removed, the kinds it removed none of left
/// out: `removed 2 chains, 1 phrase`.
fn removed_toast(unused: &song_doc::Unused) -> String {
    let parts = counted(unused, |n, kind| {
        format!("{n} {kind}{}", if n == 1 { "" } else { "s" })
    });
    format!("removed {}", parts.join(", "))
}

/// Writes refusal `reason` to the log: one line, nothing on screen.
pub(super) fn refuse(reason: &str) {
    crate::msg::warn!("songs: {reason}");
}

/// The rectangle of song cells between corners `a` and `b`.
fn cells_between(a: (usize, usize), b: (usize, usize)) -> Cells {
    Cells {
        rows: a.0.min(b.0)..a.0.max(b.0) + 1,
        tracks: a.1.min(b.1)..a.1.max(b.1) + 1,
    }
}

impl State {
    /// The song drawn: the open document's, or a read-only file's as it
    /// reads.
    pub(super) fn view(&self) -> Option<&Song> {
        self.song().or(self.read_only_song.as_ref())
    }

    /// The chain under the song grid's cursor.
    pub(super) fn cursor_chain(&self) -> Option<&song_doc::Chain> {
        let song = self.view()?;
        song.chain(song.song_cell(self.arr.row, self.arr.track)?)
    }

    fn cursor_chain_name(&self) -> Option<String> {
        self.cursor_chain().map(|c| c.name.clone())
    }

    /// The song cells selected, or the one under the cursor.
    pub(super) fn selected_cells(&self) -> Cells {
        let here = (self.arr.row, self.arr.track);
        cells_between(self.arr.anchor.unwrap_or(here), here)
    }

    /// The chain entries selected, or the one under the cursor (none on
    /// the empty line).
    pub(super) fn selected_entries(&self) -> Range<usize> {
        let len = self.cursor_chain().map_or(0, |c| c.entries.len());
        let a = self.arr.line_anchor.unwrap_or(self.arr.line);
        let (from, to) = (a.min(self.arr.line), a.max(self.arr.line) + 1);
        from.min(len)..to.min(len)
    }

    /// The last line the chain pane's cursor reaches: the empty line,
    /// unless the chain is full.
    fn last_line(&self) -> usize {
        let len = self.cursor_chain().map_or(0, |c| c.entries.len());
        len.min(MAX_CHAIN_ENTRIES - 1)
    }

    /// Runs an arrangement edit and saves; a refusal is logged. Returns
    /// whether it went through.
    fn edit(&mut self, command: Command) -> bool {
        if !self.files.is_open() {
            refuse(&self.no_song());
            return false;
        }
        let done = self.went_through(command);
        self.clamp_arrangement();
        done
    }

    /// Keeps the arrangement's cursors on what the song has: the chain
    /// pane on a chain, its line on one of its lines.
    pub(super) fn clamp_arrangement(&mut self) {
        self.arr.track = self.arr.track.min(MAX_TRACKS - 1);
        if self.screen == Screen::Chain && self.cursor_chain().is_none() {
            self.screen = Screen::Grid;
        }
        let last = self.last_line();
        self.arr.line = self.arr.line.min(last);
        let len = self.cursor_chain().map_or(0, |c| c.entries.len());
        if self.arr.line_anchor.is_some_and(|a| a >= len) {
            self.arr.line_anchor = None;
        }
        let shown = rows_shown();
        if self.arr.row < self.arr.first_row {
            self.arr.first_row = self.arr.row;
        } else if self.arr.row >= self.arr.first_row + shown {
            self.arr.first_row = self.arr.row + 1 - shown;
        }
    }

    /// The instrument a new phrase starts on: the one the chain's last
    /// phrase starts on, else the song's first, else the project's first
    /// instrument file.
    pub(super) fn new_phrase_instrument(&self, chain: Option<&str>) -> Option<String> {
        let song = self.song()?;
        let continued = chain
            .and_then(|c| song.chain(c)?.entries.last())
            .and_then(|e| song.phrase(&e.phrase)?.instrument_at(0))
            .map(|(name, _)| name.to_string());
        continued
            .or_else(|| song.instruments.first().map(|l| l.name.clone()))
            .or_else(|| {
                self.choices().into_iter().find_map(|c| match c {
                    Choice::File(file) => Some(file),
                    _ => None,
                })
            })
    }

    /// The names a search or pick steps through, sorted.
    fn names(&self, kind: NameKind) -> Vec<String> {
        let Some(song) = self.view() else {
            return Vec::new();
        };
        let mut names: Vec<String> = match kind {
            NameKind::Chain => song.chains.iter().map(|c| c.name.clone()).collect(),
            NameKind::Phrase => song.phrases.iter().map(|p| p.name.clone()).collect(),
        };
        names.sort();
        names
    }

    /// The names the open search matches, sorted.
    pub(super) fn matches(&self) -> Vec<String> {
        let Some(search) = &self.arr.search else {
            return Vec::new();
        };
        self.names(search.kind)
            .into_iter()
            .filter(|n| n.starts_with(&search.typed))
            .collect()
    }

    /// Applies an arrangement screen key.
    pub(super) fn arrange(&mut self, key: Arrange) {
        if self.arr.renaming.is_some() {
            return self.rename_key(key);
        }
        if self.arr.search.is_some() {
            return self.search_key(key);
        }
        if let Arrange::Play { from_cursor } = key {
            return self.play_key(from_cursor);
        }
        match self.screen {
            Screen::Grid => self.grid_key(key),
            Screen::Chain => self.chain_key(key),
            Screen::Phrase => {}
        }
    }

    fn grid_key(&mut self, key: Arrange) {
        let (row, track) = (self.arr.row, self.arr.track);
        match key {
            Arrange::Enter => {
                self.arr.anchor = None;
                if self.cursor_chain().is_some() {
                    self.screen = Screen::Chain;
                    self.arr.line = 0;
                    self.arr.column = Column::Phrase;
                    self.arr.line_anchor = None;
                } else {
                    let instrument = self.new_phrase_instrument(None);
                    self.edit(Command::NewChainAt {
                        row,
                        track,
                        instrument,
                    });
                }
            }
            Arrange::Escape => self.arr.anchor = None,
            Arrange::Arrow {
                rows,
                across,
                shift,
            } => {
                if shift {
                    self.arr.anchor.get_or_insert((row, track));
                } else {
                    self.arr.anchor = None;
                }
                self.arr.row = row.saturating_add_signed(rows);
                self.arr.track = track.saturating_add_signed(across).min(MAX_TRACKS - 1);
                self.clamp_arrangement();
            }
            Arrange::Pick { fine, coarse } => {
                self.arr.anchor = None;
                let names = self.names(NameKind::Chain);
                let now = self.cursor_chain_name();
                if let Some(chain) = picked(&names, now.as_deref(), fine + 5 * coarse) {
                    self.edit(Command::SetCell {
                        row,
                        track,
                        chain: Some(chain),
                    });
                }
            }
            Arrange::Move { up } => {
                let cells = self.selected_cells();
                if self.edit(Command::MoveCells { cells, up }) {
                    let step = |r: usize| if up { r - 1 } else { r + 1 };
                    self.arr.row = step(row);
                    self.arr.anchor = self.arr.anchor.map(|(r, t)| (step(r), t));
                    self.clamp_arrangement();
                }
            }
            Arrange::Delete => {
                let cells = self.selected_cells();
                self.edit(Command::ClearCells(cells));
            }
            Arrange::Insert => {
                self.arr.anchor = None;
                self.edit(Command::InsertRow { at: row });
            }
            Arrange::DeleteRows => {
                let rows = self.selected_cells().rows;
                let first = rows.start;
                if self.edit(Command::DeleteRows(rows)) {
                    self.arr.anchor = None;
                    self.arr.row = first;
                    self.clamp_arrangement();
                }
            }
            Arrange::Marker(marker) => {
                self.edit(Command::ToggleMarker { row, marker });
            }
            Arrange::Copy | Arrange::Cut => {
                let cells = self.selected_cells();
                let Some(song) = self.view() else { return };
                let copied = cells
                    .rows
                    .clone()
                    .map(|r| {
                        cells
                            .tracks
                            .clone()
                            .map(|t| song.song_cell(r, t).map(str::to_string))
                            .collect()
                    })
                    .collect();
                self.arr.cells_clip = Some(copied);
                if key == Arrange::Cut {
                    self.edit(Command::ClearCells(cells));
                }
            }
            Arrange::Paste => {
                let Some(clip) = self.arr.cells_clip.clone() else {
                    return refuse("paste: no song cells copied");
                };
                let at = self.selected_cells();
                let (row, track) = (at.rows.start, at.tracks.start);
                let dropped: usize = clip
                    .iter()
                    .map(|line| line.len().saturating_sub(MAX_TRACKS - track))
                    .sum();
                if self.edit(Command::PasteCells {
                    row,
                    track,
                    cells: clip,
                }) && dropped > 0
                {
                    refuse(&format!(
                        "paste: {dropped} song cell{} past track 8 dropped",
                        if dropped == 1 { "" } else { "s" }
                    ));
                }
            }
            Arrange::Clone { deep } => {
                let cells = self.selected_cells();
                self.edit(Command::CloneCells { cells, deep });
            }
            Arrange::Rename => match self.cursor_chain_name() {
                Some(old) => {
                    self.arr.renaming = Some(Renaming {
                        kind: NameKind::Chain,
                        typed: old.clone(),
                        old,
                    })
                }
                None => refuse("rename: no chain in this song cell"),
            },
            Arrange::Char(c) => {
                self.arr.anchor = None;
                self.start_search(NameKind::Chain, c);
            }
            Arrange::Backspace | Arrange::Play { .. } => {}
        }
    }

    /// A click on row marker `marker`'s slot on the grid's `shown`th row
    /// on screen: toggles it on that row.
    pub(super) fn click_marker(&mut self, shown: usize, marker: Marker) {
        self.screen = Screen::Grid;
        self.edit(Command::ToggleMarker {
            row: self.arr.first_row + shown,
            marker,
        });
    }

    fn chain_key(&mut self, key: Arrange) {
        let Some(chain) = self.cursor_chain_name() else {
            self.screen = Screen::Grid;
            return;
        };
        let len = self.cursor_chain().map_or(0, |c| c.entries.len());
        let line = self.arr.line;
        let entry = self
            .cursor_chain()
            .and_then(|c| c.entries.get(line).cloned());
        match key {
            Arrange::Enter => {
                self.arr.line_anchor = None;
                match entry {
                    Some(entry) => self.open_phrase(&chain, line, &entry.phrase),
                    None => {
                        let instrument = self.new_phrase_instrument(Some(&chain));
                        self.edit(Command::NewEntry {
                            chain,
                            at: len,
                            instrument,
                        });
                    }
                }
            }
            Arrange::Escape => {
                if self.arr.line_anchor.take().is_none() {
                    self.screen = Screen::Grid;
                }
            }
            Arrange::Arrow {
                rows,
                across,
                shift,
            } => {
                if across != 0 {
                    self.arr.column = if across > 0 {
                        Column::Transpose
                    } else {
                        Column::Phrase
                    };
                }
                if rows != 0 {
                    if shift && line < len {
                        self.arr.line_anchor.get_or_insert(line);
                    } else if !shift {
                        self.arr.line_anchor = None;
                    }
                    let mut to = line.saturating_add_signed(rows).min(self.last_line());
                    if self.arr.line_anchor.is_some() {
                        to = to.min(len.saturating_sub(1));
                    }
                    self.arr.line = to;
                }
            }
            Arrange::Pick { fine, coarse } => {
                let Some(mut entry) = entry else { return };
                match self.arr.column {
                    Column::Phrase => {
                        let names = self.names(NameKind::Phrase);
                        match picked(&names, Some(&entry.phrase), fine + 5 * coarse) {
                            Some(phrase) => entry.phrase = phrase,
                            None => return,
                        }
                    }
                    Column::Transpose => entry.transpose += fine + 12 * coarse,
                }
                self.edit(Command::SetEntry {
                    chain,
                    at: line,
                    entry,
                });
            }
            Arrange::Move { up } => {
                let entries = self.selected_entries();
                if entries.is_empty() {
                    return;
                }
                if self.edit(Command::MoveEntries { chain, entries, up }) {
                    let by = if up { -1 } else { 1 };
                    self.arr.line = line.saturating_add_signed(by);
                    self.arr.line_anchor =
                        self.arr.line_anchor.map(|a| a.saturating_add_signed(by));
                }
            }
            Arrange::Insert => {
                if entry.is_none() {
                    return refuse("insert: no chain entry here to copy");
                }
                self.edit(Command::InsertEntry { chain, at: line });
            }
            Arrange::Delete | Arrange::Cut => {
                let entries = self.selected_entries();
                if entries.is_empty() {
                    return;
                }
                if key == Arrange::Cut {
                    if entries.len() == len {
                        return refuse(&format!(
                            "cut: chain {chain} keeps at least one chain entry"
                        ));
                    }
                    self.copy_entries(entries.clone());
                }
                if self.edit(Command::RemoveEntries {
                    chain,
                    entries: entries.clone(),
                }) {
                    self.arr.line = entries.start;
                    self.arr.line_anchor = None;
                    self.clamp_arrangement();
                }
            }
            Arrange::Copy => {
                let entries = self.selected_entries();
                if !entries.is_empty() {
                    self.copy_entries(entries);
                }
            }
            Arrange::Paste => {
                let Some(clip) = self.arr.entries_clip.clone() else {
                    return refuse("paste: no chain entries copied");
                };
                let at = match self.arr.line_anchor {
                    Some(a) => a.min(line),
                    None => line,
                };
                let dropped = (at + clip.len()).saturating_sub(MAX_CHAIN_ENTRIES);
                if self.edit(Command::PasteEntries {
                    chain,
                    at,
                    entries: clip,
                }) && dropped > 0
                {
                    refuse(&format!(
                        "paste: {dropped} chain entr{} past line 16 dropped",
                        if dropped == 1 { "y" } else { "ies" }
                    ));
                }
            }
            Arrange::Clone { .. } => {
                let entries = self.selected_entries();
                if entries.is_empty() {
                    return refuse("clone: no chain entry here");
                }
                self.edit(Command::CloneEntries { chain, entries });
            }
            Arrange::Rename => match entry {
                Some(entry) => {
                    self.arr.renaming = Some(Renaming {
                        kind: NameKind::Phrase,
                        typed: entry.phrase.clone(),
                        old: entry.phrase,
                    })
                }
                None => refuse("rename: no phrase on the empty line"),
            },
            Arrange::Char(c) => {
                if self.arr.column == Column::Phrase {
                    self.arr.line_anchor = None;
                    self.start_search(NameKind::Phrase, c);
                }
            }
            Arrange::DeleteRows
            | Arrange::Marker(_)
            | Arrange::Backspace
            | Arrange::Play { .. } => {}
        }
    }

    /// A click at `point`: bounces the open song when it's on the header's
    /// Bounce, and says whether it was. The click does nothing while a
    /// name, a search or a knob's value is being typed.
    pub(super) fn click_bounce(&mut self, point: Vector2) -> bool {
        let on_bounce = bounce_button().check_collision_point_rec(point);
        if on_bounce && !self.has_open_box() {
            self.press_bounce();
        }
        on_bounce
    }

    fn copy_entries(&mut self, entries: Range<usize>) {
        if let Some(chain) = self.cursor_chain() {
            self.arr.entries_clip = Some(chain.entries[entries].to_vec());
        }
    }

    /// Puts the phrase of chain entry `entry` of `chain` on the phrase
    /// screen.
    fn open_phrase(&mut self, chain: &str, entry: usize, phrase: &str) {
        self.arr.opened = Some(Opened {
            chain: chain.to_string(),
            entry,
            row: self.arr.row,
            track: self.arr.track,
        });
        self.screen = Screen::Phrase;
        self.show_phrase(phrase);
    }

    /// `Esc` on the phrase screen: back to the chain pane, on the chain
    /// entry it came from.
    pub(super) fn leave_phrase_screen(&mut self) {
        self.screen = Screen::Grid;
        if let Some(opened) = &self.arr.opened {
            self.arr.row = opened.row;
            self.arr.track = opened.track;
            self.arr.line = opened.entry;
            self.screen = Screen::Chain;
        }
        self.arr.line_anchor = None;
        self.clamp_arrangement();
    }

    /// `PageUp` / `PageDown` on the phrase screen opened from a chain: the
    /// chain's entry `by` places on, wrapping. False when no chain is open.
    pub(super) fn step_entry(&mut self, by: i32) -> bool {
        let Some(opened) = self.arr.opened.clone() else {
            return false;
        };
        let Some(chain) = self.view().and_then(|s| s.chain(&opened.chain)) else {
            return false;
        };
        let n = chain.entries.len() as i32;
        let at = (opened.entry as i32 + by).rem_euclid(n) as usize;
        let phrase = chain.entries[at].phrase.clone();
        self.open_entry(at, &phrase);
        true
    }

    /// The chain the phrase screen was opened from, while the song has it.
    pub(super) fn opened_chain(&self) -> Option<&song_doc::Chain> {
        self.view()?.chain(&self.arr.opened.as_ref()?.chain)
    }

    /// The phrases of the chain the phrase screen was opened from, by
    /// chain entry.
    pub(super) fn opened_entries(&self) -> Option<Vec<String>> {
        let chain = self.opened_chain()?;
        Some(chain.entries.iter().map(|e| e.phrase.clone()).collect())
    }

    /// Puts chain entry `at` of the open chain on the phrase screen.
    pub(super) fn open_entry(&mut self, at: usize, phrase: &str) {
        if let Some(opened) = &mut self.arr.opened {
            opened.entry = at;
        }
        self.show_phrase(phrase);
    }

    /// The open song's **unused** chains and phrases; none for a song
    /// that opened read-only.
    pub(super) fn unused(&self) -> song_doc::Unused {
        self.song().map(song_doc::unused).unwrap_or_default()
    }

    /// The CLEAR UNUSED field: removes the song's unused chains and
    /// phrases as one edit, toasts the counts and logs the names. With
    /// nothing unused it does nothing. A phrase screen left without its
    /// phrase or the chain it was opened from shows the song's first
    /// phrase, and a removed phrase playing alone stops.
    pub(super) fn clear_unused(&mut self) {
        let unused = self.unused();
        // What's on screen before the edit, which keeps a phrase on screen.
        let phrase = self.phrase.clone();
        let opened = self.arr.opened.as_ref().map(|o| o.chain.clone());
        if unused.is_empty() || !self.went_through(Command::ClearUnused) {
            return;
        }
        let gone = |name: &Option<String>, names: &[String]| {
            name.as_ref().is_some_and(|n| names.contains(n))
        };
        let phrase_gone = gone(&phrase, &unused.phrases);
        if phrase_gone || gone(&opened, &unused.chains) {
            if phrase_gone && self.plays == Some(Plays::Phrase) {
                self.stop();
            }
            self.arr.opened = None;
            self.phrase = None;
            self.typing = None;
            self.first_step = 0;
            self.clamp_cursor();
        }
        crate::msg::info!(
            "songs: removed unused chains [{}] and phrases [{}]",
            unused.chains.join(", "),
            unused.phrases.join(", ")
        );
        // A toast from the save (a failed write) says more than the counts.
        if self.toast.is_none() {
            self.toast = Some(removed_toast(&unused));
        }
    }

    // -------------------------------------------------------- searching

    /// Opens a search of `kind` names with `c`, if a name starts with it.
    fn start_search(&mut self, kind: NameKind, c: char) {
        self.arr.search = Some(Search {
            kind,
            typed: String::new(),
            at: 0,
            top: 0,
        });
        if !self.search_type(c) {
            self.arr.search = None;
        }
    }

    /// Adds `c` to the search if a name starts with what's typed then;
    /// a letter that matches no name is ignored.
    fn search_type(&mut self, c: char) -> bool {
        let c = c.to_ascii_lowercase();
        let Some(search) = &self.arr.search else {
            return false;
        };
        let typed = format!("{}{c}", search.typed);
        let names = self.names(search.kind);
        if !is_name_char(c) || !names.iter().any(|n| n.starts_with(&typed)) {
            return false;
        }
        if let Some(search) = &mut self.arr.search {
            search.typed = typed;
            search.at = 0;
            search.top = 0;
        }
        true
    }

    fn search_key(&mut self, key: Arrange) {
        match key {
            Arrange::Char(c) => {
                self.search_type(c);
            }
            Arrange::Backspace => {
                if let Some(search) = &mut self.arr.search {
                    search.typed.pop();
                    search.at = 0;
                    search.top = 0;
                    if search.typed.is_empty() {
                        self.arr.search = None;
                    }
                }
            }
            Arrange::Escape => self.arr.search = None,
            Arrange::Arrow { rows, .. } if rows != 0 => {
                let n = self.matches().len();
                if let Some(search) = &mut self.arr.search {
                    search.at = search
                        .at
                        .saturating_add_signed(rows)
                        .min(n.saturating_sub(1));
                    if search.at < search.top {
                        search.top = search.at;
                    } else if search.at >= search.top + SEARCH_ROWS {
                        search.top = search.at + 1 - SEARCH_ROWS;
                    }
                }
            }
            Arrange::Enter => {
                let Some(search) = self.arr.search.take() else {
                    return;
                };
                self.arr.search = Some(search.clone());
                let picked = self.matches().get(search.at).cloned();
                self.arr.search = None;
                let Some(name) = picked else { return };
                match search.kind {
                    NameKind::Chain => {
                        let (row, track) = (self.arr.row, self.arr.track);
                        self.edit(Command::SetCell {
                            row,
                            track,
                            chain: Some(name),
                        });
                    }
                    NameKind::Phrase => {
                        let Some(chain) = self.cursor_chain() else {
                            return;
                        };
                        let at = self.arr.line;
                        let transpose = chain.entries.get(at).map_or(0, |e| e.transpose);
                        let chain = chain.name.clone();
                        self.edit(Command::SetEntry {
                            chain,
                            at,
                            entry: ChainEntry {
                                phrase: name,
                                transpose,
                            },
                        });
                    }
                }
            }
            _ => {}
        }
    }

    // -------------------------------------------------------- renaming

    fn rename_key(&mut self, key: Arrange) {
        let Some(renaming) = &mut self.arr.renaming else {
            return;
        };
        match key {
            Arrange::Char(c) => {
                let c = c.to_ascii_lowercase();
                if is_name_char(c) && renaming.typed.len() < MAX_NAME_LEN {
                    renaming.typed.push(c);
                }
            }
            Arrange::Backspace => {
                renaming.typed.pop();
            }
            Arrange::Escape => self.arr.renaming = None,
            Arrange::Enter => {
                let Some(Renaming { kind, old, typed }) = self.arr.renaming.take() else {
                    return;
                };
                if typed == old {
                    return;
                }
                let command = match kind {
                    NameKind::Chain => Command::RenameChain { old, new: typed },
                    NameKind::Phrase => Command::RenamePhrase { old, new: typed },
                };
                self.edit(command);
            }
            _ => {}
        }
    }

    // --------------------------------------------------------- playing

    /// `Space`: stops what plays, or plays what the screen shows: the
    /// song on the grid (from the top, or the cursor's row), the chain
    /// alone on the chain pane.
    fn play_key(&mut self, from_cursor: bool) {
        if self.playing.is_some() {
            self.stop();
            return;
        }
        let toast = match self.screen {
            Screen::Grid => self.play_song(from_cursor.then_some(self.arr.row)),
            Screen::Chain => match self.cursor_chain_name() {
                Some(chain) => self.play_chain(&chain),
                None => None,
            },
            Screen::Phrase => self.play(),
        };
        if let Some(toast) = toast {
            self.toast = Some(toast);
        }
    }

    /// Plays the song, from the top or from row `from`. Returns why it
    /// can't.
    pub(super) fn play_song(&mut self, from: Option<usize>) -> Option<String> {
        let rows = self.song()?.rows.clone();
        let markers = self.song()?.markers.clone();
        let from = from.unwrap_or(0);
        self.arr.played_from = from;
        self.arr.playhead = None;
        self.play_rows(rows, markers, Plays::Song, from)
    }

    // ------------------------------------------------------ song overview

    /// The song overview's time layout: from the row the song plays from
    /// while it plays, else from the top.
    pub(super) fn overview(&self) -> Option<TimeLayout> {
        let from = match self.plays {
            Some(Plays::Song) => self.arr.played_from,
            _ => 0,
        };
        Some(TimeLayout::new(self.view()?, from))
    }

    /// The song overview's playhead, in beats, while the song plays.
    pub(super) fn overview_playhead(&self) -> Option<f64> {
        (self.plays == Some(Plays::Song))
            .then_some(self.arr.playhead)
            .flatten()
    }

    /// A click on the song overview, on `track` at `beat`: the song grid's
    /// cursor goes to the song cell playing there, the chain pane to its
    /// chain entry, and the phrase screen to its phrase, at the step. A
    /// place where the track is silent changes nothing.
    pub(super) fn select_in_overview(&mut self, track: usize, beat: f64) {
        let Some(layout) = self.overview() else {
            return;
        };
        let Some(place) = layout.at(track, beat) else {
            return;
        };
        let (row, entry, step) = (place.row, place.entry, place.step);
        let (chain, phrase) = (place.chain.to_string(), place.phrase.to_string());
        self.arr.search = None;
        self.arr.renaming = None;
        self.arr.anchor = None;
        self.arr.line_anchor = None;
        self.arr.row = row;
        self.arr.track = track;
        self.arr.line = entry;
        self.arr.column = Column::Phrase;
        self.screen = Screen::Chain;
        self.arr.opened = Some(Opened {
            chain,
            entry,
            row,
            track,
        });
        self.show_phrase(&phrase);
        self.cursor = step;
        self.clamp_cursor();
        self.clamp_arrangement();
    }

    /// Plays chain `chain` alone, looping. Returns why it can't.
    pub(super) fn play_chain(&mut self, chain: &str) -> Option<String> {
        let rows = vec![vec![Some(chain.to_string())]];
        let back = vec![RowMarkers::LOOP_BACK];
        self.play_rows(rows, back, Plays::Chain(chain.to_string()), 0)
    }

    fn play_rows(
        &mut self,
        rows: Vec<Vec<Option<String>>>,
        markers: Vec<RowMarkers>,
        plays: Plays,
        from: usize,
    ) -> Option<String> {
        self.stop();
        if !self.can_play {
            return Some("no audio device".into());
        }
        let song = self.song()?;
        let load = self.instrument_loader()?;
        let spec = match song_doc::arrangement_spec(song, rows, markers, load) {
            Ok(spec) => spec,
            Err(e) => return Some(format!("can't play: {e}")),
        };
        match crate::song::compile(spec) {
            Ok(compiled) => {
                let handle = crate::song_registry::add(compiled);
                // As `song.play(handle, from)` plays it.
                if let Err(e) = crate::song_registry::play_row(handle, from) {
                    crate::song_registry::stop(handle);
                    return Some(format!("can't play: {e}"));
                }
                self.playing = Some(handle);
                self.plays = Some(plays);
                None
            }
            Err(e) => Some(format!("can't play: {}", e.message)),
        }
    }

    /// Where `track` of the playing song is, while the song plays.
    pub(super) fn track_position(&self, track: usize) -> Option<TrackPosition> {
        if self.plays != Some(Plays::Song) {
            return None;
        }
        crate::song_registry::position(self.playing?, track)
    }

    /// The chain entry of the chain pane's chain that plays now: the
    /// cursor's track on the cursor's row while the song plays, or the
    /// chain playing alone.
    pub(super) fn playing_entry(&self) -> Option<usize> {
        match self.plays.as_ref()? {
            Plays::Song => {
                let p = self.track_position(self.arr.track)?;
                (p.row == self.arr.row).then_some(p.entry)
            }
            Plays::Chain(name) => {
                let p = crate::song_registry::position(self.playing?, 0)?;
                (self.cursor_chain_name().as_deref() == Some(name)).then_some(p.entry)
            }
            Plays::Phrase => None,
        }
    }

    /// While the song plays, the song grid's cursor follows the song's
    /// row (through loop backs and jumps), and the phrase screen (with Follow on) the chain
    /// entry its track plays.
    pub(super) fn follow_playhead(&mut self) {
        if self.plays != Some(Plays::Song) {
            self.arr.playhead = None;
            return;
        }
        let row = self.playing.and_then(crate::song_registry::row);
        // A jump to a row the overview doesn't hold lays it out afresh
        // from there.
        if let Some(row) = row
            && self.overview().is_some_and(|layout| !layout.holds_row(row))
        {
            self.arr.played_from = row;
            self.arr.playhead = None;
        }
        let positions: Vec<Option<TrackPosition>> =
            (0..MAX_TRACKS).map(|t| self.track_position(t)).collect();
        self.arr.playhead = self
            .overview()
            .and_then(|layout| layout.playhead(row, &positions, self.arr.playhead));
        match self.screen {
            Screen::Grid if self.arr.search.is_none() && self.arr.anchor.is_none() => {
                if let Some(row) = row {
                    self.arr.row = row;
                    self.clamp_arrangement();
                }
            }
            Screen::Phrase if self.arr.follow => {
                let Some(opened) = self.arr.opened.clone() else {
                    return;
                };
                let Some(p) = self.track_position(opened.track) else {
                    return;
                };
                let Some(song) = self.song() else { return };
                let Some(chain) = song.song_cell(p.row, opened.track) else {
                    return;
                };
                let Some(entry) = song.chain(chain).and_then(|c| c.entries.get(p.entry)) else {
                    return;
                };
                let phrase = entry.phrase.clone();
                self.arr.opened = Some(Opened {
                    chain: chain.to_string(),
                    entry: p.entry,
                    row: p.row,
                    track: opened.track,
                });
                self.show_phrase(&phrase);
            }
            _ => {}
        }
    }

    /// The step of the phrase on the phrase screen that plays now, while
    /// the song or its chain plays it at the chain entry it was opened
    /// from.
    pub(super) fn opened_playhead(&self) -> Option<usize> {
        let opened = self.arr.opened.as_ref()?;
        let (p, chain) = match self.plays.as_ref()? {
            Plays::Song => {
                let p = self.track_position(opened.track)?;
                (p, self.song()?.song_cell(p.row, opened.track)?.to_string())
            }
            Plays::Chain(name) => (
                crate::song_registry::position(self.playing?, 0)?,
                name.clone(),
            ),
            Plays::Phrase => return None,
        };
        (chain == opened.chain && p.entry == opened.entry).then_some(p.step)
    }
}

/// The name `by` places from `now` in sorted `names`, held to the ends;
/// from an empty song cell, forward picks the first and back the last.
fn picked(names: &[String], now: Option<&str>, by: i32) -> Option<String> {
    if names.is_empty() || by == 0 {
        return None;
    }
    let last = names.len() as i32 - 1;
    let at = match now.and_then(|n| names.iter().position(|m| m == n)) {
        Some(i) => (i as i32 + by).clamp(0, last),
        None if by > 0 => 0,
        None => last,
    };
    Some(names[at as usize].clone())
}

fn is_name_char(c: char) -> bool {
    is_valid_name(&c.to_string())
}

// ------------------------------------------------------------------ input

/// The header's bpm encoder.
fn bpm_knob() -> Vector2 {
    Vector2::new(PHRASE_X + KNOB_RADIUS, KNOB_Y)
}

const PLAY_X: f32 = PHRASE_X + 165.0;

/// The CLEAR UNUSED field a click runs, left of SPACE.
fn clear_unused_field() -> Rectangle {
    let w = CLEAR_UNUSED.len() as f32 * CHAR_W;
    Rectangle::new(SPACE_X - w - 2.0 * CHAR_W, HEADER_Y, w, 56.0)
}

/// The header's Bounce button, left of CLEAR UNUSED.
fn bounce_button() -> Rectangle {
    let w = (BOUNCE.len() + 2) as f32 * CHAR_W;
    let x = clear_unused_field().x - w - 2.0 * CHAR_W;
    Rectangle::new(x, HEADER_Y + 12.0, w, ROW_H + 4.0)
}

const BOUNCE: &str = "Bounce";

const CLEAR_UNUSED: &str = "CLEAR UNUSED";

/// What the CLEAR UNUSED field shows under its label: what a click
/// removes (`2 ch 5 ph`), or `none`.
fn unused_counts(unused: &song_doc::Unused) -> Option<String> {
    let parts = counted(unused, |n, kind| format!("{n} {}", &kind[..2]));
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// `unused`'s non-zero counts, as `say` (a count and `chain` or
/// `phrase`) writes each.
fn counted(unused: &song_doc::Unused, say: impl Fn(usize, &str) -> String) -> Vec<String> {
    [
        (unused.chains.len(), "chain"),
        (unused.phrases.len(), "phrase"),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, kind)| say(n, kind))
    .collect()
}

/// The song grid: a row-number column (the number, then a slot for each
/// row marker), then 8 tracks of 9 characters.
const GRID_X: f32 = PANEL_X + 10.0;
const GRID_Y: f32 = PANEL_Y + 66.0;
const ROWS_Y: f32 = GRID_Y + ROW_H + 2.0;
const MARKERS_X: f32 = GRID_X + 3.0 * CHAR_W;
const GUTTER_W: f32 = 7.0 * CHAR_W;
const SONG_CELL_W: f32 = 9.0 * CHAR_W;
const GRID_W: f32 = GUTTER_W + MAX_TRACKS as f32 * SONG_CELL_W;

/// The chain pane, right of the grid.
const PANE_X: f32 = GRID_X + GRID_W + 16.0;
const PANE_W: f32 = PANEL_X + PANEL_W - 10.0 - PANE_X;
const LINES_Y: f32 = GRID_Y + ROW_H + 8.0;

/// How many rows the grid shows.
const fn rows_shown() -> usize {
    ((OVERVIEW_Y - 8.0 - ROWS_Y) / ROW_H) as usize
}

/// The song overview, a strip along the bottom: a time ruler, then a lane
/// per track, each led by its track's number.
const RULER_H: f32 = 16.0;
const LANE_H: f32 = 12.0;
const OVERVIEW_H: f32 = RULER_H + MAX_TRACKS as f32 * LANE_H;
const OVERVIEW_Y: f32 = HINT_Y - 8.0 - OVERVIEW_H;
const LANES_Y: f32 = OVERVIEW_Y + RULER_H;
/// Where time starts, right of the track numbers.
const TIME_X: f32 = PANEL_X + 10.0 + 2.5 * CHAR_W;
const TIME_W: f32 = PANEL_X + PANEL_W - 10.0 - TIME_X;
/// The fewest pixels a beat gets: a song too long to fit at this scrolls.
const MIN_BEAT_W: f32 = 8.0;
/// A step is marked when steps are at least this far apart.
const MIN_STEP_W: f32 = 2.0;

/// The song overview's scale: pixels a beat, and how many beats show.
fn overview_scale(layout: &TimeLayout) -> (f32, f64) {
    let beat_w = (TIME_W / layout.beats.max(1.0) as f32).max(MIN_BEAT_W);
    (beat_w, f64::from(TIME_W / beat_w))
}

/// The lanes of the song overview, where a click picks a place.
fn overview_lanes() -> Rectangle {
    Rectangle::new(TIME_X, LANES_Y, TIME_W, MAX_TRACKS as f32 * LANE_H)
}

fn song_cell_rect(shown: usize, track: usize) -> Rectangle {
    Rectangle::new(
        GRID_X + GUTTER_W + track as f32 * SONG_CELL_W,
        ROWS_Y + shown as f32 * ROW_H,
        SONG_CELL_W,
        ROW_H,
    )
}

/// Row marker `marker`'s slot in the row-number column, on the grid's
/// `shown`th row on screen.
fn marker_slot(shown: usize, marker: Marker) -> Rectangle {
    let i = Marker::ALL.iter().position(|m| *m == marker).unwrap_or(0);
    Rectangle::new(
        MARKERS_X + i as f32 * CHAR_W,
        ROWS_Y + shown as f32 * ROW_H,
        CHAR_W,
        ROW_H,
    )
}

/// The row marker slot under `point`: the row on screen, and the marker.
fn marker_at(point: Vector2) -> Option<(usize, Marker)> {
    (0..rows_shown()).find_map(|shown| {
        Marker::ALL
            .into_iter()
            .find(|m| marker_slot(shown, *m).check_collision_point_rec(point))
            .map(|m| (shown, m))
    })
}

/// How the row-number column shows row marker `marker`.
fn pane_line(i: usize) -> Rectangle {
    Rectangle::new(PANE_X, LINES_Y + i as f32 * ROW_H, PANE_W, ROW_H)
}

/// Where the transpose column starts in a chain pane line.
const TRANSPOSE_X: f32 = PANE_W - 6.0 - 5.0 * CHAR_W;

pub(super) fn handle_input(rl: &mut RaylibHandle, state: &mut State) -> Option<String> {
    let down = |a, b| rl.is_key_down(a) || rl.is_key_down(b);
    let ctrl = down(
        KeyboardKey::KEY_LEFT_CONTROL,
        KeyboardKey::KEY_RIGHT_CONTROL,
    );
    let shift = down(KeyboardKey::KEY_LEFT_SHIFT, KeyboardKey::KEY_RIGHT_SHIFT);
    let alt = down(KeyboardKey::KEY_LEFT_ALT, KeyboardKey::KEY_RIGHT_ALT);
    if state.entry.is_some() {
        return state.toast.take();
    }
    for (knob, action) in state
        .knobs
        .update(rl, &[(Knob::Bpm, bpm_knob())], KNOB_RADIUS)
    {
        state.knob(knob, action);
    }
    // A dragged encoder holds the mouse.
    if state.knobs.dragging().is_none() {
        mouse_input(rl, state);
    }
    let mut keys = Vec::new();
    let typing = state.arr.search.is_some() || state.arr.renaming.is_some();
    while let Some(c) = rl.get_char_pressed() {
        if !ctrl && !alt && c != ' ' {
            keys.push(Arrange::Char(c));
        }
    }
    let pressed = |key| rl.is_key_pressed(key) || rl.is_key_pressed_repeat(key);
    let arrow = |key, delta: isize| if pressed(key) { delta } else { 0 };
    let rows = arrow(KeyboardKey::KEY_DOWN, 1) + arrow(KeyboardKey::KEY_UP, -1);
    let across = arrow(KeyboardKey::KEY_RIGHT, 1) + arrow(KeyboardKey::KEY_LEFT, -1);
    if (rows, across) != (0, 0) {
        keys.push(if ctrl && !typing {
            Arrange::Pick {
                fine: across as i32,
                coarse: -(rows as i32),
            }
        } else if alt && rows != 0 && !typing {
            Arrange::Move { up: rows < 0 }
        } else {
            Arrange::Arrow {
                rows,
                across,
                shift,
            }
        });
    }
    let simple = [
        (KeyboardKey::KEY_ENTER, Arrange::Enter),
        (KeyboardKey::KEY_KP_ENTER, Arrange::Enter),
        (KeyboardKey::KEY_ESCAPE, Arrange::Escape),
        (KeyboardKey::KEY_BACKSPACE, Arrange::Backspace),
        (KeyboardKey::KEY_INSERT, Arrange::Insert),
    ];
    for (key, arrange) in simple {
        if pressed(key) {
            keys.push(arrange);
        }
    }
    if ctrl && shift && !typing {
        // Not on a key repeat: a held chord would confirm its own delete.
        if rl.is_key_pressed(KeyboardKey::KEY_DELETE) {
            state.press_delete();
        }
    } else if pressed(KeyboardKey::KEY_DELETE) {
        keys.push(if ctrl && !typing {
            Arrange::DeleteRows
        } else {
            Arrange::Delete
        });
    }
    if ctrl && !typing {
        let ctrl_keys = [
            (KeyboardKey::KEY_L, Arrange::Marker(Marker::LoopStart)),
            (KeyboardKey::KEY_B, Arrange::Marker(Marker::LoopBack)),
            (KeyboardKey::KEY_E, Arrange::Marker(Marker::Stop)),
            (KeyboardKey::KEY_C, Arrange::Copy),
            (KeyboardKey::KEY_X, Arrange::Cut),
            (KeyboardKey::KEY_V, Arrange::Paste),
            (KeyboardKey::KEY_D, Arrange::Clone { deep: shift }),
        ];
        for (key, arrange) in ctrl_keys {
            if rl.is_key_pressed(key) {
                keys.push(arrange);
            }
        }
        if rl.is_key_pressed(KeyboardKey::KEY_R) {
            if shift {
                state.start_file_rename();
            } else {
                keys.push(Arrange::Rename);
            }
        }
        if rl.is_key_pressed(KeyboardKey::KEY_Z) {
            state.press(if shift { Key::Redo } else { Key::Undo });
            state.clamp_arrangement();
        }
        let pages = i32::from(pressed(KeyboardKey::KEY_PAGE_DOWN))
            - i32::from(pressed(KeyboardKey::KEY_PAGE_UP));
        if pages != 0 {
            state.step_song(pages);
        }
        if shift && rl.is_key_pressed(KeyboardKey::KEY_N) {
            state.new_song();
        }
    }
    if !typing && rl.is_key_pressed(KeyboardKey::KEY_SPACE) {
        keys.push(Arrange::Play { from_cursor: shift });
    }
    for key in keys {
        state.arrange(key);
    }
    state.toast.take()
}

/// Clicks on the header's song buttons and song name, the row marker slots,
/// the song cells and the chain pane's lines, and the wheel over the grid.
fn mouse_input(rl: &RaylibHandle, state: &mut State) {
    let mouse = rl.get_mouse_position();
    if !rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT) {
        let wheel = rl.get_mouse_wheel_move();
        if wheel != 0.0 && mouse.y >= OVERVIEW_Y {
            if let Some(layout) = state.overview() {
                let (_, visible) = overview_scale(&layout);
                let by = visible / 8.0 * f64::from(-wheel.signum());
                let last = (layout.beats - visible).max(0.0);
                state.arr.first_beat = (state.arr.first_beat + by).clamp(0.0, last);
            }
        } else if wheel != 0.0 && mouse.x < PANE_X && mouse.y >= ROWS_Y {
            state.arr.first_row = if wheel > 0.0 {
                state.arr.first_row.saturating_sub(3)
            } else {
                state.arr.first_row + 3
            };
        }
        return;
    }
    if state.arr.search.is_some() || state.arr.renaming.is_some() {
        return;
    }
    if state.click_song_button(mouse)
        || state.click_song_delete(mouse)
        || state.click_song_name(mouse)
        || state.click_bounce(mouse)
    {
        return;
    }
    if let Some((shown, marker)) = marker_at(mouse) {
        state.arr.anchor = None;
        state.click_marker(shown, marker);
        return;
    }
    if clear_unused_field().check_collision_point_rec(mouse) {
        state.clear_unused();
        return;
    }
    if overview_lanes().check_collision_point_rec(mouse) {
        if let Some(layout) = state.overview() {
            let (beat_w, _) = overview_scale(&layout);
            let track = ((mouse.y - LANES_Y) / LANE_H) as usize;
            let beat = state.arr.first_beat + f64::from((mouse.x - TIME_X) / beat_w);
            state.select_in_overview(track.min(MAX_TRACKS - 1), beat);
        }
        return;
    }
    for shown in 0..rows_shown() {
        for track in 0..MAX_TRACKS {
            if song_cell_rect(shown, track).check_collision_point_rec(mouse) {
                state.screen = Screen::Grid;
                state.arr.anchor = None;
                state.arr.row = state.arr.first_row + shown;
                state.arr.track = track;
                return;
            }
        }
    }
    let lines = state.cursor_chain().map_or(0, |_| state.last_line() + 1);
    for i in 0..lines {
        let r = pane_line(i);
        if r.check_collision_point_rec(mouse) {
            state.screen = Screen::Chain;
            state.arr.line_anchor = None;
            state.arr.line = i;
            state.arr.column = if mouse.x >= r.x + TRANSPOSE_X {
                Column::Transpose
            } else {
                Column::Phrase
            };
            return;
        }
    }
}

// ---------------------------------------------------------------- drawing

/// The hint lines: renaming, searching, the chain pane, the song grid.
const HINTS: [&str; 4] = [
    "a-z 0-9 _ (8 at most)  enter: rename everywhere  esc: cancel",
    "type: narrow  up/down: choose  enter: pick  backspace: delete  esc: cancel",
    "enter: open/new  ins: copy  del: remove  ctrl+arrows: pick  ctrl+r: rename  esc: song",
    "enter: open  type: find  del: clear  ins/ctrl+del: row  ctrl+l/b/e: [ ] stop  shift+space: play here",
];

/// The hint line for what the keys do now.
fn hint(state: &State) -> &'static str {
    if state.arr.renaming.is_some() {
        HINTS[0]
    } else if state.arr.search.is_some() {
        HINTS[1]
    } else if state.screen == Screen::Chain {
        HINTS[2]
    } else {
        HINTS[3]
    }
}

/// The bottom line: the hint for the file's name being typed, else why the
/// open file is read-only, or the hint line for what the keys do now.
/// `None` with no song open.
fn bottom_line(state: &State) -> Option<(String, Color)> {
    if state.file_naming.is_some() {
        return Some((FILE_NAME_HINT.to_string(), theme::TEXT_MUTED));
    }
    if let Some(read_only) = state.files.read_only() {
        return Some((clip(&read_only.refusal(), 96), theme::DANGER));
    }
    state.view()?;
    Some((hint(state).to_string(), theme::TEXT_MUTED))
}

pub(super) fn draw(d: &mut RaylibDrawHandle, font: &Font, state: &mut State) {
    draw_header(d, font, state);
    // A read-only file with no song to read still gets its bottom line.
    let mut search_at = None;
    if let Some(song) = state.view().cloned() {
        search_at = draw_grid(d, font, state, &song).or(draw_pane(d, font, state, &song));
        draw_overview(d, font, state, &song);
    }
    if let Some((line, color)) = bottom_line(state) {
        text(d, font, &line, PANEL_X + 10.0, HINT_Y, color);
    }
    if let Some(at) = search_at {
        draw_typed(d, font, state, at);
    }
}

/// The header: the song file, the bpm encoder and what plays.
fn draw_header(d: &mut RaylibDrawHandle, font: &Font, state: &mut State) {
    let (label_y, value_y) = (HEADER_Y, HEADER_Y + 24.0);
    draw_song_field(d, font, state);
    let r = bounce_button();
    let hovered = r.check_collision_point_rec(d.get_mouse_position()) && !state.has_open_box();
    d.draw_rectangle_rec(r, theme::SURFACE_HIGH);
    d.draw_rectangle_lines_ex(r, 1.0, theme::BORDER);
    let color = if hovered { theme::ACCENT } else { theme::TEXT };
    text(d, font, BOUNCE, r.x + CHAR_W, r.y + 1.0, color);
    let Some(song) = state.view() else { return };
    let bpm = song.bpm;
    let center = bpm_knob();
    let n = Knob::Bpm.scale().to_n(bpm);
    let selected = state.knobs.dragging() == Some(Knob::Bpm);
    encoder::draw(d, center, KNOB_RADIUS, n, theme::ACCENT, true, selected);
    let kx = center.x + KNOB_LABEL_DX;
    text(d, font, "bpm", kx, label_y, theme::TEXT_MUTED);
    let shown = super::super::instrument_doc::format_number(bpm);
    text(d, font, &shown, kx, value_y, theme::TEXT);
    let field = clear_unused_field();
    text(d, font, CLEAR_UNUSED, field.x, label_y, theme::TEXT_MUTED);
    match unused_counts(&state.unused()) {
        Some(counts) => text(d, font, &counts, field.x, value_y, theme::TEXT),
        None => text(d, font, "none", field.x, value_y, theme::TEXT_MUTED),
    }
    let playing = match &state.plays {
        _ if state.playing.is_none() => None,
        Some(Plays::Song) => Some("song".to_string()),
        Some(Plays::Chain(name)) => Some(format!("chain {name}")),
        Some(Plays::Phrase) | None => None,
    };
    // The song's play time at the overview's playhead, at the tempos the
    // song has played at, and the tempo it plays at now.
    let time = state
        .overview_playhead()
        .zip(state.overview())
        .map(|(beat, layout)| {
            let bpm = super::super::instrument_doc::format_number(layout.bpm_at(beat));
            format!("{} {bpm}bpm", clock(layout.seconds_at(beat)))
        });
    let playing = match (playing, time) {
        (Some(what), Some(time)) => Some(format!("{what} {time}")),
        (what, _) => what,
    };
    if let Some(what) = playing {
        text(d, font, "PLAY", PLAY_X, label_y, theme::ACCENT);
        text(d, font, &what, PLAY_X, value_y, theme::TEXT);
    }
    if let Some(entry) = &mut state.entry {
        let bounds = Rectangle::new(center.x - 44.0, center.y + KNOB_RADIUS + 4.0, 88.0, 30.0);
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

/// The song grid: track titles with each track's playing row, row
/// numbers, song cells, the selection, the playheads and the cursor.
/// Returns where an open search or rename on a song cell sits.
fn draw_grid(
    d: &mut RaylibDrawHandle,
    font: &Font,
    state: &State,
    song: &Song,
) -> Option<Rectangle> {
    let focused = state.screen == Screen::Grid;
    let playheads: Vec<Option<TrackPosition>> =
        (0..MAX_TRACKS).map(|t| state.track_position(t)).collect();
    for (track, playhead) in playheads.iter().enumerate() {
        let x = GRID_X + GUTTER_W + track as f32 * SONG_CELL_W;
        let r = Rectangle::new(x + 1.0, GRID_Y, SONG_CELL_W - 2.0, ROW_H);
        d.draw_rectangle_rec(r, theme::SURFACE_HIGH);
        let on = track == state.arr.track;
        let color = if on { theme::ACCENT } else { theme::TEXT_DIM };
        text(d, font, &format!("T{}", track + 1), x + 6.0, GRID_Y, color);
        let (row, color) = match playhead {
            Some(p) => (format!("r{:02}", p.row), theme::ACCENT),
            None => ("r--".into(), theme::BORDER),
        };
        let rx = x + SONG_CELL_W - 4.0 * CHAR_W;
        text(d, font, &row, rx, GRID_Y, color);
    }
    let selection = state.arr.anchor.map(|_| state.selected_cells());
    let mut typed_at = None;
    for shown in 0..rows_shown() {
        let row = state.arr.first_row + shown;
        let y = ROWS_Y + shown as f32 * ROW_H;
        let number = if row >= song.rows.len() {
            theme::BORDER
        } else if row.is_multiple_of(4) {
            theme::TEXT_DIM
        } else {
            theme::TEXT_MUTED
        };
        text(d, font, &format!("{row:03}"), GRID_X, y, number);
        let marks = song.markers_at(row);
        for marker in Marker::ALL.into_iter().filter(|m| m.on(marks)) {
            let slot = marker_slot(shown, marker);
            match marker.glyph() {
                // The bundled font has no `■`.
                '■' => d.draw_rectangle_rec(
                    Rectangle::new(slot.x + 3.0, slot.y + 8.0, CHAR_W - 6.0, CHAR_W - 6.0),
                    theme::ACCENT,
                ),
                c => text(d, font, &c.to_string(), slot.x, slot.y, theme::ACCENT),
            }
        }
        for (track, playhead) in playheads.iter().enumerate() {
            let r = song_cell_rect(shown, track);
            let inner = Rectangle::new(r.x + 1.0, r.y + 1.0, r.width - 2.0, r.height - 2.0);
            let playing = playhead.is_some_and(|p| p.row == row);
            let selected = selection
                .as_ref()
                .is_some_and(|c| c.rows.contains(&row) && c.tracks.contains(&track));
            let fill = if selected {
                theme::SELECTION
            } else if playing {
                theme::SURFACE_HIGH
            } else {
                theme::BG
            };
            d.draw_rectangle_rec(inner, fill);
            if playing {
                d.draw_rectangle_rec(
                    Rectangle::new(r.x + 1.0, r.y + 1.0, 3.0, ROW_H - 2.0),
                    theme::ACCENT,
                );
            }
            let here = row == state.arr.row && track == state.arr.track;
            let typing = here
                && focused
                && (state.arr.search.is_some()
                    || state
                        .arr
                        .renaming
                        .as_ref()
                        .is_some_and(|r| r.kind == NameKind::Chain));
            if typing {
                typed_at = Some(r);
            } else {
                let (name, color) = match song.song_cell(row, track) {
                    Some(chain) if selected => (chain.to_string(), theme::ON_SELECTION),
                    Some(chain) => (chain.to_string(), theme::TEXT),
                    None => ("--".into(), theme::BORDER),
                };
                text(d, font, &name, r.x + 6.0, r.y, color);
            }
            if here {
                let color = if focused {
                    theme::ACCENT
                } else {
                    theme::TEXT_MUTED
                };
                d.draw_rectangle_lines_ex(r, 2.0, color);
            }
        }
    }
    typed_at
}

/// The chain pane: the chain under the cursor, one line per chain entry
/// (phrase and transpose), then the empty line.
fn draw_pane(
    d: &mut RaylibDrawHandle,
    font: &Font,
    state: &State,
    song: &Song,
) -> Option<Rectangle> {
    let focused = state.screen == Screen::Chain;
    text(d, font, "CHAIN", PANE_X, GRID_Y, theme::TEXT_MUTED);
    let Some(chain) = song
        .song_cell(state.arr.row, state.arr.track)
        .and_then(|c| song.chain(c))
    else {
        text(d, font, "--", PANE_X + 6.0 * CHAR_W, GRID_Y, theme::BORDER);
        let lines = [
            "enter on the empty song",
            "cell makes a chain and",
            "its first phrase",
        ];
        for (i, line) in lines.iter().enumerate() {
            text(
                d,
                font,
                line,
                PANE_X,
                LINES_Y + (i + 1) as f32 * ROW_H,
                theme::TEXT_MUTED,
            );
        }
        return None;
    };
    let color = if focused { theme::ACCENT } else { theme::TEXT };
    text(d, font, &chain.name, PANE_X + 6.0 * CHAR_W, GRID_Y, color);
    let count = format!("{}/{MAX_CHAIN_ENTRIES}", chain.entries.len());
    let cx = PANE_X + PANE_W - 6.0 - count.len() as f32 * CHAR_W;
    text(d, font, &count, cx, GRID_Y, theme::TEXT_MUTED);
    let playing = state.playing_entry();
    let selected = state
        .arr
        .line_anchor
        .map(|_| state.selected_entries())
        .unwrap_or(0..0);
    let lines = (chain.entries.len() + 1).min(MAX_CHAIN_ENTRIES);
    let mut typed_at = None;
    for i in 0..lines {
        let r = pane_line(i);
        let entry = chain.entries.get(i);
        let fill = if focused && selected.contains(&i) {
            theme::SELECTION
        } else if playing == Some(i) {
            theme::SURFACE_HIGH
        } else {
            theme::BG
        };
        d.draw_rectangle_rec(Rectangle::new(r.x, r.y + 1.0, r.width, ROW_H - 2.0), fill);
        if playing == Some(i) {
            d.draw_rectangle_rec(
                Rectangle::new(r.x, r.y + 1.0, 3.0, ROW_H - 2.0),
                theme::ACCENT,
            );
        }
        let number = if entry.is_some() {
            theme::TEXT_MUTED
        } else {
            theme::BORDER
        };
        text(d, font, &format!("{i:02}"), r.x + 6.0, r.y, number);
        let name_x = r.x + 4.0 * CHAR_W;
        let here = focused && i == state.arr.line;
        let typing = here
            && state.arr.column == Column::Phrase
            && (state.arr.search.is_some()
                || state
                    .arr
                    .renaming
                    .as_ref()
                    .is_some_and(|r| r.kind == NameKind::Phrase));
        let name_box = Rectangle::new(name_x - 6.0, r.y, (MAX_NAME_LEN + 1) as f32 * CHAR_W, ROW_H);
        match entry {
            _ if typing => typed_at = Some(name_box),
            Some(e) => {
                text(d, font, &e.phrase, name_x, r.y, theme::TEXT);
                let t = match e.transpose {
                    0 => "  0".to_string(),
                    t => format!("{t:+3}"),
                };
                let color = if e.transpose == 0 {
                    theme::BORDER
                } else {
                    theme::ACCENT
                };
                text(d, font, &t, r.x + TRANSPOSE_X + 6.0, r.y, color);
            }
            None => text(d, font, "··", name_x, r.y, theme::BORDER),
        }
        if here {
            let cursor = match state.arr.column {
                Column::Phrase => name_box,
                Column::Transpose => Rectangle::new(r.x + TRANSPOSE_X, r.y, 5.0 * CHAR_W, ROW_H),
            };
            d.draw_rectangle_lines_ex(cursor, 2.0, theme::ACCENT);
        }
    }
    typed_at
}

/// `seconds` as `m:ss`.
fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Text at monogram's own size, for the song overview's small print,
/// snapped to whole pixels: at a font pixel per screen pixel, a glyph
/// drawn half a pixel off samples its neighbours in the font atlas and
/// comes out mangled (a ruler label at a bar's fractional x).
fn tiny(d: &mut RaylibDrawHandle, font: &Font, s: &str, x: f32, y: f32, color: Color) {
    let size = crate::font::MONOGRAM_SIZE as f32;
    d.draw_text_ex(
        font,
        s,
        Vector2::new(x.round(), y.round()),
        size,
        0.0,
        color,
    );
}

/// A chain's colour in the song overview, the same wherever it plays.
fn chain_color(name: &str) -> Color {
    let hue = name
        .bytes()
        .fold(0u32, |h, b| (h * 31 + u32::from(b)) % 360);
    Color::color_from_hsv(hue as f32, 0.35, 0.45)
}

/// The song overview: the song in time order, a lane per track, its rows
/// lined up across the lanes, each row's start marked and each loop
/// bracketed along the ruler's foot. Each chain entry's phrase is a block
/// in its chain's colour, its notes marked when there's room, cut off
/// where its row ends; the cursor's song cell is outlined and,
/// while the song plays, the playhead drawn, the view turning a page to
/// keep it in sight. The ruler gives the play time at each bar, at the
/// tempos `TPO`s set on the way.
fn draw_overview(d: &mut RaylibDrawHandle, font: &Font, state: &mut State, song: &Song) {
    let Some(layout) = state.overview() else {
        return;
    };
    let (beat_w, visible) = overview_scale(&layout);
    let playhead = state.overview_playhead();
    if let Some(beat) = playhead {
        state.arr.first_beat = scrolled(state.arr.first_beat, beat, visible, layout.beats);
    }
    state.arr.first_beat = state
        .arr
        .first_beat
        .min((layout.beats - visible).max(0.0))
        .max(0.0);
    let first = state.arr.first_beat;
    let x_of = |beat: f64| TIME_X + ((beat - first) as f32) * beat_w;
    let area = Rectangle::new(TIME_X, OVERVIEW_Y, TIME_W, OVERVIEW_H);
    d.draw_rectangle_rec(area, theme::BG);
    for track in 0..MAX_TRACKS {
        let color = if track == state.arr.track {
            theme::ACCENT
        } else {
            theme::TEXT_MUTED
        };
        let y = LANES_Y + track as f32 * LANE_H;
        tiny(
            d,
            font,
            &format!("T{}", track + 1),
            PANEL_X + 10.0,
            y,
            color,
        );
    }
    let mut d = d.begin_scissor_mode(
        area.x as i32,
        area.y as i32,
        area.width as i32,
        area.height as i32,
    );
    // The ruler: a line every bar of 4 beats, labelled with its time.
    let bar_w = 4.0 * beat_w;
    let label_every = (48.0 / bar_w).ceil().max(1.0) as usize;
    let first_bar = (first / 4.0).floor() as usize;
    let last_bar = ((first + visible) / 4.0).ceil() as usize;
    for bar in first_bar..=last_bar {
        let beat = bar as f64 * 4.0;
        let x = x_of(beat);
        d.draw_rectangle_rec(
            Rectangle::new(x, OVERVIEW_Y, 1.0, OVERVIEW_H),
            theme::SURFACE,
        );
        if bar.is_multiple_of(label_every) {
            let label = clock(layout.seconds_at(beat));
            tiny(
                &mut d,
                font,
                &label,
                x + 2.0,
                OVERVIEW_Y + 2.0,
                theme::TEXT_MUTED,
            );
        }
    }
    let shown = first - 1e-9..first + visible;
    // Each row's start, a line down the lanes; an all-empty row's falls
    // on the next one's.
    for time in &layout.rows {
        if shown.contains(&time.start) {
            d.draw_rectangle_rec(
                Rectangle::new(x_of(time.start), LANES_Y, 1.0, OVERVIEW_H - RULER_H),
                theme::BORDER,
            );
        }
    }
    // Each loop, bracketed along the foot of the ruler.
    for looped in &layout.loops {
        if looped.end <= shown.start || looped.start >= shown.end {
            continue;
        }
        let (x, end) = (x_of(looped.start), x_of(looped.end));
        let y = LANES_Y - 3.0;
        d.draw_rectangle_rec(Rectangle::new(x, y, end - x, 1.0), theme::ACCENT);
        for at in [x, end - 1.0] {
            d.draw_rectangle_rec(Rectangle::new(at, y - 3.0, 1.0, 4.0), theme::ACCENT);
        }
    }
    for (track, spans) in layout.tracks.iter().enumerate() {
        let y = LANES_Y + track as f32 * LANE_H;
        for span in spans {
            if span.end() <= shown.start || span.start >= shown.end {
                continue;
            }
            let (x, w) = (x_of(span.start), span.beats() as f32 * beat_w);
            let block = Rectangle::new(x + 1.0, y + 1.0, (w - 1.0).max(1.0), LANE_H - 2.0);
            d.draw_rectangle_rec(block, chain_color(&span.chain));
            let step_w = beat_w / span.steps_per_beat as f32;
            if step_w >= MIN_STEP_W
                && let Some(phrase) = song.phrase(&span.phrase)
            {
                let played = span.played();
                for (i, step) in phrase
                    .steps
                    .iter()
                    .enumerate()
                    .take(played.end)
                    .skip(played.start)
                {
                    if matches!(step.step, Step::Note { .. }) {
                        let sx = x_of(span.step_start(i));
                        d.draw_rectangle_rec(
                            Rectangle::new(sx + 1.0, y + 3.0, 1.0, LANE_H - 6.0),
                            theme::TEXT,
                        );
                    }
                }
            }
            if track == state.arr.track && span.row == state.arr.row {
                let r = Rectangle::new(x, y, w.max(2.0), LANE_H);
                d.draw_rectangle_lines_ex(r, 1.0, theme::ACCENT);
            }
        }
    }
    if let Some(beat) = playhead {
        d.draw_rectangle_rec(
            Rectangle::new(x_of(beat) - 1.0, OVERVIEW_Y, 2.0, OVERVIEW_H),
            theme::ACCENT,
        );
    }
}

/// An open search or rename, drawn in place of the name in `at`: a
/// search's typed letters bright, the rest of the picked match dim, and
/// the list of matches below when there are several.
fn draw_typed(d: &mut RaylibDrawHandle, font: &Font, state: &State, at: Rectangle) {
    d.draw_rectangle_rec(at, theme::SURFACE_HIGH);
    d.draw_rectangle_lines_ex(at, 2.0, theme::ACCENT);
    let (x, y) = (at.x + 6.0, at.y);
    if let Some(renaming) = &state.arr.renaming {
        text(d, font, &format!("{}_", renaming.typed), x, y, theme::TEXT);
        return;
    }
    let Some(search) = &state.arr.search else {
        return;
    };
    let matches = state.matches();
    let typed_w = search.typed.len() as f32 * CHAR_W;
    text(d, font, &search.typed, x, y, theme::TEXT);
    if let Some(first) = matches.get(search.at) {
        let rest = &first[search.typed.len()..];
        text(d, font, rest, x + typed_w, y, theme::TEXT_MUTED);
    }
    if matches.len() < 2 {
        return;
    }
    let shown = matches.len().min(SEARCH_ROWS);
    let list = Rectangle::new(
        at.x,
        at.y + ROW_H,
        (MAX_NAME_LEN + 2) as f32 * CHAR_W,
        shown as f32 * ROW_H + 4.0,
    );
    d.draw_rectangle_rec(list, theme::SURFACE_HIGH);
    d.draw_rectangle_lines_ex(list, 1.0, theme::BORDER);
    for (i, name) in matches
        .iter()
        .enumerate()
        .skip(search.top)
        .take(SEARCH_ROWS)
    {
        let ly = list.y + 2.0 + (i - search.top) as f32 * ROW_H;
        let picked = i == search.at;
        if picked {
            let r = Rectangle::new(list.x + 2.0, ly, list.width - 4.0, ROW_H);
            d.draw_rectangle_rec(r, theme::BG);
        }
        let color = if picked {
            theme::ACCENT
        } else {
            theme::TEXT_MUTED
        };
        text(d, font, name, list.x + 6.0, ly, color);
    }
    if matches.len() > SEARCH_ROWS {
        let h = shown as f32 * ROW_H;
        let bar_h = h * SEARCH_ROWS as f32 / matches.len() as f32;
        let bar_y = list.y + 2.0 + h * search.top as f32 / matches.len() as f32;
        let bar = Rectangle::new(list.x + list.width - 5.0, bar_y, 3.0, bar_h);
        d.draw_rectangle_rec(bar, theme::TEXT_MUTED);
    }
}

#[cfg(test)]
mod tests;
