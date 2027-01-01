//! The instrument document: one instrument file's contents as the patch
//! editor sees them. No drawing: [`load_in`] turns file text into a document
//! (or the reason the file opens read-only) and [`save`] turns a document
//! back into file text. The Instruments tab only translates input into
//! document changes and draws the document.
//!
//! The file format (ADR 0014, ADR 0021): a header comment, then `return
//! { ... }`, plain data with constants written by `synth.*` name, and no
//! bus (the game picks it). It is the table `synth.sfx` reads. An
//! instrument of one part is written flat: the part's fields, with the
//! instrument's `freq`, `volume` and (when not zero) `reverb`,
//! `delay_send` and `pan` right after the part's source. An instrument of two parts
//! writes those first, then `parts`, a list of the two part tables.
//!
//! A part's fields, in this order, each only when it applies:
//!
//! - its source: `model`, `harmonics`, `timbre`, `morph` and, for
//!   `synth.SIX_OP`, `dx7` (a shipped voice's name or a voice's hex
//!   digits); or for a sample part (ADR 0033) `sample`, the stem of a
//!   file under `sfx/`, then its sample controls, each only when it
//!   isn't the reader's default: `play_mode` (not `synth.FORWARD`),
//!   `start` and `loop_start` (not 0), `length` (not 1) and `slices` (not
//!   1), and last its `degrade` (not 0);
//! - its placement: `transpose`, `detune` when not zero, `pin` when set,
//!   `delay` when not zero;
//! - a model's tone: `filter` with `cutoff` and `resonance` when it has a
//!   filter, `amp`, `pan` when not zero (how far the part sits from the
//!   instrument's, so only among two parts, ADR 0032), `aux` (not on a
//!   sample part, which has no aux output), a model part's `degrade` when
//!   not zero, and `low_pass_gate = true`
//!   with `gate_decay` and `gate_color` when the gate is on;
//! - its level and pitch: either the flat envelope (`shape`, `attack`,
//!   `hold` (for ADSR only when not zero), `decay`, `sustain` and `release`
//!   (ADSR only, but for a `release` of another shape's level envelope that
//!   isn't the reader's default), `slide` when not zero) or a `mods` list of one table a
//!   modulator, on one line: an envelope's `shape`, `dest`, `amount` and
//!   times as above, or an LFO's `lfo`, `rate` or `sync`, `dest` and
//!   `amount`;
//! - `slide_ms`, when the part slides or it isn't the time the reader
//!   takes without it (the flat envelope's decay, or the default decay
//!   beside `mods`).
//!
//! A file is read by the restricted loader and then by the game's own
//! reader ([`InstrumentOpts::from_lua_table`]), so the editor and the game
//! can't disagree about an instrument.

use super::encoder::geometry::{self, Curve, Scale, Snap};
use super::factory_presets::FactoryPreset;
use super::restricted_loader::{self, Data};
use crate::audio_engine::{Bus, InstrumentOpts, Part, PartOpts, clamp_pan};
use crate::effect::Xorshift32;
use crate::modulator::{
    DEFAULT_LFO_HZ, EnvSpec, FOREVER, LFO_SYNC_CONSTS, LfoRate, LfoShape, MOD_SLOTS, ModDest,
    ModKind, ModShape, ModSlots, ModSpec, lfo_sync_beats,
};
use crate::plaits::lpc_words::{self, MAX_WORDS};
use crate::plaits::{FilterType, Model, dx7};
use crate::sample::{MAX_SLICES, PlayMode, SampleControls};
use sola_raylib::prelude::Color;
use std::path::Path;

/// The first lines of every file the editor writes.
const HEADER: &str = "\
-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
";

/// A numeric field of the instrument, or of the part (and modulator) the
/// editor points at, named as in the file and in `synth.sfx`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Field {
    Freq,
    Volume,
    /// How much of the instrument feeds the reverb send, `0.0..=1.0`.
    Reverb,
    /// How much of the instrument feeds the delay send, `0.0..=1.0`.
    DelaySend,
    /// Where the instrument sits, `-1.0` (left) to `1.0` (right).
    Pan,
    Attack,
    Hold,
    Decay,
    Sustain,
    Release,
    Slide,
    SlideMs,
    /// Semitones the selected part plays from the note.
    Transpose,
    /// A model control, `0.0..=1.0`.
    Harmonics,
    /// A model control.
    Timbre,
    /// A model control.
    Morph,
    /// Cents the selected part plays from the note.
    Detune,
    /// The fixed pitch in Hz the selected part plays; setting it pins the part.
    Pin,
    /// How long after the note-on the selected part starts, in ms.
    Delay,
    /// The filter's cutoff, `0.0..=1.0`.
    Cutoff,
    /// The filter's resonance.
    Resonance,
    /// The part's amp level.
    Amp,
    /// How far one of two parts sits from the instrument's pan, `-1.0`
    /// (left) to `1.0` (right).
    PartPan,
    /// The crossfade from the model's main output to its aux one.
    Aux,
    /// The low-pass gate's decay.
    GateDecay,
    /// The low-pass gate's colour.
    GateColor,
    /// Where a sample part's stretch starts, `0.0..=1.0` of the sample.
    Start,
    /// Where its loop starts.
    LoopStart,
    /// How long its stretch is.
    Length,
    /// How many equal slices it cuts its sample into, 1 (off) to 128.
    Slices,
    /// How far it lowers its sample's rate.
    Degrade,
    /// How far the selected modulator moves its destination.
    ModAmount,
    /// The selected LFO's rate in Hz, when it isn't synced.
    ModRate,
    /// The selected envelope modulator's attack in ms.
    ModAttack,
    /// Its hold.
    ModHold,
    /// Its decay.
    ModDecay,
    /// Its sustain level (ADSR).
    ModSustain,
    /// Its release (ADSR).
    ModRelease,
}

impl Field {
    /// The fields Randomize and Mutate roll: the selected part's model
    /// controls, the instrument's pitch and volume, and the part's flat
    /// envelope and slide.
    pub(crate) const ROLLED: [Field; 12] = [
        Field::Harmonics,
        Field::Timbre,
        Field::Morph,
        Field::Freq,
        Field::Volume,
        Field::Attack,
        Field::Hold,
        Field::Decay,
        Field::Sustain,
        Field::Release,
        Field::Slide,
        Field::SlideMs,
    ];

    /// Every field.
    #[cfg(test)]
    pub(crate) const ALL: [Field; 38] = [
        Field::Freq,
        Field::Volume,
        Field::Reverb,
        Field::DelaySend,
        Field::Pan,
        Field::Attack,
        Field::Hold,
        Field::Decay,
        Field::Sustain,
        Field::Release,
        Field::Slide,
        Field::SlideMs,
        Field::Transpose,
        Field::Harmonics,
        Field::Timbre,
        Field::Morph,
        Field::Detune,
        Field::Pin,
        Field::Delay,
        Field::Cutoff,
        Field::Resonance,
        Field::Amp,
        Field::PartPan,
        Field::Aux,
        Field::GateDecay,
        Field::GateColor,
        Field::Start,
        Field::LoopStart,
        Field::Length,
        Field::Slices,
        Field::Degrade,
        Field::ModAmount,
        Field::ModRate,
        Field::ModAttack,
        Field::ModHold,
        Field::ModDecay,
        Field::ModSustain,
        Field::ModRelease,
    ];

    /// The field's key in an instrument file and a `synth.sfx` options
    /// table.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Field::Freq => "freq",
            Field::Volume => "volume",
            Field::Reverb => "reverb",
            Field::DelaySend => "delay_send",
            Field::Pan => "pan",
            Field::Attack => "attack",
            Field::Hold => "hold",
            Field::Decay => "decay",
            Field::Sustain => "sustain",
            Field::Release => "release",
            Field::Slide => "slide",
            Field::SlideMs => "slide_ms",
            Field::Transpose => "transpose",
            Field::Harmonics => "harmonics",
            Field::Timbre => "timbre",
            Field::Morph => "morph",
            Field::Detune => "detune",
            Field::Pin => "pin",
            Field::Delay => "delay",
            Field::Cutoff => "cutoff",
            Field::Resonance => "resonance",
            Field::Amp => "amp",
            Field::PartPan => "pan",
            Field::Aux => "aux",
            Field::GateDecay => "gate_decay",
            Field::GateColor => "gate_color",
            Field::Start => "start",
            Field::LoopStart => "loop_start",
            Field::Length => "length",
            Field::Slices => "slices",
            Field::Degrade => "degrade",
            Field::ModAmount => "amount",
            Field::ModRate => "rate",
            Field::ModAttack => "attack",
            Field::ModHold => "hold",
            Field::ModDecay => "decay",
            Field::ModSustain => "sustain",
            Field::ModRelease => "release",
        }
    }

    /// How the field's encoder maps its sweep onto values.
    pub(crate) fn scale(self) -> Scale {
        const UNIT: Scale = Scale {
            curve: Curve::Linear { min: 0.0, max: 1.0 },
            snap: Snap::Step(0.05),
            per_unit: 1000.0,
        };
        const MS: Scale = Scale {
            curve: Curve::Time { max: 2000.0 },
            snap: Snap::Step(10.0),
            per_unit: 10.0,
        };
        match self {
            Field::Volume
            | Field::Reverb
            | Field::DelaySend
            | Field::Sustain
            | Field::Harmonics
            | Field::Timbre
            | Field::Morph
            | Field::Cutoff
            | Field::Resonance
            | Field::Amp
            | Field::Aux
            | Field::GateDecay
            | Field::GateColor
            | Field::Start
            | Field::LoopStart
            | Field::Length
            | Field::Degrade
            | Field::ModSustain => UNIT,
            // Whole slices; most loops cut into 64 or fewer.
            Field::Slices => Scale {
                curve: Curve::Linear {
                    min: 1.0,
                    max: 64.0,
                },
                snap: Snap::Step(1.0),
                per_unit: 1.0,
            },
            Field::Attack
            | Field::Hold
            | Field::Decay
            | Field::Release
            | Field::SlideMs
            | Field::Delay
            | Field::ModAttack
            | Field::ModHold
            | Field::ModDecay
            | Field::ModRelease => MS,
            // Hard left to hard right.
            Field::Pan | Field::PartPan => Scale {
                curve: Curve::Linear {
                    min: -1.0,
                    max: 1.0,
                },
                snap: Snap::Step(0.05),
                per_unit: 1000.0,
            },
            // Full either way; see `InstrumentDoc::scale_at` for other ranges.
            Field::ModAmount => Scale {
                curve: Curve::Linear {
                    min: -1.0,
                    max: 1.0,
                },
                snap: Snap::Step(0.05),
                per_unit: 1000.0,
            },
            // Up to 20 Hz, squared so slow rates get most of the sweep.
            Field::ModRate => Scale {
                curve: Curve::Time { max: 20.0 },
                snap: Snap::Step(0.5),
                per_unit: 100.0,
            },
            // A semitone either way.
            Field::Detune => Scale {
                curve: Curve::Linear {
                    min: -100.0,
                    max: 100.0,
                },
                snap: Snap::Step(5.0),
                per_unit: 10.0,
            },
            // C1 to C8.
            Field::Freq | Field::Pin => Scale {
                curve: Curve::Pitch {
                    low: 24.0,
                    high: 108.0,
                },
                snap: Snap::Semitone,
                per_unit: 100.0,
            },
            // Two octaves either way.
            Field::Slide | Field::Transpose => Scale {
                curve: Curve::Linear {
                    min: -24.0,
                    max: 24.0,
                },
                snap: Snap::Step(1.0),
                per_unit: 100.0,
            },
        }
    }

    /// The values the field may hold. Wider than the encoder's sweep: a
    /// typed value may go past it.
    pub(crate) fn limits(self) -> (f32, f32) {
        match self {
            Field::Volume
            | Field::Reverb
            | Field::DelaySend
            | Field::Sustain
            | Field::Harmonics
            | Field::Timbre
            | Field::Morph
            | Field::Cutoff
            | Field::Resonance
            | Field::Aux
            | Field::GateDecay
            | Field::GateColor
            | Field::Start
            | Field::LoopStart
            | Field::Length
            | Field::Degrade
            | Field::ModSustain => (0.0, 1.0),
            Field::Slices => (1.0, f32::from(MAX_SLICES)),
            Field::Amp => (0.0, crate::audio_engine::MAX_PART_AMP),
            Field::Pan | Field::PartPan => (-1.0, 1.0),
            Field::Attack
            | Field::Hold
            | Field::Decay
            | Field::Release
            | Field::SlideMs
            | Field::Delay
            | Field::ModAttack
            | Field::ModHold
            | Field::ModDecay
            | Field::ModRelease => (0.0, 60_000.0),
            Field::Freq | Field::Pin => (1.0, 20_000.0),
            Field::Detune => (-1200.0, 1200.0),
            // Each destination clamps it further.
            Field::ModAmount => (-120.0, 120.0),
            Field::ModRate => (0.0, 1000.0),
            Field::Slide => (-96.0, 96.0),
            Field::Transpose => (-48.0, 48.0),
        }
    }

    /// The value an empty options table plays; right-click resets to it.
    pub(crate) fn default_value(self) -> f32 {
        InstrumentDoc::default().get(self)
    }

    /// A typed value: a number, or for `freq` and `pin` also a note name
    /// (`C#4`).
    pub(crate) fn parse(self, text: &str) -> Option<f32> {
        let text = text.trim();
        if let Ok(v) = text.parse::<f32>() {
            return v.is_finite().then_some(v);
        }
        if matches!(self, Field::Freq | Field::Pin) {
            return super::pitch::parse_note(text).map(|hz| (hz * 100.0).round() / 100.0);
        }
        None
    }

    /// The value as shown beside its encoder (`A4 440`, `120ms`, `0.50`).
    pub(crate) fn format(self, v: f32) -> String {
        match self {
            Field::Freq | Field::Pin => {
                format!("{} {}", super::pitch::note_name(v), v.round())
            }
            Field::Attack
            | Field::Hold
            | Field::Decay
            | Field::Release
            | Field::SlideMs
            | Field::Delay
            | Field::ModAttack
            | Field::ModHold
            | Field::ModDecay
            | Field::ModRelease
                if v.is_infinite() =>
            {
                "forever".to_string()
            }
            Field::Attack
            | Field::Hold
            | Field::Decay
            | Field::Release
            | Field::SlideMs
            | Field::Delay
            | Field::ModAttack
            | Field::ModHold
            | Field::ModDecay
            | Field::ModRelease => format!("{}ms", v.round()),
            Field::Slide | Field::Transpose => format!("{v:+.1}st"),
            Field::Detune => format!("{v:+.0}c"),
            Field::ModAmount => format!("{v:+.2}"),
            // `L25`, `C`, `R50`: how far left or right, in percent.
            Field::Pan | Field::PartPan => match (v * 100.0).round() {
                p if p < 0.0 => format!("L{}", -p),
                p if p > 0.0 => format!("R{p}"),
                _ => "C".to_string(),
            },
            Field::ModRate => format!("{v:.2}Hz"),
            Field::Slices if v <= 1.0 => "off".to_string(),
            Field::Slices => format!("{v:.0}"),
            Field::Volume
            | Field::Reverb
            | Field::DelaySend
            | Field::Sustain
            | Field::Harmonics
            | Field::Timbre
            | Field::Morph
            | Field::Cutoff
            | Field::Resonance
            | Field::Amp
            | Field::Aux
            | Field::GateDecay
            | Field::GateColor
            | Field::Start
            | Field::LoopStart
            | Field::Length
            | Field::Degrade
            | Field::ModSustain => format!("{v:.2}"),
        }
    }

    /// The field's colour, used by its encoder and by its part of the patch
    /// screen. Fixed, so a field reads the same in every editor.
    pub(crate) fn color(self) -> Color {
        let rgb = |r, g, b| Color { r, g, b, a: 0xff };
        match self {
            Field::Freq => rgb(0x4d, 0xd0, 0xe1),
            Field::Volume => rgb(0xf5, 0xf5, 0xf5),
            Field::Reverb => rgb(0x8f, 0xa8, 0xd8),
            Field::DelaySend => rgb(0xa8, 0xd8, 0x8f),
            Field::Pan | Field::PartPan => rgb(0xd8, 0xa8, 0x8f),
            Field::Attack => rgb(0x4a, 0x8c, 0xff),
            Field::Hold => rgb(0xb3, 0x8c, 0xff),
            Field::Decay => rgb(0x3e, 0xcf, 0x6e),
            Field::Sustain => rgb(0xf2, 0xd1, 0x4c),
            Field::Release => rgb(0xff, 0x5c, 0x5c),
            Field::Slide => rgb(0xff, 0x6f, 0xb5),
            Field::SlideMs => rgb(0xff, 0xa8, 0xd4),
            Field::Transpose => rgb(0x7f, 0xe0, 0xc4),
            Field::Harmonics => rgb(0xff, 0xb3, 0x47),
            Field::Timbre => rgb(0xe0, 0x6c, 0x75),
            Field::Morph => rgb(0xc6, 0x78, 0xdd),
            Field::Detune => rgb(0x98, 0xc3, 0x79),
            Field::Pin => rgb(0x56, 0xb6, 0xc2),
            Field::Delay => rgb(0x61, 0xaf, 0xef),
            Field::Cutoff => rgb(0xe5, 0xc0, 0x7b),
            Field::Resonance => rgb(0xd1, 0x9a, 0x66),
            Field::Amp => rgb(0xdc, 0xdc, 0xdc),
            Field::Aux => rgb(0x9c, 0xdc, 0xfe),
            Field::GateDecay => rgb(0x4e, 0xc9, 0xb0),
            Field::GateColor => rgb(0xce, 0x91, 0x78),
            Field::Start => rgb(0x7c, 0xf0, 0x7c),
            Field::LoopStart => rgb(0xff, 0xd8, 0x4a),
            Field::Length => rgb(0xff, 0x7a, 0x59),
            Field::Slices => rgb(0xb0, 0xb0, 0xff),
            Field::Degrade => rgb(0xe0, 0x9a, 0xe0),
            Field::ModAmount => rgb(0xf0, 0xf0, 0x90),
            Field::ModRate => rgb(0x8b, 0xe9, 0xfd),
            Field::ModAttack => rgb(0x4a, 0x8c, 0xff),
            Field::ModHold => rgb(0xb3, 0x8c, 0xff),
            Field::ModDecay => rgb(0x3e, 0xcf, 0x6e),
            Field::ModSustain => rgb(0xf2, 0xd1, 0x4c),
            Field::ModRelease => rgb(0xff, 0x5c, 0x5c),
        }
    }
}

/// Where the editor's part edits go: a part (0 or 1) and one of its
/// modulator slots (0 to 3). Not part of the instrument: it isn't saved
/// and undo leaves it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct At {
    pub part: usize,
    pub slot: usize,
}

/// One instrument, every field resolved. A field the file left out holds
/// the engine's default, so the document always describes what plays.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct InstrumentDoc {
    /// The base pitch in Hz, which a note overrides.
    pub freq: f32,
    /// Amplitude `0.0..=1.0`, on top of every part.
    pub volume: f32,
    /// How much of the instrument feeds the reverb send, `0.0..=1.0`
    /// (ADR 0027); saved only when not zero.
    pub reverb: f32,
    /// How much of the instrument feeds the delay send, `0.0..=1.0`;
    /// saved only when not zero.
    pub delay_send: f32,
    /// Where the instrument sits, `-1.0..=1.0` (ADR 0031); saved only
    /// when not the centre. Each of two parts adds its own.
    pub pan: f32,
    pub first: PartDoc,
    pub second: Option<PartDoc>,
}

/// One part of an instrument, every field resolved. Fields that don't
/// apply (the flat envelope beside `mods`) are kept, but not saved.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PartDoc {
    /// The Plaits model the part plays, unless it plays a sample.
    pub model: Model,
    /// The sample the part plays in place of its model (ADR 0033): the
    /// stem of a `.wav` file under `sfx/`. A sample part saves no model
    /// or model controls, and no aux (it has no aux output).
    pub sample: Option<String>,
    /// How a sample part runs through its stretch (its **play mode**).
    pub play_mode: PlayMode,
    /// Where a sample part's stretch starts, a fraction of the sample
    /// (of the slice, when sliced).
    pub start: f32,
    /// Where its loop starts, the same way.
    pub loop_start: f32,
    /// How long its stretch is, the same way.
    pub length: f32,
    /// How many equal slices it cuts its sample into, `1` (off) to
    /// [`MAX_SLICES`].
    pub slices: u8,
    /// How far the part lowers its sample rate, `0.0..=1.0`, whether it
    /// plays a model or a sample.
    pub degrade: f32,
    pub harmonics: f32,
    pub timbre: f32,
    pub morph: f32,
    /// The DX7 voice `synth.SIX_OP` plays.
    pub dx7: dx7::Dx7VoiceId,
    /// The words `synth.SPEECH` speaks instead of its vowels.
    pub words: Option<Vec<Word>>,
    /// Semitones from the note.
    pub transpose: f32,
    /// Cents from the note.
    pub detune: f32,
    /// A fixed pitch in Hz the part plays whatever the note.
    pub pin: Option<f32>,
    /// How long after the note-on the part starts, in ms.
    pub delay: f32,
    pub filter: Option<FilterType>,
    pub cutoff: f32,
    pub resonance: f32,
    pub amp: f32,
    /// How far the part sits from the instrument's pan, `-1.0..=1.0`
    /// (ADR 0032); saved only when not zero. Always zero on an
    /// instrument's one part, whose place is the instrument's.
    pub pan: f32,
    pub aux: f32,
    pub low_pass_gate: bool,
    pub gate_decay: f32,
    pub gate_color: f32,
    pub shape: ModShape,
    pub attack: f32,
    pub hold: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    pub slide: f32,
    /// The part's slide time in ms, which is also the instrument's step
    /// slide time unless the instrument sets its own.
    pub slide_ms: f32,
    /// Modulators set as a list, in place of the flat envelope and slide.
    pub mods: Option<ModSlots>,
    /// The file gave this part no envelope: while its model shapes its own
    /// level (or a low-pass gate does), the flat envelope fields hold the
    /// default it plays and aren't saved, so the part keeps its self-shaped
    /// gate (it releases on its own). Setting an envelope field clears it.
    pub default_envelope: bool,
}

impl Default for InstrumentDoc {
    /// The instrument an empty options table plays.
    fn default() -> Self {
        InstrumentDoc::from_opts(read_opts(None, None, &[]))
    }
}

impl InstrumentDoc {
    /// The value of a field of the instrument (`freq`, `volume`) or of its
    /// first part (the rest).
    pub(crate) fn get(&self, field: Field) -> f32 {
        self.get_at(At::default(), field)
    }

