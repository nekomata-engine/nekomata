//! The noise source of Plaits' noisy models: stmlib's linear congruential
//! generator. Plaits keeps one for the whole process; the port gives each
//! model its own, seeded as stmlib seeds its, so a part's noise doesn't
//! depend on what other parts play and a model's output matches Plaits'
//! own recordings.
//!
//! Ported from `stmlib/utils/random.{h,cc}`. Copyright 2012 Emilie Gillet.
//! MIT licence; see the notice in [`crate::plaits`].

/// stmlib's initial state.
const SEED: u32 = 0x21;

pub(super) struct Random {
    state: u32,
}

impl Random {
    pub(super) const fn new() -> Self {
        Self { state: SEED }
    }

    /// The next 32 random bits.
    #[inline]
    pub(super) fn get_word(&mut self) -> u32 {
        self.state = self
            .state
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        self.state
    }

    /// A random value in `0.0..1.0`.
    #[inline]
    pub(super) fn get_float(&mut self) -> f32 {
        self.get_word() as f32 / 4_294_967_296.0
    }

    /// Sparse random impulses: on average `frequency` per sample, each
    /// `0.0..1.0`, else silence. Plaits' `Dust` (`plaits/dsp/noise/dust.h`).
    #[inline]
    pub(super) fn dust(&mut self, frequency: f32) -> f32 {
        let inv_frequency = 1.0 / frequency;
        let u = self.get_float();
        if u < frequency {
            u * inv_frequency
        } else {
            0.0
        }
    }

    /// A signed 16-bit sample.
    #[inline]
    pub(super) fn get_sample(&mut self) -> i16 {
        (self.get_word() >> 16) as i16
    }
}
