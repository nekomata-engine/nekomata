//! Where the instrument editor puts its controls, as pure functions so
//! the layout is tested without a window. Top to bottom in the editing
//! area right of the file list:
//!
//! - the name row: the file name, Play, Dup, Delete, Undo and Revert;
//! - the part row: PART 1 / PART 2 tabs, add and remove a part, the
//!   model button, and for a 6-op FM part the DX7 voice button;
//! - the screen ([`SCREEN`]), where the pickers open, the samples picker
//!   with Assign right of its list;
//! - the encoders, with the preset picker and New left of them and
//!   Randomize and Mutate right;
//! - the bank row: one button per bank the part has;
//! - the level row: FLAT / MODS, then the flat envelope's shape, or the
//!   modulator slots, add and remove, and the selected modulator's kind;
//! - the detail row: the part's filter, low-pass gate and pin toggles,
//!   then the selected modulator's destination, LFO shape and sync.
//!
//! Under the file list, the bounce row: Bounce, Bounce all and WET.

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
pub(crate) const LEVEL_Y: f32 = STRIP_Y + ROW_H + 8.0;
pub(crate) const DETAIL_Y: f32 = LEVEL_Y + ROW_H + 8.0;
/// The piano hint's line, under the detail row.
pub(crate) const PIANO_HINT_Y: f32 = HINT_Y - 30.0;

/// The file list, left of the editing area, down to the bounce row.
pub(crate) const LIST_X: f32 = 30.0;
pub(crate) const LIST_W: f32 = 360.0;
/// The bounce row, under the file list.
pub(crate) const BOUNCE_Y: f32 = HINT_Y - 20.0 - ROW_H;
pub(crate) const LIST_H: f32 = BOUNCE_Y - GAP - ROW_Y;

/// Bounces the open instrument, Bounces all of them, and WET, a toggle
/// that bounces the sends too.
pub(crate) fn bounce_button() -> Rectangle {
    rect(LIST_X, BOUNCE_Y, 120.0)
}

pub(crate) fn bounce_all_button() -> Rectangle {
    after(bounce_button(), 140.0)
}

pub(crate) fn wet_toggle() -> Rectangle {
    let x = bounce_all_button().x + bounce_all_button().width + GAP;
    rect(x, BOUNCE_Y, LIST_X + LIST_W - x)
}

/// The starting-point controls either side of the encoders.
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

/// Adds a second part.
pub(crate) fn add_part() -> Rectangle {
    after(group(part_tabs(), 2), 34.0)
}

/// Removes the selected part.
pub(crate) fn remove_part() -> Rectangle {
    after(add_part(), 34.0)
}

/// Opens the model picker.
pub(crate) fn source_button() -> Rectangle {
    after(remove_part(), 190.0)
}

