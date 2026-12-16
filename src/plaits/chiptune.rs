//! Chiptune (`synth.CHIPTUNE`): a chord of hard-synced square waves over a
//! stepped triangle bass, the sound of a game console's sound chip.
//! Harmonics picks the chord, timbre its inversion, morph the squares'
//! sync, from hollow and thin to a buzzing, vocal edge. The aux output is
//! the bass alone, an octave below the note.
//!
//! Plaits plays an arpeggio instead of the chord when its trigger input is
//! patched, stepping on each trigger. A part restarts its model on every
//! note-on, so that arpeggio could only ever play its first step: the port
//! always plays the chord, as Plaits does with the trigger unpatched. The
//! built-in decay envelope is left out too; a part's modulators shape the
//! level.
//!
//! Ported from `plaits/dsp/engine2/chiptune_engine.{h,cc}` and
//! `plaits/dsp/oscillator/{super_square,nes_triangle}_oscillator.h`.
//! Copyright 2021 Emilie Gillet. MIT licence; see the notice in
//! [`crate::plaits`].

use super::chord_bank::{ChordBank, NUM_VOICES};
use super::dsp::{
    ParameterInterpolator, constrain, next_blep_sample, next_integrated_blep_sample,
    note_to_frequency, this_blep_sample, this_integrated_blep_sample,
};
use super::oscillator::MAX_FREQUENCY;
use super::{BlockParams, ModelDsp, WorkAllocator, WorkBuffer};

/// A square hard-synced to a master oscillator: below the middle of
/// `shape` the square runs slower than the master, above it faster.
/// Plaits' `SuperSquareOscillator`.
struct SuperSquareOscillator {
    master_phase: f32,
    slave_phase: f32,
    next_sample: f32,
    high: bool,
    master_frequency: f32,
    slave_frequency: f32,
}

impl SuperSquareOscillator {
    fn new() -> Self {
        Self {
            master_phase: 0.0,
            slave_phase: 0.0,
            next_sample: 0.0,
            high: false,
            master_frequency: 0.0,
            slave_frequency: 0.01,
        }
    }

    fn render(&mut self, frequency: f32, shape: f32, out: &mut [f32]) {
        let master_frequency = frequency;
        let frequency = frequency
            * if shape < 0.5 {
                0.51 + 0.98 * shape
            } else {
                1.0 + 16.0 * (shape - 0.5) * (shape - 0.5)
            };
        let master_frequency = if master_frequency >= MAX_FREQUENCY {
            MAX_FREQUENCY
        } else {
            master_frequency
        };
        let frequency = if frequency >= MAX_FREQUENCY {
            MAX_FREQUENCY
        } else {
            frequency
        };

        let size = out.len();
        let mut master_fm =
            ParameterInterpolator::new(self.master_frequency, master_frequency, size);
        let mut fm = ParameterInterpolator::new(self.slave_frequency, frequency, size);

        let mut next_sample = self.next_sample;

        for o in out.iter_mut() {
            let mut reset = false;
            let mut transition_during_reset = false;
            let mut reset_time = 0.0;

            let mut this_sample = next_sample;
            next_sample = 0.0;

            let master_frequency = master_fm.next();
            let slave_frequency = fm.next();

            self.master_phase += master_frequency;
            if self.master_phase >= 1.0 {
                self.master_phase -= 1.0;
                reset_time = self.master_phase / master_frequency;

                let mut slave_phase_at_reset =
                    self.slave_phase + (1.0 - reset_time) * slave_frequency;
                reset = true;
                if slave_phase_at_reset >= 1.0 {
                    slave_phase_at_reset -= 1.0;
                    transition_during_reset = true;
                }
                if !self.high && slave_phase_at_reset >= 0.5 {
                    transition_during_reset = true;
                }
                let value = if slave_phase_at_reset < 0.5 { 0.0 } else { 1.0 };
                this_sample -= value * this_blep_sample(reset_time);
                next_sample -= value * next_blep_sample(reset_time);
            }

            self.slave_phase += slave_frequency;
            // Plaits' `while (transition_during_reset || !reset)`: the
            // condition never changes inside, so it runs until a `break`.
            if transition_during_reset || !reset {
                loop {
                    if !self.high {
                        if self.slave_phase < 0.5 {
                            break;
                        }
                        let t = (self.slave_phase - 0.5) / slave_frequency;
                        this_sample += this_blep_sample(t);
                        next_sample += next_blep_sample(t);
                        self.high = true;
                    }

                    if self.high {
                        if self.slave_phase < 1.0 {
                            break;
                        }
                        self.slave_phase -= 1.0;
                        let t = self.slave_phase / slave_frequency;
                        this_sample -= this_blep_sample(t);
                        next_sample -= next_blep_sample(t);
                        self.high = false;
                    }
                }
            }

            if reset {
                self.slave_phase = reset_time * slave_frequency;
                self.high = false;
            }

            next_sample += if self.slave_phase < 0.5 { 0.0 } else { 1.0 };
            *o = 2.0 * this_sample - 1.0;
        }

        self.next_sample = next_sample;
        self.master_frequency = master_fm.value();
        self.slave_frequency = fm.value();
    }
}

/// Steps in the NES triangle: 5 bits.
const NES_NUM_STEPS: i32 = 32;

/// The NES's 32-step triangle, fading into a smooth band-limited triangle
/// at high pitches where the steps would alias. Plaits'
/// `NESTriangleOscillator<5>`.
struct NesTriangleOscillator {
    phase: f32,
    next_sample: f32,
    step: i32,
    ascending: bool,
    frequency: f32,
}

