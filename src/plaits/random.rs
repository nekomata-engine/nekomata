//! stmlib's random number generator, one per model instead of Plaits'
//! single global one, so parts never share a sequence.
//!
//! Ported from `stmlib/utils/random.{h,cc}`. Copyright 2012 Emilie Gillet.
//! MIT licence; see the notice in [`crate::plaits`].

/// A linear congruential generator. stmlib's `Random`.
pub(super) struct Random {
    state: u32,
}

impl Random {
    /// A generator in stmlib's initial state, which reference recordings
    /// start from.
    pub(super) fn new() -> Self {
        Self { state: 0x21 }
    }

    #[inline]
    pub(super) fn get_word(&mut self) -> u32 {
        self.state = self
            .state
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        self.state
    }

    /// A signed 16-bit sample.
    #[inline]
    pub(super) fn get_sample(&mut self) -> i16 {
        (self.get_word() >> 16) as i16
    }
}
