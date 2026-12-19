//! The Sends tab: a picker of the project's **spaces** (ADR 0029), and a
//! knob for each setting of the open one (ADR 0027), the reverb's and the
//! delay's. The open space is the one the whole tools window plays
//! through. Every finished change is saved to its file at once, and the
//! spaces' live reload hands the new settings to the mixer, so previewing
//! an instrument plays through them. New, Rename and Delete manage the
//! spaces other than the default. The tab plays nothing itself. The
//! document lives in [`sends_doc`](super::sends_doc); this module only
//! turns input into its commands and draws it.

use super::encoder::{self, Action, Encoders, Entry, TextEntry};
use super::instrument_doc::Field;
use super::sends_doc::{
    Command, Deleting, Knob, SendsEditor, parse_value, space_file, space_label,
};
use super::{HINT_Y, PANEL_H, PANEL_W, PANEL_X, PANEL_Y, theme};
use crate::sends::Section;
use sola_raylib::prelude::*;
use std::path::Path;

const SMALL: f32 = (crate::font::MONOGRAM_SIZE * 2) as f32;
const KNOB_RADIUS: f32 = 34.0;
/// Room between two knobs' centres, and the gap between the two sends.
const KNOB_STEP: f32 = 120.0;
const GROUP_GAP: f32 = 80.0;
const KNOB_Y: f32 = PANEL_Y + 300.0;
const FIRST_X: f32 = PANEL_X + 120.0;
/// The space picker's rows of buttons, between the intro and the knobs.
const PICKER_Y: f32 = PANEL_Y + 70.0;
const PICKER_H: f32 = 36.0;
const PICKER_PADDING: f32 = 24.0;
const PICKER_GAP: f32 = 6.0;
/// The picker's rows, wrapping, and the room they take.
const PICKER_ROWS: usize = 3;
const PICKER_LEFT: f32 = PANEL_X + 10.0;
const PICKER_RIGHT: f32 = FILE_BUTTONS_X - 20.0;
/// New, Rename and Delete, right of the picker's first row.
const FILE_BUTTON_W: f32 = 110.0;
const FILE_BUTTONS_X: f32 = PANEL_X + PANEL_W - 10.0 - 3.0 * FILE_BUTTON_W - 2.0 * PICKER_GAP;

/// What a name being typed is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Naming {
    /// New: a copy of the open space.
    New,
    /// Rename: the open space.
    Rename,
}

pub(super) struct State {
    editor: SendsEditor,
    /// The reader's warnings about the file as last opened.
    warnings: Vec<String>,
    encoders: Encoders<Knob>,
    entry: Option<TextEntry<Knob>>,
    /// The name being typed for New or Rename.
    naming: Option<(Naming, String)>,
}

impl State {
    pub(super) fn new(project: Option<&Path>) -> Self {
        let (editor, warnings) = SendsEditor::open(project, crate::audio_engine::engine());
        State {
            editor,
            warnings,
            encoders: Encoders::new(),
            entry: None,
            naming: None,
        }
    }

    /// Whether a knob's text box or a space's name takes the keys.
    pub(super) fn is_typing(&self) -> bool {
        self.entry.is_some() || self.naming.is_some()
    }

    /// **Live reload**: the spaces re-read the files saved, added or
    /// removed outside the tab, and an outside change to the open space's
    /// file reopens it, showing its warnings.
    pub(super) fn poll(&mut self) {
        if let Some(warnings) = self.editor.poll() {
            self.warnings = warnings;
            self.entry = None;
        }
    }

    fn run(&mut self, command: Command) -> Option<String> {
        self.editor.run(command).err()
    }

    /// A space was opened: its warnings show, and no text box carries over.
    fn opened(&mut self, warnings: Vec<String>) {
        self.warnings = warnings;
        self.entry = None;
    }

    /// Starts typing a name for New (empty) or Rename (the open space's).
    fn start_naming(&mut self, naming: Naming) -> Option<String> {
        let typed = match naming {
            Naming::New => String::new(),
            Naming::Rename => match self.editor.space() {
                Some(name) => name.to_string(),
                None => return Some("the default space is always sends.lua".into()),
            },
        };
        self.entry = None;
        self.naming = Some((naming, typed));
        None
    }

