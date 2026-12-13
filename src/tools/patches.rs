//! Patches tab: lists the project's patch files (`patches/*.lua`), opens
//! the selected one as a [`Document`] and edits it in layout B: one
//! display-only screen (wave, envelope, pitch curve and the live output
//! trace, each in its field's colour) over four encoders whose fields the
//! current [`Bank`] picks ([`patch_banks`]), and a bottom strip with the
//! bank buttons, waveform icons and the AHD / ADSR / DRUM toggle. Tab
//! cycles banks, F1–F4 select an encoder, the arrows turn it. Input becomes
//! document [`Command`]s; each finished change is saved to the file and
//! played. Space plays the patch; PageUp / PageDown pick the file.
//! A file that isn't plain patch data opens read-only with its reason. Ctrl+R
//! renames the selected patch file and rewrites the pattern files that
//! link it ([`patch_rename`]). The two-octave [`piano`] plays the patch at
//! any note without changing its `freq`; an ADSR note sustains while its
//! key is held.
//!
//! Starting points ([`patch_presets`]): the preset picker left of the
//! encoders sets the open patch to a category preset, and New saves a new
//! patch from it at once under an automatic name (`jump_1`). Randomize and
//! Mutate, right of the encoders, roll the unlocked fields; the padlock
//! over each encoder (or L for the selected one) and the one on the wave
//! drawing lock a field against them.

use super::audition;
use super::encoder::{self, Action, Encoders, Entry, TextEntry, geometry};
use super::patch_banks::{self, Bank, Element, Selection};
use super::patch_doc::{self, Command, Document, Field, Lock, PatchDoc, ReadOnly};
use super::patch_presets::{self, Preset};
use super::patch_rename;
use super::piano::{self, Piano};
use super::pitch;
use super::scope;
use super::{HINT_Y, PANEL_H, PANEL_W, PANEL_X, PANEL_Y};
use crate::modulator::ModShape;
use crate::synth::Waveform;
use crate::tools::theme;
use sola_raylib::prelude::*;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// How often the file list is re-read, so patches added or removed outside
/// the tools window show up.
const RESCAN_SECS: f32 = 1.0;

/// How long the wheel must rest before the turned patch plays.
const WHEEL_PLAY_SECS: f32 = 0.25;

/// How long a sustained voice played after an edit holds before release.
const AUTO_RELEASE_SECS: f32 = 0.4;

/// How long a turned field's name and value stay on the screen.
const VALUE_SECS: f32 = 1.0;

/// The editing area right of the file list: the screen, the encoders
/// under it and the bottom strip.
const EDIT_X: f32 = 430.0;
const EDIT_W: f32 = 810.0;
const ROW_Y: f32 = PANEL_Y + 70.0;
const SCREEN: Rectangle = Rectangle {
    x: EDIT_X,
    y: ROW_Y + 34.0,
    width: EDIT_W,
    height: 290.0,
};
const WAVE_BOX: Rectangle = Rectangle {
    x: SCREEN.x + 16.0,
    y: SCREEN.y + 40.0,
    width: 240.0,
    height: 90.0,
};
const PITCH_BOX: Rectangle = Rectangle {
    x: WAVE_BOX.x,
    y: WAVE_BOX.y + WAVE_BOX.height + 16.0,
    width: WAVE_BOX.width,
    height: 70.0,
};
const ENV_BOX: Rectangle = Rectangle {
    x: WAVE_BOX.x + WAVE_BOX.width + 24.0,
    y: WAVE_BOX.y,
    width: SCREEN.x + SCREEN.width - 16.0 - (WAVE_BOX.x + WAVE_BOX.width + 24.0),
    height: PITCH_BOX.y + PITCH_BOX.height - WAVE_BOX.y,
};
const TRACE_BOX: Rectangle = Rectangle {
    x: WAVE_BOX.x,
    y: PITCH_BOX.y + PITCH_BOX.height + 14.0,
    width: SCREEN.width - 32.0,
    height: SCREEN.y + SCREEN.height - 12.0 - (PITCH_BOX.y + PITCH_BOX.height + 14.0),
};
const KNOB_RADIUS: f32 = 34.0;
const KNOB_PITCH: f32 = 160.0;
const KNOB_Y: f32 = SCREEN.y + SCREEN.height + 58.0;
const STRIP_Y: f32 = KNOB_Y + KNOB_RADIUS + 42.0;
const STRIP_H: f32 = 36.0;
/// The starting-point controls either side of the encoders: the preset
/// picker and New on the left, Randomize and Mutate on the right.
const SIDE_W: f32 = 120.0;
const SIDE_H: f32 = 32.0;
const SIDE_TOP: f32 = KNOB_Y - SIDE_H - 4.0;
const SIDE_BOTTOM: f32 = KNOB_Y + 4.0;
/// A padlock button's size; one sits over each encoder and one right of the
/// wave drawing.
const LOCK_SIZE: f32 = 22.0;

/// The selected patch file as last read from disk.
struct Opened {
    name: String,
    path: PathBuf,
    mtime: Option<SystemTime>,
    doc: Result<Document, ReadOnly>,
    /// The patch as last written to the file.
    on_disk: PatchDoc,
}

