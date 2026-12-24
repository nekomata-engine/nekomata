//! A Rust port of Mutable Instruments Plaits' **models** (ADR 0021), the
//! sound sources of an instrument's **parts**.
//!
//! The port follows the C++ line by line, in `f32`, at 48 kHz, with Plaits'
//! tables as generated, so its output matches reference recordings of
//! Plaits itself (`reference_tests`, fixtures in `tests/fixtures/plaits/`).
//! Pitch uses nekomata's true 48 kHz rather than Plaits' hardware-corrected
//! one (see [`dsp`]).
//!
//! Plaits renders in blocks of [`BLOCK_SIZE`] samples and reads its
//! controls once per block; the mixer pulls one sample at a time. A
//! [`PartRenderer`] sits between them: it renders a block ahead and hands
//! the samples out one by one. Each renderer owns a fixed [`WorkBuffer`],
//! Plaits' shared buffer, which a model carves its delay lines and scratch
//! space out of when it starts; nothing allocates while a model plays.
//!
//! Adding a model: port it in its own file as a type implementing
//! [`ModelDsp`], add one line to the `models!` table below, and add a
//! reference recording to `reference_tests` (and to `just
//! plaits-fixtures`). The benchmark (`just bench-plaits`) and the Lua
//! constant (`synth.<NAME>`) follow from the table. A model of nekomata's
//! own (ADR 0037), such as [`ride`], has no recording to match: its own
//! file tests what it promises instead.
//!
//! Ported from Plaits (`plaits/dsp/`) and stmlib (`stmlib/dsp/`), which
//! carry this notice:
//!
//! > Copyright 2016 Emilie Gillet.
//! >
//! > Author: Emilie Gillet (emilie.o.gillet@gmail.com)
//! >
//! > Permission is hereby granted, free of charge, to any person obtaining a
//! > copy of this software and associated documentation files (the
//! > "Software"), to deal in the Software without restriction, including
//! > without limitation the rights to use, copy, modify, merge, publish,
//! > distribute, sublicense, and/or sell copies of the Software, and to
//! > permit persons to whom the Software is furnished to do so, subject to
//! > the following conditions:
//! >
//! > The above copyright notice and this permission notice shall be included
//! > in all copies or substantial portions of the Software.
//! >
//! > THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS
//! > OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
//! > MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.
//! > IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
//! > CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT,
//! > TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE
//! > SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

mod additive;
mod bass_drum;
mod chiptune;
mod chord_bank;
mod chords;
mod cosine_oscillator;
mod delay;
mod delay_line;
mod diffuser;
mod dsp;
mod filter;
mod filtered_noise;
mod fm2;
mod formant;
mod fx_engine;
mod hi_hat;
mod low_pass_gate;
mod modal;
mod oscillator;
mod particle;
mod phase_distortion;
mod random;
pub(crate) mod registry;
mod resources;
mod reverb;
mod ride;
mod sine_oscillator;
mod six_op;
mod snare_drum;
mod speech;
mod string;
mod string_machine;
mod string_synth_oscillator;
mod swarm;
mod tables;
mod tone;
mod virtual_analog;
mod virtual_analog_vcf;
mod wave_terrain;
mod waveshaping;
mod wavetable;
mod wavetable_oscillator;

#[cfg(any(test, feature = "synth-bench"))]
pub(crate) mod bench;
#[cfg(test)]
mod reference_tests;

#[cfg(desktop)]
pub(crate) use chord_bank::{CHORD_NAMES, chord_at, chord_centre};
pub use delay::Delay;
pub(crate) use delay::{
    DelaySettings, MAX_TIME_MS as DELAY_MAX_TIME_MS, MIN_TIME_MS as DELAY_MIN_TIME_MS,
};
pub(crate) use dsp::{hz_to_note, semitones_to_ratio, unit};
use filter::Limiter;
pub use low_pass_gate::GateSettings;
pub use reverb::Reverb;
pub(crate) use reverb::ReverbSettings;
pub(crate) use six_op::dx7;
#[cfg(any(desktop, test))]
pub(crate) use speech::lpc_encoder;
pub(crate) use speech::lpc_words;
pub use tone::{FilterType, PartTone, ToneOffsets, ToneSettings};

/// Samples a model renders per block: Plaits' firmware block size. Block
/// size changes a model's output (controls are ramped across a block), so
/// the port renders in Plaits' own.
pub const BLOCK_SIZE: usize = 12;

/// The longest block a model can render; its scratch buffers are sized for
/// it.
const MAX_BLOCK_SIZE: usize = 24;

