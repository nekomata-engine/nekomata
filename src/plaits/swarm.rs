//! Swarm (`synth.SWARM`): eight sawtooth (main) and sine (aux) voices
//! scattered around the note in short grains, from a cloud of glissandi
//! to a thick, shimmering chorus.
//!
//! Ported from `plaits/dsp/engine/swarm_engine.{h,cc}`. Copyright 2016
//! Emilie Gillet. MIT licence; see the notice in [`crate::plaits`].

use super::dsp::{
    ParameterInterpolator, constrain, next_blep_sample, note_to_frequency, semitones_to_ratio,
    this_blep_sample,
};
use super::oscillator::MAX_FREQUENCY;
use super::random::Random;
use super::sine_oscillator::{FastSineOscillator, sine};
use super::{BlockParams, ModelDsp, WorkAllocator, WorkBuffer, trigger};

const NUM_VOICES: usize = 8;

/// One voice's grain: when it starts, how it glides from one random pitch
/// offset to the next, and its amplitude window.
struct GrainEnvelope {
    from: f32,
    interval: f32,
    phase: f32,
    fm: f32,
    amplitude: f32,
    previous_size_ratio: f32,
    filter_coefficient: f32,
}

impl GrainEnvelope {
    fn new() -> Self {
        Self {
            from: 0.0,
            interval: 1.0,
            phase: 1.0,
            fm: 0.0,
            amplitude: 0.5,
            previous_size_ratio: 0.0,
            filter_coefficient: 0.0,
        }
    }

    fn step(&mut self, rate: f32, burst_mode: bool, start_burst: bool, random: &mut Random) {
        let mut randomize = false;
        if start_burst {
            self.phase = 0.5;
            self.fm = 16.0;
            randomize = true;
        } else {
            self.phase += rate * self.fm;
            if self.phase >= 1.0 {
                self.phase -= self.phase as i32 as f32;
                randomize = true;
            }
        }
        if randomize {
            self.from += self.interval;
            self.interval = random.get_float() - self.from;
            // A new grain's length.
            if burst_mode {
                self.fm *= 0.8 + 0.2 * random.get_float();
            } else {
                self.fm = 0.5 + 1.5 * random.get_float();
            }
        }
    }

    /// The grain's pitch offset, `-1.0..=1.0`. Short grains glide from one
    /// offset to the next, which sounds like two overlapping grains.
    fn frequency(&self, size_ratio: f32) -> f32 {
        if size_ratio < 1.0 {
            2.0 * (self.from + self.interval * self.phase) - 1.0
        } else {
            self.from
        }
    }

    fn amplitude(&mut self, size_ratio: f32) -> f32 {
        let mut target_amplitude = 1.0;
        if size_ratio >= 1.0 {
            let phase = constrain((self.phase - 0.5) * size_ratio, -1.0, 1.0);
            let e = sine(0.5 * phase + 1.25);
            target_amplitude = 0.5 * (e + 1.0);
        }
        if (size_ratio >= 1.0) ^ (self.previous_size_ratio >= 1.0) {
            self.filter_coefficient = 0.5;
        }
        self.filter_coefficient *= 0.95;
        self.previous_size_ratio = size_ratio;
        self.amplitude += (0.5 - self.filter_coefficient) * (target_amplitude - self.amplitude);
        self.amplitude
    }
}

/// A band-limited sawtooth added into its output.
struct AdditiveSawOscillator {
    phase: f32,
    next_sample: f32,
    frequency: f32,
    gain: f32,
}

impl AdditiveSawOscillator {
    fn new() -> Self {
        Self {
            phase: 0.0,
            next_sample: 0.0,
            frequency: 0.01,
            gain: 0.0,
        }
    }

