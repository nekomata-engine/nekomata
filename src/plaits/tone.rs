//! What a **part** does to its model's sound before the mix: the M8-style
//! tone controls ADR 0021 keeps. A [`PartTone`] crossfades the model's main
//! output into its **aux output**, takes out the sound's constant offset,
//! runs the optional **low-pass gate**, then a multi-mode filter, then
//! scales by the part's amp level.
//!
//! A part's settings arrive in a [`ToneSettings`], carried by the note-on;
//! a [`PartTone`] is the per-part state the mixer keeps, small and
//! allocation-free. With the gate and filter off a model part costs a
//! crossfade, a one-pole filter and a multiply. A stereo **sample** runs through
//! [`PartTone::render_frames`], the filter on each side.
//!
//! The filter is stmlib's state-variable filter, as Plaits' own models use
//! it; the cutoff and resonance scales are nekomata's.

use super::BLOCK_SIZE;
use super::dsp::semitones_to_ratio;
use super::filter::{Approximation, OnePole, Svf};
use super::low_pass_gate::{GateSettings, LowPassGate};
use crate::fraction::Fraction;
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
    /// The part's **degrade**: how far it lowers the sample rate of what
    /// it plays, a model or a sample, before the rest of the tone. `0`
    /// (the default) is off. The part applies it
    /// ([`Hold`](crate::degrade::Hold)), not [`PartTone`].
    pub(crate) degrade: Fraction,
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
        degrade: Fraction::ZERO,
        low_pass_gate: None,
    };
}

impl Default for ToneSettings {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// How far a part's modulators move its filter at a block's start, each
/// added to the setting and clamped to `0.0..=1.0`.
#[derive(Debug, Clone, Copy, Default)]
pub struct ToneOffsets {
    pub cutoff: f32,
    pub resonance: f32,
}

/// Where the high-pass that takes the constant offset out of a model's
/// sound cuts, in Hz: low enough that the lowest basses and kicks keep
/// their weight, high enough that an offset is gone within a tenth of a
/// second of a note's start or a control's move.
const DC_FILTER_HZ: f32 = 5.0;

/// One part's tone state on the audio thread.
#[derive(Debug, Clone, Copy)]
pub struct PartTone {
    settings: ToneSettings,
    /// Takes the constant offset out of a model's sound
    /// ([`DC_FILTER_HZ`]). `None` in a sample part, which plays its
    /// file as it is.
    dc_filter: Option<OnePole>,
    filter: Svf,
    /// The filter on a stereo sample's right side; `filter` takes the
    /// left.
    filter_right: Svf,
    /// The cutoff and resonance the filter is set to, so a block whose
    /// modulated values haven't moved skips resetting it.
    filter_set: (f32, f32),
    /// The low-pass gate's state; untouched while the gate is off.
    gate: LowPassGate,
    /// Samples into the current block; the gate and the filter's settings
    /// step at `0`.
    pos: usize,
}

impl PartTone {
    /// A part playing nothing.
    pub const fn silent() -> Self {
        Self {
            settings: ToneSettings::DEFAULT,
            dc_filter: None,
            filter: Svf::new(),
            filter_right: Svf::new(),
            filter_set: (f32::NAN, f32::NAN),
            gate: LowPassGate::struck(),
            pos: 0,
        }
    }

    /// A sample part's tone at a note-on: the filter at rest, the low-pass
    /// gate struck.
    pub fn start_sample(settings: ToneSettings) -> Self {
        Self {
            settings,
            ..Self::silent()
        }
    }

    /// A model part's tone at a note-on: [`start_sample`](Self::start_sample)'s, which
    /// also takes the constant offset out of the model's sound.
    pub fn start_model(settings: ToneSettings) -> Self {
        let mut filter = OnePole::new();
        filter.set_f(Approximation::Dirty, DC_FILTER_HZ / SAMPLE_RATE as f32);
        Self {
            dc_filter: Some(filter),
            ..Self::start_sample(settings)
        }
    }

    /// Sets the filter to `cutoff` and `resonance` unless it is there
    /// already.
    fn set_filter(&mut self, cutoff: f32, resonance: f32) {
        if self.filter_set == (cutoff, resonance) {
            return;
        }
        self.filter_set = (cutoff, resonance);
        let hz = CUTOFF_MIN_HZ * semitones_to_ratio(120.0 * cutoff);
        let q = Q_MIN * semitones_to_ratio(64.0 * resonance);
        self.filter
            .set_f_q(Approximation::Fast, hz / SAMPLE_RATE as f32, q);
        self.filter_right
            .set_f_q(Approximation::Fast, hz / SAMPLE_RATE as f32, q);
    }

