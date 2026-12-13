//! The encoder's input mapping as pure functions, no raylib: how far a
//! drag or a wheel tick turns an encoder, and how a turn maps onto a
//! field's values through its [`Scale`].
//!
//! An encoder's position is `n` in `0..=1` (its sweep). A *travel* is a
//! change in `n`: a full drag of [`DRAG_PX_PER_SWEEP`] pixels is a travel
//! of 1. Fine turns divide the travel by [`FINE_DIVISOR`]. Snapping rounds
//! the value, not `n`, so callers keep the raw `n` across a gesture and
//! snap each time; otherwise a slow snapped drag never leaves its value.

use crate::tools::pitch;

/// Pixels of vertical drag that sweep an encoder end to end.
pub(crate) const DRAG_PX_PER_SWEEP: f32 = 150.0;
/// Sweep moved by one mouse-wheel tick.
pub(crate) const WHEEL_SWEEP_PER_TICK: f32 = 0.02;
/// How much finer a fine (Ctrl) turn is.
pub(crate) const FINE_DIVISOR: f32 = 10.0;
/// Two presses on one encoder within this many seconds are a double-click.
pub(crate) const DOUBLE_CLICK_SECS: f64 = 0.3;

/// The angle, in degrees clockwise from the positive x axis (screen y
/// down), where an encoder's sweep starts and how far it runs.
pub(crate) const SWEEP_START_DEG: f32 = 135.0;
pub(crate) const SWEEP_DEG: f32 = 270.0;

/// How the sweep maps onto a field's values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Curve {
    /// Evenly from `min` to `max`.
    Linear { min: f32, max: f32 },
    /// Milliseconds from 0 to `max`, squared so short times get most of
    /// the sweep.
    Time { max: f32 },
    /// Hz, evenly in semitones between two MIDI notes.
    Pitch { low: f32, high: f32 },
}

/// What Shift snaps a value to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Snap {
    /// The nearest multiple of a step.
    Step(f32),
    /// The nearest semitone (the value is Hz).
    Semitone,
}

/// A field's encoder mapping: curve, snap, and the resolution values are
/// kept at (`per_unit` steps per unit, so files stay readable).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Scale {
    pub curve: Curve,
    pub snap: Snap,
    pub per_unit: f32,
}

impl Scale {
    /// The sweep position showing `value`, clamped to the sweep.
    pub(crate) fn to_n(self, value: f32) -> f32 {
        let n = match self.curve {
            Curve::Linear { min, max } => (value - min) / (max - min),
            Curve::Time { max } => (value.max(0.0) / max).sqrt(),
            Curve::Pitch { low, high } => (pitch::hz_to_midi(value) - low) / (high - low),
        };
        if n.is_nan() { 0.0 } else { n.clamp(0.0, 1.0) }
    }

    /// The value at sweep position `n`, snapped if asked, at the scale's
    /// resolution.
    pub(crate) fn value_at(self, n: f32, snap: bool) -> f32 {
        let n = n.clamp(0.0, 1.0);
        let v = match self.curve {
            Curve::Linear { min, max } => min + n * (max - min),
            Curve::Time { max } => n * n * max,
            Curve::Pitch { low, high } => pitch::midi_to_hz(low + n * (high - low)),
        };
        let v = if snap { self.snap(v) } else { v };
        (v * self.per_unit).round() / self.per_unit
    }

    fn snap(self, v: f32) -> f32 {
        match self.snap {
            Snap::Step(step) => (v / step).round() * step,
            Snap::Semitone => pitch::midi_to_hz(pitch::hz_to_midi(v).round()),
        }
    }
}

/// The travel of a vertical drag; `dy_up` is pixels moved up (screen y
/// shrinking), so dragging up turns the encoder up.
pub(crate) fn drag_travel(dy_up: f32) -> f32 {
    dy_up / DRAG_PX_PER_SWEEP
}

/// The travel of `ticks` mouse-wheel ticks (positive = away from the user).
pub(crate) fn wheel_travel(ticks: f32) -> f32 {
    ticks * WHEEL_SWEEP_PER_TICK
}

/// Sweep position `n` turned by `travel`, finer when `fine`, kept in the
/// sweep.
pub(crate) fn turned(n: f32, travel: f32, fine: bool) -> f32 {
    let travel = if fine { travel / FINE_DIVISOR } else { travel };
    (n + travel).clamp(0.0, 1.0)
}

/// The angle (radians, clockwise from +x with screen y down) of an
/// encoder's pointer at sweep position `n`.
pub(crate) fn pointer_angle(n: f32) -> f32 {
    (SWEEP_START_DEG + n.clamp(0.0, 1.0) * SWEEP_DEG).to_radians()
}

