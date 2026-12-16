//! LPC-10 speech: a pulse or noise excitation through a 10-pole lattice
//! filter, the way 1980s speaking toys talked. The controller scans a
//! table of five vowels and plays a short consonant on each note, or speaks
//! a word of a part's own [`WordBank`].
//!
//! Ported from `plaits/dsp/speech/lpc_speech_synth.{h,cc}`,
//! `lpc_speech_synth_controller.{h,cc}` and `lpc_speech_synth_phonemes.cc`
//! (the vowel and consonant table is Plaits' own). Plaits' word data is
//! not: it comes from Texas Instruments ROMs, whose rights the MIT notice
//! doesn't cover. Copyright 2016 Emilie Gillet. MIT licence; see the
//! notice in [`crate::plaits`].

use super::lpc_words::WordBank;
use crate::plaits::dsp::{
    ParameterInterpolator, constrain, flush_denormal, integral_fractional, next_blep_sample,
    semitones_to_ratio, this_blep_sample,
};
use crate::plaits::random::Random;
use crate::plaits::resources::LUT_LPC_EXCITATION_PULSE;
use crate::synth::SAMPLE_RATE;

const LPC_ORDER: usize = 10;

/// The pitch LPC frames are normalised to, in Hz.
const DEFAULT_F0: f32 = 100.0;

const NUM_VOWELS: usize = 5;
const NUM_CONSONANTS: usize = 10;
const NUM_PHONEMES: usize = NUM_VOWELS + NUM_CONSONANTS;

/// Frames a second of LPC data.
const FPS: f32 = 40.0;

/// One LPC-10 frame: loudness, pitch period (0 for unvoiced noise) and the
/// lattice filter's reflection coefficients (`k0`, `k1` over 32768, the
/// rest over 128).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Frame {
    pub energy: u8,
    pub period: u8,
    pub k0: i16,
    pub k1: i16,
    pub k: [i8; 8],
}

const fn frame(energy: u8, period: u8, k0: i16, k1: i16, k: [i8; 8]) -> Frame {
    Frame {
        energy,
        period,
        k0,
        k1,
        k,
    }
}

/// Five vowels (a, e, i, o, u), then ten consonants.
#[rustfmt::skip]
const PHONEMES: [Frame; NUM_PHONEMES] = [
    frame(192, 80, -18368, 11584, [52, 29, 23, 14, -17, 79, 37, 4]),
    frame(192, 80, -14528, 1536, [38, 29, 11, 14, -41, 79, 57, 4]),
    frame(192, 80, 14528, 9216, [25, -54, -70, 36, 19, 79, 57, 22]),
    frame(192, 80, -14528, -13440, [38, 57, 57, 14, -53, 7, 37, 77]),
    frame(192, 80, -26368, 4160, [11, 15, -1, 36, -41, 31, 77, 22]),
    frame(15, 0, 5184, 9216, [-29, -12, 0, 0, 0, 0, 0, 0]),
    frame(10, 0, 27968, 17856, [25, 43, -24, -20, -53, 55, -4, -51]),
    frame(128, 160, 14528, -3712, [-43, -26, -24, -20, -53, 55, -4, -51]),
    frame(128, 160, 10048, 11584, [-16, 15, 0, 0, 0, 0, 0, 0]),
    frame(224, 100, 18368, -13440, [-97, -26, -12, -53, -41, 7, 57, 32]),
    frame(192, 80, -10048, 9216, [-70, 15, 34, -20, -17, 31, -24, 22]),
    frame(96, 160, -18368, 17856, [-29, -12, -35, 3, -5, 7, 37, 22]),
    frame(64, 80, -21632, -6272, [-83, 29, 57, 3, -5, 7, 16, 32]),
    frame(192, 80, 0, -1088, [11, -26, -24, -9, -5, 55, 37, 22]),
    frame(64, 80, 21632, -17536, [-97, 85, 57, -20, -17, 31, -4, 59]),
];