/// The accent Plaits plays at when its level input is unpatched.
pub const DEFAULT_ACCENT: f32 = 0.8;

/// Bytes in a part's [`WorkBuffer`]: Plaits' shared buffer, which its
/// largest model (particle noise) fills.
const WORK_BUFFER_BYTES: usize = 16 * 1024;
const WORK_BUFFER_FLOATS: usize = WORK_BUFFER_BYTES / size_of::<f32>();

/// Trigger bits a model reads in [`BlockParams::trigger`] (Plaits'
/// `TriggerState`). A part sends a rising edge with the high bit on a
/// note-on's first block, the high bit while the note is held, and nothing
/// once it is released.
pub(crate) mod trigger {
    pub const LOW: u8 = 0;
    pub const RISING_EDGE: u8 = 1;
    pub const HIGH: u8 = 4;
}

/// A part's model and its controls as a note-on sets them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelSettings {
    pub model: Model,
    /// The model's three controls, `0.0..=1.0` each.
    pub harmonics: f32,
    pub timbre: f32,
    pub morph: f32,
    /// The DX7 voice the 6-op FM model plays; other models ignore it.
    pub dx7: dx7::Dx7VoiceId,
    /// The words the speech model speaks instead of its vowels; other
    /// models ignore them.
    pub words: Option<lpc_words::WordBankId>,
}

impl ModelSettings {
    /// Whether the part's model shapes its own loudness over a note: one
    /// that always does ([`Model::shapes_own_decay`]), or the speech model
    /// speaking a word, which replays the recording's own loudness.
    pub fn shapes_own_decay(&self) -> bool {
        shapes_own_decay(self.model, self.words.is_some())
    }
}

/// Whether `model` shapes its own loudness over a note: one that always
/// does ([`Model::shapes_own_decay`]), or the speech model speaking words
/// (`speaks_words`), which replays the recording's own loudness.
pub fn shapes_own_decay(model: Model, speaks_words: bool) -> bool {
    model.shapes_own_decay() || (model == Model::Speech && speaks_words)
}

/// A part's model controls, read once per block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Controls {
    /// Pitch as a fractional MIDI note (57 = A3 = 220 Hz).
    pub note: f32,
    /// The model's three controls, `0.0..=1.0` each.
    pub harmonics: f32,
    pub timbre: f32,
    pub morph: f32,
    /// How hard the note is struck, `0.0..=1.0`; the percussive models
    /// read it.
    pub accent: f32,
}

/// What a model renders one block from: Plaits' `EngineParameters`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BlockParams {
    /// [`trigger`] bits.
    pub trigger: u8,
    pub controls: Controls,
}

/// A part's scratch memory: delay lines and temporary buffers a model
/// carves out with a [`WorkAllocator`] when it starts. Plaits' 16 KB
/// shared buffer, one per part so parts never share state.
pub(crate) struct WorkBuffer {
    floats: [f32; WORK_BUFFER_FLOATS],
}

impl WorkBuffer {
    const fn new() -> Self {
        Self {
            floats: [0.0; WORK_BUFFER_FLOATS],
        }
    }

    /// The floats `slice` reserved.
    #[inline]
    pub(crate) fn get_mut(&mut self, slice: WorkSlice) -> &mut [f32] {
        &mut self.floats[slice.start..slice.start + slice.len]
    }

    /// The floats `slice` reserved, as twice as many 16-bit words: Plaits
    /// keeps some delay lines in 16 bits to fit them in its buffer.
    #[inline]
    pub(crate) fn get_u16_mut(&mut self, slice: WorkSlice) -> &mut [u16] {
        bytemuck::cast_slice_mut(self.get_mut(slice))
    }
}

/// A span of a [`WorkBuffer`] a model reserved when it started.
#[derive(Debug, Clone, Copy)]
pub(crate) struct WorkSlice {
    start: usize,
    len: usize,
}

/// Hands out a [`WorkBuffer`]'s floats front to back, as stmlib's
/// `BufferAllocator` does. A model allocates a fixed amount when it starts,
/// so the `models_fit_their_work_buffer` test proves none overflows. It
/// never panics (it runs on the audio thread): asked for more than is
/// left, it hands out an empty span and remembers, and the part plays
/// silence.
pub(crate) struct WorkAllocator {
    used: usize,
    /// A model asked for more than the buffer holds.
    overflowed: bool,
}

impl WorkAllocator {
    fn new() -> Self {
        Self {
            used: 0,
            overflowed: false,
        }
    }

