//! String machine (`synth.STRING_MACHINE`): a 1970s string ensemble. A
//! chord of divide-down organ voices goes through a low-pass filter and a
//! three-phase chorus. Harmonics picks the chord, morph the registration
//! (from saws, string-like, to squares, organ-like), timbre the filter's
//! brightness and, away from its middle, the chorus. The two outputs are
//! the chorus's left and right channels: the chord notes are split
//! between them, so each is a different blend.
//!
//! Ported from `plaits/dsp/engine2/string_machine_engine.{h,cc}` and
//! `plaits/dsp/fx/ensemble.h`. Copyright 2021 Emilie Gillet. MIT licence;
//! see the notice in [`crate::plaits`].

use super::chord_bank::{ChordBank, NUM_NOTES};
use super::dsp::{constrain, integral_fractional, max, note_to_frequency, semitones_to_ratio};
use super::filter::NaiveSvf;
use super::resources::LUT_SINE;
use super::string_synth_oscillator::{REGISTRATION_SIZE, StringSynthOscillator};
use super::{BlockParams, ModelDsp, WorkAllocator, WorkBuffer, WorkSlice};

/// Saw and square amplitudes at three octaves, which morph sweeps through.
const REGISTRATIONS: [[f32; 6]; 11] = [
    [1.0, 0.0, 0.0, 0.0, 0.0, 0.0], // Saw
    [0.5, 0.0, 0.5, 0.0, 0.0, 0.0], // Saw + saw
    [0.4, 0.0, 0.2, 0.0, 0.4, 0.0], // Full saw
    [0.3, 0.0, 0.0, 0.3, 0.0, 0.4], // Full saw + square hybrid
    [0.3, 0.0, 0.0, 0.0, 0.0, 0.7], // Saw + high square harmonic
    [0.2, 0.0, 0.0, 0.2, 0.0, 0.6], // Weird hybrid
    [0.0, 0.2, 0.1, 0.0, 0.2, 0.5], // Saw-square high harmonic
    [0.0, 0.3, 0.0, 0.3, 0.0, 0.4], // Square high harmonic
    [0.0, 0.4, 0.0, 0.3, 0.0, 0.3], // Full square
    [0.0, 0.5, 0.0, 0.5, 0.0, 0.0], // Square + square
    [0.0, 1.0, 0.0, 0.0, 0.0, 0.0], // Square
];

/// The registration for a morph setting, crossfaded between neighbours.
fn compute_registration(registration: f32) -> [f32; REGISTRATION_SIZE] {
    let (integral, fractional) =
        integral_fractional(registration * (REGISTRATIONS.len() as f32 - 1.001));
    let integral = integral as usize;
    let mut amplitudes = [0.0; REGISTRATION_SIZE];
    for (i, amplitude) in amplitudes.iter_mut().take(6).enumerate() {
        let a = REGISTRATIONS[integral][i];
        let b = REGISTRATIONS[integral + 1][i];
        *amplitude = a + (b - a) * fractional;
    }
    amplitudes
}

/// Floats in the chorus's delay memory: two lines of 511 and their gaps.
const ENSEMBLE_SIZE: usize = 1024;
const ENSEMBLE_MASK: i32 = ENSEMBLE_SIZE as i32 - 1;
/// Where the right channel's line starts.
const LINE_R_BASE: i32 = 512;

/// A string-machine chorus: three taps per channel, swept by a slow and a
/// fast LFO 120 degrees apart. Plaits' `Ensemble`, its `FxEngine` program
/// written out.
struct Ensemble {
    buffer: WorkSlice,
    write_ptr: i32,
    amount: f32,
    depth: f32,
    phase_1: u32,
    phase_2: u32,
}

/// `lut_sine` at a 32-bit phase, uninterpolated: Plaits' `SineRaw`.
#[inline]
fn sine_raw(phase: u32) -> f32 {
    LUT_SINE[(phase >> (32 - 9)) as usize]
}

