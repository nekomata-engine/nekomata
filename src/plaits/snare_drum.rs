//! Snare drum (`synth.SNARE`): an 808-style snare, a few resonant shell
//! modes under band-passed noise (main), and a 909-style one, two coupled
//! oscillators under filtered noise (aux). Struck on every note-on, it
//! decays on its own.
//!
//! Ported from `plaits/dsp/engine/snare_drum_engine.{h,cc}` and
//! `plaits/dsp/drums/{analog,synthetic}_snare_drum.h`. Copyright 2016
//! Emilie Gillet. MIT licence; see the notice in [`crate::plaits`].

use super::dsp::{
    ParameterInterpolator, SAMPLE_RATE_HZ, constrain, flush_denormal, min, note_to_frequency,
    semitones_to_ratio, soft_clip,
};
use super::filter::{Approximation, OnePole, Svf};
use super::random::Random;
use super::sine_oscillator::SineOscillator;
use super::{BlockParams, ModelDsp, WorkAllocator, WorkBuffer, trigger};

const NUM_MODES: usize = 5;

/// The shell's modes, as ratios of the note.
const MODE_FREQUENCIES: [f32; NUM_MODES] = [1.00, 2.00, 3.18, 4.16, 5.62];

/// The 808 snare: a pulse pings the shell's resonant modes, over noise
/// through a band-pass.
struct AnalogSnareDrum {
    pulse_remaining_samples: i32,
    pulse: f32,
    pulse_height: f32,
    pulse_lp: f32,
    noise_envelope: f32,
    sustain_gain: f32,
    resonator: [Svf; NUM_MODES],
    noise_filter: Svf,
    /// Replace the resonators when free-running.
    oscillator: [SineOscillator; NUM_MODES],
}

impl AnalogSnareDrum {
    fn new() -> Self {
        Self {
            pulse_remaining_samples: 0,
            pulse: 0.0,
            pulse_height: 0.0,
            pulse_lp: 0.0,
            noise_envelope: 0.0,
            sustain_gain: 0.0,
            resonator: [Svf::new(); NUM_MODES],
            noise_filter: Svf::new(),
            oscillator: [SineOscillator::new(); NUM_MODES],
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "mirrors Plaits' AnalogSnareDrum::Render"
    )]
    fn render(
        &mut self,
        sustain: bool,
        trigger: bool,
        accent: f32,
        f0: f32,
        mut tone: f32,
        decay: f32,
        mut snappy: f32,
        random: &mut Random,
        out: &mut [f32],
    ) {
        const TRIGGER_PULSE_DURATION: i32 = (1.0e-3 * SAMPLE_RATE_HZ) as i32;
        const PULSE_DECAY_TIME: f32 = 0.1e-3 * SAMPLE_RATE_HZ;

        let decay_xt = decay * (1.0 + decay * (decay - 1.0));
        let q = 2000.0 * semitones_to_ratio(decay_xt * 84.0);
        let noise_envelope_decay =
            1.0 - 0.0017 * semitones_to_ratio(-decay * (50.0 + snappy * 10.0));
        let exciter_leak = snappy * (2.0 - snappy) * 0.1;

        snappy = constrain(snappy * 1.1 - 0.05, 0.0, 1.0);

        if trigger {
            self.pulse_remaining_samples = TRIGGER_PULSE_DURATION;
            self.pulse_height = 3.0 + 7.0 * accent;
            self.noise_envelope = 2.0;
        }

        let mut f = [0.0; NUM_MODES];
        let mut gain = [0.0; NUM_MODES];

        for i in 0..NUM_MODES {
            f[i] = min(f0 * MODE_FREQUENCIES[i], 0.499);
            self.resonator[i].set_f_q(
                Approximation::Fast,
                f[i],
                1.0 + f[i] * if i == 0 { q } else { q * 0.25 },
            );
        }

        if tone < 0.666667 {
            // 808-style (2 modes)
            tone *= 1.5;
            gain[0] = 1.5 + (1.0 - tone) * (1.0 - tone) * 4.5;
            gain[1] = 2.0 * tone + 0.15;
        } else {
            // What the 808 could have been with more modes.
            tone = (tone - 0.666667) * 3.0;
            gain[0] = 1.5 - tone * 0.5;
            gain[1] = 2.15 - tone * 0.7;
            for g in &mut gain[2..] {
                *g = tone;
                tone *= tone;
            }
        }

        let f_noise = constrain(f0 * 16.0, 0.0, 0.499);
        self.noise_filter
            .set_f_q(Approximation::Fast, f_noise, 1.0 + f_noise * 1.5);

        let mut sustain_gain =
            ParameterInterpolator::new(self.sustain_gain, accent * decay, out.len());
        for o in out.iter_mut() {
            // Q45 / Q46
            let pulse;
            if self.pulse_remaining_samples != 0 {
                self.pulse_remaining_samples -= 1;
                pulse = if self.pulse_remaining_samples != 0 {
                    self.pulse_height
                } else {
                    self.pulse_height - 1.0
                };
                self.pulse = pulse;
            } else {
                self.pulse *= 1.0 - 1.0 / PULSE_DECAY_TIME;
                pulse = self.pulse;
            }

            let sustain_gain_value = sustain_gain.next();

            // R189 / C57 / R190 + C58 / C59 / R197 / R196 / IC14
            self.pulse_lp += 0.75 * (pulse - self.pulse_lp);

            let mut shell = 0.0;
            for i in 0..NUM_MODES {
                let excitation = if i == 0 {
                    (pulse - self.pulse_lp) + 0.006 * pulse
                } else {
                    0.026 * pulse
                };
                shell += gain[i]
                    * if sustain {
                        self.oscillator[i].next(f[i]) * sustain_gain_value * 0.25
                    } else {
                        self.resonator[i].band_pass(excitation) + excitation * exciter_leak
                    };
            }
            shell = soft_clip(shell);

            // C56 / R194 / Q48 / C54 / R188 / D54
            let mut noise = 2.0 * random.get_float() - 1.0;
            if noise < 0.0 {
                noise = 0.0;
            }
            self.noise_envelope *= noise_envelope_decay;
            noise *= (if sustain {
                sustain_gain_value
            } else {
                self.noise_envelope
            }) * snappy
                * 2.0;

            // C66 / R201 / C67 / R202 / R203 / Q49
            noise = self.noise_filter.band_pass(noise);

            // IC13
            *o = noise + shell * (1.0 - snappy);
        }
        self.sustain_gain = sustain_gain.value();
        self.pulse = flush_denormal(self.pulse);
        self.pulse_lp = flush_denormal(self.pulse_lp);
        self.noise_envelope = flush_denormal(self.noise_envelope);
        for r in &mut self.resonator {
            r.flush_denormals();
        }
        self.noise_filter.flush_denormals();
    }
}

