//! Where the instrument editor puts its controls, as pure functions so
//! the layout is tested without a window. Top to bottom in the editing
//! area right of the file list:
//!
//! - the name row: the file name, Preset ..., Play, Undo and Revert;
//! - the part row: PART 1 / PART 2 tabs, with the button that adds a part
//!   in PART 2's place while there is one, then Copy, Paste and remove,
//!   the model button, and for a 6-op FM part the DX7 voice button;
//! - the screen ([`SCREEN`]), where the pickers open, the samples picker
//!   with Assign right of its list;
//! - the encoders, with Randomize and Mutate right of them;
//! - the bank row: one button per bank the part has;
//! - the modulator row: the slots, add and remove, and the selected
//!   modulator's kind;
//! - the detail row: the part's filter, low-pass gate and pin toggles,
//!   then the selected modulator's destination, LFO shape and sync.
//!
//! Under the file list, the file buttons in two rows: New ..., Dup and
//! Delete, then Bounce, Bounce all and WET.

use super::super::editor_file::LIST_ROW_H;
use super::super::{HINT_Y, PANEL_Y};
use sola_raylib::prelude::{Rectangle, Vector2};

/// The editing area right of the file list.
pub(crate) const EDIT_X: f32 = 430.0;
pub(crate) const EDIT_W: f32 = 810.0;
/// The name row.
pub(crate) const ROW_Y: f32 = PANEL_Y + 70.0;
/// A control row's height.
pub(crate) const ROW_H: f32 = 30.0;
/// The gap between two controls in a row, and a toggle group's padding.
const GAP: f32 = 8.0;
const GROUP_PAD: f32 = 2.0;

pub(crate) const PART_Y: f32 = ROW_Y + 34.0;
pub(crate) const SCREEN: Rectangle = Rectangle {
    x: EDIT_X,
    y: PART_Y + ROW_H + 10.0,
    width: EDIT_W,
    height: 210.0,
};
pub(crate) const KNOB_RADIUS: f32 = 34.0;
const KNOB_PITCH: f32 = 160.0;
pub(crate) const KNOB_Y: f32 = SCREEN.y + SCREEN.height + 50.0;
pub(crate) const STRIP_Y: f32 = KNOB_Y + KNOB_RADIUS + 22.0;
pub(crate) const MODS_Y: f32 = STRIP_Y + ROW_H + 8.0;
pub(crate) const DETAIL_Y: f32 = MODS_Y + ROW_H + 8.0;
/// The piano hint's line, under the detail row.
pub(crate) const PIANO_HINT_Y: f32 = HINT_Y - 30.0;

/// The file list, left of the editing area, down to the file buttons.
pub(crate) const LIST_X: f32 = 30.0;
pub(crate) const LIST_W: f32 = 360.0;
/// The two rows of file buttons, under the file list.
const BOUNCE_Y: f32 = HINT_Y - 20.0 - ROW_H;
const FILES_Y: f32 = BOUNCE_Y - GAP - ROW_H;
pub(crate) const LIST_H: f32 = FILES_Y - GAP - ROW_Y;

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

/// `text` broken between words into lines that fit the editing area, 12
/// pixels a letter.
pub(crate) fn lines(text: &str) -> Vec<String> {
    const LETTERS: usize = (EDIT_W / 12.0) as usize;
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.len() + 1 + word.len() <= LETTERS => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines
}

/// Randomize and Mutate, right of the encoders, and Assign.
const SIDE_W: f32 = 120.0;
const SIDE_H: f32 = 32.0;

fn rect(x: f32, y: f32, w: f32) -> Rectangle {
    Rectangle::new(x, y, w, ROW_H)
}

/// The rectangle right after `r` in its row.
fn after(r: Rectangle, w: f32) -> Rectangle {
    rect(r.x + r.width + GAP, r.y, w)
}

/// A toggle group's first item at `first`, and the whole group of `n`.
#[cfg(test)]
fn group(first: Rectangle, n: usize) -> Rectangle {
    let n = n as f32;
    Rectangle::new(
        first.x,
        first.y,
        first.width * n + GROUP_PAD * (n - 1.0),
        first.height,
    )
}

/// The PART 1 and PART 2 tabs, a toggle group.
pub(crate) fn part_tabs() -> Rectangle {
    rect(EDIT_X, PART_Y, 74.0)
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
    after(paste_part(), 34.0)
}

/// Opens the model picker.
pub(crate) fn source_button() -> Rectangle {
    after(remove_part(), 242.0)
}

/// Opens the DX7 voice picker, shown for a 6-op FM part.
pub(crate) fn dx7_button() -> Rectangle {
    after(source_button(), 216.0)
}

/// A sample part's play mode (a combo box), where a model part's DX7
/// voice or words go.
pub(crate) fn play_mode_combo() -> Rectangle {
    dx7_button()
}

/// Where the pickers open: over the screen.
pub(crate) fn picker() -> Rectangle {
    Rectangle::new(
        SCREEN.x + 8.0,
        SCREEN.y + 8.0,
        SCREEN.width / 2.0,
        SCREEN.height - 16.0,
    )
}

