//! A small diffusing reverb: a chain of all-pass filters with a slowly
//! modulated tap, which smears clicks into a wash. Particle noise runs its
//! output through it.
//!
//! Ported from `plaits/dsp/fx/diffuser.h`, on [`super::fx_engine`] with
//! 12-bit samples and one LFO.
//! Copyright 2014 Emilie Gillet. MIT licence; see the notice in
//! [`crate::plaits`].

use super::cosine_oscillator::CosineOscillator;
use super::dsp::flush_denormal;
use super::fx_engine::{Context, Lines};
use super::{WorkAllocator, WorkBuffer, WorkSlice};

/// 16-bit words of delay memory.
const SIZE: i32 = 8192;

/// The delay lines, in memory order: four all-passes, two decaying
/// all-passes and the feedback delay.
static LINES: Lines<7> = Lines::new([126, 180, 269, 444, 1653, 2010, 3411], SIZE);

const AP1: usize = 0;
const AP2: usize = 1;
const AP3: usize = 2;
const AP4: usize = 3;
const DAPA: usize = 4;
const DAPB: usize = 5;
const DEL: usize = 6;

pub(super) struct Diffuser {
    buffer: WorkSlice,
    write_ptr: i32,
    lfo: CosineOscillator,
    lp_decay: f32,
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
        // A fixed-size memory, so the masked reads and writes need no
        // bounds checks.
        let buffer: &mut [u16; SIZE as usize] = work
            .get_u16_mut(self.buffer)
            .try_into()
            .expect("the diffuser's memory is SIZE words");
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
            let mut c = Context::new(&mut buffer[..], &LINES, self.write_ptr);
            c.read_in(*x, 1.0);
            c.read_tail(AP1, KAP);
            c.write_all_pass(AP1, -KAP);
            c.read_tail(AP2, KAP);
            c.write_all_pass(AP2, -KAP);
            c.read_tail(AP3, KAP);
            c.write_all_pass(AP3, -KAP);
            c.interpolate(AP4, 400.0, lfo_value, 43.0, KAP);
            c.write_all_pass(AP4, -KAP);
            c.interpolate(DEL, 3070.0, lfo_value, 340.0, rt);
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