    /// Reserves `len` floats; an empty span, and [`Self::overflowed`]
    /// set, if they don't fit.
    pub(crate) fn allocate(&mut self, len: usize) -> WorkSlice {
        if self.used + len > WORK_BUFFER_FLOATS {
            self.overflowed = true;
            return WorkSlice { start: 0, len: 0 };
        }
        let slice = WorkSlice {
            start: self.used,
            len,
        };
        self.used += len;
        slice
    }
}

/// One Plaits model ported: its state, built when a note starts, and its
/// block renderer. Plaits' `Engine`.
pub(crate) trait ModelDsp {
    /// Gain on the main output, from Plaits' engine registry. A negative
    /// gain runs the output through a limiter driven by its size instead.
    const OUT_GAIN: f32;
    /// Gain on the aux output, read the same way.
    const AUX_GAIN: f32;
    /// Whether the model shapes its own loudness over a note (Plaits'
    /// `already_enveloped`): a note-on strikes it and it decays by itself
    /// (the drums, string, modal), or it carries its own envelopes (6-op
    /// FM). Plaits skips the low-pass gate for these; a patch gives them a
    /// plain full level by default, not the percussive AHD that would cut
    /// them.
    const ALREADY_ENVELOPED: bool = false;

    /// A model in its just-initialised state (Plaits' `Init` then `Reset`),
    /// with its scratch space reserved from `work`. The reserved space
    /// starts zeroed.
    fn new(work: &mut WorkAllocator) -> Self;

    /// Renders `out.len()` samples (at most 24) of the main and aux outputs.
    fn render(
        &mut self,
        params: &BlockParams,
        out: &mut [f32],
        aux: &mut [f32],
        work: &mut WorkBuffer,
    );
}

/// The model registry: every model, its Lua constant name and
/// number, and the type that renders it. Generates [`Model`] and the
/// dispatch over the models' states.
macro_rules! models {
    ($($variant:ident = $id:literal, $lua_name:literal, $dsp:ty;)*) => {
        /// A part's synthesis method, one of Plaits' models or nekomata's own.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Model {
            $($variant = $id,)*
        }

        impl Model {
            /// Every model, in constant order.
            #[cfg(any(desktop, test, feature = "synth-bench"))]
            pub const ALL: &[Model] = &[$(Model::$variant,)*];

            /// `synth.<NAME>` constants exposed to Lua.
            pub const LUA_CONSTS: &[(&str, i32)] = &[$(($lua_name, $id),)*];

            /// The model a Lua constant names, if any.
            pub fn from_i32(v: i32) -> Option<Self> {
                match v {
                    $($id => Some(Model::$variant),)*
                    _ => None,
                }
            }

            /// Whether the model shapes its own loudness over a note
            /// ([`ModelDsp::ALREADY_ENVELOPED`]).
            pub fn shapes_own_decay(self) -> bool {
                match self {
                    $(Model::$variant => <$dsp>::ALREADY_ENVELOPED,)*
                }
            }

            /// The model's output gains (main, aux).
            #[cfg(test)]
            fn gains(self) -> (f32, f32) {
                match self {
                    $(Model::$variant => (<$dsp>::OUT_GAIN, <$dsp>::AUX_GAIN),)*
                }
            }

            /// The Lua constant name (`"VA"`).
            #[cfg(any(desktop, test, feature = "synth-bench"))]
            pub fn lua_name(self) -> &'static str {
                match self {
                    $(Model::$variant => $lua_name,)*
                }
            }
        }

        /// The state of the model a part plays, or none.
        #[allow(
            clippy::large_enum_variant,
            reason = "a part holds one model state for good; boxing it would allocate on the audio thread"
        )]
        enum ModelState {
            Silent,
            $($variant($dsp),)*
        }

        impl ModelState {
            fn start(model: Model, work: &mut WorkAllocator) -> Self {
                match model {
                    $(Model::$variant => ModelState::$variant(<$dsp>::new(work)),)*
                }
            }

            /// Renders one block after the model's output gains: a
            /// positive gain scales, a negative one drives `limiters`, as
            /// Plaits' voice does for its loudest models.
            fn render(
                &mut self,
                params: &BlockParams,
                out: &mut [f32],
                aux: &mut [f32],
                work: &mut WorkBuffer,
                limiters: &mut [Limiter; 2],
            ) {
                let (out_gain, aux_gain) = match self {
                    ModelState::Silent => {
                        out.fill(0.0);
                        aux.fill(0.0);
                        return;
                    }
                    $(ModelState::$variant(m) => {
                        m.render(params, out, aux, work);
                        (<$dsp>::OUT_GAIN, <$dsp>::AUX_GAIN)
                    })*
                };
                let [out_limiter, aux_limiter] = limiters;
                apply_gain(out, out_gain, out_limiter);
                apply_gain(aux, aux_gain, aux_limiter);
            }
        }
    };
}

