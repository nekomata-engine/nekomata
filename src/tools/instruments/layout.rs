//! Where the instrument editor puts its controls, as pure functions so
//! the layout is tested without a window. Top to bottom in the editing
//! area right of the file list:
//!
//! - the name row: the file name, Preset ..., Play, Undo and Revert;
//! - the INSTRUMENT strip ([`STRIP`]): a small encoder for each of the
//!   instrument's settings, then the live output;
//! - the part row: PART 1 / PART 2 tabs, with the button that adds a part
//!   in PART 2's place while there is one, then Copy, Paste and Remove, the
//!   readout of the encoder being turned or hovered, Mutate and Randomize;
//! - the selected part's **sections** ([`section`]) in three rows: SOURCE
//!   and PITCH, then FILTER, LOW-PASS GATE and OUTPUT, then MODULATORS. Each
//!   has its name and choices on top, then its encoders ([`knobs`]), then a
//!   drawing if it has one. Each padlock sits beside what it keeps
//!   ([`lock_spots`]). The pickers open over the sections, the samples
//!   picker with Assign right of its list.
//!
//! Under the file list, the file buttons in two rows: New ..., Dup and
//! Delete, then Bounce, Bounce all and WET.

use super::super::editor_file::LIST_ROW_H;
use super::super::instrument_doc::{Document, Field, LEVEL_SLOT};
use super::super::instrument_roll::Lock;
use super::super::instrument_sections::{Section, View};
use super::super::{HINT_Y, PANEL_Y};
use crate::modulator::{MOD_SLOTS, ModSlots};
use sola_raylib::prelude::{Rectangle, Vector2};

/// The editing area right of the file list.
pub(crate) const EDIT_X: f32 = LIST_X + LIST_W + 14.0;
pub(crate) const EDIT_W: f32 = 880.0;
/// The name row.
pub(crate) const ROW_Y: f32 = PANEL_Y + 12.0;
/// A control row's height.
pub(crate) const ROW_H: f32 = 30.0;
/// The gap between two controls in a row, and a toggle group's padding.
const GAP: f32 = 8.0;
const GROUP_PAD: f32 = 2.0;

/// The INSTRUMENT strip: what belongs to the whole instrument.
pub(crate) const STRIP: Rectangle = Rectangle {
    x: EDIT_X,
    y: ROW_Y + 30.0,
    width: EDIT_W,
    height: 112.0,
};
/// The strip's texts: its name, whom it applies to, and the word before
/// the reverb and delay encoders.
pub(crate) const STRIP_TITLE: Vector2 = Vector2 {
    x: STRIP.x + 8.0,
    y: STRIP.y + 4.0,
};
/// What the strip says beside its name while there are two parts.
pub(crate) const BOTH_PARTS: &str = "both parts";
pub(crate) const STRIP_BOTH_PARTS: Vector2 = Vector2 {
    x: STRIP_TITLE.x + 140.0,
    y: STRIP_TITLE.y,
};
/// The word before the strip's send encoders.
pub(crate) const SENDS: &str = "sends";
pub(crate) const STRIP_SENDS: Vector2 = Vector2 {
    x: STRIP.x + 262.0,
    y: STRIP_ENCODER_Y - 12.0,
};
const STRIP_ENCODER_Y: f32 = STRIP.y + 56.0;
/// The live output, right of the strip's encoders.
pub(crate) const STRIP_TRACE: Rectangle = Rectangle {
    x: STRIP.x + 500.0,
    y: STRIP.y + 12.0,
    width: STRIP.width - 512.0,
    height: STRIP.height - 24.0,
};

pub(crate) const PART_Y: f32 = STRIP.y + STRIP.height + 6.0;
/// The selected part's tab: the frame around its sections.
pub(crate) const BODY: Rectangle = Rectangle {
    x: EDIT_X,
    y: PART_Y + ROW_H,
    width: EDIT_W,
    height: 3.0 * (SECTION_H + GAP) + GAP,
};
const SECTION_H: f32 = 112.0;
/// A section's row of choices, beside its name: how far down it starts, and
/// its height.
const HEAD_Y: f32 = 4.0;
const HEAD_H: f32 = 26.0;
/// How far down a section its encoders' centres are.
const SECTION_ENCODER_Y: f32 = 58.0;
/// The piano hint's line, under the part's tab.
pub(crate) const PIANO_HINT_Y: f32 = HINT_Y - 30.0;

/// The file list, left of the editing area, down to the file buttons.
pub(crate) const LIST_X: f32 = 30.0;
/// Wide enough for a name of 25 letters beside the scrollbar.
pub(crate) const LIST_W: f32 = 324.0;
/// Its top, under its heading.
pub(crate) const LIST_Y: f32 = PANEL_Y + 36.0;
/// The two rows of file buttons, under the file list.
const BOUNCE_Y: f32 = HINT_Y - 20.0 - ROW_H;
const FILES_Y: f32 = BOUNCE_Y - GAP - ROW_H;
pub(crate) const LIST_H: f32 = FILES_Y - GAP - LIST_Y;

