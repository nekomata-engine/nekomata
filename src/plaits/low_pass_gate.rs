//! Plaits' **low-pass gate**: a vactrol-like envelope, struck by each
//! note-on, that closes a low-pass filter and the level together.
//!
//! The envelope steps once per block, as Plaits' does; the gain ramps
//! across the block and a two-pole low-pass filter runs per sample.
//!
//! Ported from `plaits/dsp/envelope.h` (`LPGEnvelope`),
//! `plaits/dsp/fx/low_pass_gate.h` and the gate's settings in
//! `plaits/dsp/voice.cc`. Copyright 2016 Emilie Gillet. MIT licence; see
//! the notice in [`crate::plaits`].

use super::BLOCK_SIZE;
use super::dsp::{flush_denormal, note_to_frequency, semitones_to_ratio};
use super::filter::{Approximation, Svf};
use crate::synth::SAMPLE_RATE;

/// A gate's decay and colour, `0.0..=1.0` each.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GateSettings {
    /// How long the gate takes to close: a few ms at `0`, seconds at `1`.
    pub decay: f32,
    /// How much of the top it lets through as it closes, and how much
    /// longer its tail rings: dark at `0`, bright at `1`.
    pub colour: f32,
}

/// The gate's state: its envelope (Plaits' `LPGEnvelope`) and its filter
/// (`LowPassGate`).
#[derive(Debug, Clone, Copy)]
pub(super) struct LowPassGate {
    /// The vactrol's opening, `0..1`.
    vactrol_state: f32,
    /// Still opening after a strike.
    ramp_up: bool,
    /// The gain the last block reached, where this one's ramp starts.
    previous_gain: f32,
    /// This block's gain ramp, per sample.
    gain_increment: f32,
    hf_bleed: f32,
    filter: Svf,
}

impl LowPassGate {
    /// A gate struck by a note-on: closed, about to open.
    pub(super) const fn struck() -> Self {
        Self {
            vactrol_state: 0.0,
            ramp_up: true,
            previous_gain: 0.0,
            gain_increment: 0.0,
            hf_bleed: 0.0,
            filter: Svf::new(),
        }
    }

    /// Steps the envelope one block at `note` (a fractional MIDI note:
    /// higher notes open faster) and sets the block's gain ramp and
    /// filter.
    pub(super) fn start_block(&mut self, settings: GateSettings, note: f32) {
        const BLOCK: f32 = BLOCK_SIZE as f32;
        const RATE: f32 = SAMPLE_RATE as f32;
        let hf = settings.colour;
        let short_decay = (200.0 * BLOCK) / RATE * semitones_to_ratio(-96.0 * settings.decay);
        let decay_tail = (20.0 * BLOCK) / RATE
            * semitones_to_ratio(-72.0 * settings.decay + 12.0 * hf)
            - short_decay;
        let attack = note_to_frequency(note) * BLOCK * 2.0;

        // LPGEnvelope::ProcessPing.
        if self.ramp_up {
            self.vactrol_state += attack;
            if self.vactrol_state >= 1.0 {
                self.vactrol_state = 1.0;
                self.ramp_up = false;
            }
        }
        let input = if self.ramp_up {
            self.vactrol_state
        } else {
            0.0
        };
        // LPGEnvelope::ProcessLP.
        let error = input - self.vactrol_state;
        let state_2 = self.vactrol_state * self.vactrol_state;
        let state_4 = state_2 * state_2;
        let tail = 1.0 - self.vactrol_state;
        let tail_2 = tail * tail;
        let coefficient = if error > 0.0 {
            0.6
        } else {
            short_decay + (1.0 - state_4) * decay_tail
        };
        self.vactrol_state = flush_denormal(self.vactrol_state + coefficient * error);
        let gain = self.vactrol_state;
        let frequency = 0.003 + 0.3 * state_4 + hf * 0.04;
        self.hf_bleed = (tail_2 + (1.0 - tail_2) * hf) * hf * hf;

        // LowPassGate::Process, per block: the gain ramps across it as
        // stmlib's ParameterInterpolator does, ending on `gain`.
        self.gain_increment = (gain - self.previous_gain) / BLOCK;
        self.filter.set_f_q(Approximation::Dirty, frequency, 0.4);
    }

    /// Gates one sample.
    #[inline]
    pub(super) fn process(&mut self, input: f32) -> f32 {
        self.previous_gain += self.gain_increment;
        let s = input * self.previous_gain;
        let lp = self.filter.process(s).lp;
        lp + (s - lp) * self.hf_bleed
    }
}