/// The LPC-10 synthesizer, run at 8 kHz. Plaits' `LPCSpeechSynth`.
struct LpcSpeechSynth {
    phase: f32,
    frequency: f32,
    noise_energy: f32,
    pulse_energy: f32,
    next_sample: f32,
    excitation_pulse_sample_index: i32,
    k: [f32; LPC_ORDER],
    s: [f32; LPC_ORDER + 1],
    random: Random,
}

impl LpcSpeechSynth {
    fn new() -> Self {
        Self {
            phase: 0.0,
            frequency: 0.0125,
            noise_energy: 0.0,
            pulse_energy: 0.0,
            next_sample: 0.0,
            excitation_pulse_sample_index: 0,
            k: [0.0; LPC_ORDER],
            s: [0.0; LPC_ORDER + 1],
            random: Random::new(),
        }
    }

    /// Renders one 8 kHz sample: (excitation, output).
    fn render(&mut self, prosody_amount: f32, pitch_shift: f32) -> (f32, f32) {
        let pulse_size = LUT_LPC_EXCITATION_PULSE.len() as i32;
        let base_f0 = DEFAULT_F0 / 8000.0;
        let d = self.frequency - base_f0;
        let f = constrain((base_f0 + d * prosody_amount) * pitch_shift, 0.0, 0.5);

        self.phase += f;
        let mut this_sample = self.next_sample;
        let mut next_sample = 0.0;

        if self.phase >= 1.0 {
            self.phase -= 1.0;
            let reset_time = self.phase / f;
            let reset_sample = (32.0 * reset_time) as i32;

            let mut discontinuity = 0.0;
            if self.excitation_pulse_sample_index < pulse_size {
                self.excitation_pulse_sample_index -= reset_sample;
                let s = LUT_LPC_EXCITATION_PULSE[self.excitation_pulse_sample_index as usize];
                discontinuity = f32::from(s) / 128.0 * self.pulse_energy;
            }

            this_sample += -discontinuity * this_blep_sample(reset_time);
            next_sample += -discontinuity * next_blep_sample(reset_time);

            self.excitation_pulse_sample_index = reset_sample;
        }

        let mut e = [0.0; 11];
        e[10] = if self.random.get_sample() > 0 {
            self.noise_energy
        } else {
            -self.noise_energy
        };
        if self.excitation_pulse_sample_index < pulse_size {
            let s = LUT_LPC_EXCITATION_PULSE[self.excitation_pulse_sample_index as usize];
            next_sample += f32::from(s) / 128.0 * self.pulse_energy;
            self.excitation_pulse_sample_index += 32;
        }
        e[10] += this_sample;
        e[10] *= 1.5;

        for i in (0..LPC_ORDER).rev() {
            e[i] = e[i + 1] - self.k[i] * self.s[i];
        }
        e[0] = constrain(e[0], -2.0, 2.0);

        for i in (1..LPC_ORDER).rev() {
            // The lattice's state decays to zero in silence.
            self.s[i] = flush_denormal(self.s[i - 1] + self.k[i - 1] * e[i - 1]);
        }
        self.s[0] = flush_denormal(e[0]);

        self.next_sample = next_sample;
        (e[10], e[0])
    }

    /// Moves to the frame between `f1` and `f2` at `blend`.
    fn play_frame(&mut self, f1: &Frame, f2: &Frame, blend: f32) {
        let frequency_1 = if f1.period == 0 {
            self.frequency
        } else {
            1.0 / f32::from(f1.period)
        };
        let frequency_2 = if f2.period == 0 {
            self.frequency
        } else {
            1.0 / f32::from(f2.period)
        };
        self.frequency = frequency_1 + (frequency_2 - frequency_1) * blend;

        let energy_1 = f32::from(f1.energy) / 256.0;
        let energy_2 = f32::from(f2.energy) / 256.0;
        let noise_energy_1 = if f1.period == 0 { energy_1 } else { 0.0 };
        let noise_energy_2 = if f2.period == 0 { energy_2 } else { 0.0 };
        self.noise_energy = noise_energy_1 + (noise_energy_2 - noise_energy_1) * blend;

        let pulse_energy_1 = if f1.period != 0 { energy_1 } else { 0.0 };
        let pulse_energy_2 = if f2.period != 0 { energy_2 } else { 0.0 };
        self.pulse_energy = pulse_energy_1 + (pulse_energy_2 - pulse_energy_1) * blend;

        let blend_coefficient = |a: f32, b: f32, scale: f32| {
            let a_f = a / scale;
            let b_f = b / scale;
            a_f + (b_f - a_f) * blend
        };
        self.k[0] = blend_coefficient(f32::from(f1.k0), f32::from(f2.k0), 32768.0);
        self.k[1] = blend_coefficient(f32::from(f1.k1), f32::from(f2.k1), 32768.0);
        for i in 0..8 {
            self.k[i + 2] = blend_coefficient(f32::from(f1.k[i]), f32::from(f2.k[i]), 128.0);
        }
    }

