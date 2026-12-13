//! Patches tab: lists the project's patch files (`patches/*.lua`), opens
//! the selected one as a [`Document`] and edits it with the shared encoder
//! widget, one encoder per field in a plain row, plus waveform buttons and
//! an AHD / ADSR / DRUM toggle. Input becomes document [`Command`]s; each
//! finished change is saved to the file and played. Space plays the patch.
//! A file that isn't plain patch data opens read-only with its reason. F2
//! renames the selected patch file and rewrites the pattern files that
//! link it ([`patch_rename`]). The two-octave [`piano`] plays the patch at
//! any note without changing its `freq`; an ADSR note sustains while its
//! key is held.

use super::audition;
use super::encoder::{self, Action, Encoders, Entry, TextEntry};
use super::patch_doc::{self, Command, Document, Field, PatchDoc, ReadOnly};
use super::patch_rename;
use super::piano::{self, Piano};
use super::pitch;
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

/// The editing area right of the file list, and the encoder row in it.
const EDIT_X: f32 = 430.0;
const ROW_Y: f32 = PANEL_Y + 70.0;
const KNOB_RADIUS: f32 = 30.0;
const KNOB_PITCH: f32 = 80.0;
const KNOB_Y: f32 = ROW_Y + 100.0;
const BUTTON_Y: f32 = KNOB_Y + 110.0;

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
    /// The encoder last pressed, drawn with a ring.
    selected: Option<Field>,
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
    /// The new name being typed after F2, while a rename is in progress.
    renaming: Option<String>,
    piano: Piano,
    /// Sustained (ADSR) voices the piano keys started, by key, released
    /// when the key comes up.
    piano_voices: Vec<(KeyboardKey, u32)>,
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
            selected: None,
            entry: None,
            pressed: None,
            wheel_play: None,
            pending: Vec::new(),
            toast: None,
            auto_release: None,
            renaming: None,
            piano: Piano::new(),
            piano_voices: Vec::new(),
        }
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
        if rl.is_key_pressed(KeyboardKey::KEY_UP) {
            state.active = if state.active <= 0 {
                n - 1
            } else {
                state.active - 1
            };
        }
        if rl.is_key_pressed(KeyboardKey::KEY_DOWN) {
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
    if !typing && rl.is_key_pressed(KeyboardKey::KEY_F2) {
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

/// Encoders and editing keys: turns the encoder actions into document
/// commands, saves and plays.
fn edit_input(rl: &RaylibHandle, state: &mut State, dt: f32) {
    let Some(patch) = state.doc().map(|d| *d.patch()) else {
        return;
    };
    let ctrl = rl.is_key_down(KeyboardKey::KEY_LEFT_CONTROL)
        || rl.is_key_down(KeyboardKey::KEY_RIGHT_CONTROL);
    if ctrl && rl.is_key_pressed(KeyboardKey::KEY_Z) {
        state.run_and_play(Command::Undo);
    }

    let knobs: Vec<(Field, Vector2)> = knob_layout()
        .into_iter()
        .filter(|(f, _)| patch.uses(*f) || state.encoders.dragging() == Some(*f))
        .collect();
    for (field, action) in state.encoders.update(rl, &knobs, KNOB_RADIUS) {
        match action {
            Action::Begin => {
                state.selected = Some(field);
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
                if state.run(turn) && !dragging {
                    state.selected = Some(field);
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
                state.selected = Some(field);
                state.run_and_play(Command::Set(field, field.default_value()));
            }
            Action::Type => {
                state.selected = Some(field);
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
}

/// Each encoder's field and centre, in file order.
fn knob_layout() -> Vec<(Field, Vector2)> {
    Field::ALL
        .into_iter()
        .enumerate()
        .map(|(i, f)| {
            let x = EDIT_X + KNOB_RADIUS + 10.0 + i as f32 * KNOB_PITCH;
            (f, Vector2::new(x, KNOB_Y))
        })
        .collect()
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

    let hint = if state.renaming.is_some() {
        "type the new name   enter: rename   esc: cancel"
    } else if state.entry.is_some() {
        "type a value   enter: set   esc: cancel"
    } else if state.can_play {
        "drag/wheel: turn (ctrl fine, shift snap)   double-click: type   right-click: reset   ctrl+z: undo   space: play   F2: rename"
    } else {
        "drag/wheel: turn (ctrl fine, shift snap)   double-click: type   right-click: reset   F2: rename   (no audio)"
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

/// The encoder row, the waveform buttons, the shape toggle, Undo and
/// Revert, and an open text box.
fn draw_editor(d: &mut RaylibDrawHandle, font: &Font, state: &mut State, doc: &Document) {
    const SMALL: f32 = (crate::font::MONOGRAM_SIZE * 2) as f32;
    let patch = *doc.patch();
    let centered = |d: &mut RaylibDrawHandle, s: &str, cx: f32, y: f32, color: Color| {
        let w = font.measure_text(s, SMALL, 0.0).x;
        d.draw_text_ex(font, s, Vector2::new(cx - w / 2.0, y), SMALL, 0.0, color);
    };

    for (field, c) in knob_layout() {
        let used = patch.uses(field);
        let scale = field.scale();
        encoder::draw(
            d,
            c,
            KNOB_RADIUS,
            scale.to_n(patch.get(field)),
            theme::field_color(field),
            used,
            state.selected == Some(field),
        );
        let label_color = if used {
            theme::field_color(field)
        } else {
            theme::TEXT_MUTED
        };
        centered(d, field.key(), c.x, c.y - KNOB_RADIUS - 28.0, label_color);
        if used {
            centered(
                d,
                &field.format(patch.get(field)),
                c.x,
                c.y + KNOB_RADIUS + 6.0,
                theme::TEXT_DIM,
            );
        }
    }

    // Waveforms: one toggle per wave, each showing one cycle.
    for (i, &(_, _, wave)) in Waveform::LUA_CONSTS.iter().enumerate() {
        let r = Rectangle::new(EDIT_X + i as f32 * 76.0, BUTTON_Y, 68.0, 44.0);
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
    let mut active = shapes.iter().position(|s| *s == patch.shape).unwrap_or(0) as i32;
    let before = active;
    d.gui_toggle_group(
        Rectangle::new(EDIT_X + 400.0, BUTTON_Y, 100.0, 44.0),
        "AHD;ADSR;DRUM",
        &mut active,
    );
    if active != before
        && let Some(&shape) = shapes.get(active as usize)
    {
        state.pending.push(Command::SetShape(shape));
    }

    let undo_y = BUTTON_Y + 70.0;
    if !doc.can_undo() {
        d.gui_disable();
    }
    if d.gui_button(Rectangle::new(EDIT_X, undo_y, 150.0, 36.0), "Undo") {
        state.pending.push(Command::Undo);
    }
    d.gui_enable();
    if !doc.is_changed() {
        d.gui_disable();
    }
    if d.gui_button(
        Rectangle::new(EDIT_X + 160.0, undo_y, 220.0, 36.0),
        "Revert to saved",
    ) {
        state.pending.push(Command::Revert);
    }
    d.gui_enable();

    if let Some(entry) = &mut state.entry {
        let c = knob_layout()
            .into_iter()
            .find(|(f, _)| *f == entry.key)
            .map_or(Vector2::new(EDIT_X, KNOB_Y), |(_, c)| c);
        let bounds = Rectangle::new(c.x - 38.0, c.y + KNOB_RADIUS + 2.0, 76.0, 30.0);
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