impl Ensemble {
    fn new(work: &mut WorkAllocator) -> Self {
        Self {
            buffer: work.allocate(ENSEMBLE_SIZE),
            write_ptr: 0,
            amount: 0.0,
            depth: 0.0,
            phase_1: 0,
            phase_2: 0,
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], work: &mut WorkBuffer) {
        const ONE_THIRD: u32 = 1_417_339_207;
        const TWO_THIRD: u32 = 2_834_678_415;
        let buffer = work.get_mut(self.buffer);

        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            self.write_ptr -= 1;
            if self.write_ptr < 0 {
                self.write_ptr += ENSEMBLE_SIZE as i32;
            }
            let write_ptr = self.write_ptr;
            let dry_amount = 1.0 - self.amount * 0.5;

            // The LFOs.
            self.phase_1 = self.phase_1.wrapping_add(67_289); // 0.75 Hz
            self.phase_2 = self.phase_2.wrapping_add(589_980); // 6.57 Hz
            let slow_0 = sine_raw(self.phase_1);
            let slow_120 = sine_raw(self.phase_1.wrapping_add(ONE_THIRD));
            let slow_240 = sine_raw(self.phase_1.wrapping_add(TWO_THIRD));
            let fast_0 = sine_raw(self.phase_2);
            let fast_120 = sine_raw(self.phase_2.wrapping_add(ONE_THIRD));
            let fast_240 = sine_raw(self.phase_2.wrapping_add(TWO_THIRD));

            // Max deviation: 176 samples.
            let a = self.depth * 160.0;
            let b = self.depth * 16.0;

            let mod_1 = slow_0 * a + fast_0 * b;
            let mod_2 = slow_120 * a + fast_120 * b;
            let mod_3 = slow_240 * a + fast_240 * b;

            // Each channel into its own line.
            buffer[(write_ptr & ENSEMBLE_MASK) as usize] = 0.0 + *l * 1.0;
            buffer[((write_ptr + LINE_R_BASE) & ENSEMBLE_MASK) as usize] = 0.0 + *r * 1.0;

            let tap = |buffer: &[f32], base: i32, offset: f32| -> f32 {
                let (integral, fractional) = integral_fractional(offset);
                let a = buffer[((write_ptr + integral + base) & ENSEMBLE_MASK) as usize];
                let b = buffer[((write_ptr + integral + base + 1) & ENSEMBLE_MASK) as usize];
                a + (b - a) * fractional
            };

            let mut wet = 0.0;
            wet += tap(buffer, 0, mod_1 + 192.0) * 0.33;
            wet += tap(buffer, 0, mod_2 + 192.0) * 0.33;
            wet += tap(buffer, LINE_R_BASE, mod_3 + 192.0) * 0.33;
            *l = wet * self.amount + *l * dry_amount;

            let mut wet = 0.0;
            wet += tap(buffer, LINE_R_BASE, mod_1 + 192.0) * 0.33;
            wet += tap(buffer, LINE_R_BASE, mod_2 + 192.0) * 0.33;
            wet += tap(buffer, 0, mod_3 + 192.0) * 0.33;
            *r = wet * self.amount + *r * dry_amount;
        }
    }
}

pub(super) struct StringMachine {
    chords: ChordBank,
    ensemble: Ensemble,
    divide_down_voices: [StringSynthOscillator; NUM_NOTES],
    svf: [NaiveSvf; 2],
    morph_lp: f32,
}

impl ModelDsp for StringMachine {
    const OUT_GAIN: f32 = 0.8;
    const AUX_GAIN: f32 = 0.8;

    fn new(work: &mut WorkAllocator) -> Self {
        Self {
            chords: ChordBank::new(),
            ensemble: Ensemble::new(work),
            divide_down_voices: std::array::from_fn(|_| StringSynthOscillator::new()),
            svf: [NaiveSvf::new(), NaiveSvf::new()],
            morph_lp: 0.0,
        }
    }

    fn render(
        &mut self,
        params: &BlockParams,
        out: &mut [f32],
        aux: &mut [f32],
        work: &mut WorkBuffer,
    ) {
        let c = &params.controls;
        self.morph_lp += 0.1 * (c.morph - self.morph_lp);

        self.chords.set_chord(c.harmonics);

        let registration = compute_registration(max(self.morph_lp, 0.0));

        // The chord, alternate notes to each output.
        out.fill(0.0);
        aux.fill(0.0);
        let f0 = note_to_frequency(c.note) * 0.998;
        let ratios = *self.chords.ratios();
        for (note, (voice, ratio)) in self.divide_down_voices.iter_mut().zip(ratios).enumerate() {
            let note_f0 = f0 * ratio;
            let divide_down_gain = constrain(4.0 - note_f0 * 32.0, 0.0, 1.0);
            let target = if note & 1 == 1 { &mut *aux } else { &mut *out };
            voice.render(note_f0, &registration, 0.25 * divide_down_gain, target);
        }

        // The filter.
        let cutoff = 2.2 * f0 * semitones_to_ratio(120.0 * c.timbre);
        self.svf[0].set_f_q(cutoff, 1.0);
        self.svf[1].set_f_q(cutoff * 1.5, 1.0);

        // Mixdown.
        for (o, a) in out.iter_mut().zip(aux.iter_mut()) {
            let l = self.svf[0].low_pass(*o);
            let r = self.svf[1].low_pass(*a);
            *o = 0.66 * l + 0.33 * r;
            *a = 0.66 * r + 0.33 * l;
        }

        // The chorus.
        self.ensemble.amount = (c.timbre - 0.5).abs() * 2.0;
        self.ensemble.depth = 0.35 + 0.65 * c.timbre;
        self.ensemble.process(out, aux, work);
    }
}