    /// Plays frame `frame` of `frames`, blended into the next one by its
    /// fractional part when `interpolate`.
    fn play_frame_at(&mut self, frames: &[Frame], frame: f32, interpolate: bool) {
        let (integral, fractional) = integral_fractional(frame);
        let fractional = if interpolate { fractional } else { 0.0 };
        let i = integral as usize;
        // Plaits reads one entry past the last consonant here, with a blend
        // of zero that ignores it; the port reads the consonant itself.
        let next = (i + 1).min(frames.len() - 1);
        self.play_frame(&frames[i], &frames[next], fractional);
    }
}

/// What the controller renders a block from.
pub(super) struct Settings {
    /// The note's pitch, in cycles per sample.
    pub frequency: f32,
    /// How much of the frames' own pitch contour plays (`0.0..=1.0`).
    pub prosody_amount: f32,
    /// Which vowel, or which word of a bank (`0.0..=1.0`).
    pub address: f32,
    /// Scales the formants, and the playback speed with them.
    pub formant_shift: f32,
    pub gain: f32,
}

/// Feeds frames to the [`LpcSpeechSynth`] and resamples its 8 kHz output.
/// Plaits' `LPCSpeechSynthController` playing its phoneme table.
pub(super) struct LpcSpeechSynthController {
    clock_phase: f32,
    sample: [f32; 2],
    next_sample: [f32; 2],
    gain: f32,
    synth: LpcSpeechSynth,
    playback_frame: i32,
    last_playback_frame: i32,
    remaining_frame_samples: usize,
}

impl LpcSpeechSynthController {
    pub(super) fn new() -> Self {
        Self {
            clock_phase: 0.0,
            sample: [0.0; 2],
            next_sample: [0.0; 2],
            gain: 0.0,
            synth: LpcSpeechSynth::new(),
            playback_frame: -1,
            last_playback_frame: -1,
            remaining_frame_samples: 0,
        }
    }

    /// Renders a vowel at `address` (`0.0..=1.0` across five) into
    /// `output`, and its excitation into `excitation`. `trigger` plays a
    /// consonant for one frame first; `formant_shift` scales the formants
    /// (and the playback speed with them).
    pub(super) fn render(
        &mut self,
        trigger: bool,
        frequency: f32,
        address: f32,
        formant_shift: f32,
        excitation: &mut [f32],
        output: &mut [f32],
    ) {
        // The vowel path's settings in Plaits: no prosody, full level.
        let settings = Settings {
            frequency,
            prosody_amount: 0.0,
            address,
            formant_shift,
            gain: 1.0,
        };
        self.render_script(trigger, None, &settings, excitation, output);
    }

    /// Speaks the word of `bank` that `address` picks, from its start on
    /// `trigger`, then holds its last frame. `prosody_amount` (`0.0..=1.0`)
    /// is how much of the recording's own intonation plays over
    /// `frequency`; `gain` is the level. Plaits' controller playing a word
    /// bank on a triggered note.
    pub(super) fn render_word(
        &mut self,
        trigger: bool,
        bank: &WordBank,
        settings: &Settings,
        excitation: &mut [f32],
        output: &mut [f32],
    ) {
        self.render_script(trigger, Some(bank), settings, excitation, output);
    }