/// How many whole rows the picker's list shows.
pub(crate) const PICKER_ROWS: usize = ((SCREEN.height - 16.0) / LIST_ROW_H) as usize;

/// Assigns the samples picker's highlighted sample to the part, right of
/// the list.
pub(crate) fn assign_button() -> Rectangle {
    let r = picker();
    Rectangle::new(r.x + r.width + GAP, r.y, SIDE_W, SIDE_H)
}

/// The centre of encoder `slot` (0 to 3).
pub(crate) fn knob_center(slot: usize) -> Vector2 {
    let mid = EDIT_X + EDIT_W / 2.0;
    Vector2::new(mid + (slot as f32 - 1.5) * KNOB_PITCH, KNOB_Y)
}

/// The name row's buttons: their widths, and the gap between two of
/// them.
const REVERT_W: f32 = 210.0;
const PRESET_W: f32 = 140.0;
const NAME_BUTTON_W: f32 = 80.0;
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
    Rectangle::new(EDIT_X + EDIT_W - REVERT_W, ROW_Y - 6.0, REVERT_W, SIDE_H)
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
pub(crate) fn preset_button() -> Rectangle {
    left_of(play_button(), PRESET_W)
}

/// Randomize and Mutate, right of the encoders.
pub(crate) fn randomize_button() -> Rectangle {
    Rectangle::new(
        EDIT_X + EDIT_W - SIDE_W,
        KNOB_Y - SIDE_H - 4.0,
        SIDE_W,
        SIDE_H,
    )
}

pub(crate) fn mutate_button() -> Rectangle {
    Rectangle::new(EDIT_X + EDIT_W - SIDE_W, KNOB_Y + 4.0, SIDE_W, SIDE_H)
}

/// The most banks a part has (a filtered, gated model part of two, an
/// ADSR modulator selected).
#[cfg(test)]
const MAX_BANKS: usize = 9;

/// The button of the part's `i`th bank.
pub(crate) fn bank_button(i: usize) -> Rectangle {
    rect(EDIT_X + i as f32 * 78.0, STRIP_Y, 74.0)
}

/// Modulator slot tab `i` (0 to 3).
pub(crate) fn mod_slot(i: usize) -> Rectangle {
    const W: f32 = 36.0;
    rect(EDIT_X + i as f32 * (W + GROUP_PAD), MODS_Y, W)
}

/// Adds an envelope modulator, an LFO, and removes the selected one.
pub(crate) fn add_envelope() -> Rectangle {
    after(mod_slot(3), 58.0)
}

pub(crate) fn add_lfo() -> Rectangle {
    after(add_envelope(), 58.0)
}

pub(crate) fn remove_mod() -> Rectangle {
    after(add_lfo(), 34.0)
}

/// The selected modulator's AHD / ADSR / DRUM / LFO, a toggle group. The
/// level envelope's has no LFO.
pub(crate) fn kind_group() -> Rectangle {
    after(remove_mod(), 58.0)
}

/// The part's filter type (a combo box), its low-pass gate and pin.
pub(crate) fn filter_combo() -> Rectangle {
    rect(EDIT_X, DETAIL_Y, 150.0)
}

pub(crate) fn gate_toggle() -> Rectangle {
    after(filter_combo(), 64.0)
}

pub(crate) fn pin_toggle() -> Rectangle {
    after(gate_toggle(), 64.0)
}

/// The selected modulator's destination, LFO shape and sync (combo
/// boxes).
pub(crate) fn dest_combo() -> Rectangle {
    after(pin_toggle(), 150.0)
}

pub(crate) fn lfo_shape_combo() -> Rectangle {
    after(dest_combo(), 150.0)
}

pub(crate) fn sync_combo() -> Rectangle {
    after(lfo_shape_combo(), 150.0)
}

