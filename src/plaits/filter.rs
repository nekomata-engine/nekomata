//! stmlib's filters: a one-pole and a zero-delay state-variable filter,
//! with the cheap tangent approximation Plaits' models use.
//!
//! Ported from `stmlib/dsp/filter.h`. Copyright 2014 Emilie Gillet. MIT
//! licence; see the notice in [`crate::plaits`].

use super::dsp::flush_denormal;
use std::f64::consts::PI;

/// `tan(pi f)` approximated for frequencies below about 8 kHz at 48 kHz:
/// stmlib's `FREQUENCY_DIRTY`. The constant is folded in double precision,
/// as the C++ macro expands it.
#[inline]
fn tan_dirty(f: f32) -> f32 {
    const A: f32 = (0.3736_f32 as f64 * PI * PI * PI) as f32;
    f * (PI as f32 + A * f * f)
}

/// A one-pole filter. stmlib's `OnePole`.
pub(super) struct OnePole {
    g: f32,
    gi: f32,
    state: f32,
}

impl OnePole {
    pub(super) fn new() -> Self {
        let mut filter = Self {
            g: 0.0,
            gi: 0.0,
            state: 0.0,
        };
        filter.set_f(0.01);
        filter
    }

    /// Sets the cutoff, in cycles per sample.
    #[inline]
    pub(super) fn set_f(&mut self, f: f32) {
        self.g = tan_dirty(f);
        self.gi = 1.0 / (1.0 + self.g);
    }

    /// The high-pass output for `input`.
    #[inline]
    pub(super) fn process_high_pass(&mut self, input: f32) -> f32 {
        let lp = (self.g * input + self.state) * self.gi;
        self.state = self.g * (input - lp) + lp;
        input - lp
    }

    /// Runs the high-pass over `in_out` in place.
    pub(super) fn process_high_pass_block(&mut self, in_out: &mut [f32]) {
        for s in in_out.iter_mut() {
            *s = self.process_high_pass(*s);
        }
        self.state = flush_denormal(self.state);
    }

    /// Flushes a decayed state to zero; call once a block.
    #[inline]
    pub(super) fn flush(&mut self) {
        self.state = flush_denormal(self.state);
    }
}

/// A zero-delay state-variable filter. stmlib's `Svf`.
pub(super) struct Svf {
    g: f32,
    r: f32,
    h: f32,
    state_1: f32,
    state_2: f32,
}

impl Svf {
    pub(super) fn new() -> Self {
        let mut filter = Self {
            g: 0.0,
            r: 0.0,
            h: 0.0,
            state_1: 0.0,
            state_2: 0.0,
        };
        filter.set_f_q(0.01, 100.0);
        filter
    }

    /// Sets the cutoff (cycles per sample) and resonance.
    #[inline]
    pub(super) fn set_f_q(&mut self, f: f32, resonance: f32) {
        self.g = tan_dirty(f);
        self.r = 1.0 / resonance;
        self.h = 1.0 / (1.0 + self.r * self.g + self.g * self.g);
    }

    /// One step: the band-pass output (the one the ported models use).
    #[inline]
    fn band_pass(&mut self, input: f32) -> f32 {
        let hp = (input - self.r * self.state_1 - self.g * self.state_1 - self.state_2) * self.h;
        let bp = self.g * hp + self.state_1;
        self.state_1 = self.g * hp + bp;
        let lp = self.g * bp + self.state_2;
        self.state_2 = self.g * bp + lp;
        bp
    }

    /// Band-passes `in_out` in place.
    pub(super) fn band_pass_in_place(&mut self, in_out: &mut [f32]) {
        for s in in_out.iter_mut() {
            *s = self.band_pass(*s);
        }
        self.flush();
    }

    /// Adds `gain` times the band-passed `input` to `out`.
    pub(super) fn band_pass_add(&mut self, input: &[f32], out: &mut [f32], gain: f32) {
        for (o, i) in out.iter_mut().zip(input) {
            *o += gain * self.band_pass(*i);
        }
        self.flush();
    }

    /// Flushes decayed states to zero, so a silent input rings down to
    /// exact zero instead of subnormals.
    #[inline]
    fn flush(&mut self) {
        self.state_1 = flush_denormal(self.state_1);
        self.state_2 = flush_denormal(self.state_2);
    }
}

/// A peak limiter with a slow release. stmlib's `Limiter`; Plaits runs it
/// on the loud models' outputs.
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