/// The file button in column `column` (0 to 2) of the row at `y`.
fn file_button(column: usize, y: f32) -> Rectangle {
    let w = (LIST_W - 2.0 * GAP) / 3.0;
    rect(LIST_X + column as f32 * (w + GAP), y, w)
}

/// New ..., which opens the factory preset picker to create a file.
pub(crate) fn new_button() -> Rectangle {
    file_button(0, FILES_Y)
}

pub(crate) fn dup_button() -> Rectangle {
    file_button(1, FILES_Y)
}

pub(crate) fn delete_button() -> Rectangle {
    file_button(2, FILES_Y)
}

/// Bounces the open instrument, Bounces all of them, and WET, a toggle
/// that bounces the sends too.
pub(crate) fn bounce_button() -> Rectangle {
    file_button(0, BOUNCE_Y)
}

pub(crate) fn bounce_all_button() -> Rectangle {
    // Its label needs more than a third of the row.
    Rectangle {
        width: 136.0,
        ..file_button(1, BOUNCE_Y)
    }
}

pub(crate) fn wet_toggle() -> Rectangle {
    let x = bounce_all_button().x + bounce_all_button().width + GAP;
    rect(x, BOUNCE_Y, LIST_X + LIST_W - x)
}

/// The size of the editor's usual text: twice the font's own.
pub(crate) const TEXT_SIZE: f32 = crate::font::MONOGRAM_SIZE as f32 * 2.0;

/// How wide the editor's usual text draws a letter.
pub(crate) const LETTER_W: f32 = 12.0;

/// How many letters a control shows of its label: raygui cuts one that
/// reaches the border.
pub(crate) fn letters(r: Rectangle) -> usize {
    ((r.width - 2.0) / LETTER_W) as usize
}

/// `text` broken between words into lines of at most `letters`, and a word
/// longer than that broken too.
pub(crate) fn lines(text: &str, letters: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let chunks = |word: &str| -> Vec<String> {
        let chars: Vec<char> = word.chars().collect();
        chars
            .chunks(letters.max(1))
            .map(String::from_iter)
            .collect()
    };
    for word in text.split_whitespace().flat_map(chunks) {
        match lines.last_mut() {
            Some(line) if line.len() + 1 + word.len() <= letters => {
                line.push(' ');
                line.push_str(&word);
            }
            _ => lines.push(word),
        }
    }
    lines
}

/// `text`, its end cut to dots when it is longer than `letters`.
pub(crate) fn cut(text: &str, letters: usize) -> String {
    if text.chars().count() <= letters {
        return text.to_string();
    }
    let kept: String = text.chars().take(letters.saturating_sub(2)).collect();
    format!("{kept}..")
}

fn rect(x: f32, y: f32, w: f32) -> Rectangle {
    Rectangle::new(x, y, w, ROW_H)
}

/// The rectangle right after `r` in its row.
fn after(r: Rectangle, w: f32) -> Rectangle {
    rect(r.x + r.width + GAP, r.y, w)
}

/// The PART 1 and PART 2 tabs, a toggle group.
pub(crate) fn part_tabs() -> Rectangle {
    rect(EDIT_X, PART_Y, 80.0)
}

/// The PART 2 tab, the group's second.
fn part_tab_2() -> Rectangle {
    let first = part_tabs();
    Rectangle {
        x: first.x + first.width + GROUP_PAD,
        ..first
    }
}

/// Adds a second part: where its tab then goes.
pub(crate) fn add_part() -> Rectangle {
    part_tab_2()
}

/// Copies the selected part, and pastes the copied one over it.
pub(crate) fn copy_part() -> Rectangle {
    after(part_tab_2(), 60.0)
}

pub(crate) fn paste_part() -> Rectangle {
    after(copy_part(), 68.0)
}

/// Removes the selected part.
pub(crate) fn remove_part() -> Rectangle {
    after(paste_part(), 80.0)
}

/// Randomize, at the part row's right end, and Mutate before it.
pub(crate) fn randomize_button() -> Rectangle {
    const W: f32 = 116.0;
    rect(EDIT_X + EDIT_W - W, PART_Y, W)
}

pub(crate) fn mutate_button() -> Rectangle {
    const W: f32 = 82.0;
    rect(randomize_button().x - GAP - W, PART_Y, W)
}

/// The encoder being turned or hovered, in large text: the part row between
/// its buttons.
pub(crate) fn readout() -> Rectangle {
    let first = after(remove_part(), 0.0);
    rect(first.x, PART_Y, mutate_button().x - GAP - first.x)
}

/// Where `section` is: the strip, or its place in the part's tab.
pub(crate) fn section(section: Section) -> Rectangle {
    const SOURCE_W: f32 = 616.0;
    const FILTER_W: f32 = 264.0;
    const GATE_W: f32 = 252.0;
    let (row, left, width) = match section {
        Section::Instrument => return STRIP,
        Section::Source => (0, 0.0, Some(SOURCE_W)),
        Section::Pitch => (0, SOURCE_W + GAP, None),
        Section::Filter => (1, 0.0, Some(FILTER_W)),
        Section::Gate => (1, FILTER_W + GAP, Some(GATE_W)),
        Section::Output => (1, FILTER_W + GATE_W + 2.0 * GAP, None),
        Section::Modulators => (2, 0.0, None),
    };
    Rectangle {
        x: BODY.x + GAP + left,
        y: BODY.y + GAP + row as f32 * (SECTION_H + GAP),
        // The last of a row takes the rest of it.
        width: width.unwrap_or(BODY.width - 2.0 * GAP - left),
        height: SECTION_H,
    }
}