    /// The value of a field of the instrument or of the part `at` points
    /// to.
    pub(crate) fn get_at(&self, at: At, field: Field) -> f32 {
        let p = self.part(at.part);
        match field {
            Field::Freq => self.freq,
            Field::Volume => self.volume,
            Field::Reverb => self.reverb,
            Field::DelaySend => self.delay_send,
            Field::Pan => self.pan,
            Field::Attack => p.attack,
            Field::Hold => p.hold,
            Field::Decay => p.decay,
            Field::Sustain => p.sustain,
            Field::Release => p.release,
            Field::Slide => p.slide,
            Field::SlideMs => p.slide_ms,
            Field::Transpose => p.transpose,
            Field::Harmonics => p.harmonics,
            Field::Timbre => p.timbre,
            Field::Morph => p.morph,
            Field::Detune => p.detune,
            // An unpinned part plays the instrument's pitch.
            Field::Pin => p.pin.unwrap_or(self.freq),
            Field::Delay => p.delay,
            Field::Cutoff => p.cutoff,
            Field::Resonance => p.resonance,
            Field::Amp => p.amp,
            Field::PartPan => p.pan,
            Field::Aux => p.aux,
            Field::GateDecay => p.gate_decay,
            Field::GateColor => p.gate_color,
            Field::Start => p.start,
            Field::LoopStart => p.loop_start,
            Field::Length => p.length,
            Field::Slices => f32::from(p.slices),
            Field::Degrade => p.degrade,
            Field::ModAmount
            | Field::ModRate
            | Field::ModAttack
            | Field::ModHold
            | Field::ModDecay
            | Field::ModSustain
            | Field::ModRelease => p
                .modulator(at.slot)
                .and_then(|m| mod_value(m, field))
                .unwrap_or(0.0),
        }
    }

    /// How a field's encoder sweeps when `at` points where it is turned:
    /// [`Field::scale`], but a modulator's amount sweeps its destination's
    /// range (two octaves either way for the pitch).
    pub(crate) fn scale_at(&self, at: At, field: Field) -> Scale {
        let dest = self.part(at.part).modulator(at.slot).map(|m| m.dest);
        match (field, dest) {
            (Field::ModAmount, Some(ModDest::Level)) => Scale {
                curve: Curve::Linear { min: 0.0, max: 1.0 },
                ..field.scale()
            },
            (Field::ModAmount, Some(ModDest::Pitch)) => Scale {
                curve: Curve::Linear {
                    min: -24.0,
                    max: 24.0,
                },
                snap: Snap::Step(1.0),
                per_unit: 100.0,
            },
            _ => field.scale(),
        }
    }

    /// Where a field's encoder points when `at` points where it is turned:
    /// its value along the sweep, or for [`Choices`] the choice along
    /// its steps.
    pub(crate) fn knob_n(&self, at: At, field: Field) -> f32 {
        let value = self.get_at(at, field);
        match self.harmonics_choices(at, field) {
            Some(choices) => choices.to_n(choices.index(value)),
            None => self.scale_at(at, field).to_n(value),
        }
    }

    /// The [`Choices`] `field` turns when `at` points where it is turned:
    /// harmonics on a part whose model picks with it.
    fn harmonics_choices(&self, at: At, field: Field) -> Option<Choices> {
        (field == Field::Harmonics)
            .then(|| self.part(at.part).choices())
            .flatten()
    }

    /// Sets a field of the instrument or of the part `at` points to, kept
    /// in its limits and at its scale's resolution. Harmonics on a part
    /// with [`Choices`] lands on the middle of the choice it picks. An
    /// instrument's one part takes no pan of its own.
    pub(crate) fn set_at(&mut self, at: At, field: Field, value: f32) {
        if field == Field::PartPan && self.second.is_none() {
            return;
        }
        let (lo, hi) = field.limits();
        let per_unit = self.scale_at(at, field).per_unit;
        let mut value = value.clamp(lo, hi);
        if let Some(choices) = self.harmonics_choices(at, field) {
            value = choices.centre(choices.index(value));
        }
        let v = ((value * per_unit).round() / per_unit).max(lo);
        // The instrument's own levels, beside its parts.
        let own = match field {
            Field::Freq => Some(&mut self.freq),
            Field::Volume => Some(&mut self.volume),
            Field::Reverb => Some(&mut self.reverb),
            Field::DelaySend => Some(&mut self.delay_send),
            Field::Pan => Some(&mut self.pan),
            _ => None,
        };
        if let Some(own) = own {
            *own = v;
            return;
        }
        if let Some(m) = self
            .part_mut(at.part)
            .mods
            .as_mut()
            .and_then(|mods| mods.get_mut(at.slot))
        {
            set_mod_value(m, field, v);
        }
        let p = self.part_mut(at.part);
        if matches!(
            field,
            Field::Attack | Field::Hold | Field::Decay | Field::Sustain | Field::Release
        ) {
            p.default_envelope = false;
        }
        if field == Field::Pin {
            p.pin = Some(v);
            return;
        }
        if field == Field::Slices {
            p.slices = v as u8;
            return;
        }
        let slot = match field {
            Field::Attack => &mut p.attack,
            Field::Hold => &mut p.hold,
            Field::Decay => &mut p.decay,
            Field::Sustain => &mut p.sustain,
            Field::Release => &mut p.release,
            Field::Slide => &mut p.slide,
            Field::SlideMs => &mut p.slide_ms,
            Field::Transpose => &mut p.transpose,
            Field::Harmonics => &mut p.harmonics,
            Field::Timbre => &mut p.timbre,
            Field::Morph => &mut p.morph,
            Field::Detune => &mut p.detune,
            Field::Delay => &mut p.delay,
            Field::Cutoff => &mut p.cutoff,
            Field::Resonance => &mut p.resonance,
            Field::Amp => &mut p.amp,
            Field::PartPan => &mut p.pan,
            Field::Aux => &mut p.aux,
            Field::GateDecay => &mut p.gate_decay,
            Field::GateColor => &mut p.gate_color,
            Field::Start => &mut p.start,
            Field::LoopStart => &mut p.loop_start,
            Field::Length => &mut p.length,
            Field::Degrade => &mut p.degrade,
            Field::Freq
            | Field::Volume
            | Field::Reverb
            | Field::DelaySend
            | Field::Pan
            | Field::Pin
            | Field::Slices => {
                unreachable!("set above")
            }
            // Set above, if the selected slot holds a modulator.
            Field::ModAmount
            | Field::ModRate
            | Field::ModAttack
            | Field::ModHold
            | Field::ModDecay
            | Field::ModSustain
            | Field::ModRelease => return,
        };
        *slot = v;
    }

    /// Part `i` (0 or 1); the first part when there is no such part.
    pub(crate) fn part(&self, i: usize) -> &PartDoc {
        match (i, &self.second) {
            (1, Some(second)) => second,
            _ => &self.first,
        }
    }

    fn part_mut(&mut self, i: usize) -> &mut PartDoc {
        match (i, &mut self.second) {
            (1, Some(second)) => second,
            _ => &mut self.first,
        }
    }

    /// How many parts the instrument has: 1 or 2.
    pub(crate) fn part_count(&self) -> usize {
        1 + usize::from(self.second.is_some())
    }

    /// The parts, in order.
    pub(crate) fn parts(&self) -> impl Iterator<Item = &PartDoc> {
        std::iter::once(&self.first).chain(self.second.as_ref())
    }

    /// Whether the instrument holds while its note does: some part's level
    /// only falls once the note ends (its level envelopes are ADSR).
    pub(crate) fn sustains(&self) -> bool {
        self.to_opts()
            .resolve(0, Bus::Sfx)
            .parts
            .iter()
            .flatten()
            .any(holds_while_gated)
    }

    /// The `synth.sfx` options this document saves as: exactly the fields
    /// [`save`] writes, read by the game's reader, so playing these and
    /// playing the saved file sound the same.
    pub(crate) fn to_opts(&self) -> InstrumentOpts {
        OPTS_LUA.with(|lua| {
            let table = Value::Table(self.entries(), Layout::Block)
                .to_lua(lua)
                .expect("an instrument's fields make a Lua table");
            let mlua::Value::Table(table) = table else {
                unreachable!("a table value makes a table");
            };
            InstrumentOpts::from_lua_table(&table).expect("a saved instrument reads as options")
        })
    }

    pub(crate) fn from_opts(opts: InstrumentOpts) -> Self {
        let resolved = opts.resolve(0, Bus::Sfx);
        let part = |i: usize| {
            let o = opts.parts[i]?;
            Some(PartDoc::from_opts(o, resolved.parts[i]?))
        };
        let first = part(0).unwrap_or_else(|| {
            PartDoc::from_opts(PartOpts::default(), resolved.parts[0].expect("a part"))
        });
        let mut doc = InstrumentDoc {
            freq: resolved.freq_hz,
            volume: resolved.volume,
            reverb: resolved.reverb,
            delay_send: resolved.delay_send,
            pan: resolved.pan,
            first,
            second: part(1),
        };
        doc.fold_lone_pan();
        doc
    }

    /// Moves the pan of an instrument's one part into the instrument's,
    /// where a flat file keeps it: the part stays where it sits.
    fn fold_lone_pan(&mut self) {
        if self.second.is_none() && self.pan == 0.0 {
            self.pan = std::mem::take(&mut self.first.pan);
        } else if self.second.is_none() && self.first.pan != 0.0 {
            let per_unit = Field::Pan.scale().per_unit;
            let pan = clamp_pan(self.pan + std::mem::take(&mut self.first.pan));
            self.pan = (pan * per_unit).round() / per_unit;
        }
    }

    /// The file's fields, in file order (see the module doc).
    fn entries(&self) -> Vec<(&'static str, Value)> {
        let mut head = vec![
            ("freq", Value::Num(self.freq)),
            ("volume", Value::Num(self.volume)),
        ];
        // A dry instrument writes neither send.
        if self.reverb != 0.0 {
            head.push(("reverb", Value::Num(self.reverb)));
        }
        if self.delay_send != 0.0 {
            head.push(("delay_send", Value::Num(self.delay_send)));
        }
        // A centred instrument writes no pan.
        if self.pan != 0.0 {
            head.push(("pan", Value::Num(self.pan)));
        }
        if self.second.is_none() {
            let mut entries = self.first.source();
            entries.extend(head);
            entries.extend(self.first.rest());
            return entries;
        }
        let mut entries = head;
        let parts = self
            .parts()
            .map(|p| {
                let mut fields = p.source();
                fields.extend(p.rest());
                Value::Table(fields, Layout::Block)
            })
            .collect();
        entries.push(("parts", Value::List(parts, Layout::Block)));
        entries
    }
}

/// One word a speech part speaks: its hex digits, and the word file they
/// came from when the instrument links one (`require("words.<name>")`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Word {
    pub link: Option<String>,
    pub hex: String,
}

impl Word {
    /// The word's file name, or the start of its hex digits.
    pub(crate) fn label(&self) -> String {
        match &self.link {
            Some(name) => name.clone(),
            None => format!("{}...", &self.hex[..self.hex.len().min(8)]),
        }
    }
}

/// What harmonics picks on a part whose model uses it to choose among a
/// few things rather than to shape the sound: a chord on the chord models,
/// a word on a speech part that lists words. Its encoder steps from one
/// choice to the next, and each step stores the middle of the choice's
/// share of harmonics, still a number Plaits reads and a modulator sweeps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Choices {
    /// `synth.CHORDS`, `synth.STRING_MACHINE`, `synth.CHIPTUNE`: one of
    /// Plaits' chords.
    Chord,
    /// `synth.SPEECH` with `count` words: one of them.
    Word { count: usize },
}

impl Choices {
    /// How many choices there are.
    pub(crate) fn count(self) -> usize {
        match self {
            Choices::Chord => crate::plaits::CHORD_NAMES.len(),
            Choices::Word { count } => count,
        }
    }

    /// The choice a note plays at `harmonics`.
    pub(crate) fn index(self, harmonics: f32) -> usize {
        match self {
            Choices::Chord => crate::plaits::chord_at(harmonics),
            Choices::Word { count } => lpc_words::word_at(harmonics, count),
        }
    }

    /// The harmonics in the middle of choice `index`'s share.
    pub(crate) fn centre(self, index: usize) -> f32 {
        match self {
            Choices::Chord => crate::plaits::chord_centre(index),
            Choices::Word { count } => lpc_words::word_centre(index, count),
        }
    }

    /// Choice `index` as a sweep position, the choices spread evenly.
    pub(crate) fn to_n(self, index: usize) -> f32 {
        match self.count() {
            0 | 1 => 0.0,
            n => index as f32 / (n - 1) as f32,
        }
    }

    /// The choice at sweep position `n`.
    pub(crate) fn at_n(self, n: f32) -> usize {
        let last = self.count().saturating_sub(1);
        ((n.clamp(0.0, 1.0) * last as f32).round() as usize).min(last)
    }
}

/// Whether a resolved part's level holds while the note does: every level
/// envelope that can end it is ADSR.
pub(crate) fn holds_while_gated(part: &Part) -> bool {
    part.mods.iter().all(|m| match m.kind {
        ModKind::Envelope { shape, .. } => {
            m.dest != ModDest::Level || m.amount < 1.0 || shape == ModShape::Adsr
        }
        ModKind::Lfo { .. } => true,
    })
}

/// How long a resolved part takes to swell to its loudest, in ms: its
/// start offset, then the longest attack and hold of its level envelopes.
/// Not their decay: one that decays to a sustain of 0 has faded by then.
/// The test-only `measure` module's question, so test-only too.
#[cfg(test)]
pub(crate) fn swell_ms(part: &Part) -> f32 {
    let envelopes = part.mods.iter().filter_map(|m| match m.kind {
        ModKind::Envelope { env, .. } if m.dest == ModDest::Level => {
            Some(env.attack_ms + env.hold_ms)
        }
        _ => None,
    });
    part.delay_ms + envelopes.fold(0.0, f32::max)
}

/// Whether a resolved part rings out by itself: its model shapes its own
/// decay, or a low-pass gate closes on it.
pub(crate) fn rings_out(part: &Part) -> bool {
    part.model.shapes_own_decay() || part.tone.low_pass_gate.is_some()
}

/// Whether some part of `doc` holds while its note does and doesn't ring
/// out by itself: the part a note-off ends.
pub(crate) fn holds_a_part(doc: &InstrumentDoc) -> bool {
    let resolved = doc.to_opts().resolve(1, Bus::Sfx);
    resolved
        .parts
        .iter()
        .flatten()
        .any(|p| !rings_out(p) && holds_while_gated(p))
}

/// A modulator field's value on `m`, if it has that field: an amount
/// always, a rate on an LFO in Hz, times on an envelope.
fn mod_value(m: &ModSpec, field: Field) -> Option<f32> {
    match (field, m.kind) {
        (Field::ModAmount, _) => Some(m.amount),
        (
            Field::ModRate,
            ModKind::Lfo {
                rate: LfoRate::Hz(hz),
                ..
            },
        ) => Some(hz),
        (Field::ModAttack, ModKind::Envelope { env, .. }) => Some(env.attack_ms),
        (Field::ModHold, ModKind::Envelope { env, .. }) => Some(env.hold_ms),
        (Field::ModDecay, ModKind::Envelope { env, .. }) => Some(env.decay_ms),
        (Field::ModSustain, ModKind::Envelope { env, .. }) => Some(env.sustain),
        (Field::ModRelease, ModKind::Envelope { env, .. }) => Some(env.release_ms),
        _ => None,
    }
}

/// Sets a modulator field on `m`, if it has that field; an amount is
/// kept in its destination's range.
fn set_mod_value(m: &mut ModSpec, field: Field, v: f32) {
    match (field, &mut m.kind) {
        (Field::ModAmount, _) => {
            let (lo, hi) = m.dest.amount_range();
            m.amount = v.clamp(lo, hi);
        }
        (
            Field::ModRate,
            ModKind::Lfo {
                rate: LfoRate::Hz(hz),
                ..
            },
        ) => *hz = v,
        (Field::ModAttack, ModKind::Envelope { env, .. }) => env.attack_ms = v,
        (Field::ModHold, ModKind::Envelope { env, .. }) => env.hold_ms = v,
        (Field::ModDecay, ModKind::Envelope { env, .. }) => env.decay_ms = v,
        (Field::ModSustain, ModKind::Envelope { env, .. }) => env.sustain = v,
        (Field::ModRelease, ModKind::Envelope { env, .. }) => env.release_ms = v,
        _ => {}
    }
}

/// A modulator kind the editor offers: an envelope of a shape, or an LFO.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModChoice {
    Envelope(ModShape),
    Lfo,
}

impl ModChoice {
    /// Every choice, in the editor's order.
    pub(crate) const ALL: [ModChoice; 4] = [
        ModChoice::Envelope(ModShape::Ahd),
        ModChoice::Envelope(ModShape::Adsr),
        ModChoice::Envelope(ModShape::Drum),
        ModChoice::Lfo,
    ];

    /// The choice `m` is.
    pub(crate) fn of(m: &ModSpec) -> Self {
        match m.kind {
            ModKind::Envelope { shape, .. } => ModChoice::Envelope(shape),
            ModKind::Lfo { .. } => ModChoice::Lfo,
        }
    }

    /// A new modulator of this kind: an envelope aimed at the timbre, or
    /// an LFO's vibrato.
    fn new_modulator(self) -> ModSpec {
        match self {
            ModChoice::Envelope(shape) => {
                ModSpec::envelope(shape, EnvSpec::default_ahd(), ModDest::Timbre, 0.5)
            }
            ModChoice::Lfo => ModSpec::lfo(LfoShape::Sine, LfoRate::Hz(4.0), ModDest::Pitch, 0.5),
        }
    }

    /// `m` made this kind, keeping its aim, and an envelope's times when
    /// it stays an envelope.
    fn reshape(self, m: ModSpec) -> ModSpec {
        let kind = match (self, m.kind) {
            (ModChoice::Envelope(shape), ModKind::Envelope { shape: from, env }) => {
                let release_ms = reshaped_release(from, shape, env.release_ms);
                ModKind::Envelope {
                    shape,
                    env: EnvSpec { release_ms, ..env },
                }
            }
            (ModChoice::Envelope(shape), ModKind::Lfo { .. }) => ModKind::Envelope {
                shape,
                env: EnvSpec::default_ahd(),
            },
            (ModChoice::Lfo, ModKind::Lfo { shape, rate }) => ModKind::Lfo { shape, rate },
            (ModChoice::Lfo, ModKind::Envelope { .. }) => ModKind::Lfo {
                shape: LfoShape::Sine,
                rate: LfoRate::Hz(4.0),
            },
        };
        ModSpec { kind, ..m }
    }
}

impl PartDoc {
    /// What the part's harmonics picks, if its model picks with it.
    pub(crate) fn choices(&self) -> Option<Choices> {
        match self.model {
            Model::Chords | Model::StringMachine | Model::Chiptune => Some(Choices::Chord),
            Model::Speech => match &self.words {
                Some(words) if !words.is_empty() => Some(Choices::Word { count: words.len() }),
                _ => None,
            },
            _ => None,
        }
    }

    /// The name of the chord or word the part's harmonics picks, if its
    /// model picks with it: `m7`, or a word's file name.
    pub(crate) fn harmonics_choice(&self) -> Option<String> {
        let choices = self.choices()?;
        let i = choices.index(self.harmonics);
        Some(match choices {
            Choices::Chord => crate::plaits::CHORD_NAMES[i].to_string(),
            Choices::Word { .. } => self.words.as_ref()?.get(i)?.label(),
        })
    }

    /// The modulator in slot `slot`, when the part uses a `mods` list.
    pub(crate) fn modulator(&self, slot: usize) -> Option<&ModSpec> {
        self.mods.as_ref()?.iter().nth(slot)
    }

    /// The flat envelope and slide as the modulators they play as: the
    /// envelope aimed at the level, and the slide, if it moves, as a ramp
    /// aimed at the pitch.
    pub(super) fn flat_mods(&self) -> ModSlots {
        let env = EnvSpec {
            attack_ms: self.attack,
            hold_ms: self.hold,
            decay_ms: self.decay,
            sustain: self.sustain,
            release_ms: self.release,
        };
        ModSlots::flat(self.shape, env, self.slide, self.slide_ms)
    }

    /// Gives the part `mods` in place of its flat envelope and slide, whose
    /// fields then hold what the reader takes beside a `mods` list.
    pub(super) fn set_mods(&mut self, mods: ModSlots) {
        let unset = EnvSpec::default_ahd();
        self.mods = Some(mods);
        self.default_envelope = false;
        self.shape = ModShape::Ahd;
        self.attack = unset.attack_ms;
        self.hold = unset.hold_ms;
        self.decay = unset.decay_ms;
        self.sustain = unset.sustain;
        self.release = unset.release_ms;
        self.slide = 0.0;
        self.slide_ms = unset.decay_ms;
    }
}

impl PartDoc {
    /// The part the reader plays for `{ sample = "<stem>" }` alone: the
    /// sample at full level while held, with no envelope, filter or gate.
    pub(crate) fn bare_sample(stem: &str) -> Self {
        let o = PartOpts {
            // Only past `MAX_SAMPLE_NAMES` stems does this fail; the part
            // still names its sample below.
            sample: crate::sample::SampleName::intern(stem).ok(),
            ..PartOpts::default()
        };
        PartDoc {
            sample: Some(stem.to_string()),
            default_envelope: true,
            ..PartDoc::from_opts(o, o.resolve())
        }
    }

    /// A part as the reader read it (`o`) and resolved it (`r`).
    fn from_opts(o: PartOpts, r: Part) -> Self {
        let (shape, env) = o.envelope();
        let model = r.model.model;
        let controls = o.model_settings(model);
        let gate = o.gate_settings();
        let sample = o.sample_controls.resolve();
        PartDoc {
            model,
            sample: o.sample.map(|name| name.stem().to_string()),
            play_mode: sample.play_mode,
            start: sample.start,
            loop_start: sample.loop_start,
            length: sample.length,
            slices: sample.slices,
            // As written: the note-on rounds it to a `Fraction`.
            degrade: crate::plaits::unit(o.degrade.unwrap_or(0.0)),
            harmonics: controls.harmonics,
            timbre: controls.timbre,
            morph: controls.morph,
            dx7: controls.dx7,
            // The reader keeps only the registered words; `load` fills in
            // what the file wrote.
            words: None,
            transpose: r.transpose,
            detune: r.detune_cents,
            pin: r.pin_hz,
            delay: r.delay_ms,
            filter: r.tone.filter,
            cutoff: r.tone.cutoff,
            resonance: r.tone.resonance,
            amp: r.tone.amp,
            pan: r.pan,
            aux: r.tone.aux,
            low_pass_gate: o.low_pass_gate.unwrap_or(false),
            gate_decay: gate.decay,
            gate_color: gate.colour,
            shape,
            attack: env.attack_ms,
            hold: env.hold_ms,
            decay: env.decay_ms,
            sustain: env.sustain,
            release: env.release_ms,
            slide: o.slide_semitones.unwrap_or(0.0),
            slide_ms: r.slide_ms,
            mods: o.mods,
            default_envelope: o.self_shaped(),
        }
    }

    /// Whether the part plays the self-shaped default envelope as saved:
    /// the file gave it none and something other than an envelope shapes
    /// its level.
    pub(super) fn plays_default_envelope(&self) -> bool {
        let shapes_own = crate::audio_engine::part_shapes_own_decay(
            self.sample.is_some(),
            self.model,
            self.words.is_some(),
        );
        self.default_envelope && self.mods.is_none() && (shapes_own || self.low_pass_gate)
    }

