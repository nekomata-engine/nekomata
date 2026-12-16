//! What a **part** does to its model's sound before the mix: the M8-style
//! tone controls ADR 0021 keeps. A [`PartTone`] crossfades the model's main
//! output into its **aux output**, runs the optional **low-pass gate**, then
//! a multi-mode filter, then scales by the part's amp level.
//!
//! A part's settings arrive in a [`ToneSettings`], carried by the note-on;
//! a [`PartTone`] is the per-part state the mixer keeps, small and
//! allocation-free. With the gate and filter off a part costs a crossfade
//! and a multiply.
//!
//! The filter is stmlib's state-variable filter, as Plaits' own models use
//! it; the cutoff and resonance scales are nekomata's.

use super::BLOCK_SIZE;
use super::dsp::semitones_to_ratio;
use super::filter::{Approximation, Svf};
use super::low_pass_gate::{GateSettings, LowPassGate};
use crate::synth::SAMPLE_RATE;

/// The lowest cutoff, in Hz (a cutoff of `0`); each step of `1/10` doubles
/// it, up to 16 kHz at `1`.
const CUTOFF_MIN_HZ: f32 = 16.0;

/// The resonance at `0`: a flat, non-ringing filter. `1` is about 40
/// times sharper.
const Q_MIN: f32 = 0.5;

/// A part's filter mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterType {
    /// Keeps what is below the cutoff: darker as it falls.
    LowPass = 0,
    /// Keeps what is above the cutoff: thinner as it rises.
    HighPass = 1,
    /// Keeps a band around the cutoff, narrower with resonance.
    BandPass = 2,
    /// Drops a band around the cutoff, narrower with resonance.
    Notch = 3,
}

impl FilterType {
    /// `synth.<NAME>` constants exposed to Lua.
    pub const LUA_CONSTS: &[(&str, i32)] = &[
        ("LOWPASS", 0),
        ("HIGHPASS", 1),
        ("BANDPASS", 2),
        ("NOTCH", 3),
    ];

    /// The filter type a Lua constant names, if any.
    pub fn from_i32(v: i32) -> Option<Self> {
        match v {
            0 => Some(FilterType::LowPass),
            1 => Some(FilterType::HighPass),
            2 => Some(FilterType::BandPass),
            3 => Some(FilterType::Notch),
            _ => None,
        }
    }
}

/// A part's tone controls as a note-on sets them. Every control is
/// `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToneSettings {
    /// The filter's mode; `None` (the default) skips the filter.
    pub filter: Option<FilterType>,
    /// The filter's cutoff: 16 Hz at `0` to 16 kHz at `1` (the default),
    /// an octave per tenth.
    pub cutoff: f32,
    /// How sharply the filter rings at its cutoff: flat at `0` (the
    /// default).
    pub resonance: f32,
    /// The part's level, `1` (the default) at full; balances the parts of
    /// an instrument.
    pub amp: f32,
    /// The crossfade from the model's main output (`0`, the default) to
    /// its **aux output** (`1`).
    pub aux: f32,
    /// The part's **low-pass gate**, struck by every note-on; `None` (the
    /// default) leaves the part's level to its envelope.
    pub low_pass_gate: Option<GateSettings>,
}

impl ToneSettings {
    /// An open, ungated part at full level, playing its main output.
    const DEFAULT: Self = Self {
        filter: None,
        cutoff: 1.0,
        resonance: 0.0,
        amp: 1.0,
        aux: 0.0,
        low_pass_gate: None,
    };
}

impl Default for ToneSettings {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// One part's tone state on the audio thread.
#[derive(Debug, Clone, Copy)]
pub struct PartTone {
    settings: ToneSettings,
    filter: Svf,
    /// The low-pass gate's state; untouched while the gate is off.
    gate: LowPassGate,
    /// Samples into the current block; the gate steps at `0`.
    pos: usize,
}

impl PartTone {
    /// A part playing nothing.
    pub const fn silent() -> Self {
        Self {
            settings: ToneSettings::DEFAULT,
            filter: Svf::new(),
            gate: LowPassGate::struck(),
            pos: 0,
        }
    }

    /// A part's tone at a note-on: the filter set, the low-pass gate
    /// struck.
    pub fn start(settings: ToneSettings) -> Self {
        let mut filter = Svf::new();
        let hz = CUTOFF_MIN_HZ * semitones_to_ratio(120.0 * settings.cutoff);
        let q = Q_MIN * semitones_to_ratio(64.0 * settings.resonance);
        filter.set_f_q(Approximation::Fast, hz / SAMPLE_RATE as f32, q);
        Self {
            settings,
            filter,
            gate: LowPassGate::struck(),
            pos: 0,
        }
    }

    /// The part's next sample from its model's main and aux outputs. At
    /// the start of each block the low-pass gate, if on, reads the note
    /// (a fractional MIDI note) from `note`.
    #[inline]
    pub fn next_sample(&mut self, out: f32, aux: f32, note: impl FnOnce() -> f32) -> f32 {
        let s = out + (aux - out) * self.settings.aux;
        let s = match self.settings.low_pass_gate {
            None => s,
            Some(gate) => {
                if self.pos == 0 {
                    self.gate.start_block(gate, note());
                }
                self.pos = (self.pos + 1) % BLOCK_SIZE;
                self.gate.process(s)
            }
        };
        let s = match self.settings.filter {
            None => s,
            Some(mode) => {
                let f = self.filter.process(s);
                match mode {
                    FilterType::LowPass => f.lp,
                    FilterType::HighPass => f.hp,
                    FilterType::BandPass => f.bp,
                    FilterType::Notch => s - self.filter.r() * f.bp,
                }
            }
        };
        s * self.settings.amp
    }
}