/// Where `section`'s name goes.
pub(crate) fn section_title(s: Section) -> Vector2 {
    if s == Section::Instrument {
        return STRIP_TITLE;
    }
    let r = section(s);
    Vector2::new(r.x + 8.0, r.y + HEAD_Y + 1.0)
}

/// The first choice beside `s`'s name, `w` wide.
fn beside_title(s: Section, w: f32) -> Rectangle {
    let name = s.name().len() as f32 * LETTER_W;
    let x = section_title(s).x + name + GAP;
    Rectangle::new(x, section(s).y + HEAD_Y, w, HEAD_H)
}

/// Every encoder the tab shows and its centre: the strip's, then the
/// sections' of a part showing `view`.
pub(crate) fn knobs(view: &View) -> Vec<(Field, Vector2)> {
    Section::ALL
        .into_iter()
        .flat_map(|s| {
            let fields = s.fields(view);
            let center = move |slot| knob_center(s, slot, fields.len(), view);
            fields.iter().enumerate().map(move |(i, f)| (*f, center(i)))
        })
        .collect()
}

/// The centre of encoder `slot` of the `count` in section `s`: spread over
/// its width, except where a drawing takes the right of it.
fn knob_center(s: Section, slot: usize, count: usize, view: &View) -> Vector2 {
    /// The distance between a sample's encoders, which have no padlocks,
    /// and between a modulator's, which do.
    const SAMPLE_PITCH: f32 = 66.0;
    let r = section(s);
    let i = slot as f32;
    let x = match s {
        // The sends stand apart from the others.
        Section::Instrument => [48.0, 130.0, 212.0, 362.0, 444.0][slot],
        Section::Source if view.sample => 41.0 + i * SAMPLE_PITCH,
        Section::Modulators => MOD_ENCODER_X + i * MOD_ENCODER_PITCH,
        _ => ((i + 0.5) * r.width / count as f32).round(),
    };
    let y = match s {
        Section::Instrument => STRIP_ENCODER_Y,
        _ => r.y + SECTION_ENCODER_Y,
    };
    Vector2::new(r.x + x, y)
}

/// A modulator's first encoder, and the distance to the next.
const MOD_ENCODER_X: f32 = 208.0;
const MOD_ENCODER_PITCH: f32 = 72.0;

/// Opens the model picker.
pub(crate) fn source_button() -> Rectangle {
    beside_title(Section::Source, 252.0)
}

/// What a model picks besides: a 6-op FM part's DX7 voice or a speech
/// part's words.
pub(crate) fn source_choice() -> Rectangle {
    let source = section(Section::Source);
    // Past the model's padlock.
    let x = source_button().x + source_button().width + 2.0 * LOCK_GAP + LOCK_W;
    Rectangle {
        x,
        width: source.x + source.width - GAP - x,
        ..source_button()
    }
}

/// A sample part's play mode (a combo box). Its source has no padlock.
pub(crate) fn play_mode_combo() -> Rectangle {
    let choice = source_choice();
    let x = source_button().x + source_button().width + GAP;
    Rectangle {
        x,
        width: choice.x + choice.width - x,
        ..choice
    }
}

/// A sample part's waveform, right of its encoders.
pub(crate) const WAVE_W: f32 = 262.0;
pub(crate) fn waveform() -> Rectangle {
    let r = section(Section::Source);
    Rectangle::new(r.x + r.width - GAP - WAVE_W, r.y + 36.0, WAVE_W, 68.0)
}

/// The toggles of the part's pin and its low-pass gate, and its filter's
/// type (a combo box).
pub(crate) fn pin_toggle() -> Rectangle {
    beside_title(Section::Pitch, 48.0)
}

pub(crate) fn gate_toggle() -> Rectangle {
    beside_title(Section::Gate, 52.0)
}

pub(crate) fn filter_combo() -> Rectangle {
    beside_title(Section::Filter, 160.0)
}

/// What the padlock in PITCH keeps, in small text before it.
pub(crate) const NEW_ENVELOPE: &str = "new envelope";
pub(crate) fn new_envelope_label() -> Rectangle {
    let w = NEW_ENVELOPE.len() as f32 * LETTER_W / 2.0;
    let r = section(Section::Pitch);
    let x = r.x + r.width - GAP - LOCK_W - LOCK_GAP - w;
    Rectangle::new(x, r.y + HEAD_Y + 7.0, w, LETTER_W)
}

/// Modulator slot tab `i` (0 to 3): the level envelope's, then three wide
/// enough for the longest destination.
pub(crate) fn mod_slot(i: usize) -> Rectangle {
    const LEVEL_W: f32 = 88.0;
    const W: f32 = 146.0;
    let r = section(Section::Modulators);
    let first = Rectangle::new(r.x + 131.0, r.y + HEAD_Y, LEVEL_W, HEAD_H);
    match i {
        0 => first,
        _ => Rectangle {
            x: first.x + LEVEL_W + GROUP_PAD + (i - 1) as f32 * (W + GROUP_PAD),
            width: W,
            ..first
        },
    }
}

