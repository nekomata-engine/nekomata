//! A small diffusing reverb: a chain of all-pass filters with a slowly
//! modulated tap, which smears clicks into a wash. Particle noise runs its
//! output through it.
//!
//! Ported from `plaits/dsp/fx/diffuser.h` and the parts of
//! `plaits/dsp/fx/fx_engine.h` it uses (12-bit samples, one LFO).
//! Copyright 2014 Emilie Gillet. MIT licence; see the notice in
//! [`crate::plaits`].

use super::cosine_oscillator::CosineOscillator;
use super::dsp::{flush_denormal, integral_fractional};
use super::{WorkAllocator, WorkBuffer, WorkSlice};

/// 16-bit words of delay memory.
const SIZE: i32 = 8192;
const MASK: i32 = SIZE - 1;

/// The delay lines' lengths, in memory order: four all-passes, two
/// decaying all-passes and the feedback delay.
const LENGTHS: [i32; 7] = [126, 180, 269, 444, 1653, 2010, 3411];

/// Where each delay line starts: one word past the end of the one before.
const BASES: [i32; 7] = {
    let mut bases = [0; 7];
    let mut i = 1;
    while i < 7 {
        bases[i] = bases[i - 1] + LENGTHS[i - 1] + 1;
        i += 1;
    }
    bases
};

const AP1: usize = 0;
const AP2: usize = 1;
const AP3: usize = 2;
const AP4: usize = 3;
const DAPA: usize = 4;
const DAPB: usize = 5;
const DEL: usize = 6;

#[inline]
fn decompress(value: u16) -> f32 {
    value as i16 as f32 / 4096.0
}

#[inline]
fn compress(value: f32) -> u16 {
    ((value * 4096.0) as i32).clamp(-32768, 32767) as i16 as u16
}

pub(super) struct Diffuser {
    buffer: WorkSlice,
    write_ptr: i32,
    lfo: CosineOscillator,
    lp_decay: f32,
}

/// One sample's pass through the delay memory: stmlib's `FxEngine::Context`.
struct Context<'a> {
    buffer: &'a mut [u16],
    write_ptr: i32,
    accumulator: f32,
    previous_read: f32,
    lfo_value: f32,
}

impl Context<'_> {
    #[inline]
    fn read_in(&mut self, value: f32) {
        self.accumulator += value;
    }

    /// Adds `scale` times the line's oldest sample.
    #[inline]
    fn read_tail(&mut self, line: usize, scale: f32) {
        let r = self.buffer[((self.write_ptr + BASES[line] + LENGTHS[line] - 1) & MASK) as usize];
        let r_f = decompress(r);
        self.previous_read = r_f;
        self.accumulator += r_f * scale;
    }

    /// Writes the accumulator at the line's head, then scales it.
    #[inline]
    fn write(&mut self, line: usize, scale: f32) {
        self.buffer[((self.write_ptr + BASES[line]) & MASK) as usize] = compress(self.accumulator);
        self.accumulator *= scale;
    }

    #[inline]
    fn write_all_pass(&mut self, line: usize, scale: f32) {
        self.write(line, scale);
        self.accumulator += self.previous_read;
    }

    /// Adds `scale` times the line read `offset` samples in, the offset
    /// swung by `amplitude` times the LFO.
    #[inline]
    fn interpolate(&mut self, line: usize, offset: f32, amplitude: f32, scale: f32) {
        let offset = offset + amplitude * self.lfo_value;
        let (integral, fractional) = integral_fractional(offset);
        let a =
            decompress(self.buffer[((self.write_ptr + integral + BASES[line]) & MASK) as usize]);
        let b = decompress(
            self.buffer[((self.write_ptr + integral + BASES[line] + 1) & MASK) as usize],
        );
        let x = a + (b - a) * fractional;
        self.previous_read = x;
        self.accumulator += x * scale;
    }

    #[inline]
    fn lp(&mut self, state: &mut f32, coefficient: f32) {
        *state += coefficient * (self.accumulator - *state);
        self.accumulator = *state;
    }
}

impl Diffuser {
    pub(super) fn new(work: &mut WorkAllocator) -> Self {
        Self {
            // Two 16-bit words per float.
            buffer: work.allocate(SIZE as usize / 2),
            write_ptr: 0,
            lfo: CosineOscillator::new(0.3 / 48000.0 * 32.0),
            lp_decay: 0.0,
        }
    }

    /// Diffuses `in_out` in place, `amount` wet, with feedback `rt`.
    pub(super) fn process(
        &mut self,
        amount: f32,
        rt: f32,
        in_out: &mut [f32],
        work: &mut WorkBuffer,
    ) {
        const KAP: f32 = 0.625;
        const KLP: f32 = 0.75;
        let buffer = work.get_u16_mut(self.buffer);
        let mut lp = self.lp_decay;
        for x in in_out.iter_mut() {
            self.write_ptr -= 1;
            if self.write_ptr < 0 {
                self.write_ptr += SIZE;
            }
            let lfo_value = if self.write_ptr & 31 == 0 {
                self.lfo.next()
            } else {
                self.lfo.value()
            };
            let mut c = Context {
                buffer: &mut *buffer,
                write_ptr: self.write_ptr,
                accumulator: 0.0,
                previous_read: 0.0,
                lfo_value,
            };
            c.read_in(*x);
            c.read_tail(AP1, KAP);
            c.write_all_pass(AP1, -KAP);
            c.read_tail(AP2, KAP);
            c.write_all_pass(AP2, -KAP);
            c.read_tail(AP3, KAP);
            c.write_all_pass(AP3, -KAP);
            c.interpolate(AP4, 400.0, 43.0, KAP);
            c.write_all_pass(AP4, -KAP);
            c.interpolate(DEL, 3070.0, 340.0, rt);
            c.lp(&mut lp, KLP);
            c.read_tail(DAPA, -KAP);
            c.write_all_pass(DAPA, KAP);
            c.read_tail(DAPB, KAP);
            c.write_all_pass(DAPB, -KAP);
            c.write(DEL, 2.0);
            let wet = c.accumulator;
            *x += amount * (wet - *x);
        }
        self.lp_decay = flush_denormal(lp);
    }
}