    /// The destinations its modulators can aim at, in `synth` constant
    /// order: a sample part's stretch but no model controls or aux, a
    /// model part the other way round, and whatever one of its
    /// modulators already aims at.
    pub(crate) fn mod_dests(&self) -> Vec<ModDest> {
        let aimed = |d: ModDest| self.mods.is_some_and(|m| m.iter().any(|m| m.dest == d));
        ModDest::LUA_CONSTS
            .iter()
            .map(|(_, _, d)| *d)
            .filter(|&d| d.moves(self.sample.is_some()) || aimed(d))
            .collect()
    }

    /// Sets the flat envelope's shape: the part now has an envelope of its
    /// own.
    pub(crate) fn set_shape(&mut self, shape: ModShape) {
        self.release = reshaped_release(self.shape, shape, self.release);
        self.shape = shape;
        self.default_envelope = false;
    }

    /// The fields naming what the part plays.
    fn source(&self) -> Vec<(&'static str, Value)> {
        if let Some(stem) = &self.sample {
            let unset = SampleControls::DEFAULT;
            let mut fields = vec![("sample", Value::Str(stem.clone()))];
            if self.play_mode != unset.play_mode {
                fields.push((
                    "play_mode",
                    named_constant(PlayMode::LUA_CONSTS, self.play_mode),
                ));
            }
            let mut num = |key, v: f32, unset: f32| {
                if v != unset {
                    fields.push((key, Value::Num(v)));
                }
            };
            num("start", self.start, unset.start);
            num("loop_start", self.loop_start, unset.loop_start);
            num("length", self.length, unset.length);
            num("slices", f32::from(self.slices), f32::from(unset.slices));
            // Every part has a degrade; a sample part's sits with its
            // sample controls, where files have always had it.
            num("degrade", self.degrade, 0.0);
            return fields;
        }
        let model = self.model;
        let mut fields = vec![
            ("model", id_constant(Model::LUA_CONSTS, model as i32)),
            ("harmonics", Value::Num(self.harmonics)),
            ("timbre", Value::Num(self.timbre)),
            ("morph", Value::Num(self.morph)),
        ];
        if model == Model::SixOp {
            fields.push(("dx7", Value::Str(dx7::option_text(self.dx7))));
        }
        if let (Model::Speech, Some(words)) = (model, &self.words) {
            let words = words.iter().cloned().map(Value::Word).collect();
            fields.push(("words", Value::List(words, Layout::Inline)));
        }
        fields
    }

    /// The fields after the source: placement, tone, level and pitch.
    fn rest(&self) -> Vec<(&'static str, Value)> {
        let mut fields = Vec::new();
        let mut num = |key, v: f32| fields.push((key, Value::Num(v)));
        if self.transpose != 0.0 {
            num("transpose", self.transpose);
        }
        if self.detune != 0.0 {
            num("detune", self.detune);
        }
        if let Some(hz) = self.pin {
            num("pin", hz);
        }
        if self.delay != 0.0 {
            num("delay", self.delay);
        }
        if let Some(filter) = self.filter {
            fields.push(("filter", id_constant(FilterType::LUA_CONSTS, filter as i32)));
            fields.push(("cutoff", Value::Num(self.cutoff)));
            fields.push(("resonance", Value::Num(self.resonance)));
        }
        fields.push(("amp", Value::Num(self.amp)));
        if self.pan != 0.0 {
            fields.push(("pan", Value::Num(self.pan)));
        }
        if self.sample.is_none() {
            fields.push(("aux", Value::Num(self.aux)));
            if self.degrade != 0.0 {
                fields.push(("degrade", Value::Num(self.degrade)));
            }
        }
        if self.low_pass_gate {
            fields.push(("low_pass_gate", Value::Bool(true)));
            fields.push(("gate_decay", Value::Num(self.gate_decay)));
            fields.push(("gate_color", Value::Num(self.gate_color)));
        }
        match &self.mods {
            Some(mods) => {
                let list = mods.iter().map(mod_entry).collect();
                fields.push(("mods", Value::List(list, Layout::Block)));
            }
            None => {
                let env = EnvSpec {
                    attack_ms: self.attack,
                    hold_ms: self.hold,
                    decay_ms: self.decay,
                    sustain: self.sustain,
                    release_ms: self.release,
                };
                if !self.plays_default_envelope() {
                    fields.extend(envelope_fields(self.shape, env, ModDest::Level));
                }
                if self.slide != 0.0 {
                    fields.push(("slide", Value::Num(self.slide)));
                }
            }
        }
        if self.slides() || self.slide_ms != self.default_slide_ms() {
            fields.push(("slide_ms", Value::Num(self.slide_ms)));
        }
        fields
    }

    /// Whether the flat slide moves the pitch.
    fn slides(&self) -> bool {
        self.mods.is_none() && self.slide != 0.0
    }

    /// The `slide_ms` the reader takes when the saved part leaves it out.
    fn default_slide_ms(&self) -> f32 {
        if self.mods.is_some() || self.plays_default_envelope() {
            EnvSpec::default_ahd().decay_ms
        } else {
            self.decay
        }
    }
}

/// The release an envelope of shape `from` keeps as it becomes `to`: the
/// editor shows a release only for ADSR, so leaving ADSR drops it for the
/// default rather than leave one that is heard but not shown.
fn reshaped_release(from: ModShape, to: ModShape, release_ms: f32) -> f32 {
    if from == ModShape::Adsr && to != ModShape::Adsr {
        EnvSpec::default_ahd().release_ms
    } else {
        release_ms
    }
}

/// An envelope's `shape` and times, aimed at `dest`, as the file writes
/// them: `hold` for ADSR only when not zero, `sustain` for ADSR only, and
/// `release` for ADSR and, as a note-off fades every level envelope, for
/// another shape aimed at the level when it isn't the reader's default.
fn envelope_fields(shape: ModShape, env: EnvSpec, dest: ModDest) -> Vec<(&'static str, Value)> {
    let adsr = shape == ModShape::Adsr;
    let (name, value) = shape.lua_const();
    let mut fields = vec![
        ("shape", const_value(name, value)),
        ("attack", Value::Num(env.attack_ms)),
    ];
    if !adsr || env.hold_ms != 0.0 {
        fields.push(("hold", Value::Num(env.hold_ms)));
    }
    fields.push(("decay", Value::Num(env.decay_ms)));
    if adsr {
        fields.push(("sustain", Value::Num(env.sustain)));
    }
    let released = dest == ModDest::Level && env.release_ms != EnvSpec::default_ahd().release_ms;
    if adsr || released {
        fields.push(("release", Value::Num(env.release_ms)));
    }
    fields
}

/// One `mods` entry, on one line.
fn mod_entry(m: &ModSpec) -> Value {
    let aim = [
        ("dest", named_constant(ModDest::LUA_CONSTS, m.dest)),
        ("amount", Value::Num(m.amount)),
    ];
    let fields = match m.kind {
        ModKind::Envelope { shape, env } => {
            let mut times = envelope_fields(shape, env, m.dest);
            let shape = times.remove(0);
            let mut fields = vec![shape];
            fields.extend(aim);
            fields.extend(times);
            fields
        }
        ModKind::Lfo { shape, rate } => {
            let mut fields = vec![("lfo", named_constant(LfoShape::LUA_CONSTS, shape))];
            fields.push(match rate {
                LfoRate::Hz(hz) => ("rate", Value::Num(hz)),
                LfoRate::Beats(beats) => {
                    let (name, value, _) = LFO_SYNC_CONSTS
                        .iter()
                        .find(|(_, _, b)| *b == beats)
                        .expect("a synced LFO's beats come from a sync constant");
                    ("sync", const_value(name, *value))
                }
            });
            fields.extend(aim);
            fields
        }
    };
    Value::Table(fields, Layout::Inline)
}

/// A value an instrument file holds.
#[derive(Debug, Clone, PartialEq)]
enum Value {
    Num(f32),
    /// A `synth.<name>` constant and its value.
    Const(&'static str, i32),
    Bool(bool),
    Str(String),
    /// A word: `require("words.<name>")` when linked, else its hex digits.
    Word(Word),
    List(Vec<Value>, Layout),
    Table(Vec<(&'static str, Value)>, Layout),
}

/// How a table is written: one entry a line, or all on one line.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Layout {
    Block,
    Inline,
}

fn const_value(name: &'static str, value: i32) -> Value {
    Value::Const(name, value)
}

/// The constant in `consts` for `v`.
fn named_constant<T: PartialEq + Copy>(consts: &'static [(&'static str, i32, T)], v: T) -> Value {
    let (name, value, _) = consts
        .iter()
        .find(|(_, _, c)| *c == v)
        .expect("every variant has a constant");
    const_value(name, *value)
}

/// The constant in `consts` whose value is `id`.
fn id_constant(consts: &'static [(&'static str, i32)], id: i32) -> Value {
    let (name, value) = consts
        .iter()
        .find(|(_, v)| *v == id)
        .expect("every variant has a constant");
    const_value(name, *value)
}

impl Value {
    /// The value as Lua source, a block table's lines indented past
    /// `indent`.
    fn write(&self, out: &mut String, indent: usize) {
        match self {
            Value::Num(v) if *v == FOREVER.1 => out.push_str(&format!("synth.{}", FOREVER.0)),
            Value::Num(v) => out.push_str(&format_number(*v)),
            Value::Const(name, _) => out.push_str(&format!("synth.{name}")),
            Value::Bool(b) => out.push_str(&b.to_string()),
            Value::Str(s) => out.push_str(&format!("{s:?}")),
            Value::Word(Word {
                link: Some(name), ..
            }) => out.push_str(&format!("require(\"words.{name}\")")),
            Value::Word(Word { hex, .. }) => out.push_str(&format!("{hex:?}")),
            Value::List(items, layout) => {
                let items: Vec<(Option<&str>, &Value)> = items.iter().map(|v| (None, v)).collect();
                write_table(out, &items, *layout, indent);
            }
            Value::Table(fields, layout) => {
                let fields: Vec<(Option<&str>, &Value)> =
                    fields.iter().map(|(k, v)| (Some(*k), v)).collect();
                write_table(out, &fields, *layout, indent);
            }
        }
    }

    /// The value as a Lua value in `lua`.
    fn to_lua(&self, lua: &mlua::Lua) -> mlua::Result<mlua::Value> {
        Ok(match self {
            Value::Num(v) => mlua::Value::Number(f64::from(*v)),
            Value::Const(_, v) => mlua::Value::Integer((*v).into()),
            Value::Bool(b) => mlua::Value::Boolean(*b),
            Value::Str(s) => mlua::Value::String(lua.create_string(s)?),
            Value::Word(word) => mlua::Value::String(lua.create_string(&word.hex)?),
            Value::List(items, _) => {
                let t = lua.create_table()?;
                for item in items {
                    t.raw_push(item.to_lua(lua)?)?;
                }
                mlua::Value::Table(t)
            }
            Value::Table(fields, _) => {
                let t = lua.create_table()?;
                for (key, value) in fields {
                    t.raw_set(*key, value.to_lua(lua)?)?;
                }
                mlua::Value::Table(t)
            }
        })
    }
}

/// A table's entries as Lua source: `key = value` or, without a key, the
/// value alone.
fn write_table(
    out: &mut String,
    entries: &[(Option<&str>, &Value)],
    layout: Layout,
    indent: usize,
) {
    let entry = |out: &mut String, key: Option<&str>, value: &Value, indent| {
        if let Some(key) = key {
            out.push_str(key);
            out.push_str(" = ");
        }
        value.write(out, indent);
    };
    match layout {
        Layout::Inline => {
            out.push_str("{ ");
            for (i, (key, value)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                entry(out, *key, value, indent);
            }
            out.push_str(" }");
        }
        Layout::Block => {
            out.push_str("{\n");
            let pad = " ".repeat(indent + 2);
            for (key, value) in entries {
                out.push_str(&pad);
                entry(out, *key, value, indent + 2);
                out.push_str(",\n");
            }
            out.push_str(&" ".repeat(indent));
            out.push('}');
        }
    }
}

thread_local! {
    /// Where the editor builds options tables. Lives as long as the thread,
    /// so a note-on costs a small table, not a Lua state.
    static OPTS_LUA: mlua::Lua = mlua::Lua::new();
}

/// The options a `synth.sfx` table holding `model`, `shape` and `fields`
/// means, read by the session's own reader ([`InstrumentOpts::from_lua_table`])
/// so the editor and the game can't disagree about an instrument.
fn read_opts(
    model: Option<Model>,
    shape: Option<ModShape>,
    fields: &[(Field, f32)],
) -> InstrumentOpts {
    OPTS_LUA.with(|lua| {
        let read = || -> mlua::Result<InstrumentOpts> {
            let t = lua.create_table()?;
            if let Some(model) = model {
                t.set("model", model as i32)?;
            }
            if let Some(shape) = shape {
                t.set("shape", shape.lua_const().1)?;
            }
            for (field, value) in fields {
                t.set(field.key(), *value)?;
            }
            InstrumentOpts::from_lua_table(&t)
        };
        read().expect("a table of numbers reads as options")
    })
}

/// What an instrument file's key may hold.
#[derive(Debug, Clone, Copy)]
enum Kind {
    Number,
    /// A `synth.*` constant: whether a value is one of this kind, and what
    /// the kind is called.
    Constant(fn(i32) -> bool, &'static str),
    Flag,
    Text,
    /// `parts`: a list of part tables.
    Parts,
    /// `mods`: a list of modulator tables.
    Mods,
    /// `words`: a list of words, each a word file's link or hex digits.
    Words,
}

/// The kind of a part's key.
fn part_key(key: &str) -> Option<Kind> {
    use Kind::*;
    Some(match key {
        "model" => Constant(|v| Model::from_i32(v).is_some(), "model"),
        "filter" => Constant(|v| FilterType::from_i32(v).is_some(), "filter type"),
        "shape" => Constant(|v| ModShape::from_lua_value(v).is_some(), "shape"),
        "play_mode" => Constant(|v| PlayMode::from_lua_value(v).is_some(), "play mode"),
        "low_pass_gate" => Flag,
        "dx7" | "sample" => Text,
        "mods" => Mods,
        "words" => Words,
        "harmonics" | "timbre" | "morph" | "transpose" | "detune" | "pin" | "delay" | "cutoff"
        | "resonance" | "amp" | "pan" | "aux" | "gate_decay" | "gate_color" | "attack" | "hold"
        | "decay" | "sustain" | "release" | "slide" | "slide_ms" | "start" | "loop_start"
        | "length" | "slices" | "degrade" => Number,
        _ => return None,
    })
}

/// The kind of a key beside `parts`.
fn instrument_key(key: &str) -> Option<Kind> {
    match key {
        "freq" | "volume" | "reverb" | "delay_send" | "pan" => Some(Kind::Number),
        "parts" => Some(Kind::Parts),
        _ => None,
    }
}

/// The kind of a modulator's key.
fn mod_key(key: &str) -> Option<Kind> {
    use Kind::*;
    Some(match key {
        "shape" => Constant(|v| ModShape::from_lua_value(v).is_some(), "shape"),
        "lfo" => Constant(|v| LfoShape::from_lua_value(v).is_some(), "LFO shape"),
        "sync" => Constant(|v| lfo_sync_beats(v).is_some(), "sync division"),
        "dest" => Constant(|v| ModDest::from_lua_value(v).is_some(), "modulator dest"),
        "amount" | "rate" | "attack" | "hold" | "decay" | "sustain" | "release" => Number,
        _ => return None,
    })
}

/// Reads an instrument file's text into a document, or the reason it
/// opens read-only. A file that links word files can't be read this way:
/// see [`load_in`].
#[cfg(test)]
pub(crate) fn load(text: &str) -> Result<InstrumentDoc, String> {
    load_in(text, None)
}

/// Reads an instrument file's text into a document, or the reason it
/// opens read-only, reading the word files it links from `project`'s
/// `words/` folder.
pub(crate) fn load_in(text: &str, project: Option<&Path>) -> Result<InstrumentDoc, String> {
    let data = restricted_loader::read(text)?;
    let Data::Table(entries) = data else {
        return Err("it doesn't return a table".into());
    };
    let parts = entries.iter().any(|(k, _)| k.is_key("parts"));
    let mut cx = LoadCx {
        project,
        part: 0,
        words: Vec::new(),
    };
    OPTS_LUA.with(|lua| {
        let table = if parts {
            lua_table(lua, &mut cx, entries, "", &instrument_key, &|key| {
                if key == "slide_ms" {
                    crate::audio_engine::STEP_SLIDE_MS_RETIRED.to_string()
                } else if part_key(key).is_some() {
                    format!("`{key}` belongs in a part beside `parts`")
                } else {
                    format!("`{key}` isn't an instrument field")
                }
            })?
        } else {
            lua_table(
                lua,
                &mut cx,
                entries,
                "",
                &|key| match key {
                    "freq" | "volume" | "reverb" | "delay_send" | "pan" => Some(Kind::Number),
                    _ => part_key(key),
                },
                &|key| format!("`{key}` isn't an instrument field"),
            )?
        };
        let opts = InstrumentOpts::from_lua_table(&table).map_err(reader_error)?;
        let mut doc = InstrumentDoc::from_opts(opts);
        for (part, words) in cx.words {
            let part = match part {
                1 => doc.second.as_mut().expect("a second part"),
                _ => &mut doc.first,
            };
            part.words = Some(words);
        }
        Ok(doc)
    })
}

/// Why the game's options reader refused a table: its own message, bare.
pub(crate) fn reader_error(e: mlua::Error) -> String {
    match e {
        mlua::Error::RuntimeError(reason) => reason,
        other => other.to_string(),
    }
}

/// What [`load_in`] reads beside the file: the project its word links
/// point into, the part being read (0 or 1), and the words each part
/// lists, by part.
struct LoadCx<'a> {
    project: Option<&'a Path>,
    part: usize,
    words: Vec<(usize, Vec<Word>)>,
}

impl LoadCx<'_> {
    /// The hex digits of the word file `words/<name>.lua`.
    fn word_file(&self, name: &str) -> Result<String, String> {
        let Some(project) = self.project else {
            return Err(format!("it links word `{name}` outside a project"));
        };
        word_file(project, name).map(|word| word.hex)
    }
}

/// The word file `words/<name>.lua` of `project`, as a speech part links
/// it, or why it can't be read.
pub(crate) fn word_file(project: &Path, name: &str) -> Result<Word, String> {
    let path = project.join("words").join(format!("{name}.lua"));
    let text = std::fs::read_to_string(path).map_err(|_| format!("word `{name}` is missing"))?;
    let hex = restricted_loader::read_word(&text).map_err(|e| format!("word `{name}`: {e}"))?;
    Ok(Word {
        link: Some(name.to_string()),
        hex,
    })
}

/// The word files an instrument file's `text` links
/// (`require("words.<name>")`) in `project`'s `words/` folder; none
/// outside a project or when the text isn't plain data.
pub(crate) fn linked_word_files(text: &str, project: Option<&Path>) -> Vec<std::path::PathBuf> {
    fn walk(data: &Data, names: &mut Vec<String>) {
        match data {
            Data::WordLink(name) => names.push(name.clone()),
            Data::Table(entries) => {
                for (k, v) in entries {
                    walk(k, names);
                    walk(v, names);
                }
            }
            _ => {}
        }
    }
    let (Some(project), Ok(data)) = (project, restricted_loader::read(text)) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    walk(&data, &mut names);
    names.sort();
    names.dedup();
    names
        .into_iter()
        .map(|name| project.join("words").join(format!("{name}.lua")))
        .collect()
}

/// The names of the word files in `project`'s `words/` folder, sorted:
/// what a speech part can link.
pub(crate) fn project_words(project: Option<&Path>) -> Vec<String> {
    let Some(entries) = project.and_then(|p| std::fs::read_dir(p.join("words")).ok()) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let lua = path.extension().is_some_and(|x| x == "lua");
            lua.then(|| path.file_stem()?.to_str().map(str::to_string))
                .flatten()
        })
        .collect();
    names.sort();
    names
}

/// The Lua table a file's table means, each key checked against `kind_of`
/// (`unknown` says why a key isn't allowed); `at` places a reason
/// (`"part 2: "`).
fn lua_table(
    lua: &mlua::Lua,
    cx: &mut LoadCx,
    entries: Vec<(Data, Data)>,
    at: &str,
    kind_of: &dyn Fn(&str) -> Option<Kind>,
    unknown: &dyn Fn(&str) -> String,
) -> Result<mlua::Table, String> {
    let lua_err = |e: mlua::Error| e.to_string();
    let table = lua.create_table().map_err(lua_err)?;
    for (key, value) in entries {
        let Data::Str(key) = key else {
            return Err(format!(
                "{at}it has a {} key; an instrument only has named fields",
                kind(&key)
            ));
        };
        let Some(k) = kind_of(&key) else {
            if matches!(key.as_str(), "wave" | "param") {
                return Err(format!(
                    "{at}`{key}` belongs to the waveforms instruments replaced; {}",
                    crate::audio_engine::MIGRATE_HINT
                ));
            }
            return Err(format!("{at}{}", unknown(&key)));
        };
        let value = match k {
            Kind::Number => {
                let v = number(&key, &value).map_err(|e| format!("{at}{e}"))?;
                mlua::Value::Number(f64::from(v))
            }
            Kind::Constant(valid, what) => {
                let v = constant(&key, &value).map_err(|e| format!("{at}{e}"))?;
                if !valid(v) {
                    return Err(format!("{at}`{key} = {v}` isn't a synth {what}"));
                }
                mlua::Value::Integer(v.into())
            }
            Kind::Flag => match value {
                Data::Bool(b) => mlua::Value::Boolean(b),
                other => {
                    return Err(format!("{at}`{key}` is a {}, not a boolean", kind(&other)));
                }
            },
            Kind::Text => match value {
                Data::Str(s) => mlua::Value::String(lua.create_string(&s).map_err(lua_err)?),
                other => {
                    return Err(format!("{at}`{key}` is a {}, not a string", kind(&other)));
                }
            },
            Kind::Words => {
                let not_a_list = || {
                    format!("{at}`words` must be a list of require(\"words.<name>\") or hex digits")
                };
                let Data::Table(items) = value else {
                    return Err(not_a_list());
                };
                let list = lua.create_table().map_err(lua_err)?;
                let mut words = Vec::new();
                for (i, (k, v)) in items.into_iter().enumerate() {
                    let word = match (k, v) {
                        (Data::Int(n), Data::Str(hex)) if n == i as i64 + 1 => {
                            Word { link: None, hex }
                        }
                        (Data::Int(n), Data::WordLink(name)) if n == i as i64 + 1 => {
                            let hex = cx.word_file(&name).map_err(|e| format!("{at}{e}"))?;
                            Word {
                                link: Some(name),
                                hex,
                            }
                        }
                        _ => return Err(not_a_list()),
                    };
                    list.raw_push(word.hex.as_str()).map_err(lua_err)?;
                    words.push(word);
                }
                cx.words.push((cx.part, words));
                mlua::Value::Table(list)
            }
            Kind::Parts => {
                let list = lua.create_table().map_err(lua_err)?;
                for (i, part) in list_of_tables(&key, value)?.into_iter().enumerate() {
                    let at = format!("part {}: ", i + 1);
                    cx.part = i;
                    let part = lua_table(lua, cx, part, &at, &part_key, &|key| {
                        format!("`{key}` isn't a part field")
                    })?;
                    list.raw_push(part).map_err(lua_err)?;
                }
                mlua::Value::Table(list)
            }
            Kind::Mods => {
                let list = lua.create_table().map_err(lua_err)?;
                for (i, m) in list_of_tables(&key, value)
                    .map_err(|e| format!("{at}{e}"))?
                    .into_iter()
                    .enumerate()
                {
                    let at = format!("{at}modulator {}: ", i + 1);
                    let m = lua_table(lua, cx, m, &at, &mod_key, &|key| {
                        format!("`{key}` isn't a modulator field")
                    })?;
                    list.raw_push(m).map_err(lua_err)?;
                }
                mlua::Value::Table(list)
            }
        };
        table.raw_set(key, value).map_err(lua_err)?;
    }
    Ok(table)
}