/// Adds an envelope modulator, an LFO, and removes the selected one.
pub(crate) fn add_envelope() -> Rectangle {
    let last = mod_slot(3);
    Rectangle {
        x: last.x + last.width + 4.0,
        width: 54.0,
        ..last
    }
}

pub(crate) fn add_lfo() -> Rectangle {
    let r = add_envelope();
    Rectangle {
        x: r.x + r.width + 4.0,
        ..r
    }
}

pub(crate) fn remove_mod() -> Rectangle {
    let r = add_lfo();
    Rectangle {
        x: r.x + r.width + 4.0,
        width: 76.0,
        ..r
    }
}

/// The selected modulator's two lines of choices: how far down MODULATORS
/// each is, and how high.
const MOD_LINES: [f32; 2] = [40.0, 74.0];
const MOD_LINE_H: f32 = 28.0;

fn mod_line(line: usize, x: f32, w: f32) -> Rectangle {
    let r = section(Section::Modulators);
    Rectangle::new(r.x + x, r.y + MOD_LINES[line], w, MOD_LINE_H)
}

/// How wide the box with a combo box's place in its choices is (`2/5`),
/// with its gap.
pub(crate) const COMBO_COUNT_W: f32 = 40.0;
#[cfg(test)]
const COMBO_GAP: f32 = 2.0;

/// The selected modulator's AHD / ADSR / DRUM / LFO, and under it its
/// destination (combo boxes). The level envelope's kind has no LFO.
pub(crate) fn kind_combo() -> Rectangle {
    mod_line(0, GAP, 136.0)
}

pub(crate) fn dest_combo() -> Rectangle {
    mod_line(1, GAP, 164.0)
}

/// An LFO's shape and sync (combo boxes), right of its encoders, each after
/// its name.
pub(crate) fn lfo_shape_combo() -> Rectangle {
    mod_line(0, 400.0, 180.0)
}

pub(crate) fn sync_combo() -> Rectangle {
    mod_line(1, 400.0, 180.0)
}

/// Where the name of an LFO's `combo` goes.
pub(crate) fn combo_label(combo: Rectangle) -> Vector2 {
    Vector2::new(combo.x - 68.0, combo.y + 2.0)
}

/// The selected modulator's drawing, right of its encoders.
pub(crate) fn mod_drawing() -> Rectangle {
    let r = section(Section::Modulators);
    let x = r.x + MOD_ENCODER_X + 6.0 * MOD_ENCODER_PITCH - 24.0;
    Rectangle::new(x, r.y + 38.0, r.x + r.width - GAP - x, 66.0)
}

/// A padlock's place, and the gap before one beside a control.
const LOCK_W: f32 = 16.0;
const LOCK_H: f32 = 20.0;
const LOCK_GAP: f32 = 4.0;

/// The padlock right of control `r`.
fn lock_beside(r: Rectangle) -> Rectangle {
    let y = r.y + (r.height - LOCK_H) / 2.0;
    Rectangle::new(r.x + r.width + LOCK_GAP, y, LOCK_W, LOCK_H)
}

/// Whether the part has room for a pitch envelope and has none: Randomize
/// may then add one, and the amount's padlock, with no encoder to sit
/// beside, is in PITCH.
fn may_gain_pitch_envelope(doc: &Document) -> bool {
    let part = doc.patch().part(doc.at().part);
    let full = |m: &ModSlots| m.count() == MOD_SLOTS;
    !Lock::PitchTime.applies_to(part) && !part.mods.as_ref().is_some_and(full)
}

/// The padlocks `doc`'s selected part shows and where each sits: beside what
/// it keeps, so a modulator's only while that modulator is selected.
pub(crate) fn lock_spots(doc: &Document) -> Vec<(Lock, Rectangle)> {
    let at = doc.at();
    let mut spots = Vec::new();
    if Lock::Model.applies_to(doc.patch().part(at.part)) {
        spots.push((Lock::Model, lock_beside(source_button())));
    }
    if at.slot == LEVEL_SLOT {
        spots.push((Lock::Shape, lock_beside(kind_combo())));
    }
    if may_gain_pitch_envelope(doc) {
        let lock = lock_beside(new_envelope_label());
        spots.push((Lock::PitchAmount, lock));
    }
    for (field, c) in knobs(&View::of(doc)) {
        if let Some(lock) = Lock::of(doc, field) {
            spots.push((lock, Rectangle::new(c.x + 26.0, c.y - 20.0, LOCK_W, LOCK_H)));
        }
    }
    spots
}

/// The padlock under `point`, if any.
pub(crate) fn lock_at(point: Vector2, doc: &Document) -> Option<Lock> {
    lock_spots(doc)
        .into_iter()
        .find(|(_, r)| r.check_collision_point_rec(point))
        .map(|(lock, _)| lock)
}