/// Opens the DX7 voice picker, shown for a 6-op FM part.
pub(crate) fn dx7_button() -> Rectangle {
    after(source_button(), 180.0)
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

/// A row of the picker's list: raygui's default item height and spacing.
const PICKER_ROW_H: f32 = 28.0 + 2.0;

/// How many whole rows the picker's list shows.
pub(crate) const PICKER_ROWS: usize = ((SCREEN.height - 16.0) / PICKER_ROW_H) as usize;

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
const NAME_BUTTON_W: f32 = 110.0;
const DUP_W: f32 = 70.0;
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

/// Delete, on the name row left of Undo.
pub(crate) fn delete_button() -> Rectangle {
    left_of(undo_button(), NAME_BUTTON_W)
}

/// Dup, on the name row left of Delete: the file actions sit together.
pub(crate) fn dup_button() -> Rectangle {
    left_of(delete_button(), DUP_W)
}

/// Play, on the name row left of Dup, as far from it as Delete is from
/// Undo.
pub(crate) fn play_button() -> Rectangle {
    left_of(dup_button(), NAME_BUTTON_W)
}

/// The factory preset button, which opens the factory preset picker,
/// left of the encoders above New.
pub(crate) fn factory_preset_button() -> Rectangle {
    Rectangle::new(EDIT_X, KNOB_Y - SIDE_H - 4.0, SIDE_W, SIDE_H)
}

pub(crate) fn new_button() -> Rectangle {
    Rectangle::new(EDIT_X, KNOB_Y + 4.0, SIDE_W, SIDE_H)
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

/// The most banks a part has (a filtered, gated model part of two with a
/// flat ADSR).
#[cfg(test)]
const MAX_BANKS: usize = 10;

/// The button of the part's `i`th bank.
pub(crate) fn bank_button(i: usize) -> Rectangle {
    rect(EDIT_X + i as f32 * 78.0, STRIP_Y, 74.0)
}

/// FLAT / MODS, a toggle group.
pub(crate) fn level_mode() -> Rectangle {
    rect(EDIT_X, LEVEL_Y, 64.0)
}

/// The flat envelope's AHD / ADSR / DRUM, a toggle group.
pub(crate) fn shape_group() -> Rectangle {
    after(group(level_mode(), 2), 62.0)
}

/// Modulator slot tab `i` (0 to 3).
pub(crate) fn mod_slot(i: usize) -> Rectangle {
    let first = after(group(level_mode(), 2), 36.0);
    rect(
        first.x + i as f32 * (first.width + GROUP_PAD),
        LEVEL_Y,
        36.0,
    )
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

/// The selected modulator's AHD / ADSR / DRUM / LFO, a toggle group.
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

/// Every control's whole extent, by name and row, toggle groups whole.
#[cfg(test)]
fn every_control() -> Vec<(&'static str, Rectangle)> {
    let mut all = vec![
        ("part tabs", group(part_tabs(), 2)),
        ("add part", add_part()),
        ("remove part", remove_part()),
        ("source", source_button()),
        ("dx7", dx7_button()),
        ("play mode", play_mode_combo()),
        ("factory preset", factory_preset_button()),
        ("new", new_button()),
        ("randomize", randomize_button()),
        ("mutate", mutate_button()),
        ("level mode", group(level_mode(), 2)),
        ("shape", group(shape_group(), 3)),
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

    #[test]
    fn play_dup_delete_undo_and_revert_share_the_name_row_in_order() {
        let row = [
            ("play", play_button()),
            ("dup", dup_button()),
            ("delete", delete_button()),
            ("undo", undo_button()),
            ("revert", revert_button()),
        ];
        for pair in row.windows(2) {
            let ((a, ra), (b, rb)) = (pair[0], pair[1]);
            assert_eq!((ra.y, ra.height), (rb.y, rb.height), "{a} {b}");
            assert!(ra.x + ra.width < rb.x, "{a} {ra:?} reaches {b} {rb:?}");
        }
        let play = play_button();
        assert!(play.x > EDIT_X, "the name keeps the row's start");
        let revert = revert_button();
        assert!(revert.x + revert.width <= EDIT_X + EDIT_W);
    }

    #[test]
    fn every_control_fits_the_editing_area() {
        for (name, r) in every_control() {
            assert!(inside(r, AREA), "{name} {r:?} is outside {AREA:?}");
        }
    }

    /// Whether `a` and `b` never show together: a part shows the flat
    /// envelope's shape or the modulator controls.
    fn alternatives(a: &str, b: &str) -> bool {
        const MODS: [&str; 5] = ["mod slot", "add envelope", "add lfo", "remove mod", "kind"];
        let either = |x: &str, y: &[&str]| (a == x && y.contains(&b)) || (b == x && y.contains(&a));
        either("shape", &MODS) || either("play mode", &["dx7"])
    }

    #[test]
    fn no_two_controls_that_show_together_overlap() {
        let all = every_control();
        for (i, (a, ra)) in all.iter().enumerate() {
            for (b, rb) in &all[i + 1..] {
                if !alternatives(a, b) {
                    assert!(!overlap(*ra, *rb), "{a} {ra:?} overlaps {b} {rb:?}");
                }
            }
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
    fn the_bounce_row_fits_under_the_file_list() {
        let list = Rectangle::new(LIST_X, ROW_Y, LIST_W, LIST_H);
        let column = Rectangle::new(LIST_X, ROW_Y, LIST_W, HINT_Y - 20.0 - ROW_Y);
        let row = [bounce_button(), bounce_all_button(), wet_toggle()];
        for (i, r) in row.iter().enumerate() {
            assert!(inside(*r, column), "{r:?} is outside the list's column");
            assert!(!overlap(*r, list), "{r:?} is on the list");
            assert!(r.x + r.width <= EDIT_X, "{r:?} is in the editing area");
            for other in &row[i + 1..] {
                assert!(!overlap(*r, *other), "{r:?} overlaps {other:?}");
            }
        }
        assert!(wet_toggle().width >= 60.0, "WET fits its label");
    }

    #[test]
    fn the_bank_row_holds_the_most_banks_a_part_has() {
        use crate::tools::instrument_banks::{View, banks};
        let gated_adsr = View {
            filter: true,
            gate: true,
            paired: true,
            ..View::flat(crate::modulator::ModShape::Adsr)
        };
        assert_eq!(banks(&gated_adsr).len(), MAX_BANKS);
    }
}
