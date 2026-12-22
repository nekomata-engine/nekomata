//! A delay line of `N` floats for the physical models: Plaits'
//! `DelayLine`. The samples live in a slice the caller passes in (a span of
//! the part's work buffer), so one model can hold several lines.
//!
//! Ported from `plaits/dsp/physical_modelling/delay_line.h`. Copyright 2016
//! Emilie Gillet. MIT licence; see the notice in [`crate::plaits`].

use super::dsp::{flush_denormal, integral_fractional};

#[derive(Debug, Clone, Copy)]
pub(super) struct DelayLine<const N: usize> {
    write_ptr: usize,
}

impl<const N: usize> DelayLine<N> {
    /// A line starting at its first slot. Its samples start as the slice
    /// holds them: zero, from a fresh work buffer.
    pub(super) const fn new() -> Self {
        Self { write_ptr: 0 }
    }

    /// Pushes `sample` in. Values too small to hear go in as zero, so a
    /// decaying line never fills with slow subnormal values.
    #[inline]
    pub(super) fn write(&mut self, line: &mut [f32], sample: f32) {
        // The pointer is always under `N`; wrapping it anyway lets a line
        // of `N` floats skip the bounds check, a branch in a hot loop.
        line[self.write_ptr % N] = flush_denormal(sample);
        self.write_ptr = (self.write_ptr + N - 1) % N;
    }

    /// Runs `sample` through an all-pass of `delay` samples.
    #[inline]
    pub(super) fn allpass(
        &mut self,
        line: &mut [f32],
        sample: f32,
        delay: usize,
        coefficient: f32,
    ) -> f32 {
        let read = line[(self.write_ptr + delay) % N];
        let write = sample + coefficient * read;
        self.write(line, write);
        -write * coefficient + read
    }

    /// The sample `delay` samples back, linearly interpolated.
    #[inline]
    pub(super) fn read(&self, line: &[f32], delay: f32) -> f32 {
        let (integral, fractional) = integral_fractional(delay);
        let i = self.write_ptr + integral as usize;
        let a = line[i % N];
        let b = line[(i + 1) % N];
        a + (b - a) * fractional
    }

    /// The sample `delay` samples back, with Hermite interpolation.
    #[inline]
    pub(super) fn read_hermite(&self, line: &[f32], delay: f32) -> f32 {
        let (integral, f) = integral_fractional(delay);
        let t = self.write_ptr + integral as usize + N;
        let xm1 = line[(t - 1) % N];
        let x0 = line[t % N];
        let x1 = line[(t + 1) % N];
        let x2 = line[(t + 2) % N];
        let c = (x1 - xm1) * 0.5;
        let v = x0 - x1;
        let w = c + v;
        let a = w + v + (x2 - x0) * 0.5;
        let b_neg = w + a;
        (((a * f) - b_neg) * f + c) * f + x0
    }
}