/// Where the pickers open: over the sections, under the part's source. They
/// take no input under it.
pub(crate) fn picker() -> Rectangle {
    let y = source_button().y + HEAD_H + GAP;
    let bottom = BODY.y + BODY.height - GAP;
    Rectangle::new(BODY.x + 2.0 * GAP, y, EDIT_W / 2.0, bottom - y)
}

/// How many whole rows the picker's list shows.
pub(crate) const PICKER_ROWS: usize =
    ((BODY.height - 3.0 * GAP - HEAD_Y - HEAD_H) / LIST_ROW_H) as usize;

/// Assigns the samples picker's highlighted sample to the part, right of
/// the list.
pub(crate) fn assign_button() -> Rectangle {
    let r = picker();
    Rectangle::new(r.x + r.width + GAP, r.y + GAP, 120.0, NAME_BUTTON_H)
}

/// What an open picker covers: its list, and Assign when it `assigns`.
pub(crate) fn picker_panel(assigns: bool) -> Rectangle {
    let list = picker();
    let right = match assigns {
        true => assign_button().x + assign_button().width,
        false => list.x + list.width,
    };
    Rectangle::new(
        list.x - GAP,
        // Over the whole dials, a selected one's ring included.
        list.y - GAP + 1.0,
        right + GAP - (list.x - GAP),
        list.height + 1.5 * GAP,
    )
}

/// The name row's buttons: their widths, and the gap between two of
/// them.
const REVERT_W: f32 = 210.0;
const FACTORY_PRESET_W: f32 = 140.0;
const NAME_BUTTON_W: f32 = 80.0;
const NAME_BUTTON_H: f32 = 32.0;
const NAME_GAP: f32 = 10.0;

/// The rectangle `w` wide right before `r` in its row, a name-row gap
/// from it: the mirror of [`after`].
fn left_of(r: Rectangle, w: f32) -> Rectangle {
    Rectangle {
        x: r.x - NAME_GAP - w,
        width: w,
        ..r
    }
}

/// Revert to saved, at the name row's right end.
pub(crate) fn revert_button() -> Rectangle {
    Rectangle::new(
        EDIT_X + EDIT_W - REVERT_W,
        ROW_Y - 6.0,
        REVERT_W,
        NAME_BUTTON_H,
    )
}

/// Undo, on the name row left of Revert.
pub(crate) fn undo_button() -> Rectangle {
    left_of(revert_button(), NAME_BUTTON_W)
}

/// Play, on the name row left of Undo.
pub(crate) fn play_button() -> Rectangle {
    left_of(undo_button(), NAME_BUTTON_W)
}

