//! The Sends tab: a picker of the project's **spaces** (ADR 0029), and a
//! knob for each setting of the open one (ADR 0027), the reverb's and the
//! delay's. The open space is the one the whole tools window plays
//! through. Every finished change is saved to its file at once, and the
//! spaces' live reload hands the new settings to the mixer, so previewing
//! an instrument plays through them. The tab plays nothing itself. The document
//! lives in [`sends_doc`](super::sends_doc); this module only turns input
//! into its commands and draws it.

use super::encoder::{self, Action, Encoders, Entry, TextEntry};
use super::instrument_doc::Field;
use super::sends_doc::{Command, Knob, SendsEditor, parse_value, space_file, space_label};
use super::{HINT_Y, PANEL_H, PANEL_W, PANEL_X, PANEL_Y, theme};
use crate::sends::Section;
use sola_raylib::prelude::*;
use std::path::Path;

const SMALL: f32 = (crate::font::MONOGRAM_SIZE * 2) as f32;
const KNOB_RADIUS: f32 = 34.0;
/// Room between two knobs' centres, and the gap between the two sends.
const KNOB_STEP: f32 = 120.0;
const GROUP_GAP: f32 = 80.0;
const KNOB_Y: f32 = PANEL_Y + 220.0;
const FIRST_X: f32 = PANEL_X + 120.0;
/// The space picker's row of buttons, between the intro and the knobs.
const PICKER_Y: f32 = PANEL_Y + 70.0;
const PICKER_H: f32 = 36.0;
const PICKER_PADDING: f32 = 24.0;
const PICKER_GAP: f32 = 6.0;

pub(super) struct State {
    editor: SendsEditor,
    /// The reader's warnings about the file as last opened.
    warnings: Vec<String>,
    encoders: Encoders<Knob>,
    entry: Option<TextEntry<Knob>>,
}

impl State {
    pub(super) fn new(project: Option<&Path>) -> Self {
        let (editor, warnings) = SendsEditor::open(project, crate::audio_engine::engine());
        State {
            editor,
            warnings,
            encoders: Encoders::new(),
            entry: None,
        }
    }

    /// Whether a knob's text box takes the keys.
    pub(super) fn is_typing(&self) -> bool {
        self.entry.is_some()
    }

    /// **Live reload**: picks up an outside change to `sends.lua`.
    pub(super) fn poll(&mut self) {
        if let Some(warnings) = self.editor.poll() {
            self.warnings = warnings;
            self.entry = None;
        }
    }

    fn run(&mut self, command: Command) -> Option<String> {
        self.editor.run(command).err()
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
/// wide: one row under the intro, the default first.
fn picker_rects(widths: impl IntoIterator<Item = f32>) -> Vec<Rectangle> {
    let mut x = PANEL_X + 10.0;
    widths
        .into_iter()
        .map(|w| {
            let rect = Rectangle::new(x, PICKER_Y, w + PICKER_PADDING, PICKER_H);
            x += rect.width + PICKER_GAP;
            rect
        })
        .collect()
}

/// A knob's colour: the instrument editor's colour for the level that
/// feeds the same send.
fn color(knob: Knob) -> Color {
    match knob.section() {
        Section::Reverb => Field::Reverb.color(),
        Section::Delay => Field::DelaySend.color(),
    }
}

/// Turns the knobs' mouse actions and Ctrl+Z into commands; the toast,
/// if any.
pub(super) fn handle_input(rl: &mut RaylibHandle, state: &mut State) -> Option<String> {
    if state.is_typing() {
        return None;
    }
    let ctrl = rl.is_key_down(KeyboardKey::KEY_LEFT_CONTROL)
        || rl.is_key_down(KeyboardKey::KEY_RIGHT_CONTROL);
    let mut toast = None;
    if ctrl && rl.is_key_pressed(KeyboardKey::KEY_Z) {
        toast = state.run(Command::Undo);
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
    for ((space, label), rect) in labels.iter().zip(picker_rects(widths)) {
        if super::tab_button(d, rect, label, *space == open) && *space != open {
            picked = Some(space.clone());
        }
    }
    if let Some(space) = picked {
        match state.editor.open_space(space.as_deref()) {
            Ok(warnings) => {
                state.warnings = warnings;
                state.entry = None;
            }
            Err(e) => toast = Some(e),
        }
    }

    let doc = state.editor.doc();
    let file = space_file(state.editor.space());
    let intro = match doc.read_only() {
        Some(reason) => format!("{file} is read-only: {reason}"),
        None => format!(
            "{file}: the reverb and delay every instrument feeds. \
             Every tab plays through the space open here."
        ),
    };
    let intro_color = if doc.read_only().is_some() {
        theme::DANGER
    } else {
        theme::TEXT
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

    let hint = if doc.can_undo() {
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
}
