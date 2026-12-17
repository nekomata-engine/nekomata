//! The DX7's four-stage envelopes: one per operator (levels in 1/8 of the
//! DX7's level steps, with its quirks for rising segments and plateaus) and
//! one for pitch (levels in octaves).
//!
//! Ported from `plaits/dsp/fm/envelope.h`, less `RenderAtSample`, which only
//! Plaits' free-running mode reads. Copyright 2021 Emilie Gillet. MIT
//! licence; see the notice in [`crate::plaits`].

use super::super::dsp::max;
use super::units::{
    operator_envelope_increment, operator_level, pitch_envelope_increment, pitch_envelope_level,
};

const NUM_STAGES: usize = 4;
/// Stage start meaning "the previous stage's level".
const PREVIOUS_LEVEL: f32 = -100.0;

/// A multi-segment envelope; `reshape` gives rising segments the operator
/// envelope's curved shape.
#[derive(Debug, Clone, Copy)]
pub(super) struct Envelope {
    stage: usize,
    phase: f32,
    start: f32,
    increment: [f32; NUM_STAGES],
    level: [f32; NUM_STAGES],
    scale: f32,
    reshape: bool,
}

impl Envelope {
    /// An idle envelope whose rates are multiplied by `scale`.
    fn new(scale: f32, reshape: bool) -> Self {
        let mut level = [0.0; NUM_STAGES];
        for (i, l) in level.iter_mut().enumerate() {
            *l = 1.0 / (1 << i) as f32;
        }
        level[NUM_STAGES - 1] = 0.0;
        Self {
            stage: NUM_STAGES - 1,
            phase: 1.0,
            start: 0.0,
            increment: [0.001; NUM_STAGES],
            level,
            scale,
            reshape,
        }
    }

    /// An operator envelope.
    pub(super) fn operator(scale: f32) -> Self {
        Self::new(scale, true)
    }

    /// A pitch envelope.
    pub(super) fn pitch(scale: f32) -> Self {
        Self::new(scale, false)
    }

    /// Sets an operator envelope from the voice's rates and levels (0-99)
    /// and the operator's output level as [`operator_level`] gives it.
    pub(super) fn set_operator(&mut self, rate: &[u8; 4], level: &[u8; 4], global_level: i32) {
        for (out, &l) in self.level.iter_mut().zip(level) {
            let mut level_scaled = operator_level(l);
            level_scaled = (level_scaled & !1) + global_level - 133;
            *out = 0.125
                * if level_scaled < 1 {
                    0.5
                } else {
                    level_scaled as f32
                };
        }
        for i in 0..NUM_STAGES {
            let mut increment = operator_envelope_increment(rate[i]);
            let mut from = self.level[(i + NUM_STAGES - 1) % NUM_STAGES];
            let mut to = self.level[i];
            if from == to {
                // Plateaus run at a scaled rate, an attack plateau faster.
                increment *= 0.6;
                if i == 0 && level[i] == 0 {
                    increment *= 20.0;
                }
            } else if from < to {
                from = max(6.7, from);
                to = max(6.7, to);
                if from == to {
                    // The jump can swallow the whole attack.
                    increment = 1.0;
                } else {
                    // The curved shape needs an adjusted rate.
                    increment *= 7.2 / (to - from);
                }
            } else {
                increment *= 1.0 / (from - to);
            }
            self.increment[i] = increment * self.scale;
        }
    }

    /// Sets a pitch envelope from the voice's rates and levels (0-99).
    pub(super) fn set_pitch(&mut self, rate: &[u8; 4], level: &[u8; 4]) {
        for (out, &l) in self.level.iter_mut().zip(level) {
            *out = pitch_envelope_level(l);
        }
        for (i, &r) in rate.iter().enumerate() {
            let from = self.level[(i + NUM_STAGES - 1) % NUM_STAGES];
            let to = self.level[i];
            let mut increment = pitch_envelope_increment(r);
            if from != to {
                increment *= 1.0 / (from - to).abs();
            } else if i != NUM_STAGES - 1 {
                increment = 0.2;
            }
            self.increment[i] = increment * self.scale;
        }
    }

    /// Advances by `rate` samples' worth and returns the level. A held
    /// `gate` runs the first three stages, a dropped one the last.
    pub(super) fn render(
        &mut self,
        gate: bool,
        rate: f32,
        ad_scale: f32,
        release_scale: f32,
    ) -> f32 {
        if gate {
            if self.stage == NUM_STAGES - 1 {
                self.start = self.value();
                self.stage = 0;
                self.phase = 0.0;
            }
        } else if self.stage != NUM_STAGES - 1 {
            self.start = self.value();
            self.stage = NUM_STAGES - 1;
            self.phase = 0.0;
        }
        self.phase += self.increment[self.stage]
            * rate
            * if self.stage == NUM_STAGES - 1 {
                release_scale
            } else {
                ad_scale
            };
        if self.phase >= 1.0 {
            if self.stage >= NUM_STAGES - 2 {
                self.phase = 1.0;
            } else {
                self.phase = 0.0;
                self.stage += 1;
            }
            self.start = PREVIOUS_LEVEL;
        }
        self.value()
    }

    fn value(&self) -> f32 {
        let mut phase = self.phase;
        let mut from = if self.start == PREVIOUS_LEVEL {
            self.level[(self.stage + NUM_STAGES - 1) % NUM_STAGES]
        } else {
            self.start
        };
        let mut to = self.level[self.stage];
        if self.reshape && from < to {
            from = max(6.7, from);
            to = max(6.7, to);
            phase *= (2.5 - phase) * 0.666667;
        }
        phase * (to - from) + from
    }
}
