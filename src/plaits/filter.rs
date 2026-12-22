//! stmlib's filters the models and a part's tone use: the state-variable
//! filters, the Chamberlin one, a one-pole, a DC blocker, a limiter, and
//! the tangent approximations that tune them.
//!
//! The filters keep the C++ operation order so the port matches Plaits'
//! recordings. [`Svf`], [`NaiveSvf`] and [`OnePole`] flush their state to
//! zero once it is too small to hear; a model calls
//! [`DcBlocker::flush_denormals`] once per block, so a decaying state never
//! sinks into the slow subnormal range.
//!
//! Ported from `stmlib/dsp/filter.h`. Copyright 2014 Emilie Gillet. MIT
//! licence; see the notice in [`crate::plaits`].

use std::f64::consts::PI;

use super::dsp::flush_denormal;

/// How a filter turns a cutoff into its coefficient: stmlib's
/// `FrequencyApproximation`, cheaper polynomials in place of `tan`.
#[derive(Debug, Clone, Copy)]
pub(super) enum Approximation {
    /// Good below about 8 kHz.
    Dirty,
    /// Tuned for 16 Hz to 16 kHz at 48 kHz.
    Fast,
    /// Good across the audio range.
    Accurate,
}

// stmlib writes these as `0.326f * M_PI_POW_3` with unparenthesised macros,
// so the float literal is widened and multiplied by pi left to right in
// double, then stored as float.
const fn times_pi(x: f32, powers: u32) -> f32 {
    let mut v = x as f64;
    let mut i = 0;
    while i < powers {
        v *= PI;
        i += 1;
    }
    v as f32
}

const PI_F: f32 = PI as f32;
const DIRTY_A: f32 = times_pi(3.736e-01, 3);
const FAST_A: f32 = times_pi(3.260e-01, 3);
const FAST_B: f32 = times_pi(1.823e-01, 5);
// stmlib's digits, kept so each parses to the same f32 the C++ does.
#[allow(clippy::excessive_precision)]
const ACCURATE: [f32; 5] = [
    times_pi(3.333314036e-01, 3),
    times_pi(1.333923995e-01, 5),
    times_pi(5.33740603e-02, 7),
    times_pi(2.900525e-03, 9),
    times_pi(9.5168091e-03, 11),
];

/// `tan(pi * f)`, approximated: a filter coefficient for cutoff `f` in
/// cycles per sample.
#[inline]
pub(super) const fn tan(approximation: Approximation, f: f32) -> f32 {
    match approximation {
        Approximation::Dirty => f * (PI_F + DIRTY_A * f * f),
        Approximation::Fast => {
            let f2 = f * f;
            f * (PI_F + f2 * (FAST_A + FAST_B * f2))
        }
        Approximation::Accurate => {
            let [a, b, c, d, e] = ACCURATE;
            let f2 = f * f;
            f * (PI_F + f2 * (a + f2 * (b + f2 * (c + f2 * (d + f2 * e)))))
        }
    }
}

/// The outputs of one [`Svf`] step.
#[derive(Debug, Clone, Copy)]
pub(super) struct SvfOutputs {
    pub lp: f32,
    pub bp: f32,
    pub hp: f32,
}

/// A two-pole state-variable filter with low-, band- and high-pass outputs.
/// stmlib's `Svf`.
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

    /// Sets the cutoff `f` (cycles per sample) and the resonance `q`.
    #[inline]
    pub(super) const fn set_f_q(&mut self, approximation: Approximation, f: f32, resonance: f32) {
        self.g = tan(approximation, f);
        self.r = 1.0 / resonance;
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
    pub(super) fn process(&mut self, input: f32) -> SvfOutputs {
        let hp = (input - self.r * self.state_1 - self.g * self.state_1 - self.state_2) * self.h;
        let bp = self.g * hp + self.state_1;
        self.state_1 = flush_denormal(self.g * hp + bp);
        let lp = self.g * bp + self.state_2;
        self.state_2 = flush_denormal(self.g * bp + lp);
        SvfOutputs { lp, bp, hp }
    }

    #[inline]
    pub(super) fn low_pass(&mut self, input: f32) -> f32 {
        self.process(input).lp
    }

    /// [`Svf::low_pass`] without the flush, so the state's chain from one
    /// sample to the next is shorter: the caller calls
    /// [`Svf::flush_denormals`] once per block instead. A tail falls from
    /// the flush threshold to subnormal far slower than one block.
    #[inline]
    pub(super) fn low_pass_unflushed(&mut self, input: f32) -> f32 {
        let hp = (input - self.r * self.state_1 - self.g * self.state_1 - self.state_2) * self.h;
        let bp = self.g * hp + self.state_1;
        self.state_1 = self.g * hp + bp;
        let lp = self.g * bp + self.state_2;
        self.state_2 = self.g * bp + lp;
        lp
    }

    /// Whether the state is exactly zero: fed silence, the filter then
    /// puts out silence.
    #[inline]
    pub(super) fn is_at_rest(&self) -> bool {
        self.state_1 == 0.0 && self.state_2 == 0.0
    }

    /// Flushes a state decayed below hearing to zero, for a filter run
    /// with [`Svf::low_pass_unflushed`].
    pub(super) fn flush_denormals(&mut self) {
        self.state_1 = flush_denormal(self.state_1);
        self.state_2 = flush_denormal(self.state_2);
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
        let SvfOutputs { lp, bp, hp } = self.process(input);
        hp_gain * hp + bp_gain * bp + lp_gain * lp
    }
}