pub(super) struct State {
    dir: Option<PathBuf>,
    names: Vec<String>,
    scroll: i32,
    active: i32,
    focus: i32,
    opened: Option<Opened>,
    /// The voice Space started, released when Space comes up (ADSR).
    held_voice: Option<u32>,
    can_play: bool,
    rescan_timer: f32,
    encoders: Encoders<Field>,
    /// The bank showing and the selected encoder (drawn with a ring).
    banks: Selection,
    /// The field last turned and how long its value stays on the screen.
    shown: Option<(Field, f32)>,
    /// Whether an arrow-key turn (one gesture while arrows are held) is
    /// open.
    arrow_turning: bool,
    /// The open text box, if a double-click opened one.
    entry: Option<TextEntry<Field>>,
    /// The patch when the current drag began, to tell if it changed.
    pressed: Option<PatchDoc>,
    /// Counts down after a wheel turn; the patch plays at zero.
    wheel_play: Option<f32>,
    /// Commands from raygui controls, run after the frame's draw.
    pending: Vec<Command>,
    /// A message for the next frame's toast.
    toast: Option<String>,
    /// Counts down to releasing a sustained voice an edit played.
    auto_release: Option<f32>,
    /// The new name being typed after Ctrl+R, while a rename is in progress.
    renaming: Option<String>,
    piano: Piano,
    /// Sustained (ADSR) voices the piano keys started, by key, released
    /// when the key comes up.
    piano_voices: Vec<(KeyboardKey, u32)>,
    /// The preset picker's choice, an index into [`Preset::ALL`].
    preset: i32,
    /// Whether New was clicked this frame.
    new_patch: bool,
    /// Mixed into each Randomize / Mutate seed so two clicks in the same
    /// clock tick still differ.
    rolls: u32,
}

impl State {
    /// `project_dir` is the project root; patch files live in its
    /// `patches/` folder. `can_play` is false without an audio device.
    pub fn new(project_dir: Option<&Path>, can_play: bool) -> Self {
        let dir = project_dir.map(|d| d.join("patches"));
        let names = dir.as_deref().map(patch_names).unwrap_or_default();
        Self {
            dir,
            names,
            scroll: 0,
            active: -1,
            focus: -1,
            opened: None,
            held_voice: None,
            can_play,
            rescan_timer: RESCAN_SECS,
            encoders: Encoders::new(),
            banks: Selection::new(),
            shown: None,
            arrow_turning: false,
            entry: None,
            pressed: None,
            wheel_play: None,
            pending: Vec::new(),
            toast: None,
            auto_release: None,
            renaming: None,
            piano: Piano::new(),
            piano_voices: Vec::new(),
            preset: 0,
            new_patch: false,
            rolls: 0,
        }
    }

    /// A seed for the next Randomize or Mutate.
    fn next_seed(&mut self) -> u32 {
        self.rolls = self.rolls.wrapping_add(1);
        let clock = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos() ^ d.as_secs() as u32);
        clock ^ self.rolls.wrapping_mul(0x9e37_79b9)
    }

    fn picked_preset(&self) -> Preset {
        Preset::ALL[(self.preset.max(0) as usize).min(Preset::ALL.len() - 1)]
    }

    /// Saves a new patch from the picked preset under the next free
    /// `<preset>_<n>` name, selects it and plays it.
    fn create_patch(&mut self) -> String {
        let Some(dir) = self.dir.clone() else {
            return "no project: nowhere to save a patch".into();
        };
        let preset = self.picked_preset();
        self.rescan();
        let name = patch_presets::new_patch_name(preset.name(), &self.names);
        let path = dir.join(format!("{name}.lua"));
        let written = std::fs::create_dir_all(&dir).and_then(|()| {
            use std::io::Write;
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)?
                .write_all(patch_doc::save(&preset.patch()).as_bytes())
        });
        if let Err(e) = written {
            return format!("can't save {name}: {e}");
        }
        self.rescan();
        self.active = self
            .names
            .iter()
            .position(|n| *n == name)
            .map_or(-1, |i| i as i32);
        self.sync_selection();
        play_change(self).unwrap_or_else(|| format!("new patch {name}"))
    }

    /// True while a rename or an encoder value is being typed: the tools
    /// window then leaves letter and number keys (and Escape) to this tab.
    pub(super) fn is_typing(&self) -> bool {
        self.renaming.is_some() || self.entry.is_some()
    }

    fn doc(&self) -> Option<&Document> {
        self.opened.as_ref().and_then(|o| o.doc.as_ref().ok())
    }

    /// Runs `command` on the open document and writes the file once no
    /// gesture is open and the patch differs from it. Returns whether the
    /// patch changed.
    fn run(&mut self, command: Command) -> bool {
        let Some(opened) = self.opened.as_mut() else {
            return false;
        };
        let Ok(doc) = opened.doc.as_mut() else {
            return false;
        };
        let before = *doc.patch();
        *doc = patch_doc::apply(doc.clone(), command);
        let patch = *doc.patch();
        if !doc.in_gesture() && patch != opened.on_disk {
            match std::fs::write(&opened.path, patch_doc::save(&patch)) {
                Ok(()) => {
                    opened.on_disk = patch;
                    opened.mtime = std::fs::metadata(&opened.path)
                        .and_then(|m| m.modified())
                        .ok();
                }
                Err(e) => self.toast = Some(format!("can't save {}: {e}", opened.name)),
            }
        }
        patch != before
    }

    /// Runs a one-shot command (a click, a key) and plays the result if it
    /// changed the patch.
    fn run_and_play(&mut self, command: Command) {
        if self.run(command)
            && let Some(msg) = play_change(self)
        {
            self.toast = Some(msg);
        }
    }

    fn selected_name(&self) -> Option<&str> {
        usize::try_from(self.active)
            .ok()
            .and_then(|i| self.names.get(i))
            .map(String::as_str)
    }

    /// Opens the selected file when the selection changed, or re-reads it
    /// when it changed on disk.
    fn sync_selection(&mut self) {
        let (Some(dir), Some(name)) = (self.dir.clone(), self.selected_name()) else {
            self.opened = None;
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
        let patch = std::fs::read_to_string(&path)
            .map_err(|e| ReadOnly(format!("can't read it: {e}")))
            .and_then(|text| patch_doc::load(&text));
        self.opened = Some(Opened {
            name: name.to_string(),
            mtime,
            on_disk: patch.clone().unwrap_or_default(),
            doc: patch.map(Document::new),
            path,
        });
        // A new document: no gesture or text box carries over.
        self.encoders = Encoders::new();
        self.entry = None;
        self.pressed = None;
        self.wheel_play = None;
        self.arrow_turning = false;
        self.shown = None;
    }

    fn rescan(&mut self) {
        let Some(dir) = &self.dir else { return };
        let selected = self.selected_name().map(str::to_string);
        self.names = patch_names(dir);
        self.active = selected
            .and_then(|s| self.names.iter().position(|n| *n == s))
            .map_or(-1, |i| i as i32);
    }
}

