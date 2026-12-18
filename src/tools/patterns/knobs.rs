//! The header encoders of the pattern editor as pure data, no raylib: what
//! each one sets, its sweep and snap, its default, and how a typed value
//! reads. `bpm` and `steps_per_beat` are the pattern's saved options; the
//! edit step and the default step volume are editor state, never saved.
//! The Step panel's step volume encoder sets the cursor note's volume.

use crate::tools::encoder::geometry::{Curve, Scale, Snap};

/// The edit step and the default step volume a pattern opens with.
pub(super) const EDIT_STEP: usize = 1;
pub(super) const DEFAULT_STEP_VOLUME: f32 = 1.0;
/// The octave the piano opens on (`Z` plays C4).
pub(super) const PIANO_OCTAVE: i32 = 4;
/// The largest edit step.
pub(super) const MAX_EDIT_STEP: usize = 16;

/// An encoder of the pattern editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Knob {
    /// The piano's octave: editor state, never saved. `[` and `]` step it
    /// too.
    Octave,
    /// `opts.bpm`.
    Bpm,
    /// `opts.steps_per_beat`: a whole number of grid rows a beat, 1 or more
    /// (the engine takes fractions; the editor never writes one). Changing
    /// it moves the notes onto the new grid, keeping the tempo.
    StepsPerBeat,
    /// Rows the cursor moves down after a write (0 writes in place).
    EditStep,
    /// The step volume every new note gets.
    DefaultVolume,
    /// The cursor note's step volume, in the Step panel (not the header).
    StepVolume,
}

impl Knob {
    /// The header's encoders, left to right.
    pub(super) const HEADER: [Knob; 5] = [
        Knob::Octave,
        Knob::Bpm,
        Knob::StepsPerBeat,
        Knob::EditStep,
        Knob::DefaultVolume,
    ];

    /// Whether the knob changes the file (a drag is then one undo).
    pub(super) fn saved(self) -> bool {
        matches!(self, Knob::Bpm | Knob::StepsPerBeat | Knob::StepVolume)
    }

    /// The knob's label, sweep and default, in one table.
    fn spec(self) -> Spec {
        const VOLUME: Scale = Scale {
            curve: Curve::Linear { min: 0.0, max: 1.0 },
            snap: Snap::Step(0.05),
            per_unit: 100.0,
        };
        // The default right-click resets to: `pattern.compile`'s defaults
        // for the options, and what a pattern opens with for the editor
        // state.
        let (label, scale, default) = match self {
            Knob::Octave => (
                "octave",
                Scale {
                    // 4, the octave the piano opens on, sits in the middle;
                    // `[` and typing reach octave 0 as well.
                    curve: Curve::Linear { min: 1.0, max: 7.0 },
                    snap: Snap::Step(1.0),
                    per_unit: 1.0,
                },
                PIANO_OCTAVE as f32,
            ),
            Knob::Bpm => (
                "bpm",
                Scale {
                    curve: Curve::Linear {
                        min: 40.0,
                        // 120, the default, sits in the middle.
                        max: 200.0,
                    },
                    snap: Snap::Step(1.0),
                    per_unit: 10.0,
                },
                crate::tools::pattern_doc::DEFAULT_BPM,
            ),
            Knob::StepsPerBeat => (
                "steps/beat",
                Scale {
                    // 4, the default, sits in the middle.
                    curve: Curve::Linear { min: 1.0, max: 7.0 },
                    snap: Snap::Step(1.0),
                    // Whole rows a beat: a fraction puts beats between rows.
                    per_unit: 1.0,
                },
                crate::tools::pattern_doc::DEFAULT_STEPS_PER_BEAT,
            ),
            Knob::EditStep => (
                "edit step",
                Scale {
                    curve: Curve::Linear {
                        min: 0.0,
                        max: MAX_EDIT_STEP as f32,
                    },
                    snap: Snap::Step(1.0),
                    per_unit: 1.0,
                },
                EDIT_STEP as f32,
            ),
            Knob::DefaultVolume => ("note vol", VOLUME, DEFAULT_STEP_VOLUME),
            Knob::StepVolume => ("step vol", VOLUME, DEFAULT_STEP_VOLUME),
        };
        Spec {
            label,
            scale,
            default,
        }
    }

    pub(super) fn label(self) -> &'static str {
        self.spec().label
    }

    pub(super) fn scale(self) -> Scale {
        self.spec().scale
    }

    /// The value right-click resets to.
    pub(super) fn default_value(self) -> f32 {
        self.spec().default
    }

    /// `value` made one the knob holds: options stay positive, steps per
    /// beat whole and at least 1, the edit step whole and in 0..=16, the
    /// volume in 0..=1, all at the scale's resolution. `None` when it can't
    /// be one.
    pub(super) fn fit(self, value: f32) -> Option<f32> {
        if !value.is_finite() {
            return None;
        }
        let per_unit = self.scale().per_unit;
        let v = match self {
            Knob::Bpm => value,
            Knob::StepsPerBeat => value.max(1.0),
            Knob::Octave => value.clamp(0.0, 7.0),
            Knob::EditStep => value.clamp(0.0, MAX_EDIT_STEP as f32),
            Knob::DefaultVolume | Knob::StepVolume => value.clamp(0.0, 1.0),
        };
        let v = (v * per_unit).round() / per_unit;
        let option = matches!(self, Knob::Bpm | Knob::StepsPerBeat);
        (!option || v > 0.0).then_some(v)
    }

    /// A typed value, as [`Knob::fit`] keeps it.
    pub(super) fn parse(self, text: &str) -> Option<f32> {
        self.fit(text.trim().parse().ok()?)
    }

    /// The value as shown beside the encoder.
    pub(super) fn format(self, v: f32) -> String {
        match self {
            Knob::DefaultVolume | Knob::StepVolume => format!("{v:.2}"),
            _ => crate::tools::instrument_doc::format_number(v),
        }
    }
}

