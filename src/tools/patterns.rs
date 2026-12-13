//! Patterns tab: the pattern editor (layout A, classic tracker). Lists the
//! project's pattern files (`patterns/*.lua`), opens the picked one as a
//! [`Document`] and shows it on a tracker grid: a header row (the picker,
//! the saved mark, the PLAY badge and the pattern's options as encoders),
//! one column per track (notes and step volumes) under a header naming the
//! track and its linked patch, and the Step panel for the cursor's step.
//! Arrows and clicks move the cursor. Space plays the pattern from the top
//! and stops it, Shift+Space plays from the cursor row and Ctrl+Space loops
//! the selected rows, through the pattern player on the music bus.
//! Shift+arrows and Shift-click select a block of steps; `Ctrl+C` /
//! `Ctrl+V` copy and paste it (or the cursor's step). The piano auditions
//! the cursor track's patch; `Esc` toggles edit mode, where it writes notes
//! (`Backspace` a rest, the backtick a tie), `Enter` inserts and `Delete`
//! deletes a step, Ctrl+arrows transpose (the selection, or the cursor
//! note) and Ctrl+E sets the track's end (each selected track's) at the
//! cursor row, and every change is saved to the file at once. A file
//! that isn't plain pattern data opens read-only with its reason; a link
//! to a patch that doesn't load (missing, or not plain data) is drawn as an
//! error. A linked patch saved in the patch editor, or edited by hand,
//! reloads into the playing preview.

mod geometry;
mod knobs;
mod patch_watch;

use super::audition;
use super::encoder::{self, Action, Encoders, Entry, TextEntry};
use super::patch_doc::{self, ReadOnly};
use super::patch_rename;
use super::pattern_doc::{self, Command, Document, Pattern, Selection, Step};
use super::piano::{self, Piano};
use super::{HINT_Y, PANEL_H, PANEL_W, PANEL_X, PANEL_Y};
use crate::audio_engine::{Bus, Event, PatchOpts, engine};
use crate::pattern::PatternHandle;
use crate::tools::theme;
use geometry::Grid;
use knobs::{DEFAULT_STEP_VOLUME, EDIT_STEP, Knob};
use patch_watch::PatchWatch;
use sola_raylib::prelude::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// How often the file list is re-checked, so pattern files added or
/// removed outside the tools window show up.
const RESCAN_SECS: f32 = 1.0;

const SMALL: f32 = (crate::font::MONOGRAM_SIZE * 2) as f32;

/// The header row: picker, marks and the option encoders.
const HEADER_Y: f32 = PANEL_Y + 34.0;
const KNOB_RADIUS: f32 = 18.0;
const KNOB_Y: f32 = HEADER_Y + 30.0;
/// Track headers sit between the header row and the grid.
const TRACK_HEADER_Y: f32 = HEADER_Y + 66.0;
const TRACK_HEADER_H: f32 = 50.0;

/// The tracker grid: a row-number gutter, then 112px per track.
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
    /// `Ctrl+Z`.
    Undo,
    /// `Enter`: wrapping insert at the cursor.
    Insert,
    /// `Delete`: deletes the cursor step.
    Delete,
    /// `Ctrl+arrows`: transposes the selected notes, or the cursor note,
    /// by this many semitones.
    Transpose(i32),
    /// `Ctrl+E`: the cursor row becomes the last step of each selected
    /// track, or the cursor's track.
    SetEnd,
    /// `Ctrl+C`: copies the selection, or the cursor's step.
    Copy,
    /// `Ctrl+V`: pastes the copied steps at the selection's top-left
    /// corner, or the cursor.
    Paste,
    /// `Ctrl+I`: interpolates the step volumes of the selected notes.
    Interpolate,
}

/// The picked pattern file as last read from disk.
struct Opened {
    name: String,
    path: PathBuf,
    mtime: Option<SystemTime>,
    doc: Result<Document, ReadOnly>,
    /// The pattern as last written to the file.
    on_disk: Option<Pattern>,
    /// When the editor last wrote the file.
    saved_at: Option<SystemTime>,
}

pub(super) struct State {
    /// The project's `patterns/` and `patches/` folders.
    dir: Option<PathBuf>,
    patches_dir: Option<PathBuf>,
    names: Vec<String>,
    /// The picked pattern, an index into `names`.
    active: i32,
    opened: Option<Opened>,
    /// The cursor's (track, row).
    cursor: (usize, usize),
    /// Where a selection started (Shift+arrows, Shift-click or a drag):
    /// the selection runs from here to the cursor.
    anchor: Option<(usize, usize)>,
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
    rescan_timer: f32,
    /// The patches the open pattern links, re-read when their files change.
    patches: PatchWatch,
    /// The header encoders' mouse state.
    knobs: Encoders<Knob>,
    /// The knob being dragged and its unsnapped sweep position, so a slow
    /// snapped drag still leaves its value.
    turning: Option<(Knob, f32)>,
    /// The text box a double-click opened over a knob.
    entry: Option<TextEntry<Knob>>,
    toast: Option<String>,
}

impl State {
    /// `project_dir` is the project root; pattern files live in its
    /// `patterns/` folder and the patches they link in `patches/`.
    /// `can_play` is false without an audio device.
    pub fn new(project_dir: Option<&Path>, can_play: bool) -> Self {
        let dir = project_dir.map(|d| d.join("patterns"));
        let patches_dir = project_dir.map(|d| d.join("patches"));
        let mut state = Self {
            names: dir.as_deref().map(file_names).unwrap_or_default(),
            patches: PatchWatch::default(),
            dir,
            patches_dir,
            active: 0,
            opened: None,
            cursor: (0, 0),
            anchor: None,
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
            rescan_timer: RESCAN_SECS,
            knobs: Encoders::new(),
            turning: None,
            entry: None,
            toast: None,
        };
        state.sync_selection();
        state
    }

    fn doc(&self) -> Option<&Document> {
        self.opened.as_ref().and_then(|o| o.doc.as_ref().ok())
    }