/// The patch names (file stems) of every `*.lua` file in `dir`, sorted.
/// A missing folder has none.
fn patch_names(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "lua"))
        .filter_map(|p| p.file_stem().and_then(|s| s.to_str()).map(str::to_string))
        .collect();
    names.sort();
    names
}

pub(super) fn handle_input(rl: &mut RaylibHandle, state: &mut State, dt: f32) -> Option<String> {
    if state.renaming.is_some() {
        return type_rename(rl, state);
    }
    state.rescan_timer -= dt;
    if state.rescan_timer <= 0.0 {
        state.rescan_timer = RESCAN_SECS;
        state.rescan();
    }

    let typing = state.entry.is_some();
    let n = state.names.len() as i32;
    if n > 0 && !typing && state.encoders.dragging().is_none() {
        if rl.is_key_pressed(KeyboardKey::KEY_PAGE_UP) {
            state.active = if state.active <= 0 {
                n - 1
            } else {
                state.active - 1
            };
        }
        if rl.is_key_pressed(KeyboardKey::KEY_PAGE_DOWN) {
            state.active = if state.active < 0 || state.active >= n - 1 {
                0
            } else {
                state.active + 1
            };
        }
    }
    state.sync_selection();

    if !typing {
        edit_input(rl, state, dt);
    }

    if let Some(t) = &mut state.auto_release {
        *t -= dt;
        if *t <= 0.0 {
            state.auto_release = None;
            if let Some(id) = state.held_voice.take() {
                audition::note_off(id);
            }
        }
    }
    if rl.is_key_released(KeyboardKey::KEY_SPACE)
        && let Some(id) = state.held_voice.take()
    {
        audition::note_off(id);
    }
    if !typing
        && rl.is_key_pressed(KeyboardKey::KEY_SPACE)
        && let Some(msg) = play(state)
    {
        return Some(msg);
    }
    if let Some(msg) = piano_input(rl, state, typing) {
        return Some(msg);
    }
    // Ctrl+R, not F2: F1–F4 select encoders.
    let ctrl = rl.is_key_down(KeyboardKey::KEY_LEFT_CONTROL)
        || rl.is_key_down(KeyboardKey::KEY_RIGHT_CONTROL);
    if !typing && ctrl && rl.is_key_pressed(KeyboardKey::KEY_R) {
        return match state.selected_name() {
            Some(name) => {
                state.renaming = Some(name.to_string());
                None
            }
            None => Some("select a patch first".into()),
        };
    }
    state.toast.take()
}

/// Edits the new name: Enter renames, Escape cancels.
fn type_rename(rl: &mut RaylibHandle, state: &mut State) -> Option<String> {
    let typed = state.renaming.as_mut()?;
    while let Some(c) = rl.get_char_pressed() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            typed.push(c);
        }
    }
    if rl.is_key_pressed(KeyboardKey::KEY_BACKSPACE)
        || rl.is_key_pressed_repeat(KeyboardKey::KEY_BACKSPACE)
    {
        typed.pop();
    }
    if rl.is_key_pressed(KeyboardKey::KEY_ESCAPE) {
        state.renaming = None;
        return None;
    }
    if !rl.is_key_pressed(KeyboardKey::KEY_ENTER) && !rl.is_key_pressed(KeyboardKey::KEY_KP_ENTER) {
        return None;
    }
    let new = typed.clone();
    let (Some(old), Some(project)) = (
        state.selected_name().map(str::to_string),
        state.dir.as_deref().and_then(Path::parent),
    ) else {
        state.renaming = None;
        return None;
    };
    if new == old {
        state.renaming = None;
        return None;
    }
    match patch_rename::rename(project, &old, &new) {
        Ok(renamed) => {
            state.renaming = None;
            state.rescan();
            state.active = state
                .names
                .iter()
                .position(|n| *n == new)
                .map_or(-1, |i| i as i32);
            state.sync_selection();
            Some(renamed.toast(&old, &new))
        }
        // Stay in the rename so the name can be fixed.
        Err(reason) => Some(reason),
    }
}

/// The piano keys: a press plays the patch at the key's note, a release
/// ends its sustained voice. `[` and `]` shift the octave. Ctrl leaves the
/// keys to shortcuts (Ctrl+Z).
fn piano_input(rl: &RaylibHandle, state: &mut State, typing: bool) -> Option<String> {
    state.piano_voices.retain(|&(key, id)| {
        let held = rl.is_key_down(key);
        if !held {
            audition::note_off(id);
        }
        held
    });
    let ctrl = rl.is_key_down(KeyboardKey::KEY_LEFT_CONTROL)
        || rl.is_key_down(KeyboardKey::KEY_RIGHT_CONTROL);
    if typing || ctrl {
        return None;
    }
    if rl.is_key_pressed(piano::OCTAVE_DOWN) {
        state.piano.shift(-1);
    }
    if rl.is_key_pressed(piano::OCTAVE_UP) {
        state.piano.shift(1);
    }
    let mut toast = None;
    for key in piano::KEYS {
        if rl.is_key_pressed(key)
            && let Some(midi) = state.piano.note(key)
        {
            toast = toast.or(play_key(state, key, midi));
        }
    }
    toast
}