/// The tables listed at `key`, in order.
fn list_of_tables(key: &str, value: Data) -> Result<Vec<Vec<(Data, Data)>>, String> {
    let not_a_list = || format!("`{key}` must be a list of tables");
    let Data::Table(entries) = value else {
        return Err(not_a_list());
    };
    entries
        .into_iter()
        .enumerate()
        .map(|(i, (k, v))| match (k, v) {
            (Data::Int(n), Data::Table(t)) if n == i as i64 + 1 => Ok(t),
            _ => Err(not_a_list()),
        })
        .collect()
}

/// The file text for a document.
pub(crate) fn save(doc: &InstrumentDoc) -> String {
    let mut out = String::from(HEADER);
    out.push_str("return ");
    Value::Table(doc.entries(), Layout::Block).write(&mut out, 0);
    out.push('\n');
    out
}

/// A number as Lua source: the shortest text that reads back as the same
/// `f32`, with no `.0` on whole numbers.
pub(crate) fn format_number(v: f32) -> String {
    let v = if v == 0.0 { 0.0 } else { v }; // no "-0"
    format!("{v}")
}

fn kind(data: &Data) -> &'static str {
    match data {
        Data::Bool(_) => "boolean",
        Data::Int(_) | Data::Num(_) => "number",
        Data::Str(_) => "string",
        Data::Table(_) => "table",
        Data::InstrumentLink(_) => "patch link",
        Data::WordLink(_) => "word link",
    }
}

fn number(key: &str, value: &Data) -> Result<f32, String> {
    let Some(v) = value.float() else {
        return Err(format!("`{key}` is a {}, not a number", kind(value)));
    };
    // A hold may be endless (`synth.FOREVER`).
    let forever = key == "hold" && v == f64::INFINITY;
    if !v.is_finite() && !forever {
        return Err(format!("`{key}` isn't a finite number"));
    }
    Ok(v as f32)
}

/// A `synth.*` constant's integer value.
fn constant(key: &str, value: &Data) -> Result<i32, String> {
    let v = number(key, value)?;
    if v.fract() != 0.0 {
        return Err(format!("`{key} = {v}` isn't a synth constant"));
    }
    Ok(v as i32)
}

/// One edit to a [`Document`]. A gesture (a mouse press to its release)
/// is the commands between [`Command::Begin`] and [`Command::End`]; any
/// other command is a gesture on its own. Undo takes back one gesture.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Command {
    /// A gesture starts (mouse press).
    Begin,
    /// The gesture ends (mouse release).
    End,
    /// Sets a field to a value, kept in the field's limits.
    Set(Field, f32),
    /// Sets a field back to what the reader plays when the file leaves it
    /// out: a pin to the instrument's pitch, a modulator's field to a
    /// `mods` entry's default.
    Reset(Field),
    /// Turns a field's encoder by `travel` of its sweep (see
    /// [`geometry`]), finer when `fine`, snapped when `snap`. A `tick`
    /// (wheel or arrow) moves [`Choices`] one choice, fine or not.
    Turn {
        field: Field,
        travel: f32,
        fine: bool,
        snap: bool,
        tick: bool,
    },
    /// Makes the selected part play a Plaits model, with the model's
    /// model init ([`model_init`](super::model_init)): its controls, aux
    /// mix, low-pass gate and modulators, and for `synth.SIX_OP` a shipped
    /// DX7 voice. Placement, filter, amp, pan, degrade and the other part
    /// stay.
    SetModel(Model),
    /// Makes the selected part play the sample `sfx/<stem>.wav` in place
    /// of a model ([`model_init::apply_sample`](super::model_init::apply_sample)):
    /// from a model it starts as a bare sample part, keeping placement,
    /// filter, amp, pan, degrade and the other part; from another sample only the
    /// sample changes.
    SetSample(String),
    /// The DX7 voice the selected part plays when its model is
    /// `synth.SIX_OP`.
    SetDx7(dx7::Dx7VoiceId),
    /// Adds a word to the end of the selected part's `words` (a speech
    /// part speaks them), up to [`MAX_WORDS`].
    AddWord(Word),
    /// Removes the selected part's word `i`; with none left, the part
    /// speaks its vowels again.
    RemoveWord(usize),
    /// The selected part's filter, or none.
    SetFilter(Option<FilterType>),
    /// Turns the selected part's low-pass gate on or off.
    SetLowPassGate(bool),
    /// Pins the selected part to the instrument's pitch, or unpins it.
    SetPinned(bool),
    /// The shape of the selected part's flat envelope.
    SetShape(ModShape),
    /// The selected sample part's **play mode**.
    SetPlayMode(PlayMode),
    /// Replaces the whole instrument with a factory preset's, locks or not.
    FactoryPreset(FactoryPreset),
    /// Sets every unlocked field, the model and the envelope shape, to a
    /// random value drawn from this seed.
    Randomize(u32),
    /// Nudges every unlocked numeric field a little along its sweep, by
    /// amounts drawn from this seed. Model and shape stay.
    Mutate(u32),
    /// Locks or unlocks a field against Randomize and Mutate. Not a patch
    /// edit: nothing to undo.
    ToggleLock(Lock),
    /// Adds a second part, a plain `synth.VA` one, and selects it. An
    /// instrument has two parts at most.
    AddPart,
    /// Replaces the selected part with this one, a part copied earlier; an
    /// instrument of one part gets it as its second, selected.
    PastePart(Box<PartDoc>),
    /// Removes the selected part; an instrument keeps its last one, whose
    /// pan becomes the instrument's.
    RemovePart,
    /// Switches the selected part between its flat envelope and slide and
    /// a `mods` list; switching on starts the list with the modulators
    /// the flat fields play as.
    UseMods(bool),
    /// Adds a modulator to the selected part (switching it to a `mods`
    /// list) and selects it. A part has four at most.
    AddMod(ModChoice),
    /// Removes the selected modulator; the ones after it move up.
    RemoveMod,
    /// Makes the selected modulator another kind, keeping its aim.
    SetModKind(ModChoice),
    /// Aims the selected modulator elsewhere, its amount kept in the new
    /// destination's range.
    SetModDest(ModDest),
    /// The selected LFO's shape.
    SetLfoShape(LfoShape),
    /// The selected LFO's rate: Hz, or synced beats.
    SetLfoRate(LfoRate),
    /// Points modulator edits at slot `0` to `3` of the selected part.
    /// Not an instrument edit: nothing to undo.
    SelectMod(usize),
    /// Points part edits at part `0` or `1`. Not an instrument edit:
    /// nothing to undo. A part the instrument lacks is ignored.
    SelectPart(usize),
    /// Takes back the last gesture.
    Undo,
    /// Back to the patch as the file held it when opened.
    Revert,
}

/// What a lock keeps Randomize and Mutate off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lock {
    /// The selected part's model.
    Model,
    /// The envelope shape (Mutate never changes it anyway).
    Shape,
    Field(Field),
}

/// A patch being edited: the [`InstrumentDoc`] plus its undo history, the
/// state "revert to saved" goes back to, and the locked fields.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Document {
    patch: InstrumentDoc,
    opened: InstrumentDoc,
    undo: Vec<InstrumentDoc>,
    gesture: Option<Gesture>,
    locks: Vec<Lock>,
    at: At,
}

/// The gesture in progress: the patch before it, and the unsnapped
/// sweep position of the field being turned, so a slow snapped drag keeps
/// moving.
#[derive(Debug, Clone, PartialEq)]
struct Gesture {
    before: InstrumentDoc,
    turning: Option<(Field, f32)>,
}

impl Document {
    /// Opens `patch` for editing; "revert to saved" goes back to it.
    pub(crate) fn new(patch: InstrumentDoc) -> Self {
        Document {
            patch: patch.clone(),
            opened: patch,
            undo: Vec::new(),
            gesture: None,
            locks: Vec::new(),
            at: At::default(),
        }
    }

    /// Whether Randomize and Mutate skip `lock`.
    pub(crate) fn is_locked(&self, lock: Lock) -> bool {
        self.locks.contains(&lock)
    }

    pub(crate) fn patch(&self) -> &InstrumentDoc {
        &self.patch
    }

    /// Whether the selected part lists fewer words than it can
    /// ([`Command::AddWord`] adds none to a full one).
    pub(crate) fn takes_a_word(&self) -> bool {
        let words = &self.patch.part(self.at().part).words;
        words.as_ref().map_or(0, Vec::len) < MAX_WORDS
    }

    /// The part (and modulator slot) part edits go to, always one the
    /// instrument has.
    pub(crate) fn at(&self) -> At {
        let part = self.at.part.min(self.patch.part_count() - 1);
        let mods = self.patch.part(part).mods.map_or(0, |m| m.count());
        At {
            part,
            slot: self.at.slot.min(mods.saturating_sub(1)),
        }
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether a gesture is open (between `Begin` and `End`).
    pub(crate) fn in_gesture(&self) -> bool {
        self.gesture.is_some()
    }

    /// Whether the patch differs from the file as opened.
    pub(crate) fn is_changed(&self) -> bool {
        self.patch != self.opened
    }

    fn end_gesture(&mut self) {
        if let Some(g) = self.gesture.take()
            && g.before != self.patch
        {
            self.undo.push(g.before);
        }
    }
}

/// Instrument files, as [`editor_file`](super::editor_file) handles them. A new
/// file is a copy of the factory preset `factory_preset`'s file, named
/// after it (`fx_coin_1`).
pub(crate) struct InstrumentKind {
    pub factory_preset: FactoryPreset,
    /// The project root, whose `words/` folder the files' word links
    /// point into.
    pub project: Option<std::path::PathBuf>,
}

impl super::editor_file::Kind for InstrumentKind {
    type Data = InstrumentDoc;
    type Doc = Document;
    type Command = Command;
    type Moved = super::instrument_rename::Renamed;

    fn noun(&self) -> &'static str {
        "instrument"
    }
    fn load(&self, text: &str) -> Result<InstrumentDoc, String> {
        load_in(text, self.project.as_deref())
    }
    fn links(&self, text: &str) -> Vec<std::path::PathBuf> {
        linked_word_files(text, self.project.as_deref())
    }
    fn save(&self, patch: &InstrumentDoc) -> String {
        save(patch)
    }
    fn new_text(&self) -> String {
        self.factory_preset.text.to_string()
    }
    fn stem(&self) -> &str {
        self.factory_preset.name
    }
    fn open(&self, patch: InstrumentDoc) -> Document {
        Document::new(patch)
    }
    fn data<'a>(&self, doc: &'a Document) -> &'a InstrumentDoc {
        doc.patch()
    }
    fn apply(&self, doc: &mut Document, command: Command) -> Result<(), String> {
        *doc = apply(doc.clone(), command);
        Ok(())
    }
    fn in_gesture(&self, doc: &Document) -> bool {
        doc.in_gesture()
    }
    /// Renames the instrument file and rewrites the song files that link it
    /// ([`instrument_rename::rename`](super::instrument_rename::rename)).
    fn move_file(
        &self,
        dir: &std::path::Path,
        old: &str,
        new: &str,
    ) -> Result<super::instrument_rename::Renamed, String> {
        let project = dir.parent().unwrap_or(dir);
        super::instrument_rename::rename(project, old, new)
    }
    /// Refuses while a song file links the instrument, or one can't be
    /// read: deleting it would leave a dangling `require`.
    fn check_delete(&self, dir: &std::path::Path, name: &str) -> Result<(), String> {
        let project = dir.parent().unwrap_or(dir);
        let refuse = |why: String| Err(format!("can't delete instruments/{name}.lua: {why}"));
        match super::instrument_rename::linking_songs(project, name) {
            Err(reason) => refuse(reason),
            Ok(songs) if songs.is_empty() => Ok(()),
            Ok(songs) => {
                let noun = if songs.len() == 1 { "song" } else { "songs" };
                refuse(format!("linked by {noun} {}", songs.join(", ")))
            }
        }
    }
}

/// The document after `command`.
pub(crate) fn apply(mut doc: Document, command: Command) -> Document {
    match command {
        Command::Begin => {
            doc.end_gesture();
            doc.gesture = Some(Gesture {
                before: doc.patch.clone(),
                turning: None,
            });
        }
        Command::End => doc.end_gesture(),
        Command::SelectPart(part) => {
            if part < doc.patch.part_count() {
                doc.at = At { part, slot: 0 };
            }
        }
        Command::SelectMod(slot) => {
            if slot < MOD_SLOTS {
                doc.at.slot = slot;
            }
        }
        Command::ToggleLock(lock) => {
            if let Some(i) = doc.locks.iter().position(|l| *l == lock) {
                doc.locks.remove(i);
            } else {
                doc.locks.push(lock);
            }
        }
        Command::Undo => {
            doc.end_gesture();
            if let Some(before) = doc.undo.pop() {
                doc.patch = before;
            }
        }
        edit => {
            let own_gesture = doc.gesture.is_none();
            if own_gesture {
                doc = apply(doc, Command::Begin);
            }
            change(&mut doc, edit);
            if own_gesture {
                doc.end_gesture();
            }
        }
    }
    doc
}

/// The choice [`Choices`] at `value` turn to: a tick (wheel or arrow)
/// steps one choice; a drag moves along the choices spread over the sweep,
/// keeping its own position in the gesture so a slow one still crosses
/// into the next choice.
fn turn_choice(
    choices: Choices,
    value: f32,
    gesture: &mut Gesture,
    travel: f32,
    tick: bool,
) -> usize {
    let field = Field::Harmonics;
    let here = choices.index(value);
    if tick {
        gesture.turning = None;
        let last = choices.count().saturating_sub(1);
        return if travel > 0.0 {
            (here + 1).min(last)
        } else if travel < 0.0 {
            here.saturating_sub(1)
        } else {
            here
        };
    }
    let n = match gesture.turning {
        Some((f, n)) if f == field => n,
        _ => choices.to_n(here),
    };
    let n = geometry::turned(n, travel, false);
    gesture.turning = Some((field, n));
    choices.at_n(n)
}

/// Applies an edit inside the open gesture.
fn change(doc: &mut Document, edit: Command) {
    let at = doc.at();
    let p = &mut doc.patch;
    match edit {
        Command::Set(field, value) => p.set_at(at, field, value),
        Command::Reset(Field::Pin) => {
            let freq = p.freq;
            p.part_mut(at.part).pin = Some(freq);
        }
        Command::Reset(field) => p.set_at(at, field, reset_value(field)),
        Command::Turn {
            field,
            travel,
            fine,
            snap,
            tick,
        } => {
            if let Some(choices) = p.harmonics_choices(at, field) {
                let gesture = doc.gesture.as_mut().expect("edits run in a gesture");
                let index = turn_choice(choices, p.get_at(at, field), gesture, travel, tick);
                p.set_at(at, field, choices.centre(index));
                return;
            }
            let scale = p.scale_at(at, field);
            let gesture = doc.gesture.as_mut().expect("edits run in a gesture");
            let n = match gesture.turning {
                Some((f, n)) if f == field => n,
                _ => scale.to_n(p.get_at(at, field)),
            };
            let n = geometry::turned(n, travel, fine);
            gesture.turning = Some((field, n));
            p.set_at(at, field, scale.value_at(n, snap));
        }
        Command::SetModel(model) => super::model_init::apply(p.part_mut(at.part), model),
        Command::SetSample(stem) => super::model_init::apply_sample(p.part_mut(at.part), &stem),
        Command::SetDx7(voice) => p.part_mut(at.part).dx7 = voice,
        Command::AddWord(word) => {
            let words = p.part_mut(at.part).words.get_or_insert_with(Vec::new);
            if words.len() < MAX_WORDS {
                words.push(word);
            }
        }
        Command::RemoveWord(i) => {
            let part = p.part_mut(at.part);
            if let Some(words) = &mut part.words
                && i < words.len()
            {
                words.remove(i);
                if words.is_empty() {
                    part.words = None;
                }
            }
        }
        Command::SetFilter(filter) => p.part_mut(at.part).filter = filter,
        Command::SetLowPassGate(on) => p.part_mut(at.part).low_pass_gate = on,
        Command::SetPinned(on) => {
            let freq = p.freq;
            let part = p.part_mut(at.part);
            part.pin = on.then(|| part.pin.unwrap_or(freq));
        }
        Command::SetShape(shape) => p.part_mut(at.part).set_shape(shape),
        Command::SetPlayMode(mode) => p.part_mut(at.part).play_mode = mode,
        Command::UseMods(on) => {
            let part = p.part_mut(at.part);
            part.mods = on.then(|| part.mods.unwrap_or_else(|| part.flat_mods()));
        }
        Command::AddMod(choice) => {
            let part = p.part_mut(at.part);
            let flat = part.flat_mods();
            let mut m = choice.new_modulator();
            // Timbre does nothing on a sample part: aim at its start.
            if part.sample.is_some() && m.dest == ModDest::Timbre {
                m.dest = ModDest::Start;
            }
            let mods = part.mods.get_or_insert(flat);
            if mods.push(m) {
                doc.at.slot = mods.count() - 1;
            }
        }
        Command::RemoveMod => {
            if let Some(mods) = &mut p.part_mut(at.part).mods {
                mods.remove(at.slot);
            }
        }
        Command::SetModKind(choice) => {
            if let Some(m) = selected_mod(p, at) {
                *m = choice.reshape(*m);
            }
        }
        Command::SetModDest(dest) => {
            if let Some(m) = selected_mod(p, at) {
                let (lo, hi) = dest.amount_range();
                m.dest = dest;
                m.amount = m.amount.clamp(lo, hi);
            }
        }
        Command::SetLfoShape(shape) => {
            if let Some(ModSpec {
                kind: ModKind::Lfo { shape: s, .. },
                ..
            }) = selected_mod(p, at)
            {
                *s = shape;
            }
        }
        Command::SetLfoRate(rate) => {
            if let Some(ModSpec {
                kind: ModKind::Lfo { rate: r, .. },
                ..
            }) = selected_mod(p, at)
            {
                *r = rate;
            }
        }
        Command::AddPart => {
            if p.second.is_none() {
                p.second = Some(InstrumentDoc::default().first);
                doc.at = At { part: 1, slot: 0 };
            }
        }
        Command::PastePart(copied) => {
            let part = if p.second.is_none() { 1 } else { at.part };
            match part {
                0 => p.first = *copied,
                _ => p.second = Some(*copied),
            }
            doc.at = At { part, slot: 0 };
        }
        Command::RemovePart => {
            if let Some(second) = p.second.take()
                && at.part == 0
            {
                p.first = second;
            }
            p.fold_lone_pan();
            doc.at = At::default();
        }
        Command::Revert => *p = doc.opened.clone(),
        Command::FactoryPreset(preset) => {
            *p = load_in(preset.text, None).unwrap_or_else(|e| {
                panic!(
                    "factory preset {} reads, linking no word file, as the \
                     library test checks: {e}",
                    preset.name
                )
            });
        }
        Command::Randomize(seed) => randomize(p, at, &doc.locks, seed),
        Command::Mutate(seed) => mutate(p, at, &doc.locks, seed),
        Command::Begin
        | Command::End
        | Command::Undo
        | Command::ToggleLock(_)
        | Command::SelectPart(_)
        | Command::SelectMod(_) => unreachable!(),
    }
}

/// What a `.syx` file offers the selected part.
#[derive(Debug)]
pub(crate) enum SyxImport {
    /// A single voice: the command that plays it.
    Voice(Command),
    /// A 32-voice bank: its voices, one to pick with [`pick_voice`].
    Bank(Vec<dx7::Dx7Voice>),
}

/// Reads the `.syx` file `name` (its `bytes`) for the selected part of
/// `doc`, which must play `synth.SIX_OP`. A file that isn't a DX7 voice
/// dump, or a part that can't play one, is a message naming the file.
pub(crate) fn import_syx(doc: &Document, name: &str, bytes: &[u8]) -> Result<SyxImport, String> {
    let at = doc.at();
    if doc.patch().part(at.part).model != Model::SixOp {
        return Err(format!(
            "{name}: a DX7 voice plays on the SIX_OP model: pick it for part {} first",
            at.part + 1
        ));
    }
    let voices = dx7::read_syx(bytes).map_err(|e| format!("{name}: {e}"))?;
    match voices.as_slice() {
        [one] => pick_voice(*one).map(SyxImport::Voice),
        _ => Ok(SyxImport::Bank(voices)),
    }
}

/// The command that sets the selected part's DX7 voice to `voice`.
pub(crate) fn pick_voice(voice: dx7::Dx7Voice) -> Result<Command, String> {
    dx7::register(voice).map(Command::SetDx7)
}

/// The value a field resets to (see [`Command::Reset`]).
fn reset_value(field: Field) -> f32 {
    let env = EnvSpec::default_ahd();
    match field {
        Field::ModAmount => 1.0,
        Field::ModRate => DEFAULT_LFO_HZ,
        Field::ModAttack => env.attack_ms,
        Field::ModHold => env.hold_ms,
        Field::ModDecay => env.decay_ms,
        Field::ModSustain => env.sustain,
        Field::ModRelease => env.release_ms,
        other => other.default_value(),
    }
}

/// The modulator `at` points to, if its part has one there.
fn selected_mod(p: &mut InstrumentDoc, at: At) -> Option<&mut ModSpec> {
    p.part_mut(at.part).mods.as_mut()?.get_mut(at.slot)
}

/// The part of a field's sweep Randomize draws from, so a roll stays
/// playable: short envelopes, a mid-range pitch, an audible volume.
fn random_range(field: Field) -> (f32, f32) {
    match field {
        Field::Harmonics | Field::Timbre | Field::Morph | Field::Sustain | Field::Slide => {
            (0.0, 1.0)
        }
        // MIDI 48 to 96 (C3 to C7) on the C1 to C8 sweep.
        Field::Freq => (24.0 / 84.0, 72.0 / 84.0),
        Field::Volume => (0.5, 1.0),
        // 0 to 180 ms.
        Field::Attack | Field::Hold => (0.0, 0.3),
        // 20 to 720 ms.
        Field::Decay | Field::Release | Field::SlideMs => (0.1, 0.6),
        // Not rolled (see `Field::ROLLED`): the whole sweep.
        _ => (0.0, 1.0),
    }
}

