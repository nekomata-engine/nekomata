//! stmlib's filters: the two-pole state-variable filter most models shape
//! their noise and resonances with, a one-pole, and a DC blocker. Each
//! filters one sample at a time; a model loops over its block.
//!
//! The filters keep the C++ operation order so the port matches Plaits'
//! recordings. A model calls [`Svf::flush_denormals`] (and the like) once
//! per block on filters whose input can fall silent, so a decaying state
//! never sinks into the slow subnormal range.
//!
//! Ported from `stmlib/dsp/filter.h`. Copyright 2014 Emilie Gillet. MIT
//! licence; see the notice in [`crate::plaits`].

use super::dsp::flush_denormal;

/// `c * π^n`, computed in `f64` as the C++ does when it multiplies a float
/// literal by stmlib's `M_PI_POW_*` macros, then rounded to `f32`.
const fn times_pi_pow(c: f32, n: u32) -> f32 {
    let mut x = c as f64;
    let mut i = 0;
    while i < n {
        x *= std::f64::consts::PI;
        i += 1;
    }
    x as f32
}

const PI_F: f32 = std::f32::consts::PI;

/// How a cutoff becomes a filter coefficient: stmlib's approximations of
/// `tan(π f)`, cheapest first.
#[derive(Debug, Clone, Copy)]
pub(super) enum Approximation {
    /// Good below about 8 kHz.
    Dirty,
    /// Tuned for 16 Hz to 16 kHz at 48 kHz.
    Fast,
    /// Good across the audio range.
    Accurate,
}

/// `tan(π f)` as `approximation` computes it (`OnePole::tan`).
// stmlib's digits, kept so each parses to the same f32 the C++ does.
#[allow(clippy::excessive_precision)]
#[inline]
pub(super) fn tan(approximation: Approximation, f: f32) -> f32 {
    match approximation {
        Approximation::Dirty => {
            const A: f32 = times_pi_pow(3.736e-01, 3);
            f * (PI_F + A * f * f)
        }
        Approximation::Fast => {
            const A: f32 = times_pi_pow(3.260e-01, 3);
            const B: f32 = times_pi_pow(1.823e-01, 5);
            let f2 = f * f;
            f * (PI_F + f2 * (A + B * f2))
        }
        Approximation::Accurate => {
            const A: f32 = times_pi_pow(3.333314036e-01, 3);
            const B: f32 = times_pi_pow(1.333923995e-01, 5);
            const C: f32 = times_pi_pow(5.33740603e-02, 7);
            const D: f32 = times_pi_pow(2.900525e-03, 9);
            const E: f32 = times_pi_pow(9.5168091e-03, 11);
            let f2 = f * f;
            f * (PI_F + f2 * (A + f2 * (B + f2 * (C + f2 * (D + f2 * E)))))
        }
    }
}

/// The three outputs of one [`Svf`] step.
#[derive(Debug, Clone, Copy)]
pub(super) struct SvfOut {
    pub lp: f32,
    pub bp: f32,
    pub hp: f32,
}

/// A two-pole state-variable filter (stmlib's `Svf`), low-, band- and
/// high-pass at once.
#[derive(Debug, Clone, Copy)]
pub(super) struct Svf {
    g: f32,
    r: f32,
    h: f32,
    state_1: f32,
    state_2: f32,
}

impl Svf {
    /// A filter at rest (`Init`).
    pub(super) fn new() -> Self {
        let mut svf = Self {
            g: 0.0,
            r: 0.0,
            h: 0.0,
            state_1: 0.0,
            state_2: 0.0,
        };
        svf.set_f_q(Approximation::Dirty, 0.01, 100.0);
        svf
    }

    /// Sets the cutoff `f` (cycles per sample) and the resonance.
    #[inline]
    pub(super) fn set_f_q(&mut self, approximation: Approximation, f: f32, resonance: f32) {
        self.g = tan(approximation, f);
        self.r = 1.0 / resonance;
        self.h = 1.0 / (1.0 + self.r * self.g + self.g * self.g);
    }