/// Encoders and editing keys: turns the encoder actions and the bank,
/// F1–F4 and arrow keys into document commands, saves and plays.
fn edit_input(rl: &RaylibHandle, state: &mut State, dt: f32) {
    let Some(patch) = state.doc().map(|d| *d.patch()) else {
        return;
    };
    let shape = patch.shape;
    let ctrl = rl.is_key_down(KeyboardKey::KEY_LEFT_CONTROL)
        || rl.is_key_down(KeyboardKey::KEY_RIGHT_CONTROL);
    let shift =
        rl.is_key_down(KeyboardKey::KEY_LEFT_SHIFT) || rl.is_key_down(KeyboardKey::KEY_RIGHT_SHIFT);
    if ctrl && rl.is_key_pressed(KeyboardKey::KEY_Z) {
        state.run_and_play(Command::Undo);
    }
    if rl.is_key_pressed(KeyboardKey::KEY_TAB) {
        state.banks.next_bank(shape);
    }
    if !ctrl
        && rl.is_key_pressed(KeyboardKey::KEY_L)
        && let Some(field) = state.banks.field(shape)
    {
        state.run(Command::ToggleLock(Lock::Field(field)));
    }
    let f_keys = [
        KeyboardKey::KEY_F1,
        KeyboardKey::KEY_F2,
        KeyboardKey::KEY_F3,
        KeyboardKey::KEY_F4,
    ];
    for (slot, key) in f_keys.into_iter().enumerate() {
        if rl.is_key_pressed(key) {
            state.banks.select(slot, shape);
        }
    }
    arrow_input(rl, state, shape, shift);

    let fields = state.banks.bank(shape).fields(shape);
    let knobs: Vec<(Field, Vector2)> = knob_layout(fields);
    for (field, action) in state.encoders.update(rl, &knobs, KNOB_RADIUS) {
        if let Some(slot) = fields.iter().position(|f| *f == field) {
            state.banks.select(slot, shape);
        }
        match action {
            Action::Begin => {
                state.pressed = state.doc().map(|d| *d.patch());
                state.run(Command::Begin);
            }
            Action::Turn { travel, fine, snap } => {
                let dragging = state.encoders.dragging().is_some();
                let turn = Command::Turn {
                    field,
                    travel,
                    fine,
                    snap,
                };
                state.shown = Some((field, VALUE_SECS));
                if state.run(turn) && !dragging {
                    state.wheel_play = Some(WHEEL_PLAY_SECS);
                }
            }
            Action::End => {
                state.run(Command::End);
                let changed = state.pressed.take() != state.doc().map(|d| *d.patch());
                if changed && let Some(msg) = play_change(state) {
                    state.toast = Some(msg);
                }
            }
            Action::Reset => {
                state.shown = Some((field, VALUE_SECS));
                state.run_and_play(Command::Set(field, field.default_value()));
            }
            Action::Type => {
                state.entry = Some(TextEntry::new(
                    field,
                    &patch_doc::format_number(patch.get(field)),
                ));
            }
        }
    }

    if let Some(t) = &mut state.wheel_play {
        *t -= dt;
        if *t <= 0.0 {
            state.wheel_play = None;
            if let Some(msg) = play_change(state) {
                state.toast = Some(msg);
            }
        }
    }
    if let Some(field) = state.encoders.dragging() {
        state.shown = Some((field, VALUE_SECS));
    } else if let Some((_, t)) = &mut state.shown {
        *t -= dt;
        if *t <= 0.0 {
            state.shown = None;
        }
    }
}

/// The arrows turn the selected encoder: Up / Down by a wheel tick,
/// Left / Right by a fine one, Shift snapping. Holding arrows is one
/// gesture (one undo step); the patch plays when they are let go.
fn arrow_input(rl: &RaylibHandle, state: &mut State, shape: ModShape, snap: bool) {
    const ARROWS: [(KeyboardKey, f32, bool); 4] = [
        (KeyboardKey::KEY_UP, 1.0, false),
        (KeyboardKey::KEY_DOWN, -1.0, false),
        (KeyboardKey::KEY_RIGHT, 1.0, true),
        (KeyboardKey::KEY_LEFT, -1.0, true),
    ];
    if state.encoders.dragging().is_some() {
        return;
    }
    let Some(field) = state.banks.field(shape) else {
        return;
    };
    for (key, ticks, fine) in ARROWS {
        if !(rl.is_key_pressed(key) || rl.is_key_pressed_repeat(key)) {
            continue;
        }
        if !state.arrow_turning {
            state.arrow_turning = true;
            state.wheel_play = None;
            state.pressed = state.doc().map(|d| *d.patch());
            state.run(Command::Begin);
        }
        state.run(Command::Turn {
            field,
            travel: geometry::wheel_travel(ticks),
            fine,
            snap,
        });
        state.shown = Some((field, VALUE_SECS));
    }
    let held = ARROWS.iter().any(|(key, _, _)| rl.is_key_down(*key));
    if state.arrow_turning && !held {
        state.arrow_turning = false;
        state.run(Command::End);
        let changed = state.pressed.take() != state.doc().map(|d| *d.patch());
        if changed && let Some(msg) = play_change(state) {
            state.toast = Some(msg);
        }
    }
}

/// Each encoder's field and centre, left to right, for the showing bank.
fn knob_layout(fields: &[Field]) -> Vec<(Field, Vector2)> {
    fields
        .iter()
        .enumerate()
        .map(|(i, f)| (*f, knob_center(i)))
        .collect()
}

/// The centre of encoder `slot` (0 to 3).
fn knob_center(slot: usize) -> Vector2 {
    let mid = EDIT_X + EDIT_W / 2.0;
    Vector2::new(mid + (slot as f32 - 1.5) * KNOB_PITCH, KNOB_Y)
}