/// How far Mutate moves a field at most, in sweep positions.
const MUTATE_SWEEP: f32 = 0.06;

/// Randomize: every draw is taken whether or not its field is locked, so
/// locking one field doesn't change what the others roll.
fn randomize(p: &mut InstrumentDoc, at: At, locks: &[Lock], seed: u32) {
    let mut rng = Xorshift32::new(seed);
    let before = (p.part(at.part).shape, p.part(at.part).release);
    // Half the rolls have no slide.
    let slides = rng.next_f32() < 0.5;
    for field in Field::ROLLED {
        let (lo, hi) = random_range(field);
        let n = lo + rng.next_f32() * (hi - lo);
        if locks.contains(&Lock::Field(field)) {
            continue;
        }
        let v = match field {
            Field::Slide if !slides => 0.0,
            _ => field.scale().value_at(n, true),
        };
        p.set_at(at, field, v);
    }
    let shapes = ModShape::LUA_CONSTS;
    let shape = shapes[(rng.next_f32() * shapes.len() as f32) as usize % shapes.len()].2;
    if !locks.contains(&Lock::Shape) {
        p.part_mut(at.part).set_shape(shape);
    }
    // The rolled release is an ADSR's.
    let part = p.part_mut(at.part);
    if part.shape != ModShape::Adsr {
        part.release = reshaped_release(before.0, part.shape, before.1);
    }
    // Drawn last: a small seed's first draws are small.
    let models = Model::ALL;
    let model = models[(rng.next_f32() * models.len() as f32) as usize % models.len()];
    // A sample part keeps playing its sample: the file is the author's.
    if !locks.contains(&Lock::Model) && p.part(at.part).sample.is_none() {
        p.part_mut(at.part).model = model;
    }
}