/// One knob's row of [`Knob::spec`].
struct Spec {
    label: &'static str,
    scale: Scale,
    default: f32,
}

/// Whether grid row `row` starts a beat at `steps_per_beat` steps a beat:
/// a beat line falls inside the row. With a fractional `steps_per_beat`
/// beats fall on uneven rows (2.5: rows 0, 2, 5, 7, 10).
pub(in crate::tools) fn on_beat(row: usize, steps_per_beat: f32) -> bool {
    if steps_per_beat <= 0.0 {
        return false;
    }
    let beat = (row as f32 / steps_per_beat - 1e-4).ceil();
    beat * steps_per_beat < row as f32 + 1.0 - 1e-4
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::encoder::geometry::{turned, wheel_travel};

    fn turn(knob: Knob, value: f32, ticks: f32, snap: bool) -> f32 {
        let s = knob.scale();
        s.value_at(turned(s.to_n(value), wheel_travel(ticks), false), snap)
    }

    #[test]
    fn the_options_defaults_sit_in_the_middle_of_their_sweep() {
        for knob in [Knob::Octave, Knob::Bpm, Knob::StepsPerBeat] {
            assert_eq!(knob.scale().to_n(knob.default_value()), 0.5, "{knob:?}");
        }
    }

    #[test]
    fn the_octave_is_a_whole_number_from_0_to_7() {
        assert_eq!(turn(Knob::Octave, 4.0, 4.0, false), 4.0);
        assert_eq!(turn(Knob::Octave, 4.0, 5.0, false), 5.0);
        assert_eq!(Knob::Octave.parse("0"), Some(0.0));
        assert_eq!(Knob::Octave.parse("9"), Some(7.0));
        assert_eq!(Knob::Octave.parse("2.6"), Some(3.0));
        assert!(!Knob::Octave.saved());
    }

    #[test]
    fn steps_per_beat_is_always_a_whole_number() {
        // A small turn stays on 4; a bigger one steps to 5, Shift or not.
        assert_eq!(turn(Knob::StepsPerBeat, 4.0, 1.0, false), 4.0);
        assert_eq!(turn(Knob::StepsPerBeat, 4.0, 5.0, false), 5.0);
        assert_eq!(turn(Knob::StepsPerBeat, 4.0, 5.0, true), 5.0);
        assert_eq!(Knob::StepsPerBeat.parse("2.5"), Some(3.0));
        assert_eq!(Knob::StepsPerBeat.parse("0.4"), Some(1.0));
    }

    #[test]
    fn the_edit_step_is_whole_from_0_to_16() {
        assert_eq!(turn(Knob::EditStep, 1.0, -10.0, false), 0.0);
        assert_eq!(turn(Knob::EditStep, 1.0, 100.0, false), 16.0);
        assert_eq!(Knob::EditStep.parse("3.4"), Some(3.0));
        assert_eq!(Knob::EditStep.parse("40"), Some(16.0));
        assert_eq!(Knob::EditStep.parse("0"), Some(0.0));
    }

    #[test]
    fn typed_options_must_be_positive_numbers() {
        assert_eq!(Knob::StepsPerBeat.parse(" 3 "), Some(3.0));
        assert_eq!(Knob::Bpm.parse("-90"), None);
        assert_eq!(Knob::Bpm.parse("fast"), None);
        assert_eq!(Knob::Bpm.parse("300"), Some(300.0), "past the sweep");
        assert_eq!(Knob::DefaultVolume.parse("1.5"), Some(1.0));
        assert_eq!(Knob::DefaultVolume.parse("0.333"), Some(0.33));
        assert_eq!(Knob::StepVolume.parse("0"), Some(0.0), "a saved 0 is fine");
        assert_eq!(Knob::StepVolume.parse("1.5"), Some(1.0));
    }

    #[test]
    fn right_click_resets_to_the_defaults() {
        assert_eq!(Knob::Bpm.default_value(), 120.0);
        assert_eq!(Knob::StepsPerBeat.default_value(), 4.0);
        assert_eq!(Knob::EditStep.default_value(), 1.0);
        assert_eq!(Knob::DefaultVolume.default_value(), 1.0);
    }

    #[test]
    fn only_bpm_and_steps_per_beat_are_saved_in_the_header() {
        let saved: Vec<Knob> = Knob::HEADER.into_iter().filter(|k| k.saved()).collect();
        assert_eq!(saved, [Knob::Bpm, Knob::StepsPerBeat]);
    }

    #[test]
    fn beat_lines_follow_steps_per_beat() {
        let beats = |spb| (0..12).filter(|&r| on_beat(r, spb)).collect::<Vec<_>>();
        assert_eq!(beats(4.0), [0, 4, 8]);
        assert_eq!(beats(3.0), [0, 3, 6, 9]);
        assert_eq!(beats(2.5), [0, 2, 5, 7, 10]);
        assert_eq!(beats(0.5), (0..12).collect::<Vec<_>>());
    }
}