/// The opened patch, or the toast saying why it can't play.
fn playable(state: &State) -> Result<PatchDoc, String> {
    if !state.can_play {
        return Err("no audio device".into());
    }
    match state.opened.as_ref().map(|o| &o.doc) {
        Some(Ok(doc)) => Ok(*doc.patch()),
        Some(Err(_)) => Err("read-only patch: see the reason".into()),
        None => Err("select a patch first".into()),
    }
}

/// Plays the opened patch at MIDI note `midi` for the piano `key`; a
/// sustained (ADSR) voice is held until the key comes up. The patch's own
/// `freq` is unchanged.
fn play_key(state: &mut State, key: KeyboardKey, midi: i32) -> Option<String> {
    let doc = match playable(state) {
        Ok(doc) => doc,
        Err(msg) => return Some(msg),
    };
    let id = audition::note_on(&PatchDoc {
        freq: pitch::midi_to_hz(midi as f32),
        ..doc
    });
    if doc.shape == ModShape::Adsr {
        state.piano_voices.push((key, id));
    }
    None
}

/// Plays the opened patch; a sustained (ADSR) voice is held until Space
/// comes up. Returns a toast when there is nothing to play.
fn play(state: &mut State) -> Option<String> {
    let doc = match playable(state) {
        Ok(doc) => doc,
        Err(msg) => return Some(msg),
    };
    if let Some(id) = state.held_voice.take() {
        audition::note_off(id);
    }
    state.auto_release = None;
    let id = audition::note_on(&doc);
    if doc.shape == ModShape::Adsr {
        state.held_voice = Some(id);
    }
    None
}

/// Plays the patch after an edit. No key holds a sustained voice then,
/// so it is released after a moment.
fn play_change(state: &mut State) -> Option<String> {
    let msg = play(state);
    if state.held_voice.is_some() {
        state.auto_release = Some(AUTO_RELEASE_SECS);
    }
    msg
}

/// Runs the commands the raygui controls produced during [`draw`], and
/// picks up a mouse selection made in the list.
pub(super) fn after_draw(state: &mut State) {
    for command in std::mem::take(&mut state.pending) {
        state.run_and_play(command);
    }
    if std::mem::take(&mut state.new_patch) {
        state.toast = Some(state.create_patch());
    }
    state.sync_selection();
}

pub(super) fn draw(d: &mut RaylibDrawHandle, font: &Font, state: &mut State) {
    const SMALL: f32 = (crate::font::MONOGRAM_SIZE * 2) as f32;
    let text = |d: &mut RaylibDrawHandle, s: &str, x: f32, y: f32, color: Color| {
        d.draw_text_ex(font, s, Vector2::new(x, y), SMALL, 0.0, color);
    };

    d.gui_panel(
        Rectangle::new(PANEL_X, PANEL_Y, PANEL_W, PANEL_H),
        "Patches",
    );

    let info_y = PANEL_Y + 30.0;
    let dir_line = match &state.dir {
        Some(dir) => format!("patches: {}", dir.display()),
        None => "no project. Run `nekomata tools path/to/project`.".into(),
    };
    text(d, &dir_line, 30.0, info_y, theme::TEXT_DIM);

    let list_x = 30.0;
    let list_y = ROW_Y;
    let list_w = 360.0;
    let list_h = HINT_Y - list_y - 20.0;
    d.gui_list_view_ex(
        Rectangle::new(list_x, list_y, list_w, list_h),
        state.names.iter(),
        &mut state.scroll,
        &mut state.active,
        &mut state.focus,
    );
    if state.names.is_empty() {
        text(
            d,
            "no .lua files found",
            list_x + 10.0,
            list_y + 20.0,
            theme::TEXT_MUTED,
        );
    }

    let x = EDIT_X;
    let y = ROW_Y;
    match &state.opened {
        None => text(d, "select a patch", x, y, theme::TEXT_MUTED),
        Some(opened) => {
            match &state.renaming {
                Some(typed) => text(d, &format!("rename to: {typed}_"), x, y, theme::ACCENT),
                None => text(d, &opened.name, x, y, theme::TEXT),
            }
            match &opened.doc {
                Err(reason) => {
                    text(
                        d,
                        "read-only: this file isn't plain patch data.",
                        x,
                        y + 40.0,
                        theme::DANGER,
                    );
                    text(d, &reason.0, x, y + 66.0, theme::DANGER);
                }
                Ok(doc) => {
                    let doc = doc.clone();
                    draw_editor(d, font, state, &doc);
                }
            }
        }
    }

    draw_new_patch(d, state);

    let hint = if state.renaming.is_some() {
        "type the new name   enter: rename   esc: cancel"
    } else if state.entry.is_some() {
        "type a value   enter: set   esc: cancel"
    } else if state.can_play {
        "tab: bank  F1-F4: encoder  arrows: turn  L: lock  space: play  ctrl+z: undo  pgup/pgdn: patch  ctrl+r: rename"
    } else {
        "tab: bank  F1-F4: encoder  arrows: turn  L: lock  ctrl+z: undo  pgup/pgdn: patch  ctrl+r: rename  (no audio)"
    };
    text(d, hint, 30.0, HINT_Y, theme::TEXT_MUTED);
    if state.can_play && state.renaming.is_none() && state.entry.is_none() {
        let octave = state.piano.octave();
        let piano_hint = format!(
            "piano: Z-M (C{octave})  Q-U (C{})   [ ]: octave",
            octave + 1
        );
        text(d, &piano_hint, EDIT_X, HINT_Y - 30.0, theme::TEXT_MUTED);
    }
}