/// Whether `point` is on the encoder at `center` with `radius`.
pub(crate) fn hit(center: (f32, f32), radius: f32, point: (f32, f32)) -> bool {
    let (dx, dy) = (point.0 - center.0, point.1 - center.1);
    dx * dx + dy * dy <= radius * radius
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNIT: Scale = Scale {
        curve: Curve::Linear { min: 0.0, max: 1.0 },
        snap: Snap::Step(0.05),
        per_unit: 1000.0,
    };
    const MS: Scale = Scale {
        curve: Curve::Time { max: 2000.0 },
        snap: Snap::Step(10.0),
        per_unit: 10.0,
    };
    const HZ: Scale = Scale {
        curve: Curve::Pitch {
            low: 24.0,
            high: 108.0,
        },
        snap: Snap::Semitone,
        per_unit: 100.0,
    };

    /// `value` on `scale` after a turn of `travel`.
    fn turn(scale: Scale, value: f32, travel: f32, fine: bool, snap: bool) -> f32 {
        scale.value_at(turned(scale.to_n(value), travel, fine), snap)
    }

    #[test]
    fn a_drag_up_of_a_tenth_of_the_sweep_adds_a_tenth_of_the_range() {
        assert_eq!(turn(UNIT, 0.5, drag_travel(15.0), false, false), 0.6);
        assert_eq!(turn(UNIT, 0.5, drag_travel(-15.0), false, false), 0.4);
    }

    #[test]
    fn a_fine_drag_moves_a_tenth_as_far() {
        assert_eq!(turn(UNIT, 0.5, drag_travel(15.0), true, false), 0.51);
    }

    #[test]
    fn a_drag_past_either_end_stops_there() {
        assert_eq!(turn(UNIT, 0.5, drag_travel(400.0), false, false), 1.0);
        assert_eq!(turn(UNIT, 0.5, drag_travel(-400.0), false, false), 0.0);
    }

    #[test]
    fn a_wheel_tick_moves_two_percent_or_a_fifth_of_a_percent_fine() {
        assert_eq!(turn(UNIT, 0.5, wheel_travel(1.0), false, false), 0.52);
        assert_eq!(turn(UNIT, 0.5, wheel_travel(-2.0), false, false), 0.46);
        assert_eq!(turn(UNIT, 0.5, wheel_travel(1.0), true, false), 0.502);
    }

    #[test]
    fn snap_rounds_to_the_step() {
        assert_eq!(turn(UNIT, 0.5, wheel_travel(1.0), false, true), 0.5);
        assert_eq!(turn(UNIT, 0.5, wheel_travel(2.0), false, true), 0.55);
        assert_eq!(turn(MS, 500.0, drag_travel(15.0), false, true), 720.0);
    }

    #[test]
    fn time_turns_are_squared_so_short_times_get_more_sweep() {
        // 500 ms sits at half the sweep; a tenth more is 0.6² × 2000.
        assert_eq!(turn(MS, 500.0, drag_travel(15.0), false, false), 720.0);
        assert_eq!(turn(MS, 0.0, wheel_travel(1.0), false, false), 0.8);
    }

    #[test]
    fn pitch_turns_move_in_semitones_and_snap_to_notes() {
        // 84 semitones over the sweep: a wheel tick is 1.68 semitones.
        assert_eq!(turn(HZ, 440.0, wheel_travel(1.0), false, false), 484.84);
        // Snapped: A4 + 1.68 semitones lands on B4.
        assert_eq!(turn(HZ, 440.0, wheel_travel(1.0), false, true), 493.88);
        // A fine tick is 0.168 semitones.
        assert_eq!(turn(HZ, 440.0, wheel_travel(1.0), true, false), 444.29);
    }

    #[test]
    fn values_off_the_sweep_show_at_its_ends() {
        assert_eq!(MS.to_n(9000.0), 1.0);
        assert_eq!(HZ.to_n(5.0), 0.0);
        assert_eq!(HZ.to_n(0.0), 0.0);
    }

    #[test]
    fn the_pointer_sweeps_270_degrees_from_bottom_left_to_bottom_right() {
        assert_eq!(pointer_angle(0.0), 135f32.to_radians());
        assert_eq!(pointer_angle(0.5), 270f32.to_radians());
        assert_eq!(pointer_angle(1.0), 405f32.to_radians());
    }

    #[test]
    fn only_points_inside_the_circle_hit() {
        assert!(hit((100.0, 100.0), 20.0, (112.0, 116.0)));
        assert!(!hit((100.0, 100.0), 20.0, (115.0, 115.0)));
    }
}
