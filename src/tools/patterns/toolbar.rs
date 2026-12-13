//! The pattern editor's toolbar as pure layout, no drawing: one row of
//! controls of one height on one centre line, in groups split by thin
//! dividers.
//!
//! ```text
//! picker + x  ┃  PLAY  < oct 4 >  ┃  bpm  steps/beat  LOOP  ┃  edit step  note vol
//!    file         mode and piano     pattern (saved)          editor (never saved)
//! ```

use sola_raylib::prelude::{Rectangle, Vector2};

/// Every control's height.
pub(super) const HEIGHT: f32 = 32.0;
/// Room between two controls of one group.
const GAP: f32 = 6.0;
/// Room between two groups; a divider sits in its middle.
const GROUP_GAP: f32 = 20.0;
/// Room between two knobs of one group.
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
    /// The piano octave's stepper: `<`, the readout and `>`, joined.
    pub octave_down: Rectangle,
    pub octave: Rectangle,
    pub octave_up: Rectangle,
    /// The header knobs' centres, in `Knob::HEADER` order: bpm,
    /// steps/beat, edit step, note vol.
    pub knobs: [Vector2; 4],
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
    pub knob_text: [f32; 4],
}

/// The toolbar for `m`.
pub(super) fn layout(m: Metrics) -> Toolbar {
    let top = m.centre_y - HEIGHT / 2.0;
    let rect = |x: f32, w: f32| Rectangle::new(x, top, w, HEIGHT);
    // A button fits its label with a glyph of room each side.
    let fit = |chars: usize| (chars + 2) as f32 * m.glyph_w;

    let picker = rect(m.left, 140.0);
    let new = rect(picker.x + picker.width + GAP, HEIGHT);
    let delete = rect(new.x + new.width + GAP, HEIGHT);
    let file_end = delete.x + delete.width;

    let mode = rect(file_end + GROUP_GAP, fit("EDIT".len()));
    let octave_down = rect(mode.x + mode.width + GAP, HEIGHT);
    // The readout sits between its arrows: half a glyph of room a side.
    let octave = rect(
        octave_down.x + octave_down.width,
        ("oct 7".len() + 1) as f32 * m.glyph_w,
    );
    let octave_up = rect(octave.x + octave.width, HEIGHT);
    let mode_end = octave_up.x + octave_up.width;

    // A knob's slot: the knob, then its label and value.
    let slot = |i: usize| m.label_dx + m.knob_text[i] + m.knob_radius;
    let bpm = mode_end + GROUP_GAP + m.knob_radius;
    let steps = bpm + slot(0) + KNOB_GAP + m.knob_radius;
    let looping = rect(steps + slot(1) + KNOB_GAP, fit("LOOP".len()));
    let pattern_end = looping.x + looping.width;

    let edit_step = pattern_end + GROUP_GAP + m.knob_radius;
    let note_vol = edit_step + slot(2) + KNOB_GAP + m.knob_radius;

    let centre = |x: f32| Vector2::new(x, m.centre_y);
    Toolbar {
        picker,
        new,
        delete,
        mode,
        octave_down,
        octave,
        octave_up,
        knobs: [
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
        self.knobs[3].x + m.label_dx + m.knob_text[3]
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
            button(self.octave_down),
            button(self.octave),
            button(self.octave_up),
            knob(0),
            knob(1),
            button(self.looping),
            knob(2),
            knob(3),
        ]
    }

    /// Every button on the row.
    pub(super) fn buttons(&self) -> [Rectangle; 8] {
        [
            self.picker,
            self.new,
            self.delete,
            self.mode,
            self.octave_down,
            self.octave,
            self.octave_up,
            self.looping,
        ]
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
            knob_text: [w(5), w(10), w(9), w(8)],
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
    fn the_octave_stepper_is_one_joined_unit() {
        let bar = layout(metrics());
        assert_eq!(bar.octave_down.x + bar.octave_down.width, bar.octave.x);
        assert_eq!(bar.octave.x + bar.octave.width, bar.octave_up.x);
    }

    #[test]
    fn a_divider_sits_between_each_pair_of_groups() {
        let bar = layout(metrics());
        let [file, mode, pattern] = bar.dividers;
        assert!(bar.delete.x + bar.delete.width < file && file < bar.mode.x);
        assert!(bar.octave_up.x + bar.octave_up.width < mode && mode < bar.knobs[0].x);
        assert!(bar.looping.x + bar.looping.width < pattern && pattern < bar.knobs[2].x);
    }

    #[test]
    fn the_toolbar_fits_the_tools_window() {
        let m = metrics();
        // The panel's right edge, less its inner margin.
        assert!(layout(m).right_edge(&m) <= 1260.0 - 10.0);
    }
}