/// The screen, the four encoders, the bottom strip (banks, waveforms,
/// shape), Undo and Revert, and an open text box.
fn draw_editor(d: &mut RaylibDrawHandle, font: &Font, state: &mut State, doc: &Document) {
    let patch = *doc.patch();
    let shape = patch.shape;
    let bank = state.banks.bank(shape);
    let shown = state.shown.map(|(f, _)| f);
    draw_screen(d, font, &patch, bank.element(), shown);
    draw_locks(d, font, state, doc, bank.fields(shape));

    // Four encoders, coloured, unlabelled; a slot the bank leaves empty
    // (ENV 2 has two fields) is drawn blank.
    let fields = bank.fields(shape);
    let selected = state.banks.slot(shape);
    for slot in 0..4 {
        let c = knob_center(slot);
        match fields.get(slot) {
            Some(&field) => encoder::draw(
                d,
                c,
                KNOB_RADIUS,
                field.scale().to_n(patch.get(field)),
                theme::field_color(field),
                true,
                slot == selected,
            ),
            None => encoder::draw(d, c, KNOB_RADIUS, 0.0, theme::BORDER, false, false),
        }
    }

    // Bottom strip: bank buttons in fixed slots (ENV 2 only for ADSR).
    let mut x = EDIT_X;
    for (slot, b) in [Bank::Osc, Bank::Env, Bank::Env2, Bank::Pitch]
        .into_iter()
        .enumerate()
    {
        let r = Rectangle::new(EDIT_X + slot as f32 * 78.0, STRIP_Y, 74.0, STRIP_H);
        x = r.x + r.width;
        if !patch_banks::banks(shape).contains(&b) {
            continue;
        }
        let mut on = b == bank;
        d.gui_toggle(r, b.label(), &mut on);
        if on && b != bank {
            state.banks.show(b);
        }
    }

    // Waveforms: one toggle per wave, each showing one cycle.
    let wave_x = x + 18.0;
    for (i, &(_, _, wave)) in Waveform::LUA_CONSTS.iter().enumerate() {
        let r = Rectangle::new(wave_x + i as f32 * 56.0, STRIP_Y, 52.0, STRIP_H);
        x = r.x + r.width;
        let mut on = patch.wave == wave;
        d.gui_toggle(r, "", &mut on);
        if on && patch.wave != wave {
            state.pending.push(Command::SetWave(wave));
        }
        let ink = if patch.wave == wave {
            theme::ON_ACCENT
        } else {
            theme::TEXT
        };
        draw_wave_icon(d, wave, r, ink);
    }

    // Envelope shape, in ModShape::LUA_CONSTS order (AHD, ADSR, DRUM).
    let shapes: Vec<ModShape> = ModShape::LUA_CONSTS.iter().map(|(_, _, s)| *s).collect();
    let mut active = shapes.iter().position(|s| *s == shape).unwrap_or(0) as i32;
    let before = active;
    d.gui_toggle_group(
        Rectangle::new(x + 18.0, STRIP_Y, 62.0, STRIP_H),
        "AHD;ADSR;DRUM",
        &mut active,
    );
    if active != before
        && let Some(&shape) = shapes.get(active as usize)
    {
        state.pending.push(Command::SetShape(shape));
    }

    // Randomize and Mutate, right of the encoders.
    let side_x = EDIT_X + EDIT_W - SIDE_W;
    if d.gui_button(
        Rectangle::new(side_x, SIDE_TOP, SIDE_W, SIDE_H),
        "Randomize",
    ) {
        let seed = state.next_seed();
        state.pending.push(Command::Randomize(seed));
    }
    if d.gui_button(
        Rectangle::new(side_x, SIDE_BOTTOM, SIDE_W, SIDE_H),
        "Mutate",
    ) {
        let seed = state.next_seed();
        state.pending.push(Command::Mutate(seed));
    }

    // Undo and Revert, top right beside the patch name.
    let right = EDIT_X + EDIT_W;
    if !doc.can_undo() {
        d.gui_disable();
    }
    if d.gui_button(
        Rectangle::new(right - 330.0, ROW_Y - 6.0, 110.0, 32.0),
        "Undo",
    ) {
        state.pending.push(Command::Undo);
    }
    d.gui_enable();
    if !doc.is_changed() {
        d.gui_disable();
    }
    if d.gui_button(
        Rectangle::new(right - 210.0, ROW_Y - 6.0, 210.0, 32.0),
        "Revert to saved",
    ) {
        state.pending.push(Command::Revert);
    }
    d.gui_enable();

    if let Some(entry) = &mut state.entry {
        let c = fields
            .iter()
            .position(|f| *f == entry.key)
            .map_or(knob_center(0), knob_center);
        let bounds = Rectangle::new(c.x - 44.0, c.y + KNOB_RADIUS + 4.0, 88.0, 30.0);
        match entry.draw(d, bounds) {
            None => {}
            Some(Entry::Cancel) => state.entry = None,
            Some(Entry::Commit(typed)) => {
                let field = entry.key;
                state.entry = None;
                match field.parse(&typed) {
                    Some(v) => state.pending.push(Command::Set(field, v)),
                    None => {
                        state.toast =
                            Some(format!("`{}` isn't a {} value", typed.trim(), field.key()))
                    }
                }
            }
        }
    }
}

/// The preset picker and New, left of the encoders. Drawn with or
/// without an open patch: New works on an empty `patches/` folder. Picking
/// a preset sets the open patch to it.
fn draw_new_patch(d: &mut RaylibDrawHandle, state: &mut State) {
    let labels: Vec<&str> = Preset::ALL.iter().map(|p| p.name()).collect();
    let before = state.preset;
    d.gui_combo_box(
        Rectangle::new(EDIT_X, SIDE_TOP, SIDE_W, SIDE_H),
        &labels.join(";"),
        &mut state.preset,
    );
    if state.preset != before && state.doc().is_some() {
        let preset = state.picked_preset();
        state.pending.push(Command::Preset(preset));
    }
    if d.gui_button(Rectangle::new(EDIT_X, SIDE_BOTTOM, SIDE_W, SIDE_H), "New") {
        state.new_patch = true;
    }
}