impl NesTriangleOscillator {
    fn new() -> Self {
        Self {
            phase: 0.0,
            next_sample: 0.0,
            step: 0,
            ascending: true,
            frequency: 0.001,
        }
    }

    fn render(&mut self, frequency: f32, out: &mut [f32]) {
        const HALF: i32 = NES_NUM_STEPS / 2;
        const TOP: i32 = NES_NUM_STEPS - 1;
        const NUM_STEPS_F: f32 = NES_NUM_STEPS as f32;
        const SCALE: f32 = 4.0 / (TOP - 1) as f32;

        let frequency = if 0.25 < frequency { 0.25 } else { frequency };

        let size = out.len();
        let mut fm = ParameterInterpolator::new(self.frequency, frequency, size);

        let mut next_sample = self.next_sample;
        for o in out.iter_mut() {
            let frequency = fm.next();
            self.phase += frequency;

            // Where the stepped triangle fades into the smooth one.
            let fade_to_tri = constrain(
                (frequency - 0.5 / NUM_STEPS_F) * 2.0 * NUM_STEPS_F,
                0.0,
                1.0,
            );

            let nes_gain = 1.0 - fade_to_tri;
            let tri_gain = fade_to_tri * 2.0 / SCALE;

            let mut this_sample = next_sample;
            next_sample = 0.0;

            // The corner at the top of the smooth triangle.
            if self.ascending && self.phase >= 0.5 {
                let discontinuity = 4.0 * frequency * tri_gain;
                if discontinuity != 0.0 {
                    let t = (self.phase - 0.5) / frequency;
                    this_sample -= this_integrated_blep_sample(t) * discontinuity;
                    next_sample -= next_integrated_blep_sample(t) * discontinuity;
                }
                self.ascending = false;
            }

            let mut next_step = (self.phase * NUM_STEPS_F) as i32;
            if next_step != self.step {
                let mut wrap = false;
                if next_step >= NES_NUM_STEPS {
                    self.phase -= 1.0;
                    next_step -= NES_NUM_STEPS;
                    wrap = true;
                }

                let mut discontinuity = if next_step < HALF { 1.0 } else { -1.0 };
                if next_step == 0 || next_step == HALF {
                    discontinuity = 0.0;
                }

                // Each step of the stepped triangle.
                discontinuity *= nes_gain;
                if discontinuity != 0.0 {
                    let frac = self.phase * NUM_STEPS_F - next_step as f32;
                    let t = frac / (frequency * NUM_STEPS_F);
                    this_sample += this_blep_sample(t) * discontinuity;
                    next_sample += next_blep_sample(t) * discontinuity;
                }

                // The corner at the bottom of the smooth triangle.
                if wrap {
                    let discontinuity = 4.0 * frequency * tri_gain;
                    if discontinuity != 0.0 {
                        let t = self.phase / frequency;
                        this_sample += this_integrated_blep_sample(t) * discontinuity;
                        next_sample += next_integrated_blep_sample(t) * discontinuity;
                    }
                    self.ascending = true;
                }
            }
            self.step = next_step;

            // The stepped triangle.
            next_sample += nes_gain
                * (if self.step < HALF {
                    self.step
                } else {
                    TOP - self.step
                }) as f32;

            // The smooth triangle.
            next_sample += tri_gain
                * if self.phase < 0.5 {
                    2.0 * self.phase
                } else {
                    2.0 - 2.0 * self.phase
                };

            *o = this_sample * SCALE - 1.0;
        }
        self.next_sample = next_sample;
        self.frequency = fm.value();
    }
}

pub(super) struct Chiptune {
    voices: [SuperSquareOscillator; NUM_VOICES],
    bass: NesTriangleOscillator,
    chords: ChordBank,
}

impl ModelDsp for Chiptune {
    const OUT_GAIN: f32 = 0.5;
    const AUX_GAIN: f32 = 0.5;

    fn new(_work: &mut WorkAllocator) -> Self {
        Self {
            // Plaits initialises only the first four voices (it counts
            // chord notes, not voices); the fifth starts from the zeroed
            // memory the firmware's engine lives in.
            voices: std::array::from_fn(|i| {
                let mut voice = SuperSquareOscillator::new();
                if i == NUM_VOICES - 1 {
                    voice.slave_frequency = 0.0;
                }
                voice
            }),
            bass: NesTriangleOscillator::new(),
            chords: ChordBank::new(),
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
        let shape = c.morph * 0.995;

        let mut ratios = [0.0; NUM_VOICES];
        let mut amplitudes = [0.0; NUM_VOICES];
        self.chords.set_chord(c.harmonics);
        self.chords
            .compute_chord_inversion(c.timbre, &mut ratios, &mut amplitudes);
        for amplitude in amplitudes.iter_mut().skip(1).step_by(2) {
            *amplitude = -*amplitude;
        }

        // The chord, voice by voice, through aux as scratch.
        out.fill(0.0);
        for ((voice, ratio), amplitude) in self.voices.iter_mut().zip(ratios).zip(amplitudes) {
            voice.render(f0 * ratio, shape, aux);
            for (o, a) in out.iter_mut().zip(aux.iter()) {
                *o += *a * amplitude;
            }
        }

        // The bass, an octave down.
        self.bass.render(f0 * 0.5, aux);
    }
}
