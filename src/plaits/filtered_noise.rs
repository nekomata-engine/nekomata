//! Filtered noise (`synth.FILTERED_NOISE`): clocked noise, from rumbling
//! sample-and-hold to white hiss, through a resonant filter that sweeps
//! from low-pass to band-pass to high-pass (main), or through two
//! band-passes a few octaves apart (aux).
//!
//! Ported from `plaits/dsp/engine/noise_engine.{h,cc}` and
//! `plaits/dsp/noise/clocked_noise.h`. Copyright 2016 Emilie Gillet. MIT
//! licence; see the notice in [`crate::plaits`].

use super::dsp::{
    ParameterInterpolator, constrain, next_blep_sample, note_to_frequency, semitones_to_ratio,
    this_blep_sample,
};
use super::filter::{Approximation, Svf};
use super::random::Random;
use super::{BlockParams, MAX_BLOCK_SIZE, ModelDsp, WorkAllocator, WorkBuffer, WorkSlice, trigger};

/// Random values held for a clock period, with band-limited steps; above
/// a quarter of the sample rate it fades into raw white noise.
struct ClockedNoise {
    phase: f32,
    sample: f32,
    next_sample: f32,
    frequency: f32,
}

impl ClockedNoise {
    fn new() -> Self {
        Self {
            phase: 0.0,
            sample: 0.0,
            next_sample: 0.0,
            frequency: 0.001,
        }
    }

    fn render(&mut self, sync: bool, frequency: f32, random: &mut Random, out: &mut [f32]) {
        let frequency = constrain(frequency, 0.0, 1.0);
        let mut fm = ParameterInterpolator::new(self.frequency, frequency, out.len());
        let mut next_sample = self.next_sample;
        let mut sample = self.sample;
        if sync {
            self.phase = 1.0;
        }
        for o in out.iter_mut() {
            let mut this_sample = next_sample;
            next_sample = 0.0;
            let frequency = fm.next();
            let raw_sample = random.get_float() * 2.0 - 1.0;
            let raw_amount = constrain(4.0 * (frequency - 0.25), 0.0, 1.0);
            self.phase += frequency;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                let t = self.phase / frequency;
                let new_sample = raw_sample;
                let discontinuity = new_sample - sample;
                this_sample += discontinuity * this_blep_sample(t);
                next_sample += discontinuity * next_blep_sample(t);
                sample = new_sample;
            }
            next_sample += sample;
            *o = this_sample + raw_amount * (raw_sample - this_sample);
        }
        self.next_sample = next_sample;
        self.sample = sample;
        self.frequency = fm.value();
    }
}

pub(super) struct FilteredNoise {
    clocked_noise: [ClockedNoise; 2],
    lp_hp_filter: Svf,
    bp_filter: [Svf; 2],
    previous_f0: f32,
    previous_f1: f32,
    previous_q: f32,
    previous_mode: f32,
    random: Random,
    /// The second noise source's block.
    temp: WorkSlice,
}

impl ModelDsp for FilteredNoise {
    const OUT_GAIN: f32 = -1.0;
    const AUX_GAIN: f32 = -1.0;

    fn new(work: &mut WorkAllocator) -> Self {
        Self {
            clocked_noise: [ClockedNoise::new(), ClockedNoise::new()],
            lp_hp_filter: Svf::new(),
            bp_filter: [Svf::new(), Svf::new()],
            previous_f0: 0.0,
            previous_f1: 0.0,
            previous_q: 0.0,
            previous_mode: 0.0,
            random: Random::new(),
            temp: work.allocate(MAX_BLOCK_SIZE),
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
        let size = out.len();
        let temp = &mut work.get_mut(self.temp)[..size];

        let f0 = note_to_frequency(c.note);
        let f1 = note_to_frequency(c.note + c.harmonics * 48.0 - 24.0);
        // A part's trigger is always patched, which lowers the clock's
        // range by two octaves.
        let clock_lowest_note = -24.0;
        let clock_f = note_to_frequency(c.timbre * (128.0 - clock_lowest_note) + clock_lowest_note);
        let q = 0.5 * semitones_to_ratio(c.morph * 120.0);
        let sync = params.trigger & trigger::RISING_EDGE != 0;
        let [noise_1, noise_2] = &mut self.clocked_noise;
        noise_1.render(sync, clock_f, &mut self.random, aux);
        noise_2.render(sync, clock_f * f1 / f0, &mut self.random, temp);

        let mut f0_modulation = ParameterInterpolator::new(self.previous_f0, f0, size);
        let mut f1_modulation = ParameterInterpolator::new(self.previous_f1, f1, size);
        let mut q_modulation = ParameterInterpolator::new(self.previous_q, q, size);
        let mut mode_modulation = ParameterInterpolator::new(self.previous_mode, c.harmonics, size);

        for ((o, a), t) in out.iter_mut().zip(aux.iter_mut()).zip(temp.iter()) {
            let f0 = f0_modulation.next();
            let f1 = f1_modulation.next();
            let q = q_modulation.next();
            let gain = 1.0 / ((0.5 + q) * 40.0 * f0).sqrt();
            self.lp_hp_filter.set_f_q(Approximation::Accurate, f0, q);
            self.bp_filter[0].set_f_q(Approximation::Accurate, f0, q);
            self.bp_filter[1].set_f_q(Approximation::Accurate, f1, q);
            let input_1 = *a * gain;
            let input_2 = *t * gain;
            *o = self
                .lp_hp_filter
                .multimode_lp_to_hp(input_1, mode_modulation.next());
            *a = self.bp_filter[0].band_pass(input_1) + self.bp_filter[1].band_pass(input_2);
        }
        self.previous_f0 = f0_modulation.value();
        self.previous_f1 = f1_modulation.value();
        self.previous_q = q_modulation.value();
        self.previous_mode = mode_modulation.value();
        self.lp_hp_filter.flush_denormals();
        for filter in &mut self.bp_filter {
            filter.flush_denormals();
        }
    }
}
