//! The DX7's LFO: six waveforms, a delayed fade-in, and pitch and amplitude
//! depths.
//!
//! Ported from `plaits/dsp/fm/lfo.h`, less `Scrub`, which only Plaits'
//! free-running mode calls. Copyright 2021 Emilie Gillet. MIT licence; see
//! the notice in [`crate::plaits`].

use super::super::sine_oscillator::sine;
use super::Random;
use super::units::{Modulations, lfo_delay, lfo_frequency, pitch_mod_sensitivity};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Waveform {
    Triangle,
    RampDown,
    RampUp,
    Square,
    Sine,
    SampleAndHold,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Lfo {
    phase: f32,
    frequency: f32,
    delay_phase: f32,
    delay_increment: [f32; 2],
    value: f32,
    random_value: f32,
    one_hz: f32,
    amp_mod_depth: f32,
    pitch_mod_depth: f32,
    waveform: Waveform,
    reset_phase: bool,
}

impl Lfo {
    pub(super) fn new(sample_rate: f32) -> Self {
        Self {
            phase: 0.0,
            frequency: 0.1,
            delay_phase: 0.0,
            delay_increment: [0.1, 0.1],
            value: 0.0,
            random_value: 0.0,
            one_hz: 1.0 / sample_rate,
            amp_mod_depth: 0.0,
            pitch_mod_depth: 0.0,
            waveform: Waveform::Triangle,
            reset_phase: false,
        }
    }

    /// Takes a voice's LFO settings.
    pub(super) fn set(&mut self, m: &Modulations) {
        self.frequency = lfo_frequency(m.rate) * self.one_hz;
        self.delay_increment = lfo_delay(m.delay);
        self.delay_increment[0] *= self.one_hz;
        self.delay_increment[1] *= self.one_hz;
        self.waveform = match m.waveform {
            0 => Waveform::Triangle,
            1 => Waveform::RampDown,
            2 => Waveform::RampUp,
            3 => Waveform::Square,
            4 => Waveform::Sine,
            _ => Waveform::SampleAndHold,
        };
        self.reset_phase = m.reset_phase != 0;
        self.amp_mod_depth = m.amp_mod_depth as f32 * 0.01;
        self.pitch_mod_depth =
            m.pitch_mod_depth as f32 * 0.01 * pitch_mod_sensitivity(m.pitch_mod_sensitivity);
    }

    /// Restarts the delay (and the phase, if the voice syncs it) on a note.
    pub(super) fn reset(&mut self) {
        if self.reset_phase {
            self.phase = 0.0;
        }
        self.delay_phase = 0.0;
    }

    /// Advances by `scale` samples.
    pub(super) fn step(&mut self, scale: f32, random: &mut Random) {
        self.phase += scale * self.frequency;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            self.random_value = random.get_float();
        }
        self.value = self.value();
        self.delay_phase +=
            scale * self.delay_increment[if self.delay_phase < 0.5 { 0 } else { 1 }];
        if self.delay_phase >= 1.0 {
            self.delay_phase = 1.0;
        }
    }

    fn value(&self) -> f32 {
        let phase = self.phase;
        match self.waveform {
            Waveform::Triangle => {
                2.0 * if phase < 0.5 {
                    0.5 - phase
                } else {
                    phase - 0.5
                }
            }
            Waveform::RampDown => 1.0 - phase,
            Waveform::RampUp => phase,
            Waveform::Square => {
                if phase < 0.5 {
                    0.0
                } else {
                    1.0
                }
            }
            Waveform::Sine => 0.5 + 0.5 * sine(phase + 0.5),
            Waveform::SampleAndHold => self.random_value,
        }
    }

    fn delay_ramp(&self) -> f32 {
        if self.delay_phase < 0.5 {
            0.0
        } else {
            (self.delay_phase - 0.5) * 2.0
        }
    }

    /// Pitch modulation, in octaves.
    pub(super) fn pitch_mod(&self) -> f32 {
        (self.value - 0.5) * self.delay_ramp() * self.pitch_mod_depth
    }

    /// Amplitude modulation, `0..=1`.
    pub(super) fn amp_mod(&self) -> f32 {
        (1.0 - self.value) * self.delay_ramp() * self.amp_mod_depth
    }
}