    /// Filters one sample.
    #[inline]
    pub(super) fn process(&mut self, input: f32) -> SvfOut {
        let hp = (input - self.r * self.state_1 - self.g * self.state_1 - self.state_2) * self.h;
        let bp = self.g * hp + self.state_1;
        self.state_1 = self.g * hp + bp;
        let lp = self.g * bp + self.state_2;
        self.state_2 = self.g * bp + lp;
        SvfOut { lp, bp, hp }
    }

    #[inline]
    pub(super) fn low_pass(&mut self, input: f32) -> f32 {
        self.process(input).lp
    }

    #[inline]
    pub(super) fn band_pass(&mut self, input: f32) -> f32 {
        self.process(input).bp
    }

    #[inline]
    pub(super) fn high_pass(&mut self, input: f32) -> f32 {
        self.process(input).hp
    }

    /// Filters one sample through a blend that sweeps from low-pass (`mode`
    /// 0) through band-pass (0.5) to high-pass (1): stmlib's
    /// `ProcessMultimodeLPtoHP`.
    #[inline]
    pub(super) fn multimode_lp_to_hp(&mut self, input: f32, mode: f32) -> f32 {
        let hp_gain = super::dsp::min(-mode * 2.0 + 1.0, 0.0);
        let bp_gain = 1.0 - 2.0 * (mode - 0.5).abs();
        let lp_gain = super::dsp::max(1.0 - mode * 2.0, 0.0);
        let SvfOut { lp, bp, hp } = self.process(input);
        hp_gain * hp + bp_gain * bp + lp_gain * lp
    }

    pub(super) fn flush_denormals(&mut self) {
        self.state_1 = flush_denormal(self.state_1);
        self.state_2 = flush_denormal(self.state_2);
    }
}

/// A one-pole filter (stmlib's `OnePole`), low- or high-pass.
#[derive(Debug, Clone, Copy)]
pub(super) struct OnePole {
    g: f32,
    gi: f32,
    state: f32,
}

impl OnePole {
    /// A filter at rest (`Init`).
    pub(super) fn new() -> Self {
        let mut filter = Self {
            g: 0.0,
            gi: 0.0,
            state: 0.0,
        };
        filter.set_f(Approximation::Dirty, 0.01);
        filter
    }

    /// Sets the cutoff `f` (cycles per sample).
    #[inline]
    pub(super) fn set_f(&mut self, approximation: Approximation, f: f32) {
        self.g = tan(approximation, f);
        self.gi = 1.0 / (1.0 + self.g);
    }

    /// Filters one sample, returning the low-pass output.
    #[inline]
    pub(super) fn low_pass(&mut self, input: f32) -> f32 {
        let lp = (self.g * input + self.state) * self.gi;
        self.state = self.g * (input - lp) + lp;
        lp
    }

    /// Filters one sample, returning the high-pass output.
    #[inline]
    pub(super) fn high_pass(&mut self, input: f32) -> f32 {
        input - self.low_pass(input)
    }

    pub(super) fn flush_denormals(&mut self) {
        self.state = flush_denormal(self.state);
    }
}

/// Removes a signal's DC offset (stmlib's `DCBlocker`).
#[derive(Debug, Clone, Copy)]
pub(super) struct DcBlocker {
    pole: f32,
    x: f32,
    y: f32,
}

impl DcBlocker {
    pub(super) fn new(pole: f32) -> Self {
        Self {
            pole,
            x: 0.0,
            y: 0.0,
        }
    }

    #[inline]
    pub(super) fn process(&mut self, input: f32) -> f32 {
        let old_x = self.x;
        self.x = input;
        self.y = self.y * self.pole + self.x - old_x;
        self.y
    }

    pub(super) fn flush_denormals(&mut self) {
        self.x = flush_denormal(self.x);
        self.y = flush_denormal(self.y);
    }
}