/// The 909 snare: two coupled, slightly distorted oscillators and
/// filtered noise, each on its own envelope.
struct SyntheticSnareDrum {
    phase: [f32; 2],
    drum_amplitude: f32,
    snare_amplitude: f32,
    fm: f32,
    sustain_gain: f32,
    hold_counter: i32,
    drum_lp: OnePole,
    snare_hp: OnePole,
    snare_lp: Svf,
}

impl SyntheticSnareDrum {
    fn new() -> Self {
        Self {
            phase: [0.0; 2],
            drum_amplitude: 0.0,
            snare_amplitude: 0.0,
            fm: 0.0,
            sustain_gain: 0.0,
            hold_counter: 0,
            drum_lp: OnePole::new(),
            snare_hp: OnePole::new(),
            snare_lp: Svf::new(),
        }
    }

    fn distorted_sine(phase: f32) -> f32 {
        let triangle = (if phase < 0.5 { phase } else { 1.0 - phase }) * 4.0 - 1.3;
        2.0 * triangle / (1.0 + triangle.abs())
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "mirrors Plaits' SyntheticSnareDrum::Render"
    )]
    fn render(
        &mut self,
        sustain: bool,
        trigger: bool,
        accent: f32,
        f0: f32,
        fm_amount: f32,
        decay: f32,
        snappy: f32,
        random: &mut Random,
        out: &mut [f32],
    ) {
        let decay_xt = decay * (1.0 + decay * (decay - 1.0));
        let fm_amount = fm_amount * fm_amount;
        let drum_decay = 1.0
            - 1.0 / (0.015 * SAMPLE_RATE_HZ)
                * semitones_to_ratio(-decay_xt * 72.0 - fm_amount * 12.0 + snappy * 7.0);
        let snare_decay =
            1.0 - 1.0 / (0.01 * SAMPLE_RATE_HZ) * semitones_to_ratio(-decay * 60.0 - snappy * 7.0);
        let fm_decay = 1.0 - 1.0 / (0.007 * SAMPLE_RATE_HZ);

        let snappy = constrain(snappy * 1.1 - 0.05, 0.0, 1.0);

        let drum_level = (1.0 - snappy).sqrt();
        let snare_level = snappy.sqrt();

        let snare_f_min = min(10.0 * f0, 0.5);
        let snare_f_max = min(35.0 * f0, 0.5);

        self.snare_hp.set_f(Approximation::Fast, snare_f_min);
        self.snare_lp
            .set_f_q(Approximation::Fast, snare_f_max, 0.5 + 2.0 * snappy);
        self.drum_lp.set_f(Approximation::Fast, 3.0 * f0);

        if trigger {
            self.drum_amplitude = 0.3 + 0.7 * accent;
            self.snare_amplitude = self.drum_amplitude;
            self.fm = 1.0;
            self.phase = [0.0; 2];
            self.hold_counter = ((0.04 + decay * 0.03) * SAMPLE_RATE_HZ) as i32;
        }

        let size = out.len();
        let mut sustain_gain = ParameterInterpolator::new(self.sustain_gain, accent * decay, size);
        for (n, o) in out.iter_mut().enumerate() {
            // Samples left in the block after this one: Plaits' `size`.
            let remaining = size - 1 - n;
            if sustain {
                self.snare_amplitude = sustain_gain.next();
                self.drum_amplitude = self.snare_amplitude;
                self.fm = 0.0;
            } else {
                // The drum's envelope has a very long tail; the snare's
                // holds for 40 to 70 ms first.
                self.drum_amplitude *= if self.drum_amplitude > 0.03 || remaining & 1 == 0 {
                    drum_decay
                } else {
                    1.0
                };
                if self.hold_counter != 0 {
                    self.hold_counter -= 1;
                } else {
                    self.snare_amplitude *= snare_decay;
                }
                self.fm *= fm_decay;
            }

            // The 909 resets its oscillators together, which couples them a
            // little.
            let mut reset_noise = 0.0;
            let mut reset_noise_amount = constrain((0.125 - f0) * 8.0, 0.0, 1.0);
            reset_noise_amount *= reset_noise_amount;
            reset_noise_amount *= fm_amount;
            reset_noise += if self.phase[0] > 0.5 { -1.0 } else { 1.0 };
            reset_noise += if self.phase[1] > 0.5 { -1.0 } else { 1.0 };
            reset_noise *= reset_noise_amount * 0.025;

            let f = f0 * (1.0 + fm_amount * (4.0 * self.fm));
            self.phase[0] += f;
            self.phase[1] += f * 1.47;
            if reset_noise_amount > 0.1 {
                if self.phase[0] >= 1.0 + reset_noise {
                    self.phase[0] = 1.0 - self.phase[0];
                }
                if self.phase[1] >= 1.0 + reset_noise {
                    self.phase[1] = 1.0 - self.phase[1];
                }
            } else {
                if self.phase[0] >= 1.0 {
                    self.phase[0] -= 1.0;
                }
                if self.phase[1] >= 1.0 {
                    self.phase[1] -= 1.0;
                }
            }

            let mut drum = -0.1;
            drum += Self::distorted_sine(self.phase[0]) * 0.60;
            drum += Self::distorted_sine(self.phase[1]) * 0.25;
            drum *= self.drum_amplitude * drum_level;
            drum = self.drum_lp.low_pass(drum);

            let noise = random.get_float();
            let mut snare = self.snare_lp.low_pass(noise);
            snare = self.snare_hp.high_pass(snare);
            snare = (snare + 0.1) * (self.snare_amplitude + self.fm) * snare_level;

            *o = snare + drum;
        }
        self.sustain_gain = sustain_gain.value();
        self.drum_amplitude = flush_denormal(self.drum_amplitude);
        self.snare_amplitude = flush_denormal(self.snare_amplitude);
        self.fm = flush_denormal(self.fm);
        self.drum_lp.flush_denormals();
        self.snare_hp.flush_denormals();
        self.snare_lp.flush_denormals();
    }
}

pub(super) struct SnareDrum {
    analog: AnalogSnareDrum,
    synthetic: SyntheticSnareDrum,
    random: Random,
}

impl ModelDsp for SnareDrum {
    const OUT_GAIN: f32 = 0.8;
    const AUX_GAIN: f32 = 0.8;

    fn new(_work: &mut WorkAllocator) -> Self {
        Self {
            analog: AnalogSnareDrum::new(),
            synthetic: SyntheticSnareDrum::new(),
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
        // A part's trigger is always patched: the drum never free-runs.
        let sustain = false;
        let strike = params.trigger & trigger::RISING_EDGE != 0;

        self.analog.render(
            sustain,
            strike,
            c.accent,
            f0,
            c.timbre,
            c.morph,
            c.harmonics,
            &mut self.random,
            out,
        );
        self.synthetic.render(
            sustain,
            strike,
            c.accent,
            f0,
            c.timbre,
            c.morph,
            c.harmonics,
            &mut self.random,
            aux,
        );
    }
}
