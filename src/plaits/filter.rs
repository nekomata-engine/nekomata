//! stmlib's state-variable filter, which a part's filter and its low-pass
//! gate both run.
//!
//! Ported from `stmlib/dsp/filter.h` (`Svf`, `OnePole::tan`). Copyright
//! 2014 Emilie Gillet. MIT licence; see the notice in [`crate::plaits`].

use super::dsp::flush_denormal;
use std::f64::consts::PI;

/// `OnePole::tan<FREQUENCY_DIRTY>`'s cubic term: cheap, accurate below
/// about 8 kHz. The low-pass gate's filter uses it, as Plaits' does.
const DIRTY_A: f32 = (3.736e-01f32 as f64 * PI * PI * PI) as f32;

/// `OnePole::tan<FREQUENCY_FAST>`'s terms, tuned for 16 Hz to 16 kHz at
/// 48 kHz.
const FAST_A: f32 = (3.260e-01f32 as f64 * PI * PI * PI) as f32;
const FAST_B: f32 = (1.823e-01f32 as f64 * PI * PI * PI * PI * PI) as f32;

/// Which tangent approximation turns a normalised frequency into the
/// filter's coefficient.
#[derive(Debug, Clone, Copy)]
pub(super) enum Approximation {
    Dirty,
    Fast,
}

impl Approximation {
    /// `tan(pi * f)`, approximated.
    #[inline]
    fn tan(self, f: f32) -> f32 {
        let pi = std::f32::consts::PI;
        match self {
            Approximation::Dirty => f * (pi + DIRTY_A * f * f),
            Approximation::Fast => {
                let f2 = f * f;
                f * (pi + f2 * (FAST_A + FAST_B * f2))
            }
        }
    }
}

/// The outputs of one filter step.
#[derive(Debug, Clone, Copy)]
pub(super) struct SvfOut {
    pub lp: f32,
    pub bp: f32,
    pub hp: f32,
}

/// A two-pole state-variable filter (stmlib's `Svf`): low-, band- and
/// high-pass from one step.
#[derive(Debug, Clone, Copy)]
pub(super) struct Svf {
    g: f32,
    r: f32,
    h: f32,
    state_1: f32,
    state_2: f32,
}

impl Svf {
    /// A filter at rest (`Svf::Init`).
    pub(super) const fn new() -> Self {
        // set_f_q<FREQUENCY_DIRTY>(0.01, 100): g, r = 1/100, h folded.
        Self {
            g: 0.0,
            r: 0.01,
            h: 1.0,
            state_1: 0.0,
            state_2: 0.0,
        }
    }

    /// Sets the cutoff (`f`, a fraction of the sample rate, below 0.5) and
    /// the resonance (`q`; 0.5 is flat, higher rings).
    #[inline]
    pub(super) fn set_f_q(&mut self, approximation: Approximation, f: f32, q: f32) {
        self.g = approximation.tan(f);
        self.r = 1.0 / q;
        self.h = 1.0 / (1.0 + self.r * self.g + self.g * self.g);
    }

    /// The `r` the resonance set (`1 / q`), for a notch: `in - r * bp`.
    #[inline]
    pub(super) fn r(&self) -> f32 {
        self.r
    }

    /// Filters one sample. The state is flushed to zero once it decays
    /// below hearing, so a silent tail never goes subnormal.
    #[inline]
    pub(super) fn process(&mut self, input: f32) -> SvfOut {
        let hp = (input - self.r * self.state_1 - self.g * self.state_1 - self.state_2) * self.h;
        let bp = self.g * hp + self.state_1;
        self.state_1 = flush_denormal(self.g * hp + bp);
        let lp = self.g * bp + self.state_2;
        self.state_2 = flush_denormal(self.g * bp + lp);
        SvfOut { lp, bp, hp }
    }
}
