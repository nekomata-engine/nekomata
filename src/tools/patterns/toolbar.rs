//! The pattern editor's toolbar as pure layout, no drawing: one row of
//! controls of one height on one centre line, in groups split by thin
//! dividers.
//!
//! ```text
//! picker + x  ┃  PLAY  ◔ octave  ┃  ◔ bpm  ◔ steps/beat  LOOP  ┃  ◔ edit step  ◔ note vol
//!    file        mode and piano      pattern (saved)               editor (never saved)
//! ```

use sola_raylib::prelude::{Rectangle, Vector2};

/// Every button's height.
pub(super) const HEIGHT: f32 = 32.0;
/// Room between two buttons of one group.
const GAP: f32 = 6.0;
/// Room between two groups; a divider sits in its middle.
const GROUP_GAP: f32 = 20.0;
/// Room between a knob's label and the next control of its group.
const KNOB_GAP: f32 = 12.0;

/// Where each toolbar control sits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Toolbar {
    /// The pattern picker (a dropdown), `+` (new) and `x` (delete).
    pub picker: Rectangle,
    pub new: Rectangle,
    pub delete: Rectangle,
    /// The PLAY/EDIT button.
    pub mode: Rectangle,
    /// The header knobs' centres, in `Knob::HEADER` order: octave, bpm,
    /// steps/beat, edit step, note vol.
    pub knobs: [Vector2; 5],
    pub looping: Rectangle,
    /// The dividers' x, between the four groups.
    pub dividers: [f32; 3],
}

/// What the layout needs to know about the text and the knobs.
#[derive(Debug, Clone, Copy)]
pub(super) struct Metrics {
    /// The toolbar's left edge and its controls' centre line.
    pub left: f32,
    pub centre_y: f32,
    /// One glyph's width (the font is monospaced).
    pub glyph_w: f32,
    pub knob_radius: f32,
    /// How far right of a knob's centre its label and value start.
    pub label_dx: f32,
    /// The widest label or value of each header knob, in `Knob::HEADER`
    /// order.
    pub knob_text: [f32; 5],
}

/// The toolbar for `m`.
pub(super) fn layout(m: Metrics) -> Toolbar {
    let top = m.centre_y - HEIGHT / 2.0;
    let rect = |x: f32, w: f32| Rectangle::new(x, top, w, HEIGHT);
    // A button fits its label with a glyph of room each side.
    let fit = |chars: usize| (chars + 2) as f32 * m.glyph_w;
    // Where knob `i`, centred at `x`, ends: its label or value.
    let knob_end = |i: usize, x: f32| x + m.label_dx + m.knob_text[i];

    let picker = rect(m.left, 140.0);
    let new = rect(picker.x + picker.width + GAP, HEIGHT);
    let delete = rect(new.x + new.width + GAP, HEIGHT);
    let file_end = delete.x + delete.width;

    let mode = rect(file_end + GROUP_GAP, fit("EDIT".len()));
    let octave = mode.x + mode.width + KNOB_GAP + m.knob_radius;
    let mode_end = knob_end(0, octave);

    let bpm = mode_end + GROUP_GAP + m.knob_radius;
    let steps = knob_end(1, bpm) + KNOB_GAP + m.knob_radius;
    let looping = rect(knob_end(2, steps) + KNOB_GAP, fit("LOOP".len()));
    let pattern_end = looping.x + looping.width;

    let edit_step = pattern_end + GROUP_GAP + m.knob_radius;
    let note_vol = knob_end(3, edit_step) + KNOB_GAP + m.knob_radius;

    let centre = |x: f32| Vector2::new(x, m.centre_y);
    Toolbar {
        picker,
        new,
        delete,
        mode,
        knobs: [
            centre(octave),
            centre(bpm),
            centre(steps),
            centre(edit_step),
            centre(note_vol),
        ],
        looping,
        dividers: [
            file_end + GROUP_GAP / 2.0,
            mode_end + GROUP_GAP / 2.0,
            pattern_end + GROUP_GAP / 2.0,
        ],
    }
}

#[cfg(test)]
impl Toolbar {
    /// Where the last knob's label or value ends.
    pub(super) fn right_edge(&self, m: &Metrics) -> f32 {
        self.knobs[4].x + m.label_dx + m.knob_text[4]
    }

    /// Every control's span on the row, left to right: each button, and
    /// each knob from its left edge to the end of its label.
    pub(super) fn spans(&self, m: &Metrics) -> Vec<(f32, f32)> {
        let button = |r: Rectangle| (r.x, r.x + r.width);
        let knob = |i: usize| {
            let c = self.knobs[i].x;
            (c - m.knob_radius, c + m.label_dx + m.knob_text[i])
        };
        vec![
            button(self.picker),
            button(self.new),
            button(self.delete),
            button(self.mode),
            knob(0),
            knob(1),
            knob(2),
            button(self.looping),
            knob(3),
            knob(4),
        ]
    }

    /// Every button on the row.
    pub(super) fn buttons(&self) -> [Rectangle; 5] {
        [self.picker, self.new, self.delete, self.mode, self.looping]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tools window's metrics: Monogram at 24 is 12 wide a glyph.
    fn metrics() -> Metrics {
        let w = |chars: usize| chars as f32 * 12.0;
        Metrics {
            left: 30.0,
            centre_y: 134.0,
            glyph_w: 12.0,
            knob_radius: 18.0,
            label_dx: 26.0,
            knob_text: [w(6), w(5), w(10), w(9), w(8)],
        }
    }

    #[test]
    fn every_control_is_one_height_on_one_centre_line() {
        let m = metrics();
        let bar = layout(m);
        for r in bar.buttons() {
            assert_eq!(r.height, HEIGHT);
            assert_eq!(r.y + r.height / 2.0, m.centre_y);
        }
        for k in bar.knobs {
            assert_eq!(k.y, m.centre_y);
        }
    }

    #[test]
    fn controls_run_left_to_right_without_overlapping() {
        let m = metrics();
        let spans = layout(m).spans(&m);
        for pair in spans.windows(2) {
            assert!(
                pair[0].1 <= pair[1].0,
                "{:?} overlaps {:?}",
                pair[0],
                pair[1]
            );
        }
    }

    #[test]
    fn a_divider_sits_between_each_pair_of_groups() {
        let m = metrics();
        let bar = layout(m);
        let spans = bar.spans(&m);
        let [file, mode, pattern] = bar.dividers;
        // After x, after the octave knob, after LOOP.
        for (divider, before, after) in [(file, 2, 3), (mode, 4, 5), (pattern, 7, 8)] {
            assert!(spans[before].1 < divider && divider < spans[after].0);
        }
    }

    #[test]
    fn the_toolbar_fits_the_tools_window() {
        let m = metrics();
        // The panel's right edge, less its inner margin.
        assert!(layout(m).right_edge(&m) <= 1260.0 - 10.0);
    }
}