/// The whole extent of every control under the name row in the editing
/// area, by name and row, toggle groups whole.
#[cfg(test)]
fn every_control() -> Vec<(&'static str, Rectangle)> {
    let mut all = vec![
        ("part 1", part_tabs()),
        ("part 2", part_tab_2()),
        ("add part", add_part()),
        ("copy part", copy_part()),
        ("paste part", paste_part()),
        ("remove part", remove_part()),
        ("source", source_button()),
        ("dx7", dx7_button()),
        ("play mode", play_mode_combo()),
        ("randomize", randomize_button()),
        ("mutate", mutate_button()),
        ("add envelope", add_envelope()),
        ("add lfo", add_lfo()),
        ("remove mod", remove_mod()),
        ("kind", group(kind_group(), 4)),
        ("filter", filter_combo()),
        ("gate", gate_toggle()),
        ("pin", pin_toggle()),
        ("dest", dest_combo()),
        ("lfo shape", lfo_shape_combo()),
        ("sync", sync_combo()),
    ];
    all.extend((0..4).map(|i| ("mod slot", mod_slot(i))));
    all.extend((0..MAX_BANKS).map(|i| ("bank", bank_button(i))));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inside(inner: Rectangle, outer: Rectangle) -> bool {
        inner.x >= outer.x
            && inner.y >= outer.y
            && inner.x + inner.width <= outer.x + outer.width
            && inner.y + inner.height <= outer.y + outer.height
    }

    fn overlap(a: Rectangle, b: Rectangle) -> bool {
        a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
    }

    /// The editing area from the part row down to the piano hint.
    const AREA: Rectangle = Rectangle {
        x: EDIT_X,
        y: PART_Y,
        width: EDIT_W,
        height: PIANO_HINT_Y - PART_Y,
    };

    /// The name row's buttons, left to right.
    fn name_row() -> [(&'static str, Rectangle); 4] {
        [
            ("preset", preset_button()),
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
        // The font draws a letter 12 pixels wide.
        let room = preset_button().x - EDIT_X;
        let hint = "select an instrument".len() as f32 * 12.0;
        assert!(hint < room, "the name keeps the row's start: {room}");
    }

    #[test]
    fn every_control_fits_the_editing_area() {
        for (name, r) in every_control() {
            assert!(inside(r, AREA), "{name} {r:?} is outside {AREA:?}");
        }
    }

    /// Whether `a` and `b` never show together: a part has a play mode or
    /// a DX7 voice, and an instrument a second part or the button that adds
    /// one.
    fn alternatives(a: &str, b: &str) -> bool {
        let either = |x: &str, y: &[&str]| (a == x && y.contains(&b)) || (b == x && y.contains(&a));
        either("play mode", &["dx7"]) || either("add part", &["part 2"])
    }

    #[test]
    fn no_two_controls_that_show_together_overlap() {
        let mut all = every_control();
        all.extend(name_row());
        all.extend(file_buttons());
        all.push(("list", Rectangle::new(LIST_X, ROW_Y, LIST_W, LIST_H)));
        for (i, (a, ra)) in all.iter().enumerate() {
            for (b, rb) in &all[i + 1..] {
                if !alternatives(a, b) {
                    assert!(!overlap(*ra, *rb), "{a} {ra:?} overlaps {b} {rb:?}");
                }
            }
        }
    }

    #[test]
    fn a_long_reason_breaks_into_lines_that_fit_the_editing_area() {
        let reason = "part 2: its four modulators leave no slot for a level envelope; \
                      remove one, or aim an envelope at synth.LEVEL";
        let broken = lines(reason);
        assert_eq!(broken.len(), 2, "{broken:?}");
        assert!(broken.iter().all(|l| l.len() as f32 * 12.0 <= EDIT_W));
        assert_eq!(broken.join(" "), reason);
        assert_eq!(lines("short"), ["short"]);
    }

    #[test]
    fn the_part_row_s_labels_fit_their_buttons() {
        // The widest label of each, 12 pixels a letter.
        for (r, label) in [
            (part_tabs(), "PART 1"),
            (copy_part(), "Copy"),
            (paste_part(), "Paste"),
            (source_button(), "PHASE_DISTORTION ..."),
            (dx7_button(), "DX7 0123456789 ..."),
        ] {
            let text = label.len() as f32 * 12.0;
            assert!(r.width >= text, "{label} doesn't fit {r:?}");
        }
    }

    #[test]
    fn controls_stay_off_the_screen_and_the_encoders() {
        let knobs: Vec<Rectangle> = (0..4)
            .map(|i| {
                let c = knob_center(i);
                Rectangle::new(
                    c.x - KNOB_RADIUS,
                    c.y - KNOB_RADIUS,
                    KNOB_RADIUS * 2.0,
                    KNOB_RADIUS * 2.0,
                )
            })
            .collect();
        for (name, r) in every_control() {
            assert!(!overlap(r, SCREEN), "{name} is on the screen");
            for k in &knobs {
                assert!(!overlap(r, *k), "{name} is on an encoder");
            }
        }
        assert!(inside(picker(), SCREEN));
        assert!(inside(assign_button(), SCREEN));
        assert!(!overlap(assign_button(), picker()));
    }

    #[test]
    fn the_file_buttons_fit_under_the_file_list() {
        let under = ROW_Y + LIST_H;
        let column = Rectangle::new(LIST_X, under, LIST_W, HINT_Y - 20.0 - under);
        for (name, r) in file_buttons() {
            assert!(inside(r, column), "{name} {r:?} is outside {column:?}");
        }
        // The widest label of each column, 12 pixels a letter.
        for (r, label) in [
            (new_button(), "New ..."),
            (delete_button(), "Delete?"),
            (bounce_all_button(), "Bounce all"),
        ] {
            let text = label.len() as f32 * 12.0;
            assert!(r.width >= text, "{label} doesn't fit {r:?}");
        }
    }

    #[test]
    fn the_bank_row_holds_the_most_banks_a_part_has() {
        use crate::tools::instrument_banks::{View, banks};
        let fullest = View {
            filter: true,
            gate: true,
            paired: true,
            ..View::plain(crate::modulator::ModShape::Adsr)
        };
        assert_eq!(banks(&fullest).len(), MAX_BANKS);
    }
}