/// The padlocks: one over each encoder for its field and one at the wave
/// drawing's right for the wave, filled when locked; a click toggles.
/// Locked fields outside the showing bank are listed on the screen.
fn draw_locks(
    d: &mut RaylibDrawHandle,
    font: &Font,
    state: &mut State,
    doc: &Document,
    fields: &[Field],
) {
    const SMALL: f32 = (crate::font::MONOGRAM_SIZE * 2) as f32;
    let mut buttons: Vec<(Lock, Vector2, Color)> = fields
        .iter()
        .enumerate()
        .map(|(slot, &f)| {
            let c = knob_center(slot);
            (
                Lock::Field(f),
                Vector2::new(c.x - LOCK_SIZE / 2.0, c.y - KNOB_RADIUS - LOCK_SIZE - 2.0),
                theme::field_color(f),
            )
        })
        .collect();
    buttons.push((
        Lock::Wave,
        // In the gap between the wave and the envelope drawings.
        Vector2::new(WAVE_BOX.x + WAVE_BOX.width + 1.0, WAVE_BOX.y),
        theme::field_color(Field::Param),
    ));
    for (lock, at, color) in buttons {
        let r = Rectangle::new(at.x, at.y, LOCK_SIZE, LOCK_SIZE);
        let locked = doc.is_locked(lock);
        let mut on = locked;
        d.gui_toggle(r, "", &mut on);
        if on != locked {
            state.pending.push(Command::ToggleLock(lock));
        }
        let ink = if locked { color } else { theme::TEXT_MUTED };
        draw_padlock(d, r, ink, locked);
    }

    let hidden: Vec<&str> = Field::ALL
        .into_iter()
        .filter(|f| doc.is_locked(Lock::Field(*f)) && !fields.contains(f))
        .map(Field::key)
        .collect();
    if !hidden.is_empty() {
        let s = format!("locked: {}", hidden.join(" "));
        let w = font.measure_text(&s, SMALL, 0.0).x;
        d.draw_text_ex(
            font,
            &s,
            Vector2::new(SCREEN.x + SCREEN.width - 20.0 - w, SCREEN.y + 8.0),
            SMALL,
            0.0,
            theme::TEXT_DIM,
        );
    }
}

/// A padlock inside `r`: closed and filled when `locked`, open otherwise.
fn draw_padlock(d: &mut RaylibDrawHandle, r: Rectangle, color: Color, locked: bool) {
    let body = Rectangle::new(
        r.x + 5.0,
        r.y + r.height / 2.0,
        r.width - 10.0,
        r.height / 2.0 - 4.0,
    );
    let cx = r.x + r.width / 2.0;
    let lift = if locked { 0.0 } else { 3.0 };
    let top = r.y + 4.0 - lift;
    let half = body.width / 2.0 - 2.0;
    // The shackle: two posts and a bar; open, one post lifts clear.
    d.draw_line_ex(
        Vector2::new(cx - half, body.y),
        Vector2::new(cx - half, top),
        2.0,
        color,
    );
    d.draw_line_ex(
        Vector2::new(cx + half, body.y - lift),
        Vector2::new(cx + half, top),
        2.0,
        color,
    );
    d.draw_line_ex(
        Vector2::new(cx - half, top),
        Vector2::new(cx + half, top),
        2.0,
        color,
    );
    if locked {
        d.draw_rectangle_rec(body, color);
    } else {
        d.draw_rectangle_lines_ex(body, 2.0, color);
    }
}

/// The display-only screen: the wave, the envelope, the pitch curve and
/// the live output trace, each in its field's colour. `outlined` is the
/// drawing the showing bank drives; `shown` is the field being turned,
/// whose name and value appear while it turns.
fn draw_screen(
    d: &mut RaylibDrawHandle,
    font: &Font,
    patch: &PatchDoc,
    outlined: Element,
    shown: Option<Field>,
) {
    const LARGE: f32 = (crate::font::MONOGRAM_SIZE * 3) as f32;
    d.draw_rectangle_rounded(SCREEN, 0.06, 8, Color::BLACK);
    d.draw_rectangle_rounded_lines_ex(SCREEN, 0.06, 8, 2.0, theme::BORDER);

    draw_wave(d, patch, WAVE_BOX);
    draw_envelope(d, patch, ENV_BOX);
    draw_pitch(d, patch, PITCH_BOX);
    draw_trace(d, TRACE_BOX);

    let r = match outlined {
        Element::Wave => WAVE_BOX,
        Element::Envelope => ENV_BOX,
        Element::PitchCurve => PITCH_BOX,
    };
    let r = Rectangle::new(r.x - 6.0, r.y - 6.0, r.width + 12.0, r.height + 12.0);
    d.draw_rectangle_rounded_lines_ex(r, 0.08, 6, 2.0, theme::TEXT);

    if let Some(field) = shown {
        let s = format!("{} {}", field.key(), field.format(patch.get(field)));
        d.draw_text_ex(
            font,
            &s,
            Vector2::new(SCREEN.x + 20.0, SCREEN.y + 4.0),
            LARGE,
            0.0,
            theme::field_color(field),
        );
    }
}

/// Two cycles of the wave at the patch's `param`, in `param`'s colour.
fn draw_wave(d: &mut RaylibDrawHandle, patch: &PatchDoc, r: Rectangle) {
    const POINTS: usize = 160;
    let (mid, amp) = (r.y + r.height / 2.0, r.height / 2.0 - 4.0);
    // A fixed seed keeps the noise drawing still.
    let mut rng = 0x2545_f491_u32;
    let points: Vec<Vector2> = (0..=POINTS)
        .map(|i| {
            let u = i as f32 / POINTS as f32;
            // Just inside each cycle so the last point isn't the next one.
            let t = (u * 2.0).min(1.999).fract();
            let s = crate::synth::sample(patch.wave, t, patch.param, &mut rng);
            Vector2::new(r.x + u * r.width, mid - s.clamp(-1.0, 1.0) * amp)
        })
        .collect();
    d.draw_line_strip(&points, theme::field_color(Field::Param));
}

