//! Turning a continuous control into one of a few steps without flicker
//! at the boundaries.
//!
//! Ported from `stmlib/dsp/hysteresis_quantizer.h`. Copyright 2015 Emilie
//! Gillet. MIT licence; see the notice in [`crate::plaits`].

/// Quantizes `0.0..=1.0` into `num_steps` steps, sticking to the current
/// step for `hysteresis` past its edge. stmlib's `HysteresisQuantizer2`.
pub(super) struct HysteresisQuantizer {
    num_steps: i32,
    hysteresis: f32,
    scale: f32,
    offset: f32,
    quantized_value: i32,
}

impl HysteresisQuantizer {
    /// `symmetric` spreads the steps' centres from `0.0` to `1.0`; otherwise
    /// each step is an equal slice of the range.
    pub(super) fn new(num_steps: i32, hysteresis: f32, symmetric: bool) -> Self {
        Self {
            num_steps,
            hysteresis,
            scale: if symmetric { num_steps - 1 } else { num_steps } as f32,
            offset: if symmetric { 0.0 } else { -0.5 },
            quantized_value: 0,
        }
    }

    pub(super) fn process(&mut self, value: f32) -> i32 {
        let value = value * self.scale + self.offset;
        let hysteresis_sign = if value > self.quantized_value as f32 {
            -1.0
        } else {
            1.0
        };
        let q =
            ((value + hysteresis_sign * self.hysteresis + 0.5) as i32).clamp(0, self.num_steps - 1);
        self.quantized_value = q;
        q
    }

    pub(super) fn quantized_value(&self) -> i32 {
        self.quantized_value
    }
}