/// Preset ..., on the name row left of Play: opens the factory preset
/// picker to replace the open instrument.
pub(crate) fn factory_preset_button() -> Rectangle {
    left_of(play_button(), FACTORY_PRESET_W)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modulator::{LfoShape, ModDest};
    use crate::plaits::{FilterType, Model};
    use crate::sample::PlayMode;
    use crate::tools::encoder;
    use crate::tools::instrument_doc::{Command, apply, open_in};
    use crate::tools::instrument_sections::ModView;
    use sola_raylib::prelude::RaylibFont;

    fn inside(inner: Rectangle, outer: Rectangle) -> bool {
        inner.x >= outer.x
            && inner.y >= outer.y
            && inner.x + inner.width <= outer.x + outer.width
            && inner.y + inner.height <= outer.y + outer.height
    }

    fn overlap(a: Rectangle, b: Rectangle) -> bool {
        a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
    }

    /// The name row's buttons, left to right.
    fn name_row() -> [(&'static str, Rectangle); 4] {
        [
            ("preset", factory_preset_button()),
            ("play", play_button()),
            ("undo", undo_button()),
            ("revert", revert_button()),
        ]
    }

    /// The buttons under the file list.
    fn file_buttons() -> [(&'static str, Rectangle); 6] {
        [
            ("new", new_button()),
            ("dup", dup_button()),
            ("delete", delete_button()),
            ("bounce", bounce_button()),
            ("bounce all", bounce_all_button()),
            ("wet", wet_toggle()),
        ]
    }

    #[test]
    fn preset_play_undo_and_revert_share_the_name_row_in_order() {
        for pair in name_row().windows(2) {
            let ((a, ra), (b, rb)) = (pair[0], pair[1]);
            assert_eq!((ra.y, ra.height), (rb.y, rb.height), "{a} {b}");
            assert!(ra.x + ra.width < rb.x, "{a} {ra:?} reaches {b} {rb:?}");
        }
        let revert = revert_button();
        assert!(revert.x + revert.width <= EDIT_X + EDIT_W);
        let room = factory_preset_button().x - EDIT_X;
        // What New makes of the longest factory preset's name.
        let name = "drums_analog_snare_bright_1".len() as f32 * LETTER_W;
        assert!(name < room, "the name keeps the row's start: {room}");
    }

    fn doc(text: &str, commands: &[Command]) -> Document {
        let doc = Document::new(open_in(text, None).unwrap_or_else(|e| panic!("{text}: {e}")));
        commands.iter().cloned().fold(doc, apply)
    }

    const LFO: &str = "{ lfo = synth.LFO_SINE, rate = 3 }";

    /// Every kind of part, each with the most that can show together.
    fn every_kind() -> Vec<(String, Document)> {
        let voices = [
            "model = synth.VA",
            "model = synth.SIX_OP",
            "model = synth.SPEECH",
            "sample = \"kick\", slices = 8",
        ];
        let synced = "{ lfo = synth.LFO_SINE, sync = synth.SYNC_1_4 }";
        let pitch = "{ shape = synth.ADSR, dest = synth.PITCH, amount = 12 }";
        let mods = format!("{{ shape = synth.ADSR }}, {LFO}, {synced}, {pitch}");
        let mut all = Vec::new();
        for voice in voices {
            for part in [
                format!("{{ {voice}, mods = {{ {mods} }} }}"),
                // With room for a pitch envelope.
                format!("{{ {voice}, mods = {{ {{ shape = synth.DRUM }}, {LFO} }} }}"),
            ] {
                let second = "{ model = synth.VA }";
                for parts in [part.clone(), format!("{part}, {second}")] {
                    for slot in 0..4 {
                        let text = format!("return {{ parts = {{ {parts} }} }}");
                        let doc = doc(&text, &[Command::SelectMod(slot)]);
                        all.push((format!("{text} on slot {slot}"), doc));
                    }
                }
            }
        }
        all
    }

    /// Everything `doc`'s selected part shows in `s`, by name.
    fn shown(doc: &Document, s: Section) -> Vec<(String, Rectangle)> {
        let view = View::of(doc);
        let part = doc.patch().part(doc.at().part);
        let text =
            |at: Vector2, s: &str| Rectangle::new(at.x, at.y, s.len() as f32 * LETTER_W, TEXT_SIZE);
        let mut all = vec![(s.name(), text(section_title(s), s.name()))];
        match s {
            Section::Instrument => all.extend([
                (BOTH_PARTS, text(STRIP_BOTH_PARTS, BOTH_PARTS)),
                (SENDS, text(STRIP_SENDS, SENDS)),
                ("live output", STRIP_TRACE),
            ]),
            Section::Source => {
                all.push(("source", source_button()));
                if view.sample {
                    all.push(("play mode", play_mode_combo()));
                    all.push(("waveform", waveform()));
                } else if matches!(part.model, Model::SixOp | Model::Speech) {
                    all.push(("choice", source_choice()));
                }
            }
            Section::Pitch => {
                all.push(("pin", pin_toggle()));
                if may_gain_pitch_envelope(doc) {
                    all.push(("new envelope", new_envelope_label()));
                }
            }
            Section::Filter => all.push(("type", filter_combo())),
            Section::Gate => all.push(("gate", gate_toggle())),
            Section::Output => {}
            Section::Modulators => {
                all.extend([
                    ("slot 1", mod_slot(0)),
                    ("slot 2", mod_slot(1)),
                    ("slot 3", mod_slot(2)),
                    ("slot 4", mod_slot(3)),
                    ("+ENV", add_envelope()),
                    ("+LFO", add_lfo()),
                    ("remove", remove_mod()),
                    ("kind", kind_combo()),
                    ("destination", dest_combo()),
                    ("drawing", mod_drawing()),
                ]);
                if matches!(view.modulator, Some(ModView::Lfo { .. })) {
                    for (name, combo) in [("shape", lfo_shape_combo()), ("sync", sync_combo())] {
                        all.push((name, combo));
                        all.push((name, text(combo_label(combo), name)));
                    }
                }
            }
        }
        let mut all: Vec<(String, Rectangle)> =
            all.into_iter().map(|(n, r)| (n.to_string(), r)).collect();
        let fields = s.fields(&view);
        for (field, c) in knobs(&view) {
            if fields.contains(&field) {
                let [dial, words] = encoder::small_bounds(c);
                all.push((format!("{field:?}"), dial));
                all.push((format!("{field:?}'s words"), words));
            }
        }
        all
    }

    /// Everything that shows with `doc` open.
    fn everything(doc: &Document) -> Vec<(String, Rectangle)> {
        let mut all: Vec<(String, Rectangle)> = Section::ALL
            .into_iter()
            .flat_map(|s| shown(doc, s))
            .collect();
        let locks = lock_spots(doc);
        all.extend(
            locks
                .into_iter()
                .map(|(l, r)| (format!("{l:?}'s padlock"), r)),
        );
        let second = match doc.patch().part_count() {
            2 => ("part 2", part_tab_2()),
            _ => ("add part", add_part()),
        };
        let rest = [
            ("part 1", part_tabs()),
            second,
            ("copy part", copy_part()),
            ("paste part", paste_part()),
            ("remove part", remove_part()),
            ("readout", readout()),
            ("mutate", mutate_button()),
            ("randomize", randomize_button()),
            ("list", Rectangle::new(LIST_X, LIST_Y, LIST_W, LIST_H)),
            (
                "piano hint",
                Rectangle::new(EDIT_X, PIANO_HINT_Y, EDIT_W, 24.0),
            ),
        ];
        let rows = rest.into_iter().chain(name_row()).chain(file_buttons());
        all.extend(rows.map(|(n, r)| (n.to_string(), r)));
        all
    }

    #[test]
    fn every_control_of_every_kind_of_part_fits_its_section() {
        for (what, doc) in every_kind() {
            for s in Section::ALL {
                for (name, r) in shown(&doc, s) {
                    assert!(
                        inside(r, section(s)),
                        "{name} {r:?} is outside {s:?}: {what}"
                    );
                }
            }
            for (lock, r) in lock_spots(&doc) {
                let holds = |s: &&Section| inside(r, section(**s));
                assert_eq!(Section::ALL.iter().filter(holds).count(), 1, "{lock:?}");
            }
        }
    }

    #[test]
    fn no_two_things_that_show_together_overlap() {
        for (what, doc) in every_kind() {
            let all = everything(&doc);
            for (i, (a, ra)) in all.iter().enumerate() {
                for (b, rb) in &all[i + 1..] {
                    assert!(!overlap(*ra, *rb), "{a} {ra:?} overlaps {b} {rb:?}: {what}");
                }
            }
        }
    }

    #[test]
    fn the_sections_fill_the_part_s_tab_without_touching() {
        let part = &Section::ALL[1..];
        for (i, a) in part.iter().enumerate() {
            assert!(inside(section(*a), BODY), "{a:?}");
            for b in &part[i + 1..] {
                assert!(!overlap(section(*a), section(*b)), "{a:?} {b:?}");
            }
        }
        assert_eq!(BODY.y, part_tabs().y + part_tabs().height);
        const { assert!(BODY.y + BODY.height <= PIANO_HINT_Y) };
    }

    /// The locks `text`'s first part shows with modulator `slot` selected.
    fn locks(text: &str, slot: usize) -> Vec<Lock> {
        let doc = doc(text, &[Command::SelectMod(slot)]);
        lock_spots(&doc).into_iter().map(|(lock, _)| lock).collect()
    }

    const MODULATED: &str = "return { model = synth.VA, mods = { { shape = synth.ADSR }, \
        { lfo = synth.LFO_SINE, rate = 3 }, \
        { shape = synth.AHD, dest = synth.PITCH, amount = 5 } } }";

    #[test]
    fn a_modulator_s_padlocks_show_only_while_it_is_selected() {
        use Field::*;
        let source = [
            Lock::Model,
            Lock::Field(Harmonics),
            Lock::Field(Timbre),
            Lock::Field(Morph),
            Lock::Field(Transpose),
        ];
        let level: Vec<Lock> = [Lock::Shape]
            .into_iter()
            .chain([ModAttack, ModHold, ModDecay, ModSustain, ModRelease].map(Lock::Level))
            .collect();
        let pitch = vec![Lock::PitchAmount, Lock::PitchTime];
        for (slot, own) in [(0, level), (1, vec![]), (2, pitch)] {
            let shown = locks(MODULATED, slot);
            let (mine, others): (Vec<Lock>, Vec<Lock>) =
                shown.iter().partition(|l| !source.contains(l));
            assert_eq!(mine, own, "slot {slot}");
            assert_eq!(others, source, "slot {slot}");
        }
    }

    #[test]
    fn a_sample_part_has_no_padlock_for_a_model() {
        let locks = locks("return { sample = \"kick\" }", 1);
        for gone in [Lock::Model, Lock::Field(Field::Harmonics)] {
            assert!(!locks.contains(&gone), "{gone:?}");
        }
        assert!(locks.contains(&Lock::Field(Field::Transpose)));
    }

    #[test]
    fn a_part_randomize_may_give_a_pitch_envelope_has_its_padlock_in_pitch() {
        let pitch = |text: &str| {
            let spots = lock_spots(&doc(text, &[]));
            let spot = spots.into_iter().find(|(l, _)| *l == Lock::PitchAmount);
            spot.map(|(_, r)| inside(r, section(Section::Pitch)))
        };
        assert_eq!(pitch("return { model = synth.VA }"), Some(true));
        assert_eq!(pitch(MODULATED), None, "its own is not selected");
        let full = format!(
            "return {{ model = synth.VA, mods = {{ {{ shape = synth.AHD }}, {LFO}, {LFO}, {LFO} }} }}"
        );
        assert_eq!(pitch(&full), None, "no slot is free");
    }

    #[test]
    fn a_click_on_a_padlock_finds_its_lock() {
        let doc = doc(MODULATED, &[]);
        for (lock, r) in lock_spots(&doc) {
            let centre = Vector2::new(r.x + r.width / 2.0, r.y + r.height / 2.0);
            assert_eq!(lock_at(centre, &doc), Some(lock));
        }
        for (_, c) in knobs(&View::of(&doc)) {
            assert_eq!(lock_at(c, &doc), None);
        }
    }

    #[test]
    fn the_pickers_open_inside_the_part_s_tab_under_its_source() {
        let panel = picker_panel(true);
        for r in [picker(), assign_button(), picker_panel(false)] {
            assert!(inside(r, panel), "{r:?}");
        }
        assert!(inside(panel, BODY));
        assert!(!overlap(assign_button(), picker()));
        assert!(!overlap(panel, source_button()));
        let rows = PICKER_ROWS as f32 * LIST_ROW_H;
        assert!((0.0..LIST_ROW_H).contains(&(picker().height - rows)));
    }

    #[test]
    fn a_long_reason_breaks_into_lines_that_fit_the_editing_area() {
        let reason = "part 2: its four modulators leave no slot for a level envelope; \
                      remove one, or aim an envelope at synth.LEVEL";
        let letters = (EDIT_W / LETTER_W) as usize;
        let broken = lines(reason, letters);
        assert_eq!(broken.len(), 2, "{broken:?}");
        assert!(broken.iter().all(|l| l.len() as f32 * LETTER_W <= EDIT_W));
        assert_eq!(broken.join(" "), reason);
        assert_eq!(lines("short", letters), ["short"]);
        assert_eq!(lines("no sfx/kick.wav", 6), ["no", "sfx/ki", "ck.wav"]);
    }

    #[test]
    fn a_text_too_long_for_its_place_ends_in_dots() {
        assert_eq!(cut("kick", 4), "kick");
        assert_eq!(cut("kick_deep", 6), "kick..");
    }

    #[test]
    fn every_label_fits_its_control() {
        let fits = |label: &str, r: Rectangle| {
            assert!(label.len() <= letters(r), "{label} doesn't fit {r:?}");
        };
        let in_combo = |label: &str, r: Rectangle| {
            let width = r.width - COMBO_COUNT_W - COMBO_GAP;
            fits(label, Rectangle { width, ..r });
        };
        for (name, _, _) in PlayMode::LUA_CONSTS {
            in_combo(name, play_mode_combo());
        }
        for (name, _, dest) in ModDest::LUA_CONSTS {
            in_combo(name, dest_combo());
            if *dest != ModDest::Level {
                fits(&format!("2 {name}"), mod_slot(1));
            }
        }
        for (name, _) in FilterType::LUA_CONSTS {
            in_combo(name, filter_combo());
        }
        for (name, _, _) in LfoShape::LUA_CONSTS {
            in_combo(name.trim_start_matches("LFO_"), lfo_shape_combo());
        }
        in_combo("ADSR", kind_combo());
        // The widest label of each, 12 pixels a letter.
        for (r, label) in [
            (part_tabs(), "PART 1"),
            (copy_part(), "Copy"),
            (paste_part(), "Paste"),
            (remove_part(), "Remove"),
            (mutate_button(), "Mutate"),
            (randomize_button(), "Randomize"),
            (pin_toggle(), "PIN"),
            (gate_toggle(), "OFF"),
            (mod_slot(0), "1 LEVEL"),
            (add_envelope(), "+ENV"),
            (add_lfo(), "+LFO"),
            (remove_mod(), "Remove"),
            (readout(), "start delay  60000ms"),
            (source_button(), "PHASE_DISTORTION ..."),
            (source_choice(), "DX7 0123456789 ..."),
        ] {
            fits(label, r);
        }
    }

    #[test]
    fn every_field_s_name_and_value_fit_under_a_small_encoder() {
        let font = crate::font::bundled_for_measuring();
        for field in Field::ALL {
            let (low, high) = field.limits();
            for text in [field.label().into(), field.format(low), field.format(high)] {
                let width = font.measure_text(&text, 12.0, 0.0).x;
                assert!(width <= encoder::SMALL_WIDTH, "{text} is {width} wide");
            }
        }
    }

    #[test]
    fn the_file_list_shows_the_names_of_the_repo_s_instruments_in_full() {
        // raygui's list: its borders and spacing, and the scrollbar a long
        // list has.
        const AROUND: f32 = 2.0 * 2.0 + 2.0 * 1.0 + 1.0 + 12.0;
        let font = crate::font::bundled_for_measuring();
        let mut names = 0;
        for pattern in [
            "examples",
            "site/community/tunes",
            "site/community/libraries",
        ] {
            for project in std::fs::read_dir(pattern).unwrap() {
                let Ok(files) = std::fs::read_dir(project.unwrap().path().join("instruments"))
                else {
                    continue;
                };
                for file in files {
                    let path = file.unwrap().path();
                    let name = path.file_stem().unwrap().to_str().unwrap();
                    let width = font.measure_text(name, 24.0, 0.0).x;
                    assert!(width + AROUND <= LIST_W, "{name} is {width} wide");
                    names += 1;
                }
            }
        }
        assert!(names > 100, "only {names} instruments found");
    }

    #[test]
    fn the_file_buttons_fit_under_the_file_list() {
        let under = LIST_Y + LIST_H;
        let column = Rectangle::new(LIST_X, under, LIST_W, HINT_Y - 20.0 - under);
        for (name, r) in file_buttons() {
            assert!(inside(r, column), "{name} {r:?} is outside {column:?}");
        }
        // The widest label of each column.
        for (r, label) in [
            (new_button(), "New ..."),
            (delete_button(), "Delete?"),
            (bounce_all_button(), "Bounce all"),
        ] {
            let text = label.len() as f32 * LETTER_W;
            assert!(r.width >= text, "{label} doesn't fit {r:?}");
        }
    }
}