/// The envelope's outline over time, each stage in its field's colour and
/// as tall as the volume. ADSR shows the sustain for a fixed stretch, and
/// DRUM's decay curves like the engine's.
fn draw_envelope(d: &mut RaylibDrawHandle, patch: &PatchDoc, r: Rectangle) {
    const SUSTAIN_MS: f32 = 250.0;
    const STEPS: usize = 24;
    let adsr = patch.shape == ModShape::Adsr;
    let floor = if adsr { patch.sustain } else { 0.0 };
    // (field it's coloured by, duration, start level, end level)
    let mut stages = vec![
        (Field::Attack, patch.attack, 0.0, 1.0),
        (Field::Hold, patch.hold, 1.0, 1.0),
        (Field::Decay, patch.decay, 1.0, floor),
    ];
    if adsr {
        stages.push((Field::Sustain, SUSTAIN_MS, floor, floor));
        stages.push((Field::Release, patch.release, floor, 0.0));
    }
    let total: f32 = stages.iter().map(|s| s.1).sum::<f32>().max(1.0);
    let height = (r.height - 4.0) * patch.volume;
    let base = r.y + r.height - 2.0;
    d.draw_line_ex(
        Vector2::new(r.x, base),
        Vector2::new(r.x + r.width, base),
        1.0,
        theme::SURFACE_HIGH,
    );
    let mut t = 0.0;
    for (field, ms, from, to) in stages {
        let x0 = r.x + t / total * r.width;
        t += ms;
        let x1 = r.x + t / total * r.width;
        let points: Vec<Vector2> = (0..=STEPS)
            .map(|i| {
                let u = i as f32 / STEPS as f32;
                let left = if field == Field::Decay && patch.shape == ModShape::Drum {
                    (1.0 - u) * (1.0 - u)
                } else {
                    1.0 - u
                };
                let level = to + (from - to) * left;
                Vector2::new(x0 + (x1 - x0) * u, base - level * height)
            })
            .collect();
        d.draw_line_strip(&points, theme::field_color(field));
    }
}

/// The pitch over time: the slide ramp in `slide_ms`'s colour, then the
/// slid-to pitch in `slide`'s, against a line at the patch's own pitch.
fn draw_pitch(d: &mut RaylibDrawHandle, patch: &PatchDoc, r: Rectangle) {
    let mid = r.y + r.height / 2.0;
    // Two octaves fill half the box.
    let per_semitone = (r.height / 2.0 - 4.0) / 24.0;
    let total = (patch.slide_ms * 1.5).max(100.0);
    let end = Vector2::new(
        r.x + (patch.slide_ms / total).min(1.0) * r.width,
        mid - patch.slide.clamp(-24.0, 24.0) * per_semitone,
    );
    d.draw_line_ex(
        Vector2::new(r.x, mid),
        Vector2::new(r.x + r.width, mid),
        1.0,
        theme::SURFACE_HIGH,
    );
    d.draw_line_ex(
        Vector2::new(r.x, mid),
        end,
        3.0,
        theme::field_color(Field::SlideMs),
    );
    d.draw_line_ex(
        end,
        Vector2::new(r.x + r.width, end.y),
        3.0,
        theme::field_color(Field::Slide),
    );
}

/// What the audio device is playing now, one sample per pixel.
fn draw_trace(d: &mut RaylibDrawHandle, r: Rectangle) {
    let mut samples = [0.0f32; 1024];
    scope::latest(&mut samples);
    let mid = r.y + r.height / 2.0;
    let amp = r.height / 2.0 - 2.0;
    let n = r.width as usize;
    let points: Vec<Vector2> = (0..n)
        .map(|x| {
            let s = samples[x * samples.len() / n];
            Vector2::new(r.x + x as f32, mid - s.clamp(-1.0, 1.0) * amp)
        })
        .collect();
    d.draw_line_strip(&points, theme::TEXT_MUTED);
}

/// One cycle of `wave` drawn across `r`, inset.
fn draw_wave_icon(d: &mut RaylibDrawHandle, wave: Waveform, r: Rectangle, color: Color) {
    const POINTS: usize = 24;
    let (x0, w) = (r.x + 10.0, r.width - 20.0);
    let (mid, amp) = (r.y + r.height / 2.0, r.height / 2.0 - 10.0);
    let mut rng = 0x2545_f491_u32;
    let param = if wave == Waveform::Square { 0.5 } else { 0.0 };
    let mut prev: Option<Vector2> = None;
    for i in 0..=POINTS {
        let t = i as f32 / POINTS as f32;
        // Sample just inside the cycle so the square's edge lands mid-icon.
        let s = crate::synth::sample(wave, t.min(0.999), param, &mut rng);
        let p = Vector2::new(x0 + t * w, mid - s * amp);
        if let Some(q) = prev {
            d.draw_line_ex(q, p, 2.0, color);
        }
        prev = Some(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_the_lua_files_in_the_patches_folder_by_name() {
        let dir = std::env::temp_dir().join(format!("nekomata-patches-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("nested.lua")).unwrap();
        for file in ["jump.lua", "coin.lua", "notes.txt"] {
            std::fs::write(dir.join(file), "return {}").unwrap();
        }
        let names = patch_names(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(names, ["coin", "jump"]);
    }

    #[test]
    fn a_missing_patches_folder_lists_nothing() {
        assert!(patch_names(Path::new("/nonexistent/nekomata/patches")).is_empty());
    }
}