    fn render_add(&mut self, frequency: f32, level: f32, out: &mut [f32]) {
        let frequency = if frequency >= MAX_FREQUENCY {
            MAX_FREQUENCY
        } else {
            frequency
        };
        let size = out.len();
        let mut fm = ParameterInterpolator::new(self.frequency, frequency, size);
        let mut gain = ParameterInterpolator::new(self.gain, level, size);
        let mut next_sample = self.next_sample;
        let mut phase = self.phase;
        for o in out.iter_mut() {
            let mut this_sample = next_sample;
            next_sample = 0.0;
            let frequency = fm.next();
            phase += frequency;
            if phase >= 1.0 {
                phase -= 1.0;
                let t = phase / frequency;
                this_sample -= this_blep_sample(t);
                next_sample -= next_blep_sample(t);
            }
            next_sample += phase;
            *o += (2.0 * this_sample - 1.0) * gain.next();
        }
        self.phase = phase;
        self.next_sample = next_sample;
        self.frequency = fm.value();
        self.gain = gain.value();
    }
}

struct SwarmVoice {
    /// Where the voice sits in the swarm, `-1.0..=1.0`.
    rank: f32,
    envelope: GrainEnvelope,
    saw: AdditiveSawOscillator,
    sine: FastSineOscillator,
}

impl SwarmVoice {
    fn new(rank: f32) -> Self {
        Self {
            rank,
            envelope: GrainEnvelope::new(),
            saw: AdditiveSawOscillator::new(),
            sine: FastSineOscillator::new(),
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "mirrors Plaits' SwarmVoice::Render"
    )]
    fn render(
        &mut self,
        f0: f32,
        density: f32,
        burst_mode: bool,
        start_burst: bool,
        spread: f32,
        size_ratio: f32,
        random: &mut Random,
        saw: &mut [f32],
        sine: &mut [f32],
    ) {
        self.envelope.step(density, burst_mode, start_burst, random);
        let scale = 1.0 / NUM_VOICES as f32;
        let amplitude = self.envelope.amplitude(size_ratio) * scale;
        let expo_amount = self.envelope.frequency(size_ratio);
        let mut f0 = f0 * semitones_to_ratio(48.0 * expo_amount * spread * self.rank);
        let linear_amount = self.rank * (self.rank + 0.01) * spread * 0.25;
        f0 *= 1.0 + linear_amount;
        self.saw.render_add(f0, amplitude, saw);
        self.sine.render_add(f0, amplitude, sine);
    }
}

pub(super) struct Swarm {
    voices: [SwarmVoice; NUM_VOICES],
    random: Random,
}

impl ModelDsp for Swarm {
    const OUT_GAIN: f32 = -3.0;
    const AUX_GAIN: f32 = 1.0;

    fn new(_work: &mut WorkAllocator) -> Self {
        // `(kNumSwarmVoices - 1) / 2` is integer division in Plaits.
        let n = ((NUM_VOICES - 1) / 2) as f32;
        Self {
            voices: std::array::from_fn(|i| SwarmVoice::new((i as f32 - n) / n)),
            random: Random::new(),
        }
    }

    fn render(
        &mut self,
        params: &BlockParams,
        out: &mut [f32],
        aux: &mut [f32],
        _work: &mut WorkBuffer,
    ) {
        let c = &params.controls;
        let f0 = note_to_frequency(c.note);
        let control_rate = out.len() as f32;
        let density = note_to_frequency(c.timbre * 120.0) * 0.025 * control_rate;
        let spread = c.harmonics * c.harmonics * c.harmonics;
        let mut size_ratio = 0.25 * semitones_to_ratio((1.0 - c.morph) * 84.0);
        // A part's trigger is always patched: each note-on starts a burst.
        let burst_mode = true;
        let start_burst = params.trigger & trigger::RISING_EDGE != 0;

        out.fill(0.0);
        aux.fill(0.0);
        for voice in &mut self.voices {
            voice.render(
                f0,
                density,
                burst_mode,
                start_burst,
                spread,
                size_ratio,
                &mut self.random,
                out,
                aux,
            );
            size_ratio *= 0.97;
        }
    }
}