    fn pattern(&self) -> Option<&Pattern> {
        self.doc().map(Document::pattern)
    }

    /// Runs `command` on the open document and writes the file once no
    /// gesture is open and the pattern differs from it.
    fn run(&mut self, command: Command) {
        let Some(opened) = self.opened.as_mut() else {
            return;
        };
        let Ok(doc) = opened.doc.as_mut() else {
            return;
        };
        *doc = pattern_doc::apply(doc.clone(), command);
        if doc.in_gesture() || opened.on_disk.as_ref() == Some(doc.pattern()) {
            return;
        }
        let pattern = doc.pattern().clone();
        match std::fs::write(&opened.path, pattern_doc::save(&pattern)) {
            Ok(()) => {
                opened.on_disk = Some(pattern);
                opened.saved_at = Some(SystemTime::now());
                opened.mtime = std::fs::metadata(&opened.path)
                    .and_then(|m| m.modified())
                    .ok();
            }
            Err(e) => self.toast = Some(format!("can't save {}: {e}", opened.name)),
        }
    }

    /// When the editor last wrote the open file.
    fn saved_at(&self) -> Option<SystemTime> {
        self.opened.as_ref().and_then(|o| o.saved_at)
    }

    /// Applies an editing key. Outside edit mode only `Esc` does anything,
    /// so play mode never changes the file.
    fn press(&mut self, key: Key) {
        let step = match key {
            Key::ToggleEdit => {
                self.editing = !self.editing && self.doc().is_some();
                return;
            }
            Key::Copy => return self.copy(),
            _ if !self.editing => return,
            Key::Undo => return self.run(Command::Undo),
            Key::Paste => return self.paste(),
            Key::Interpolate => return self.interpolate(),
            Key::Rest if self.selection().is_some() => {
                let selection = self.selection().unwrap_or(Selection::cell(self.cursor));
                return self.run(Command::Fill {
                    selection,
                    step: Step::Rest,
                });
            }
            Key::Piano(midi) => Step::Note {
                midi,
                volume: Some(self.step_volume),
            },
            Key::Rest => Step::Rest,
            Key::Tie => Step::Tie,
            Key::Insert | Key::Delete | Key::Transpose(_) | Key::SetEnd => {
                return self.press_in_place(key);
            }
        };
        let (track, row) = self.cursor;
        let len = self.track_len(track);
        if row >= len {
            self.toast = Some("past the track end: Ctrl+E sets the end".into());
            return;
        }
        self.run(Command::Set { track, row, step });
        self.cursor.1 = (row + self.edit_step).min(len - 1);
        self.clamp_cursor();
    }