    /// Plaits' `LPCSpeechSynthController::Render`, for the phoneme table
    /// (`bank` `None`) or a word bank, never free-running.
    fn render_script(
        &mut self,
        trigger: bool,
        bank: Option<&WordBank>,
        settings: &Settings,
        excitation: &mut [f32],
        output: &mut [f32],
    ) {
        let &Settings {
            frequency,
            prosody_amount,
            address,
            formant_shift,
            gain,
        } = settings;
        let size = output.len();
        // Plaits' speed control, which nekomata leaves at natural speed.
        let speed = 0.0;
        let rate_ratio = semitones_to_ratio((formant_shift - 0.5) * 36.0);
        let rate = rate_ratio / 6.0;

        // The phonemes are normalised to an average f0 of 100 Hz.
        let pitch_shift = frequency / (rate_ratio * DEFAULT_F0 / SAMPLE_RATE as f32);
        let time_stretch = semitones_to_ratio(
            -speed * 24.0
                + if formant_shift < 0.4 {
                    (formant_shift - 0.4) * -45.0
                } else if formant_shift > 0.6 {
                    (formant_shift - 0.6) * -45.0
                } else {
                    0.0
                },
        );

        let (frames, num_frames) = match bank {
            None => (&PHONEMES[..], NUM_VOWELS),
            Some(bank) => (bank.frames(), bank.frames().len()),
        };
        if trigger {
            match bank {
                None => {
                    // A pseudo-random consonant, played for one frame.
                    let r = ((address + 3.0 * formant_shift + 7.0 * frequency) * 8.0) as i32;
                    self.playback_frame = r % NUM_CONSONANTS as i32 + NUM_VOWELS as i32;
                    self.last_playback_frame = self.playback_frame + 1;
                }
                Some(bank) => {
                    let (start, end) = bank.word_boundaries(address);
                    self.playback_frame = start as i32;
                    self.last_playback_frame = end as i32;
                }
            }
            self.remaining_frame_samples = 0;
        }

        if self.playback_frame == -1 && self.remaining_frame_samples == 0 {
            self.synth
                .play_frame_at(frames, address * (num_frames as f32 - 1.0001), true);
        } else {
            if self.remaining_frame_samples == 0 {
                self.synth
                    .play_frame_at(frames, self.playback_frame as f32, false);
                self.remaining_frame_samples = (SAMPLE_RATE as f32 / FPS * time_stretch) as usize;
                self.playback_frame += 1;
                if self.playback_frame >= self.last_playback_frame {
                    // Back to scanning the vowels, or holding a word's
                    // last frame.
                    self.playback_frame = match bank {
                        None => -1,
                        Some(_) => self.last_playback_frame,
                    };
                }
            }
            self.remaining_frame_samples -= size.min(self.remaining_frame_samples);
        }

        let mut gain_modulation = ParameterInterpolator::new(self.gain, gain, size);
        for (e, o) in excitation.iter_mut().zip(output.iter_mut()) {
            let mut this_sample = self.next_sample;
            self.next_sample = [0.0; 2];

            self.clock_phase += rate;
            if self.clock_phase >= 1.0 {
                self.clock_phase -= 1.0;
                let reset_time = self.clock_phase / rate;
                let (excitation, output) = self.synth.render(prosody_amount, pitch_shift);
                let new_sample = [excitation, output];
                for i in 0..2 {
                    let discontinuity = new_sample[i] - self.sample[i];
                    this_sample[i] += discontinuity * this_blep_sample(reset_time);
                    self.next_sample[i] += discontinuity * next_blep_sample(reset_time);
                }
                self.sample = new_sample;
            }
            self.next_sample[0] += self.sample[0];
            self.next_sample[1] += self.sample[1];
            let gain = gain_modulation.next();
            *e = this_sample[0] * gain;
            *o = this_sample[1] * gain;
        }
        self.gain = gain_modulation.value();
    }
}