/// Mutate: like [`randomize`], draws for locked fields too. A patch
/// without a slide keeps none, and only an ADSR's release moves.
fn mutate(p: &mut InstrumentDoc, at: At, locks: &[Lock], seed: u32) {
    let mut rng = Xorshift32::new(seed);
    for field in Field::ROLLED {
        let nudge = (rng.next_f32() * 2.0 - 1.0) * MUTATE_SWEEP;
        if locks.contains(&Lock::Field(field))
            || (field == Field::Slide && p.part(at.part).slide == 0.0)
            || (field == Field::Release && p.part(at.part).shape != ModShape::Adsr)
        {
            continue;
        }
        let scale = field.scale();
        let n = scale.to_n(p.get_at(at, field)) + nudge;
        p.set_at(at, field, scale.value_at(n, false));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The band example's patch files are written as the editor writes
    /// them, so opening one and saving it changes nothing.
    #[test]
    fn the_band_example_instruments_open_for_editing_unchanged() {
        let mut seen = 0;
        for entry in std::fs::read_dir("examples/band/instruments").unwrap() {
            let path = entry.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            let doc = load(&text).unwrap_or_else(|e| panic!("{}: {e:?}", path.display()));
            assert_eq!(save(&doc), text, "{}", path.display());
            seen += 1;
        }
        assert!(seen > 0, "the band example has instrument files");
    }

    /// An AHD instrument exactly as the editor writes it.
    const AHD_FILE: &str = "\
-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.VA,
  harmonics = 0.5,
  timbre = 0.25,
  morph = 1,
  freq = 523.25,
  volume = 0.8,
  amp = 1,
  aux = 0,
  shape = synth.AHD,
  attack = 4,
  hold = 10,
  decay = 120,
  slide = 12,
  slide_ms = 80,
}
";

    #[test]
    fn an_unchanged_editor_written_file_saves_to_identical_text() {
        let doc = load(AHD_FILE).unwrap();
        assert_eq!(save(&doc), AHD_FILE);
    }

    /// A two-part instrument exactly as the editor writes it: a filtered,
    /// gated virtual-analog part with modulators, and a pinned 6-op FM part
    /// with a flat envelope.
    const TWO_PART_FILE: &str = r#"-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 220,
  volume = 0.8,
  parts = {
    {
      model = synth.VA,
      harmonics = 0.25,
      timbre = 0.75,
      morph = 0.5,
      transpose = 7,
      detune = -12,
      delay = 30,
      filter = synth.LOWPASS,
      cutoff = 0.6,
      resonance = 0.3,
      amp = 0.9,
      aux = 0.2,
      low_pass_gate = true,
      gate_decay = 0.4,
      gate_color = 0.7,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 5, decay = 200, sustain = 0.6, release = 300 },
        { lfo = synth.LFO_SINE, rate = 4, dest = synth.CUTOFF, amount = 0.25 },
        { lfo = synth.LFO_SQUARE, sync = synth.SYNC_1_8, dest = synth.TIMBRE, amount = -0.5 },
      },
    },
    {
      model = synth.SIX_OP,
      harmonics = 0.8,
      timbre = 0.5,
      morph = 0.5,
      dx7 = "e_piano",
      pin = 1000,
      amp = 0.5,
      aux = 0,
      shape = synth.DRUM,
      attack = 1,
      hold = 0,
      decay = 80,
    },
  },
}
"#;

    #[test]
    fn an_unchanged_two_part_instrument_file_saves_to_identical_text() {
        let doc = load(TWO_PART_FILE).unwrap();
        assert_eq!(save(&doc), TWO_PART_FILE);
    }

    /// Hand-written instruments the editor has to keep: models that shape
    /// their own decay with no envelope, a gated part, a mods list with a
    /// slide time, a hex DX7 voice, a `parts` list of one part.
    const HAND_WRITTEN: [&str; 8] = [
        "return { model = synth.BASS_DRUM, freq = 55 }",
        "return { model = synth.STRING, low_pass_gate = true, gate_decay = 0.9 }",
        "return { model = synth.FM2, slide_ms = 40, mods = { { lfo = synth.LFO_RAMP_UP } } }",
        "return { model = synth.WAVESHAPING, shape = synth.ADSR, slide_ms = 300 }",
        "return { parts = { { model = synth.CHIPTUNE, transpose = -12 } } }",
        "return { parts = { { model = synth.SNARE }, { model = synth.HI_HAT, delay = 15, pin = 8000 } } }",
        // A note-off fades an AHD or DRUM level envelope over its release.
        "return { model = synth.VA, shape = synth.AHD, decay = 300, release = 400 }",
        "return { model = synth.VA, mods = { { shape = synth.DRUM, decay = 300, release = 400 } } }",
    ];

    #[test]
    fn an_instrument_file_loads_saves_and_loads_again_to_the_same_instrument() {
        let mut texts = vec![AHD_FILE, ADSR_HOLD_FILE, TWO_PART_FILE];
        texts.extend(HAND_WRITTEN);
        for text in texts {
            let doc = load(text).unwrap_or_else(|e| panic!("{text}: {e}"));
            let saved = save(&doc);
            let again = load(&saved).unwrap_or_else(|e| panic!("{saved}: {e}"));
            assert_eq!(again, doc, "{saved}");
            assert_eq!(save(&again), saved);
        }
    }

    /// The instrument `text` plays, read by the real `synth.sfx` reader
    /// in a Lua with the real engine API.
    fn played(text: &str) -> crate::audio_engine::Instrument {
        let lua = mlua::Lua::new();
        crate::api::setup_api_lua55(&lua);
        let opts: mlua::Table = lua.load(text).eval().unwrap();
        InstrumentOpts::from_lua_table(&opts)
            .unwrap()
            .resolve(1, Bus::Sfx)
    }

    #[test]
    fn a_self_shaped_part_keeps_its_default_envelope_until_one_is_set() {
        let mut doc = load("return { model = synth.SIX_OP, dx7 = 'brass' }").unwrap();
        assert!(!save(&doc).contains("shape ="), "{}", save(&doc));
        assert!(played(&save(&doc)).parts[0].unwrap().gate_ms.is_some());
        doc.set_at(At::default(), Field::Release, 300.0);
        let saved = save(&doc);
        assert!(saved.contains("shape = synth.ADSR"), "{saved}");
        assert!(saved.contains("release = 300"), "{saved}");
        assert_eq!(played(&saved).parts[0].unwrap().gate_ms, None);
    }

    #[test]
    fn a_hand_written_instrument_saves_to_text_that_plays_the_same() {
        for text in HAND_WRITTEN {
            let saved = save(&load(text).unwrap());
            assert_eq!(
                format!("{:?}", played(&saved)),
                format!("{:?}", played(text)),
                "{text} saved as\n{saved}"
            );
        }
    }

    #[test]
    fn a_saved_two_part_instrument_resolves_through_the_synth_sfx_reader_to_the_document() {
        use crate::modulator::{EnvSpec, LfoRate, LfoShape, ModDest, ModSlots, ModSpec};
        use crate::plaits::{FilterType, GateSettings, Model};
        let doc = load(TWO_PART_FILE).unwrap();
        let p = played(&save(&doc));

        assert_eq!((p.freq_hz, p.volume), (220.0, 0.8));
        let [Some(a), Some(b)] = p.parts else {
            panic!("two parts: {:?}", p.parts);
        };
        let model = a.model;
        assert_eq!(
            (model.model, model.harmonics, model.timbre, model.morph),
            (Model::Va, 0.25, 0.75, 0.5)
        );
        assert_eq!(
            (a.transpose, a.detune_cents, a.pin_hz, a.delay_ms),
            (7.0, -12.0, None, 30.0)
        );
        assert_eq!(a.tone.filter, Some(FilterType::LowPass));
        assert_eq!(
            (a.tone.cutoff, a.tone.resonance, a.tone.amp, a.tone.aux),
            (0.6, 0.3, 0.9, 0.2)
        );
        assert_eq!(
            a.tone.low_pass_gate,
            Some(GateSettings {
                decay: 0.4,
                colour: 0.7
            })
        );
        let mut mods = ModSlots::default();
        let env = EnvSpec {
            attack_ms: 5.0,
            hold_ms: 0.0,
            decay_ms: 200.0,
            sustain: 0.6,
            release_ms: 300.0,
        };
        mods.push(ModSpec::envelope(ModShape::Adsr, env, ModDest::Level, 1.0));
        mods.push(ModSpec::lfo(
            LfoShape::Sine,
            LfoRate::Hz(4.0),
            ModDest::Cutoff,
            0.25,
        ));
        mods.push(ModSpec::lfo(
            LfoShape::Square,
            LfoRate::Beats(0.5),
            ModDest::Timbre,
            -0.5,
        ));
        assert_eq!(a.mods, mods);

        let model = b.model;
        assert_eq!((model.model, model.harmonics), (Model::SixOp, 0.8));
        assert_eq!(
            model.dx7,
            crate::plaits::dx7::shipped_id("e_piano").unwrap()
        );
        assert_eq!((b.pin_hz, b.tone.amp, b.tone.aux), (Some(1000.0), 0.5, 0.0));
        assert_eq!(b.tone.filter, None);
        let drum = EnvSpec {
            attack_ms: 1.0,
            hold_ms: 0.0,
            decay_ms: 80.0,
            sustain: 1.0,
            release_ms: 30.0,
        };
        assert_eq!(b.mods, ModSlots::flat(ModShape::Drum, drum, 0.0, 80.0));

        assert_eq!(
            format!("{:?}", doc.to_opts().resolve(1, Bus::Sfx)),
            format!("{p:?}"),
            "the editor plays what the file does"
        );
    }

    #[test]
    fn a_one_part_model_instrument_saves_flat_with_only_the_fields_that_apply() {
        // A tone without a filter's type, a gate that's off, zero
        // placement, a DX7 voice beside another model: none of it applies.
        let doc = load(
            "return { model = synth.CHIPTUNE, cutoff = 0.2,
                      low_pass_gate = false, gate_decay = 0.3, transpose = 0, dx7 = \"e_piano\",
                      shape = synth.AHD }",
        )
        .unwrap();
        assert_eq!(
            save(&doc),
            "\
-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.CHIPTUNE,
  harmonics = 0.5,
  timbre = 0.5,
  morph = 0.5,
  freq = 440,
  volume = 1,
  amp = 1,
  aux = 0,
  shape = synth.AHD,
  attack = 4,
  hold = 0,
  decay = 120,
}
"
        );
    }

    /// One LPC word, as `nekomata word` encodes a 0.1 s saw.
    const WORD_HEX: &str = "a7e832cccd6cdffce6378707";

    /// A project whose `words/hello.lua` holds [`WORD_HEX`].
    fn word_project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("words")).unwrap();
        std::fs::write(
            dir.path().join("words/hello.lua"),
            format!("-- An LPC-10 word.\nreturn \"{WORD_HEX}\"\n"),
        )
        .unwrap();
        dir
    }

    const SPEECH_FILE: &str = r#"-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.SPEECH,
  harmonics = 0.5,
  timbre = 0.5,
  morph = 0.5,
  words = { require("words.hello"), "a7e832cccd6cdffce6378707" },
  freq = 440,
  volume = 1,
  amp = 1,
  aux = 0,
  shape = synth.AHD,
  attack = 4,
  hold = 0,
  decay = 120,
}
"#;

    #[test]
    fn the_open_instrument_is_read_again_when_a_word_file_it_links_changes() {
        use super::super::editor_file::{EditorFiles, Event};
        use std::time::{Duration, SystemTime};
        let dir = word_project();
        let instruments = dir.path().join("instruments");
        std::fs::create_dir_all(&instruments).unwrap();
        std::fs::write(instruments.join("talk.lua"), SPEECH_FILE).unwrap();
        let word = dir.path().join("words/hello.lua");
        let write_word = |hex: &str, secs: u64| {
            std::fs::write(&word, format!("return \"{hex}\"\n")).unwrap();
            let file = std::fs::File::options().write(true).open(&word).unwrap();
            file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
                .unwrap();
        };
        write_word(WORD_HEX, 1_000);
        let kind = InstrumentKind {
            factory_preset: super::super::factory_presets::library()[0],
            project: Some(dir.path().to_path_buf()),
        };
        let mut files = EditorFiles::new(kind, Some(instruments));
        assert_eq!(files.poll(0.0), Event::Opened);
        assert_eq!(files.poll(0.0), Event::Nothing);

        // One hand-packed unvoiced frame: another word.
        write_word("9a7c", 2_000);
        assert_eq!(files.poll(0.0), Event::Reread);
        let words = files.doc().unwrap().patch().first.words.clone().unwrap();
        assert_eq!(words[0].hex, "9a7c", "plays the new word");
    }

    #[test]
    fn the_editor_adds_a_projects_word_file_and_removes_a_word() {
        let dir = word_project();
        std::fs::write(dir.path().join("words/notes.txt"), "not a word").unwrap();
        assert_eq!(project_words(Some(dir.path())), vec!["hello".to_string()]);
        let hello = word_file(dir.path(), "hello").unwrap();
        assert_eq!(hello.link.as_deref(), Some("hello"));

        let mut doc = Document::new(load_in(SPEECH_FILE, Some(dir.path())).unwrap());
        doc = apply(doc, Command::RemoveWord(0));
        doc = apply(doc, Command::AddWord(hello));
        let saved = save(doc.patch());
        assert!(
            saved.contains(r#"words = { "a7e832cccd6cdffce6378707", require("words.hello") },"#),
            "{saved}"
        );
        assert_eq!(load_in(&saved, Some(dir.path())).unwrap(), *doc.patch());
        doc = apply(doc, Command::Undo);
        assert_eq!(doc.patch().first.words.as_ref().map(Vec::len), Some(1));

        // Removing the last word leaves the part speaking its vowels.
        doc = apply(doc, Command::RemoveWord(0));
        assert_eq!(doc.patch().first.words, None);
        assert!(!save(doc.patch()).contains("words"));
        assert!(word_file(dir.path(), "missing").is_err());
    }

    #[test]
    fn a_speech_part_saves_its_words_as_the_links_and_digits_it_read() {
        let dir = word_project();
        let doc = load_in(SPEECH_FILE, Some(dir.path())).unwrap();
        assert_eq!(
            doc.first.words,
            Some(vec![
                Word {
                    link: Some("hello".into()),
                    hex: WORD_HEX.into()
                },
                Word {
                    link: None,
                    hex: WORD_HEX.into()
                },
            ])
        );
        assert_eq!(save(&doc), SPEECH_FILE);
        assert_eq!(load_in(&save(&doc), Some(dir.path())).unwrap(), doc);
    }

    #[test]
    fn saved_words_resolve_through_the_game_reader_to_the_document() {
        let dir = word_project();
        let doc = load_in(SPEECH_FILE, Some(dir.path())).unwrap();
        let lua = mlua::Lua::new();
        crate::api::setup_api_lua55(&lua);
        // The game's `require` finds the word file's string.
        lua.load(format!(
            "package.preload['words.hello'] = function() return '{WORD_HEX}' end"
        ))
        .exec()
        .unwrap();
        let opts: mlua::Table = lua.load(save(&doc)).eval().unwrap();
        let game = InstrumentOpts::from_lua_table(&opts)
            .unwrap()
            .resolve(1, Bus::Sfx);
        let editor = doc.to_opts().resolve(1, Bus::Sfx);
        let words = |p: &crate::audio_engine::Instrument| p.parts[0].unwrap().model.words;
        let bank = crate::plaits::lpc_words::register(vec![
            crate::plaits::lpc_words::word_from_hex(
                WORD_HEX
            )
            .unwrap();
            2
        ])
        .unwrap();
        assert_eq!(words(&game), Some(bank));
        assert_eq!(format!("{editor:?}"), format!("{game:?}"));
    }

    #[test]
    fn a_word_link_that_does_not_load_is_a_reason() {
        let dir = word_project();
        let linking = |name: &str| {
            format!("return {{ model = synth.SPEECH, words = {{ require(\"words.{name}\") }} }}")
        };
        assert_eq!(
            load(&linking("hello")).unwrap_err(),
            "it links word `hello` outside a project"
        );
        assert_eq!(
            load_in(&linking("bye"), Some(dir.path())).unwrap_err(),
            "word `bye` is missing"
        );
        std::fs::write(dir.path().join("words/bad.lua"), "return 1").unwrap();
        assert_eq!(
            load_in(&linking("bad"), Some(dir.path())).unwrap_err(),
            "word `bad`: it doesn't return a string"
        );
        assert!(
            load("return { model = synth.SPEECH, words = { 'zz' } }")
                .unwrap_err()
                .starts_with("words: word 1:"),
        );
    }

    #[test]
    fn a_patch_file_s_waveform_fields_say_how_to_migrate() {
        for text in [
            "return { wave = 1 }",
            "return { model = synth.VA, param = 0.3 }",
            "return { parts = { { model = synth.VA }, { wave = 3 } } }",
            "return { wave = synth.SAW }",
        ] {
            let reason = load(text).unwrap_err();
            assert!(reason.contains("nekomata migrate"), "{text}: {reason}");
        }
    }

    /// An ADSR instrument with a hand-written non-zero `hold`.
    const ADSR_HOLD_FILE: &str = "\
-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.VA,
  harmonics = 0.5,
  timbre = 0,
  morph = 0,
  freq = 220,
  volume = 0.6,
  amp = 1,
  aux = 1,
  shape = synth.ADSR,
  attack = 12,
  hold = 30,
  decay = 200,
  sustain = 0.7,
  release = 450,
  slide = -5,
  slide_ms = 60,
}
";

    #[test]
    fn an_adsr_hold_survives_a_load_and_save() {
        let doc = load(ADSR_HOLD_FILE).unwrap();
        assert_eq!(doc.first.hold, 30.0);
        assert_eq!(save(&doc), ADSR_HOLD_FILE);
    }

    #[test]
    fn a_zero_adsr_hold_is_not_written() {
        let text = ADSR_HOLD_FILE.replace("  hold = 30,\n", "  hold = 0,\n");
        let saved = save(&load(&text).unwrap());
        assert_eq!(saved, ADSR_HOLD_FILE.replace("  hold = 30,\n", ""));
    }

    #[test]
    fn a_file_missing_fields_saves_with_the_engine_defaults() {
        let saved = save(&load("return {}").unwrap());
        assert_eq!(
            saved,
            "\
-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.VA,
  harmonics = 0.5,
  timbre = 0.5,
  morph = 0.5,
  freq = 440,
  volume = 1,
  amp = 1,
  aux = 0,
  shape = synth.AHD,
  attack = 4,
  hold = 0,
  decay = 120,
}
"
        );
    }

    #[test]
    fn a_hand_written_file_is_saved_in_field_order_by_name() {
        let doc = load("return { shape = 2, slide = 3, model = 1, freq = 100.5 }").unwrap();
        assert_eq!(
            save(&doc),
            "\
-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.WAVESHAPING,
  harmonics = 0.5,
  timbre = 0.5,
  morph = 0.5,
  freq = 100.5,
  volume = 1,
  amp = 1,
  aux = 0,
  shape = synth.DRUM,
  attack = 4,
  hold = 0,
  decay = 120,
  slide = 3,
  slide_ms = 120,
}
"
        );
    }

    fn reason(text: &str) -> String {
        load(text).unwrap_err()
    }

    #[test]
    fn files_that_are_not_plain_patch_data_load_read_only_with_a_reason() {
        assert_eq!(
            reason("return { bus = 1 }"),
            "`bus` isn't an instrument field"
        );
        assert_eq!(
            reason(r#"return { freq = "A4" }"#),
            "`freq` is a string, not a number"
        );

        assert_eq!(
            reason("return { shape = 1.5 }"),
            "`shape = 1.5` isn't a synth constant"
        );
        assert_eq!(
            reason("return { 440 }"),
            "it has a number key; an instrument only has named fields"
        );
        assert_eq!(reason("return 440"), "it doesn't return a table");
        assert_eq!(
            reason(r#"return require("instruments.other")"#),
            "it doesn't return a table"
        );
        assert_eq!(
            reason("return { freq = math.floor(440.5) }"),
            "it uses `math`; only synth constants and require(\"instruments.<name>\") are allowed"
        );
        // Code a save would flatten opens read-only.
        assert_eq!(
            reason("return { freq = 220 * 2 }"),
            "`*` on line 1 isn't plain data"
        );
    }

    #[test]
    fn instrument_fields_out_of_place_load_read_only_with_a_reason() {
        let cases = [
            ("return { model = 99 }", "`model = 99` isn't a synth model"),
            (
                "return { low_pass_gate = 1 }",
                "`low_pass_gate` is a number, not a boolean",
            ),
            (
                "return { parts = { { model = synth.VA } }, model = synth.VA }",
                "`model` belongs in a part beside `parts`",
            ),
            (
                "return { parts = { { model = synth.VA, bus = 1 } } }",
                "part 1: `bus` isn't a part field",
            ),
            (
                "return { parts = { model = synth.VA } }",
                "`parts` must be a list of tables",
            ),
            (
                "return { parts = {} }",
                "an instrument needs a part, but `parts` is empty",
            ),
            (
                "return { parts = { {}, {}, {} } }",
                "an instrument has at most two parts, but `parts` lists 3",
            ),
            (
                "return { parts = { {}, { mods = { { dest = 99 } } } } }",
                "part 2: modulator 1: `dest = 99` isn't a synth modulator dest",
            ),
            (
                "return { mods = { { lfo = synth.LFO_SINE, attack = 3 } } }",
                "modulator 1: `attack` times an envelope, not an LFO",
            ),
            (
                "return { shape = synth.AHD, mods = {} }",
                "`shape` sets the envelope `mods` replaces: put it in a modulator",
            ),
            (
                r#"return { model = synth.SIX_OP, dx7 = "nope" }"#,
                "dx7 must name a shipped DX7 voice",
            ),
        ];
        for (text, expected) in cases {
            let got = reason(text);
            assert!(got.starts_with(expected), "{text}: {got}");
        }
    }

    /// Engine acceptance: the saved text, run as Lua with the real engine
    /// API and read by the real `synth.sfx` options reader, plays the patch
    /// the document describes.
    #[test]
    fn saved_text_resolves_through_the_synth_sfx_reader_to_the_document() {
        let doc = load(ADSR_HOLD_FILE).unwrap();
        let lua = mlua::Lua::new();
        crate::api::setup_api_lua55(&lua);
        let opts: mlua::Table = lua.load(save(&doc)).eval().unwrap();
        let p = InstrumentOpts::from_lua_table(&opts)
            .unwrap()
            .resolve(1, Bus::Sfx);

        assert_eq!(p.freq_hz, 220.0);
        assert_eq!(p.volume, 0.6);
        let env = crate::modulator::EnvSpec {
            attack_ms: 12.0,
            hold_ms: 30.0,
            decay_ms: 200.0,
            sustain: 0.7,
            release_ms: 450.0,
        };
        assert_eq!(
            p.parts[0].unwrap().mods,
            crate::modulator::ModSlots::flat(ModShape::Adsr, env, -5.0, 60.0)
        );
        assert_eq!(p.parts[0].unwrap().slide_ms, 60.0);
    }

    #[test]
    fn document_options_play_the_same_patch_as_the_saved_text() {
        let lua = mlua::Lua::new();
        crate::api::setup_api_lua55(&lua);
        let mut texts = vec![
            AHD_FILE,
            ADSR_HOLD_FILE,
            TWO_PART_FILE,
            "return { shape = 1 }",
        ];
        texts.extend(HAND_WRITTEN);
        for text in texts {
            let doc = load(text).unwrap();
            let opts: mlua::Table = lua.load(save(&doc)).eval().unwrap();
            let from_text = InstrumentOpts::from_lua_table(&opts)
                .unwrap()
                .resolve(1, Bus::Sfx);
            let from_doc = doc.to_opts().resolve(1, Bus::Sfx);
            assert_eq!(format!("{from_text:?}"), format!("{from_doc:?}"));
        }
    }

    /// The saved text after running `commands` on the patch in `text`.
    fn edit(text: &str, commands: &[Command]) -> String {
        let mut doc = Document::new(load(text).unwrap());
        for c in commands.iter().cloned() {
            doc = apply(doc, c);
        }
        save(doc.patch())
    }

    /// A drag's turn of `field`.
    fn turn(field: Field, travel: f32, fine: bool, snap: bool) -> Command {
        Command::Turn {
            field,
            travel,
            fine,
            snap,
            tick: false,
        }
    }

    /// A wheel tick or arrow press on `field`, fine or not.
    fn tick(field: Field, ticks: f32, fine: bool) -> Command {
        Command::Turn {
            field,
            travel: geometry::wheel_travel(ticks),
            fine,
            snap: false,
            tick: true,
        }
    }

    /// A one-part document playing `model` with harmonics at `harmonics`.
    fn playing(model: Model, harmonics: f32) -> Document {
        let mut patch = InstrumentDoc::default();
        patch.first.model = model;
        patch.first.harmonics = harmonics;
        Document::new(patch)
    }

    /// Runs `commands` as one gesture.
    fn gesture(doc: &mut Document, commands: &[Command]) {
        let mut d = std::mem::replace(doc, Document::new(InstrumentDoc::default()));
        d = apply(d, Command::Begin);
        for c in commands {
            d = apply(d, c.clone());
        }
        *doc = apply(d, Command::End);
    }

    fn chord(doc: &Document) -> Option<String> {
        doc.patch().first.harmonics_choice()
    }

    #[test]
    fn the_chord_models_name_the_chord_harmonics_picks() {
        for model in [Model::Chords, Model::StringMachine, Model::Chiptune] {
            let doc = playing(model, 0.0);
            assert_eq!(chord(&doc).as_deref(), Some("OCT"), "{model:?}");
            let doc = playing(model, 1.0);
            assert_eq!(chord(&doc).as_deref(), Some("M"), "{model:?}");
        }
        assert_eq!(chord(&playing(Model::Va, 0.5)), None);
        // Speech names a word only when it lists words.
        assert_eq!(chord(&playing(Model::Speech, 0.5)), None);
    }

    #[test]
    fn a_wheel_tick_steps_harmonics_one_chord_fine_or_not() {
        let mut doc = playing(Model::Chords, 0.0);
        gesture(&mut doc, &[tick(Field::Harmonics, 1.0, false)]);
        assert_eq!(chord(&doc).as_deref(), Some("5"));
        gesture(&mut doc, &[tick(Field::Harmonics, 1.0, true)]);
        assert_eq!(chord(&doc).as_deref(), Some("sus4"));
        gesture(&mut doc, &[tick(Field::Harmonics, -1.0, true)]);
        assert_eq!(chord(&doc).as_deref(), Some("5"));
        // Each step stores the middle of the chord's share.
        let centre = crate::plaits::chord_centre(1);
        assert_eq!(
            doc.patch().first.harmonics,
            (centre * 1000.0).round() / 1000.0
        );
    }

    #[test]
    fn harmonics_ticks_stop_at_the_first_and_last_chords() {
        let mut doc = playing(Model::Chords, 0.0);
        gesture(&mut doc, &[tick(Field::Harmonics, -1.0, false)]);
        assert_eq!(chord(&doc).as_deref(), Some("OCT"));
        let mut doc = playing(Model::Chords, 1.0);
        gesture(&mut doc, &[tick(Field::Harmonics, 1.0, false)]);
        assert_eq!(chord(&doc).as_deref(), Some("M"));
    }

    #[test]
    fn a_slow_drag_still_crosses_into_the_next_chord() {
        let mut doc = playing(Model::Chords, 0.0);
        // Ten small moves add up to a tenth of the sweep: one chord of ten
        // steps.
        let moves = vec![turn(Field::Harmonics, 0.01, false, false); 10];
        gesture(&mut doc, &moves);
        assert_eq!(chord(&doc).as_deref(), Some("5"));
        // A whole sweep from the start lands on the last chord.
        gesture(&mut doc, &[turn(Field::Harmonics, 1.0, false, false)]);
        assert_eq!(chord(&doc).as_deref(), Some("M"));
    }

    #[test]
    fn a_typed_harmonics_lands_on_the_middle_of_its_chord() {
        let mut doc = playing(Model::Chords, 0.0);
        gesture(&mut doc, &[Command::Set(Field::Harmonics, 0.36)]);
        let p = &doc.patch().first;
        let i = crate::plaits::chord_at(0.36);
        assert_eq!(chord(&doc).as_deref(), Some(crate::plaits::CHORD_NAMES[i]));
        assert_eq!(
            p.harmonics,
            (crate::plaits::chord_centre(i) * 1000.0).round() / 1000.0
        );
    }

    #[test]
    fn a_speech_part_with_words_steps_and_names_its_words() {
        let mut doc = playing(Model::Speech, 0.0);
        doc.patch.first.words = Some(
            ["hi", "bye", "yes"]
                .map(|name| Word {
                    link: Some(name.into()),
                    hex: String::new(),
                })
                .to_vec(),
        );
        assert_eq!(chord(&doc).as_deref(), Some("hi"));
        gesture(&mut doc, &[tick(Field::Harmonics, 1.0, false)]);
        assert_eq!(chord(&doc).as_deref(), Some("bye"));
        assert_eq!(doc.patch().first.harmonics, 0.5);
        assert_eq!(doc.patch().knob_n(At::default(), Field::Harmonics), 0.5);
    }

    #[test]
    fn harmonics_keeps_its_fine_sweep_on_models_that_shape_with_it() {
        let mut doc = playing(Model::Va, 0.5);
        gesture(&mut doc, &[tick(Field::Harmonics, 1.0, true)]);
        assert_eq!(doc.patch().first.harmonics, 0.502);
    }

    #[test]
    fn set_field_saves_the_value() {
        let saved = edit(AHD_FILE, &[Command::Set(Field::Volume, 0.5)]);
        assert_eq!(saved, AHD_FILE.replace("volume = 0.8", "volume = 0.5"));
    }

    #[test]
    fn set_field_keeps_the_value_in_the_field_limits() {
        let saved = edit(
            AHD_FILE,
            &[
                Command::Set(Field::Volume, 3.0),
                Command::Set(Field::Decay, -5.0),
            ],
        );
        assert_eq!(
            saved,
            AHD_FILE
                .replace("volume = 0.8", "volume = 1")
                .replace("decay = 120", "decay = 0")
        );
    }

    #[test]
    fn turn_moves_a_field_along_its_encoder_sweep() {
        let coarse = edit(AHD_FILE, &[turn(Field::Volume, 0.1, false, false)]);
        assert_eq!(coarse, AHD_FILE.replace("volume = 0.8", "volume = 0.9"));
        let fine = edit(AHD_FILE, &[turn(Field::Volume, 0.1, true, false)]);
        assert_eq!(fine, AHD_FILE.replace("volume = 0.8", "volume = 0.81"));
    }

    #[test]
    fn a_snapped_turn_lands_on_a_semitone() {
        // C5 plus 1.68 semitones snaps to D5.
        let saved = edit(AHD_FILE, &[turn(Field::Freq, 0.02, false, true)]);
        assert_eq!(saved, AHD_FILE.replace("freq = 523.25", "freq = 587.33"));
    }

    #[test]
    fn a_slow_snapped_drag_still_moves() {
        // Each pixel is a third of a semitone of slide: alone it would snap
        // back, but the gesture keeps the unsnapped position.
        let mut commands = vec![Command::Begin];
        commands.extend(std::iter::repeat_n(
            turn(Field::Slide, geometry::drag_travel(1.0), false, true),
            10,
        ));
        commands.push(Command::End);
        let saved = edit(AHD_FILE, &commands);
        assert_eq!(saved, AHD_FILE.replace("slide = 12", "slide = 15"));
    }

    #[test]
    fn set_model_saves_the_model_by_name() {
        let saved = edit(AHD_FILE, &[Command::SetModel(Model::Fm2)]);
        assert!(saved.contains("  model = synth.FM2,\n"), "{saved}");
        assert_eq!(load(&saved).unwrap().first.model, Model::Fm2);
    }

    /// The fields of a part a model init sets.
    fn init_fields(p: &PartDoc) -> impl PartialEq + std::fmt::Debug {
        let gate = p.low_pass_gate.then_some((p.gate_decay, p.gate_color));
        let dx7 = (p.model == Model::SixOp).then_some(p.dx7);
        let level = p.plays_default_envelope();
        (
            (p.model, p.harmonics, p.timbre, p.morph, p.aux),
            (gate, dx7, p.words.clone(), p.mods, level),
        )
    }

    #[test]
    fn picking_a_model_gives_the_part_its_model_init_whatever_it_had_before() {
        for &model in Model::ALL {
            // A flat envelope with a slide, and a gated, modulated part.
            let flat = document(AHD_FILE, &[Command::SetModel(model)]);
            let modulated = document(TWO_PART_FILE, &[Command::SetModel(model)]);
            assert_eq!(
                init_fields(&flat.patch().first),
                init_fields(&modulated.patch().first),
                "{model:?}"
            );
            assert!(!save(flat.patch()).contains("slide ="), "{model:?}");
        }
    }

    #[test]
    fn a_model_that_shapes_its_own_decay_starts_with_no_level_envelope() {
        for &model in Model::ALL {
            let doc = document(TWO_PART_FILE, &[Command::SetModel(model)]);
            let part = &doc.patch().first;
            let resolved = doc.patch().to_opts().resolve(1, Bus::Sfx).parts[0].unwrap();
            let level_envelopes: Vec<ModShape> = resolved
                .mods
                .iter()
                .filter(|m| m.dest == ModDest::Level)
                .filter_map(|m| match m.kind {
                    ModKind::Envelope { shape, .. } => Some(shape),
                    ModKind::Lfo { .. } => None,
                })
                .collect();
            if model.shapes_own_decay() {
                assert!(part.plays_default_envelope(), "{model:?}: {:?}", part.mods);
                assert!(resolved.gate_ms.is_some(), "{model:?} rings out by itself");
            } else {
                assert_eq!(level_envelopes, [ModShape::Adsr], "{model:?}");
                assert!(
                    doc.patch().sustains(),
                    "{model:?} holds while its note does"
                );
            }
        }
    }

    #[test]
    fn the_six_op_model_init_plays_a_shipped_dx7_voice() {
        let doc = document(TWO_PART_FILE, &[Command::SetModel(Model::SixOp)]);
        let saved = save(doc.patch());
        let mut shipped = dx7::SHIPPED
            .iter()
            .map(|(name, _)| format!("dx7 = \"{name}\""));
        assert!(shipped.any(|f| saved.contains(&f)), "{saved}");
    }

    #[test]
    fn the_speech_model_init_sings_vowels_that_move_over_the_note() {
        let project = word_project();
        // A part that spoke a word before.
        let text = "return { model = synth.SPEECH, words = { require(\"words.hello\") } }";
        let mut doc = Document::new(load_in(text, Some(project.path())).unwrap());
        assert!(doc.patch().first.words.is_some());
        doc = apply(doc, Command::SetModel(Model::Speech));
        let part = &doc.patch().first;
        assert_eq!(part.words, None, "no words: it sings its vowels");
        // SAM, the middle of the three vowel synths harmonics crossfades.
        assert!((1.0 / 3.0..=2.0 / 3.0).contains(&part.harmonics));
        let mods = part.mods.expect("modulators");
        assert!(
            mods.iter()
                .any(|m| m.dest == ModDest::Morph && m.amount != 0.0),
            "something moves morph through the vowels: {mods:?}"
        );
    }

    #[test]
    fn picking_a_model_keeps_placement_filter_level_and_the_other_part() {
        let before = load(TWO_PART_FILE).unwrap();
        let kept = |p: &PartDoc| {
            (
                (p.transpose, p.detune, p.pin, p.delay),
                (p.filter, p.cutoff, p.resonance, p.amp),
            )
        };
        for &model in Model::ALL {
            for part in [0, 1] {
                let doc = document(
                    TWO_PART_FILE,
                    &[Command::SelectPart(part), Command::SetModel(model)],
                );
                let (was, now) = (before.part(part), doc.patch().part(part));
                assert_eq!(kept(now), kept(was), "{model:?} on part {part}");
                assert_eq!(now.model, model);
                assert_eq!(
                    doc.patch().part(1 - part),
                    before.part(1 - part),
                    "{model:?}: the other part"
                );
                assert_eq!(
                    (doc.patch().freq, doc.patch().volume),
                    (before.freq, before.volume)
                );
            }
        }
    }

    #[test]
    fn one_undo_restores_the_part_a_model_init_replaced() {
        for &model in Model::ALL {
            for part in [0, 1] {
                let commands = [
                    Command::SelectPart(part),
                    Command::SetModel(model),
                    Command::Undo,
                ];
                assert_eq!(edit(TWO_PART_FILE, &commands), TWO_PART_FILE, "{model:?}");
            }
        }
    }

    #[test]
    fn set_shape_to_adsr_writes_sustain_and_release() {
        let saved = edit(AHD_FILE, &[Command::SetShape(ModShape::Adsr)]);
        assert_eq!(
            saved,
            AHD_FILE.replace("synth.AHD", "synth.ADSR").replace(
                "  decay = 120,\n",
                "  decay = 120,\n  sustain = 1,\n  release = 30,\n"
            )
        );
    }

    #[test]
    fn undo_takes_back_one_whole_gesture() {
        let drag = [
            Command::Begin,
            turn(Field::Volume, 0.05, false, false),
            turn(Field::Volume, 0.05, false, false),
            Command::End,
        ];
        let mut commands = vec![Command::Set(Field::Harmonics, 0.75)];
        commands.extend(drag);
        assert_eq!(
            edit(AHD_FILE, &commands),
            AHD_FILE
                .replace("harmonics = 0.5", "harmonics = 0.75")
                .replace("volume = 0.8", "volume = 0.9")
        );
        commands.push(Command::Undo);
        assert_eq!(
            edit(AHD_FILE, &commands),
            AHD_FILE.replace("harmonics = 0.5", "harmonics = 0.75")
        );
        commands.push(Command::Undo);
        assert_eq!(edit(AHD_FILE, &commands), AHD_FILE);
        commands.push(Command::Undo);
        assert_eq!(edit(AHD_FILE, &commands), AHD_FILE);
    }

    #[test]
    fn a_gesture_that_changes_nothing_leaves_nothing_to_undo() {
        let commands = [
            Command::SetModel(Model::Fm2),
            Command::Begin,
            Command::End,
            Command::Undo,
        ];
        assert_eq!(edit(AHD_FILE, &commands), AHD_FILE);
    }

    #[test]
    fn revert_goes_back_to_the_opened_file_and_can_be_undone() {
        let changes = [
            Command::SetModel(Model::Fm2),
            Command::Set(Field::Decay, 300.0),
        ];
        let changed = edit(AHD_FILE, &changes);
        let mut commands = changes.to_vec();
        commands.push(Command::Revert);
        assert_eq!(edit(AHD_FILE, &commands), AHD_FILE);
        commands.push(Command::Undo);
        assert_eq!(edit(AHD_FILE, &commands), changed);
    }

    /// The document after `commands` on the patch in `text`.
    fn document(text: &str, commands: &[Command]) -> Document {
        let mut doc = Document::new(load(text).unwrap());
        for c in commands.iter().cloned() {
            doc = apply(doc, c);
        }
        doc
    }

    #[test]
    fn randomize_is_deterministic_for_a_seed() {
        let a = edit(AHD_FILE, &[Command::Randomize(7)]);
        assert_eq!(a, edit(AHD_FILE, &[Command::Randomize(7)]));
        assert_ne!(a, edit(AHD_FILE, &[Command::Randomize(8)]));
        assert_ne!(a, AHD_FILE);
    }

    #[test]
    fn randomize_rolls_every_unlocked_field_and_the_model() {
        let before = load(AHD_FILE).unwrap();
        let rolls: Vec<InstrumentDoc> = (0..20)
            .map(|seed| {
                document(AHD_FILE, &[Command::Randomize(seed)])
                    .patch()
                    .clone()
            })
            .collect();
        for field in Field::ROLLED {
            let moved = rolls.iter().filter(|r| r.get(field) != before.get(field));
            if field == Field::Release {
                // Only an ADSR shows a release, so only its rolls.
                let adsr = rolls.iter().filter(|r| r.first.shape == ModShape::Adsr);
                assert_eq!(moved.count(), adsr.count());
                continue;
            }
            assert!(moved.count() >= 10, "{field:?} rarely moves");
        }
        assert!(
            rolls
                .iter()
                .filter(|r| r.first.model != before.first.model)
                .count()
                >= 10
        );
    }

    #[test]
    fn randomize_rolls_the_envelope_shape_unless_it_is_locked() {
        let shapes = |setup: &[Command]| -> Vec<ModShape> {
            (0..30)
                .map(|seed| {
                    let mut commands = setup.to_vec();
                    commands.push(Command::Randomize(seed));
                    document(AHD_FILE, &commands).patch().first.shape
                })
                .collect()
        };
        let free = shapes(&[]);
        for shape in [ModShape::Ahd, ModShape::Adsr, ModShape::Drum] {
            assert!(free.contains(&shape), "{shape:?} never rolls");
        }
        let locked = shapes(&[Command::ToggleLock(Lock::Shape)]);
        assert!(locked.iter().all(|s| *s == ModShape::Ahd));
    }

    #[test]
    fn mutate_is_deterministic_for_a_seed() {
        let a = edit(AHD_FILE, &[Command::Mutate(7)]);
        assert_eq!(a, edit(AHD_FILE, &[Command::Mutate(7)]));
        assert_ne!(a, edit(AHD_FILE, &[Command::Mutate(8)]));
        assert_ne!(a, AHD_FILE);
    }

    #[test]
    fn mutate_only_nudges_each_field_along_its_sweep() {
        let before = load(AHD_FILE).unwrap();
        for seed in 0..50 {
            let after = document(AHD_FILE, &[Command::Mutate(seed)]).patch().clone();
            assert_eq!(after.first.model, before.first.model);
            assert_eq!(after.first.shape, before.first.shape);
            for field in Field::ROLLED {
                let scale = field.scale();
                let moved = (scale.to_n(after.get(field)) - scale.to_n(before.get(field))).abs();
                assert!(moved <= 0.1, "{field:?} moved {moved} with seed {seed}");
            }
        }
    }

    #[test]
    fn randomize_and_mutate_never_change_a_locked_field() {
        let before = load(AHD_FILE).unwrap();
        let locked = [Field::Freq, Field::Decay, Field::Slide];
        let mut setup: Vec<Command> = locked
            .iter()
            .map(|&f| Command::ToggleLock(Lock::Field(f)))
            .collect();
        setup.push(Command::ToggleLock(Lock::Model));
        setup.push(Command::ToggleLock(Lock::Shape));
        for seed in 0..50 {
            for roll in [Command::Randomize(seed), Command::Mutate(seed)] {
                let mut commands = setup.clone();
                commands.extend([roll.clone(), roll.clone(), roll.clone()]);
                let after = document(AHD_FILE, &commands).patch().clone();
                assert_eq!(after.first.model, before.first.model, "{roll:?}");
                assert_eq!(after.first.shape, before.first.shape, "{roll:?}");
                for field in locked {
                    assert_eq!(after.get(field), before.get(field), "{field:?} {roll:?}");
                }
            }
        }
    }

    #[test]
    fn a_lock_toggles_and_shows_on_the_document() {
        let lock = Lock::Field(Field::Volume);
        let doc = document(AHD_FILE, &[Command::ToggleLock(lock)]);
        assert!(doc.is_locked(lock));
        assert!(!doc.is_locked(Lock::Model));
        assert!(!doc.can_undo(), "a lock isn't an instrument edit");
        let doc = apply(doc, Command::ToggleLock(lock));
        assert!(!doc.is_locked(lock));
    }

    #[test]
    fn locking_a_field_leaves_the_others_rolls_alone() {
        let free = document(AHD_FILE, &[Command::Randomize(11)])
            .patch()
            .clone();
        let locked = document(
            AHD_FILE,
            &[
                Command::ToggleLock(Lock::Field(Field::Timbre)),
                Command::Randomize(11),
            ],
        )
        .patch()
        .clone();
        for field in Field::ROLLED.into_iter().filter(|f| *f != Field::Timbre) {
            assert_eq!(locked.get(field), free.get(field), "{field:?}");
        }
    }

    /// The factory preset `name`.
    fn factory(name: &str) -> FactoryPreset {
        *super::super::factory_presets::library()
            .iter()
            .find(|p| p.name == name)
            .unwrap_or_else(|| panic!("no factory preset {name}"))
    }

    #[test]
    fn randomize_mutate_and_presets_undo_in_one_step() {
        for command in [
            Command::Randomize(5),
            Command::Mutate(5),
            Command::FactoryPreset(factory("fx_laser")),
        ] {
            assert_eq!(edit(AHD_FILE, &[command, Command::Undo]), AHD_FILE);
        }
    }

    #[test]
    fn a_preset_replaces_the_whole_patch_even_locked_fields() {
        let doc = document(
            AHD_FILE,
            &[
                Command::ToggleLock(Lock::Field(Field::Freq)),
                Command::FactoryPreset(factory("fx_jump")),
            ],
        );
        assert_eq!(*doc.patch(), load(factory("fx_jump").text).unwrap());
    }

    #[test]
    fn typed_values_parse_per_field() {
        assert_eq!(Field::Freq.parse("C#4"), Some(277.18));
        assert_eq!(Field::Freq.parse(" 440 "), Some(440.0));
        assert_eq!(Field::Volume.parse("0.25"), Some(0.25));
        assert_eq!(Field::Volume.parse("loud"), None);
        assert_eq!(Field::Attack.parse("C4"), None);
        assert_eq!(Field::Attack.parse("inf"), None);
    }

    #[test]
    fn a_selected_second_part_takes_the_edits() {
        let saved = edit(
            TWO_PART_FILE,
            &[Command::SelectPart(1), Command::Set(Field::Transpose, 12.0)],
        );
        assert_eq!(
            saved,
            TWO_PART_FILE.replace(
                "      dx7 = \"e_piano\",\n",
                "      dx7 = \"e_piano\",\n      transpose = 12,\n"
            )
        );
    }

    #[test]
    fn every_model_and_tone_field_of_a_part_is_edited_in_place() {
        let cases = [
            (Field::Harmonics, 0.5, "harmonics = 0.25", "harmonics = 0.5"),
            (Field::Timbre, 0.5, "timbre = 0.75", "timbre = 0.5"),
            (
                Field::Morph,
                0.1,
                "morph = 0.5,\n      transpose",
                "morph = 0.1,\n      transpose",
            ),
            (Field::Detune, 5.0, "detune = -12", "detune = 5"),
            (Field::Delay, 250.0, "delay = 30", "delay = 250"),
            (Field::Cutoff, 0.25, "cutoff = 0.6", "cutoff = 0.25"),
            (
                Field::Resonance,
                0.75,
                "resonance = 0.3",
                "resonance = 0.75",
            ),
            (Field::Amp, 0.5, "amp = 0.9", "amp = 0.5"),
            (Field::Aux, 0.85, "aux = 0.2", "aux = 0.85"),
            (
                Field::GateDecay,
                0.1,
                "gate_decay = 0.4",
                "gate_decay = 0.1",
            ),
            (
                Field::GateColor,
                0.15,
                "gate_color = 0.7",
                "gate_color = 0.15",
            ),
        ];
        for (field, value, before, after) in cases {
            let saved = edit(TWO_PART_FILE, &[Command::Set(field, value)]);
            assert_eq!(saved, TWO_PART_FILE.replace(before, after), "{field:?}");
        }
        let saved = edit(
            TWO_PART_FILE,
            &[Command::SelectPart(1), Command::Set(Field::Pin, 261.63)],
        );
        assert_eq!(saved, TWO_PART_FILE.replace("pin = 1000", "pin = 261.63"));
    }

    #[test]
    fn the_model_picker_offers_every_model() {
        for &model in Model::ALL {
            let saved = edit(TWO_PART_FILE, &[Command::SetModel(model)]);
            let name = format!("model = synth.{},", model.lua_name());
            assert!(saved.contains(&name), "{model:?}: {saved}");
            assert_eq!(load(&saved).unwrap().first.model, model);
        }
        assert_eq!(Model::ALL.len(), 23);
    }

    #[test]
    fn a_part_s_filter_gate_and_pin_switch_on_and_off() {
        let no_filter = edit(TWO_PART_FILE, &[Command::SetFilter(None)]);
        assert_eq!(
            no_filter,
            TWO_PART_FILE.replace(
                "      filter = synth.LOWPASS,\n      cutoff = 0.6,\n      resonance = 0.3,\n",
                ""
            )
        );
        let high = edit(
            TWO_PART_FILE,
            &[Command::SetFilter(Some(FilterType::HighPass))],
        );
        assert_eq!(
            high,
            TWO_PART_FILE.replace("synth.LOWPASS", "synth.HIGHPASS")
        );

        let ungated = edit(TWO_PART_FILE, &[Command::SetLowPassGate(false)]);
        assert_eq!(
            ungated,
            TWO_PART_FILE.replace(
                "      low_pass_gate = true,\n      gate_decay = 0.4,\n      gate_color = 0.7,\n",
                ""
            )
        );

        let unpinned = edit(
            TWO_PART_FILE,
            &[Command::SelectPart(1), Command::SetPinned(false)],
        );
        assert_eq!(unpinned, TWO_PART_FILE.replace("      pin = 1000,\n", ""));
        // Pinning starts at the instrument's own pitch.
        let pinned = edit(TWO_PART_FILE, &[Command::SetPinned(true)]);
        assert_eq!(
            pinned,
            TWO_PART_FILE.replace(
                "      detune = -12,\n",
                "      detune = -12,\n      pin = 220,\n"
            )
        );
    }

    #[test]
    fn a_six_op_part_plays_a_chosen_shipped_voice() {
        let brass = dx7::shipped_id("brass").unwrap();
        let saved = edit(
            TWO_PART_FILE,
            &[Command::SelectPart(1), Command::SetDx7(brass)],
        );
        assert_eq!(saved, TWO_PART_FILE.replace("\"e_piano\"", "\"brass\""));
    }

    #[test]
    fn adding_a_part_adds_a_plain_va_part_and_selects_it() {
        const KICK: &str = "return { model = synth.BASS_DRUM, timbre = 0.9, transpose = 7 }";
        let first = load(KICK).unwrap().first;
        let doc = document(KICK, &[Command::AddPart]);
        let patch = doc.patch();
        assert_eq!(patch.first, first, "the first part stays");
        assert_eq!(doc.at(), At { part: 1, slot: 0 });
        let saved = save(patch);
        assert_eq!(load(&saved).unwrap(), *patch);

        // It plays what a part that only names the model does.
        let plain = played("return { parts = { {}, { model = synth.VA } } }");
        assert_eq!(
            format!("{:?}", played(&saved).parts[1]),
            format!("{:?}", plain.parts[1])
        );

        // A third part isn't possible.
        let doc = apply(doc, Command::AddPart);
        assert_eq!(doc.patch().part_count(), 2);
    }

    /// The selected part of `doc`.
    fn selected(doc: &Document) -> PartDoc {
        doc.patch().part(doc.at().part).clone()
    }

    #[test]
    fn pasting_replaces_the_selected_part_and_undoes_in_one_step() {
        let two = load(TWO_PART_FILE).unwrap();
        let copied = load(AHD_FILE).unwrap().first;
        let paste = Command::PastePart(Box::new(copied.clone()));
        for (selected, kept) in [(0, 1), (1, 0)] {
            let doc = document(
                TWO_PART_FILE,
                &[Command::SelectPart(selected), paste.clone()],
            );
            assert_eq!(*doc.patch().part(selected), copied);
            assert_eq!(doc.patch().part(kept), two.part(kept));
            assert_eq!(doc.at().part, selected);
            assert_eq!(doc.patch().freq, two.freq, "the instrument's own stays");
            assert_eq!(load(&save(doc.patch())).unwrap(), *doc.patch());
            assert_eq!(save(apply(doc, Command::Undo).patch()), TWO_PART_FILE);
        }
    }

    #[test]
    fn pasting_into_an_instrument_of_one_part_adds_part_2_and_selects_it() {
        let copied = selected(&document(TWO_PART_FILE, &[Command::SelectPart(1)]));
        let paste = Command::PastePart(Box::new(copied.clone()));
        let doc = document(AHD_FILE, &[paste]);
        assert_eq!(doc.patch().first, load(AHD_FILE).unwrap().first);
        assert_eq!(doc.patch().second.as_ref(), Some(&copied));
        assert_eq!(doc.at(), At { part: 1, slot: 0 });
        assert_eq!(load(&save(doc.patch())).unwrap(), *doc.patch());
        assert_eq!(save(apply(doc, Command::Undo).patch()), AHD_FILE);
    }

    #[test]
    fn removing_a_part_leaves_the_other() {
        let first_gone = document(TWO_PART_FILE, &[Command::RemovePart]);
        let two = load(TWO_PART_FILE).unwrap();
        assert_eq!(first_gone.patch().first, *two.second.as_ref().unwrap());
        assert_eq!(first_gone.patch().second, None);
        assert_eq!(first_gone.at().part, 0);

        let second_gone = document(
            TWO_PART_FILE,
            &[Command::SelectPart(1), Command::RemovePart],
        );
        assert_eq!(second_gone.patch().first, two.first);
        assert_eq!(second_gone.patch().second, None);
        assert_eq!(second_gone.at().part, 0);

        // An instrument keeps its last part.
        assert_eq!(edit(AHD_FILE, &[Command::RemovePart]), AHD_FILE);
    }

    #[test]
    fn undoing_an_added_part_selects_a_part_the_instrument_has() {
        let doc = document(AHD_FILE, &[Command::AddPart, Command::Undo]);
        assert_eq!(doc.patch().part_count(), 1);
        assert_eq!(doc.at().part, 0);
        assert_eq!(save(doc.patch()), AHD_FILE);
    }

    #[test]
    fn an_instrument_level_slide_ms_opens_read_only_naming_nekomata_migrate() {
        let text = "return { slide_ms = 60, parts = { { model = synth.VA } } }";
        let reason = load(text).unwrap_err();
        assert!(
            reason.contains("slide_ms") && reason.contains("nekomata migrate"),
            "{reason}"
        );
        // A flat one-part instrument's `slide_ms` is its part's bend window.
        let flat = load("return { model = synth.VA, slide = 3, slide_ms = 60 }").unwrap();
        assert_eq!(flat.get(Field::SlideMs), 60.0);
    }

    #[test]
    fn switching_a_part_to_modulators_keeps_its_envelope_and_slide() {
        let mods = edit(AHD_FILE, &[Command::UseMods(true)]);
        assert_eq!(
            mods,
            AHD_FILE.replace(
                "  shape = synth.AHD,\n  attack = 4,\n  hold = 10,\n  decay = 120,\n  slide = 12,\n",
                "  mods = {\n    \
                 { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 4, hold = 10, decay = 120 },\n    \
                 { shape = synth.AHD, dest = synth.PITCH, amount = 12, attack = 80, hold = synth.FOREVER, decay = 0 },\n  \
                 },\n"
            )
        );
        // The slide holds forever, through a save and a load.
        let again = load(&mods).unwrap();
        assert_eq!(save(&again), mods);
        let pitch = played(&mods).parts[0].unwrap().mods.iter().nth(1).copied();
        let Some(ModSpec {
            kind: ModKind::Envelope { env, .. },
            dest: ModDest::Pitch,
            ..
        }) = pitch
        else {
            panic!("a pitch envelope: {pitch:?}");
        };
        assert_eq!(env.hold_ms, f32::INFINITY);
        let back = edit(AHD_FILE, &[Command::UseMods(true), Command::UseMods(false)]);
        assert_eq!(back, AHD_FILE);
    }

    /// `TWO_PART_FILE`'s first part's modulator `line` (from 1) as the
    /// editor writes it.
    fn mod_line(n: usize) -> &'static str {
        TWO_PART_FILE
            .lines()
            .filter(|l| l.trim_start().starts_with("{ "))
            .nth(n - 1)
            .unwrap()
    }

    #[test]
    fn modulator_fields_edit_the_selected_slot() {
        let saved = edit(
            TWO_PART_FILE,
            &[
                Command::Set(Field::ModAttack, 10.0),
                Command::Set(Field::ModHold, 20.0),
                Command::Set(Field::ModDecay, 100.0),
                Command::Set(Field::ModSustain, 0.4),
                Command::Set(Field::ModRelease, 500.0),
                Command::SelectMod(1),
                Command::Set(Field::ModAmount, 0.5),
                Command::Set(Field::ModRate, 6.0),
            ],
        );
        let expected = TWO_PART_FILE
            .replace(
                mod_line(1),
                "        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 10, hold = 20, decay = 100, sustain = 0.4, release = 500 },",
            )
            .replace(
                mod_line(2),
                "        { lfo = synth.LFO_SINE, rate = 6, dest = synth.CUTOFF, amount = 0.5 },",
            );
        assert_eq!(saved, expected);
    }

    #[test]
    fn a_modulator_is_aimed_and_reshaped() {
        let saved = edit(
            TWO_PART_FILE,
            &[
                Command::SelectMod(1),
                Command::SetModDest(ModDest::Pitch),
                Command::SetLfoShape(LfoShape::Triangle),
                Command::SetLfoRate(LfoRate::Beats(1.0)),
                Command::SelectMod(2),
                Command::SetModKind(ModChoice::Envelope(ModShape::Drum)),
                // A level modulator's amount is 0 to 1.
                Command::SetModDest(ModDest::Level),
            ],
        );
        let expected = TWO_PART_FILE
            .replace(
                mod_line(2),
                "        { lfo = synth.LFO_TRIANGLE, sync = synth.SYNC_1_4, dest = synth.PITCH, amount = 0.25 },",
            )
            .replace(
                mod_line(3),
                "        { shape = synth.DRUM, dest = synth.LEVEL, amount = 0, attack = 4, hold = 0, decay = 120 },",
            );
        assert_eq!(saved, expected);

        let to_lfo = edit(TWO_PART_FILE, &[Command::SetModKind(ModChoice::Lfo)]);
        assert_eq!(
            to_lfo,
            TWO_PART_FILE.replace(
                mod_line(1),
                "        { lfo = synth.LFO_SINE, rate = 4, dest = synth.LEVEL, amount = 1 },",
            )
        );
    }

    #[test]
    fn a_modulator_amount_turns_across_its_destination_s_range() {
        let at = At { part: 0, slot: 1 };
        let pitch = document(
            TWO_PART_FILE,
            &[
                Command::SelectMod(1),
                Command::SetModDest(ModDest::Pitch),
                turn(Field::ModAmount, 0.1, false, false),
            ],
        );
        // Two octaves either way: a tenth of the sweep is 4.8 semitones.
        assert_eq!(pitch.patch().get_at(at, Field::ModAmount), 5.05);

        let level = document(
            TWO_PART_FILE,
            &[
                Command::SelectMod(1),
                Command::SetModDest(ModDest::Level),
                turn(Field::ModAmount, 0.1, false, false),
            ],
        );
        assert_eq!(level.patch().get_at(at, Field::ModAmount), 0.35);
    }

    #[test]
    fn a_modulator_aimed_at_pan_keeps_its_amount_within_a_side_and_reloads() {
        let commands = [
            Command::SelectMod(1),
            Command::SetModDest(ModDest::Pan),
            turn(Field::ModAmount, 2.0, false, false),
        ];
        let saved = edit(TWO_PART_FILE, &commands);
        assert!(saved.contains("dest = synth.PAN, amount = 1 }"), "{saved}");
        let mods = load(&saved).unwrap().first.mods.unwrap();
        let m = mods.iter().nth(1).unwrap();
        assert_eq!((m.dest, m.amount), (ModDest::Pan, 1.0));
        assert_eq!(edit(&saved, &[]), saved, "it opens and saves unchanged");
    }

    #[test]
    fn modulators_are_added_up_to_four_and_removed() {
        let doc = document(AHD_FILE, &[Command::AddMod(ModChoice::Lfo)]);
        assert_eq!(doc.at().slot, 2, "the new modulator is selected");
        let saved = save(doc.patch());
        assert!(
            saved.contains(
                "    { lfo = synth.LFO_SINE, rate = 4, dest = synth.PITCH, amount = 0.5 },\n"
            ),
            "{saved}"
        );
        let doc = apply(doc, Command::AddMod(ModChoice::Envelope(ModShape::Adsr)));
        let doc = apply(doc, Command::AddMod(ModChoice::Lfo));
        assert_eq!(doc.patch().first.mods.unwrap().iter().count(), 4);
        assert_eq!(doc.at().slot, 3);

        let doc = apply(doc, Command::SelectMod(0));
        let doc = apply(doc, Command::RemoveMod);
        let mods: Vec<ModSpec> = doc.patch().first.mods.unwrap().iter().copied().collect();
        assert_eq!(mods.len(), 3);
        assert_eq!(mods[0].dest, ModDest::Pitch, "the rest move up");
        let doc = apply(doc, Command::SelectMod(2));
        let doc = apply(doc, Command::RemoveMod);
        assert_eq!(doc.at().slot, 1, "the selection stays on a modulator");
    }

    /// A DX7 voice nekomata doesn't ship: the shipped bell renamed.
    fn imported_voice() -> dx7::Dx7Voice {
        let mut bytes = *dx7::SHIPPED[1].1.vced();
        let n = bytes.len();
        bytes[n - 10..].copy_from_slice(b"IMPORTED  ");
        dx7::Dx7Voice::from_vced(&bytes)
    }

    #[test]
    fn a_single_voice_syx_file_imports_into_a_six_op_part() {
        let doc = document(TWO_PART_FILE, &[Command::SelectPart(1)]);
        let syx = dx7::write_syx(&[imported_voice()]);
        let Ok(SyxImport::Voice(command)) = import_syx(&doc, "mine.syx", &syx) else {
            panic!("a single voice imports at once");
        };
        let doc = apply(doc, command);
        let saved = save(doc.patch());
        let hex = imported_voice().hex();
        assert!(
            saved.contains(&format!("      dx7 = \"{hex}\",\n")),
            "{saved}"
        );
        assert_eq!(load(&saved).unwrap(), *doc.patch());
    }

    #[test]
    fn a_syx_bank_offers_its_voices_to_pick_from() {
        let doc = document(TWO_PART_FILE, &[Command::SelectPart(1)]);
        let mut bank = vec![imported_voice()];
        bank.extend((1..32).map(|i| dx7::SHIPPED[i % dx7::SHIPPED.len()].1));
        let syx = dx7::write_syx(&bank);
        let Ok(SyxImport::Bank(voices)) = import_syx(&doc, "bank.syx", &syx) else {
            panic!("a bank offers its voices");
        };
        assert_eq!(voices.len(), 32);
        assert_eq!(voices[0].name(), "IMPORTED");
        let doc = apply(doc, pick_voice(voices[0]).unwrap());
        assert!(save(doc.patch()).contains(&imported_voice().hex()));
    }

    #[test]
    fn a_bad_syx_file_or_a_part_without_six_op_is_a_clear_message() {
        let six_op = document(TWO_PART_FILE, &[Command::SelectPart(1)]);
        let Err(bad) = import_syx(&six_op, "notes.syx", b"hello") else {
            panic!("not a DX7 file");
        };
        assert_eq!(
            bad,
            "notes.syx: not a Yamaha DX7 SysEx file: it must start with F0 43"
        );

        let va = document(TWO_PART_FILE, &[]);
        let syx = dx7::write_syx(&[imported_voice()]);
        let Err(not_six_op) = import_syx(&va, "mine.syx", &syx) else {
            panic!("part 1 plays VA");
        };
        assert_eq!(
            not_six_op,
            "mine.syx: a DX7 voice plays on the SIX_OP model: pick it for part 1 first"
        );
    }

    #[test]
    fn every_field_resets_to_the_engine_default() {
        let doc = InstrumentDoc::default();
        for field in Field::ALL {
            assert_eq!(field.default_value(), doc.get(field), "{field:?}");
        }
        assert_eq!(Field::Freq.default_value(), 440.0);
    }

    #[test]
    fn a_reset_goes_back_to_what_the_reader_takes_without_the_field() {
        // A pin goes to the instrument's pitch.
        let saved = edit(
            TWO_PART_FILE,
            &[
                Command::Reset(Field::Detune),
                Command::SelectPart(1),
                Command::Reset(Field::Pin),
            ],
        );
        assert_eq!(
            saved,
            TWO_PART_FILE
                .replace("      detune = -12,\n", "")
                .replace("pin = 1000", "pin = 220")
        );
        // A modulator's fields go back to what a `mods` entry leaving them
        // out plays.
        let saved = edit(
            TWO_PART_FILE,
            &[
                Command::Reset(Field::ModAttack),
                Command::Reset(Field::ModRelease),
                Command::SelectMod(1),
                Command::Reset(Field::ModAmount),
                Command::Reset(Field::ModRate),
            ],
        );
        let expected = TWO_PART_FILE
            .replace(
                "attack = 5, decay = 200, sustain = 0.6, release = 300",
                "attack = 4, decay = 200, sustain = 0.6, release = 30",
            )
            .replace(
                "rate = 4, dest = synth.CUTOFF, amount = 0.25",
                "rate = 1, dest = synth.CUTOFF, amount = 1",
            );
        assert_eq!(saved, expected);
    }

    /// The instrument's reverb and delay sends (ADR 0027): two levels of the
    /// instrument, not of a part, saved right after `volume`.
    mod sends {
        use super::*;

        /// [`AHD_FILE`] with both sends up.
        fn wet_ahd() -> String {
            AHD_FILE.replace(
                "  volume = 0.8,\n",
                "  volume = 0.8,\n  reverb = 0.3,\n  delay_send = 0.25,\n",
            )
        }

        #[test]
        fn a_flat_file_with_both_sends_opens_and_saves_unchanged() {
            let text = wet_ahd();
            let doc = load(&text).unwrap();
            assert_eq!(doc.get(Field::Reverb), 0.3);
            assert_eq!(doc.get(Field::DelaySend), 0.25);
            assert_eq!(save(&doc), text);
        }

        #[test]
        fn a_two_part_file_with_both_sends_opens_and_saves_unchanged() {
            let text = TWO_PART_FILE.replace(
                "  volume = 0.8,\n",
                "  volume = 0.8,\n  reverb = 1,\n  delay_send = 0.5,\n",
            );
            let doc = load(&text).unwrap();
            assert_eq!(doc.get(Field::Reverb), 1.0);
            assert_eq!(doc.get(Field::DelaySend), 0.5);
            assert_eq!(save(&doc), text);
        }

        #[test]
        fn a_send_in_a_part_beside_parts_is_refused() {
            let text = TWO_PART_FILE.replace("      transpose = 7,\n", "      reverb = 0.5,\n");
            assert!(load(&text).is_err());
        }

        #[test]
        fn a_dry_instrument_saves_neither_send() {
            let doc = load(AHD_FILE).unwrap();
            assert_eq!(doc.get(Field::Reverb), 0.0);
            assert_eq!(doc.get(Field::DelaySend), 0.0);
            assert_eq!(save(&doc), AHD_FILE);
            assert!(!save(&InstrumentDoc::default()).contains("reverb"));
            assert!(!save(&InstrumentDoc::default()).contains("delay_send"));
        }

        #[test]
        fn turning_both_knobs_up_saves_both_sends_after_volume() {
            let saved = edit(
                AHD_FILE,
                &[
                    Command::Set(Field::Reverb, 0.3),
                    Command::Set(Field::DelaySend, 0.25),
                ],
            );
            assert_eq!(saved, wet_ahd());
            let turned = edit(AHD_FILE, &[turn(Field::Reverb, 0.1, false, false)]);
            assert_eq!(
                turned,
                AHD_FILE.replace("  volume = 0.8,\n", "  volume = 0.8,\n  reverb = 0.1,\n")
            );
        }

        #[test]
        fn a_send_stays_between_zero_and_one() {
            let saved = edit(
                AHD_FILE,
                &[
                    Command::Set(Field::Reverb, 3.0),
                    Command::Set(Field::DelaySend, -1.0),
                ],
            );
            assert_eq!(
                saved,
                AHD_FILE.replace("  volume = 0.8,\n", "  volume = 0.8,\n  reverb = 1,\n")
            );
        }

        #[test]
        fn turning_both_sends_back_to_zero_leaves_the_file_dry() {
            let text = wet_ahd();
            let set = edit(
                &text,
                &[
                    Command::Set(Field::Reverb, 0.0),
                    Command::Set(Field::DelaySend, 0.0),
                ],
            );
            assert_eq!(set, AHD_FILE);
            let reset = edit(
                &text,
                &[
                    Command::Reset(Field::Reverb),
                    Command::Reset(Field::DelaySend),
                ],
            );
            assert_eq!(reset, AHD_FILE);
        }

        #[test]
        fn undo_takes_back_each_send_knob() {
            let mut doc = Document::new(load(AHD_FILE).unwrap());
            doc = apply(doc, Command::Set(Field::Reverb, 0.3));
            doc = apply(doc, Command::Set(Field::DelaySend, 0.25));
            assert_eq!(save(doc.patch()), wet_ahd());
            doc = apply(doc, Command::Undo);
            assert_eq!(
                save(doc.patch()),
                AHD_FILE.replace("  volume = 0.8,\n", "  volume = 0.8,\n  reverb = 0.3,\n")
            );
            doc = apply(doc, Command::Undo);
            assert_eq!(save(doc.patch()), AHD_FILE);
            assert!(!doc.can_undo());
        }

        #[test]
        fn the_preview_plays_the_knobs_send_levels() {
            let mut doc = Document::new(load(AHD_FILE).unwrap());
            doc = apply(doc, Command::Set(Field::Reverb, 0.3));
            doc = apply(doc, Command::Set(Field::DelaySend, 0.25));
            let voice = doc.patch().to_opts().resolve(1, Bus::Sfx);
            assert_eq!(voice.reverb, 0.3);
            assert_eq!(voice.delay_send, 0.25);
        }

        #[test]
        fn randomize_and_mutate_leave_the_sends() {
            let text = wet_ahd();
            for command in [Command::Randomize(7), Command::Mutate(7)] {
                let doc = apply(Document::new(load(&text).unwrap()), command);
                assert_eq!(doc.patch().reverb, 0.3);
                assert_eq!(doc.patch().delay_send, 0.25);
            }
        }
    }
    /// Pan: the instrument's place between left and right (ADR 0031),
    /// saved after the sends when it isn't the centre, and each of two
    /// parts' own (ADR 0032), after its `amp`.
    mod pan {
        use super::*;

        /// [`AHD_FILE`] panned to `pan`.
        fn panned_ahd(pan: &str) -> String {
            AHD_FILE.replace(
                "  volume = 0.8,\n",
                &format!("  volume = 0.8,\n  pan = {pan},\n"),
            )
        }

        #[test]
        fn a_flat_panned_file_opens_and_saves_unchanged() {
            let text = panned_ahd("-0.5");
            let doc = load(&text).unwrap();
            assert_eq!(doc.get(Field::Pan), -0.5);
            assert_eq!(save(&doc), text);
        }

        #[test]
        fn a_two_part_panned_file_opens_and_saves_unchanged() {
            let text = TWO_PART_FILE.replace(
                "  volume = 0.8,\n",
                "  volume = 0.8,\n  reverb = 1,\n  pan = 0.25,\n",
            );
            let doc = load(&text).unwrap();
            assert_eq!(doc.get(Field::Pan), 0.25);
            assert_eq!(save(&doc), text);
        }

        /// [`TWO_PART_FILE`] with its first part panned to `pan`.
        fn spread_file(pan: &str) -> String {
            TWO_PART_FILE.replace(
                "      amp = 0.9,\n",
                &format!("      amp = 0.9,\n      pan = {pan},\n"),
            )
        }

        #[test]
        fn a_part_pan_opens_and_saves_unchanged_beside_the_instruments() {
            let text = spread_file("-0.75")
                .replace("  volume = 0.8,\n", "  volume = 0.8,\n  pan = 0.25,\n");
            let doc = load(&text).unwrap();
            assert_eq!(doc.get(Field::Pan), 0.25);
            assert_eq!(doc.get(Field::PartPan), -0.75);
            assert_eq!(doc.second.as_ref().unwrap().pan, 0.0);
            assert_eq!(save(&doc), text);
        }

        #[test]
        fn turning_a_parts_knob_saves_its_pan_and_undo_or_a_reset_takes_it_out() {
            let set = Command::Set(Field::PartPan, -0.75);
            let doc = document(TWO_PART_FILE, std::slice::from_ref(&set));
            assert_eq!(save(doc.patch()), spread_file("-0.75"));
            assert_eq!(save(apply(doc, Command::Undo).patch()), TWO_PART_FILE);
            let reset = edit(TWO_PART_FILE, &[set, Command::Reset(Field::PartPan)]);
            assert_eq!(reset, TWO_PART_FILE);

            let second = edit(
                TWO_PART_FILE,
                &[Command::SelectPart(1), Command::Set(Field::PartPan, 3.0)],
            );
            let parts = load(&second).unwrap();
            assert_eq!(
                (parts.first.pan, parts.second.unwrap().pan),
                (0.0, 1.0),
                "the selected part's alone, kept within hard right"
            );
        }

        #[test]
        fn the_preview_plays_a_parts_pan() {
            let doc = document(TWO_PART_FILE, &[Command::Set(Field::PartPan, 0.5)]);
            let played = doc.patch().to_opts().resolve(1, Bus::Sfx);
            assert_eq!(played.pan, 0.0);
            assert_eq!(played.parts.map(|p| p.unwrap().pan), [0.5, 0.0]);
        }

        #[test]
        fn an_instrument_of_one_part_keeps_its_place_in_the_instruments_pan() {
            // One part listed under `parts` saves flat, where it sat.
            let doc = load("return { pan = 0.25, parts = { { pan = 0.5 } } }").unwrap();
            assert_eq!((doc.pan, doc.first.pan), (0.75, 0.0));
            // So does the part left when the other goes.
            let doc = document(
                TWO_PART_FILE,
                &[
                    Command::Set(Field::Pan, 0.5),
                    Command::Set(Field::PartPan, 0.75),
                    Command::SelectPart(1),
                    Command::RemovePart,
                ],
            );
            let patch = doc.patch();
            assert_eq!((patch.pan, patch.first.pan), (1.0, 0.0), "clamped");
            let back = apply(doc, Command::Undo);
            assert_eq!((back.patch().pan, back.patch().first.pan), (0.5, 0.75));
            // A flat instrument has no part pan to set.
            assert_eq!(
                edit(AHD_FILE, &[Command::Set(Field::PartPan, 0.5)]),
                AHD_FILE
            );
        }

        #[test]
        fn picking_a_model_or_a_sample_keeps_the_parts_pan() {
            for pick in [
                Command::SetModel(Model::Fm2),
                Command::SetSample("kick".into()),
            ] {
                let doc = document(&spread_file("0.5"), &[pick]);
                assert_eq!(doc.patch().first.pan, 0.5);
            }
        }

        #[test]
        fn a_centred_instrument_saves_no_pan() {
            assert_eq!(load(AHD_FILE).unwrap().get(Field::Pan), 0.0);
            assert!(!save(&InstrumentDoc::default()).contains("pan"));
        }

        #[test]
        fn turning_the_knob_saves_the_pan_and_resetting_it_centres() {
            let saved = edit(AHD_FILE, &[Command::Set(Field::Pan, -0.5)]);
            assert_eq!(saved, panned_ahd("-0.5"));
            let reset = edit(&panned_ahd("-0.5"), &[Command::Reset(Field::Pan)]);
            assert_eq!(reset, AHD_FILE);
        }

        #[test]
        fn a_pan_stays_between_hard_left_and_hard_right() {
            assert_eq!(
                edit(AHD_FILE, &[Command::Set(Field::Pan, 3.0)]),
                panned_ahd("1")
            );
            assert_eq!(
                edit(AHD_FILE, &[Command::Set(Field::Pan, -3.0)]),
                panned_ahd("-1")
            );
        }

        #[test]
        fn the_preview_plays_the_knobs_pan() {
            let doc = apply(
                Document::new(load(AHD_FILE).unwrap()),
                Command::Set(Field::Pan, 0.75),
            );
            assert_eq!(doc.patch().to_opts().resolve(1, Bus::Sfx).pan, 0.75);
        }

        #[test]
        fn randomize_and_mutate_leave_the_pan() {
            for command in [Command::Randomize(7), Command::Mutate(7)] {
                let doc = apply(
                    Document::new(load(&panned_ahd("0.5")).unwrap()),
                    command.clone(),
                );
                assert_eq!(doc.patch().get(Field::Pan), 0.5);
                let doc = apply(Document::new(load(&spread_file("0.5")).unwrap()), command);
                assert_eq!(doc.patch().get(Field::PartPan), 0.5);
            }
        }

        #[test]
        fn the_knob_reads_left_centre_or_right() {
            assert_eq!(Field::Pan.format(0.0), "C");
            assert_eq!(Field::Pan.format(-1.0), "L100");
            assert_eq!(Field::Pan.format(-0.25), "L25");
            assert_eq!(Field::Pan.format(0.5), "R50");
            assert_eq!(Field::Pan.format(0.004), "C", "rounds to the centre");
        }
    }

    /// Sample parts (ADR 0033): a part playing a `.wav` file under `sfx/`.
    mod sample_parts {
        use super::*;

        /// A one-part sample instrument exactly as the editor writes it.
        const SAMPLE_FILE: &str = "\
-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  sample = \"kick\",
  freq = 261.63,
  volume = 0.8,
  amp = 1,
}
";

        #[test]
        fn an_editor_written_sample_instrument_saves_to_identical_text() {
            let doc = load(SAMPLE_FILE).unwrap();
            assert_eq!(doc.first.sample.as_deref(), Some("kick"));
            assert_eq!(save(&doc), SAMPLE_FILE);
        }

        #[test]
        fn picking_a_sample_writes_it_in_place_of_the_model_and_its_controls() {
            let saved = edit(AHD_FILE, &[Command::SetSample("kick".into())]);
            assert!(saved.contains("  sample = \"kick\",\n"), "{saved}");
            for gone in ["model =", "harmonics =", "timbre =", "morph =", "aux ="] {
                assert!(!saved.contains(gone), "{gone} in {saved}");
            }
            let doc = load(&saved).unwrap();
            assert_eq!(doc.first.sample.as_deref(), Some("kick"));
            assert_eq!(save(&doc), saved, "it opens again unchanged");
        }

        #[test]
        fn a_picked_sample_plays_through_the_game_reader() {
            let doc = document(AHD_FILE, &[Command::SetSample("kick".into())]);
            let part = doc.patch().to_opts().resolve(1, Bus::Sfx).parts[0].unwrap();
            let played = part.sample.expect("a sample part").name;
            assert_eq!(played.stem(), "kick");
        }

        #[test]
        fn a_picked_sample_plays_its_own_length_with_no_level_envelope() {
            let doc = document(TWO_PART_FILE, &[Command::SetSample("kick".into())]);
            let part = &doc.patch().first;
            assert!(part.plays_default_envelope(), "{:?}", part.mods);
            assert!(!part.low_pass_gate, "a sample part has no low-pass gate");
            let saved = save(doc.patch());
            assert!(
                !saved.contains("mods = {\n        { shape = synth.ADSR"),
                "{saved}"
            );
        }

        #[test]
        fn picking_a_sample_keeps_placement_filter_level_and_the_other_part() {
            let before = load(TWO_PART_FILE).unwrap();
            let kept = |p: &PartDoc| {
                (
                    (p.transpose, p.detune, p.pin, p.delay),
                    (p.filter, p.cutoff, p.resonance, p.amp),
                )
            };
            for part in [0, 1] {
                let doc = document(
                    TWO_PART_FILE,
                    &[
                        Command::SelectPart(part),
                        Command::SetSample("snare".into()),
                    ],
                );
                let (was, now) = (before.part(part), doc.patch().part(part));
                assert_eq!(kept(now), kept(was), "part {part}");
                assert_eq!(now.sample.as_deref(), Some("snare"));
                assert_eq!(doc.patch().part(1 - part), before.part(1 - part));
            }
        }

        #[test]
        fn a_part_switches_from_a_model_to_a_sample_and_back() {
            let doc = document(
                AHD_FILE,
                &[
                    Command::SetSample("kick".into()),
                    Command::SetModel(Model::Fm2),
                ],
            );
            assert_eq!(doc.patch().first.sample, None);
            let saved = save(doc.patch());
            assert!(saved.contains("  model = synth.FM2,\n"), "{saved}");
            assert!(!saved.contains("sample ="), "{saved}");
            // The model's own init, as from any other source.
            let from_va = document(AHD_FILE, &[Command::SetModel(Model::Fm2)]);
            assert_eq!(saved, save(from_va.patch()));
        }

        #[test]
        fn one_undo_takes_back_each_source_change_and_redo_is_picking_again() {
            for part in [0, 1] {
                let commands = [
                    Command::SelectPart(part),
                    Command::SetSample("kick".into()),
                    Command::Undo,
                ];
                assert_eq!(edit(TWO_PART_FILE, &commands), TWO_PART_FILE, "part {part}");
            }
            let sampled = edit(AHD_FILE, &[Command::SetSample("kick".into())]);
            let back = edit(
                AHD_FILE,
                &[
                    Command::SetSample("kick".into()),
                    Command::SetModel(Model::Fm2),
                    Command::Undo,
                ],
            );
            assert_eq!(back, sampled, "undo goes back to the sample");
        }

        #[test]
        fn picking_another_sample_keeps_the_part_s_envelope() {
            let commands = [
                Command::SetSample("kick".into()),
                Command::SetShape(ModShape::Ahd),
                Command::Set(Field::Decay, 300.0),
                Command::SetSample("snare".into()),
            ];
            let saved = edit(AHD_FILE, &commands);
            assert!(saved.contains("  sample = \"snare\",\n"), "{saved}");
            assert!(saved.contains("  decay = 300,\n"), "{saved}");
        }

        #[test]
        fn randomize_keeps_a_sample_part_playing_its_sample() {
            for seed in 0..32 {
                let doc = document(SAMPLE_FILE, &[Command::Randomize(seed)]);
                assert_eq!(doc.patch().first.sample.as_deref(), Some("kick"), "{seed}");
            }
        }

        #[test]
        fn a_sample_beside_a_model_opens_read_only_with_the_reader_s_reason() {
            let reason = load("return { model = synth.VA, sample = \"kick\" }").unwrap_err();
            assert!(reason.contains("not both"), "{reason}");
        }

        /// A sample instrument setting every sample control, as the
        /// editor writes it.
        const CONTROLS_FILE: &str = "\
-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  sample = \"loop\",
  play_mode = synth.PING_PONG,
  start = 0.25,
  loop_start = 0.5,
  length = 0.5,
  slices = 8,
  degrade = 0.4,
  freq = 261.63,
  volume = 0.8,
  amp = 1,
}
";

        #[test]
        fn a_file_setting_every_sample_control_opens_and_saves_unchanged() {
            let doc = load(CONTROLS_FILE).unwrap();
            let p = &doc.first;
            assert_eq!(p.play_mode, PlayMode::PingPong);
            assert_eq!(
                (p.start, p.loop_start, p.length, p.slices, p.degrade),
                (0.25, 0.5, 0.5, 8, 0.4)
            );
            assert_eq!(save(&doc), CONTROLS_FILE);
        }

        #[test]
        fn each_sample_control_writes_its_key_after_the_sample_and_undoes() {
            let cases = [
                (Field::Start, 0.25, "  start = 0.25,\n"),
                (Field::LoopStart, 0.5, "  loop_start = 0.5,\n"),
                (Field::Length, 0.75, "  length = 0.75,\n"),
                (Field::Slices, 16.0, "  slices = 16,\n"),
                (Field::Degrade, 0.3, "  degrade = 0.3,\n"),
            ];
            for (field, v, line) in cases {
                let saved = edit(SAMPLE_FILE, &[Command::Set(field, v)]);
                let after_sample = format!("  sample = \"kick\",\n{line}");
                assert!(saved.contains(&after_sample), "{field:?}: {saved}");
                let doc = load(&saved).unwrap();
                assert_eq!(doc.get(field), v, "{field:?} reads back");
                assert_eq!(save(&doc), saved, "{field:?} opens again unchanged");
                let undone = edit(SAMPLE_FILE, &[Command::Set(field, v), Command::Undo]);
                assert_eq!(undone, SAMPLE_FILE, "{field:?}");
            }
        }

        #[test]
        fn the_sample_controls_reach_the_game_reader() {
            let commands = [
                Command::SetPlayMode(PlayMode::ReverseLoop),
                Command::Set(Field::Start, 0.25),
                Command::Set(Field::LoopStart, 0.5),
                Command::Set(Field::Length, 0.5),
                Command::Set(Field::Slices, 4.0),
                Command::Set(Field::Degrade, 0.5),
            ];
            let doc = document(SAMPLE_FILE, &commands);
            let part = doc.patch().to_opts().resolve(1, Bus::Sfx).parts[0].unwrap();
            let s = part.sample.expect("a sample part");
            assert_eq!(s.play_mode, PlayMode::ReverseLoop);
            assert_eq!(
                (s.start.get(), s.loop_start.get(), s.length.get()),
                (0.25, 0.5, 0.5)
            );
            assert_eq!((s.slices, part.tone.degrade.get()), (4, 0.5));
        }

        #[test]
        fn picking_a_play_mode_writes_its_constant_and_forward_writes_none() {
            let saved = edit(SAMPLE_FILE, &[Command::SetPlayMode(PlayMode::PingPong)]);
            assert!(
                saved.contains("  sample = \"kick\",\n  play_mode = synth.PING_PONG,\n"),
                "{saved}"
            );
            let back = edit(&saved, &[Command::SetPlayMode(PlayMode::Forward)]);
            assert_eq!(back, SAMPLE_FILE);
            let undone = edit(
                SAMPLE_FILE,
                &[Command::SetPlayMode(PlayMode::PingPong), Command::Undo],
            );
            assert_eq!(undone, SAMPLE_FILE);
        }

        #[test]
        fn a_sample_part_s_modulators_aim_at_its_sample_controls_not_a_model_s() {
            let sample = load(SAMPLE_FILE).unwrap().first.mod_dests();
            let model = load(AHD_FILE).unwrap().first.mod_dests();
            for part in [&sample, &model] {
                assert!(part.contains(&ModDest::Degrade), "both have a degrade");
            }
            let sample_only = [ModDest::Start, ModDest::LoopStart, ModDest::Length];
            let model_only = [
                ModDest::Harmonics,
                ModDest::Timbre,
                ModDest::Morph,
                ModDest::Aux,
            ];
            for d in sample_only {
                assert!(sample.contains(&d) && !model.contains(&d), "{d:?}");
            }
            for d in model_only {
                assert!(model.contains(&d) && !sample.contains(&d), "{d:?}");
            }
            for d in [
                ModDest::Level,
                ModDest::Pitch,
                ModDest::Cutoff,
                ModDest::Pan,
            ] {
                assert!(sample.contains(&d) && model.contains(&d), "{d:?}");
            }
        }

        #[test]
        fn an_envelope_added_to_a_sample_part_aims_at_its_start() {
            let commands = [Command::AddMod(ModChoice::Envelope(ModShape::Ahd))];
            let saved = edit(SAMPLE_FILE, &commands);
            assert!(saved.contains("dest = synth.START"), "{saved}");
        }

        #[test]
        fn a_modulator_aimed_where_its_part_has_nothing_still_lists_its_aim() {
            let file = "return { sample = \"kick\", mods = { { lfo = synth.LFO_SINE, \
                        dest = synth.TIMBRE, amount = 0.5 } } }";
            assert!(
                load(file)
                    .unwrap()
                    .first
                    .mod_dests()
                    .contains(&ModDest::Timbre)
            );
        }

        #[test]
        fn slices_are_whole_and_stay_from_1_to_128() {
            for (v, want) in [(3.4, 3), (0.0, 1), (500.0, 128)] {
                let doc = document(SAMPLE_FILE, &[Command::Set(Field::Slices, v)]);
                assert_eq!(doc.patch().first.slices, want, "{v}");
            }
        }

        #[test]
        fn a_model_part_saves_no_sample_controls_but_keeps_the_degrade() {
            let commands = [
                Command::SetSample("kick".into()),
                Command::Set(Field::Start, 0.25),
                Command::Set(Field::Degrade, 0.5),
                Command::SetModel(Model::Fm2),
            ];
            let saved = edit(AHD_FILE, &commands);
            assert!(!saved.contains("start ="), "{saved}");
            assert!(saved.contains("  degrade = 0.5,\n"), "{saved}");
        }

        #[test]
        fn a_model_parts_degrade_writes_its_key_after_aux_and_undoes() {
            let set = Command::Set(Field::Degrade, 0.25);
            let saved = edit(AHD_FILE, std::slice::from_ref(&set));
            assert!(saved.contains("  aux = 0,\n  degrade = 0.25,\n"), "{saved}");
            let doc = load(&saved).unwrap();
            assert_eq!(doc.get(Field::Degrade), 0.25, "reads back");
            assert_eq!(save(&doc), saved, "opens again unchanged");
            let part = doc.to_opts().resolve(1, Bus::Sfx).parts[0].unwrap();
            assert_eq!(part.tone.degrade.get(), 0.25, "reaches the game's reader");
            assert_eq!(edit(AHD_FILE, &[set, Command::Undo]), AHD_FILE);
        }

        #[test]
        fn picking_a_sample_keeps_the_model_parts_degrade() {
            let saved = edit(
                AHD_FILE,
                &[
                    Command::Set(Field::Degrade, 0.3),
                    Command::SetSample("kick".into()),
                ],
            );
            assert!(
                saved.contains("  sample = \"kick\",\n  degrade = 0.3,\n"),
                "{saved}"
            );
        }
    }
}