    /// An editing key that leaves the cursor where it is. Transpose and
    /// set-end act over the selection when there is one, as one gesture
    /// (one undo).
    fn press_in_place(&mut self, key: Key) {
        let (track, row) = self.cursor;
        if let Some(selection) = self.selection() {
            let commands: Vec<Command> = match key {
                Key::Transpose(semitones) => (selection.first_track..=selection.last_track)
                    .flat_map(|track| {
                        (selection.first_row..=selection.last_row).map(move |row| {
                            Command::Transpose {
                                track,
                                row,
                                semitones,
                            }
                        })
                    })
                    .collect(),
                Key::SetEnd => (selection.first_track..=selection.last_track)
                    .map(|track| Command::SetEnd { track, row })
                    .collect(),
                _ => Vec::new(),
            };
            if !commands.is_empty() {
                self.run(Command::Begin);
                for command in commands {
                    self.run(command);
                }
                self.run(Command::End);
                return;
            }
        }
        let command = match key {
            Key::Insert => Command::Insert { track, row },
            Key::Delete => Command::Delete { track, row },
            Key::Transpose(semitones) => Command::Transpose {
                track,
                row,
                semitones,
            },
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

    /// Moves the cursor `tracks` tracks right and `rows` rows down;
    /// `extend` (Shift) as in [`State::move_cursor`].
    fn step_cursor(&mut self, tracks: isize, rows: isize, extend: bool) {
        let (track, row) = self.cursor;
        let cell = (
            track.saturating_add_signed(tracks),
            row.saturating_add_signed(rows),
        );
        self.move_cursor(cell, extend);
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
        if extend {
            self.anchor.get_or_insert(self.cursor);
        } else {
            self.anchor = None;
        }
        self.cursor = cell;
        self.clamp_cursor();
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
            Knob::Bpm => self.pattern().map(|p| p.bpm),
            Knob::StepsPerBeat => self.pattern().map(|p| p.steps_per_beat),
            Knob::EditStep => Some(self.edit_step as f32),
            Knob::DefaultVolume => Some(self.step_volume),
            Knob::StepVolume => self.cursor_volume(),
        }
    }

    /// Sets `knob` to `value` (already fitted): a saved option runs its
    /// command, the editor state just changes.
    fn set_knob(&mut self, knob: Knob, value: f32) {
        match knob {
            Knob::Bpm => self.run(Command::SetBpm(value)),
            Knob::StepsPerBeat => self.run(Command::SetStepsPerBeat(value)),
            Knob::EditStep => self.edit_step = value as usize,
            Knob::DefaultVolume => self.step_volume = value,
            Knob::StepVolume => {
                let (track, row) = self.cursor;
                self.run(Command::SetVolume {
                    track,
                    row,
                    volume: value,
                });
            }
        }
    }

    /// What the patch `name` plays at: its volume once loaded, else 1.
    fn patch_volume(&self, name: &str) -> f32 {
        self.patches.volume(name).unwrap_or(1.0)
    }

    /// The cursor note's step volume, or its patch's volume when it has
    /// none (what it plays at). `None` outside edit mode and on a rest, a
    /// tie or past the track's end: they have no step volume to set.
    fn cursor_volume(&self) -> Option<f32> {
        if !self.editing {
            return None;
        }
        let (track, row) = self.cursor;
        let track = self.pattern()?.tracks.get(track)?;
        match track.steps.get(row)? {
            Step::Note { volume, .. } => Some(volume.unwrap_or(self.patch_volume(&track.patch))),
            _ => None,
        }
    }

    /// Interpolates the selected notes' step volumes, one undo.
    fn interpolate(&mut self) {
        let Some(pattern) = self.pattern() else {
            return;
        };
        let commands = match self.selection() {
            Some(selection) => {
                pattern_doc::interpolate(pattern, selection, |name| self.patch_volume(name))
            }
            None => Vec::new(),
        };
        if commands.is_empty() {
            self.toast = Some("select two notes or more to interpolate".into());
        }
        for command in commands {
            self.run(command);
        }
    }

    /// Applies what the mouse did to a header knob. A drag of a saved
    /// option is one gesture: saved on release, one undo.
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
            Action::Turn { travel, fine, snap } => {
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
        let Ok(text) = std::fs::read_to_string(path) else {
            return Some(format!("patch `{}` is missing", track.patch));
        };
        let patch = match patch_doc::load(&text) {
            Ok(patch) => patch,
            Err(r) => return Some(format!("patch `{}` is read-only: {r}", track.patch)),
        };
        let id = audition::note_on(&patch_doc::PatchDoc {
            freq: super::pitch::midi_to_hz(midi as f32),
            ..patch
        });
        if patch.shape == crate::modulator::ModShape::Adsr {
            self.piano_voices.push((key, id));
        }
        None
    }

    fn selected_name(&self) -> Option<&str> {
        usize::try_from(self.active)
            .ok()
            .and_then(|i| self.names.get(i))
            .map(String::as_str)
    }

    /// Opens the picked file when the pick changed, or re-reads it when it
    /// changed on disk.
    fn sync_selection(&mut self) {
        let (Some(dir), Some(name)) = (self.dir.clone(), self.selected_name()) else {
            if self.opened.take().is_some() {
                self.stop();
            }
            return;
        };
        let path = dir.join(format!("{name}.lua"));
        let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        if let Some(o) = &self.opened
            && o.name == name
            && o.mtime == mtime
        {
            return;
        }
        let other_file = self.opened.as_ref().is_none_or(|o| o.name != name);
        let pattern = std::fs::read_to_string(&path)
            .map_err(|e| ReadOnly(format!("can't read it: {e}")))
            .and_then(|text| pattern_doc::load(&text));
        self.opened = Some(Opened {
            name: name.to_string(),
            path,
            mtime,
            on_disk: pattern.as_ref().ok().cloned(),
            saved_at: None,
            doc: pattern.map(Document::new),
        });
        if other_file || self.doc().is_none() {
            self.editing = false;
        }
        if other_file {
            self.stop();
            self.anchor = None;
            self.cursor = (0, 0);
            self.first_row = 0;
        }
        self.clamp_cursor();
    }

    fn rescan(&mut self) {
        let Some(dir) = &self.dir else { return };
        let selected = self.selected_name().map(str::to_string);
        self.names = file_names(dir);
        self.active = selected
            .and_then(|s| self.names.iter().position(|n| *n == s))
            .map_or(0, |i| i as i32);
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

    /// Starts the preview from row `from`, replacing one already playing.
    fn play(&mut self, from: usize) -> Option<String> {
        self.stop();
        if !self.can_play {
            return Some("no audio device".into());
        }
        let Some(opened) = &self.opened else {
            return Some("pick a pattern first".into());
        };
        let pattern = match &opened.doc {
            Ok(doc) => doc.pattern(),
            Err(_) => return Some("read-only pattern: see the reason".into()),
        };
        let Some(patches_dir) = &self.patches_dir else {
            return Some("no project".into());
        };
        match compile_preview(pattern, patches_dir) {
            Ok(compiled) => {
                let handle = crate::pattern_registry::compile_and_add(compiled);
                crate::pattern_registry::seek(handle, from);
                crate::pattern_registry::play(handle);
                self.playing = Some(handle);
                None
            }
            Err(msg) => Some(msg),
        }
    }

    /// Loops the selected rows (or the cursor's row) in the preview,
    /// replacing one already playing.
    fn play_loop(&mut self) -> Option<String> {
        let selection = self.selection().unwrap_or(Selection::cell(self.cursor));
        let rows = (selection.first_row, selection.last_row);
        let looped = self.pattern().map(|p| loop_rows(p, rows.0, rows.1));
        let msg = self.play_pattern(looped.as_ref(), 0);
        if self.playing.is_some() {
            self.loop_rows = Some(rows);
        }
        msg
    }

    /// Plays `pattern` (the open one, or a loop cut from it) from row
    /// `from`.
    fn play_pattern(&mut self, pattern: Option<&Pattern>, from: usize) -> Option<String> {
        self.stop();
        if !self.can_play {
            return Some("no audio device".into());
        }
        let Some(pattern) = pattern else {
            return Some("pick a pattern first".into());
        };
        let Some(patches_dir) = &self.patches_dir else {
            return Some("no project".into());
        };
        match compile_preview(pattern, patches_dir) {
            Ok(compiled) => {
                let handle = crate::pattern_registry::compile_and_add(compiled);
                crate::pattern_registry::seek(handle, from);
                crate::pattern_registry::play(handle);
                self.playing = Some(handle);
                None
            }
            Err(msg) => Some(msg),
        }
    }

    /// Stops the preview and releases its voices.
    fn stop(&mut self) {
        self.loop_rows = None;
        if let Some(p) = self.playing.take() {
            crate::pattern_registry::stop(p);
            engine().post(Event::StopOwner { owner: p.id() });
        }
    }

    /// The grid row playing in each track, while the preview plays.
    fn playhead(&self, track_len: usize, looping: bool) -> Option<usize> {
        let p = self.playing.as_ref()?;
        let step = crate::pattern_registry::current_step(*p);
        if let Some((first, last)) = self.loop_rows {
            let row = first + step % (last - first + 1);
            return (row < track_len).then_some(row);
        }
        if looping {
            Some(step % track_len.max(1))
        } else {
            (step < track_len).then_some(step)
        }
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

/// The pattern `Ctrl+Space` loops: rows `first..=last` of every track,
/// looping. A track that ends inside the rows rests through the rest.
fn loop_rows(pattern: &Pattern, first: usize, last: usize) -> Pattern {
    let mut looped = pattern.clone();
    looped.looping = true;
    for track in &mut looped.tracks {
        track.steps = (first..=last)
            .map(|row| track.steps.get(row).copied().unwrap_or(Step::Rest))
            .collect();
    }
    looped
}

fn track_lens(pattern: &Pattern) -> Vec<usize> {
    pattern.tracks.iter().map(|t| t.steps.len()).collect()
}

/// The engine pattern the preview plays: `pattern` with each track's
/// linked patch read from `patches_dir`, on the music bus. A link to a
/// patch that's missing or read-only is the reason it can't play.
fn compile_preview(
    pattern: &Pattern,
    patches_dir: &Path,
) -> Result<crate::pattern::Pattern, String> {
    if pattern.tracks.is_empty() {
        return Err("the pattern has no tracks yet".into());
    }
    let mut steps = BTreeMap::new();
    let mut patches: BTreeMap<String, PatchOpts> = BTreeMap::new();
    for track in &pattern.tracks {
        let path = patches_dir.join(format!("{}.lua", track.patch));
        let text = std::fs::read_to_string(&path)
            .map_err(|_| format!("can't play: patch `{}` is missing", track.patch))?;
        let patch = patch_doc::load(&text)
            .map_err(|r| format!("can't play: patch `{}` is read-only: {r}", track.patch))?;
        patches.insert(track.name.clone(), patch.to_opts());
        steps.insert(track.name.clone(), track.engine_steps());
    }
    crate::pattern::compile_multi_track_pattern_with_steps(
        &steps,
        pattern.bpm,
        pattern.steps_per_beat,
        &patches,
        pattern.looping,
        Bus::Music,
    )
    .map_err(|e| format!("can't play: {e}"))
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

/// A step volume as the grid's volume column shows it: `80` for 0.8.
fn grid_volume(volume: Option<f32>) -> String {
    match volume {
        Some(v) => format!("{:.0}", (v * 100.0).clamp(0.0, 100.0)),
        None => "--".into(),
    }
}

/// Advances the preview. Runs every frame, whichever tab shows, so a
/// pattern keeps time while it plays.
pub(super) fn tick(state: &mut State, dt: f32) {
    reload_patches(state);
    let Some(p) = &state.playing else { return };
    let (_, ended) = crate::pattern_registry::advance(dt);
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
    state.rescan_timer -= dt;
    if state.rescan_timer <= 0.0 {
        state.rescan_timer = RESCAN_SECS;
        state.rescan();
    }
    let n = state.names.len() as i32;
    if n > 0 {
        if rl.is_key_pressed(KeyboardKey::KEY_PAGE_UP) {
            state.active = (state.active - 1).rem_euclid(n);
        }
        if rl.is_key_pressed(KeyboardKey::KEY_PAGE_DOWN) {
            state.active = (state.active + 1).rem_euclid(n);
        }
    }
    state.sync_selection();
    // A knob's text box takes the keys while it's open.
    if state.entry.is_some() {
        return state.toast.take();
    }
    knob_input(rl, state);

    let ctrl = rl.is_key_down(KeyboardKey::KEY_LEFT_CONTROL)
        || rl.is_key_down(KeyboardKey::KEY_RIGHT_CONTROL);
    let shift =
        rl.is_key_down(KeyboardKey::KEY_LEFT_SHIFT) || rl.is_key_down(KeyboardKey::KEY_RIGHT_SHIFT);
    if rl.is_key_pressed(KeyboardKey::KEY_ESCAPE) {
        state.press(Key::ToggleEdit);
    }
    if ctrl && rl.is_key_pressed(KeyboardKey::KEY_Z) {
        state.press(Key::Undo);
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

/// The centre of header knob `i`.
fn knob_center(i: usize) -> Vector2 {
    Vector2::new(PANEL_X + 450.0 + i as f32 * 150.0, KNOB_Y)
}

/// The loop toggle, right of the header knobs.
fn loop_rect() -> Rectangle {
    let c = knob_center(Knob::HEADER.len());
    Rectangle::new(c.x - KNOB_RADIUS, KNOB_Y - 16.0, 80.0, 32.0)
}

/// The centre of the Step panel's step volume knob.
fn step_knob_center() -> Vector2 {
    Vector2::new(STEP_X + 24.0, TRACK_HEADER_Y + 56.0)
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

/// The piano (audition, and a note in edit mode), `<` / `>` for its
/// octave, `Backspace` for a rest and the backtick for a tie. Ctrl leaves
/// the keys to shortcuts (Ctrl+Z).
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
    if rl.is_key_pressed(KeyboardKey::KEY_COMMA) {
        state.piano.shift(-1);
    }
    if rl.is_key_pressed(KeyboardKey::KEY_PERIOD) {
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

/// The header's saved mark for a file written `secs` ago.
fn saved_mark(secs: u64) -> String {
    match secs {
        0..5 => "saved just now".into(),
        5..60 => format!("saved {secs}s ago"),
        60..3600 => format!("saved {}m ago", secs / 60),
        _ => format!("saved {}h ago", secs / 3600),
    }
}

/// Arrows move the cursor a step or a track; a click on a cell puts it
/// there. With Shift, either extends the selection.
fn cursor_input(rl: &RaylibHandle, state: &mut State, ctrl: bool, shift: bool) {
    let Some(lens) = state.pattern().map(track_lens) else {
        return;
    };
    if lens.is_empty() {
        return;
    }
    let pressed = |key| rl.is_key_pressed(key) || rl.is_key_pressed_repeat(key);
    let arrow = |key, delta: isize| if pressed(key) { delta } else { 0 };
    let tracks = arrow(KeyboardKey::KEY_RIGHT, 1) + arrow(KeyboardKey::KEY_LEFT, -1);
    let rows = arrow(KeyboardKey::KEY_DOWN, 1) + arrow(KeyboardKey::KEY_UP, -1);
    if ctrl {
        // Ctrl+Left/Right transpose by a semitone, Ctrl+Up/Down by an octave.
        let semitones = tracks as i32 - rows as i32 * 12;
        if semitones != 0 {
            state.press(Key::Transpose(semitones));
        }
    } else if (tracks, rows) != (0, 0) {
        state.step_cursor(tracks, rows, shift);
    }
    if rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT)
        && let Some(cell) = GRID.cell_at(rl.get_mouse_position(), state.first_row, &lens)
        && cell != state.cursor
    {
        state.move_cursor(cell, shift);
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

/// The rows the grid shows: down to the longest track's end, or the cursor
/// when it sits past every track's end.
fn grid_rows(lens: &[usize], cursor_row: usize) -> usize {
    lens.iter().copied().max().unwrap_or(0).max(cursor_row + 1)
}

/// Opens a pattern picked with the mouse during [`draw`].
pub(super) fn after_draw(state: &mut State) {
    state.sync_selection();
}

pub(super) fn draw(d: &mut RaylibDrawHandle, font: &Font, state: &mut State) {
    d.gui_panel(
        Rectangle::new(PANEL_X, PANEL_Y, PANEL_W, PANEL_H),
        "Patterns",
    );
    let x = PANEL_X + 10.0;
    if state.dir.is_none() {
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
    if state.names.is_empty() {
        text(
            d,
            font,
            "no patterns yet: pattern files live in patterns/*.lua",
            x,
            HEADER_Y,
            theme::TEXT_MUTED,
        );
        return;
    }

    draw_header(d, font, state);

    let Some(opened) = &state.opened else { return };
    match &opened.doc {
        Err(reason) => {
            let y = TRACK_HEADER_Y;
            text(
                d,
                font,
                "read-only: this file isn't plain pattern data.",
                x,
                y,
                theme::DANGER,
            );
            text(d, font, &reason.0, x, y + 26.0, theme::DANGER);
        }
        Ok(doc) if doc.pattern().tracks.is_empty() => {
            text(
                d,
                font,
                "this pattern has no tracks yet",
                x,
                TRACK_HEADER_Y,
                theme::TEXT_MUTED,
            );
        }
        Ok(doc) => {
            let pattern = doc.pattern().clone();
            draw_grid(d, font, state, &pattern);
            draw_step_panel(d, font, state, &pattern);
        }
    }

    let hint = match (state.editing, state.can_play) {
        (true, _) => {
            "esc: play  bksp: rest  `: tie  enter: ins  del: del  ctrl+arrows: transpose  ctrl+e: end  ctrl+c/v: copy/paste  ctrl+i: interp  ctrl+z: undo"
        }
        (false, true) => {
            "esc: edit   shift+arrows: select   space: play/stop   shift+space: from cursor   ctrl+space: loop selection"
        }
        (false, false) => "esc: edit   arrows/click: cursor   PgUp/Dn: pattern   (no audio)",
    };
    text(d, font, hint, x, HINT_Y, theme::TEXT_MUTED);
}

fn text(d: &mut RaylibDrawHandle, font: &Font, s: &str, x: f32, y: f32, color: Color) {
    d.draw_text_ex(font, s, Vector2::new(x, y), SMALL, 0.0, color);
}

/// The picker, the saved mark, the PLAY/EDIT badge, the piano's octave and
/// the header encoders and the loop toggle.
fn draw_header(d: &mut RaylibDrawHandle, font: &Font, state: &mut State) {
    let x = PANEL_X + 10.0;
    d.gui_combo_box(
        Rectangle::new(x, HEADER_Y + 14.0, 220.0, 32.0),
        &state.names.join(";"),
        &mut state.active,
    );
    let Some(opened) = &state.opened else { return };
    let (mark, color) = match &opened.doc {
        Err(_) => ("read-only".to_string(), theme::DANGER),
        Ok(doc) if opened.on_disk.as_ref() == Some(doc.pattern()) => {
            let mark = match state.saved_at().and_then(|t| t.elapsed().ok()) {
                Some(age) => saved_mark(age.as_secs()),
                None => "saved".to_string(),
            };
            (mark, theme::TEXT_DIM)
        }
        Ok(_) => ("unsaved".to_string(), theme::DANGER),
    };
    text(d, font, &mark, x + 232.0, HEADER_Y + 4.0, color);
    // The mode badge: EDIT in red, PLAY lit while the preview plays.
    let (badge_text, fill, ink) = if state.editing {
        ("EDIT", theme::DANGER, theme::ON_ACCENT)
    } else if state.playing.is_some() {
        ("PLAY", theme::ACCENT, theme::ON_ACCENT)
    } else {
        ("PLAY", theme::SURFACE_HIGH, theme::TEXT_DIM)
    };
    let badge = Rectangle::new(x + 232.0, HEADER_Y + 28.0, 60.0, 28.0);
    d.draw_rectangle_rec(badge, fill);
    text(d, font, badge_text, badge.x + 8.0, badge.y + 2.0, ink);
    text(
        d,
        font,
        &format!("oct {}", state.piano.octave()),
        x + 304.0,
        HEADER_Y + 30.0,
        theme::TEXT_DIM,
    );
    let Some(pattern_looping) = state.pattern().map(|p| p.looping) else {
        return;
    };
    for (i, knob) in Knob::HEADER.into_iter().enumerate() {
        let Some(value) = state.knob_value(knob) else {
            continue;
        };
        let center = knob_center(i);
        let n = knob.scale().to_n(value);
        let selected = state.knobs.dragging() == Some(knob);
        encoder::draw(d, center, KNOB_RADIUS, n, theme::ACCENT, true, selected);
        let kx = center.x + 26.0;
        text(d, font, knob.label(), kx, KNOB_Y - 24.0, theme::TEXT_MUTED);
        text(d, font, &knob.format(value), kx, KNOB_Y - 2.0, theme::TEXT);
    }
    let mut on = pattern_looping;
    d.gui_toggle(loop_rect(), "LOOP", &mut on);
    if on != pattern_looping {
        state.toggle_loop();
    }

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
    d.draw_rectangle_lines_ex(
        Rectangle::new(GRID.origin.x, GRID.origin.y, grid_w, grid_h),
        border_w,
        border,
    );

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
        // Header: number and name, then the linked patch.
        let header = Rectangle::new(col_x, TRACK_HEADER_Y, GRID.col_w - 4.0, TRACK_HEADER_H);
        d.draw_rectangle_rec(header, theme::SURFACE_HIGH);
        text(
            d,
            font,
            &clip(&format!("{} {}", t + 1, track.name), 9),
            col_x + 4.0,
            TRACK_HEADER_Y + 2.0,
            theme::TEXT,
        );
        let broken = state.patches.error(&track.patch).is_some();
        let (patch, color) = if broken {
            (format!("!{}", track.patch), theme::DANGER)
        } else {
            (track.patch.clone(), theme::TEXT_DIM)
        };
        text(
            d,
            font,
            &clip(&patch, 9),
            col_x + 4.0,
            TRACK_HEADER_Y + 24.0,
            color,
        );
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
            if state.cursor == (t, row) {
                d.draw_rectangle_lines_ex(r, 2.0, cursor);
            }
            let Some(step) = track.steps.get(row) else {
                continue;
            };
            draw_step(d, font, *step, r);
        }
    }
}

/// One cell: the note column, then the volume column.
fn draw_step(d: &mut RaylibDrawHandle, font: &Font, step: Step, r: Rectangle) {
    let note_x = r.x + 8.0;
    let mid_y = r.y + r.height / 2.0;
    match step {
        Step::Note { midi, volume } => {
            text(d, font, &grid_note(midi), note_x, r.y, theme::TEXT);
            text(
                d,
                font,
                &grid_volume(volume),
                r.x + 60.0,
                r.y,
                theme::TEXT_DIM,
            );
        }
        // A dim `···`.
        Step::Rest => {
            for i in 0..3 {
                d.draw_rectangle_rec(
                    Rectangle::new(note_x + 4.0 + i as f32 * 10.0, mid_y, 2.0, 2.0),
                    theme::TEXT_MUTED,
                );
            }
        }
        // A `│` through the cell: the note before holds.
        Step::Tie => {
            d.draw_line_ex(
                Vector2::new(note_x + 16.0, r.y),
                Vector2::new(note_x + 16.0, r.y + r.height),
                2.0,
                theme::TEXT_DIM,
            );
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
    let (what, volume) = match step {
        Some(Step::Note { midi, volume }) => (pattern_doc::note_name(midi), volume),
        Some(Step::Rest) => ("rest".to_string(), None),
        Some(Step::Tie) => ("tie".to_string(), None),
        None => ("-".to_string(), None),
    };
    // The encoder turns in edit mode over a note; it shows what the note
    // plays at (its patch's volume until it gets a step volume).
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
    let vol = match (step, volume) {
        (Some(Step::Note { .. }), Some(v)) => format!("step vol {}", knob.format(v)),
        (Some(Step::Note { .. }), None) => "step vol --".to_string(),
        _ => "no step volume".to_string(),
    };
    text(d, font, &vol, x + 56.0, y + 12.0, theme::TEXT_DIM);
    y += 64.0;
    for line in [
        format!("track {} {}", t + 1, track.name),
        format!("row {row:02} of {}", track.steps.len()),
        what,
    ] {
        text(d, font, &clip(&line, 18), x, y, theme::TEXT_DIM);
        y += 26.0;
    }
}

/// `s` cut to `max` characters.
fn clip(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn the_volume_column_shows_hundredths_or_dashes() {
        assert_eq!(grid_volume(Some(0.8)), "80");
        assert_eq!(grid_volume(Some(0.05)), "5");
        assert_eq!(grid_volume(Some(1.0)), "100");
        assert_eq!(grid_volume(None), "--");
    }

    const PATTERN: &str = r#"return {
  tracks = { lead = "C4, -, E4, &", bass = "C2" },
  opts = { bpm = 100, patches = { lead = require("patches.lead"), bass = require("patches.bass") } },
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
        for key in [Key::Piano(64), Key::Rest, Key::Tie] {
            state.press(key);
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
                volume: Some(1.0)
            }
        );
        assert_eq!(state.cursor, (0, 1));
        // Autosaved: the file holds the edit.
        assert_eq!(
            pattern_doc::load(&on_disk(&dir)).unwrap(),
            *state.pattern().unwrap()
        );
        assert!(state.saved_at().is_some());
    }

    #[test]
    fn backspace_writes_a_rest_and_backtick_a_tie() {
        let (_dir, mut state) = opened("rest-tie", PATTERN);
        state.press(Key::ToggleEdit);
        state.press(Key::Rest);
        state.press(Key::Tie);
        assert_eq!(steps(&state, 0)[..2], [Step::Rest, Step::Tie]);
        assert_eq!(state.cursor, (0, 2));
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
        assert_eq!(steps(&state, 0)[1], Step::Rest);
        assert_eq!(
            steps(&state, 0)[0],
            Step::Note {
                midi: 64,
                volume: Some(1.0)
            }
        );
        assert_eq!(
            pattern_doc::load(&on_disk(&dir)).unwrap(),
            *state.pattern().unwrap()
        );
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
        state.press(Key::Rest);
        assert_eq!(on_disk(&dir), "return { tracks = 1 + 1 }");
    }

    fn note(midi: i32) -> Step {
        Step::Note { midi, volume: None }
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
            [note(60), Step::Tie, Step::Rest, note(64)]
        );
        assert_eq!(state.cursor, (0, 1));
        state.press(Key::Delete);
        state.press(Key::Delete);
        assert_eq!(
            steps(&state, 0),
            [note(60), note(64), Step::Rest, Step::Rest]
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
        state.press(Key::Transpose(1));
        state.press(Key::Transpose(12));
        assert_eq!(steps(&state, 0)[0], note(73));
        assert_eq!(state.cursor, (0, 0));
        state.press(Key::Undo);
        assert_eq!(steps(&state, 0)[0], note(61));
    }

    #[test]
    fn ctrl_e_sets_the_track_end_at_the_cursor_row() {
        let (dir, mut state) = opened("set-end", PATTERN);
        state.press(Key::ToggleEdit);
        state.cursor = (1, 0);
        state.step_cursor(0, 2, false);
        assert_eq!(state.cursor, (1, 2), "the cursor goes past a track's end");
        state.press(Key::SetEnd);
        assert_eq!(steps(&state, 1), [note(36), Step::Rest, Step::Rest]);
        state.cursor = (0, 1);
        state.press(Key::SetEnd);
        assert_eq!(steps(&state, 0), [note(60), Step::Rest]);
        state.press(Key::Undo);
        assert_eq!(steps(&state, 0).len(), 4);
        assert_eq!(
            pattern_doc::load(&on_disk(&dir)).unwrap(),
            *state.pattern().unwrap()
        );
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
                volume: Some(1.0)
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
                volume: Some(0.5)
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
        assert!(state.saved_at().is_none());
        // Nothing to undo either.
        state.press(Key::ToggleEdit);
        state.press(Key::Undo);
        assert_eq!(on_disk(&dir), PATTERN);
    }

    #[test]
    fn a_bpm_drag_saves_once_and_one_undo_takes_it_back() {
        let (dir, mut state) = opened("bpm-drag", PATTERN);
        state.knob(Knob::Bpm, Action::Begin);
        // 100 bpm is 0.3 of the 40-240 sweep; a tenth more is 120.
        state.knob(Knob::Bpm, wheel(2.0, false));
        assert_eq!(on_disk(&dir), PATTERN, "not saved mid-drag");
        state.knob(Knob::Bpm, wheel(3.0, false));
        state.knob(Knob::Bpm, Action::End);
        assert_eq!(state.pattern().unwrap().bpm, 120.0);
        let saved = pattern_doc::load(&on_disk(&dir)).unwrap();
        assert_eq!(saved.bpm, 120.0);
        state.press(Key::ToggleEdit);
        state.press(Key::Undo);
        assert_eq!(pattern_doc::load(&on_disk(&dir)).unwrap().bpm, 100.0);
    }

    #[test]
    fn steps_per_beat_snaps_with_shift_and_saves() {
        let (dir, mut state) = opened("spb", PATTERN);
        state.knob(Knob::StepsPerBeat, wheel(1.0, false));
        assert_eq!(state.pattern().unwrap().steps_per_beat, 4.14);
        state.knob(Knob::StepsPerBeat, wheel(1.0, true));
        assert_eq!(state.pattern().unwrap().steps_per_beat, 4.0);
        state.type_knob(Knob::StepsPerBeat, "2.5");
        assert!(on_disk(&dir).contains("steps_per_beat = 2.5,"));
        state.type_knob(Knob::StepsPerBeat, "0");
        assert!(state.toast.is_some(), "a non-positive value is refused");
        assert!(on_disk(&dir).contains("steps_per_beat = 2.5,"));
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
        };
        let e4 = Step::Note {
            midi: 64,
            volume: None,
        };
        // Rows 0-2 land on rows 1-3; the third is clipped at the track's end.
        assert_eq!(steps(&state, 0), [c4, c4, Step::Rest, e4]);
        assert_eq!(
            pattern_doc::load(&on_disk(&dir)).unwrap(),
            *state.pattern().unwrap()
        );
        state.press(Key::Undo);
        assert_eq!(steps(&state, 0), [c4, Step::Rest, e4, Step::Tie]);
    }

    #[test]
    fn backspace_over_a_selection_writes_rests_across_it() {
        let (_dir, mut state) = opened("clear", PATTERN);
        state.press(Key::ToggleEdit);
        state.move_cursor((0, 2), false);
        state.move_cursor((0, 3), true);
        state.press(Key::Rest);
        assert_eq!(steps(&state, 0)[2..], [Step::Rest, Step::Rest]);
        assert_eq!(state.cursor, (0, 3), "the cursor stays");
        assert_eq!(
            steps(&state, 1),
            [Step::Note {
                midi: 36,
                volume: None
            }]
        );
        assert!(state.selection().is_some(), "the selection stays");
    }

    #[test]
    fn ctrl_arrows_transpose_every_selected_note_as_one_undo() {
        let (dir, mut state) = opened("transpose-selection", PATTERN);
        state.press(Key::ToggleEdit);
        state.move_cursor((1, 3), true);
        state.press(Key::Transpose(2));
        let n = |midi| Step::Note { midi, volume: None };
        // Rests, ties and rows past bass's end stay as they are.
        assert_eq!(steps(&state, 0), [n(62), Step::Rest, n(66), Step::Tie]);
        assert_eq!(steps(&state, 1), [n(38)]);
        assert_eq!(
            pattern_doc::load(&on_disk(&dir)).unwrap(),
            *state.pattern().unwrap()
        );
        state.press(Key::Undo);
        assert_eq!(steps(&state, 0), [n(60), Step::Rest, n(64), Step::Tie]);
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
        assert_eq!(steps(&state, 1), [Step::Rest], "no track grows");
    }

    #[test]
    fn a_selection_loop_plays_only_its_rows() {
        let pattern = pattern_doc::load(PATTERN).unwrap();
        let looped = loop_rows(&pattern, 1, 2);
        assert!(looped.looping);
        let e4 = Step::Note {
            midi: 64,
            volume: None,
        };
        assert_eq!(looped.tracks[0].steps, [Step::Rest, e4]);
        // bass ends before row 1: it rests through the loop.
        assert_eq!(looped.tracks[1].steps, [Step::Rest, Step::Rest]);
        assert_eq!(looped.tracks[1].patch, "bass");
    }

    #[test]
    fn the_saved_mark_says_how_long_ago_the_file_was_written() {
        assert_eq!(saved_mark(0), "saved just now");
        assert_eq!(saved_mark(4), "saved just now");
        assert_eq!(saved_mark(12), "saved 12s ago");
        assert_eq!(saved_mark(150), "saved 2m ago");
        assert_eq!(saved_mark(7300), "saved 2h ago");
    }

    /// A project with `patterns/song.lua` (one `lead` track) and its patch.
    fn song_project(tag: &str) -> TempDir {
        let dir = TempDir::new(tag);
        std::fs::create_dir_all(dir.0.join("patterns")).unwrap();
        std::fs::create_dir_all(dir.0.join("patches")).unwrap();
        std::fs::write(
            dir.0.join("patterns/song.lua"),
            r#"return {
  tracks = { lead = "C4, E4, G4, C5" },
  opts = { bpm = 120, patches = { lead = require("patches.lead") } },
}"#,
        )
        .unwrap();
        std::fs::write(dir.0.join("patches/lead.lua"), "return { volume = 0.25 }").unwrap();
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
        let _guard = crate::audio_engine::ENGINE_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = song_project("reload");
        let mut state = State::new(Some(&dir.0), true);
        assert_eq!(state.play(0), None);
        tick(&mut state, 0.1);
        assert_eq!(playing_lead_volume(&state), Some(0.25));

        std::fs::write(dir.0.join("patches/lead.lua"), "return { volume = 0.5 }").unwrap();
        tick(&mut state, 0.1);
        assert!(state.playing.is_some(), "playback carries on");
        assert_eq!(playing_lead_volume(&state), Some(0.5));
        assert_eq!(state.patches.error("lead"), None);

        state.stop();
        crate::pattern_registry::stop_all();
    }

    #[test]
    fn a_patch_that_stops_loading_is_an_error_until_it_is_fixed() {
        let _guard = crate::audio_engine::ENGINE_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = song_project("broken");
        let mut state = State::new(Some(&dir.0), true);
        assert_eq!(state.play(0), None);
        tick(&mut state, 0.1);

        let lead = dir.0.join("patches/lead.lua");
        std::fs::remove_file(&lead).unwrap();
        tick(&mut state, 0.1);
        assert_eq!(state.patches.error("lead"), Some("missing"));
        assert!(state.playing.is_some(), "playback carries on");
        assert_eq!(
            playing_lead_volume(&state),
            Some(0.25),
            "with the last good patch"
        );

        std::fs::write(&lead, "return { volume = 2 * 0.5 }").unwrap();
        tick(&mut state, 0.1);
        assert_eq!(
            state.patches.error("lead"),
            Some("read-only: `*` on line 1 isn't plain data")
        );

        std::fs::write(&lead, "return { volume = 0.75 }").unwrap();
        tick(&mut state, 0.1);
        assert_eq!(state.patches.error("lead"), None);
        assert_eq!(playing_lead_volume(&state), Some(0.75));

        state.stop();
        crate::pattern_registry::stop_all();
    }

    #[test]
    fn a_missing_or_read_only_patch_is_why_the_preview_cant_play() {
        let dir = TempDir::new("missing");
        std::fs::write(dir.0.join("lead.lua"), "return { volume = 0.25 }").unwrap();
        let pattern = pattern_doc::load(PATTERN).unwrap();
        assert_eq!(
            compile_preview(&pattern, &dir.0).unwrap_err(),
            "can't play: patch `bass` is missing"
        );
        std::fs::write(dir.0.join("bass.lua"), "return { volume = 2 * 0.5 }").unwrap();
        assert_eq!(
            compile_preview(&pattern, &dir.0).unwrap_err(),
            "can't play: patch `bass` is read-only: `*` on line 1 isn't plain data"
        );
    }

    /// Three notes and a tie on `lead`, none with a step volume.
    const RAMP: &str = r#"return {
  tracks = { lead = "C4, E4, G4, &" },
  opts = { patches = { lead = require("patches.lead") } },
}"#;

    fn volume(state: &State, row: usize) -> Option<f32> {
        match steps(state, 0)[row] {
            Step::Note { volume, .. } => volume,
            _ => panic!("row {row} isn't a note"),
        }
    }

    #[test]
    fn the_step_volume_encoder_sets_the_cursor_notes_volume() {
        let (dir, mut state) = opened("step-vol", RAMP);
        // Play mode leaves it alone.
        assert_eq!(state.knob_value(Knob::StepVolume), None);
        state.press(Key::ToggleEdit);
        // A note without one starts from its patch's volume.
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
    fn rests_and_ties_have_no_step_volume_encoder() {
        let (dir, mut state) = opened("step-vol-tie", RAMP);
        state.press(Key::ToggleEdit);
        state.move_cursor((0, 3), false);
        assert_eq!(state.knob_value(Knob::StepVolume), None);
        state.type_knob(Knob::StepVolume, "0.5");
        assert_eq!(on_disk(&dir), RAMP);
    }

    #[test]
    fn ctrl_i_interpolates_the_selected_notes_as_one_undo() {
        let (_dir, mut state) = opened("interpolate", RAMP);
        state.press(Key::ToggleEdit);
        state.type_knob(Knob::StepVolume, "0.2");
        state.move_cursor((0, 2), false);
        state.type_knob(Knob::StepVolume, "0.6");
        // Rows 0-3: the tie at the end is skipped.
        state.move_cursor((0, 0), false);
        state.move_cursor((0, 3), true);
        state.press(Key::Interpolate);
        assert_eq!(volume(&state, 1), Some(0.4));
        state.press(Key::Undo);
        assert_eq!(volume(&state, 1), None);
        assert_eq!(volume(&state, 2), Some(0.6));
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