    /// The part's next samples, into `dst`, from its model's main and aux
    /// outputs `out` and `aux`, all as long as `dst` and none past the end
    /// of the block under way. `aux_offsets` moves the aux crossfade on
    /// each sample. At the start of a block the filter reads its cutoff and
    /// resonance offsets from `filter_offsets`, and the low-pass gate, if
    /// on, the note (a fractional MIDI note) from `note`.
    #[inline]
    pub fn render(
        &mut self,
        out: &[f32],
        aux: &[f32],
        aux_offsets: &[f32],
        filter_offsets: impl FnOnce() -> ToneOffsets,
        note: impl FnOnce() -> f32,
        dst: &mut [f32],
    ) {
        let n = dst.len();
        debug_assert!(self.pos + n <= BLOCK_SIZE, "a run stays in its block");
        let (out, aux, aux_offsets) = (&out[..n], &aux[..n], &aux_offsets[..n]);
        let t = self.settings;
        let block_start = self.pos == 0;
        self.pos = (self.pos + n) % BLOCK_SIZE;
        for (((d, &o), &a), &offset) in dst.iter_mut().zip(out).zip(aux).zip(aux_offsets) {
            let fade = moved(t.aux, offset);
            *d = o + (a - o) * fade;
        }
        // Ahead of the gate and the part's level, which would turn an
        // offset into a thump as they close.
        if let Some(filter) = &mut self.dc_filter {
            for d in dst.iter_mut() {
                *d = filter.high_pass(*d);
            }
        }
        if let Some(gate) = t.low_pass_gate {
            if block_start {
                self.gate.start_block(gate, note());
            }
            for d in dst.iter_mut() {
                *d = self.gate.process(*d);
            }
        }
        if let Some(mode) = t.filter {
            if block_start {
                let offsets = filter_offsets();
                self.set_filter(
                    moved(t.cutoff, offsets.cutoff),
                    moved(t.resonance, offsets.resonance),
                );
            }
            let filter = &mut self.filter;
            match mode {
                FilterType::LowPass => dst.iter_mut().for_each(|d| *d = filter.process(*d).lp),
                FilterType::HighPass => dst.iter_mut().for_each(|d| *d = filter.process(*d).hp),
                FilterType::BandPass => dst.iter_mut().for_each(|d| *d = filter.process(*d).bp),
                FilterType::Notch => dst.iter_mut().for_each(|d| {
                    let bp = filter.process(*d).bp;
                    *d -= filter.r() * bp;
                }),
            }
        }
        for d in dst.iter_mut() {
            *d *= t.amp;
        }
    }

    /// Samples into the block under way still to come: the most a run
    /// through [`render`](Self::render) or
    /// [`render_frames`](Self::render_frames) may take.
    #[inline]
    pub fn block_left(&self) -> usize {
        BLOCK_SIZE - self.pos
    }

    /// A stereo sample's next frames, `left` and `right`, into `dst_left`
    /// and `dst_right`, all as long as `dst_left` and none past the end of
    /// the block under way, through the filter (one per side, set alike)
    /// and the amp. At the start of a block the filter reads its offsets
    /// from `filter_offsets`. A sample has no aux output, and no low-pass
    /// gate.
    #[inline]
    pub fn render_frames(
        &mut self,
        left: &[f32],
        right: &[f32],
        filter_offsets: impl FnOnce() -> ToneOffsets,
        dst_left: &mut [f32],
        dst_right: &mut [f32],
    ) {
        let n = dst_left.len();
        debug_assert!(self.pos + n <= BLOCK_SIZE, "a run stays in its block");
        let t = self.settings;
        let block_start = self.pos == 0;
        self.pos = (self.pos + n) % BLOCK_SIZE;
        let frames = left[..n].iter().zip(&right[..n]);
        let dst = dst_left[..n].iter_mut().zip(&mut dst_right[..n]);
        let Some(mode) = t.filter else {
            for ((dl, dr), (&l, &r)) in dst.zip(frames) {
                *dl = l * t.amp;
                *dr = r * t.amp;
            }
            return;
        };
        if block_start {
            let offsets = filter_offsets();
            self.set_filter(
                moved(t.cutoff, offsets.cutoff),
                moved(t.resonance, offsets.resonance),
            );
        }
        for ((dl, dr), (&l, &r)) in dst.zip(frames) {
            *dl = filtered(&mut self.filter, mode, l) * t.amp;
            *dr = filtered(&mut self.filter_right, mode, r) * t.amp;
        }
    }
}

/// `s` through `filter` in `mode`.
#[inline]
fn filtered(filter: &mut Svf, mode: FilterType, s: f32) -> f32 {
    let f = filter.process(s);
    match mode {
        FilterType::LowPass => f.lp,
        FilterType::HighPass => f.hp,
        FilterType::BandPass => f.bp,
        FilterType::Notch => s - filter.r() * f.bp,
    }
}

/// A `0.0..=1.0` control moved by a modulator offset.
#[inline]
fn moved(base: f32, offset: f32) -> f32 {
    (base + offset).clamp(0.0, 1.0)
}