    /// Delete: the toast for the first press, the second, or a refusal.
    fn press_delete(&mut self) -> String {
        match self.editor.press_delete() {
            Ok(Deleting::Asked(file)) => format!("click Delete again to delete {file}"),
            Ok(Deleting::Deleted(file)) => {
                self.opened(Vec::new());
                format!("deleted {file}")
            }
            Err(reason) => reason,
        }
    }
}

/// Where each knob sits: the reverb's three, then the delay's five.
fn knob_layout() -> [(Knob, Vector2); 8] {
    let mut x = FIRST_X - KNOB_STEP;
    let mut section = Knob::ALL[0].section();
    Knob::ALL.map(|knob| {
        if knob.section() != section {
            section = knob.section();
            x += GROUP_GAP;
        }
        x += KNOB_STEP;
        (knob, Vector2::new(x, KNOB_Y))
    })
}

/// Where each of the space picker's buttons sits, for labels `widths`
/// wide: in rows under the intro, the default first, wrapping before the
/// file buttons. Those past [`PICKER_ROWS`] rows don't show.
fn picker_rects(widths: impl IntoIterator<Item = f32>) -> Vec<Rectangle> {
    let (mut x, mut y) = (PICKER_LEFT, PICKER_Y);
    let last_y = PICKER_Y + (PICKER_ROWS - 1) as f32 * (PICKER_H + PICKER_GAP);
    let mut rects = Vec::new();
    for w in widths {
        let w = (w + PICKER_PADDING).min(PICKER_RIGHT - PICKER_LEFT);
        if x + w > PICKER_RIGHT && x > PICKER_LEFT {
            x = PICKER_LEFT;
            y += PICKER_H + PICKER_GAP;
        }
        if y > last_y {
            break;
        }
        rects.push(Rectangle::new(x, y, w, PICKER_H));
        x += w + PICKER_GAP;
    }
    rects
}

/// New, Rename and Delete, in that order.
fn file_buttons() -> [Rectangle; 3] {
    [0.0, 1.0, 2.0].map(|i| {
        let x = FILE_BUTTONS_X + i * (FILE_BUTTON_W + PICKER_GAP);
        Rectangle::new(x, PICKER_Y, FILE_BUTTON_W, PICKER_H)
    })
}

/// A knob's colour: the instrument editor's colour for the level that
/// feeds the same send.
fn color(knob: Knob) -> Color {
    match knob.section() {
        Section::Reverb => Field::Reverb.color(),
        Section::Delay => Field::DelaySend.color(),
    }
}

/// Turns the knobs' mouse actions, Ctrl+Z and Ctrl+R into commands, and
/// types a space's name; the toast, if any.
pub(super) fn handle_input(rl: &mut RaylibHandle, state: &mut State) -> Option<String> {
    state.editor.tick(rl.get_frame_time());
    if state.naming.is_some() {
        return type_name(rl, state);
    }
    if state.is_typing() {
        return None;
    }
    let ctrl = rl.is_key_down(KeyboardKey::KEY_LEFT_CONTROL)
        || rl.is_key_down(KeyboardKey::KEY_RIGHT_CONTROL);
    let mut toast = None;
    if ctrl && rl.is_key_pressed(KeyboardKey::KEY_Z) {
        toast = state.run(Command::Undo);
    }
    // Ctrl+R renames, as in the instrument editor.
    if ctrl && rl.is_key_pressed(KeyboardKey::KEY_R) {
        return state.start_naming(Naming::Rename);
    }
    for (knob, action) in state.encoders.update(rl, &knob_layout(), KNOB_RADIUS) {
        let command = match action {
            Action::Begin => Command::Begin,
            Action::Turn {
                travel, fine, snap, ..
            } => Command::Turn {
                knob,
                travel,
                fine,
                snap,
            },
            Action::End => Command::End,
            Action::Reset => Command::Reset(knob),
            Action::Type => {
                if let Some(reason) = state.editor.doc().read_only() {
                    toast = Some(format!("read-only: {reason}"));
                } else {
                    let value = knob.get(state.editor.doc().sends());
                    let text = super::instrument_doc::format_number(value);
                    state.entry = Some(TextEntry::new(knob, &text));
                }
                continue;
            }
        };
        // A refused drag says why once, when it starts.
        if let Some(refusal) = state.run(command)
            && !matches!(command, Command::Turn { .. } | Command::End)
        {
            toast = Some(refusal);
        }
    }
    toast
}