/// The Chamberlin state-variable filter, cheaper than [`Svf`] and fine at
/// low cutoffs. stmlib's `NaiveSvf`.
pub(super) struct NaiveSvf {
    f: f32,
    damp: f32,
    lp: f32,
    bp: f32,
}

impl NaiveSvf {
    pub(super) fn new() -> Self {
        let mut svf = Self {
            f: 0.0,
            damp: 0.0,
            lp: 0.0,
            bp: 0.0,
        };
        svf.set_f_q(0.01, 100.0);
        svf
    }

    /// Sets the cutoff `f` (cycles per sample, held below 0.158) and the
    /// resonance; stmlib's approximate (non-`EXACT`) tuning.
    #[inline]
    pub(super) fn set_f_q(&mut self, f: f32, resonance: f32) {
        let f = if f < 0.158 { f } else { 0.158 };
        self.f = 2.0 * PI_F * f;
        self.damp = 1.0 / resonance;
    }

    /// Filters one sample; returns the low-pass output.
    #[inline]
    pub(super) fn low_pass(&mut self, input: f32) -> f32 {
        let bp_normalized = self.bp * self.damp;
        let notch = input - bp_normalized;
        self.lp = flush_denormal(self.lp + self.f * self.bp);
        let hp = notch - self.lp;
        self.bp = flush_denormal(self.bp + self.f * hp);
        self.lp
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
        self.state = flush_denormal(self.g * (input - lp) + lp);
        lp
    }

    /// Filters one sample, returning the high-pass output.
    #[inline]
    pub(super) fn high_pass(&mut self, input: f32) -> f32 {
        input - self.low_pass(input)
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

/// A peak limiter with a slow release. stmlib's `Limiter`; Plaits runs it
/// on the outputs of models with a negative gain.
#[derive(Debug, Clone, Copy)]
pub(super) struct Limiter {
    peak: f32,
}

impl Limiter {
    pub(super) fn new() -> Self {
        Self { peak: 0.5 }
    }

    /// Scales `in_out` by `pre_gain` and limits it in place.
    pub(super) fn process(&mut self, pre_gain: f32, in_out: &mut [f32]) {
        for s in in_out.iter_mut() {
            let x = *s * pre_gain;
            let error = x.abs() - self.peak;
            self.peak += (if error > 0.0 { 0.05 } else { 0.00002 }) * error;
            let gain = if self.peak <= 1.0 {
                1.0
            } else {
                1.0 / self.peak
            };
            *s = x * gain * 0.8;
        }
        self.peak = flush_denormal(self.peak);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_flushed_svf_tail_falls_to_exact_silence_without_subnormals() {
        let mut svf = Svf::new();
        svf.set_f_q(Approximation::Fast, 0.01, 0.5);
        let mut last = 1.0f32;
        for block in 0..20_000 {
            for i in 0..24 {
                let input = if block == 0 && i == 0 { 1.0 } else { 0.0 };
                last = svf.low_pass_unflushed(input);
                assert!(!last.is_subnormal(), "block {block}: subnormal output");
            }
            svf.flush_denormals();
        }
        assert_eq!(last, 0.0);
    }

    #[test]
    fn a_struck_svf_fed_silence_comes_to_rest_and_stays_silent() {
        // STRING's excitation filter at a low pitch and a dark timbre.
        let mut svf = Svf::new();
        svf.set_f_q(Approximation::Dirty, 0.005, 0.5);
        assert!(svf.is_at_rest());
        svf.low_pass(1.0);
        assert!(!svf.is_at_rest());
        let rested = (0..48_000).position(|_| {
            svf.low_pass(0.0);
            svf.is_at_rest()
        });
        assert!(
            rested.is_some_and(|n| n < 4_800),
            "rests within 0.1 s: {rested:?}"
        );
        assert_eq!(svf.low_pass(0.0).to_bits(), 0.0f32.to_bits());
        assert!(svf.is_at_rest());
    }
}