// Numbers follow Plaits: its original 16 models first (0-15, VA first),
// then the 2023 ones (16-21, 6-op FM at 18). From 22 on they are nekomata's
// own (ADR 0037).
models! {
    Va = 0, "VA", virtual_analog::VirtualAnalog;
    Waveshaping = 1, "WAVESHAPING", waveshaping::Waveshaping;
    Fm2 = 2, "FM2", fm2::Fm2;
    Formant = 3, "FORMANT", formant::Formant;
    Additive = 4, "ADDITIVE", additive::Additive;
    Wavetable = 5, "WAVETABLE", wavetable::Wavetable;
    Chords = 6, "CHORDS", chords::Chords;
    Speech = 7, "SPEECH", speech::Speech;
    Swarm = 8, "SWARM", swarm::Swarm;
    FilteredNoise = 9, "FILTERED_NOISE", filtered_noise::FilteredNoise;
    Particle = 10, "PARTICLE", particle::ParticleNoise;
    String = 11, "STRING", string::InharmonicString;
    Modal = 12, "MODAL", modal::Modal;
    BassDrum = 13, "BASS_DRUM", bass_drum::BassDrum;
    Snare = 14, "SNARE", snare_drum::SnareDrum;
    HiHat = 15, "HI_HAT", hi_hat::HiHatModel;
    VaVcf = 16, "VA_VCF", virtual_analog_vcf::VirtualAnalogVcf;
    PhaseDistortion = 17, "PHASE_DISTORTION", phase_distortion::PhaseDistortion;
    SixOp = 18, "SIX_OP", six_op::SixOp;
    WaveTerrain = 19, "WAVE_TERRAIN", wave_terrain::WaveTerrain;
    StringMachine = 20, "STRING_MACHINE", string_machine::StringMachine;
    Chiptune = 21, "CHIPTUNE", chiptune::Chiptune;
    Ride = 22, "RIDE", ride::Ride;
}

/// Scales `channel` by `gain`, or limits it when `gain` is negative, and
/// flushes what is too small to hear to zero.
#[inline]
fn apply_gain(channel: &mut [f32], gain: f32, limiter: &mut Limiter) {
    if gain < 0.0 {
        limiter.process(-gain, channel);
        for s in channel.iter_mut() {
            *s = dsp::flush_denormal(*s);
        }
    } else {
        for s in channel.iter_mut() {
            *s = dsp::flush_denormal(*s * gain);
        }
    }
}

/// Plays one part's model: renders it a block ahead and hands the samples
/// to the mixer a run at a time. Owns the part's [`WorkBuffer`], so it is
/// about 16 KB: the mixer allocates one per part when it starts and reuses
/// them for every note.
pub struct PartRenderer {
    model: ModelState,
    /// The block being read, after the model's output gains.
    out: [f32; BLOCK_SIZE],
    aux: [f32; BLOCK_SIZE],
    /// Next sample to read; [`BLOCK_SIZE`] means render a new block first.
    pos: usize,
    /// Whether the last block went out with the gate held, to send the
    /// rising edge once.
    gate_was_high: bool,
    /// The main and aux outputs' limiters, for models with a negative gain.
    limiters: [Limiter; 2],
    work: WorkBuffer,
}

impl PartRenderer {
    /// A renderer playing nothing.
    pub fn new() -> Self {
        Self {
            model: ModelState::Silent,
            out: [0.0; BLOCK_SIZE],
            aux: [0.0; BLOCK_SIZE],
            pos: BLOCK_SIZE,
            gate_was_high: false,
            limiters: [Limiter::new(), Limiter::new()],
            work: WorkBuffer::new(),
        }
    }

    /// Starts `model` from its initial state, as a note-on does. The work
    /// buffer starts zeroed, so a model's delay lines start silent.
    pub fn start(&mut self, model: Model) {
        self.work.floats.fill(0.0);
        let mut work = WorkAllocator::new();
        let started = ModelState::start(model, &mut work);
        // A model that doesn't fit its buffer plays silence, never reads
        // past it.
        self.model = if work.overflowed {
            ModelState::Silent
        } else {
            started
        };
        self.pos = BLOCK_SIZE;
        self.gate_was_high = false;
        self.limiters = [Limiter::new(), Limiter::new()];
    }