/// Edits the name being typed: Enter runs New or Rename, Escape cancels.
/// A refused name stays typed, so it can be fixed.
fn type_name(rl: &mut RaylibHandle, state: &mut State) -> Option<String> {
    let (naming, typed) = state.naming.as_mut()?;
    while let Some(c) = rl.get_char_pressed() {
        if super::editor_file::takes_char(c) {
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
    let (naming, name) = (*naming, typed.clone());
    if naming == Naming::Rename && state.editor.space() == Some(name.as_str()) {
        state.naming = None;
        return None;
    }
    let done = match naming {
        Naming::New => state.editor.new_space(&name).map(|warnings| {
            state.opened(warnings);
            format!("new space {name}")
        }),
        Naming::Rename => state.editor.rename_space(&name).map(|()| {
            format!(
                "renamed to {}; synth.space calls aren't changed",
                space_file(Some(&name))
            )
        }),
    };
    if done.is_ok() {
        state.naming = None;
    }
    Some(done.unwrap_or_else(|reason| reason))
}

/// Draws the panel, the knobs and an open text box; the toast, if any.
pub(super) fn draw(d: &mut RaylibDrawHandle, font: &Font, state: &mut State) -> Option<String> {
    d.gui_panel(Rectangle::new(PANEL_X, PANEL_Y, PANEL_W, PANEL_H), "Sends");
    let text = |d: &mut RaylibDrawHandle, s: &str, at: Vector2, color: Color| {
        d.draw_text_ex(font, s, at, SMALL, 0.0, color);
    };
    let centred = |s: &str, x: f32| x - font.measure_text(s, SMALL, 0.0).x / 2.0;

    let mut toast = None;
    let labels: Vec<(Option<String>, String)> = state
        .editor
        .spaces()
        .into_iter()
        .map(|s| (s.map(str::to_string), space_label(s).to_string()))
        .collect();
    let widths = labels
        .iter()
        .map(|(_, l)| font.measure_text(l, SMALL, 0.0).x);
    let open = state.editor.space().map(str::to_string);
    let mut picked = None;
    if state.naming.is_some() {
        d.gui_lock();
    }
    for ((space, label), rect) in labels.iter().zip(picker_rects(widths)) {
        if super::tab_button(d, rect, label, *space == open) && *space != open {
            picked = Some(space.clone());
        }
    }
    let [new, rename, delete] = file_buttons();
    let delete_label = if state.editor.delete_armed() {
        "Delete?"
    } else {
        "Delete"
    };
    let pressed = [
        d.gui_button(new, "New"),
        d.gui_button(rename, "Rename"),
        d.gui_button(delete, delete_label),
    ];
    d.gui_unlock();
    if let Some(space) = picked {
        match state.editor.open_space(space.as_deref()) {
            Ok(warnings) => state.opened(warnings),
            Err(e) => toast = Some(e),
        }
    }
    match pressed {
        [true, _, _] => toast = state.start_naming(Naming::New),
        [_, true, _] => toast = state.start_naming(Naming::Rename),
        [_, _, true] => toast = Some(state.press_delete()),
        _ => {}
    }

    let doc = state.editor.doc();
    let file = space_file(state.editor.space());
    let (intro, intro_color) = match (&state.naming, doc.read_only()) {
        (Some((Naming::New, typed)), _) => (
            format!("new space, a copy of {file}: {typed}_"),
            theme::ACCENT,
        ),
        (Some((Naming::Rename, typed)), _) => {
            (format!("rename {file} to: {typed}_"), theme::ACCENT)
        }
        (None, Some(reason)) => (format!("{file} is read-only: {reason}"), theme::DANGER),
        (None, None) => (
            format!(
                "{file}: the reverb and delay every instrument feeds. \
                 Every tab plays through the space open here."
            ),
            theme::TEXT,
        ),
    };
    text(
        d,
        &intro,
        Vector2::new(PANEL_X + 10.0, PANEL_Y + 30.0),
        intro_color,
    );

    let layout = knob_layout();
    let enabled = doc.read_only().is_none();
    for (i, (knob, c)) in layout.iter().enumerate() {
        if i == 0 || layout[i - 1].0.section() != knob.section() {
            let title = knob.section().key().to_uppercase();
            let at = Vector2::new(c.x - KNOB_RADIUS, c.y - KNOB_RADIUS - 50.0);
            text(d, &title, at, theme::TEXT_DIM);
        }
        let value = knob.get(doc.sends());
        let n = knob.scale().to_n(value);
        encoder::draw(d, *c, KNOB_RADIUS, n, color(*knob), enabled, false);
        let label = knob.key().to_uppercase();
        let y = c.y + KNOB_RADIUS + 10.0;
        text(
            d,
            &label,
            Vector2::new(centred(&label, c.x), y),
            theme::TEXT_DIM,
        );
        let shown = knob.format(value);
        let at = Vector2::new(centred(&shown, c.x), y + SMALL + 2.0);
        text(d, &shown, at, theme::TEXT);
    }

    let mut y = KNOB_Y + KNOB_RADIUS + 90.0;
    for warning in &state.warnings {
        text(d, warning, Vector2::new(PANEL_X + 10.0, y), theme::DANGER);
        y += SMALL + 4.0;
    }

    let hint = if state.naming.is_some() {
        "type the name   enter: done   esc: cancel"
    } else if doc.can_undo() {
        "drag/wheel turn  ^ fine  shift snap  double-click type  right-click reset  ^Z undo"
    } else {
        "drag/wheel turn  ^ fine  shift snap  double-click type  right-click reset"
    };
    text(
        d,
        hint,
        Vector2::new(PANEL_X + 10.0, HINT_Y),
        theme::TEXT_MUTED,
    );

    toast.or_else(|| draw_entry(d, state, &layout))
}

/// Draws an open text box under its knob, and sets the typed value once
/// it is committed; the toast, if any.
fn draw_entry(
    d: &mut RaylibDrawHandle,
    state: &mut State,
    layout: &[(Knob, Vector2)],
) -> Option<String> {
    let entry = state.entry.as_mut()?;
    let c = layout
        .iter()
        .find(|(k, _)| *k == entry.key)
        .map_or(Vector2::zero(), |(_, c)| *c);
    let bounds = Rectangle::new(c.x - 44.0, c.y + KNOB_RADIUS + 4.0, 88.0, 30.0);
    let typed = match entry.draw(d, bounds)? {
        Entry::Cancel => {
            state.entry = None;
            return None;
        }
        Entry::Commit(typed) => typed,
    };
    let knob = entry.key;
    state.entry = None;
    match parse_value(&typed) {
        Some(v) => state.run(Command::Set(knob, v)),
        None => Some(format!("`{}` isn't a {} value", typed.trim(), knob.key())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_knobs_fit_the_panel_without_touching() {
        let layout = knob_layout();
        for pair in layout.windows(2) {
            assert!(pair[0].1.x + KNOB_RADIUS * 2.0 < pair[1].1.x);
        }
        let last = layout[layout.len() - 1].1;
        assert!(last.x + KNOB_RADIUS < PANEL_X + PANEL_W);
        assert!(layout[0].1.x - KNOB_RADIUS > PANEL_X);
    }

    #[test]
    fn many_spaces_wrap_into_rows_left_of_the_file_buttons_and_above_the_knobs() {
        let rects = picker_rects([80.0; 14]);
        assert_eq!(rects.len(), 14);
        assert!(rects.iter().any(|r| r.y > PICKER_Y), "it wraps");
        let titles_y = KNOB_Y - KNOB_RADIUS - 50.0;
        for r in &rects {
            assert!(r.x >= PICKER_LEFT && r.x + r.width < file_buttons()[0].x);
            assert!(r.y + r.height < titles_y);
        }
        let last = file_buttons()[2];
        assert!(last.x + last.width < PANEL_X + PANEL_W);
    }
}
