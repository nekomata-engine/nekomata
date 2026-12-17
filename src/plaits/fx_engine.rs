//! The delay-memory engine Mutable Instruments' effects are written on:
//! the parts of stmlib's `fx_engine.h` that the diffuser ([`super::diffuser`])
//! and the reverb ([`super::reverb`]) use. An effect lays its delay lines
//! end to end in one circular memory ([`Lines`]) and runs each sample
//! through it as a [`Context`]: reads, writes and all-passes on an
//! accumulator. Copyright 2014 Emilie Gillet. MIT licence; see the notice
//! in [`crate::plaits`].

use super::dsp::{flush_denormal, integral_fractional};

/// A word of delay memory: how a sample is stored, as stmlib's formats.
pub(super) trait Word: Copy {
    fn decode(self) -> f32;
    fn encode(x: f32) -> Self;
}

/// `FORMAT_12_BIT`: a 16-bit word holding 12 bits of fraction.
impl Word for u16 {
    #[inline]
    fn decode(self) -> f32 {
        self as i16 as f32 / 4096.0
    }

    #[inline]
    fn encode(x: f32) -> Self {
        ((x * 4096.0) as i32).clamp(-32768, 32767) as i16 as u16
    }
}

/// `FORMAT_32_BIT`, flushed: a line decaying into subnormals while the
/// effect still rings would make its math slow.
impl Word for f32 {
    #[inline]
    fn decode(self) -> f32 {
        self
    }

    #[inline]
    fn encode(x: f32) -> Self {
        flush_denormal(x)
    }
}

/// An effect's delay lines, laid end to end in a memory of `size` words.
pub(super) struct Lines<const N: usize> {
    lengths: [i32; N],
    /// Where each line starts: one word past the end of the one before.
    bases: [i32; N],
    mask: i32,
}

impl<const N: usize> Lines<N> {
    /// Lines of `lengths`, in memory order, in a memory of `size` words, a
    /// power of two that holds them all.
    pub(super) const fn new(lengths: [i32; N], size: i32) -> Self {
        assert!(size > 0 && size & (size - 1) == 0, "a power of two");
        let mut bases = [0; N];
        let mut i = 1;
        while i < N {
            bases[i] = bases[i - 1] + lengths[i - 1] + 1;
            i += 1;
        }
        assert!(bases[N - 1] + lengths[N - 1] < size, "the lines fit");
        Self {
            lengths,
            bases,
            mask: size - 1,
        }
    }
}

/// One sample's pass through the delay memory: stmlib's
/// `FxEngine::Context`.
pub(super) struct Context<'a, W: Word, const N: usize> {
    buffer: &'a mut [W],
    lines: &'static Lines<N>,
    write_ptr: i32,
    /// The value being worked on.
    pub(super) accumulator: f32,
    previous_read: f32,
}

impl<'a, W: Word, const N: usize> Context<'a, W, N> {
    /// A pass through `buffer`, laid out as `lines`, with the write head at
    /// `write_ptr`.
    #[inline]
    pub(super) fn new(buffer: &'a mut [W], lines: &'static Lines<N>, write_ptr: i32) -> Self {
        Self {
            buffer,
            lines,
            write_ptr,
            accumulator: 0.0,
            previous_read: 0.0,
        }
    }

    #[inline]
    fn at(&self, line: usize, offset: i32) -> usize {
        ((self.write_ptr + self.lines.bases[line] + offset) & self.lines.mask) as usize
    }

    #[inline]
    pub(super) fn load(&mut self, value: f32) {
        self.accumulator = value;
    }

    #[inline]
    pub(super) fn read_in(&mut self, value: f32, scale: f32) {
        self.accumulator += value * scale;
    }

    /// Adds `scale` times the line's oldest sample.
    #[inline]
    pub(super) fn read_tail(&mut self, line: usize, scale: f32) {
        let r = self.buffer[self.at(line, self.lines.lengths[line] - 1)].decode();
        self.previous_read = r;
        self.accumulator += r * scale;
    }

    /// Writes the accumulator `offset` samples into the line, then scales
    /// it.
    #[inline]
    pub(super) fn write_at(&mut self, line: usize, offset: i32, scale: f32) {
        let i = self.at(line, offset);
        self.buffer[i] = W::encode(self.accumulator);
        self.accumulator *= scale;
    }

    /// Writes the accumulator at the line's head, then scales it.
    #[inline]
    pub(super) fn write(&mut self, line: usize, scale: f32) {
        self.write_at(line, 0, scale);
    }

    #[inline]
    pub(super) fn write_all_pass(&mut self, line: usize, scale: f32) {
        self.write(line, scale);
        self.accumulator += self.previous_read;
    }

    /// Adds `scale` times the line read `offset` samples in, the offset
    /// swung by `amplitude` times `lfo`.
    #[inline]
    pub(super) fn interpolate(
        &mut self,
        line: usize,
        offset: f32,
        lfo: f32,
        amplitude: f32,
        scale: f32,
    ) {
        let (integral, fractional) = integral_fractional(offset + amplitude * lfo);
        let a = self.buffer[self.at(line, integral)].decode();
        let b = self.buffer[self.at(line, integral + 1)].decode();
        let x = a + (b - a) * fractional;
        self.previous_read = x;
        self.accumulator += x * scale;
    }

    /// The accumulator through a one-pole low-pass of `state`.
    #[inline]
    pub(super) fn lp(&mut self, state: &mut f32, coefficient: f32) {
        *state += coefficient * (self.accumulator - *state);
        self.accumulator = *state;
    }
}