    /// Starts a note-on's model from its initial state, with the DX7
    /// voice or the words it names if it plays them.
    pub fn start_note(&mut self, settings: &ModelSettings) {
        self.start(settings.model);
        match &mut self.model {
            ModelState::SixOp(m) => m.set_voice(dx7::voice(settings.dx7)),
            ModelState::Speech(m) => {
                if let Some(bank) = settings.words.and_then(lpc_words::bank) {
                    m.set_words(bank);
                }
            }
            _ => {}
        }
    }

    /// The next sample of the main and aux outputs. At the start of each
    /// block it reads the controls from `controls` and whether the note is
    /// held from `gate`; between block starts both are ignored. The mixer
    /// reads a run at a time ([`take`](Self::take)).
    #[cfg(any(test, feature = "synth-bench"))]
    #[inline]
    pub fn next_sample(&mut self, gate: bool, controls: impl FnOnce() -> Controls) -> (f32, f32) {
        let (out, aux) = self.take(1, gate, controls);
        (out[0], aux[0])
    }

    /// How many samples [`take`](Self::take) can hand out before the next
    /// block starts: a whole block when one starts next.
    #[inline]
    pub fn block_left(&self) -> usize {
        if self.pos >= BLOCK_SIZE {
            BLOCK_SIZE
        } else {
            BLOCK_SIZE - self.pos
        }
    }

    /// The next `n` samples of the main and aux outputs, `n` at most
    /// [`block_left`](Self::block_left). When a block starts next it
    /// renders it first, reading the controls from `controls` and whether
    /// the note is held from `gate`; otherwise both are ignored.
    #[inline]
    pub fn take(
        &mut self,
        n: usize,
        gate: bool,
        controls: impl FnOnce() -> Controls,
    ) -> (&[f32], &[f32]) {
        if self.pos >= BLOCK_SIZE {
            let trigger = match (gate, self.gate_was_high) {
                (true, false) => trigger::RISING_EDGE | trigger::HIGH,
                (true, true) => trigger::HIGH,
                (false, _) => trigger::LOW,
            };
            self.gate_was_high = gate;
            let params = BlockParams {
                trigger,
                controls: controls(),
            };
            self.model.render(
                &params,
                &mut self.out,
                &mut self.aux,
                &mut self.work,
                &mut self.limiters,
            );
            self.pos = 0;
        }
        let i = self.pos;
        let end = (i + n).min(BLOCK_SIZE);
        self.pos = end;
        (&self.out[i..end], &self.aux[i..end])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_fit_their_work_buffer() {
        for &model in Model::ALL {
            let mut work = WorkAllocator::new();
            let _ = ModelState::start(model, &mut work);
            assert!(!work.overflowed, "{model:?} overflows its work buffer");
        }
    }

    #[test]
    fn a_work_allocator_asked_for_too_much_hands_out_nothing_and_says_so() {
        let mut work = WorkAllocator::new();
        let fits = work.allocate(WORK_BUFFER_FLOATS - 1);
        let too_much = work.allocate(2);
        assert!(work.overflowed);
        let mut buffer = Box::new(WorkBuffer::new());
        assert_eq!(buffer.get_mut(fits).len(), WORK_BUFFER_FLOATS - 1);
        assert!(buffer.get_mut(too_much).is_empty(), "never out of bounds");
    }

    #[test]
    fn every_model_rings_out_without_subnormal_samples() {
        let controls = Controls {
            note: 48.0,
            harmonics: 0.5,
            timbre: 0.5,
            morph: 0.5,
            accent: DEFAULT_ACCENT,
        };
        let rate = crate::synth::SAMPLE_RATE as usize;
        for &model in Model::ALL {
            let mut part = Box::new(PartRenderer::new());
            part.start(model);
            // A short note, then three seconds of its tail.
            for i in 0..rate * 3 {
                let (out, aux) = part.next_sample(i < rate / 20, || controls);
                assert!(
                    (out == 0.0 || out.is_normal()) && (aux == 0.0 || aux.is_normal()),
                    "{model:?}: subnormal sample {i} ({out}, {aux})"
                );
            }
        }
    }

    #[test]
    fn model_constants_round_trip() {
        for &(name, id) in Model::LUA_CONSTS {
            let model = Model::from_i32(id).unwrap();
            assert_eq!(model.lua_name(), name);
            assert_eq!(model as i32, id);
        }
        assert_eq!(Model::from_i32(-1), None);
    }
}
