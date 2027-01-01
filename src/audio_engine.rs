//! Audio-thread callback mixer for synthesized sound. A `'static` processor
//! attached to raylib's master mix via `AttachAudioMixedProcessor` owns a
//! fixed voice array and sums them into the output buffer on the audio thread.
//!
//! The game thread only posts events (note-on/off, set-param, stop-all) through
//! a lock-free SPSC ring; the callback drains the ring per buffer, then renders.
//!
//! The mixer also plays songs: it owns each playing song's clocks and
//! ticks them once per output sample, so a step's notes start on the exact
//! sample the step does, and songs keep time while the game's frames
//! stall (ADR 0017, ADR 0028). The song registry drives them with song
//! events and reads back each track's position and the song's end from
//! atomics published here.
//!
//! Threading: one producer (game thread, `engine().post`), one consumer (audio
//! thread, [`mix`]). The voice array is touched only by the consumer, so it
//! needs no locks. The `unsafe` rests on that invariant.
//!
//! A voice plays one instrument: up to [`MAX_PARTS`] parts sounding from
//! one note-on under one voice id (ADR 0021). Each part plays a Plaits
//! model (`crate::plaits`) or a **sample** (`crate::sample`, ADR 0033),
//! which it finds in the engine's sample slots as it starts. A model
//! renders through its part's
//! renderer, whose work buffer is too big for the engine `static`:
//! [`attach`] allocates them all once, before the mixer starts. Each part
//! then runs its model's output through its own tone (aux crossfade,
//! DC filter, low-pass gate, filter, amp), which is small and lives in the part,
//! before each part is panned to its own place (ADR 0032) and the parts are
//! summed. A stereo sample stays stereo through its part's filter, and its
//! part's place balances it.
//!
//! [`mix`] does no alloc, takes no locks, never panics: fixed ring + voice
//! array + part renderers, f32 math, soft-clip. A post to a full ring is
//! dropped, never blocks.

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

use allowance::Allowance;

use crate::degrade::Hold;
use crate::fraction::Fraction;
use crate::modulator::{
    DEFAULT_LFO_HZ, DEFAULT_TEMPO_BPM, EnvSpec, Envelope, LfoRate, LfoShape, MOD_SLOTS, ModDest,
    ModShape, ModSlots, ModSpec, Modulators, lfo_sync_beats,
};
use crate::pattern::NoteOn;
use crate::pattern_player::Action;
use crate::plaits::{
    BLOCK_SIZE, Controls, DEFAULT_ACCENT, Delay, FilterType, GateSettings, Model, ModelSettings,
    PartRenderer, PartTone, Reverb, ToneOffsets, ToneSettings, dx7, hz_to_note, lpc_words,
};
use crate::sample::voice::{ROOT_NOTE, SampleVoice, StretchOffsets};
use crate::sample::{
    PlayMode, SampleControlOpts, SampleId, SampleName, SampleSettings, SampleSlots,
};
use crate::song::{MAX_TRACKS, Song};
use crate::song_player::{SongPlayer, TrackPosition};
use crate::synth::SAMPLE_RATE;

/// Bus tag for routing voices to different volume sliders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bus {
    Sfx,
    Music,
}

/// The voice limit: the most synth voices that sound at once. Beyond it
/// the mixer steals the quietest voice. A device that can't mix them all in
/// time plays fewer (the voice allowance, ADR 0046); only the voice budget,
/// 16 of them (ADR 0021), is promised whatever they play. The `voice-headroom` feature raises it for the
/// benchmark that measures how many a machine could play, never for a game.
pub const MAX_VOICES: usize = if cfg!(feature = "voice-headroom") {
    1024
} else {
    128
};

/// Songs the mixer can play at once, each in its own slot. Playing
/// another fails rather than stopping one (ADR 0028).
pub const MAX_SONGS: usize = 8;

/// Game -> audio event ring capacity. Power of two for the wrap mask; 256
/// absorbs bursts (e.g. a chord) with margin.
const RING_CAP: usize = 256;
const RING_MASK: usize = RING_CAP - 1;

/// How long a live volume change (`SetParam`) takes to reach its target:
/// long enough not to click, short enough to sound immediate.
const VOLUME_RAMP_MS: f32 = 5.0;
const VOLUME_RAMP_SAMPLES: u32 = (VOLUME_RAMP_MS * SAMPLE_RATE as f32 / 1000.0) as u32;

/// A part that ends on silence (see [`PartVoice::ends_on_silence`]) has
/// sounded once its sound passes this level (-60 dB)...
const SOUNDED_LEVEL: f32 = 1e-3;
/// ...and has decayed to silence once it stays below this one (-80 dB)
/// for [`SILENCE_MS`]; its part then ends.
const SILENCE_LEVEL: f32 = 1e-4;
const SILENCE_MS: f32 = 100.0;
const SILENCE_SAMPLES: u32 = (SILENCE_MS * SAMPLE_RATE as f32 / 1000.0) as u32;

/// The loudest a part's `amp` makes it: `amp` runs `0..=1` to turn a
/// part down and up to this (+18 dB) to make up a quiet model's level, as
/// `nekomata migrate` does for the waveforms models replaced.
pub const MAX_PART_AMP: f32 = 8.0;

/// Most parts an instrument holds (ADR 0021).
pub const MAX_PARTS: usize = 2;

/// The waveform constants instruments retired (ADR 0021), numbered as they
/// were, so old files are recognised and told how to move on.
pub const RETIRED_WAVEFORMS: [(&str, i32); 5] = [
    ("SINE", 0),
    ("SAW", 1),
    ("SQUARE", 2),
    ("NOISE", 3),
    ("TRIANGLE", 4),
];

/// Why an instrument refuses a `slide_ms` beside its `parts`: it timed the
/// retired step slide (ADR 0025). A part's own `slide_ms` stays.
pub const STEP_SLIDE_MS_RETIRED: &str = "`slide_ms` beside `parts` timed the retired step slide; \
     a `PSL` step command times its glide now. Run `nekomata migrate` in the project to move its \
     files over, or delete the key (see manual/migrating.md, \"Migrating from the step slide\")";

/// What to do about a sound written before instruments.
pub const MIGRATE_HINT: &str = "run `nekomata migrate` in the project to turn its patch files \
     into instrument files, and give each part a `model` (see manual/migrating.md, \"Migrating \
     from patches\")";

/// An instrument's options from the Lua API, each field optional; resolved
/// into a [`Instrument`]. The base pitch and volume belong to the instrument;
/// everything else to its parts.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct InstrumentOpts {
    pub freq_hz: Option<f32>,
    pub volume: Option<f32>,
    /// How much of the instrument feeds the reverb send (ADR 0027), shared
    /// by its parts: the `reverb` key, beside `parts` or in a flat table.
    pub reverb: Option<f32>,
    /// How much of the instrument feeds the delay send, shared by its
    /// parts: the `delay_send` key, beside `parts` or in a flat table.
    /// (A part's `delay` is its start offset.)
    pub delay_send: Option<f32>,
    /// Where the instrument sits between left (`-1`) and right (`1`)
    /// (ADR 0031): the `pan` key, beside `parts` or in a flat table. Each
    /// part adds its own ([`PartOpts::pan`]).
    pub pan: Option<f32>,
    /// Up to [`MAX_PARTS`] parts, in order. With none, the instrument plays
    /// one part of defaults.
    pub parts: [Option<PartOpts>; MAX_PARTS],
}

/// One part's options from the Lua API, each field optional; resolved into
/// a [`Part`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PartOpts {
    pub shape: Option<i32>,
    pub attack_ms: Option<f32>,
    pub hold_ms: Option<f32>,
    pub decay_ms: Option<f32>,
    pub sustain: Option<f32>,
    pub release_ms: Option<f32>,
    pub slide_semitones: Option<f32>,
    pub slide_ms: Option<f32>,
    /// The Plaits model the part plays (`synth.VA` when unset); always a
    /// known model's number (the reader rejects others).
    pub model: Option<i32>,
    /// The sample the part plays in place of a model (the `sample` key,
    /// the stem of a file under `sfx/`). The reader refuses it beside a
    /// `model`.
    pub(crate) sample: Option<SampleName>,
    /// A sample part's play mode, stretch and slices (`play_mode`,
    /// `start`, `loop_start`, `length`, `slices`).
    pub(crate) sample_controls: SampleControlOpts,
    pub harmonics: Option<f32>,
    pub timbre: Option<f32>,
    pub morph: Option<f32>,
    /// The DX7 voice `synth.SIX_OP` plays, registered by the reader.
    pub dx7: Option<dx7::Dx7VoiceId>,
    /// The words `synth.SPEECH` speaks instead of its vowels, registered by
    /// the reader.
    pub words: Option<lpc_words::WordBankId>,
    /// The part's filter type (`synth.LOWPASS`, ...); always a known
    /// type's number (the reader rejects others).
    pub filter: Option<i32>,
    pub cutoff: Option<f32>,
    pub resonance: Option<f32>,
    pub amp: Option<f32>,
    pub aux: Option<f32>,
    /// How far the part lowers its sample rate, whatever it plays.
    pub degrade: Option<f32>,
    /// Whether the part's low-pass gate is on, with its decay and colour
    /// (`gate_color` in Lua, as the API spells it).
    pub low_pass_gate: Option<bool>,
    pub gate_decay: Option<f32>,
    pub gate_colour: Option<f32>,
    /// Modulator slots set as a list (the `mods` key). They replace the
    /// envelope and slide the short form describes, so the reader refuses
    /// both at once.
    pub mods: Option<ModSlots>,
    /// Semitones from the note.
    pub transpose: Option<f32>,
    /// Cents from the note.
    pub detune: Option<f32>,
    /// A fixed pitch in Hz the part plays whatever the note.
    pub pin_hz: Option<f32>,
    /// How long after the note-on the part starts, in ms.
    pub delay_ms: Option<f32>,
    /// How far the part sits from the instrument's pan, `-1` to `1`
    /// (ADR 0032): the `pan` key of a `parts` entry. A flat table's `pan`
    /// is the instrument's, so its one part never has any.
    pub pan: Option<f32>,
}

/// An instrument of one part alone.
impl From<PartOpts> for InstrumentOpts {
    fn from(part: PartOpts) -> Self {
        Self {
            parts: [Some(part), None],
            ..Default::default()
        }
    }
}

impl InstrumentOpts {
    /// Reads a `synth.*` options table into a `InstrumentOpts`. The one reader for
    /// `synth.sfx`, `synth.music`, `song.compile` instruments and the tools
    /// window, so an instrument means the same thing everywhere. `freq`,
    /// `volume`, `reverb` and `delay_send` are the instrument's, wherever
    /// they sit, and so is a `pan` outside a `parts` entry; inside one it
    /// is that part's. A `parts` list holds one or two part tables, and
    /// without one the table itself is the only part. Missing
    /// keys stay `None`; a value of the wrong type, a `freq` that is not
    /// finite, a `model`, `filter` or `shape` that names no model, filter
    /// type or shape, more than two parts, a part still naming a waveform
    /// (`wave`, `param`), or a `slide_ms` beside `parts` (the retired step
    /// slide's time, ADR 0025) is an error.
    pub fn from_lua_table(opts: &mlua::Table) -> mlua::Result<Self> {
        let mut parts = [None; MAX_PARTS];
        match opts.get::<Option<mlua::Table>>("parts")? {
            None => parts[0] = Some(PartOpts::from_lua_table(opts)?),
            Some(list) => {
                if opts.contains_key("slide_ms")? {
                    return Err(mlua::Error::runtime(STEP_SLIDE_MS_RETIRED));
                }
                let n = list.raw_len();
                if n == 0 {
                    return Err(mlua::Error::runtime(
                        "an instrument needs a part, but `parts` is empty",
                    ));
                }
                if n > MAX_PARTS {
                    return Err(mlua::Error::runtime(format!(
                        "an instrument has at most two parts, but `parts` lists {n}"
                    )));
                }
                for (i, slot) in parts.iter_mut().enumerate().take(n) {
                    let part = list.get::<mlua::Table>(i + 1).map_err(|_| {
                        mlua::Error::runtime(format!("part {} is not a table", i + 1))
                    })?;
                    *slot = Some(PartOpts {
                        pan: part.get::<Option<f32>>("pan")?,
                        ..PartOpts::from_lua_table(&part)?
                    });
                }
            }
        }
        let freq_hz = opts.get::<Option<f32>>("freq")?;
        if let Some(hz) = freq_hz.filter(|hz| !hz.is_finite()) {
            return Err(mlua::Error::runtime(format!(
                "freq must be a finite number of Hz, got {hz}"
            )));
        }
        Ok(Self {
            freq_hz,
            volume: opts.get::<Option<f32>>("volume")?,
            reverb: opts.get::<Option<f32>>("reverb")?,
            delay_send: opts.get::<Option<f32>>("delay_send")?,
            pan: opts.get::<Option<f32>>("pan")?,
            parts,
        })
    }

    /// Resolves a InstrumentOpts into a fully-defaulted Instrument on `bus`: base
    /// pitch 440 Hz, volume 1, and each part resolved by
    /// [`PartOpts::resolve`].
    pub fn resolve(self, id: u32, bus: Bus) -> Instrument {
        // The reader refuses a non-finite pitch; one built elsewhere plays
        // the default rather than poison the mix.
        let freq_hz = self.freq_hz.filter(|hz| hz.is_finite()).unwrap_or(440.0);
        let mut parts = self.parts;
        if parts.iter().all(Option::is_none) {
            parts[0] = Some(PartOpts::default());
        }
        let parts = parts.map(|p| p.map(PartOpts::resolve));
        Instrument {
            id,
            owner: 0,
            freq_hz,
            volume: self.volume.unwrap_or(1.0),
            glide_from_semitones: 0.0,
            glide_ms: 0.0,
            tempo_bpm: DEFAULT_TEMPO_BPM,
            parts,
            bus,
            // A level that is no number plays dry rather than poison the
            // send.
            reverb: crate::plaits::unit(self.reverb.unwrap_or(0.0)),
            delay_send: crate::plaits::unit(self.delay_send.unwrap_or(0.0)),
            pan: resolve_pan(self.pan),
        }
    }
}

/// A `pan` key's value: `0` when unset, clamped to `-1.0..=1.0`, and
/// centred when it is no number.
fn resolve_pan(pan: Option<f32>) -> f32 {
    clamp_pan(pan.unwrap_or(0.0))
}

/// `pan` clamped to `-1.0..=1.0`, a NaN centred.
pub(crate) fn clamp_pan(pan: f32) -> f32 {
    if pan.is_nan() {
        0.0
    } else {
        pan.clamp(-1.0, 1.0)
    }
}

/// The left and right gains of a part at `pan` (ADR 0031): equal power,
/// at unity in the centre, so a centred voice plays exactly as the mono
/// mix did and a hard-panned one is `√2` on its side.
fn pan_gains(pan: f32) -> (f32, f32) {
    // The centre and the ends exactly: `cos(π/2)` in f32 isn't 0.
    if pan == 0.0 {
        return (1.0, 1.0);
    }
    if pan <= -1.0 {
        return (std::f32::consts::SQRT_2, 0.0);
    }
    if pan >= 1.0 {
        return (0.0, std::f32::consts::SQRT_2);
    }
    let theta = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
    let (sin, cos) = theta.sin_cos();
    (
        std::f32::consts::SQRT_2 * cos,
        std::f32::consts::SQRT_2 * sin,
    )
}

/// Whether a part's source shapes its own loudness over a note: a sample
/// (`sample`), which ends when it runs out, or a model that does
/// ([`plaits::shapes_own_decay`](crate::plaits::shapes_own_decay)).
pub(crate) fn part_shapes_own_decay(sample: bool, model: Model, speaks_words: bool) -> bool {
    sample || crate::plaits::shapes_own_decay(model, speaks_words)
}

impl PartOpts {
    /// Reads one part's keys from a `synth.*` options table (see
    /// [`InstrumentOpts::from_lua_table`]), all but `pan`: only a `parts`
    /// entry's is the part's, and this table may be a flat instrument.
    pub fn from_lua_table(opts: &mlua::Table) -> mlua::Result<Self> {
        for key in ["wave", "param"] {
            if !opts.get::<mlua::Value>(key)?.is_nil() {
                return Err(mlua::Error::runtime(format!(
                    "`{key}` belongs to the waveforms instruments replaced: a part plays a \
                     `model` such as synth.VA; {MIGRATE_HINT}"
                )));
            }
        }
        let model = opts.get::<Option<i32>>("model")?;
        let sample = opts
            .get::<Option<String>>("sample")?
            .map(|stem| SampleName::intern(&stem))
            .transpose()
            .map_err(mlua::Error::runtime)?;
        if sample.is_some() && model.is_some() {
            return Err(mlua::Error::runtime(
                "a part plays a `model` or a `sample`, not both",
            ));
        }
        let sample_controls = SampleControlOpts::from_lua_table(opts)?;
        if let Some(m) = model
            && Model::from_i32(m).is_none()
        {
            return Err(mlua::Error::runtime(format!(
                "unknown synth model {m}: use a model constant such as synth.VA"
            )));
        }
        let shape = opts.get::<Option<i32>>("shape")?;
        if let Some(s) = shape
            && ModShape::from_lua_value(s).is_none()
        {
            return Err(mlua::Error::runtime(format!(
                "unknown shape {s}: use synth.AHD, synth.ADSR or synth.DRUM"
            )));
        }
        let dx7 = opts
            .get::<Option<String>>("dx7")?
            .map(|s| read_dx7(&s))
            .transpose()
            .map_err(mlua::Error::runtime)?;
        let words = read_words(opts)?;
        let filter = opts.get::<Option<i32>>("filter")?;
        if let Some(f) = filter
            && FilterType::from_i32(f).is_none()
        {
            return Err(mlua::Error::runtime(format!(
                "unknown synth filter {f}: use a filter constant such as synth.LOWPASS"
            )));
        }
        Ok(Self {
            filter,
            cutoff: opts.get::<Option<f32>>("cutoff")?,
            resonance: opts.get::<Option<f32>>("resonance")?,
            amp: opts.get::<Option<f32>>("amp")?,
            aux: opts.get::<Option<f32>>("aux")?,
            degrade: opts.get::<Option<f32>>("degrade")?,
            low_pass_gate: opts.get::<Option<bool>>("low_pass_gate")?,
            gate_decay: opts.get::<Option<f32>>("gate_decay")?,
            gate_colour: opts.get::<Option<f32>>("gate_color")?,
            model,
            sample,
            sample_controls,
            dx7,
            words,
            harmonics: opts.get::<Option<f32>>("harmonics")?,
            timbre: opts.get::<Option<f32>>("timbre")?,
            morph: opts.get::<Option<f32>>("morph")?,
            shape,
            attack_ms: opts.get::<Option<f32>>("attack")?,
            hold_ms: opts.get::<Option<f32>>("hold")?,
            decay_ms: opts.get::<Option<f32>>("decay")?,
            sustain: opts.get::<Option<f32>>("sustain")?,
            release_ms: opts.get::<Option<f32>>("release")?,
            slide_semitones: opts.get::<Option<f32>>("slide")?,
            slide_ms: opts.get::<Option<f32>>("slide_ms")?,
            mods: read_mods(opts)?,
            transpose: opts.get::<Option<f32>>("transpose")?,
            detune: opts.get::<Option<f32>>("detune")?,
            pin_hz: opts.get::<Option<f32>>("pin")?,
            delay_ms: opts.get::<Option<f32>>("delay")?,
            pan: None,
        })
    }

    /// Resolves one part of an instrument. The model defaults to virtual
    /// analog; unspecified fields use engine defaults; shape defaults to 0 (AHD);
    /// a model's controls default to 0.5; its tone defaults to open,
    /// ungated, full level on the main output; out-of-range values are
    /// clamped, and a pin that isn't a positive pitch is no pin.
    pub fn resolve(self) -> Part {
        let (shape, env) = self.envelope();
        // A slide lasts the decay unless timed; a held level has none.
        let slide_ms = self.slide_ms.unwrap_or(if self.self_shaped() {
            EnvSpec::default_ahd().decay_ms
        } else {
            env.decay_ms
        });
        let mods = self.mods.unwrap_or_else(|| {
            let level = if self.self_shaped() {
                ModSpec::self_shaped()
            } else {
                ModSpec::envelope(shape, env, ModDest::Level, 1.0)
            };
            ModSlots::short_form(level, self.slide_semitones.unwrap_or(0.0), slide_ms)
        });
        Part {
            mods,
            slide_ms,
            model: self.model_settings(self.model()),
            sample: self.sample.map(|name| self.sample_controls.settings(name)),
            tone: ToneSettings {
                filter: self.filter.and_then(FilterType::from_i32),
                cutoff: unit(self.cutoff, 1.0),
                resonance: unit(self.resonance, 0.0),
                amp: self
                    .amp
                    .filter(|v| !v.is_nan())
                    .unwrap_or(1.0)
                    .clamp(0.0, MAX_PART_AMP),
                aux: unit(self.aux, 0.0),
                degrade: Fraction::new(self.degrade.unwrap_or(0.0)),
                low_pass_gate: self.gated().then(|| self.gate_settings()),
            },
            transpose: finite_or_zero(self.transpose),
            detune_cents: finite_or_zero(self.detune),
            pin_hz: self.pin_hz.filter(|hz| hz.is_finite() && *hz > 0.0),
            delay_ms: finite_or_zero(self.delay_ms).max(0.0),
            pan: resolve_pan(self.pan),
        }
    }

    /// What the part's controls and DX7 voice set on `model`: each control
    /// `0.5` when unset, clamped to `0.0..=1.0`; the first shipped DX7
    /// voice when none is named.
    pub fn model_settings(&self, model: Model) -> ModelSettings {
        ModelSettings {
            model,
            harmonics: control(self.harmonics),
            timbre: control(self.timbre),
            morph: control(self.morph),
            dx7: self.dx7.unwrap_or_default(),
            words: self.words,
        }
    }

    /// The low-pass gate's decay and colour, whether or not it is on: each
    /// `0.5` when unset, clamped to `0.0..=1.0`.
    pub fn gate_settings(&self) -> GateSettings {
        GateSettings {
            decay: unit(self.gate_decay, 0.5),
            colour: unit(self.gate_colour, 0.5),
        }
    }

    /// The part's model: the one it names, else virtual analog.
    pub fn model(&self) -> Model {
        self.model.and_then(Model::from_i32).unwrap_or(Model::Va)
    }

    /// Whether the part's source shapes its own loudness over a note
    /// ([`ModelSettings::shapes_own_decay`]): a drum, say, the speech
    /// model speaking a word, or a sample, which ends when it runs out.
    fn shapes_own_decay(&self) -> bool {
        part_shapes_own_decay(self.sample.is_some(), self.model(), self.words.is_some())
    }

    /// Whether the part runs through a low-pass gate: asked for, and not a
    /// model that shapes its own decay, which Plaits never gates.
    fn gated(&self) -> bool {
        self.low_pass_gate.unwrap_or(false) && !self.shapes_own_decay()
    }

    /// Whether something other than an envelope shapes the part's level (a
    /// model that shapes its own decay, or the low-pass gate) and it sets
    /// no envelope of its own, so it takes [`EnvSpec::self_shaped`].
    pub(crate) fn self_shaped(&self) -> bool {
        let sets_envelope = self.mods.is_some()
            || [
                self.attack_ms,
                self.hold_ms,
                self.decay_ms,
                self.sustain,
                self.release_ms,
            ]
            .iter()
            .any(Option::is_some)
            || self.shape.is_some();
        !sets_envelope && (self.gated() || self.shapes_own_decay())
    }

    /// The short form's envelope: its shape (AHD unless set) and times,
    /// each defaulting as [`EnvSpec::default_ahd`] has it. A model that
    /// shapes its own decay, or a gated part, given none of them, takes
    /// [`EnvSpec::self_shaped`] instead.
    pub fn envelope(&self) -> (ModShape, EnvSpec) {
        if self.self_shaped() {
            return (ModShape::Adsr, EnvSpec::self_shaped());
        }
        let env = EnvSpec::with_defaults(|key| match key {
            "attack" => self.attack_ms,
            "hold" => self.hold_ms,
            "decay" => self.decay_ms,
            "sustain" => self.sustain,
            _ => self.release_ms,
        });
        (ModShape::from_i32(self.shape.unwrap_or(0)), env)
    }
}

/// The short form's keys: the envelope and slide a `mods` list replaces.
const SHORT_FORM_KEYS: [&str; 7] = [
    "shape", "attack", "hold", "decay", "sustain", "release", "slide",
];

/// The keys that time a `mods` entry's envelope, and those that time its
/// LFO.
const MOD_ENVELOPE_KEYS: [&str; 6] = ["shape", "attack", "hold", "decay", "sustain", "release"];
const MOD_LFO_KEYS: [&str; 2] = ["rate", "sync"];

/// The key of a level envelope that closes its part's model gate
/// ([`ModSpec::model_gate_ms`]).
pub(crate) const MODEL_GATE_KEY: &str = "model_gate";

/// Reads an options table's `mods` list: up to [`MOD_SLOTS`] tables, each
/// an envelope `{ shape, dest, amount, attack, hold, decay, sustain,
/// release }` or, with an `lfo` shape, an LFO `{ lfo, rate | sync, dest,
/// amount }`. A missing field takes its default: an AHD shape aimed at the
/// level, amount 1, and [`EnvSpec::default_ahd`]'s times, or an LFO of
/// [`DEFAULT_LFO_HZ`]. `None` without the key.
fn read_mods(opts: &mlua::Table) -> mlua::Result<Option<ModSlots>> {
    let err = |msg: String| Err(mlua::Error::runtime(msg));
    let list = match opts.get::<mlua::Value>("mods")? {
        mlua::Value::Nil => return Ok(None),
        mlua::Value::Table(t) => t,
        v => {
            return err(format!(
                "mods must be a list of tables, got a {}",
                v.type_name()
            ));
        }
    };
    for key in SHORT_FORM_KEYS {
        if !opts.get::<mlua::Value>(key)?.is_nil() {
            return err(format!(
                "`{key}` sets the envelope `mods` replaces: put it in a modulator"
            ));
        }
    }
    let count = list.raw_len();
    if count > MOD_SLOTS {
        return err(format!(
            "a part has at most {MOD_SLOTS} modulators, got {count}"
        ));
    }
    let mut slots = ModSlots::default();
    for (i, m) in list.sequence_values::<mlua::Table>().enumerate() {
        let m = m?;
        let n = i + 1;
        let dest = match m.get::<Option<i32>>("dest")? {
            None => ModDest::Level,
            Some(v) => match ModDest::from_lua_value(v) {
                Some(d) => d,
                None => {
                    return err(format!(
                        "modulator {n}: unknown dest {v}: use synth.LEVEL, synth.PITCH, ..."
                    ));
                }
            },
        };
        let amount = m.get::<Option<f32>>("amount")?.unwrap_or(1.0);
        if let Some(v) = m.get::<Option<i32>>("lfo")? {
            let Some(shape) = LfoShape::from_lua_value(v) else {
                return err(format!(
                    "modulator {n}: unknown lfo {v}: use synth.LFO_SINE, synth.LFO_SQUARE, ..."
                ));
            };
            if !m.get::<mlua::Value>(MODEL_GATE_KEY)?.is_nil() {
                return err(format!(
                    "modulator {n}: `{MODEL_GATE_KEY}` goes on an envelope, not an LFO"
                ));
            }
            for key in MOD_ENVELOPE_KEYS {
                if !m.get::<mlua::Value>(key)?.is_nil() {
                    return err(format!(
                        "modulator {n}: `{key}` times an envelope, not an LFO"
                    ));
                }
            }
            let rate = match (m.get::<Option<f32>>("rate")?, m.get::<Option<i32>>("sync")?) {
                (Some(_), Some(_)) => {
                    return err(format!(
                        "modulator {n}: an LFO takes `rate` or `sync`, not both"
                    ));
                }
                (Some(hz), None) => LfoRate::Hz(hz),
                (None, Some(v)) => match lfo_sync_beats(v) {
                    Some(beats) => LfoRate::Beats(beats),
                    None => {
                        return err(format!(
                            "modulator {n}: unknown sync {v}: use synth.SYNC_1_4, synth.SYNC_1_8, ..."
                        ));
                    }
                },
                (None, None) => LfoRate::Hz(DEFAULT_LFO_HZ),
            };
            slots.push(ModSpec::lfo(shape, rate, dest, amount));
            continue;
        }
        for key in MOD_LFO_KEYS {
            if !m.get::<mlua::Value>(key)?.is_nil() {
                return err(format!(
                    "modulator {n}: `{key}` times an LFO: set `lfo` to an LFO shape"
                ));
            }
        }
        let shape = match m.get::<Option<i32>>("shape")? {
            None => ModShape::Ahd,
            Some(v) => match ModShape::from_lua_value(v) {
                Some(s) => s,
                None => return err(format!("modulator {n}: unknown shape {v}")),
            },
        };
        let env = EnvSpec::read(|key| m.get::<Option<f32>>(key))?;
        let model_gate_ms = match m.get::<Option<f32>>(MODEL_GATE_KEY)? {
            Some(_) if dest != ModDest::Level => {
                return err(format!(
                    "modulator {n}: `{MODEL_GATE_KEY}` goes on an envelope aimed at synth.LEVEL"
                ));
            }
            ms => ms.map(|ms| ms.max(0.0)),
        };
        slots.push(ModSpec {
            model_gate_ms,
            ..ModSpec::envelope(shape, env, dest, amount)
        });
    }
    Ok(Some(slots))
}

/// The DX7 voice a `dx7` option names: a shipped voice's name or the hex
/// digits `nekomata dx7` prints, registered for note-ons to carry.
fn read_dx7(s: &str) -> Result<dx7::Dx7VoiceId, String> {
    if let Some(id) = dx7::shipped_id(s) {
        return Ok(id);
    }
    let voice = dx7::Dx7Voice::from_hex(s).map_err(|e| {
        format!(
            "dx7 must name a shipped DX7 voice ({}) or hold a voice's hex digits from `nekomata dx7`: {e}",
            dx7::shipped_names()
        )
    })?;
    dx7::register(voice)
}

/// Reads a part's `words`: a list of strings, each one word's hex digits
/// as `nekomata word` writes them, registered for note-ons to carry. `None`
/// without the key.
fn read_words(opts: &mlua::Table) -> mlua::Result<Option<lpc_words::WordBankId>> {
    let err = |msg: String| mlua::Error::runtime(format!("words: {msg}"));
    let list = match opts.get::<mlua::Value>("words")? {
        mlua::Value::Nil => return Ok(None),
        mlua::Value::Table(t) => t,
        v => {
            return Err(err(format!(
                "must be a list of words from `nekomata word`, got a {}",
                v.type_name()
            )));
        }
    };
    let mut words = Vec::new();
    for (i, word) in list.sequence_values::<mlua::Value>().enumerate() {
        let n = i + 1;
        let mlua::Value::String(hex) = word? else {
            return Err(err(format!("word {n} is not a string")));
        };
        let hex = hex.to_str()?;
        words.push(lpc_words::word_from_hex(&hex).map_err(|e| err(format!("word {n}: {e}")))?);
    }
    lpc_words::register(words).map(Some).map_err(err)
}

/// A model control as a patch sets it: `0.5` when unset, clamped to
/// `0.0..=1.0` (a NaN reads as unset).
fn control(v: Option<f32>) -> f32 {
    unit(v, 0.5)
}

/// A `0.0..=1.0` control: `default` when unset, else clamped (a NaN reads
/// as unset).
fn unit(v: Option<f32>, default: f32) -> f32 {
    v.filter(|v| !v.is_nan()).unwrap_or(default).clamp(0.0, 1.0)
}

/// `v`, or `0` when unset or not finite.
fn finite_or_zero(v: Option<f32>) -> f32 {
    v.filter(|v| v.is_finite()).unwrap_or(0.0)
}

/// A resolved note-on: one instrument, `Copy` so it crosses the ring
/// without allocation. `id` ties a later note-off / set-param back to this
/// voice.
#[derive(Debug, Clone, Copy)]
pub struct Instrument {
    pub id: u32,
    /// Owning song id, so a song can stop only its own voices.
    pub owner: u64,
    /// Base frequency in Hz: the note. Every unpinned part plays at its
    /// offset from it; set-param retargets it.
    pub freq_hz: f32,
    /// Amplitude `0.0..=1.0`, applied on top of every part.
    pub volume: f32,
    /// Glide start, in semitones from `freq_hz`: the unpinned parts start
    /// this far away and ramp to their own pitch over `glide_ms` (a
    /// `PSL` step command's glide, ADR 0025). Adds to each part's bend. `0`
    /// means no glide.
    pub glide_from_semitones: f32,
    /// Glide window in ms.
    pub glide_ms: f32,
    /// The tempo synced LFOs keep: the song's, or
    /// [`DEFAULT_TEMPO_BPM`] for a sound effect.
    pub tempo_bpm: f32,
    /// The parts, in order; `None` slots are unused.
    pub parts: [Option<Part>; MAX_PARTS],
    /// Which master volume bus this voice rides (Sfx / Music slider).
    pub bus: Bus,
    /// How much of the voice feeds the reverb **send**, `0.0..=1.0`, after
    /// its volume and bus slider (ADR 0027). `0` plays dry.
    pub reverb: f32,
    /// How much of the voice feeds the delay **send**, likewise.
    pub delay_send: f32,
    /// Where the voice sits between left (`-1`) and right (`1`)
    /// (ADR 0031); each part adds its own [`Part::pan`]. The sends hear
    /// the voice after both (ADR 0032).
    pub pan: f32,
}

/// One resolved part of a note-on: what it plays, its modulators, and
/// where it sits against the note.
#[derive(Debug, Clone, Copy)]
pub struct Part {
    /// The modulator slots: the level envelope, the pitch slide and any
    /// other contour the part aims at its parameters.
    pub mods: ModSlots,
    /// The part's slide window in ms (its own `slide_ms`, defaulting to
    /// the decay).
    #[cfg_attr(
        not(any(desktop, test)),
        expect(
            dead_code,
            reason = "only the desktop instrument editor and migrate read it"
        )
    )]
    pub slide_ms: f32,
    /// The Plaits model the part plays, and its controls. A sample part
    /// plays no model, so this goes unheard.
    pub model: ModelSettings,
    /// The sample the part plays in place of its model, if any.
    pub(crate) sample: Option<SampleSettings>,
    /// The model's filter, amp, aux crossfade and low-pass gate.
    pub tone: ToneSettings,
    /// Semitones from the note.
    pub transpose: f32,
    /// Cents from the note, on top of `transpose`.
    pub detune_cents: f32,
    /// A fixed pitch in Hz: the part ignores the note, set-param pitch and
    /// glides, and plays this (its own pitch modulators still bend it).
    pub pin_hz: Option<f32>,
    /// How long after the note-on the part starts, in ms.
    pub delay_ms: f32,
    /// How far the part sits from the instrument's pan, `-1.0..=1.0`
    /// (ADR 0032).
    pub pan: f32,
}

/// One of a playing voice's sound controls a song can move (ADR 0024):
/// a part's ten continuous ones (the model's three, the filter's two and
/// the aux mix, a sample's three, ADR 0033, then the degrade), set on
/// every part, then a sample
/// part's two choices, its slice and play mode, then the voice's own pan
/// offset (ADR 0031) and its two send levels (ADR 0027). A model part
/// ignores the sample's controls and a sample part the model's. A game
/// moves the pan alone (`synth.set_pan`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundControl {
    Harmonics,
    Timbre,
    Morph,
    Cutoff,
    Resonance,
    Aux,
    /// Where a sample part's stretch starts, `0.0..=1.0` (a song's `STA`).
    Start,
    /// Where its loop starts (`LOP`).
    LoopStart,
    /// How long its stretch is (`LEN`).
    Length,
    /// How far a part, of a model or a sample, lowers its sample rate
    /// (`DEG`).
    Degrade,
    /// The slice a sliced sample part plays, from 0, cued from its start
    /// (`SLI`); a slice past its last, or an unsliced part, keeps playing
    /// what it plays. `None` changes nothing: a cue isn't undone.
    Slice,
    /// A sample part's play mode, numbered as [`PlayMode::LUA_CONSTS`]
    /// (`PLY`); `None` puts back the part's own.
    PlayMode,
    /// How far the voice sits from its instrument's pan, `-1.0..=1.0`.
    Pan,
    /// How much of the voice feeds the reverb send, `0.0..=1.0`, in place
    /// of its instrument's `reverb` (a song's `SRV`).
    ReverbSend,
    /// How much of the voice feeds the delay send, `0.0..=1.0`, in place
    /// of its instrument's `delay_send` (a song's `SDL`).
    DelaySend,
}

impl SoundControl {
    /// Every control, in declaration order.
    pub const ALL: [Self; 15] = [
        Self::Harmonics,
        Self::Timbre,
        Self::Morph,
        Self::Cutoff,
        Self::Resonance,
        Self::Aux,
        Self::Start,
        Self::LoopStart,
        Self::Length,
        Self::Degrade,
        Self::Slice,
        Self::PlayMode,
        Self::Pan,
        Self::ReverbSend,
        Self::DelaySend,
    ];

    /// The continuous controls each part holds, in declaration order:
    /// [`PartVoice::sound`]'s, which [`index`](Self::index) reads.
    const PART: [Self; 10] = [
        Self::Harmonics,
        Self::Timbre,
        Self::Morph,
        Self::Cutoff,
        Self::Resonance,
        Self::Aux,
        Self::Start,
        Self::LoopStart,
        Self::Length,
        Self::Degrade,
    ];

    /// The control's place in [`ALL`](Self::ALL), and for a part's
    /// controls in its sound ramps.
    const fn index(self) -> usize {
        self as usize
    }

    /// The value a step command's byte sets: `0x00..=0xFF` over
    /// `0.0..=1.0` for a part's continuous controls and the send levels;
    /// for pan `0x80` is the centre, `0x00` hard left and `0xFF` hard
    /// right, as on the M8; the slice and play mode take the byte as
    /// their number.
    pub fn value_of_byte(self, value: u8) -> f32 {
        match self {
            Self::Pan if value >= 0x80 => f32::from(value - 0x80) / 127.0,
            Self::Pan => f32::from(value) / 128.0 - 1.0,
            Self::Slice | Self::PlayMode => f32::from(value),
            _ => f32::from(value) / 255.0,
        }
    }

    /// The note-on value `part` gives this control, for a part's own
    /// ([`PART`](Self::PART)); a model part's sample controls, and the
    /// controls that aren't a part's ramps, read 0.
    fn home(self, part: &Part) -> f32 {
        let sample = |f: fn(&SampleSettings) -> f32| part.sample.as_ref().map_or(0.0, f);
        match self {
            Self::Harmonics => part.model.harmonics,
            Self::Timbre => part.model.timbre,
            Self::Morph => part.model.morph,
            Self::Cutoff => part.tone.cutoff,
            Self::Resonance => part.tone.resonance,
            Self::Aux => part.tone.aux,
            Self::Start => sample(|s| s.start.get()),
            Self::LoopStart => sample(|s| s.loop_start.get()),
            Self::Length => sample(|s| s.length.get()),
            Self::Degrade => part.tone.degrade.get(),
            // Choices, not ramps: `PartVoice::set_sound` sets them.
            Self::Slice | Self::PlayMode => 0.0,
            // The voice's own, not a part's: `Voice::from_patch` starts it
            // on the instrument's pan and send levels.
            Self::Pan | Self::ReverbSend | Self::DelaySend => 0.0,
        }
    }
}

// `index` counts on `ALL` and `PART` keeping declaration order.
const _: () = {
    let mut i = 0;
    while i < SoundControl::ALL.len() {
        assert!(SoundControl::ALL[i].index() == i);
        if i < SoundControl::PART.len() {
            assert!(SoundControl::PART[i].index() == i);
        }
        i += 1;
    }
};

/// How a song's pitch command keeps moving a playing voice's pitch
/// until its next note (ADR 0023), around the note and any glide.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PitchMotion {
    /// Bend steadily from where the bend is now (`PBN`), up with a
    /// positive rate, down with a negative one, at most
    /// [`MAX_BEND_SEMITONES`] either way.
    Bend { semitones_per_second: f32 },
    /// Swing the pitch `semitones` either side, `hz` times a second
    /// (`PVB`); a new one keeps the swing's phase.
    Vibrato { hz: f32, semitones: f32 },
    /// No bend and no vibrato: back on the note.
    Reset,
}

/// How far a `PBN` bend goes at most, in semitones either way.
pub const MAX_BEND_SEMITONES: f32 = 48.0;

/// An event from the game thread to the audio thread.
// A note-on is the big one (its modulator slots); boxing it would allocate
// per note, and the ring must stay allocation-free, so every slot is sized
// for it.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Copy)]
pub enum Event {
    /// Start (or retrigger) the voice identified by `Instrument::id`.
    NoteOn(Instrument),
    /// The note ends (a song step's note-off): drop the gate on this
    /// voice (-> release). A part still waiting out its delay starts on
    /// time and plays the note as long as it was held, then releases. A
    /// no-op if no live voice matches.
    NoteOff { id: u32 },
    /// Stop this voice (`synth.stop`): drop its gate and cancel any part
    /// still waiting out its delay. A no-op if no live voice matches.
    Stop { id: u32 },
    /// Stop this voice dead (a song's `KIL` step command): it fades out
    /// over [`VOLUME_RAMP_MS`], so it doesn't click, instead of playing its
    /// release, then frees its slot. A no-op if no live voice matches.
    Kill { id: u32 },
    /// Drop the gate on every voice owned by this sequence, cancelling its
    /// delayed parts. A no-op if no live voice matches.
    StopOwner { owner: u64 },
    /// Live-update fields of the voice with this id; `None` fields are left
    /// unchanged. `freq_hz` glides click-free (phase is continuous);
    /// `volume` ramps over ~5 ms (ADR 0018); a non-finite one is ignored.
    /// A no-op if no live voice matches. Modulators and models are not
    /// retargetable mid-voice (the envelope is a running state machine),
    /// so they stay baked at note-on. Note: `freq_hz` is the
    /// voice's *base* frequency, the note: every unpinned part keeps its
    /// offset from it, and any active pitch `slide` bends around it
    /// — retuning a still-sliding voice rebases the bend. In practice slide
    /// is used on fire-and-forget one-shots and `set_freq` on un-slid
    /// sustained voices, so the two don't overlap.
    SetParam {
        id: u32,
        freq_hz: Option<f32>,
        volume: Option<f32>,
    },
    /// Legato glide: move a held voice from its current pitch to `freq_hz`
    /// over `glide_ms`, without a new attack (an `ARP` step command's step
    /// to its next note). Any bend carries on around the new pitch. A no-op
    /// if no live voice matches.
    Glide {
        id: u32,
        freq_hz: f32,
        glide_ms: f32,
    },
    /// Set the base of one sound control on every part of this voice to
    /// `value` (`0.0..=1.0`; a slice or play mode by its number), or with
    /// `None` back to the part's own value from its note-on (ADR 0024);
    /// the voice's own pan offset and send
    /// levels likewise, `None` putting back no offset and the
    /// instrument's levels. It ramps over [`VOLUME_RAMP_MS`] on a
    /// voice that has sounded, and lands at once on one that hasn't; the
    /// modulators keep adding on top. A non-finite value is ignored. A
    /// no-op if no live voice matches.
    SetSound {
        id: u32,
        control: SoundControl,
        value: Option<f32>,
    },
    /// Glide into `note` from voice `from` (a song's `PSL`, ADR 0025).
    /// While `from` still sounds, held and not killed, it moves legato:
    /// it glides from its pitch now to the note's over the note's
    /// `glide_ms`, takes its volume, and becomes `note.id`, with no new
    /// attack. Otherwise `from` is released and `note` starts as a
    /// note-on, gliding from its `glide_from_semitones`.
    GlideNote { from: u32, note: Instrument },
    /// Release every voice (e.g. on stop / scene change).
    StopAll,
    /// Start or stop a pitch command's bend or vibrato on this voice. A
    /// non-finite rate, speed or depth is ignored. A no-op if no live voice
    /// matches.
    PitchMotion { id: u32, motion: PitchMotion },
    /// Silence the sends' ringing tails at once (a reset, F5). Voices are
    /// left alone: post [`Event::StopAll`] too.
    ClearSends,
    /// Give the sends new settings (a project's `sends.lua`, loaded or
    /// saved). Tails already ringing keep going under them.
    SetSends(crate::sends::Sends),
    /// Start playing a song in song slot `slot`. The mixer uses both
    /// pointers until a stop or the song's end lets go of them; the song
    /// registry owns them and frees them once the mixer has.
    SongStart {
        slot: usize,
        player: *mut SongPlayer,
        song: *const Song,
    },
    /// Stop song `id` in `slot` and release its voices.
    SongStop { slot: usize, id: u64 },
    /// Send song `id` in `slot` to `row` at its playing row's end
    /// ([`SongPlayer::jump`]).
    SongJump { slot: usize, id: u64, row: usize },
}

/// One audio-thread-owned voice: a sounding instrument. Inactive voices are
/// free to claim.
struct Voice {
    active: bool,
    id: u32,
    owner: u64,
    /// Base (un-bent) frequency, the note; set-param retargets it. Each
    /// unpinned part plays at its offset from it.
    freq_hz: f32,
    /// Glide contour: a ramp-and-hold whose `0..1` output fades
    /// `glide_from_semitones` out to zero.
    glide: Envelope,
    /// Where the glide starts, in semitones from `freq_hz`; `0` = no glide.
    glide_from_semitones: f32,
    /// The volume the voice is playing at now; a set-param ramps it.
    volume: f32,
    /// Where a set-param volume ramp is heading.
    volume_target: f32,
    /// How much the ramp moves `volume` each sample.
    volume_step: f32,
    /// Samples left in the volume ramp; `0` = not ramping.
    volume_ramp_left: u32,
    /// Which master volume bus scales this voice (Sfx / Music slider).
    bus: Bus,
    /// How much of the voice, post-fader, feeds the reverb send: the
    /// instrument's `reverb`, or where a song's `SRV` moved it, ramping
    /// there.
    reverb: SoundRamp,
    /// How much of the voice, post-fader, feeds the delay send: the
    /// instrument's `delay_send`, or where a song's `SDL` moved it.
    delay_send: SoundRamp,
    /// The instrument's pan, `-1.0..=1.0`.
    pan: f32,
    /// Where a song's `PAN` or `synth.set_pan` moved the voice from
    /// `pan`, ramping there.
    pan_offset: SoundRamp,
    /// Note still held. Note-off clears it (-> release); AHD/DRUM self-terminate.
    gate: bool,
    /// Killed: fading out over the volume ramp, then done.
    killed: bool,
    /// Not rendered a sample yet: a sound change lands without a ramp.
    fresh: bool,
    /// A pitch command's bend and vibrato, on top of the glide.
    pitch: PitchMover,
    /// Monotonic claim order, for oldest-voice tie-break when stealing.
    seq: u64,
    /// Samples it has played since it started.
    age: u32,
    /// The instrument's parts; slots it doesn't use stay inactive.
    parts: [PartVoice; MAX_PARTS],
}

/// Where a voice's part adds its sound over a run of samples: a model and a
/// mono sample into `mono`, a stereo sample's sides into `left` and
/// `right`, all three as long.
struct PartMix<'a> {
    mono: &'a mut [f32],
    left: &'a mut [f32],
    right: &'a mut [f32],
    /// Where the part's [`ModDest::Pan`] modulators move its pan, on each
    /// sample.
    pan: &'a mut [f32],
}

impl PartMix<'_> {
    /// How many samples it holds.
    fn len(&self) -> usize {
        self.mono.len()
    }

    /// Its samples `range`.
    fn slice(&mut self, range: std::ops::Range<usize>) -> PartMix<'_> {
        PartMix {
            mono: &mut self.mono[range.clone()],
            left: &mut self.left[range.clone()],
            right: &mut self.right[range.clone()],
            pan: &mut self.pan[range],
        }
    }
}

/// One part of a sounding voice: its model, modulators and placement
/// against the voice's note.
struct PartVoice {
    /// Waiting out its delay or sounding. Cleared once its level has run
    /// out, when a release cancels it before it starts, and for unused
    /// slots.
    active: bool,
    /// Samples left before the part starts; counts down from note-on.
    delay_left: u32,
    /// The whole delay, in samples.
    delay_total: u32,
    /// For a part whose note ended while it waited out its delay: how much
    /// of the note it still plays once started, in samples, before its
    /// gate drops. `None` follows the voice's gate.
    note_left: Option<u32>,
    /// The model the part plays, rendered by its [`PartRenderer`]; `None`
    /// in an unused slot.
    model: Option<ModelSettings>,
    /// Whether the renderer still has to start `model`: set by a note-on,
    /// cleared by the part's first sample.
    model_pending: bool,
    /// Where a sample part is in its sample; silent for a model part.
    sample: SampleVoice,
    /// The frame a degraded model part holds, its main and aux outputs; a
    /// sample part's is in `sample`.
    hold: Hold,
    /// What the part does to its model's sound: filter, amp, aux
    /// crossfade, low-pass gate.
    tone: PartTone,
    /// The modulator slots; their level drives the part's gain and its
    /// lifetime, their pitch offset bends it.
    mods: Modulators,
    /// Semitones from the voice's note: transpose plus detune.
    offset_semitones: f32,
    /// The fixed pitch the part plays instead of the note, if pinned.
    pin_hz: Option<f32>,
    /// Whether the part ends once its sound falls silent: a model that
    /// shapes its own decay, or a part behind a low-pass gate, which a held
    /// level would otherwise keep alive.
    ends_on_silence: bool,
    /// Whether the part has sounded yet, so a slow start isn't silence.
    sounded: bool,
    /// Consecutive samples the part has been below [`SILENCE_LEVEL`].
    silent_samples: u32,
    /// Samples left before the part's own gate closes
    /// ([`ModSpec::model_gate_ms`]);
    /// `None` follows the note.
    gate_left: Option<u32>,
    /// The base of each of a part's sound controls, in
    /// [`SoundControl::PART`]'s order, which a song can move after note-on
    /// (ADR 0024).
    sound: [SoundRamp; SoundControl::PART.len()],
    /// How far the part sits from its voice's pan, `-1.0..=1.0`.
    pan: f32,
    /// The left and right gains of the part's place, kept so the mixer
    /// needn't recompute them each sample ([`Voice::place`]).
    pan_gains: (f32, f32),
    /// Whether a modulator moves the part's pan, so the mixer places it
    /// anew on each sample.
    pan_moves: bool,
}

/// The base of one of a part's sound controls: its note-on value, or
/// where a song's sound command moved it, ramping there.
#[derive(Debug, Clone, Copy)]
struct SoundRamp {
    /// The value the note-on gave it.
    home: f32,
    /// The base now.
    value: f32,
    /// Where the ramp is heading.
    target: f32,
    /// How much the ramp moves `value` each sample.
    step: f32,
    /// Samples left in the ramp; `0` = not ramping.
    left: u32,
}

impl SoundRamp {
    const fn at(home: f32) -> Self {
        Self {
            home,
            value: home,
            target: home,
            step: 0.0,
            left: 0,
        }
    }

    /// Heads for `target` (`None`: home), clamped to `0.0..=1.0`, over
    /// `samples`; `0` lands now.
    fn set(&mut self, target: Option<f32>, samples: u32) {
        self.set_within(target, samples, 0.0, 1.0);
    }

    /// [`set`](Self::set), clamping to `lo..=hi`.
    fn set_within(&mut self, target: Option<f32>, samples: u32, lo: f32, hi: f32) {
        self.target = target.map_or(self.home, |v| v.clamp(lo, hi));
        self.left = samples;
        if samples == 0 {
            self.value = self.target;
        } else {
            self.step = (self.target - self.value) / samples as f32;
        }
    }

    /// How far the base sits from its note-on value.
    fn moved_by(&self) -> f32 {
        self.value - self.home
    }

    fn advance(&mut self) {
        if self.left > 0 {
            self.left -= 1;
            self.value = if self.left == 0 {
                self.target
            } else {
                self.value + self.step
            };
        }
    }
}

/// A voice's bend and vibrato from song pitch commands (`PBN`, `PVB`):
/// semitones added to its pitch each sample.
#[derive(Debug, Clone, Copy)]
struct PitchMover {
    /// The bend now, in semitones.
    bend: f32,
    /// How much `bend` moves each sample.
    bend_step: f32,
    /// The vibrato's place in its cycle, `0..1`.
    phase: f32,
    /// How much `phase` moves each sample; `0` = no vibrato.
    phase_step: f32,
    /// How far the vibrato swings either side, in semitones.
    depth: f32,
}

impl PitchMover {
    const STILL: Self = Self {
        bend: 0.0,
        bend_step: 0.0,
        phase: 0.0,
        phase_step: 0.0,
        depth: 0.0,
    };

    fn set(&mut self, motion: PitchMotion) {
        let per_sample = 1.0 / SAMPLE_RATE as f32;
        match motion {
            PitchMotion::Bend {
                semitones_per_second,
            } if semitones_per_second.is_finite() => {
                self.bend_step = semitones_per_second * per_sample;
            }
            PitchMotion::Vibrato { hz, semitones } if hz.is_finite() && semitones.is_finite() => {
                self.phase_step = hz * per_sample;
                self.depth = semitones;
            }
            PitchMotion::Reset => *self = Self::STILL,
            _ => {}
        }
    }

    /// The semitones to add now; advances.
    fn next(&mut self) -> f32 {
        if self.bend_step == 0.0 && self.phase_step == 0.0 {
            return self.bend;
        }
        let now = self.now();
        self.bend = (self.bend + self.bend_step).clamp(-MAX_BEND_SEMITONES, MAX_BEND_SEMITONES);
        self.phase = (self.phase + self.phase_step).fract();
        now
    }

    /// The semitones it adds now, without advancing.
    fn now(&self) -> f32 {
        self.bend + self.depth * (std::f32::consts::TAU * self.phase).sin()
    }

    /// Stops: no bend, no vibrato. Returns the semitones it added.
    fn stop(&mut self) -> f32 {
        let now = self.now();
        *self = Self::STILL;
        now
    }
}

impl PartVoice {
    const fn silent() -> Self {
        Self {
            active: false,
            delay_left: 0,
            delay_total: 0,
            note_left: None,
            model: None,
            model_pending: false,
            sample: SampleVoice::silent(),
            hold: Hold::EMPTY,
            tone: PartTone::silent(),
            mods: Modulators::silent(),
            offset_semitones: 0.0,
            pin_hz: None,
            ends_on_silence: false,
            sounded: false,
            silent_samples: 0,
            gate_left: None,
            sound: [const { SoundRamp::at(0.0) }; SoundControl::PART.len()],
            pan: 0.0,
            pan_gains: (1.0, 1.0),
            pan_moves: false,
        }
    }

    /// A part about to play `p` for a note of `freq_hz`, its synced LFOs
    /// at `tempo_bpm`, a sample part's sample found in `samples` (one with
    /// none there, or a slice the note doesn't pick, stays silent). Owns
    /// the ms→samples delay conversion.
    fn from_part(p: &Part, freq_hz: f32, tempo_bpm: f32, samples: &SampleSlots) -> Self {
        let delay = (p.delay_ms * SAMPLE_RATE as f32 / 1000.0) as u32;
        let sample = p.sample.map(|s| {
            samples.get(s.name).map_or(SampleVoice::silent(), |data| {
                SampleVoice::start(data, &s, hz_to_note(freq_hz))
            })
        });
        Self {
            active: sample.is_none_or(|s| s.is_playing()),
            delay_left: delay,
            delay_total: delay,
            note_left: None,
            model: sample.is_none().then_some(p.model),
            model_pending: true,
            sample: sample.unwrap_or(SampleVoice::silent()),
            hold: Hold::EMPTY,
            tone: if sample.is_some() {
                PartTone::start_sample(p.tone)
            } else {
                PartTone::start_model(p.tone)
            },
            mods: Modulators::new(&p.mods, tempo_bpm),
            offset_semitones: p.transpose + p.detune_cents / 100.0,
            pin_hz: p.pin_hz,
            ends_on_silence: p.model.shapes_own_decay() || p.tone.low_pass_gate.is_some(),
            sounded: false,
            silent_samples: 0,
            gate_left: p
                .mods
                .model_gate_ms()
                .map(|ms| (ms * SAMPLE_RATE as f32 / 1000.0) as u32),
            sound: SoundControl::PART.map(|control| SoundRamp::at(control.home(p))),
            pan: clamp_pan(p.pan),
            // Its voice places it.
            pan_gains: (1.0, 1.0),
            pan_moves: p.mods.moves(ModDest::Pan),
        }
    }

    /// Renders the part's next `out.len()` samples, scaled by its level, adding
    /// them into `out` (a stereo sample into its sides), and advances it. The
    /// voice plays note `freq_hz`, bent on each sample by `glide_semis` (as
    /// long as `out`), with its note held while `gate`. The model plays through
    /// `renderer` (silent without one), its frames held while degraded, or the
    /// sample plays at the note's speed, then through the part's own tone, moved by its own modulators.
    /// Silent while waiting out its delay; clears `active` once its modulators
    /// finish, its sound falls silent or its sample runs out, and returns how
    /// many samples it played until then: all of them while it plays on, none
    /// if it had ended already.
    fn render(
        &mut self,
        out: &mut PartMix<'_>,
        freq_hz: f32,
        glide_semis: &[f32],
        gate: bool,
        mut renderer: Option<&mut PartRenderer>,
    ) -> usize {
        let n = out.len();
        if !self.active {
            return 0;
        }
        let wait = (self.delay_left as usize).min(n);
        self.delay_left -= wait as u32;
        let mut k = wait;
        if k < n
            && self.model_pending
            && let (Some(m), Some(renderer)) = (&self.model, renderer.as_deref_mut())
        {
            renderer.start_note(m);
            self.model_pending = false;
        }
        while k < n {
            // A run of samples ends where the model's block does, or the
            // sample's tone's: the controls step at block starts.
            let run = match (&self.model, renderer.as_deref()) {
                (Some(_), Some(r)) => r.block_left(),
                _ => self.tone.block_left(),
            };
            let end = n.min(k + run);
            k += self.render_run(
                &mut out.slice(k..end),
                freq_hz,
                &glide_semis[k..end],
                gate,
                renderer.as_deref_mut(),
            );
            if !self.active {
                return k;
            }
        }
        n
    }

    /// [`render`](Self::render) for a run of samples, at most a
    /// [`BLOCK_SIZE`], within one of the model's (or the tone's) blocks,
    /// past the part's delay.
    fn render_run(
        &mut self,
        out: &mut PartMix<'_>,
        freq_hz: f32,
        glide_semis: &[f32],
        gate: bool,
        renderer: Option<&mut PartRenderer>,
    ) -> usize {
        let mut level = [0.0f32; BLOCK_SIZE];
        let mut aux_offset = [0.0f32; BLOCK_SIZE];
        let mut degrade = [0.0f32; BLOCK_SIZE];
        let mut model_gate = [false; BLOCK_SIZE];
        let mut len = out.len();
        let mut done = false;
        // What the model and the filter read at a block's start: the
        // controls on the run's first sample.
        let mut controls = None;
        let mut filter = ToneOffsets::default();
        // A sample part reads its frames one at a time, at the note of
        // each sample.
        let sampled = self.sample.is_playing();
        let stereo = self.sample.is_stereo();
        let mut frames = [[0.0f32; BLOCK_SIZE]; 2];
        let mut first_note = ROOT_NOTE;
        // Only a song's sound command starts a ramp, never mid-run.
        let ramping = self.sound.iter().any(|ramp| ramp.left > 0);
        for k in 0..out.len() {
            // A note that ended while the part waited: it plays its length.
            let gate = match &mut self.note_left {
                Some(left) => {
                    let held = *left > 0;
                    *left = left.saturating_sub(1);
                    held
                }
                None => gate,
            };
            let mods = self.mods.tick(gate);
            level[k] = mods.level;
            // The model hears the note's gate, closed early once its own
            // runs out.
            model_gate[k] = gate && self.gate_left != Some(0);
            if let Some(left) = &mut self.gate_left {
                *left = left.saturating_sub(1);
            }
            let ramp = |control: SoundControl| self.sound[control.index()];
            // A sound command moves the base the modulators add to.
            let moved = |control, dest| mods.offset(dest) + ramp(control).moved_by();
            if k == 0 {
                filter = ToneOffsets {
                    cutoff: moved(SoundControl::Cutoff, ModDest::Cutoff),
                    resonance: moved(SoundControl::Resonance, ModDest::Resonance),
                };
            }
            aux_offset[k] = moved(SoundControl::Aux, ModDest::Aux);
            degrade[k] = ramp(SoundControl::Degrade).value + mods.offset(ModDest::Degrade);
            out.pan[k] = mods.offset(ModDest::Pan);
            if sampled {
                let (base_hz, semis) = self.placed(freq_hz, glide_semis[k]);
                // A slice plays at the sample's own pitch: the note picked it.
                let base = if self.sample.follows_note() || self.pin_hz.is_some() {
                    hz_to_note(base_hz)
                } else {
                    ROOT_NOTE
                };
                let note = base + semis + mods.offset(ModDest::Pitch);
                if k == 0 {
                    first_note = note;
                }
                let stretch = StretchOffsets {
                    start: moved(SoundControl::Start, ModDest::Start),
                    loop_start: moved(SoundControl::LoopStart, ModDest::LoopStart),
                    length: moved(SoundControl::Length, ModDest::Length),
                };
                match self.sample.next_frame(note, stretch, degrade[k]) {
                    Some((l, r)) => {
                        frames[0][k] = l;
                        frames[1][k] = r;
                    }
                    // The run ends on the silent sample it ran out on.
                    None => {
                        len = k + 1;
                        done = true;
                    }
                }
            } else if k == 0 {
                let (base_hz, semis) = self.placed(freq_hz, glide_semis[0]);
                // Plaits takes pitch in semitones, so the bend adds on.
                let semis = semis + mods.offset(ModDest::Pitch);
                let note = hz_to_note(base_hz) + semis;
                // The base is the note-on's, unless a sound command moved it.
                let moved =
                    |control, dest| (ramp(control).value + mods.offset(dest)).clamp(0.0, 1.0);
                controls = Some(Controls {
                    note,
                    harmonics: moved(SoundControl::Harmonics, ModDest::Harmonics),
                    timbre: moved(SoundControl::Timbre, ModDest::Timbre),
                    morph: moved(SoundControl::Morph, ModDest::Morph),
                    accent: DEFAULT_ACCENT,
                });
            }
            if ramping {
                for ramp in &mut self.sound {
                    ramp.advance();
                }
            }
            if done || self.mods.is_done() {
                len = k + 1;
                done = true;
                break;
            }
        }
        let mut raw = [[0.0f32; BLOCK_SIZE]; 2];
        let [raw_left, raw_right] = &mut raw;
        let (raw_left, raw_right) = (&mut raw_left[..len], &mut raw_right[..len]);
        if sampled && stereo {
            self.tone.render_frames(
                &frames[0][..len],
                &frames[1][..len],
                || filter,
                raw_left,
                raw_right,
            );
        } else if sampled {
            // A mono sample has no aux output: the crossfade hears it on
            // both sides.
            let s = &frames[0][..len];
            self.tone
                .render(s, s, &aux_offset[..len], || filter, || first_note, raw_left);
        } else if let (Some(_), Some(renderer), Some(controls)) = (&self.model, renderer, controls)
        {
            let (mut main, mut aux) = renderer.take(len, model_gate[0], || controls);
            if degrade[..len].iter().any(|&d| d > 0.0) {
                let [held_main, held_aux] = &mut frames;
                for k in 0..len {
                    let frame = (main[k], aux[k]);
                    (held_main[k], held_aux[k]) =
                        self.hold.next(degrade[k], || frame).unwrap_or(frame);
                }
                (main, aux) = (&held_main[..len], &held_aux[..len]);
            } else {
                self.hold = Hold::EMPTY;
            }
            self.tone.render(
                main,
                aux,
                &aux_offset[..len],
                || filter,
                || controls.note,
                raw_left,
            );
        }
        if self.ends_on_silence {
            let silent_at = (0..len).find(|&k| {
                let raw = if stereo {
                    (raw_left[k].abs() + raw_right[k].abs()) * 0.5
                } else {
                    raw_left[k]
                };
                self.fell_silent(raw, model_gate[k])
            });
            if let Some(k) = silent_at {
                len = k + 1;
                done = true;
            }
        }
        if sampled && stereo {
            for k in 0..len {
                out.left[k] += raw_left[k] * level[k];
                out.right[k] += raw_right[k] * level[k];
            }
        } else {
            for ((o, r), g) in out.mono.iter_mut().zip(&raw_left[..len]).zip(&level[..len]) {
                *o += r * g;
            }
        }
        if done {
            self.active = false;
        }
        len
    }

    /// Moves the part's `control` to `value` over `samples` (`None`: the
    /// note-on's). A slice cue restarts a sliced sample part on that
    /// slice, a part that ran out included, while its voice lives; a play
    /// mode that doesn't exist is ignored.
    fn set_sound(&mut self, control: SoundControl, value: Option<f32>, samples: u32) {
        match control {
            SoundControl::Slice => {
                if let Some(slice) = value
                    && self.sample.cue_slice(slice)
                    && !self.mods.is_done()
                {
                    self.active = true;
                }
            }
            SoundControl::PlayMode => match value {
                None => self.sample.set_play_mode(None),
                Some(v) => {
                    if let Some(mode) = PlayMode::from_lua_value(v as i32) {
                        self.sample.set_play_mode(Some(mode));
                    }
                }
            },
            _ => {
                if let Some(ramp) = self.sound.get_mut(control.index()) {
                    ramp.set(value, samples);
                }
            }
        }
    }

    /// Tracks the part's sound `raw`, before its level: true once it has
    /// sounded (or its model's gate has closed, so a part that never
    /// sounds still ends) and then stayed below [`SILENCE_LEVEL`] for
    /// [`SILENCE_MS`].
    fn fell_silent(&mut self, raw: f32, gate: bool) -> bool {
        let level = raw.abs();
        self.sounded |= level > SOUNDED_LEVEL;
        self.silent_samples = if level < SILENCE_LEVEL {
            self.silent_samples.saturating_add(1)
        } else {
            0
        };
        (self.sounded || !gate) && self.silent_samples >= SILENCE_SAMPLES
    }

    /// Where the part sits for the voice's note `freq_hz` bent by
    /// `glide_semis`: a base pitch in Hz and semitones from it, before its
    /// own pitch modulators. A pinned part ignores the note and its glide.
    /// Bending in semitones (linear in semitones = exponential in Hz)
    /// makes a steady glide.
    fn placed(&self, freq_hz: f32, glide_semis: f32) -> (f32, f32) {
        match self.pin_hz {
            Some(hz) => (hz, 0.0),
            None => (freq_hz, self.offset_semitones + glide_semis),
        }
    }

    /// Steal priority: the modulators' current level.
    fn steal_score(&self) -> f32 {
        if self.active { self.mods.level() } else { 0.0 }
    }
}

impl Voice {
    const fn silent() -> Self {
        Self {
            active: false,
            id: 0,
            owner: 0,
            freq_hz: 0.0,
            glide: Envelope::silent(),
            glide_from_semitones: 0.0,
            volume: 0.0,
            volume_target: 0.0,
            volume_step: 0.0,
            volume_ramp_left: 0,
            bus: Bus::Sfx,
            reverb: SoundRamp::at(0.0),
            delay_send: SoundRamp::at(0.0),
            pan: 0.0,
            pan_offset: SoundRamp::at(0.0),
            gate: false,
            killed: false,
            fresh: false,
            pitch: PitchMover::STILL,
            seq: 0,
            age: 0,
            parts: [const { PartVoice::silent() }; MAX_PARTS],
        }
    }

    /// Builds a live voice from a note-on patch, its sample parts playing
    /// what `samples` holds for them now. `seq` is the engine's claim
    /// counter, for the oldest-voice steal tie-break. Owns the volume clamp.
    fn from_patch(p: &Instrument, seq: u64, samples: &SampleSlots) -> Self {
        let mut voice = Self {
            active: true,
            id: p.id,
            owner: p.owner,
            freq_hz: p.freq_hz,
            glide: Envelope::ramp_hold(p.glide_ms),
            glide_from_semitones: if p.glide_ms > 0.0 {
                p.glide_from_semitones
            } else {
                0.0
            },
            volume: p.volume.clamp(0.0, 1.0),
            volume_target: p.volume.clamp(0.0, 1.0),
            volume_step: 0.0,
            volume_ramp_left: 0,
            bus: p.bus,
            reverb: SoundRamp::at(p.reverb),
            delay_send: SoundRamp::at(p.delay_send),
            pan: clamp_pan(p.pan),
            pan_offset: SoundRamp::at(0.0),
            gate: true,
            killed: false,
            fresh: true,
            pitch: PitchMover::STILL,
            seq,
            age: 0,
            parts: p.parts.map(|part| {
                part.map_or(PartVoice::silent(), |part| {
                    PartVoice::from_part(&part, p.freq_hz, p.tempo_bpm, samples)
                })
            }),
        };
        voice.place();
        voice
    }

    /// Renders the voice's next samples, the sum of its parts, each at its
    /// own place, scaled by its volume and by `bus_vol`, adding them into
    /// `mix`'s first `n` samples and, by its send levels, into its sends,
    /// and advances the voice. A model or a mono sample
    /// sounds the same on both sides; pan balances a stereo sample, each
    /// side keeping its own. `renderers` are the voice
    /// slot's part renderers, one per part. Self-clears `active` once every
    /// part has finished, so the mixer never touches voice internals; the
    /// samples after that stay as they were. Audio-thread only.
    fn render(
        &mut self,
        n: usize,
        mut renderers: Option<&mut [PartRenderer]>,
        bus_vol: f32,
        mix: &mut MixChunk,
    ) {
        // A killed voice ends with its fade.
        let n = if self.killed {
            n.min((self.volume_ramp_left as usize).max(1))
        } else {
            n
        };
        let mut glide = [0.0f32; MIX_CHUNK];
        let glide = &mut glide[..n];
        for g in glide.iter_mut() {
            *g = if self.glide_from_semitones != 0.0 {
                self.glide_from_semitones * (1.0 - self.glide.tick(true))
            } else {
                0.0
            } + self.pitch.next();
        }
        // Each part's mono sound, a stereo sample's sides, and where its
        // pan modulators move it.
        let mut sounds = [[[0.0f32; MIX_CHUNK]; 4]; MAX_PARTS];
        let mut played = 0;
        let mut playing = false;
        for (i, (part, [mono, left, right, pan])) in
            self.parts.iter_mut().zip(&mut sounds).enumerate()
        {
            let renderer = renderers.as_deref_mut().and_then(|r| r.get_mut(i));
            let mut out = PartMix {
                mono: &mut mono[..n],
                left: &mut left[..n],
                right: &mut right[..n],
                pan: &mut pan[..n],
            };
            let ran = part.render(&mut out, self.freq_hz, glide, self.gate, renderer);
            played = played.max(ran);
            playing |= part.active;
        }
        // The voice ends after the sample its last part did, or after its
        // first if none still played.
        let len = if playing { n } else { played.max(1) };
        let moving = self.parts.iter().any(|part| part.pan_moves);
        for k in 0..len {
            // Scaled by its bus volume before summing, so the Sfx and Music
            // sliders attenuate the right voices.
            let volume = self.volume;
            let fade = |(l, r): (f32, f32)| (l * volume * bus_vol, r * volume * bus_vol);
            let sides = sounds
                .each_ref()
                .map(|[mono, left, right, _]| (mono[k] + left[k], mono[k] + right[k]));
            self.fresh = false;
            if self.pan_offset.left > 0 {
                self.pan_offset.advance();
                self.place();
            }
            self.reverb.advance();
            self.delay_send.advance();
            if self.volume_ramp_left > 0 {
                self.volume_ramp_left -= 1;
                self.volume = if self.volume_ramp_left == 0 {
                    self.volume_target
                } else {
                    self.volume + self.volume_step
                };
            }
            let (l, r) = fade(
                sides
                    .iter()
                    .fold((0.0, 0.0), |(l, r), s| (l + s.0, r + s.1)),
            );
            let (l, r) = if !moving && self.parts_share_a_place() {
                // Panned once, after the sum: rounded as it always was, so
                // an instrument without part pans keeps its every bit.
                let (gain_l, gain_r) = self.parts[0].pan_gains;
                (l * gain_l, r * gain_r)
            } else {
                self.parts.iter().zip(sides).zip(&sounds).fold(
                    (0.0, 0.0),
                    |(l, r), ((part, side), [.., pan])| {
                        let (side_l, side_r) = fade(side);
                        let (gain_l, gain_r) = if part.pan_moves {
                            pan_gains(clamp_pan(self.place_of(part) + pan[k]))
                        } else {
                            part.pan_gains
                        };
                        (l + side_l * gain_l, r + side_r * gain_r)
                    },
                )
            };
            mix.left[k] += l;
            mix.right[k] += r;
            // The sends hear the voice where it sits: the delay each side,
            // the reverb both at once (ADR 0032).
            mix.reverb[k] += (l + r) * 0.5 * self.reverb.value;
            mix.delay_left[k] += l * self.delay_send.value;
            mix.delay_right[k] += r * self.delay_send.value;
        }
        if !playing || (self.killed && self.volume_ramp_left == 0) {
            self.active = false;
        }
    }

    /// Live-updates a sounding voice; `None` fields stay put. A new volume
    /// ramps in linearly over [`VOLUME_RAMP_MS`] from wherever the volume
    /// is now (mid-ramp included), so the change doesn't click. The ramp
    /// scales the output alongside the envelope, never through it.
    fn set_param(&mut self, freq_hz: Option<f32>, volume: Option<f32>) {
        // A non-finite pitch would poison the mix and its silence detection.
        if let Some(f) = freq_hz.filter(|f| f.is_finite()) {
            self.freq_hz = f;
        }
        // A NaN volume would poison the mix until the voice ends; a killed
        // voice stays on its way out.
        if let Some(v) = volume.filter(|v| v.is_finite() && !self.killed) {
            let target = v.clamp(0.0, 1.0);
            self.volume_target = target;
            self.volume_ramp_left = VOLUME_RAMP_SAMPLES;
            self.volume_step = (target - self.volume) / VOLUME_RAMP_SAMPLES as f32;
        }
    }

    /// Moves the base of `control` on every part to `value`, or with
    /// `None` back to each part's note-on value (the pan offset and send
    /// levels are the voice's own): over [`VOLUME_RAMP_MS`] from wherever
    /// it is now, or at once if the voice hasn't sounded.
    fn set_sound(&mut self, control: SoundControl, value: Option<f32>) {
        if value.is_some_and(|v| !v.is_finite()) {
            return;
        }
        let samples = if self.fresh { 0 } else { VOLUME_RAMP_SAMPLES };
        match control {
            SoundControl::Pan => {
                self.pan_offset.set_within(value, samples, -1.0, 1.0);
                self.place();
                return;
            }
            SoundControl::ReverbSend => return self.reverb.set(value, samples),
            SoundControl::DelaySend => return self.delay_send.set(value, samples),
            _ => {}
        }
        for part in &mut self.parts {
            part.set_sound(control, value, samples);
        }
    }

    /// Recomputes each part's pan gains from its place now: the
    /// instrument's pan, its own and the voice's offset, added together and
    /// then clamped (ADR 0032).
    fn place(&mut self) {
        for i in 0..self.parts.len() {
            self.parts[i].pan_gains = pan_gains(clamp_pan(self.place_of(&self.parts[i])));
        }
    }

    /// Where `part` sits before its pan modulators move it, unclamped: the
    /// instrument's pan, its own and the voice's offset.
    fn place_of(&self, part: &PartVoice) -> f32 {
        self.pan + part.pan + self.pan_offset.value
    }

    /// Whether every part sits at the same place, as they all do without
    /// part pans.
    fn parts_share_a_place(&self) -> bool {
        self.parts
            .iter()
            .all(|part| part.pan_gains == self.parts[0].pan_gains)
    }

    /// Starts a legato glide from wherever the pitch is now (mid-glide
    /// included) to `freq_hz`. The envelope keeps running: no new attack.
    fn glide_to(&mut self, freq_hz: f32, glide_ms: f32) {
        if !freq_hz.is_finite() {
            return;
        }
        let from = self.glide_now() + 12.0 * (self.freq_hz / freq_hz).log2();
        self.freq_hz = freq_hz;
        self.glide = Envelope::ramp_hold(glide_ms);
        self.glide_from_semitones = if glide_ms > 0.0 && from.is_finite() {
            from
        } else {
            0.0
        };
    }

    /// How far the glide still holds the pitch from the note, in
    /// semitones, without advancing it.
    fn glide_now(&self) -> f32 {
        if self.glide_from_semitones != 0.0 {
            self.glide_from_semitones * (1.0 - self.glide.current_gain())
        } else {
            0.0
        }
    }

    /// Stops the voice: drops the gate, sending every sounding part into
    /// release and cancelling the parts still waiting out their delay.
    fn release(&mut self) {
        self.gate = false;
        for part in &mut self.parts {
            if part.delay_left > 0 {
                part.active = false;
            }
        }
    }

    /// Stops the voice dead: no release, just a fade over the volume ramp
    /// so it doesn't click; `next_sample` frees it at the ramp's end.
    fn kill(&mut self) {
        self.release();
        self.killed = true;
        self.volume_target = 0.0;
        self.volume_ramp_left = VOLUME_RAMP_SAMPLES;
        self.volume_step = -self.volume / VOLUME_RAMP_SAMPLES as f32;
    }

    /// Ends the note: drops the gate, sending every sounding part into
    /// release; a part still waiting out its delay keeps the note for as
    /// long as it was held once it starts.
    fn note_off(&mut self) {
        if !self.gate {
            return;
        }
        self.gate = false;
        for part in &mut self.parts {
            if part.delay_left > 0 {
                part.note_left = Some(part.delay_total - part.delay_left);
            }
        }
    }

    /// Steal priority: the loudest part's level (quietest voice is stolen
    /// first, always whole). Volume is excluded so a held-but-turned-down
    /// voice isn't preferentially evicted.
    fn steal_score(&self) -> f32 {
        self.parts
            .iter()
            .map(PartVoice::steal_score)
            .fold(0.0, f32::max)
    }
}

/// Lock-free SPSC ring of [`Event`]s. One producer (game thread), one
/// consumer (audio thread). `head` is the consumer cursor, `tail` the
/// producer cursor; both increase monotonically and are masked into the
/// backing array. Full when `tail - head == RING_CAP`.
struct EventRing {
    buf: [UnsafeCell<Event>; RING_CAP],
    head: AtomicUsize,
    tail: AtomicUsize,
}

impl EventRing {
    const fn new() -> Self {
        Self {
            buf: [const { UnsafeCell::new(Event::StopAll) }; RING_CAP],
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
        }
    }

    /// Producer side. Returns `false` (dropping the event) if the ring is full.
    ///
    /// # Safety
    /// Must be called from the single producer thread only.
    #[cfg(test)]
    unsafe fn push(&self, ev: Event) -> bool {
        unsafe { self.push_counted(ev) }.is_some()
    }

    /// Producer side. Returns the event's sequence number (its position in
    /// the never-wrapping count of events), or `None` (dropping the event)
    /// if the ring is full.
    ///
    /// # Safety
    /// Must be called from the single producer thread only.
    unsafe fn push_counted(&self, ev: Event) -> Option<usize> {
        let tail = self.tail.load(Ordering::Relaxed);
        let head = self.head.load(Ordering::Acquire);
        if tail.wrapping_sub(head) >= RING_CAP {
            return None; // full
        }
        // SAFETY: this slot is owned by the producer until the release
        // store below publishes it; the consumer won't read past `tail`.
        unsafe { *self.buf[tail & RING_MASK].get() = ev };
        self.tail.store(tail.wrapping_add(1), Ordering::Release);
        Some(tail)
    }

    /// Consumer side. Returns the next event, or `None` if empty.
    ///
    /// # Safety
    /// Must be called from the single consumer thread only.
    unsafe fn pop(&self) -> Option<Event> {
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        if head == tail {
            return None; // empty
        }
        // SAFETY: `head < tail` so this slot was published by a release
        // store in `push`; we read it before advancing `head`.
        let ev = unsafe { *self.buf[head & RING_MASK].get() };
        self.head.store(head.wrapping_add(1), Ordering::Release);
        Some(ev)
    }
}

/// The most samples the mixer renders at once: each voice renders a chunk
/// before the next voice, and each part a block of its model at a time
/// within it. A song step splits a chunk, so it still starts on its
/// sample.
const MIX_CHUNK: usize = 64;

/// What the voices mix into over a chunk: the dry left and right, and what
/// they feed each send, the reverb in mono and the delay in stereo.
struct MixChunk {
    left: [f32; MIX_CHUNK],
    right: [f32; MIX_CHUNK],
    reverb: [f32; MIX_CHUNK],
    delay_left: [f32; MIX_CHUNK],
    delay_right: [f32; MIX_CHUNK],
}

impl MixChunk {
    const fn new() -> Self {
        Self {
            left: [0.0; MIX_CHUNK],
            right: [0.0; MIX_CHUNK],
            reverb: [0.0; MIX_CHUNK],
            delay_left: [0.0; MIX_CHUNK],
            delay_right: [0.0; MIX_CHUNK],
        }
    }

    /// Silences the first `n` samples, for the next chunk.
    fn clear(&mut self, n: usize) {
        self.left[..n].fill(0.0);
        self.right[..n].fill(0.0);
        self.reverb[..n].fill(0.0);
        self.delay_left[..n].fill(0.0);
        self.delay_right[..n].fill(0.0);
    }
}

/// How many of their next ticks every playing song in `slots` sounds
/// nothing on ([`SongPlayer::quiet_samples`]).
fn songs_quiet(slots: &[SongSlot; MAX_SONGS]) -> u64 {
    slots
        .iter()
        // SAFETY: a slot's pointers stay valid while it holds them.
        .filter_map(|slot| unsafe { slot.player.as_ref() })
        .map(SongPlayer::quiet_samples)
        .min()
        .unwrap_or(u64::MAX)
}

/// A mixer slot for one playing song. Both pointers are null when free.
#[derive(Clone, Copy)]
struct SongSlot {
    player: *mut SongPlayer,
    song: *const Song,
}

impl SongSlot {
    const FREE: Self = Self {
        player: std::ptr::null_mut(),
        song: std::ptr::null(),
    };
}

/// A silent track's packed position: every position bit set. A slot no
/// song has played in holds it with tag 0, which no song's [`id_tag`] is.
const SILENT: u64 = (1 << 48) - 1;

/// The 16 bits [`pack_position`] keeps of song `id`: 1 to 0xFFFF, never
/// 0, so no song reads a slot no song has played in as its own.
fn id_tag(id: u64) -> u64 {
    id % 0xFFFF + 1
}

/// Packs a song's id and one track's position into one atomic word, so a
/// reader never pairs one song's id with another's position: the id's
/// [`id_tag`] (16 bits), then the row and the entry (12 bits each, at most
/// 0xFFE) and the step (24 bits); [`SILENT`] for a silent track.
fn pack_position(id: u64, at: Option<TrackPosition>) -> u64 {
    let position = at.map_or(SILENT, |at| {
        ((at.row.min(0xFFE) as u64) << 36)
            | ((at.entry.min(0xFFE) as u64) << 24)
            | at.step.min(0xFF_FFFF) as u64
    });
    (id_tag(id) << 48) | position
}

/// What [`pack_position`] packed for song `id`: `None` when the word holds
/// another song's, `Some(None)` for a silent track.
fn unpack_position(packed: u64, id: u64) -> Option<Option<TrackPosition>> {
    if packed >> 48 != id_tag(id) {
        return None;
    }
    let position = packed & SILENT;
    Some((position != SILENT).then_some(TrackPosition {
        row: (position >> 36) as usize & 0xFFF,
        entry: (position >> 24) as usize & 0xFFF,
        step: position as usize & 0xFF_FFFF,
    }))
}

/// The engine: event ring, voice array and song slots. A single
/// `'static` instance ([`engine`]) backs the master processor, since the
/// callback gets no user pointer.
pub struct AudioEngine {
    ring: EventRing,
    /// Audio-thread-only; `UnsafeCell` since the callback mutates it through a
    /// shared `&'static`. Sound because only the audio thread touches it.
    voices: UnsafeCell<[Voice; MAX_VOICES]>,
    /// One [`PartRenderer`] per part of each voice slot (voice `i`'s parts
    /// at `i * MAX_PARTS..`), for parts playing a model. About 16 KB each, so they live on the heap rather than in the
    /// engine (a `static`): [`install_part_renderers`] allocates them once,
    /// before the mixer first runs, and the mixer reuses them for every
    /// note. Audio-thread-only after that.
    ///
    /// [`install_part_renderers`]: AudioEngine::install_part_renderers
    parts: UnsafeCell<Option<Box<[PartRenderer]>>>,
    /// The reverb send every voice feeds (ADR 0027). Its delay memory is
    /// too big for the engine `static` too, so it is allocated alongside
    /// the part renderers. Audio-thread-only after that.
    reverb: UnsafeCell<Option<Box<Reverb>>>,
    /// The delay send every voice feeds, in parallel with the reverb:
    /// allocated and owned the same way.
    delay: UnsafeCell<Option<Box<Delay>>>,
    /// Which sample each sample name plays now: set by the game thread,
    /// read as a voice starts.
    samples: SampleSlots,
    /// What a new voice needs to know of the others (audio-thread-only).
    claims: UnsafeCell<Claims>,
    /// The playing songs (audio-thread-only).
    songs: UnsafeCell<[SongSlot; MAX_SONGS]>,
    /// Per slot, each track's position in the playing song, packed by
    /// [`pack_position`]. Written audio, read game.
    song_positions: [[AtomicU64; MAX_TRACKS]; MAX_SONGS],
    /// Per slot, the row the playing song is on, packed as a position
    /// whose entry and step are 0 ([`pack_position`]), [`SILENT`] once it
    /// has ended. Written audio, read game.
    song_rows: [AtomicU64; MAX_SONGS],
    /// Per slot, the id of a song that ended there, until the game
    /// thread takes it; 0 for none. Written audio, read game.
    song_ended: [AtomicU64; MAX_SONGS],
    /// While true, music sequencing pauses: every song's clock
    /// stands still (the pause menu, the app in the background).
    /// Written by any thread, read audio.
    sequencing_paused: AtomicBool,
    /// How many ring events the mixer has applied, counted like the ring's
    /// cursors. Once it passes an event's sequence number the mixer is done
    /// with whatever that event let go of. Written audio, read game.
    applied: AtomicUsize,
    /// SFX bus volume (pause-menu sfx level) as f32 bits. Read on the
    /// audio thread, written on the game thread — an atomic so the two don't
    /// tear. Applied on top of each sfx-bus voice's own volume in
    /// [`render`](AudioEngine::render).
    sfx_vol_bits: AtomicU32,
    /// Music bus volume (pause-menu music level) as f32 bits. Read on the
    /// audio thread, written on the game thread — an atomic so the two don't
    /// tear. Applied on top of each music-bus voice's own volume in
    /// [`render`](AudioEngine::render).
    music_vol_bits: AtomicU32,
    /// Per voice slot, the id of the voice sounding there, 0 when the slot
    /// is free: what [`is_sounding`](AudioEngine::is_sounding) reads.
    /// Written audio, read game.
    voice_ids: [AtomicU32; MAX_VOICES],
    /// Source of unique voice ids handed to the game thread by
    /// [`next_id`](AudioEngine::next_id), so a one-shot can still be stopped
    /// early and two concurrent voices never collide.
    next_id: AtomicU32,
    /// Set once the processor is attached, to avoid double-attach.
    attached: AtomicBool,
    /// While true, [`render`](AudioEngine::render) emits silence and
    /// freezes voice state, so a sustained voice resumes where it left
    /// off. Written game, read audio.
    paused: AtomicBool,
}

// SAFETY: the ring is a correct SPSC structure; `voices`, `claims` and
// `songs` are touched only by the audio thread. The song
// pointers an event carries are owned by the game thread, which frees them only after
// [`AudioEngine::has_applied`] says the mixer let go. See the module-level
// threading model.
unsafe impl Sync for AudioEngine {}

impl AudioEngine {
    pub(crate) const fn new() -> Self {
        Self {
            ring: EventRing::new(),
            voices: UnsafeCell::new([const { Voice::silent() }; MAX_VOICES]),
            parts: UnsafeCell::new(None),
            reverb: UnsafeCell::new(None),
            delay: UnsafeCell::new(None),
            samples: SampleSlots::new(),
            claims: UnsafeCell::new(Claims::new()),
            songs: UnsafeCell::new([SongSlot::FREE; MAX_SONGS]),
            song_positions: [const { [const { AtomicU64::new(SILENT) }; MAX_TRACKS] }; MAX_SONGS],
            song_rows: [const { AtomicU64::new(SILENT) }; MAX_SONGS],
            song_ended: [const { AtomicU64::new(0) }; MAX_SONGS],
            sequencing_paused: AtomicBool::new(false),
            applied: AtomicUsize::new(0),
            sfx_vol_bits: AtomicU32::new(0x3f80_0000), // 1.0_f32 bits
            music_vol_bits: AtomicU32::new(0x3f80_0000), // 1.0_f32 bits
            voice_ids: [const { AtomicU32::new(0) }; MAX_VOICES],
            next_id: AtomicU32::new(1),
            attached: AtomicBool::new(false),
            paused: AtomicBool::new(false),
        }
    }

    /// A new engine on the heap, for one that isn't the global [`ENGINE`].
    /// `Box::new(AudioEngine::new())` would build it on the stack first, and
    /// it is too big for the 1 MB that Windows gives the main thread.
    #[cfg(any(desktop, test))]
    pub(crate) fn boxed() -> Box<Self> {
        static NEW: AudioEngine = AudioEngine::new();
        let mut engine = Box::<Self>::new_uninit();
        // SAFETY: `NEW` is never used but here, so it stays what `new` made:
        // it owns nothing yet, and a copy of its bytes is another new engine.
        // The copy fills the whole box.
        unsafe {
            std::ptr::copy_nonoverlapping(&raw const NEW, engine.as_mut_ptr(), 1);
            engine.assume_init()
        }
    }

    /// Allocates the voices' part renderers and the sends, once;
    /// later calls do nothing.
    ///
    /// # Safety
    /// The mixer must not be running yet: no [`render`](Self::render) may
    /// run concurrently. [`attach`] calls it before attaching the mixer.
    unsafe fn install_part_renderers(&self) {
        // SAFETY: no render runs concurrently (the caller's contract).
        let parts = unsafe { &mut *self.parts.get() };
        if parts.is_none() {
            *parts = Some(
                (0..MAX_VOICES * MAX_PARTS)
                    .map(|_| PartRenderer::new())
                    .collect(),
            );
        }
        // SAFETY: as above.
        let reverb = unsafe { &mut *self.reverb.get() };
        if reverb.is_none() {
            *reverb = Some(Box::new(Reverb::new()));
        }
        // SAFETY: as above.
        let delay = unsafe { &mut *self.delay.get() };
        if delay.is_none() {
            *delay = Some(Box::new(Delay::new()));
        }
    }

    /// An engine of its own for rendering offline (a **bounce**), never
    /// attached to an audio device: its voices given their part renderers,
    /// and, with `sends`, the reverb and delay set to them. Without
    /// `sends` the engine has none, so it renders the dry mix alone.
    #[cfg(desktop)]
    pub(crate) fn offline(sends: Option<crate::sends::Sends>) -> Box<Self> {
        let mut e = AudioEngine::boxed();
        *e.parts.get_mut() = Some(
            (0..MAX_VOICES * MAX_PARTS)
                .map(|_| PartRenderer::new())
                .collect(),
        );
        if let Some(sends) = sends {
            *e.reverb.get_mut() = Some(Box::new(Reverb::new()));
            *e.delay.get_mut() = Some(Box::new(Delay::new()));
            e.post(Event::SetSends(sends));
        }
        e
    }

    /// Renders the next `frames` frames of an [`offline`](Self::offline)
    /// engine, applying the events posted since the last call: the
    /// interleaved stereo mix, after the soft clip.
    #[cfg(desktop)]
    pub(crate) fn render_offline(&mut self, frames: usize) -> Vec<f32> {
        debug_assert!(
            !self.attached.load(Ordering::Relaxed),
            "render_offline on an attached engine"
        );
        let mut buf = vec![0.0f32; frames * 2];
        // SAFETY: `&mut self` makes this the only access to the engine,
        // and an offline engine has no audio thread.
        unsafe { self.render(&mut buf, frames) };
        buf
    }

    /// Pauses/resumes synth output; while paused, voice state is frozen.
    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }

    /// Pauses or resumes music sequencing: every song's clock (the
    /// pause menu, the app in the background). Lock-free, so safe from
    /// any thread.
    pub fn set_sequencing_paused(&self, paused: bool) {
        self.sequencing_paused.store(paused, Ordering::Relaxed);
    }

    /// Posts an event from the game thread. Returns `false` if the ring was
    /// full and the event dropped. Lock-free; safe to call every frame.
    pub fn post(&self, ev: Event) -> bool {
        self.post_counted(ev).is_some()
    }

    /// Posts an event and returns its sequence number, for
    /// [`has_applied`](Self::has_applied); `None` if the ring was full.
    pub fn post_counted(&self, ev: Event) -> Option<usize> {
        #[cfg(test)]
        assert_engine_locked_for_test(self);
        // SAFETY: nekomata posts from a single thread (the game loop).
        unsafe { self.ring.push_counted(ev) }
    }

    /// Whether the mixer has applied the event numbered `seq`.
    pub fn has_applied(&self, seq: usize) -> bool {
        let applied = self.applied.load(Ordering::Acquire);
        (applied.wrapping_sub(seq) as isize) > 0
    }

    /// Where track `track` of song `id` in `slot` is, once the mixer has
    /// the song: `Some(None)` for a silent track. `None` until then.
    pub fn song_position(
        &self,
        slot: usize,
        id: u64,
        track: usize,
    ) -> Option<Option<TrackPosition>> {
        let packed = self
            .song_positions
            .get(slot)?
            .get(track)?
            .load(Ordering::Acquire);
        unpack_position(packed, id)
    }

    /// The row song `id` in `slot` is on, once the mixer has the song:
    /// `Some(None)` once it has ended. `None` until then.
    pub fn song_row(&self, slot: usize, id: u64) -> Option<Option<usize>> {
        let packed = self.song_rows.get(slot)?.load(Ordering::Acquire);
        unpack_position(packed, id).map(|at| at.map(|at| at.row))
    }

    /// Publishes where each track of `player`, playing in song slot `slot`,
    /// is, and its row. Audio-thread only.
    fn report_positions(&self, slot: usize, player: &SongPlayer) {
        let row = player.row().map(|row| TrackPosition {
            row,
            entry: 0,
            step: 0,
        });
        self.song_rows[slot].store(pack_position(player.id(), row), Ordering::Release);
        for (track, at) in self.song_positions[slot].iter().enumerate() {
            at.store(
                pack_position(player.id(), player.position(track)),
                Ordering::Release,
            );
        }
    }

    /// Takes the id of a song that ended in `slot`. The mixer has
    /// let go of it.
    pub fn take_song_ended(&self, slot: usize) -> Option<u64> {
        let id = self.song_ended.get(slot)?.swap(0, Ordering::AcqRel);
        (id != 0).then_some(id)
    }

    /// Sets the SFX bus synth volume `0.0..=1.0` (pause-menu sfx level).
    /// Game-thread side; takes effect on the next audio buffer.
    pub fn set_sfx_volume(&self, v: f32) {
        self.sfx_vol_bits
            .store(v.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    /// Sets the music bus synth volume `0.0..=1.0` (pause-menu music level).
    /// Game-thread side; takes effect on the next audio buffer.
    pub fn set_music_volume(&self, v: f32) {
        self.music_vol_bits
            .store(v.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    /// Makes the sample parts naming `name` play `sample` (`None`: none)
    /// from their next note-on; voices already playing keep theirs.
    /// Game-thread side, lock-free.
    pub(crate) fn set_sample(&self, name: SampleName, sample: Option<SampleId>) {
        self.samples.set(name, sample);
    }

    /// Returns a fresh, never-reused voice id for the game thread.
    pub fn next_id(&self) -> u32 {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }

    /// Renders `frames` stereo frames, adding the synth mix into the
    /// interleaved f32 `buf` (`frames * 2` samples). Audio-thread only.
    ///
    /// # Safety
    /// Must be called from the single consumer (audio) thread only.
    unsafe fn render(&self, buf: &mut [f32], frames: usize) {
        // SAFETY: consumer-thread-only access to the ring, voices and slots.
        let voices = unsafe { &mut *self.voices.get() };
        let mut parts = unsafe { (*self.parts.get()).as_deref_mut() };
        let mut reverb = unsafe { (*self.reverb.get()).as_deref_mut() };
        let mut delay = unsafe { (*self.delay.get()).as_deref_mut() };
        let claims = unsafe { &mut *self.claims.get() };
        let songs = unsafe { &mut *self.songs.get() };
        while let Some(ev) = unsafe { self.ring.pop() } {
            let sends = (reverb.as_deref_mut(), delay.as_deref_mut());
            unsafe { self.apply(voices, claims, songs, sends, ev) };
            self.publish_voice_ids(voices);
            // Published after the event is applied: whatever it let go of
            // is no longer touched, and the voices it started or stopped
            // show in `voice_ids`.
            let applied = self.applied.load(Ordering::Relaxed);
            self.applied
                .store(applied.wrapping_add(1), Ordering::Release);
        }

        // Paused: leave `buf` as-is (additive => silence) and freeze voices.
        if self.paused.load(Ordering::Relaxed) {
            return;
        }

        let sfx_vol = f32::from_bits(self.sfx_vol_bits.load(Ordering::Relaxed));
        let music_vol = f32::from_bits(self.music_vol_bits.load(Ordering::Relaxed));
        let clocks_run = !self.sequencing_paused.load(Ordering::Relaxed);
        let songs_run = clocks_run && songs.iter().any(|s| !s.player.is_null());
        // Defensive: never index past the buffer. By contract `buf` is
        // `frames * 2` stereo samples, but clamping keeps a mismatched
        // host buffer from panicking the audio thread (RT-safety).
        let frames = frames.min(buf.len() / 2);
        let mut mix = MixChunk::new();
        let mut frame = 0;
        while frame < frames {
            let mut n = (frames - frame).min(MIX_CHUNK);
            if songs_run {
                // Steps that start on this sample sound on it. The chunk
                // ends before the next sample a song acts on, so its steps
                // do too; the ticks up to there sound nothing.
                unsafe { self.tick_songs(voices, claims, songs) };
                n = n.min(songs_quiet(songs).saturating_add(1).try_into().unwrap_or(n));
                for _ in 1..n {
                    unsafe { self.tick_songs(voices, claims, songs) };
                }
            }
            mix.clear(n);
            for (i, v) in voices.iter_mut().enumerate() {
                if v.active {
                    v.age = v.age.saturating_add(n as u32);
                    let bus_vol = match v.bus {
                        Bus::Sfx => sfx_vol,
                        Bus::Music => music_vol,
                    };
                    let renderers = parts
                        .as_deref_mut()
                        .and_then(|p| p.get_mut(i * MAX_PARTS..(i + 1) * MAX_PARTS));
                    v.render(n, renderers, bus_vol, &mut mix);
                }
            }
            let out = &mut buf[frame * 2..(frame + n) * 2];
            for (k, out) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                // The sends return in stereo over the dry mix, side by
                // side: neither feeds the other. What the voices feed them
                // is post-fader and after pan (ADR 0032).
                let (reverb_l, reverb_r) = reverb
                    .as_deref_mut()
                    .map_or((0.0, 0.0), |r| r.next(mix.reverb[k]));
                let (delay_l, delay_r) = delay.as_deref_mut().map_or((0.0, 0.0), |d| {
                    d.next((mix.delay_left[k], mix.delay_right[k]))
                });
                let (wet_l, wet_r) = (reverb_l + delay_l, reverb_r + delay_r);
                // Soft-clip (tanh) so a dense chord can't blow past
                // full-scale and wrap. tanh has unit slope at 0, so quiet
                // signals pass through ~transparently; it only bends as the
                // sum nears the rail and asymptotes to +/-1 (still a hard
                // bound). A plain clamp instead flat-topped peaks, and with
                // detuned voices the clip engaged periodically -> an
                // audible cycling buzz.
                out[0] += (mix.left[k] + wet_l).tanh();
                out[1] += (mix.right[k] + wet_r).tanh();
            }
            frame += n;
        }
        // The voices that ran out, and those the songs started or stole.
        self.publish_voice_ids(voices);
    }

    /// Counts a buffer of `frames` frames that took `seconds` to
    /// [`render`](Self::render), and drops the quietest voices when the
    /// device can't keep up with them all (ADR 0046). Only the audio
    /// callback calls it: rendering offline has no time to keep.
    ///
    /// # Safety
    /// Must be called from the single consumer (audio) thread only.
    unsafe fn keep_up(&self, seconds: f32, frames: usize) {
        // Paused: nothing was mixed, so the time says nothing.
        if self.paused.load(Ordering::Relaxed) {
            return;
        }
        // SAFETY: consumer-thread-only access to the voices and claims.
        let voices = unsafe { &mut *self.voices.get() };
        let claims = unsafe { &mut *self.claims.get() };
        let too_many = claims
            .allowance
            .count_buffer(seconds, frames, playing(voices));
        drop_quietest(voices, too_many);
    }

    /// Publishes which voice sounds in each slot. Audio-thread only.
    fn publish_voice_ids(&self, voices: &[Voice; MAX_VOICES]) {
        for (at, v) in self.voice_ids.iter().zip(voices) {
            at.store(if v.active { v.id } else { 0 }, Ordering::Relaxed);
        }
    }

    /// Whether the voice `id` sounds, as of the mixer's last buffer or
    /// applied event: release tail included, false once it ran out, was
    /// stolen or released to silence. A note-on the mixer hasn't applied
    /// yet doesn't show here (see [`has_applied`](Self::has_applied)).
    /// Lock-free.
    pub fn is_sounding(&self, id: u32) -> bool {
        id != 0
            && self
                .voice_ids
                .iter()
                .any(|at| at.load(Ordering::Relaxed) == id)
    }

    /// Advances every playing song one sample, sounding the steps that start
    /// on it. A song that ends releases its voices and leaves its
    /// slot. Audio-thread only.
    ///
    /// # Safety
    /// Must be called from the single consumer (audio) thread only.
    unsafe fn tick_songs(
        &self,
        voices: &mut [Voice; MAX_VOICES],
        claims: &mut Claims,
        slots: &mut [SongSlot; MAX_SONGS],
    ) {
        for (i, slot) in slots.iter_mut().enumerate() {
            // SAFETY: a slot's pointers stay valid while it holds them.
            let Some(player) = (unsafe { slot.player.as_mut() }) else {
                continue;
            };
            let song = unsafe { &*slot.song };
            let id = player.id();
            let moved = player.tick(song, &mut || self.next_id(), &mut |action| {
                apply_voice_event(voices, claims, &self.samples, action_event(action));
            });
            if moved {
                self.report_positions(i, player);
            }
            if player.is_finished() {
                apply_voice_event(
                    voices,
                    claims,
                    &self.samples,
                    Event::StopOwner { owner: id },
                );
                *slot = SongSlot::FREE;
                self.song_ended[i].store(id, Ordering::Release);
            }
        }
    }

    /// Applies one drained event to the voices, the song slots `songs` or the sends (`reverb`, `delay`; absent until
    /// [`install_part_renderers`](Self::install_part_renderers)).
    /// Audio-thread only.
    ///
    /// # Safety
    /// Must be called from the single consumer (audio) thread only.
    unsafe fn apply(
        &self,
        voices: &mut [Voice; MAX_VOICES],
        claims: &mut Claims,
        songs: &mut [SongSlot; MAX_SONGS],
        (reverb, delay): (Option<&mut Reverb>, Option<&mut Delay>),
        ev: Event,
    ) {
        match ev {
            Event::SongStart { slot, player, song } => {
                if let Some(s) = songs.get_mut(slot) {
                    *s = SongSlot { player, song };
                    // SAFETY: the registry hands over a live player.
                    self.report_positions(slot, unsafe { &*player });
                }
            }
            Event::SongStop { slot, id } => {
                // SAFETY: a non-null player stays valid until its slot
                // lets go.
                if let Some(s) = songs.get_mut(slot)
                    && unsafe { s.player.as_ref() }.is_some_and(|p| p.id() == id)
                {
                    *s = SongSlot::FREE;
                    apply_voice_event(
                        voices,
                        claims,
                        &self.samples,
                        Event::StopOwner { owner: id },
                    );
                }
            }
            Event::SongJump { slot, id, row } => {
                // SAFETY: as for `SongStop`; the mixer is the player's
                // only user while it plays.
                if let Some(s) = songs.get_mut(slot)
                    && let Some(player) = unsafe { s.player.as_mut() }
                    && player.id() == id
                {
                    player.jump(row);
                }
            }
            Event::ClearSends => {
                if let Some(r) = reverb {
                    r.clear();
                }
                if let Some(d) = delay {
                    d.clear();
                }
            }
            Event::SetSends(sends) => {
                if let Some(r) = reverb {
                    r.set_settings(sends.reverb);
                }
                if let Some(d) = delay {
                    d.set_settings(sends.delay);
                }
            }
            ev => apply_voice_event(voices, claims, &self.samples, ev),
        }
    }
}

/// The voice event a song's [`Action`] stands for.
fn action_event(action: Action) -> Event {
    match action {
        Action::NoteOn { note, voice } => Event::NoteOn(resolve_note(note, voice)),
        Action::NoteOff { voice } => Event::NoteOff { id: voice },
        Action::Glide {
            voice,
            freq_hz,
            glide_ms,
        } => Event::Glide {
            id: voice,
            freq_hz,
            glide_ms,
        },
        Action::SetVolume { voice, volume } => Event::SetParam {
            id: voice,
            freq_hz: None,
            volume: Some(volume),
        },
        Action::Kill { voice } => Event::Kill { id: voice },
        Action::SetSound {
            voice,
            control,
            value,
        } => Event::SetSound {
            id: voice,
            control,
            value,
        },
        Action::PitchMotion { voice, motion } => Event::PitchMotion { id: voice, motion },
        Action::GlideNote { from, note, voice } => Event::GlideNote {
            from,
            note: resolve_note(note, voice),
        },
    }
}

/// The instrument a song's note plays on `voice`.
fn resolve_note(note: NoteOn, voice: u32) -> Instrument {
    let mut patch = note.patch.resolve(voice, note.bus);
    // Tag the voice with its song so a stop or the song's end
    // releases it; resolve() leaves owner at 0.
    patch.owner = note.owner;
    patch.tempo_bpm = note.tempo_bpm;
    if let Some(glide) = note.glide {
        patch.glide_from_semitones = glide.from_semitones;
        patch.glide_ms = glide.ms;
    }
    patch
}

/// Applies a voice event (anything but a song event) to the voice array,
/// a note-on's sample parts playing what `samples` holds. Audio-thread
/// only.
fn apply_voice_event(
    voices: &mut [Voice; MAX_VOICES],
    claims: &mut Claims,
    samples: &SampleSlots,
    ev: Event,
) {
    match ev {
        Event::NoteOn(p) => {
            claims.seq = claims.seq.wrapping_add(1);
            // At the allowance the quietest voice makes way for the new
            // one. It fades while a free slot takes the new voice, and is
            // replaced at once when there is none.
            if playing(voices) >= claims.allowance.voices() && voices.iter().any(|v| !v.active) {
                drop_quietest(voices, 1);
            }
            let slot = pick_slot(voices);
            voices[slot] = Voice::from_patch(&p, claims.seq, samples);
        }
        Event::NoteOff { id } => {
            for v in voices.iter_mut() {
                if v.active && v.id == id {
                    v.note_off();
                }
            }
        }
        Event::Stop { id } => {
            for v in voices.iter_mut() {
                if v.active && v.id == id {
                    v.release();
                }
            }
        }
        Event::Kill { id } => {
            for v in voices.iter_mut() {
                if v.active && v.id == id {
                    v.kill();
                }
            }
        }
        Event::StopOwner { owner } => {
            for v in voices.iter_mut() {
                if v.active && v.owner == owner {
                    v.release();
                }
            }
        }
        Event::SetParam {
            id,
            freq_hz,
            volume,
        } => {
            for v in voices.iter_mut() {
                if v.active && v.id == id {
                    v.set_param(freq_hz, volume);
                }
            }
        }
        Event::Glide {
            id,
            freq_hz,
            glide_ms,
        } => {
            for v in voices.iter_mut() {
                if v.active && v.id == id {
                    v.glide_to(freq_hz, glide_ms);
                }
            }
        }
        Event::StopAll => {
            for v in voices.iter_mut() {
                if v.active {
                    v.release();
                }
            }
        }
        Event::SetSound { id, control, value } => {
            for v in voices.iter_mut() {
                if v.active && v.id == id {
                    v.set_sound(control, value);
                }
            }
        }
        Event::PitchMotion { id, motion } => {
            for v in voices.iter_mut() {
                if v.active && v.id == id {
                    v.pitch.set(motion);
                }
            }
        }
        Event::GlideNote { from, note } => {
            if let Some(v) = voices.iter_mut().find(|v| v.active && v.id == from) {
                if v.gate && !v.killed {
                    // A note stops any bend and vibrato (ADR 0023); the
                    // glide starts from the bent pitch.
                    let bent = v.pitch.stop();
                    v.glide_to(note.freq_hz, note.glide_ms);
                    v.glide_from_semitones += bent;
                    v.set_param(None, Some(note.volume));
                    v.id = note.id;
                    return;
                }
                v.note_off();
            }
            apply_voice_event(voices, claims, samples, Event::NoteOn(note));
        }
        // Song and send events are the engine's, handled in `apply`.
        _ => {}
    }
}

/// The order voices start in, and how many may sound: what a new voice
/// needs to know of the others. Audio-thread only.
struct Claims {
    /// Counts the voices started, so the oldest can be told.
    seq: u64,
    /// How many voices this device keeps up with.
    allowance: Allowance,
}

impl Claims {
    const fn new() -> Self {
        Self {
            seq: 0,
            allowance: Allowance::new(),
        }
    }
}

/// How many voices play, without those fading out because they were killed
/// or dropped.
fn playing(voices: &[Voice]) -> usize {
    voices.iter().filter(|v| v.active && !v.killed).count()
}

/// How long a voice counts as new: long enough for most attacks.
const NEW_SAMPLES: u32 = SAMPLE_RATE / 20;

/// Which of two sounding voices makes way for a new one first: one that is
/// fading out already, then the quietest, then the oldest. A new voice goes
/// last. Its attack starts from silence, so by its level alone the notes of
/// a chord would take each other's place.
fn makes_way_before(a: &Voice, b: &Voice) -> std::cmp::Ordering {
    let is_new = |v: &Voice| v.age < NEW_SAMPLES;
    b.killed
        .cmp(&a.killed)
        .then(is_new(a).cmp(&is_new(b)))
        .then(a.steal_score().total_cmp(&b.steal_score()))
        .then(a.seq.cmp(&b.seq))
}

/// Fades out the `count` quietest voices that play, in the order of
/// [`makes_way_before`].
fn drop_quietest(voices: &mut [Voice], count: usize) {
    for _ in 0..count {
        let quietest = voices
            .iter_mut()
            .filter(|v| v.active && !v.killed)
            .min_by(|a, b| makes_way_before(a, b));
        let Some(voice) = quietest else { return };
        voice.kill();
    }
}

/// Picks a slot for a new note: first inactive slot, else the one of the
/// voice that [`makes_way_before`] the others. A voice is a whole instrument, so stealing never splits one.
fn pick_slot(voices: &[Voice; MAX_VOICES]) -> usize {
    if let Some(i) = voices.iter().position(|v| !v.active) {
        return i;
    }
    let quietest = voices
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| makes_way_before(a, b));
    quietest.map_or(0, |(i, _)| i)
}

/// The process-wide engine instance backing the master processor.
static ENGINE: AudioEngine = AudioEngine::new();

/// Accessor for the global engine (event posting from the game thread).
pub fn engine() -> &'static AudioEngine {
    &ENGINE
}

/// Serializes tests that drive the global [`ENGINE`]: it has one producer
/// and one consumer, and [`AudioEngine::active_owners`] renders on the
/// test's thread.
#[cfg(test)]
static ENGINE_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Takes [`ENGINE_TEST_LOCK`], for a test that drives the global synth or
/// song registry, or runs code that stops them (a **reset** stops
/// both; a **live reload** stops every song). A test that panicked
/// while holding the lock doesn't poison it for the rest.
#[cfg(test)]
pub(crate) fn lock_engine_for_test() -> std::sync::MutexGuard<'static, ()> {
    let guard = ENGINE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    ENGINE_TEST_THREAD.set(true);
    guard
}

#[cfg(test)]
thread_local! {
    /// Whether this thread's test has taken [`ENGINE_TEST_LOCK`]. It stays
    /// set, since each test has a thread of its own.
    static ENGINE_TEST_THREAD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Fails a test that posts to the global [`ENGINE`] without its lock. Two
/// tests posting at once can lose each other's events, which fails
/// whichever test needed them, and only now and then.
#[cfg(test)]
#[track_caller]
fn assert_engine_locked_for_test(engine: &AudioEngine) {
    assert!(
        !std::ptr::eq(engine, &ENGINE) || ENGINE_TEST_THREAD.get(),
        "this test posts to the global engine: it has to hold lock_engine_for_test()"
    );
}

#[cfg(test)]
impl AudioEngine {
    /// Test-only: drains pending events (via a short render) and returns the
    /// `owner` of every currently-active voice. Lets a test assert that a
    /// dispatched voice carries its owning song id, so `StopOwner` can
    /// later release it.
    pub(crate) fn active_owners(&self) -> Vec<u64> {
        let mut buf = [0.0f32; 64];
        unsafe { self.render(&mut buf, 32) };
        let voices = unsafe { &*self.voices.get() };
        voices
            .iter()
            .filter(|v| v.active)
            .map(|v| v.owner)
            .collect()
    }

    /// Test-only: gives the voices their part renderers, as [`attach`]
    /// does, so model voices sound. Hold [`ENGINE_TEST_LOCK`] when calling
    /// it on the global engine.
    pub(crate) fn install_part_renderers_for_test(&self) {
        // SAFETY: tests render an engine only on the thread that holds it
        // (the global one under ENGINE_TEST_LOCK), so none renders now.
        unsafe { self.install_part_renderers() };
    }

    /// Test-only: an engine of its own, its voices given their part
    /// renderers.
    pub(crate) fn new_for_test() -> Box<Self> {
        let e = AudioEngine::boxed();
        e.install_part_renderers_for_test();
        e
    }

    /// Test-only: the sends' settings, as of the last render.
    pub(crate) fn sends_for_test(&self) -> crate::sends::Sends {
        // SAFETY: tests render an engine only on the thread that holds it.
        let (reverb, delay) = unsafe { (&*self.reverb.get(), &*self.delay.get()) };
        crate::sends::Sends {
            reverb: reverb.as_ref().expect("renderers installed").settings(),
            delay: delay.as_ref().expect("renderers installed").settings(),
        }
    }

    /// Test-only: renders `frames` frames as the audio thread would, and
    /// returns the mix.
    pub(crate) fn render_for_test(&self, frames: usize) -> Vec<f32> {
        let mut buf = vec![0.0f32; frames * 2];
        unsafe { self.render(&mut buf, frames) };
        buf
    }

    /// Test-only: the first `frames` frames of `pattern` played from its
    /// start as the mixer played a pattern before songs replaced them (ADR
    /// 0028): its player ticked once a sample, before the voices render.
    /// The reference `nekomata migrate`'s songs are checked against.
    pub(crate) fn render_pattern_for_test(
        &self,
        pattern: &crate::pattern::Pattern,
        frames: usize,
    ) -> Vec<f32> {
        let mut player = crate::pattern_player::PatternPlayer::new(1, pattern, 0);
        let mut buf = vec![0.0f32; frames * 2];
        for frame in buf.chunks_mut(2) {
            if !player.is_finished() {
                // SAFETY: the test thread is this engine's only user.
                let voices = unsafe { &mut *self.voices.get() };
                let claims = unsafe { &mut *self.claims.get() };
                player.tick(pattern, &mut || self.next_id(), &mut |action| {
                    apply_voice_event(voices, claims, &self.samples, action_event(action));
                });
                if player.is_finished() {
                    apply_voice_event(voices, claims, &self.samples, Event::StopOwner { owner: 1 });
                }
            }
            unsafe { self.render(frame, 1) };
        }
        buf
    }

    /// Test-only: the first `frames` frames of `patch` played alone, held
    /// throughout, on an engine of its own: the left channel.
    pub(crate) fn render_alone_for_test(patch: Instrument, frames: usize) -> Vec<f32> {
        let e = AudioEngine::boxed();
        e.install_part_renderers_for_test();
        e.post(Event::NoteOn(patch));
        e.render_for_test(frames).into_iter().step_by(2).collect()
    }

    /// Test-only: the first `frames` frames of `instrument` played alone
    /// on an engine of its own, its note released after `held` frames: the
    /// left channel.
    pub(crate) fn render_released_for_test(
        instrument: Instrument,
        held: usize,
        frames: usize,
    ) -> Vec<f32> {
        Self::render_samples_for_test(instrument, &[], held, frames)
    }

    /// Test-only: [`Self::render_released_for_test`], the instrument's
    /// sample parts playing `samples`.
    pub(crate) fn render_samples_for_test(
        instrument: Instrument,
        samples: &[(SampleName, SampleId)],
        held: usize,
        frames: usize,
    ) -> Vec<f32> {
        let e = AudioEngine::boxed();
        e.install_part_renderers_for_test();
        for &(name, id) in samples {
            e.set_sample(name, Some(id));
        }
        let id = instrument.id;
        e.post(Event::NoteOn(instrument));
        let mut out = e.render_for_test(held.min(frames));
        e.post(Event::NoteOff { id });
        out.extend(e.render_for_test(frames.saturating_sub(held)));
        out.into_iter().step_by(2).collect()
    }

    /// Drops the quietest voices past `most`, as a mixer that keeps up
    /// with no more does.
    pub(crate) fn drop_voices_past(&self, most: usize) {
        // SAFETY: no audio device runs in tests, so this thread is the
        // engine's only consumer.
        let voices = unsafe { &mut *self.voices.get() };
        let too_many = playing(voices).saturating_sub(most);
        drop_quietest(voices, too_many);
    }

    /// Test-only: stops every voice dead, whatever its release, so that none
    /// an earlier test left behind is still sounding.
    pub(crate) fn kill_all_for_test(&self) {
        self.render_for_test(1); // takes in the events posted so far
        // SAFETY: the test holds the engine's lock, so nothing else renders.
        for v in unsafe { &mut *self.voices.get() } {
            v.kill();
        }
        self.render_for_test(VOLUME_RAMP_SAMPLES as usize + 1);
    }

    /// Test-only: how many voices are sounding, without rendering.
    pub(crate) fn sounding_for_test(&self) -> usize {
        let voices = unsafe { &*self.voices.get() };
        voices.iter().filter(|v| v.active).count()
    }

    /// Test-only: each active, still-gated voice's owner and base pitch.
    pub(crate) fn held_voices(&self) -> Vec<(u64, f32)> {
        let voices = unsafe { &*self.voices.get() };
        voices
            .iter()
            .filter(|v| v.active && v.gate)
            .map(|v| (v.owner, v.freq_hz))
            .collect()
    }

    /// Test-only: each active, still-gated voice's owner, id, and the
    /// pitch in Hz each of its sounding parts is at now, glide, bend and
    /// vibrato included (its own pitch modulators aside).
    pub(crate) fn held_parts(&self) -> Vec<(u64, u32, Vec<f32>)> {
        let voices = unsafe { &*self.voices.get() };
        voices
            .iter()
            .filter(|v| v.active && v.gate)
            .map(|v| {
                let pitches = v
                    .parts
                    .iter()
                    .filter(|p| p.active)
                    .map(|p| {
                        let (hz, semis) = p.placed(v.freq_hz, v.glide_now() + v.pitch.now());
                        hz * 2.0f32.powf(semis / 12.0)
                    })
                    .collect();
                (v.owner, v.id, pitches)
            })
            .collect()
    }
}

/// The master mixed processor. raylib invokes this on the audio thread with
/// the interleaved f32 stereo buffer (`frames * 2` samples); we add in place.
/// Each buffer is timed, so the mixer plays only the voices it keeps up with.
/// On Android each burst is timed for the audio thread's performance hint
/// (`android::perf_hint`), and the thread keeps off the slow cores
/// (`android::fast_cores`).
///
/// # Safety
/// Invoked by raylib on the audio thread only; `buffer` is valid for
/// `frames * 2` f32 samples for the duration of the call.
pub unsafe extern "C" fn mix(buffer: *mut std::ffi::c_void, frames: u32) {
    let buf = unsafe { std::slice::from_raw_parts_mut(buffer as *mut f32, frames as usize * 2) };
    // SAFETY: raylib calls this on the single audio thread.
    #[cfg(android)]
    unsafe {
        crate::android::fast_cores::ask(frames)
    };
    let start = Instant::now();
    // SAFETY: raylib calls this on the single audio thread (sole consumer).
    #[cfg(not(android))]
    unsafe {
        ENGINE.render(buf, frames as usize)
    };
    // On Android the burst is timed for the audio thread's performance
    // hint too (ADR 0021).
    // SAFETY: as above: the single audio thread.
    #[cfg(android)]
    unsafe {
        crate::android::perf_hint::time_burst(frames, || ENGINE.render(buf, frames as usize))
    };
    // SAFETY: as above: the single audio thread.
    unsafe { ENGINE.keep_up(start.elapsed().as_secs_f32(), frames as usize) };
}

/// Attaches [`mix`] to the master mix, once. Idempotent.
///
/// # Safety
/// `audio` must outlive the attachment; detach before the device closes.
pub unsafe fn attach(audio: &sola_raylib::prelude::RaylibAudio) {
    if !ENGINE.attached.swap(true, Ordering::AcqRel) {
        // SAFETY: the mixer isn't attached yet, so it can't be running.
        unsafe { ENGINE.install_part_renderers() };
        #[cfg(android)]
        {
            crate::android::perf_hint::prepare();
            crate::android::fast_cores::prepare();
        }
        unsafe { audio.attach_audio_mixed_processor(mix) };
    }
}

mod allowance;
#[cfg(any(test, feature = "synth-bench"))]
pub(crate) mod voice_budget;

#[cfg(test)]
mod tests {
    use super::*;

    /// Slots holding just a level envelope at full amount.
    fn level(shape: ModShape, env: EnvSpec) -> ModSlots {
        ModSlots::short_form(ModSpec::envelope(shape, env, ModDest::Level, 1.0), 0.0, 0.0)
    }

    /// A one-part note-on of `part`, at `freq_hz` and `volume`.
    fn one_part(id: u32, freq_hz: f32, volume: f32, part: Part) -> Instrument {
        Instrument {
            id,
            owner: 0,
            freq_hz,
            volume,
            glide_from_semitones: 0.0,
            glide_ms: 0.0,
            tempo_bpm: DEFAULT_TEMPO_BPM,
            parts: [Some(part), None],
            bus: Bus::Sfx,
            reverb: 0.0,
            delay_send: 0.0,
            pan: 0.0,
        }
    }

    /// A part playing `model` with the default envelope, at the note,
    /// starting at once, without a slide.
    fn part(model: ModelSettings) -> Part {
        Part {
            mods: level(ModShape::Ahd, EnvSpec::default_ahd()),
            slide_ms: 0.0,
            model,
            sample: None,
            tone: ToneSettings::default(),
            transpose: 0.0,
            detune_cents: 0.0,
            pin_hz: None,
            delay_ms: 0.0,
            pan: 0.0,
        }
    }

    /// The peak of [`sine_model`] at full level.
    const SINE_PEAK: f32 = 0.6;

    /// The 2-op FM model with no modulation: a pure sine.
    fn sine_model() -> ModelSettings {
        ModelSettings {
            model: Model::Fm2,
            harmonics: 0.5,
            timbre: 0.0,
            morph: 0.5,
            dx7: Default::default(),
            words: None,
        }
    }

    /// Virtual analog set to a square.
    fn square_model() -> ModelSettings {
        ModelSettings {
            model: Model::Va,
            harmonics: 0.5,
            timbre: 0.5,
            morph: 1.0,
            dx7: Default::default(),
            words: None,
        }
    }

    /// `p`'s first part, to change.
    fn first(p: &mut Instrument) -> &mut Part {
        p.parts[0].as_mut().unwrap()
    }

    fn patch(id: u32, vol: f32) -> Instrument {
        one_part(
            id,
            440.0,
            vol,
            Part {
                mods: level(
                    ModShape::Adsr,
                    EnvSpec {
                        attack_ms: 1.0,
                        hold_ms: 0.0,
                        decay_ms: 1.0,
                        sustain: 0.8,
                        release_ms: 5.0,
                    },
                ),
                ..part(square_model())
            },
        )
    }

    /// Output frames in `ms` milliseconds.
    fn frames(ms: usize) -> usize {
        ms * SAMPLE_RATE as usize / 1000
    }

    // Build a fresh engine (not the global) so tests don't share state.
    fn fresh() -> Box<AudioEngine> {
        let e = AudioEngine::boxed();
        // SAFETY: nothing renders this engine yet.
        unsafe { e.install_part_renderers() };
        e
    }

    /// Counts this thread's heap allocations and frees, so a test can show
    /// the mixer makes none.
    mod alloc_counter {
        use std::alloc::{GlobalAlloc, Layout, System};
        use std::cell::Cell;

        thread_local! {
            static COUNT: Cell<usize> = const { Cell::new(0) };
        }

        fn count() {
            let _ = COUNT.try_with(|c| c.set(c.get() + 1));
        }

        struct Counting;

        // SAFETY: forwards every call to the system allocator.
        unsafe impl GlobalAlloc for Counting {
            unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
                count();
                unsafe { System.alloc(layout) }
            }
            unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
                count();
                unsafe { System.alloc_zeroed(layout) }
            }
            unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
                count();
                unsafe { System.realloc(ptr, layout, size) }
            }
            unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
                count();
                unsafe { System.dealloc(ptr, layout) }
            }
        }

        #[global_allocator]
        static COUNTING: Counting = Counting;

        /// Allocations and frees on this thread so far.
        pub fn heap_calls() -> usize {
            COUNT.with(|c| c.get())
        }
    }

    #[test]
    fn mixing_with_songs_playing_neither_allocates_nor_frees() {
        use crate::pattern::{Step, StepParams, parse_note_token};

        // Every kind of step: notes, a note with a step volume, a tie, a rest.
        let note = |n| parse_note_token(n).unwrap();
        let quiet = |n| match parse_note_token(n).unwrap() {
            Step::Pitch(f, _) => Step::Pitch(
                f,
                StepParams {
                    volume: Some(0.7),
                    cmds: crate::step_command::StepCommands::NONE,
                },
            ),
            _ => unreachable!(),
        };
        let steps = vec![
            note("C4"),
            quiet("E4"),
            Step::Tie {
                volume: None,
                cmds: crate::step_command::StepCommands::NONE,
            },
            note("G4"),
            Step::REST,
        ];
        let mut held = InstrumentOpts {
            volume: Some(0.5),
            ..PartOpts {
                model: Some(2),
                timbre: Some(0.0),
                shape: Some(1), // ADSR: held until released
                attack_ms: Some(1.0),
                decay_ms: Some(10.0),
                sustain: Some(0.8),
                release_ms: Some(5.0),
                slide_ms: Some(20.0),
                ..Default::default()
            }
            .into()
        };
        // A second part a fifth up and a moment late, so the mixer starts
        // and cancels delayed parts too.
        held.parts[1] = Some(PartOpts {
            transpose: Some(7.0),
            delay_ms: Some(30.0),
            ..held.parts[0].unwrap()
        });
        // 480 bpm, 4 steps a beat: a step is about 1378 samples.
        let song = |looping| one_row_song(vec![(steps.clone(), held)], 480.0, 4.0, looping);
        let e = fresh();
        let mut buf = vec![0.0f32; 4096 * 2];
        start_song(&e, 0, 1, song(true));
        start_song(&e, 1, 2, song(false));

        let before = alloc_counter::heap_calls();
        // About twelve steps: the loop wraps, the one-shot ends, then the
        // clocks pause and resume, and a stop.
        for _ in 0..4 {
            unsafe { e.render(&mut buf, 4096) };
        }
        e.set_sequencing_paused(true);
        unsafe { e.render(&mut buf, 256) };
        e.set_sequencing_paused(false);
        unsafe { e.render(&mut buf, 4096) };
        e.post(Event::SongStop { slot: 0, id: 1 });
        unsafe { e.render(&mut buf, 256) };
        assert_eq!(
            alloc_counter::heap_calls(),
            before,
            "the mixer touched the heap"
        );
        assert_eq!(e.take_song_ended(1), Some(2), "the one-shot ran out");
    }

    /// `tracks`, each a phrase of its steps at `steps_per_beat` on its
    /// instrument, as a compiled one-row song at `bpm`.
    fn one_row_song(
        tracks: Vec<(Vec<crate::pattern::Step>, InstrumentOpts)>,
        bpm: f32,
        steps_per_beat: f32,
        looping: bool,
    ) -> crate::song::Song {
        use crate::song::{PhraseSpec, SongSpec};
        let mut spec = SongSpec {
            bpm,
            instruments: Default::default(),
            phrases: Default::default(),
            chains: Default::default(),
            rows: vec![vec![]],
            markers: crate::song::tests::looping_markers(looping, 1),
        };
        for (t, (steps, instrument)) in tracks.into_iter().enumerate() {
            spec.instruments.insert(format!("i{t}"), instrument);
            spec.phrases.insert(
                format!("p{t}"),
                PhraseSpec {
                    steps,
                    steps_per_beat,
                    instrument: Some(format!("i{t}")),
                    step_instruments: Vec::new(),
                },
            );
            spec.chains
                .insert(format!("c{t}"), vec![format!("p{t}").as_str().into()]);
            spec.rows[0].push(Some(format!("c{t}")));
        }
        crate::song::compile(spec).unwrap()
    }

    /// Starts `song` as song `id` in song slot `slot` of `e`. Leaks the
    /// song and its player: the song registry is what frees them.
    fn start_song(e: &AudioEngine, slot: usize, id: u64, song: crate::song::Song) {
        let song = Box::into_raw(Box::new(song));
        let player = Box::into_raw(Box::new(SongPlayer::new(id, unsafe { &*song })));
        e.post(Event::SongStart { slot, player, song });
    }

    #[test]
    fn a_slot_no_song_has_played_in_holds_no_songs_position() {
        let e = fresh();
        let first = crate::song::SongHandle::FIRST_ID;
        // Ids whose low 16 bits are 0, the first song's among them.
        for id in [first, first + 0x1_0000, 0x7_0000_0000] {
            assert_eq!(e.song_row(0, id), None, "song {id:#x}'s row");
            assert_eq!(e.song_position(0, id, 0), None, "song {id:#x}'s track");
        }
    }

    #[test]
    fn a_song_whose_id_bits_wrap_to_0_reports_its_position() {
        let e = fresh();
        let id = crate::song::SongHandle::FIRST_ID + 0x1_0000;
        let patch = psl_patch(true);
        let steps = ["C4", "D4"]
            .map(|n| crate::pattern::parse_note_token(n).unwrap())
            .to_vec();
        start_song(
            &e,
            0,
            id,
            one_row_song(vec![(steps, patch)], 60.0, 1.0, true),
        );
        let _ = e.render_for_test(48_000 + 100);
        assert_eq!(e.song_row(0, id), Some(Some(0)));
        assert_eq!(
            e.song_position(0, id, 0),
            Some(Some(TrackPosition {
                row: 0,
                entry: 0,
                step: 1
            }))
        );
        assert_eq!(e.song_row(0, id + 1), None, "another song's");
    }

    /// A looping one-track song of `steps` at 60 bpm, one step a beat,
    /// playing on its own engine as song 1.
    fn playing_psl(steps: Vec<crate::pattern::Step>, patch: InstrumentOpts) -> Box<AudioEngine> {
        let e = fresh();
        start_song(
            &e,
            0,
            1,
            one_row_song(vec![(steps, patch)], 60.0, 1.0, true),
        );
        e
    }

    /// `name` with the step command `text`.
    fn psl_note(name: &str, text: &str) -> crate::pattern::Step {
        use crate::pattern::{Step, StepParams, parse_note_token};
        use crate::step_command::{StepCommand, StepKind};
        match parse_note_token(name).unwrap() {
            Step::Pitch(f, _) => Step::Pitch(
                f,
                StepParams {
                    cmds: crate::step_command::StepCommands::one(Some(
                        StepCommand::parse(text, StepKind::Note).unwrap(),
                    )),
                    ..StepParams::default()
                },
            ),
            _ => unreachable!(),
        }
    }

    /// An instrument held until released (ADSR), or a pluck (AHD) that
    /// ends 30 ms in.
    fn psl_patch(held: bool) -> InstrumentOpts {
        InstrumentOpts {
            volume: Some(0.5),
            ..PartOpts {
                model: Some(0),
                shape: Some(if held { 1 } else { 0 }),
                attack_ms: Some(1.0),
                decay_ms: Some(30.0),
                sustain: Some(0.8),
                release_ms: Some(10.0),
                ..Default::default()
            }
            .into()
        }
    }

    #[test]
    fn a_psl_note_glides_a_sustained_tracks_voice_legato() {
        let a4 = crate::pattern::parse_note_token("A4").unwrap();
        let e = playing_psl(vec![a4, psl_note("A5", "PSL06")], psl_patch(true));
        let _ = render_ms(&e, 1000);
        // A retrigger would leave A4's voice playing its 10 ms release.
        assert_eq!(e.active_owners().len(), 1, "A4's voice moves on");
        let _ = render_ms(&e, 500); // half a second into the glide
        let held = e.held_parts();
        assert_eq!(held.len(), 1, "one voice: {held:?}");
        assert_near(held[0].2[0], 622.25, "halfway from A4 to A5");
    }

    #[test]
    fn a_legato_psl_note_after_a_sound_command_plays_the_instruments_sound_again() {
        let a4 = psl_note("A4", "TBRFF");
        let e = playing_psl(vec![a4, psl_note("A5", "PSL06")], psl_patch(true));
        let timbre = |e: &AudioEngine| {
            let voices = unsafe { &*e.voices.get() };
            let v = voices.iter().find(|v| v.active && v.gate).unwrap();
            let ramp = v.parts[0].sound[SoundControl::Timbre.index()];
            (ramp.value, ramp.home)
        };
        let _ = render_ms(&e, 990);
        let (moved, home) = timbre(&e);
        assert_eq!(moved, 1.0, "TBRFF set it");
        assert_ne!(moved, home);
        let _ = render_ms(&e, 30); // the glide's start and the ramp back
        assert_eq!(e.active_owners().len(), 1, "legato: A4's voice moves on");
        let (now, home) = timbre(&e);
        assert_eq!(now, home, "back to the instrument's timbre");
    }

    #[test]
    fn a_psl_note_after_a_decayed_pluck_starts_a_gliding_voice() {
        let a4 = crate::pattern::parse_note_token("A4").unwrap();
        let e = playing_psl(vec![a4, psl_note("A5", "PSL06")], psl_patch(false));
        let _ = render_ms(&e, 1000);
        // A legato glide of the ended pluck would be silent.
        assert!(peak(&render_ms(&e, 10)) > 0.05, "a new voice sounds");
        let held = e.held_parts();
        assert_eq!(held.len(), 1, "the new voice: {held:?}");
        assert_eq!(held[0].1, 2);
        assert_near(held[0].2[0], 440.0, "starting from A4");
    }

    #[test]
    fn playing_psl_neither_allocates_nor_frees() {
        let a4 = crate::pattern::parse_note_token("A4").unwrap();
        // 480 bpm would be kinder to the test's length, but a step at 60
        // bpm still renders in a few blocks: legato, then retriggered
        // after the rest, then on the loop wrap.
        let e = playing_psl(
            vec![
                a4,
                psl_note("E5", "PSL03"),
                crate::pattern::Step::REST,
                psl_note("C5", "PSLFF"),
                psl_note("A4", "PSL00"),
            ],
            psl_patch(true),
        );
        let mut buf = vec![0.0f32; 4096 * 2];
        let before = alloc_counter::heap_calls();
        // Six steps: every kind of glide, and the loop wrapping.
        for _ in 0..(6 * 48_000 / 4096 + 1) {
            unsafe { e.render(&mut buf, 4096) };
        }
        assert_eq!(
            alloc_counter::heap_calls(),
            before,
            "the mixer touched the heap"
        );
    }

    #[test]
    fn a_song_sounds_the_same_rendered_a_sample_at_a_time_as_in_long_buffers() {
        // One-sample buffers render every sample on its own, so each step
        // starts on its sample; long ones render chunks split at the steps.
        // At 97 bpm and four steps a beat, with retriggers, the steps and
        // their ticks fall all over the mixer's chunks.
        let notes = || {
            let n = |name| crate::pattern::parse_note_token(name).unwrap();
            vec![
                n("A4"),
                with_cmd(n("E5"), "RET03"),
                crate::pattern::Step::REST,
                with_cmd(n("C5"), "DEL02"),
                with_cmd(n("G4"), "CUT40"),
                with_cmd(n("A4"), "KIL03"),
            ]
        };
        let render = |frames: usize| {
            let e = fresh();
            start_song(
                &e,
                0,
                1,
                one_row_song(vec![(notes(), psl_patch(true))], 97.0, 4.0, true),
            );
            let mut out = Vec::new();
            let mut buf = vec![0.0f32; frames * 2];
            while out.len() < 48_000 * 2 * 2 {
                buf.fill(0.0);
                unsafe { e.render(&mut buf, frames) };
                out.extend_from_slice(&buf);
            }
            out.truncate(48_000 * 2 * 2);
            out
        };
        let one = render(1);
        assert!(one.iter().any(|s| s.abs() > 0.01), "the song sounds");
        for frames in [192, 4096] {
            assert!(render(frames) == one, "in {frames}-frame buffers");
        }
    }

    /// `step` with the step command `text`.
    fn with_cmd(step: crate::pattern::Step, text: &str) -> crate::pattern::Step {
        let cmd = Some(crate::step_command::StepCommand::parse(text, step.kind()).unwrap());
        step.with_cmds(crate::step_command::StepCommands::one(cmd))
    }

    /// `tracks` playing as a one-row song on a fresh engine at `bpm`,
    /// `steps_per_beat`, each on a held instrument, in name order.
    fn playing_tracks(
        tracks: std::collections::BTreeMap<String, Vec<crate::pattern::Step>>,
        bpm: f32,
        steps_per_beat: f32,
        looping: bool,
    ) -> Box<AudioEngine> {
        let patch = InstrumentOpts {
            volume: Some(0.3),
            ..PartOpts {
                model: Some(2),
                shape: Some(1), // ADSR: held until released
                attack_ms: Some(1.0),
                decay_ms: Some(10.0),
                sustain: Some(0.8),
                release_ms: Some(30.0),
                ..Default::default()
            }
            .into()
        };
        // A song has 8 tracks at most: more play as more songs, from slot
        // 0 and song 1 on.
        let tracks: Vec<_> = tracks.into_values().map(|steps| (steps, patch)).collect();
        let e = fresh();
        for (i, chunk) in tracks.chunks(crate::song::MAX_TRACKS).enumerate() {
            let song = one_row_song(chunk.to_vec(), bpm, steps_per_beat, looping);
            start_song(&e, i, i as u64 + 1, song);
        }
        e
    }

    /// Renders `blocks` blocks of 4096 frames of `e`, checking the mixer
    /// touches the heap for none of it.
    fn renders_without_the_heap(e: &AudioEngine, blocks: usize) {
        let mut buf = vec![0.0f32; 4096 * 2];
        let before = alloc_counter::heap_calls();
        for _ in 0..blocks {
            unsafe { e.render(&mut buf, 4096) };
        }
        assert_eq!(
            alloc_counter::heap_calls(),
            before,
            "the mixer touched the heap"
        );
    }

    #[test]
    fn playing_a_bend_then_a_legato_note_that_stops_it_neither_allocates_nor_frees() {
        use crate::pattern::{Step, parse_note_token};
        let note = |n| parse_note_token(n).unwrap();
        // PBN and PVB, then a legato PSL note that stops them, and a KIL.
        let steps = vec![
            with_cmd(note("C4"), "PBN10"),
            with_cmd(Step::TIE, "PVB84"),
            with_cmd(note("E4"), "PSL03"),
            with_cmd(Step::TIE, "PBN80"),
            with_cmd(Step::REST, "KIL00"),
        ];
        let tracks = std::collections::BTreeMap::from([("lead".to_string(), steps)]);
        // 480 bpm, 4 steps a beat: a step is about 1378 samples, so about
        // fifteen steps, the loop wrapping.
        renders_without_the_heap(&playing_tracks(tracks, 480.0, 4.0, true), 5);
    }

    #[test]
    fn playing_tempo_changes_neither_allocates_nor_frees() {
        use crate::pattern::{Step, parse_note_token};
        let note = |n| parse_note_token(n).unwrap();
        // TPO on every kind of step, two tracks setting one on the same
        // step, and the loop wrapping back to a faster tempo.
        let lead = vec![
            with_cmd(note("C4"), "TPOF0"),
            with_cmd(Step::TIE, "TPOC8"),
            with_cmd(Step::REST, "TPOFF"),
            with_cmd(note("E4"), "TPO00"),
        ];
        let bass = vec![
            Step::REST,
            with_cmd(note("C3"), "TPOB4"),
            Step::REST,
            Step::REST,
        ];
        let tracks = std::collections::BTreeMap::from([
            ("bass".to_string(), bass),
            ("lead".to_string(), lead),
        ]);
        // From 240 bpm, 16 steps a beat: a step is 750 samples or fewer, so
        // a few passes of the loop.
        renders_without_the_heap(&playing_tracks(tracks, 240.0, 16.0, true), 4);
    }

    #[test]
    fn playing_cha_and_hop_neither_allocates_nor_frees() {
        use crate::pattern::{Step, parse_note_token};
        let note = |n| parse_note_token(n).unwrap();
        // In a looping song: a track that skips some notes and HOPs back
        // into its phrase part-way in (and once past its end), one a HOPFF
        // stops, and one that plays on.
        let tracks = std::collections::BTreeMap::from([
            (
                "a".to_string(),
                vec![
                    with_cmd(note("C4"), "CHA80"),
                    with_cmd(note("E4"), "CHA40"),
                    with_cmd(Step::TIE, "HOP09"),
                    with_cmd(note("G4"), "CHAFF"),
                    with_cmd(Step::REST, "HOP01"),
                ],
            ),
            (
                "b".to_string(),
                vec![
                    note("C3"),
                    with_cmd(note("G3"), "CHA80"),
                    with_cmd(Step::REST, "HOPFF"),
                ],
            ),
            ("c".to_string(), vec![note("C5"), note("E5")]),
        ]);
        // 480 bpm, 4 steps a beat: about twelve steps, several phrases.
        renders_without_the_heap(&playing_tracks(tracks, 480.0, 4.0, true), 4);
    }
    #[test]
    fn playing_every_step_command_neither_allocates_nor_frees() {
        use crate::pattern::{Step, parse_note_token};
        use crate::step_command::{COMMANDS, CommandType, StepCommand};
        use std::collections::BTreeMap;

        // A value that does something for each type.
        let value = |kind| match kind {
            CommandType::Arp => 0x37,
            CommandType::Ret => 0x82,
            CommandType::Del | CommandType::Off => 0x02,
            CommandType::Kil => 0x04,
            CommandType::Cha => 0x80,
            CommandType::Hop => 0x01,
            CommandType::Tpo => 0xF0,
            CommandType::Pit => 0xF4,
            CommandType::Psl => 0x03,
            CommandType::Pbn => 0x10,
            CommandType::Pvb => 0x44,
            _ => 0x80, // the sound commands
        };
        let with = |step: Step, kind: CommandType| {
            if !kind.allowed_on(step.kind()) {
                return step;
            }
            let cmd = Some(StepCommand {
                kind,
                value: value(kind),
            });
            let cmds = crate::step_command::StepCommands::one(cmd);
            match step {
                Step::Tie { .. } => Step::Tie {
                    volume: Some(0.7),
                    cmds,
                },
                step => step.with_cmds(cmds),
            }
        };
        let note = |n| parse_note_token(n).unwrap();
        // One track per type, the command on each kind of step that allows
        // it: a note after a held one (so PSL glides legato), a tie, a rest
        // (whose release sound and KIL commands shape), then a note after
        // the rest (so PSL starts a new gliding voice).
        let tracks: BTreeMap<String, Vec<Step>> = COMMANDS
            .iter()
            .map(|c| {
                let steps = vec![
                    note("C4"),
                    with(note("E4"), c.kind),
                    with(Step::TIE, c.kind),
                    with(Step::REST, c.kind),
                    with(note("G4"), c.kind),
                ];
                (c.name.to_string(), steps)
            })
            .collect();
        // 480 bpm, 4 steps a beat until the TPO track sets 240 bpm.
        let e = playing_tracks(tracks, 480.0, 4.0, true);
        let mut buf = vec![0.0f32; 4096 * 2];

        let before = alloc_counter::heap_calls();
        // A step at 240 bpm is about 2756 samples: three passes or more,
        // with the loop wrapping, then a stop.
        let mut loudest = 0.0f32;
        for _ in 0..12 {
            unsafe { e.render(&mut buf, 4096) };
            loudest = buf.iter().fold(loudest, |m, s| m.max(s.abs()));
        }
        for (slot, id) in [(0, 1), (1, 2), (2, 3)] {
            e.post(Event::SongStop { slot, id });
        }
        unsafe { e.render(&mut buf, 256) };
        assert_eq!(
            alloc_counter::heap_calls(),
            before,
            "the mixer touched the heap"
        );
        assert!(loudest > 0.01, "the songs played: peak {loudest}");
    }

    #[test]
    fn patch_opts_reads_every_synth_option_from_a_lua_table() {
        let lua = mlua::Lua::new();
        let tbl: mlua::Table = lua
            .load(
                "return { model = 0, freq = 330, volume = 0.25, harmonics = 0.1, shape = 1,
                   attack = 5, hold = 6, decay = 7, sustain = 0.4, release = 8,
                   slide = -12, slide_ms = 90 }",
            )
            .eval()
            .unwrap();
        let opts = InstrumentOpts::from_lua_table(&tbl).unwrap();
        assert_eq!(opts.freq_hz, Some(330.0));
        assert_eq!(opts.volume, Some(0.25));
        assert_eq!(opts.parts[1], None, "a flat table is one part");
        let part = opts.parts[0].unwrap();
        assert_eq!(part.model, Some(0));
        assert_eq!(part.harmonics, Some(0.1));
        assert_eq!(part.shape, Some(1));
        assert_eq!(part.attack_ms, Some(5.0));
        assert_eq!(part.hold_ms, Some(6.0));
        assert_eq!(part.decay_ms, Some(7.0));
        assert_eq!(part.sustain, Some(0.4));
        assert_eq!(part.release_ms, Some(8.0));
        assert_eq!(part.slide_semitones, Some(-12.0));
        assert_eq!(part.slide_ms, Some(90.0));
    }

    #[test]
    fn a_part_that_names_a_waveform_is_an_error_that_says_how_to_migrate() {
        for src in [
            "return { wave = 2 }",
            "return { model = 0, param = 0.25 }",
            "return { parts = { { model = 0 }, { wave = 0 } } }",
        ] {
            let err = read(src).unwrap_err();
            assert!(err.contains("nekomata migrate"), "{src}: {err}");
        }
    }

    #[test]
    fn a_part_without_a_model_plays_virtual_analog_at_its_default_controls() {
        let p = instrument(1, "return { freq = 220 }");
        let part = p.parts[0].unwrap();
        assert_eq!(part.model.model, Model::Va);
        assert_eq!(
            (part.model.harmonics, part.model.timbre, part.model.morph),
            (0.5, 0.5, 0.5)
        );
    }

    #[test]
    fn patch_opts_leaves_missing_lua_options_unset() {
        let lua = mlua::Lua::new();
        let tbl = lua.create_table().unwrap();
        let opts = InstrumentOpts::from_lua_table(&tbl).unwrap();
        assert_eq!(opts.freq_hz, None);
        assert_eq!(opts.parts, [Some(PartOpts::default()), None]);
    }

    #[test]
    fn patch_opts_rejects_a_non_numeric_lua_option() {
        let lua = mlua::Lua::new();
        let tbl: mlua::Table = lua.load("return { freq = 'high' }").eval().unwrap();
        assert!(InstrumentOpts::from_lua_table(&tbl).is_err());
    }

    #[test]
    fn patch_opts_reads_a_model_and_its_controls() {
        let lua = mlua::Lua::new();
        let tbl: mlua::Table = lua
            .load("return { model = 0, harmonics = 0.2, timbre = 0.7, morph = 0.3 }")
            .eval()
            .unwrap();
        let mut patch = InstrumentOpts::from_lua_table(&tbl)
            .unwrap()
            .resolve(1, Bus::Sfx);
        assert_eq!(
            first(&mut patch).model,
            ModelSettings {
                model: Model::Va,
                harmonics: 0.2,
                timbre: 0.7,
                morph: 0.3,
                dx7: Default::default(),
                words: None,
            }
        );
    }

    #[test]
    fn a_model_patch_defaults_and_clamps_its_controls() {
        let opts = PartOpts {
            model: Some(0),
            harmonics: Some(-1.0),
            timbre: Some(4.0),
            morph: None,
            ..Default::default()
        };
        let m = opts.resolve().model;
        assert_eq!((m.harmonics, m.timbre, m.morph), (0.0, 1.0, 0.5));
    }

    /// What `synth.sfx` reads from this Lua table, or its error message.
    fn read(lua_table: &str) -> Result<InstrumentOpts, String> {
        let lua = mlua::Lua::new();
        crate::api::setup_api_lua55(&lua);
        let tbl: mlua::Table = lua.load(lua_table).eval().unwrap();
        InstrumentOpts::from_lua_table(&tbl).map_err(|e| e.to_string())
    }

    #[test]
    fn patch_opts_reads_modulator_slots_from_a_mods_list() {
        let opts = read(
            "return { mods = {
               { shape = synth.ADSR, dest = synth.PITCH, amount = 12,
                 attack = 5, hold = 1, decay = 50, sustain = 0.5, release = 20 },
               { dest = synth.TIMBRE, amount = -0.25 },
               {},
             }, slide_ms = 30 }",
        )
        .unwrap();
        let mut p = opts.resolve(1, Bus::Sfx);
        let mut want = ModSlots::default();
        want.push(ModSpec::envelope(
            ModShape::Adsr,
            EnvSpec {
                attack_ms: 5.0,
                hold_ms: 1.0,
                decay_ms: 50.0,
                sustain: 0.5,
                release_ms: 20.0,
            },
            ModDest::Pitch,
            12.0,
        ));
        // Missing fields: the default AHD envelope, at the level, amount 1.
        let ahd = EnvSpec::default_ahd();
        want.push(ModSpec::envelope(
            ModShape::Ahd,
            ahd,
            ModDest::Timbre,
            -0.25,
        ));
        want.push(ModSpec::envelope(ModShape::Ahd, ahd, ModDest::Level, 1.0));
        assert_eq!(
            p.parts[0].unwrap().slide_ms,
            30.0,
            "a flat table's slide_ms is its part's"
        );
        assert_eq!(first(&mut p).mods, want);
    }

    #[test]
    fn each_part_reads_its_own_mods_list() {
        let p = read(
            "return { parts = {
               { mods = { { dest = synth.PITCH, amount = 7 } } },
               { attack = 9 } } }",
        )
        .unwrap()
        .resolve(1, Bus::Sfx);
        let [Some(a), Some(b)] = p.parts else {
            panic!("two parts: {:?}", p.parts)
        };
        let mut want = ModSlots::default();
        want.push(ModSpec::envelope(
            ModShape::Ahd,
            EnvSpec::default_ahd(),
            ModDest::Pitch,
            7.0,
        ));
        assert_eq!(a.mods, want);
        let env = EnvSpec {
            attack_ms: 9.0,
            ..EnvSpec::default_ahd()
        };
        assert_eq!(b.mods, level(ModShape::Ahd, env), "short form, own part");
    }

    #[test]
    fn a_mods_entry_with_an_lfo_shape_reads_as_an_lfo_in_hz_or_synced() {
        let p = read(
            "return { mods = {
               { lfo = synth.LFO_SINE, rate = 5, dest = synth.PITCH, amount = 0.5 },
               { lfo = synth.LFO_SQUARE, sync = synth.SYNC_1_8, dest = synth.CUTOFF },
               { lfo = synth.LFO_TRIANGLE },
             } }",
        )
        .unwrap()
        .resolve(1, Bus::Sfx);
        assert_eq!(p.tempo_bpm, 120.0, "a sound effect's default tempo");
        let mut want = ModSlots::default();
        want.push(ModSpec::lfo(
            LfoShape::Sine,
            LfoRate::Hz(5.0),
            ModDest::Pitch,
            0.5,
        ));
        want.push(ModSpec::lfo(
            LfoShape::Square,
            LfoRate::Beats(0.5),
            ModDest::Cutoff,
            1.0,
        ));
        // Missing fields: 1 Hz, at the level, amount 1.
        want.push(ModSpec::lfo(
            LfoShape::Triangle,
            LfoRate::Hz(1.0),
            ModDest::Level,
            1.0,
        ));
        assert_eq!(p.parts[0].unwrap().mods, want);
    }

    #[test]
    fn a_mods_entry_with_a_key_it_cannot_take_is_an_error_naming_the_problem() {
        for (table, says) in [
            (
                "return { mods = { { lfo = 9 } } }",
                "modulator 1: unknown lfo 9",
            ),
            (
                "return { mods = { { lfo = synth.LFO_SINE, sync = 99 } } }",
                "modulator 1: unknown sync 99",
            ),
            (
                "return { mods = { { lfo = synth.LFO_SINE, rate = 2, sync = synth.SYNC_1_4 } } }",
                "modulator 1: an LFO takes `rate` or `sync`, not both",
            ),
            (
                "return { mods = { {}, { lfo = synth.LFO_SINE, attack = 3 } } }",
                "modulator 2: `attack` times an envelope, not an LFO",
            ),
            (
                "return { mods = { { rate = 3 } } }",
                "modulator 1: `rate` times an LFO: set `lfo` to an LFO shape",
            ),
            (
                "return { mods = { {}, { lfo = synth.LFO_SINE, model_gate = 1000 } } }",
                "modulator 2: `model_gate` goes on an envelope, not an LFO",
            ),
            (
                "return { mods = { { dest = synth.PITCH, model_gate = 1000 } } }",
                "modulator 1: `model_gate` goes on an envelope aimed at synth.LEVEL",
            ),
        ] {
            let err = read(table).unwrap_err();
            assert!(err.contains(says), "{table}: {err}");
        }
    }

    #[test]
    fn a_part_of_a_model_or_a_sample_reads_its_degrade() {
        let degrade = |table: &str| {
            let part = read(table).unwrap().parts[0].unwrap().resolve();
            part.tone.degrade.get()
        };
        for source in ["model = synth.FM2", "sample = 'kick'"] {
            let with = |key: &str| degrade(&format!("return {{ {source}{key} }}"));
            assert_eq!(with(""), 0.0, "{source}: off by default");
            assert_eq!(with(", degrade = 0.25"), 0.25, "{source}");
            assert_eq!(with(", degrade = 3"), 1.0, "{source}: clamped");
        }
    }

    /// The first 60 ms of a held, quiet VA part (`fields` added), one float
    /// a frame.
    fn degraded_va(fields: &str, posts: &[Event]) -> Vec<f32> {
        let e = fresh();
        e.post(Event::NoteOn(instrument(
            1,
            &format!(
                "return {{ model = 0, freq = 220, volume = 0.1, shape = 1, attack = 0,
                   decay = 0, sustain = 1{fields} }}"
            ),
        )));
        for event in posts {
            e.post(*event);
        }
        render_ms(&e, 60)
    }

    /// Whether `out`, past the mixer's opening ramps, only jumps every
    /// `step` frames, and does jump. Between two jumps the filter that
    /// takes out a model's offset still lets it drift, slowly.
    fn moves_every(out: &[f32], step: usize) -> bool {
        let from = frames(20) / step * step;
        let moved = |k: usize| (out[k] - out[k - 1]).abs() > 1e-4;
        (from + 1..out.len()).all(|k| k % step == 0 || !moved(k))
            && (from + step..out.len()).step_by(step).any(moved)
    }

    #[test]
    fn a_degraded_model_part_holds_each_sample_for_longer() {
        for (degrade, step) in [("0.5", 8), ("1", 64)] {
            let out = degraded_va(&format!(", degrade = {degrade}"), &[]);
            assert!(moves_every(&out, step), "degrade {degrade}");
        }
        assert!(!moves_every(&degraded_va("", &[]), 8), "off by default");
        assert_eq!(degraded_va(", degrade = 0", &[]), degraded_va("", &[]));
    }

    #[test]
    fn a_degraded_model_part_holds_its_aux_output_too() {
        let out = degraded_va(", aux = 1, degrade = 0.5", &[]);
        assert!(moves_every(&out, 8));
    }

    #[test]
    fn a_modulator_or_a_song_moves_a_model_parts_degrade() {
        let modulated = degraded_va_mods();
        assert!(moves_every(&modulated, 8), "a modulator");
        let set = Event::SetSound {
            id: 1,
            control: SoundControl::Degrade,
            value: Some(1.0),
        };
        assert!(
            moves_every(&degraded_va(", degrade = 0.5", &[set]), 64),
            "DEG"
        );
    }

    /// As [`degraded_va`], its degrade lifted from 0 to 0.5 by a held
    /// envelope.
    fn degraded_va_mods() -> Vec<f32> {
        let e = fresh();
        e.post(Event::NoteOn(instrument(
            1,
            "return { model = 0, freq = 220, volume = 0.1, mods = {
               { shape = 1, attack = 0, decay = 0, sustain = 1 },
               { shape = 1, attack = 0, decay = 0, sustain = 1, dest = 8, amount = 0.5 } } }",
        )));
        render_ms(&e, 60)
    }

    #[test]
    fn a_synced_lfo_played_as_a_sound_effect_keeps_the_default_tempo() {
        // 120 bpm: a one-beat square is up for 250 ms, down for 250 ms.
        let e = fresh();
        e.post(Event::NoteOn(instrument(
            1,
            "return { freq = 220, model = 2, timbre = 0, mods = {
               { shape = 1, attack = 0, decay = 0, sustain = 1, release = 5 },
               { lfo = 4, sync = 4, dest = 1, amount = 12 } } }",
        )));
        let mono = render_ms(&e, 1000);
        let ms = |a: usize, b: usize| &mono[frames(a)..frames(b)];
        for cycle in [0, 500] {
            assert_near(pitch_hz(ms(cycle + 10, cycle + 240)), 440.0, "up");
            assert_near(pitch_hz(ms(cycle + 260, cycle + 490)), 110.0, "down");
        }
    }

    #[test]
    fn a_mods_list_that_cannot_be_played_is_an_error_naming_the_problem() {
        for (table, says) in [
            (
                "return { mods = { {}, {}, {}, {}, {} } }",
                "at most 4 modulators, got 5",
            ),
            (
                "return { attack = 3, mods = { {} } }",
                "`attack` sets the envelope `mods` replaces",
            ),
            (
                "return { slide = 3, mods = { {} } }",
                "`slide` sets the envelope `mods` replaces",
            ),
            (
                "return { mods = { { dest = 42 } } }",
                "modulator 1: unknown dest 42",
            ),
            (
                "return { mods = { {}, { shape = 9 } } }",
                "modulator 2: unknown shape 9",
            ),
            ("return { mods = 3 }", "mods"),
            (
                "return { parts = { {}, { decay = 3, mods = { {} } } } }",
                "`decay` sets the envelope `mods` replaces",
            ),
        ] {
            let err = read(table).unwrap_err();
            assert!(err.contains(says), "{table}: {err}");
        }
    }

    #[test]
    fn patch_opts_rejects_an_unknown_model() {
        let lua = mlua::Lua::new();
        let tbl: mlua::Table = lua.load("return { model = 99 }").eval().unwrap();
        let err = InstrumentOpts::from_lua_table(&tbl)
            .unwrap_err()
            .to_string();
        assert!(err.contains("unknown synth model 99"), "{err}");
    }

    #[test]
    fn patch_opts_rejects_an_unknown_shape_as_a_mods_entry_does() {
        let err = read("return { shape = 7 }").unwrap_err();
        assert!(err.contains("unknown shape 7"), "{err}");
        let err = read("return { mods = { { shape = 7 } } }").unwrap_err();
        assert!(err.contains("unknown shape 7"), "{err}");
    }

    #[test]
    fn an_instrument_with_more_than_two_parts_is_an_error_that_says_so() {
        let lua = mlua::Lua::new();
        let tbl: mlua::Table = lua
            .load("return { parts = { { model = 2, timbre = 0 }, { model = 0 }, { model = 0 } } }")
            .eval()
            .unwrap();
        let err = InstrumentOpts::from_lua_table(&tbl)
            .unwrap_err()
            .to_string();
        assert!(err.contains("at most two parts"), "{err}");
        assert!(err.contains("3"), "names how many it got: {err}");
    }

    #[test]
    fn an_instrument_level_slide_ms_is_an_error_that_names_nekomata_migrate() {
        let err = read("return { slide_ms = 60, parts = { { model = 2 } } }").unwrap_err();
        assert!(
            err.contains("slide_ms") && err.contains("PSL") && err.contains("nekomata migrate"),
            "{err}"
        );
        let flat = read("return { model = 2, slide = 3, slide_ms = 60 }").unwrap();
        assert_eq!(
            flat.parts[0].unwrap().slide_ms,
            Some(60.0),
            "a flat table's slide_ms is its part's bend window"
        );
    }

    #[test]
    fn a_part_that_is_not_a_table_is_an_error_that_names_it() {
        let lua = mlua::Lua::new();
        let tbl: mlua::Table = lua
            .load("return { parts = { { model = 2, timbre = 0 }, 'saw' } }")
            .eval()
            .unwrap();
        let err = InstrumentOpts::from_lua_table(&tbl)
            .unwrap_err()
            .to_string();
        assert!(err.contains("part 2"), "{err}");
    }

    #[test]
    fn patch_opts_reads_each_part_and_its_placement() {
        let lua = mlua::Lua::new();
        let tbl: mlua::Table = lua
            .load(
                "return { freq = 220, volume = 0.5, parts = {
                   { model = 0, transpose = 7, detune = -12 },
                   { model = 10, pin = 1000, delay = 80 } } }",
            )
            .eval()
            .unwrap();
        let p = InstrumentOpts::from_lua_table(&tbl)
            .unwrap()
            .resolve(1, Bus::Sfx);
        assert_eq!((p.freq_hz, p.volume), (220.0, 0.5));
        let [Some(a), Some(b)] = p.parts else {
            panic!("two parts: {:?}", p.parts)
        };
        assert_eq!(a.model.model, Model::Va);
        assert_eq!((a.transpose, a.detune_cents, a.pin_hz), (7.0, -12.0, None));
        assert_eq!(b.model.model, Model::Particle);
        assert_eq!((b.pin_hz, b.delay_ms), (Some(1000.0), 80.0));
    }

    #[test]
    fn a_part_drops_a_pin_that_is_no_pitch_and_a_negative_delay() {
        let p = PartOpts {
            pin_hz: Some(-5.0),
            delay_ms: Some(-10.0),
            transpose: Some(f32::NAN),
            ..Default::default()
        }
        .resolve();
        assert_eq!((p.pin_hz, p.delay_ms, p.transpose), (None, 0.0, 0.0));
    }

    #[test]
    fn patch_resolve_applies_defaults() {
        let mut p = InstrumentOpts::default().resolve(1, Bus::Sfx);

        assert_eq!(p.id, 1);
        assert_eq!(p.bus, Bus::Sfx);
        assert_eq!(p.freq_hz, 440.0);
        assert_eq!(p.volume, 1.0);
        assert!(p.parts[1].is_none(), "one part");
        let part = first(&mut p);
        assert_eq!(part.model.model, Model::Va);
        assert_eq!(
            part.mods,
            level(
                ModShape::Ahd,
                EnvSpec {
                    attack_ms: 4.0,
                    hold_ms: 0.0,
                    decay_ms: 120.0,
                    sustain: 1.0,
                    release_ms: 30.0,
                }
            ),
            "the default envelope, aimed at the level, and no slide"
        );
        assert_eq!(part.slide_ms, 120.0); // defaults to decay_ms
        assert_eq!(part.transpose, 0.0);
        assert_eq!(part.detune_cents, 0.0);
        assert_eq!(part.pin_hz, None);
        assert_eq!(part.delay_ms, 0.0);
    }

    #[test]
    fn patch_resolve_overrides_defaults() {
        let opts = InstrumentOpts {
            freq_hz: Some(880.0),
            volume: Some(0.5),
            ..PartOpts {
                model: Some(0),
                harmonics: Some(0.3),
                shape: Some(1), // ADSR
                attack_ms: Some(10.0),
                hold_ms: Some(5.0),
                decay_ms: Some(200.0),
                sustain: Some(0.6),
                release_ms: Some(50.0),
                slide_semitones: Some(12.0),
                slide_ms: Some(150.0),
                ..Default::default()
            }
            .into()
        };
        let mut p = opts.resolve(2, Bus::Music);

        assert_eq!(p.bus, Bus::Music); // bus propagates from the entry point
        assert_eq!((p.freq_hz, p.volume), (880.0, 0.5));
        assert_eq!(p.parts[0].unwrap().slide_ms, 150.0);
        let env = EnvSpec {
            attack_ms: 10.0,
            hold_ms: 5.0,
            decay_ms: 200.0,
            sustain: 0.6,
            release_ms: 50.0,
        };
        assert_eq!(
            first(&mut p).mods,
            ModSlots::short_form(
                ModSpec::envelope(ModShape::Adsr, env, ModDest::Level, 1.0),
                12.0,
                150.0
            )
        );
    }

    #[test]
    fn patch_resolve_slide_ms_defaults_to_decay() {
        let p = PartOpts {
            decay_ms: Some(250.0),
            slide_semitones: Some(5.0),
            slide_ms: None, // not specified
            ..Default::default()
        }
        .resolve();

        let env = EnvSpec {
            decay_ms: 250.0,
            ..EnvSpec::default_ahd()
        };
        assert_eq!(
            p.mods,
            ModSlots::short_form(
                ModSpec::envelope(ModShape::Ahd, env, ModDest::Level, 1.0),
                5.0,
                250.0
            )
        );
        assert_eq!(p.slide_ms, 250.0); // should default to decay
    }

    #[test]
    fn ring_push_pop_fifo_order() {
        let e = fresh();
        unsafe {
            assert!(e.ring.push(Event::NoteOff { id: 1 }));
            assert!(e.ring.push(Event::NoteOff { id: 2 }));
            assert!(matches!(e.ring.pop(), Some(Event::NoteOff { id: 1 })));
            assert!(matches!(e.ring.pop(), Some(Event::NoteOff { id: 2 })));
            assert!(e.ring.pop().is_none());
        }
    }

    #[test]
    fn ring_drops_when_full_without_blocking() {
        let e = fresh();
        unsafe {
            for i in 0..RING_CAP {
                assert!(e.ring.push(Event::NoteOff { id: i as u32 }), "slot {i}");
            }
            // One past capacity is dropped, not blocked.
            assert!(!e.ring.push(Event::NoteOff { id: 999 }));
            // Draining one frees exactly one slot.
            assert!(e.ring.pop().is_some());
            assert!(e.ring.push(Event::NoteOff { id: 1000 }));
        }
    }

    #[test]
    fn ring_wraps_around_many_times() {
        let e = fresh();
        unsafe {
            // Push/pop far more than RING_CAP to exercise index wrap.
            for i in 0..RING_CAP * 4 {
                assert!(e.ring.push(Event::NoteOff { id: i as u32 }));
                assert!(matches!(e.ring.pop(), Some(Event::NoteOff { id }) if id == i as u32));
            }
        }
    }

    #[test]
    fn note_on_claims_a_voice_and_renders_nonzero() {
        let e = fresh();
        assert!(e.post(Event::NoteOn(patch(1, 1.0))));
        let mut buf = vec![0.0f32; 64 * 2];
        unsafe { e.render(&mut buf, 64) };
        // A gated square at full volume produces signal.
        assert!(
            buf.iter().any(|&s| s.abs() > 0.01),
            "expected audible output"
        );
    }

    #[test]
    fn note_off_then_release_finishes_the_voice() {
        let e = fresh();
        e.post(Event::NoteOn(patch(7, 1.0)));
        let mut buf = vec![0.0f32; 32 * 2];
        unsafe { e.render(&mut buf, 32) }; // claim + start
        e.post(Event::NoteOff { id: 7 });
        // Release is 5ms (~220 samples); render well past it.
        let mut buf2 = vec![0.0f32; 512 * 2];
        unsafe { e.render(&mut buf2, 512) };
        // Voice should be reclaimed: a fresh note-on finds a free slot.
        let voices = unsafe { &*e.voices.get() };
        assert!(
            voices.iter().all(|v| !v.active),
            "all voices should be free"
        );
    }

    #[test]
    fn set_param_updates_a_live_voice_and_ignores_unknown_ids() {
        let e = fresh();
        e.post(Event::NoteOn(patch(5, 1.0)));
        let mut buf = vec![0.0f32; 8 * 2];
        unsafe { e.render(&mut buf, 8) }; // claim the voice
        e.post(Event::SetParam {
            id: 5,
            freq_hz: Some(880.0),
            volume: Some(0.25),
        });
        // Unknown id must not touch anything (and must not panic).
        e.post(Event::SetParam {
            id: 999,
            freq_hz: Some(110.0),
            volume: None,
        });
        // Drains the SetParam events and runs past the volume ramp.
        let mut long = vec![0.0f32; 512 * 2];
        unsafe { e.render(&mut long, 512) };
        let voices = unsafe { &*e.voices.get() };
        let v = voices.iter().find(|v| v.active && v.id == 5).unwrap();
        assert_eq!(v.freq_hz, 880.0);
        assert_eq!(v.volume, 0.25);
    }

    #[test]
    fn a_non_finite_volume_change_is_ignored() {
        let e = fresh();
        e.post(Event::NoteOn(patch(4, 0.5)));
        let _ = render_ms(&e, 1);
        e.post(Event::SetParam {
            id: 4,
            freq_hz: None,
            volume: Some(f32::NAN),
        });
        let out = render_ms(&e, 10);
        assert!(out.iter().all(|s| s.is_finite()), "the mix stays finite");
        let voices = unsafe { &*e.voices.get() };
        let v = voices.iter().find(|v| v.active && v.id == 4).unwrap();
        assert_eq!(v.volume, 0.5);
    }

    #[test]
    fn a_non_finite_pitch_change_or_glide_is_ignored() {
        let e = fresh();
        e.post(Event::NoteOn(va(4, 220.0)));
        let _ = render_ms(&e, 1);
        for freq in [f32::NAN, f32::INFINITY] {
            e.post(Event::SetParam {
                id: 4,
                freq_hz: Some(freq),
                volume: None,
            });
            e.post(Event::Glide {
                id: 4,
                freq_hz: freq,
                glide_ms: 10.0,
            });
        }
        let out = render_ms(&e, 100);
        assert!(out.iter().all(|s| s.is_finite()), "the mix stays finite");
        assert_near(pitch_hz(&out[out.len() / 2..]), 220.0, "keeps its pitch");
    }

    #[test]
    fn an_instrument_whose_freq_is_not_a_number_is_an_error() {
        for freq in ["0/0", "math.huge", "-math.huge"] {
            let err = read(&format!("return {{ freq = {freq} }}")).unwrap_err();
            assert!(
                err.contains("freq must be a finite number"),
                "{freq}: {err}"
            );
        }
    }

    #[test]
    fn a_volume_change_ramps_over_about_five_ms_instead_of_jumping() {
        // Peak level over 0.5 ms windows: a 440 Hz square's half period
        // is ~50 samples, so each 22-sample window catches its plateau.
        fn levels(mono: &[f32]) -> Vec<f32> {
            mono.chunks(22)
                .map(|w| w.iter().fold(0.0f32, |m, s| m.max(s.abs())))
                .collect()
        }

        let e = fresh();
        // Quiet, so the soft clip stays near linear.
        e.post(Event::NoteOn(patch(3, 0.2)));
        let _ = render_ms(&e, 20); // settle on the sustain level
        let before = levels(&render_ms(&e, 5));
        let full = before.iter().copied().fold(0.0f32, f32::max);
        assert!(full > 0.02, "a held note sounds: {full}");

        e.post(Event::SetParam {
            id: 3,
            freq_hz: None,
            volume: Some(0.05),
        });
        let after = levels(&render_ms(&e, 15));
        let ratio = |w: usize| after[w] / full;
        // 0.5 ms in: barely moved, not already at a quarter.
        assert!(ratio(0) > 0.85, "no jump: {:?}", &after[..4]);
        // ~2.5 ms in: about halfway down.
        let mid = ratio(5);
        assert!((0.4..0.8).contains(&mid), "mid-ramp {mid}: {after:?}");
        // From ~6 ms on: settled at the new volume.
        for w in 12..after.len() {
            assert!(
                (ratio(w) - 0.25).abs() < 0.03,
                "settled at a quarter, window {w}: {after:?}"
            );
        }
    }

    #[test]
    fn a_kill_silences_a_voice_within_about_five_ms_without_its_release() {
        fn levels(mono: &[f32]) -> Vec<f32> {
            mono.chunks(22)
                .map(|w| w.iter().fold(0.0f32, |m, s| m.max(s.abs())))
                .collect()
        }

        let e = fresh();
        // Half a second of release, which a kill skips.
        let slow_release = one_part(
            3,
            440.0,
            0.2,
            Part {
                mods: level(
                    ModShape::Adsr,
                    EnvSpec {
                        attack_ms: 1.0,
                        hold_ms: 0.0,
                        decay_ms: 1.0,
                        sustain: 0.8,
                        release_ms: 500.0,
                    },
                ),
                ..part(square_model())
            },
        );
        e.post(Event::NoteOn(slow_release));
        let _ = render_ms(&e, 20);
        let full = levels(&render_ms(&e, 5)).into_iter().fold(0.0f32, f32::max);

        e.post(Event::Kill { id: 3 });
        let after = levels(&render_ms(&e, 15));
        assert!(after[0] / full > 0.85, "no click: {:?}", &after[..4]);
        assert!(
            after[12..].iter().all(|&l| l == 0.0),
            "silent from ~6 ms: {after:?}"
        );
        assert!(e.active_owners().is_empty(), "the voice is free");
    }

    #[test]
    fn stop_all_releases_every_voice() {
        let e = fresh();
        for id in 0..4 {
            e.post(Event::NoteOn(patch(id, 1.0)));
        }
        let mut buf = vec![0.0f32; 16 * 2];
        unsafe { e.render(&mut buf, 16) };
        e.post(Event::StopAll);
        unsafe { e.render(&mut buf, 16) };
        let voices = unsafe { &*e.voices.get() };
        assert!(voices.iter().filter(|v| v.active).all(|v| !v.gate));
    }

    #[test]
    fn stop_owner_releases_only_that_sequence() {
        let e = fresh();
        e.post(Event::NoteOn(Instrument {
            owner: 11,
            ..patch(1, 1.0)
        }));
        e.post(Event::NoteOn(Instrument {
            owner: 22,
            ..patch(2, 1.0)
        }));
        let mut buf = vec![0.0f32; 32 * 2];
        unsafe { e.render(&mut buf, 32) };

        e.post(Event::StopOwner { owner: 11 });
        let mut buf2 = vec![0.0f32; 512 * 2];
        unsafe { e.render(&mut buf2, 512) };

        let voices = unsafe { &*e.voices.get() };
        assert!(voices.iter().all(|v| !v.active || v.owner != 11));
        assert!(voices.iter().any(|v| v.active && v.owner == 22));
    }

    #[test]
    fn voice_stealing_when_all_slots_busy() {
        let e = fresh();
        // Fill every slot with sustained (ADSR-gated) voices.
        for id in 0..MAX_VOICES as u32 {
            e.post(Event::NoteOn(patch(id, 1.0)));
        }
        let mut buf = vec![0.0f32; 8 * 2];
        unsafe { e.render(&mut buf, 8) };
        // One more note-on must steal a slot, not be dropped.
        e.post(Event::NoteOn(patch(999, 1.0)));
        unsafe { e.render(&mut buf, 8) };
        let voices = unsafe { &*e.voices.get() };
        assert!(
            voices.iter().any(|v| v.active && v.id == 999),
            "new voice should have stolen a slot"
        );
    }

    #[test]
    fn voices_sound_up_to_the_limit_and_one_more_steals_the_quietest() {
        let e = fresh();
        // Voice 7 is the quietest of the held notes: its envelope sustains
        // lowest (stealing reads the envelope, not the volume).
        let held = |id: u32, sustain: f32| {
            one_part(
                id,
                440.0,
                0.8,
                Part {
                    mods: level(
                        ModShape::Adsr,
                        EnvSpec {
                            attack_ms: 1.0,
                            hold_ms: 0.0,
                            decay_ms: 1.0,
                            sustain,
                            release_ms: 5.0,
                        },
                    ),
                    ..part(square_model())
                },
            )
        };
        for id in 1..=MAX_VOICES as u32 {
            let sustain = if id == 7 { 0.2 } else { 0.8 };
            e.post(Event::NoteOn(held(id, sustain)));
        }
        render_ms(&e, 20);
        let active = |e: &AudioEngine| -> Vec<u32> {
            let voices = unsafe { &*e.voices.get() };
            voices.iter().filter(|v| v.active).map(|v| v.id).collect()
        };
        assert_eq!(active(&e).len(), MAX_VOICES, "every note sounds");

        e.post(Event::NoteOn(held(999, 0.8)));
        render_ms(&e, 1);
        let ids = active(&e);
        assert_eq!(ids.len(), MAX_VOICES, "{ids:?}");
        assert!(ids.contains(&999), "the new note plays: {ids:?}");
        assert!(!ids.contains(&7), "the quietest made way: {ids:?}");
    }

    /// Holds `count` voices for 60 ms, the one with id 7 the quietest.
    fn hold(e: &AudioEngine, count: usize) {
        for id in 1..=count as u32 {
            let sustain = if id == 7 { 0.2 } else { 0.8 };
            e.post(Event::NoteOn(instrument(
                id,
                &format!(
                    "return {{ freq = 220, volume = 0.01, shape = 1, attack = 1, decay = 1, sustain = {sustain} }}"
                ),
            )));
        }
        // Past the time a voice counts as new.
        render_ms(e, 60);
    }

    /// The ids of the voices that play.
    fn playing_ids(e: &AudioEngine) -> Vec<u32> {
        let voices = unsafe { &*e.voices.get() };
        let playing = voices.iter().filter(|v| v.active && !v.killed);
        playing.map(|v| v.id).collect()
    }

    /// Tells `e` that its buffers take `share` of real time, for 200 ms.
    fn take(e: &AudioEngine, share: f32) {
        for _ in 0..20 {
            // SAFETY: this thread is the engine's only renderer.
            unsafe { e.keep_up(share * 0.01, 480) };
        }
    }

    #[test]
    fn a_mixer_that_falls_behind_fades_out_the_quietest_voices() {
        let e = fresh();
        hold(&e, 64);
        take(&e, 0.3);
        assert_eq!(playing_ids(&e).len(), 64, "it keeps up");

        // SAFETY: this thread is the engine's only renderer.
        while playing_ids(&e).len() == 64 {
            unsafe { e.keep_up(0.012, 480) };
        }
        let left = playing_ids(&e);
        assert!(!left.contains(&7), "the quietest went: {left:?}");
        assert!(left.contains(&64), "the newest stayed: {left:?}");
        render_ms(&e, 20);
        assert!(!e.is_sounding(7), "it faded out");
    }

    #[test]
    fn a_new_note_past_the_allowance_takes_the_place_of_the_quietest() {
        let e = fresh();
        hold(&e, 64);
        take(&e, 5.0);
        assert_eq!(playing_ids(&e).len(), allowance::VOICE_BUDGET);
        let oldest = *playing_ids(&e).iter().min().unwrap();
        e.post(Event::NoteOn(patch(999, 1.0)));
        render_ms(&e, 1);
        let ids = playing_ids(&e);
        assert_eq!(ids.len(), allowance::VOICE_BUDGET, "{ids:?}");
        assert!(ids.contains(&999) && !ids.contains(&oldest), "{ids:?}");
    }

    #[test]
    fn the_notes_of_a_chord_do_not_take_each_others_place() {
        let e = fresh();
        hold(&e, 64);
        take(&e, 5.0);
        // None of them has sounded when the next one starts.
        let chord = 900..904u32;
        for id in chord.clone() {
            e.post(Event::NoteOn(patch(id, 1.0)));
        }
        render_ms(&e, 1);
        let ids = playing_ids(&e);
        assert_eq!(ids.len(), allowance::VOICE_BUDGET, "{ids:?}");
        assert!(chord.clone().all(|id| ids.contains(&id)), "{ids:?}");
    }

    #[test]
    fn a_paused_mixer_drops_no_voice() {
        let e = fresh();
        hold(&e, 64);
        e.paused.store(true, Ordering::Relaxed);
        take(&e, 5.0);
        assert_eq!(playing_ids(&e).len(), 64);
    }

    /// `part`'s sound alone at middle C, before the mix's soft clip, held
    /// for `held_ms` of `ms`, its level at full 1 ms after the note-on and
    /// gone 20 ms after its release.
    fn held_part(part: Part, held_ms: usize, ms: usize) -> Vec<f32> {
        let env = EnvSpec {
            attack_ms: 1.0,
            hold_ms: 0.0,
            decay_ms: 1.0,
            sustain: 1.0,
            release_ms: 20.0,
        };
        let part = Part {
            mods: level(ModShape::Adsr, env),
            ..part
        };
        let note = one_part(1, 261.63, 0.5, part);
        AudioEngine::render_released_for_test(note, frames(held_ms), frames(ms))
            .into_iter()
            .map(f32::atanh)
            .collect()
    }

    fn mean(w: &[f32]) -> f32 {
        w.iter().sum::<f32>() / w.len() as f32
    }

    /// `model` played with its three controls at these values.
    fn model_at(model: Model, harmonics: f32, timbre: f32, morph: f32) -> ModelSettings {
        ModelSettings {
            model,
            harmonics,
            timbre,
            morph,
            ..sine_model()
        }
    }

    #[test]
    fn no_model_puts_a_constant_offset_in_the_mix() {
        const CORNERS: [f32; 3] = [0.0, 0.5, 1.0];
        let offsets = |model: Model| {
            let mut found = Vec::new();
            for i in 0..54 {
                let [harmonics, timbre, morph] = [i / 18, i / 6 % 3, i / 2 % 3].map(|c| CORNERS[c]);
                let aux = (i % 2) as f32;
                let mut p = part(model_at(model, harmonics, timbre, morph));
                p.tone.aux = aux;
                let offset = mean(&held_part(p, 600, 600)[frames(300)..]);
                if offset.abs() > 0.01 {
                    found.push(format!(
                        "{} harmonics {harmonics} timbre {timbre} morph {morph} aux {aux}: {offset:+.3}",
                        model.lua_name()
                    ));
                }
            }
            found
        };
        // Filtered noise rumbles at random, down to where a mean still wanders.
        let pitched = |m: &&Model| **m != Model::FilteredNoise;
        let failures: Vec<String> = std::thread::scope(|s| {
            let models: Vec<_> = Model::ALL
                .chunks(6)
                .map(|models| {
                    s.spawn(|| {
                        models
                            .iter()
                            .filter(pitched)
                            .flat_map(|&m| offsets(m))
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            models.into_iter().flat_map(|t| t.join().unwrap()).collect()
        });
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// A narrow pulse, nearly all offset, its edges rounded by a low-pass
    /// so that a click would stand out.
    const OFFSET_PULSE: &str = "model = 0, timbre = 0, morph = 1, filter = 0, cutoff = 0.5";

    #[test]
    fn a_slowly_moving_control_leaves_little_of_a_models_offset_in_the_mix() {
        // Timbre swings the pulse between narrow and square, once in 2 s.
        let note = instrument(
            1,
            "return { freq = 261.63, volume = 0.5, model = 0, timbre = 0.25, morph = 1, mods = {
               { shape = 1, attack = 1, decay = 0, sustain = 1 },
               { lfo = 1, rate = 0.5, dest = 3, amount = 0.25 } } }",
        );
        let out = AudioEngine::render_released_for_test(note, frames(3000), frames(3000));
        // Each window holds whole cycles of the note, to a sample.
        let worst = out[frames(200)..]
            .as_chunks::<3669>()
            .0
            .iter()
            .fold(0.0f32, |m, w| m.max(mean(w).abs()));
        // Held still at its narrowest, the pulse's own offset is 0.229.
        assert!(worst < 0.229 / 5.0, "an offset of {worst}");
    }

    #[test]
    fn a_model_that_loses_an_offset_starts_ends_and_retriggers_without_a_click() {
        let note = |id| {
            instrument(
                id,
                &format!(
                    "return {{ freq = 261.63, volume = 0.5, {OFFSET_PULSE}, mods = {{
                       {{ shape = 1, attack = 5, decay = 0, sustain = 1, release = 20 }} }} }}"
                ),
            )
        };
        let e = fresh();
        e.post(Event::NoteOn(note(1)));
        let mut out = render_ms(&e, 300);
        // Retriggered as it is let go, then let go for good.
        e.post(Event::NoteOff { id: 1 });
        e.post(Event::NoteOn(note(2)));
        out.extend(render_ms(&e, 300));
        e.post(Event::NoteOff { id: 2 });
        out.extend(render_ms(&e, 100));
        let steepest = |ms: std::ops::Range<usize>| {
            out[frames(ms.start)..frames(ms.end)]
                .windows(2)
                .fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()))
        };
        let held = steepest(200..299);
        for (what, ms) in [("start", 0..50), ("retrigger", 299..350), ("end", 599..700)] {
            let steepest = steepest(ms);
            assert!(
                steepest < held * 1.1,
                "{what}: jumps {steepest}, held {held}"
            );
        }
        assert_eq!(out.last(), Some(&0.0), "the last note ended");
    }

    #[test]
    fn a_sample_part_keeps_its_files_own_offset() {
        let wav = crate::sample::test_support::wav16(SAMPLE_RATE, 1, &[8192; 24_000]);
        let sample = crate::sample::bank::sample_of(Some(wav)).unwrap();
        let name = SampleName::intern("offset-test").unwrap();
        let note = instrument(
            1,
            "return { sample = 'offset-test', freq = 261.63, volume = 0.5, mods = {
               { shape = 1, attack = 1, decay = 0, sustain = 1 } } }",
        );
        let n = frames(300);
        let out = AudioEngine::render_samples_for_test(note, &[(name, sample)], n, n);
        let offset = mean(&out[frames(200)..]);
        // A quarter of full scale, at half volume.
        assert!((offset - 0.125f32.tanh()).abs() < 0.002, "{offset}");
    }

    #[test]
    fn soft_clip_keeps_a_hot_chord_off_the_rail_yet_passes_quiet_signals() {
        // Hot case: three full-scale-ish sustained voices that summed past
        // unity and used to flat-top against the +/-1 clamp (audible buzz).
        let e = fresh();
        for (i, f) in [261.63f32, 329.63, 392.00].iter().enumerate() {
            e.post(Event::NoteOn(one_part(
                i as u32 + 1,
                *f,
                0.5,
                Part {
                    mods: level(
                        ModShape::Adsr,
                        EnvSpec {
                            attack_ms: 8.0,
                            hold_ms: 0.0,
                            decay_ms: 140.0,
                            sustain: 0.8,
                            release_ms: 120.0,
                        },
                    ),
                    ..part(sine_model())
                },
            )));
        }
        let n = frames(500);
        let mut buf = vec![0.0f32; n * 2];
        unsafe { e.render(&mut buf, n) };
        // No sample is pinned to the rail in the sustain region (was ~3%).
        let railed = buf
            .iter()
            .skip(frames(200) * 2)
            .filter(|s| s.abs() >= 0.999_99)
            .count();
        assert_eq!(railed, 0, "soft-clip should not flat-top against the rail");
        // Still strictly bounded (tanh asymptote).
        assert!(buf.iter().all(|s| s.abs() < 1.0));

        // Quiet single voice passes through near-transparently: a lone
        // sine at half volume, 0.3 at its peak, peaks near 0.3, not
        // visibly squashed.
        let e2 = fresh();
        e2.post(Event::NoteOn(one_part(
            1,
            220.0,
            0.5,
            Part {
                mods: level(
                    ModShape::Adsr,
                    EnvSpec {
                        attack_ms: 1.0,
                        hold_ms: 0.0,
                        decay_ms: 1.0,
                        sustain: 1.0,
                        release_ms: 5.0,
                    },
                ),
                ..part(sine_model())
            },
        )));
        let mut q = vec![0.0f32; frames(100) * 2];
        unsafe { e2.render(&mut q, frames(100)) };
        let peak = q
            .iter()
            .skip(frames(10) * 2)
            .fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(
            peak > 0.27 && peak < 0.31,
            "quiet voice peak {peak} should be ~0.3"
        );
    }

    #[test]
    fn slide_bends_pitch_upward_over_its_window() {
        // A sine with a +24 semitone slide over 100ms should oscillate
        // faster at the end of the window than at the start. Count zero
        // crossings in an early vs late mono segment.
        let e = fresh();
        e.post(Event::NoteOn(one_part(
            1,
            220.0,
            1.0,
            Part {
                mods: ModSlots::short_form(
                    ModSpec::envelope(ModShape::Adsr, held(0.0), ModDest::Level, 1.0),
                    24.0, // +2 octaves -> ~4x frequency
                    100.0,
                ),
                slide_ms: 100.0,
                ..part(sine_model())
            },
        )));
        let n = frames(100);
        let mut buf = vec![0.0f32; n * 2];
        unsafe { e.render(&mut buf, n) };
        let crossings = |range: std::ops::Range<usize>| {
            let mut c = 0;
            for i in (range.start + 1)..range.end {
                if (buf[i * 2] >= 0.0) != (buf[(i - 1) * 2] >= 0.0) {
                    c += 1;
                }
            }
            c
        };
        let early = crossings(0..frames(10)); // first 10ms (~base 220Hz)
        let late = crossings(frames(90)..n); // last 10ms (~880Hz)
        assert!(
            late > early * 2,
            "slide should raise pitch: early={early} late={late}"
        );
    }

    #[test]
    fn paused_render_is_silent_then_resumes_the_same_voice() {
        let e = fresh();
        e.post(Event::NoteOn(patch(1, 0.8))); // sustaining ADSR voice

        // Let it reach sustain, and confirm it's actually making sound.
        let mut warm = vec![0.0f32; frames(100) * 2];
        unsafe { e.render(&mut warm, frames(100)) };
        let peak = warm.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.1, "voice should be audible before pause: {peak}");

        // Paused: render must add nothing (additive mix => exact silence).
        e.set_paused(true);
        let mut buf = vec![0.0f32; frames(100) * 2];
        unsafe { e.render(&mut buf, frames(100)) };
        assert!(
            buf.iter().all(|s| *s == 0.0),
            "paused render must be silent"
        );

        // Resumed: the same sustained voice keeps sounding (state was frozen,
        // not torn down).
        e.set_paused(false);
        let mut after = vec![0.0f32; frames(100) * 2];
        unsafe { e.render(&mut after, frames(100)) };
        let peak = after.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(
            peak > 0.1,
            "voice should resume audibly after pause: {peak}"
        );
    }

    #[test]
    fn render_adds_into_existing_buffer_contents() {
        let e = fresh();
        e.post(Event::NoteOn(patch(1, 1.0)));
        let mut buf = vec![0.25f32; 8 * 2]; // pretend other audio is present
        unsafe { e.render(&mut buf, 8) };
        // We add, never overwrite: every sample stayed >= the prior content
        // minus full-scale, and the buffer changed somewhere.
        assert!(buf.iter().any(|&s| (s - 0.25).abs() > 1e-6));
    }

    #[test]
    fn voice_rides_its_own_bus_master_not_the_other() {
        let music_patch = || {
            let mut p = patch(1, 1.0);
            p.bus = Bus::Music;
            p
        };

        // Music bus muted -> a lone Music voice is exact silence, even with the
        // Sfx master wide open. (Proves it isn't reading the Sfx master.)
        let e = fresh();
        e.set_music_volume(0.0);
        e.set_sfx_volume(1.0);
        e.post(Event::NoteOn(music_patch()));
        let mut buf = vec![0.0f32; 256 * 2];
        unsafe { e.render(&mut buf, 256) };
        assert!(
            buf.iter().all(|&s| s == 0.0),
            "muted music bus must silence a music voice"
        );

        // Music bus open, Sfx muted -> the same Music voice still sounds.
        // (Proves it isn't routed through the Sfx master.)
        let e2 = fresh();
        e2.set_music_volume(1.0);
        e2.set_sfx_volume(0.0);
        e2.post(Event::NoteOn(music_patch()));
        let mut buf2 = vec![0.0f32; 256 * 2];
        unsafe { e2.render(&mut buf2, 256) };
        assert!(
            buf2.iter().any(|&s| s.abs() > 0.01),
            "music voice should sound while its bus is up (sfx muted)"
        );

        // Symmetric check: an Sfx voice is silenced by the Sfx master while the
        // Music master is open.
        let e3 = fresh();
        e3.set_sfx_volume(0.0);
        e3.set_music_volume(1.0);
        e3.post(Event::NoteOn(patch(1, 1.0))); // Sfx by default
        let mut buf3 = vec![0.0f32; 256 * 2];
        unsafe { e3.render(&mut buf3, 256) };
        assert!(
            buf3.iter().all(|&s| s == 0.0),
            "muted sfx bus must silence an sfx voice"
        );
    }

    /// A full-sustain ADSR envelope with this attack and a 5 ms release.
    fn held(attack_ms: f32) -> EnvSpec {
        EnvSpec {
            attack_ms,
            hold_ms: 0.0,
            decay_ms: 0.0,
            sustain: 1.0,
            release_ms: 5.0,
        }
    }

    /// `p` with the short form's slide of `semitones` over `ms` added.
    fn slid(mut p: Instrument, semitones: f32, ms: f32) -> Instrument {
        first(&mut p).mods = ModSlots::short_form(
            ModSpec::envelope(ModShape::Adsr, held(0.0), ModDest::Level, 1.0),
            semitones,
            ms,
        );
        p
    }

    /// A sustaining sine at `freq_hz` with no bend and no glide.
    fn sine(id: u32, freq_hz: f32, attack_ms: f32) -> Instrument {
        one_part(
            id,
            freq_hz,
            1.0,
            Part {
                mods: level(ModShape::Adsr, held(attack_ms)),
                ..part(sine_model())
            },
        )
    }

    /// Renders `ms` milliseconds of mono output.
    fn render_ms(e: &AudioEngine, ms: usize) -> Vec<f32> {
        let n = frames(ms);
        let mut buf = vec![0.0f32; n * 2];
        unsafe { e.render(&mut buf, n) };
        buf.iter().step_by(2).copied().collect()
    }

    /// Pitch in Hz over a mono segment, from its zero crossings.
    fn pitch_hz(mono: &[f32]) -> f32 {
        let crossings = mono
            .windows(2)
            .filter(|w| (w[0] >= 0.0) != (w[1] >= 0.0))
            .count();
        crossings as f32 / 2.0 / (mono.len() as f32 / SAMPLE_RATE as f32)
    }

    fn assert_near(hz: f32, want: f32, what: &str) {
        assert!(
            (hz - want).abs() < want * 0.08,
            "{what}: measured {hz} Hz, want ~{want} Hz"
        );
    }

    #[test]
    fn a_glide_starts_at_the_previous_pitch_and_reaches_its_own_over_glide_ms() {
        // An 880 Hz note gliding up from 440 Hz (12 semitones below) over 100 ms.
        let e = fresh();
        let mut p = sine(1, 880.0, 0.0);
        p.glide_from_semitones = -12.0;
        p.glide_ms = 100.0;
        e.post(Event::NoteOn(p));
        let mono = render_ms(&e, 200);
        let ms = |a: usize, b: usize| &mono[frames(a)..frames(b)];
        assert!(
            pitch_hz(ms(0, 10)) < 520.0,
            "starts near 440 Hz: {}",
            pitch_hz(ms(0, 10))
        );
        assert_near(pitch_hz(ms(110, 200)), 880.0, "after the glide");
    }

    #[test]
    fn a_glide_adds_to_the_patch_bend() {
        // Glide up from -12 while the bend goes down to -12 over the same
        // window: the two offsets cancel into a steady 220 Hz.
        let e = fresh();
        let mut p = slid(sine(1, 440.0, 0.0), -12.0, 100.0);
        p.glide_from_semitones = -12.0;
        p.glide_ms = 100.0;
        e.post(Event::NoteOn(p));
        let mono = render_ms(&e, 200);
        assert_near(pitch_hz(&mono[..frames(50)]), 220.0, "first 50 ms");
        assert_near(pitch_hz(&mono[frames(50)..frames(100)]), 220.0, "50-100 ms");
        assert_near(pitch_hz(&mono[frames(100)..]), 220.0, "after both windows");
    }

    #[test]
    fn a_legato_glide_moves_a_held_voice_without_a_new_attack() {
        // A slow 50 ms attack: a retrigger would restart from silence.
        let e = fresh();
        e.post(Event::NoteOn(sine(1, 440.0, 50.0)));
        let held = render_ms(&e, 100);
        assert_near(pitch_hz(&held[frames(50)..]), 440.0, "before the glide");

        e.post(Event::Glide {
            id: 1,
            freq_hz: 880.0,
            glide_ms: 100.0,
        });
        let mono = render_ms(&e, 250);
        let first = mono[..frames(10)]
            .iter()
            .fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(first > 0.5, "no new attack: first 10 ms peak {first}");
        assert!(
            pitch_hz(&mono[..frames(10)]) < 520.0,
            "starts at the held pitch: {}",
            pitch_hz(&mono[..frames(10)])
        );
        assert_near(pitch_hz(&mono[frames(110)..]), 880.0, "after the glide");
    }

    #[test]
    fn a_legato_glide_ignores_unknown_voices() {
        let e = fresh();
        e.post(Event::NoteOn(sine(1, 440.0, 0.0)));
        e.post(Event::Glide {
            id: 99,
            freq_hz: 880.0,
            glide_ms: 10.0,
        });
        let mono = render_ms(&e, 100);
        assert_near(pitch_hz(&mono[frames(50)..]), 440.0, "untouched voice");
    }

    fn bend(id: u32, semitones_per_second: f32) -> Event {
        Event::PitchMotion {
            id,
            motion: PitchMotion::Bend {
                semitones_per_second,
            },
        }
    }

    #[test]
    fn a_bend_moves_a_held_voice_steadily_until_a_reset() {
        let e = fresh();
        e.post(Event::NoteOn(sine(1, 440.0, 0.0)));
        e.post(bend(1, 12.0));
        let mono = render_ms(&e, 500);
        // An octave a second: 3 semitones up at 250 ms, 4.5 at 375 ms.
        assert_near(
            pitch_hz(&mono[frames(230)..frames(270)]),
            523.25,
            "at 250 ms",
        );
        assert_near(
            pitch_hz(&mono[frames(355)..frames(395)]),
            570.61,
            "at 375 ms",
        );
        e.post(Event::PitchMotion {
            id: 1,
            motion: PitchMotion::Reset,
        });
        let mono = render_ms(&e, 100);
        assert_near(pitch_hz(&mono), 440.0, "back on the note");
    }

    #[test]
    fn a_bend_goes_on_on_top_of_an_arpeggios_jumps() {
        // An `ARP` moves the held voice with 0 ms glides; a `PBN` on it
        // keeps bending from wherever the arpeggio puts the note.
        let e = fresh();
        e.post(Event::NoteOn(sine(1, 440.0, 0.0)));
        e.post(bend(1, 12.0));
        render_ms(&e, 250); // 3 semitones up
        e.post(Event::Glide {
            id: 1,
            freq_hz: 440.0 * 2f32.powf(4.0 / 12.0),
            glide_ms: 0.0,
        });
        let mono = render_ms(&e, 250);
        // 4 from the jump, 4.5 bent at 375 ms.
        assert_near(
            pitch_hz(&mono[frames(105)..frames(145)]),
            440.0 * 2f32.powf(8.5 / 12.0),
            "the jump plus the bend so far",
        );
    }

    #[test]
    fn a_negative_bend_moves_down() {
        let e = fresh();
        e.post(Event::NoteOn(sine(1, 440.0, 0.0)));
        e.post(bend(1, -12.0));
        let mono = render_ms(&e, 500);
        assert_near(
            pitch_hz(&mono[frames(230)..frames(270)]),
            369.99,
            "at 250 ms",
        );
    }

    #[test]
    fn a_new_bend_rate_carries_on_from_where_the_bend_is() {
        let e = fresh();
        e.post(Event::NoteOn(sine(1, 440.0, 0.0)));
        e.post(bend(1, 12.0));
        render_ms(&e, 500);
        e.post(bend(1, -12.0));
        let mono = render_ms(&e, 500);
        assert_near(pitch_hz(&mono[..frames(40)]), 622.25, "no jump");
        assert_near(
            pitch_hz(&mono[frames(460)..]),
            440.0,
            "back down after 500 ms",
        );
    }

    #[test]
    fn a_bend_stops_four_octaves_away() {
        let e = fresh();
        e.post(Event::NoteOn(sine(1, 110.0, 0.0)));
        e.post(bend(1, 480.0));
        render_ms(&e, 200);
        let (_, _, pitches) = &e.held_parts()[0];
        assert!(
            (pitches[0] - 110.0 * 16.0).abs() < 1.0,
            "48 semitones up: {pitches:?}"
        );
    }

    #[test]
    fn a_vibrato_swings_either_side_of_the_note() {
        // 2 Hz, two semitones either side: up at 125 ms, down at 375 ms.
        let e = fresh();
        e.post(Event::NoteOn(sine(1, 440.0, 0.0)));
        e.post(Event::PitchMotion {
            id: 1,
            motion: PitchMotion::Vibrato {
                hz: 2.0,
                semitones: 2.0,
            },
        });
        let mono = render_ms(&e, 1000);
        assert_near(pitch_hz(&mono[frames(105)..frames(145)]), 493.88, "the top");
        assert_near(
            pitch_hz(&mono[frames(355)..frames(395)]),
            392.0,
            "the bottom",
        );
        assert_near(pitch_hz(&mono), 440.0, "centred on the note");
        e.post(Event::PitchMotion {
            id: 1,
            motion: PitchMotion::Reset,
        });
        let mono = render_ms(&e, 200);
        assert_near(pitch_hz(&mono[frames(105)..frames(145)]), 440.0, "stopped");
    }

    #[test]
    fn a_non_finite_bend_or_vibrato_is_ignored() {
        let e = fresh();
        e.post(Event::NoteOn(sine(1, 440.0, 0.0)));
        e.post(bend(1, f32::NAN));
        e.post(Event::PitchMotion {
            id: 1,
            motion: PitchMotion::Vibrato {
                hz: f32::INFINITY,
                semitones: 1.0,
            },
        });
        let mono = render_ms(&e, 200);
        assert_near(pitch_hz(&mono[frames(100)..]), 440.0, "untouched voice");
    }

    /// A `PSL` note at 880 Hz on voice `id`, gliding up from 440 Hz over
    /// 100 ms, with a slow 50 ms attack so a retrigger shows.
    fn glided_a5(id: u32) -> Instrument {
        let mut note = sine(id, 880.0, 50.0);
        note.glide_from_semitones = -12.0;
        note.glide_ms = 100.0;
        note
    }

    /// The first 10 ms of `mono`'s peak.
    fn onset_peak(mono: &[f32]) -> f32 {
        mono[..frames(10)]
            .iter()
            .fold(0.0f32, |m, s| m.max(s.abs()))
    }

    #[test]
    fn a_glided_note_moves_a_still_sounding_voice_legato() {
        let e = fresh();
        e.post(Event::NoteOn(sine(1, 440.0, 50.0)));
        let _ = render_ms(&e, 100);
        e.post(Event::GlideNote {
            from: 1,
            note: glided_a5(2),
        });
        let mono = render_ms(&e, 250);
        assert!(
            onset_peak(&mono) > 0.5,
            "no new attack: {}",
            onset_peak(&mono)
        );
        assert!(
            pitch_hz(&mono[..frames(10)]) < 520.0,
            "starts at the held pitch"
        );
        assert_near(pitch_hz(&mono[frames(110)..]), 880.0, "after the glide");
        let held: Vec<u32> = e.held_parts().iter().map(|(_, id, _)| *id).collect();
        assert_eq!(held, vec![2], "one voice, the note's from now on");
    }

    #[test]
    fn a_legato_glided_note_plays_at_its_own_volume() {
        let e = fresh();
        e.post(Event::NoteOn(sine(1, 440.0, 0.0)));
        let held = rms(&render_ms(&e, 100)[frames(50)..]);
        let mut quiet = glided_a5(2);
        quiet.volume = 0.5;
        e.post(Event::GlideNote {
            from: 1,
            note: quiet,
        });
        let mono = render_ms(&e, 250);
        assert_eq!(e.held_parts().len(), 1, "legato: one voice");
        let after = rms(&mono[frames(150)..]);
        assert!(
            (after / held - 0.5).abs() < 0.05,
            "half the held level: {after} vs {held}"
        );
    }

    #[test]
    fn a_legato_glided_note_stops_the_bend_gliding_from_the_bent_pitch() {
        let e = fresh();
        e.post(Event::NoteOn(sine(1, 440.0, 0.0)));
        e.post(bend(1, 24.0));
        let _ = render_ms(&e, 500);
        // Bent an octave up, to 880 Hz: a glide into A5 holds still.
        e.post(Event::GlideNote {
            from: 1,
            note: glided_a5(2),
        });
        let mono = render_ms(&e, 300);
        assert_near(pitch_hz(&mono[..frames(40)]), 880.0, "from the bent pitch");
        assert_near(pitch_hz(&mono[frames(200)..]), 880.0, "no bend after it");
    }

    #[test]
    fn a_glided_note_after_its_voice_has_ended_starts_a_new_voice_that_glides() {
        let e = fresh();
        // A pluck: 20 ms, then silent and done.
        let pluck = one_part(
            1,
            440.0,
            1.0,
            Part {
                mods: level(
                    ModShape::Ahd,
                    EnvSpec {
                        attack_ms: 0.0,
                        hold_ms: 0.0,
                        decay_ms: 20.0,
                        sustain: 0.0,
                        release_ms: 5.0,
                    },
                ),
                ..part(sine_model())
            },
        );
        e.post(Event::NoteOn(pluck));
        let _ = render_ms(&e, 200);
        assert!(e.active_owners().is_empty(), "the pluck has ended");
        e.post(Event::GlideNote {
            from: 1,
            note: glided_a5(2),
        });
        let mono = render_ms(&e, 250);
        assert!(
            onset_peak(&mono) < 0.3,
            "a new attack: {}",
            onset_peak(&mono)
        );
        assert!(
            pitch_hz(&mono[frames(10)..frames(30)]) < 600.0,
            "starts near the old pitch: {}",
            pitch_hz(&mono[frames(10)..frames(30)])
        );
        assert_near(pitch_hz(&mono[frames(110)..]), 880.0, "after the glide");
    }

    #[test]
    fn a_glided_note_after_a_released_voice_retriggers_and_lets_it_go() {
        let e = fresh();
        e.post(Event::NoteOn(sine(1, 440.0, 0.0)));
        let _ = render_ms(&e, 50);
        e.post(Event::NoteOff { id: 1 });
        e.post(Event::GlideNote {
            from: 1,
            note: glided_a5(2),
        });
        let _ = render_ms(&e, 100);
        let held: Vec<u32> = e.held_parts().iter().map(|(_, id, _)| *id).collect();
        assert_eq!(held, vec![2], "only the new voice is held");
    }

    #[test]
    fn a_note_plays_at_its_pitch_on_a_48_khz_device() {
        // The device opens at 48 kHz: one second of output is 48 000
        // frames, and a 440 Hz sine crosses zero 880 times in it.
        let e = fresh();
        e.post(Event::NoteOn(sine(1, 440.0, 0.0)));
        let mut buf = vec![0.0f32; 48_000 * 2];
        unsafe { e.render(&mut buf, 48_000) };
        let crossings = buf
            .chunks(2)
            .map(|f| f[0])
            .collect::<Vec<_>>()
            .windows(2)
            .filter(|w| (w[0] >= 0.0) != (w[1] >= 0.0))
            .count();
        assert!(
            (878..=882).contains(&crossings),
            "{crossings} zero crossings in one second, want ~880 (440 Hz)"
        );
    }

    /// A sustaining virtual-analog patch at `freq_hz`, set to a plain
    /// triangle (no detune, no square) so its zero crossings give its pitch.
    fn va(id: u32, freq_hz: f32) -> Instrument {
        let mut p = sine(id, freq_hz, 0.0);
        first(&mut p).model = ModelSettings {
            model: Model::Va,
            harmonics: 0.5,
            timbre: 0.0,
            morph: 0.0,
            dx7: Default::default(),
            words: None,
        };
        p
    }

    fn peak(mono: &[f32]) -> f32 {
        mono.iter().fold(0.0f32, |m, s| m.max(s.abs()))
    }

    #[test]
    fn a_model_patch_sounds_at_its_pitch_as_one_voice() {
        let e = fresh();
        e.post(Event::NoteOn(va(7, 220.0)));
        let mono = render_ms(&e, 200);
        assert!(peak(&mono) > 0.3, "sounds: peak {}", peak(&mono));
        assert_near(pitch_hz(&mono[frames(20)..]), 220.0, "VA at 220 Hz");
        assert_eq!(e.active_owners().len(), 1, "one voice");

        e.post(Event::NoteOff { id: 7 });
        render_ms(&e, 50);
        assert!(e.active_owners().is_empty(), "the voice id stops it");
        assert_eq!(peak(&render_ms(&e, 10)), 0.0, "silent once stopped");
    }

    #[test]
    fn a_model_patch_follows_set_freq() {
        let e = fresh();
        e.post(Event::NoteOn(va(1, 220.0)));
        render_ms(&e, 20);
        e.post(Event::SetParam {
            id: 1,
            freq_hz: Some(440.0),
            volume: None,
        });
        let mono = render_ms(&e, 200);
        assert_near(pitch_hz(&mono[frames(20)..]), 440.0, "retuned");
    }

    #[test]
    fn a_model_patch_slides_its_pitch() {
        let e = fresh();
        e.post(Event::NoteOn(slid(va(1, 440.0), -12.0, 50.0)));
        let mono = render_ms(&e, 200);
        assert_near(pitch_hz(&mono[frames(100)..]), 220.0, "after the slide");
    }

    #[test]
    fn a_note_on_carrying_two_parts_stays_a_fixed_size_copy_value() {
        fn is_copy<T: Copy>() {}
        is_copy::<Event>();
        // The ring holds RING_CAP (256) of them, so a note-on growing large
        // grows the engine with it. Each part carries four modulator slots
        // (about 160 bytes), its placement, its pan and its tone (about
        // 30), about 260 bytes a part: 560 bytes an event, a ring of
        // 140 KB and its two cursors.
        assert!(
            size_of::<Event>() <= 560,
            "Event is {} bytes",
            size_of::<Event>()
        );
        assert!(
            size_of::<EventRing>() <= 141 * 1024,
            "the event ring is {} KB",
            size_of::<EventRing>() / 1024
        );
    }

    #[test]
    fn mixing_two_part_model_instruments_neither_allocates_nor_frees() {
        let e = fresh();
        let mut buf = vec![0.0f32; 4096 * 2];
        // Two model parts each: the second a fifth up, 20 ms late. Every
        // part runs its whole tone (filter, aux, gate, amp), each its own.
        let two_parts = |id: u32| {
            let mut p = va(id, 110.0 * id as f32);
            first(&mut p).tone = ToneSettings {
                filter: Some(FilterType::BandPass),
                aux: 0.5,
                amp: 0.5,
                ..gate(0.5, 0.5)
            };
            p.parts[1] = Some(Part {
                transpose: 7.0,
                delay_ms: 20.0,
                tone: ToneSettings {
                    filter: Some(FilterType::LowPass),
                    resonance: 0.8,
                    ..gate(0.3, 0.1)
                },
                ..p.parts[0].unwrap()
            });
            p
        };
        let before = alloc_counter::heap_calls();
        for id in 1..=MAX_VOICES as u32 + 2 {
            // More voices than slots: the last two steal.
            e.post(Event::NoteOn(two_parts(id)));
        }
        unsafe { e.render(&mut buf, 4096) };
        e.post(Event::SetParam {
            id: 3,
            freq_hz: Some(300.0),
            volume: Some(0.5),
        });
        e.post(Event::NoteOff { id: 4 });
        e.post(Event::NoteOn(two_parts(1)));
        unsafe { e.render(&mut buf, 4096) };
        e.post(Event::StopAll);
        unsafe { e.render(&mut buf, 4096) };
        assert_eq!(
            alloc_counter::heap_calls(),
            before,
            "the mixer touched the heap"
        );
        assert!(buf.iter().any(|s| *s != 0.0), "the voices sounded");
    }

    /// The tone of the first part a Lua options table resolves to.
    fn tone_of(src: &str) -> mlua::Result<ToneSettings> {
        let lua = mlua::Lua::new();
        let tbl: mlua::Table = lua.load(src).eval()?;
        let mut p = InstrumentOpts::from_lua_table(&tbl)?.resolve(1, Bus::Sfx);
        Ok(first(&mut p).tone)
    }

    #[test]
    fn patch_opts_reads_a_parts_tone_controls() {
        let tone = tone_of(
            "return { model = 0, filter = 1, cutoff = 0.3, resonance = 0.6, amp = 0.5,
               aux = 0.25, degrade = 0.4, low_pass_gate = true, gate_decay = 0.7, gate_color = 0.2 }",
        )
        .unwrap();
        assert_eq!(
            tone,
            ToneSettings {
                filter: Some(FilterType::HighPass),
                cutoff: 0.3,
                resonance: 0.6,
                amp: 0.5,
                aux: 0.25,
                degrade: Fraction::new(0.4),
                low_pass_gate: Some(GateSettings {
                    decay: 0.7,
                    colour: 0.2,
                }),
            }
        );
    }

    #[test]
    fn patch_opts_reads_each_parts_own_tone_from_a_parts_list() {
        let p = instrument(
            1,
            "return { parts = {
               { model = 0, filter = 0, cutoff = 0.2, amp = 0.5 },
               { model = 0, filter = 3, resonance = 0.9, low_pass_gate = true } } }",
        );
        let [a, b] = p.parts.map(|p| p.unwrap().tone);
        assert_eq!(
            (a.filter, a.cutoff, a.amp, a.low_pass_gate),
            (Some(FilterType::LowPass), 0.2, 0.5, None)
        );
        assert_eq!(
            (b.filter, b.cutoff, b.resonance, b.amp),
            (Some(FilterType::Notch), 1.0, 0.9, 1.0)
        );
        assert!(b.low_pass_gate.is_some(), "only the second part is gated");
    }

    #[test]
    fn a_parts_tone_controls_default_to_an_open_ungated_main_output() {
        let tone = tone_of("return { model = 0 }").unwrap();
        assert_eq!(tone, ToneSettings::default());
        assert_eq!(
            (tone.filter, tone.amp, tone.aux, tone.low_pass_gate),
            (None, 1.0, 0.0, None)
        );
        let gate = tone_of("return { low_pass_gate = true }")
            .unwrap()
            .low_pass_gate;
        assert_eq!(
            gate,
            Some(GateSettings {
                decay: 0.5,
                colour: 0.5,
            }),
            "a gate's decay and colour default to the middle"
        );
        let off = tone_of("return { low_pass_gate = false, gate_decay = 0.2 }").unwrap();
        assert_eq!(off.low_pass_gate, None);
    }

    #[test]
    fn a_parts_tone_controls_clamp_to_their_range() {
        let tone = tone_of(
            "return { cutoff = 2, resonance = -1, amp = 30, aux = -0.5,
               low_pass_gate = true, gate_decay = 9, gate_color = -9 }",
        )
        .unwrap();
        assert_eq!(
            (tone.cutoff, tone.resonance, tone.amp, tone.aux),
            (1.0, 0.0, MAX_PART_AMP, 0.0)
        );
        let made_up = tone_of("return { amp = 4.1 }").unwrap();
        assert_eq!(made_up.amp, 4.1, "amp may make a part louder");
        assert_eq!(
            tone.low_pass_gate,
            Some(GateSettings {
                decay: 1.0,
                colour: 0.0,
            })
        );
    }

    #[test]
    fn patch_opts_rejects_an_unknown_filter_type() {
        let err = tone_of("return { filter = 9 }").unwrap_err().to_string();
        assert!(err.contains("unknown synth filter 9"), "{err}");
        let err = tone_of("return { parts = { { model = 0 }, { filter = -1 } } }")
            .unwrap_err()
            .to_string();
        assert!(err.contains("unknown synth filter -1"), "{err}");
    }

    /// The power of `mono` at `hz` (Goertzel), to read one harmonic.
    fn power_at(mono: &[f32], hz: f32) -> f32 {
        let w = std::f32::consts::TAU * hz / SAMPLE_RATE as f32;
        let coeff = 2.0 * w.cos();
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        for &x in mono {
            let s0 = x + coeff * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        (s1 * s1 + s2 * s2 - coeff * s1 * s2) / (mono.len() as f32).powi(2)
    }

    /// A held VA part at 220 Hz with `tone`, played quietly so the mixer's
    /// soft clip stays out of the measurement; its 200 ms after the attack.
    fn render_tone(tone: ToneSettings) -> Vec<f32> {
        render_part(tone, 300)[frames(100)..].to_vec()
    }

    /// A quiet, held VA part at 220 Hz with `tone`.
    fn toned_va(id: u32, tone: ToneSettings) -> Instrument {
        let mut p = va(id, 220.0);
        p.volume = 0.1;
        let part = first(&mut p);
        part.model.timbre = 0.5;
        part.tone = tone;
        p
    }

    /// The first `ms` of a held VA part at 220 Hz with `tone`, played
    /// quietly.
    fn render_part(tone: ToneSettings, ms: usize) -> Vec<f32> {
        let e = fresh();
        e.post(Event::NoteOn(toned_va(1, tone)));
        render_ms(&e, ms)
    }

    /// Power at the 9th harmonic over the fundamental: brightness.
    fn brightness(mono: &[f32]) -> f32 {
        power_at(mono, 9.0 * 220.0) / power_at(mono, 220.0)
    }

    #[test]
    fn a_parts_low_pass_filter_cuts_its_upper_harmonics() {
        let open = brightness(&render_tone(ToneSettings::default()));
        let low = brightness(&render_tone(ToneSettings {
            filter: Some(FilterType::LowPass),
            cutoff: 0.4,
            ..ToneSettings::default()
        }));
        assert!(low < open / 30.0, "filtered {low}, unfiltered {open}");
    }

    /// The cutoff that centres the filter on `hz` (16 Hz at 0, an octave
    /// per tenth).
    fn cutoff_at(hz: f32) -> f32 {
        (hz / 16.0).log2() / 10.0
    }

    #[test]
    fn each_filter_type_shapes_a_parts_spectrum_its_own_way() {
        let tone = |filter, cutoff| {
            render_tone(ToneSettings {
                filter: Some(filter),
                cutoff,
                resonance: 0.5,
                ..ToneSettings::default()
            })
        };
        let open = render_tone(ToneSettings::default());
        let (h1, h5, h9) = (220.0, 5.0 * 220.0, 9.0 * 220.0);
        let ratio = |m: &[f32], a: f32, b: f32| power_at(m, a) / power_at(m, b);

        let high = tone(FilterType::HighPass, cutoff_at(1000.0));
        assert!(
            brightness(&high) > brightness(&open) * 30.0,
            "high-pass keeps the top, drops the fundamental"
        );
        let band = tone(FilterType::BandPass, cutoff_at(h5));
        assert!(
            ratio(&band, h5, h1) > ratio(&open, h5, h1) * 10.0
                && ratio(&band, h5, h9) > ratio(&open, h5, h9) * 10.0,
            "band-pass keeps the harmonic at its cutoff over both sides"
        );
        let notch = tone(FilterType::Notch, cutoff_at(h5));
        assert!(
            ratio(&notch, h5, h1) < ratio(&open, h5, h1) / 10.0
                && ratio(&notch, h5, h9) < ratio(&open, h5, h9) / 10.0,
            "notch drops the harmonic at its cutoff and keeps both sides"
        );
    }

    #[test]
    fn two_parts_each_play_through_their_own_filter_before_they_sum() {
        // A low-passed part and a high-passed one an octave up, as one
        // instrument.
        let low = ToneSettings {
            filter: Some(FilterType::LowPass),
            cutoff: 0.4,
            ..ToneSettings::default()
        };
        let high = ToneSettings {
            filter: Some(FilterType::HighPass),
            cutoff: cutoff_at(3000.0),
            ..ToneSettings::default()
        };
        let both = fresh();
        let mut p = toned_va(1, low);
        p.parts[1] = Some(Part {
            transpose: 12.0,
            tone: high,
            ..p.parts[0].unwrap()
        });
        both.post(Event::NoteOn(p));
        let mono = render_ms(&both, 300);

        // The same two parts as two one-part voices: each filter reached
        // only its own part.
        let apart = fresh();
        apart.post(Event::NoteOn(toned_va(1, low)));
        let mut up = toned_va(2, high);
        first(&mut up).transpose = 12.0;
        apart.post(Event::NoteOn(up));
        let want = render_ms(&apart, 300);
        assert!(
            mono.iter().zip(&want).all(|(a, b)| (a - b).abs() < 1e-6),
            "the two parts sound as two separately filtered voices would"
        );

        // The low part keeps its fundamental and loses its top; the high
        // one, an octave up, the other way round.
        let tail = &mono[frames(100)..];
        let (low_alone, high_alone) = (
            render_tone(low),
            render_ms(
                &*{
                    let e = fresh();
                    let mut up = toned_va(1, high);
                    first(&mut up).transpose = 12.0;
                    e.post(Event::NoteOn(up));
                    e
                },
                300,
            )[frames(100)..]
                .to_vec(),
        );
        assert!(
            power_at(&low_alone, 220.0) > power_at(&high_alone, 440.0) * 10.0,
            "the low-pass part carries the fundamental"
        );
        assert!(
            power_at(&high_alone, 9.0 * 440.0) > power_at(&low_alone, 9.0 * 440.0) * 100.0,
            "the high-pass part carries the top"
        );
        assert!(
            power_at(tail, 220.0) > 0.5 * power_at(&low_alone, 220.0)
                && power_at(tail, 9.0 * 440.0) > 0.5 * power_at(&high_alone, 9.0 * 440.0),
            "the instrument has both"
        );
    }

    /// The send levels of the live voice `id`: reverb, then delay.
    fn send_levels(e: &AudioEngine, id: u32) -> Option<(f32, f32)> {
        let voices = unsafe { &*e.voices.get() };
        voices
            .iter()
            .find(|v| v.active && v.id == id)
            .map(|v| (v.reverb.value, v.delay_send.value))
    }

    /// Posts a song's send command for voice `id`: `control`'s level to
    /// `value`, or with `None` back to the instrument's.
    fn set_send(e: &AudioEngine, id: u32, control: SoundControl, value: Option<f32>) {
        e.post(Event::SetSound { id, control, value });
    }

    /// The RMS level of `x`; `0` when it is empty.
    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|s| s * s).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    /// What the sends add to `wet`'s stereo channel `channel` over `dry`'s:
    /// the return, given the same notes played with and without a send.
    fn returned(wet: &[f32], dry: &[f32], channel: usize) -> Vec<f32> {
        wet.chunks(2)
            .zip(dry.chunks(2))
            .map(|(w, d)| w[channel] - d[channel])
            .collect()
    }

    #[test]
    fn a_parts_amp_level_scales_it() {
        let full = rms(&render_tone(ToneSettings::default()));
        let quarter = rms(&render_tone(ToneSettings {
            amp: 0.25,
            ..ToneSettings::default()
        }));
        assert!(full > 0.01, "sounds: {full}");
        assert!(
            (quarter / full - 0.25).abs() < 0.01,
            "amp 0.25 plays at {} of full",
            quarter / full
        );
    }

    #[test]
    fn a_parts_aux_control_crossfades_from_main_to_aux_output() {
        let aux = |aux| {
            render_tone(ToneSettings {
                aux,
                ..ToneSettings::default()
            })
        };
        let (main, half, variant) = (aux(0.0), aux(0.5), aux(1.0));
        assert_eq!(main, render_tone(ToneSettings::default()), "0 by default");
        let diff = main.iter().zip(&variant).map(|(a, b)| (a - b).abs());
        assert!(
            diff.fold(0.0f32, f32::max) > 0.05,
            "the aux output is another sound"
        );
        // Mid-way is half of each (to within the mixer's soft clip).
        for ((m, h), v) in main.iter().zip(&half).zip(&variant) {
            assert!((h - (m + v) / 2.0).abs() < 1e-3, "{h} vs {m} and {v}");
        }
    }

    /// RMS level of `mono` between `a` and `b` ms.
    fn rms_between(mono: &[f32], a: usize, b: usize) -> f32 {
        rms(&mono[frames(a)..frames(b)])
    }

    fn gate(decay: f32, colour: f32) -> ToneSettings {
        ToneSettings {
            low_pass_gate: Some(GateSettings { decay, colour }),
            ..ToneSettings::default()
        }
    }

    #[test]
    fn without_the_low_pass_gate_a_held_parts_level_comes_from_its_envelope() {
        // The held envelope sustains at full: so does the part.
        let m = render_part(ToneSettings::default(), 1000);
        let (early, late) = (rms_between(&m, 100, 200), rms_between(&m, 900, 1000));
        assert!(
            (late / early - 1.0).abs() < 0.1,
            "level {early} early, {late} late"
        );
    }

    #[test]
    fn the_low_pass_gate_closes_a_parts_level_and_filter_after_each_note_on() {
        let m = render_part(gate(0.5, 0.0), 1000);
        let (early, late) = (rms_between(&m, 5, 50), rms_between(&m, 600, 700));
        assert!(early > 0.01, "sounds at the note-on: {early}");
        assert!(late < early / 10.0, "level {early} early, {late} late");
        let (bright, dull) = (
            brightness(&m[frames(5)..frames(50)]),
            brightness(&m[frames(200)..frames(300)]),
        );
        assert!(
            dull < bright / 10.0,
            "brightness {bright} early, {dull} later"
        );
    }

    #[test]
    fn a_closed_low_pass_gate_renders_no_subnormal_samples() {
        let tone = ToneSettings {
            filter: Some(FilterType::LowPass),
            resonance: 1.0,
            ..gate(0.2, 0.0)
        };
        let m = render_part(tone, 3000);
        assert!(
            m.iter().all(|s| *s == 0.0 || s.is_normal()),
            "a subnormal sample after the gate closed"
        );
    }

    #[test]
    fn a_longer_low_pass_gate_decay_rings_longer() {
        let short = rms_between(&render_part(gate(0.3, 0.0), 500), 300, 400);
        let long = rms_between(&render_part(gate(0.7, 0.0), 500), 300, 400);
        assert!(long > short * 3.0, "decay 0.7 at {long}, 0.3 at {short}");
    }

    #[test]
    fn the_low_pass_gate_colour_lets_more_of_the_top_through() {
        let dark = render_part(gate(0.5, 0.0), 400);
        let light = render_part(gate(0.5, 1.0), 400);
        let tail = |m: &[f32]| brightness(&m[frames(200)..frames(300)]);
        assert!(
            tail(&light) > tail(&dark) * 10.0,
            "colour 1 {}, colour 0 {}",
            tail(&light),
            tail(&dark)
        );
    }

    #[test]
    fn resonance_rings_a_parts_filter_at_its_cutoff() {
        let h5 = 5.0 * 220.0;
        let at = |resonance| {
            let m = render_tone(ToneSettings {
                filter: Some(FilterType::LowPass),
                cutoff: cutoff_at(h5),
                resonance,
                ..ToneSettings::default()
            });
            power_at(&m, h5) / power_at(&m, 220.0)
        };
        assert!(at(1.0) > at(0.0) * 100.0, "{} vs {}", at(1.0), at(0.0));
    }

    /// The note-on a `synth.sfx` table (Lua source) resolves to, on the
    /// sfx bus with voice id `id`.
    fn instrument(id: u32, src: &str) -> Instrument {
        let lua = mlua::Lua::new();
        let tbl: mlua::Table = lua.load(src).eval().unwrap();
        InstrumentOpts::from_lua_table(&tbl)
            .unwrap()
            .resolve(id, Bus::Sfx)
    }

    /// Held sines (ADSR, sustain 1) at quiet volume, so the soft clip
    /// stays near-linear and parts sum as separate voices would.
    const HELD: &str = "shape = 1, attack = 1, decay = 1, sustain = 1, release = 5";

    #[test]
    fn an_instrument_plays_both_parts_from_one_note_on_under_one_voice_id() {
        let both = fresh();
        both.post(Event::NoteOn(instrument(
            1,
            &format!(
                "return {{ freq = 220, volume = 0.2, parts = {{
                    {{ model = 2, timbre = 0, {HELD} }},
                    {{ model = 0, {HELD} }} }} }}"
            ),
        )));
        let mono = render_ms(&both, 100);

        // The same two sounds as two separate one-part voices.
        let apart = fresh();
        apart.post(Event::NoteOn(instrument(
            1,
            &format!("return {{ freq = 220, volume = 0.2, model = 2, timbre = 0, {HELD} }}"),
        )));
        apart.post(Event::NoteOn(instrument(
            2,
            &format!("return {{ freq = 220, volume = 0.2, model = 0, {HELD} }}"),
        )));
        let want = render_ms(&apart, 100);
        assert!(
            mono.iter().zip(&want).all(|(a, b)| (a - b).abs() < 1e-6),
            "the two parts sound as two voices would"
        );
        assert_eq!(both.active_owners().len(), 1, "one voice");

        both.post(Event::NoteOff { id: 1 });
        render_ms(&both, 50);
        assert!(
            both.active_owners().is_empty(),
            "the one id stops both parts"
        );
    }

    /// The pitch a one-part instrument plays at, from its Lua part keys.
    fn part_pitch(freq: f32, keys: &str) -> f32 {
        let e = fresh();
        e.post(Event::NoteOn(instrument(
            1,
            &format!("return {{ freq = {freq}, model = 2, timbre = 0, {HELD}, {keys} }}"),
        )));
        pitch_hz(&render_ms(&e, 200)[frames(20)..])
    }

    #[test]
    fn transpose_and_detune_offset_a_part_from_the_note() {
        assert_near(part_pitch(220.0, "transpose = 12"), 440.0, "an octave up");
        assert_near(part_pitch(440.0, "transpose = -7"), 293.66, "a fifth down");
        // +1200 cents is an octave, too.
        assert_near(part_pitch(220.0, "detune = 1200"), 440.0, "detuned");
        assert_near(
            part_pitch(220.0, "transpose = 7, detune = 500"),
            440.0,
            "the two add",
        );
    }

    #[test]
    fn a_pinned_part_plays_its_own_pitch_on_every_note() {
        for note in [110.0, 220.0, 880.0] {
            assert_near(
                part_pitch(note, "pin = 600, transpose = 12"),
                600.0,
                &format!("pinned, note {note}"),
            );
        }
    }

    #[test]
    fn a_part_with_a_start_delay_starts_that_many_ms_after_the_note_on() {
        let e = fresh();
        e.post(Event::NoteOn(instrument(
            1,
            &format!(
                "return {{ freq = 440, volume = 0.5, model = 2, timbre = 0, {HELD}, delay = 50 }}"
            ),
        )));
        let mono = render_ms(&e, 100);
        assert!(
            mono[..frames(50)].iter().all(|s| *s == 0.0),
            "silent through the delay"
        );
        assert!(
            mono[frames(50)..frames(51)].iter().any(|s| *s != 0.0),
            "sounds as soon as it ends"
        );
        assert_near(pitch_hz(&mono[frames(55)..]), 440.0, "then plays");
    }

    /// A held sine, and a one-shot blip (which would play out whatever
    /// the gate) that waits 100 ms.
    fn with_late_part(id: u32) -> Instrument {
        instrument(
            id,
            &format!(
                "return {{ freq = 440, volume = 0.5, parts = {{
                    {{ model = 2, timbre = 0, {HELD} }},
                    {{ model = 2, timbre = 0, shape = 0, decay = 200, transpose = 12, delay = 100 }} }} }}"
            ),
        )
    }

    #[test]
    fn stopping_an_instrument_cancels_a_part_whose_delay_has_not_run_out() {
        let e = fresh();
        e.post(Event::NoteOn(with_late_part(1)));
        render_ms(&e, 20);
        e.post(Event::Stop { id: 1 });
        // The held part's 5 ms release ends long before the late part's
        // delay would: nothing is left waiting.
        render_ms(&e, 20);
        assert!(e.active_owners().is_empty(), "the voice is free again");
        assert!(
            render_ms(&e, 200).iter().all(|s| *s == 0.0),
            "the late part never starts"
        );
    }

    #[test]
    fn a_note_off_lets_a_delayed_part_play_the_note_as_long_as_it_was_held() {
        let e = fresh();
        e.post(Event::NoteOn(with_late_part(1)));
        render_ms(&e, 20);
        // A pattern step ends: the note was held 20 ms.
        e.post(Event::NoteOff { id: 1 });
        render_ms(&e, 80);
        let late = peak(&render_ms(&e, 20));
        assert!(late > 0.05, "the late part starts on time: peak {late}");
        render_ms(&e, 100);
        assert!(
            e.active_owners().is_empty(),
            "then releases after its 20 ms and ends"
        );
    }

    #[test]
    fn stopping_every_voice_or_a_pattern_cancels_delayed_parts_too() {
        for stop in [Event::StopAll, Event::StopOwner { owner: 7 }] {
            let e = fresh();
            let mut p = with_late_part(1);
            p.owner = 7;
            e.post(Event::NoteOn(p));
            render_ms(&e, 20);
            e.post(stop);
            render_ms(&e, 20);
            assert!(e.active_owners().is_empty(), "{stop:?}: the voice is free");
        }
    }

    /// The pitch of a one-part instrument from its Lua part keys, after
    /// `ev` (aimed at voice 1) 20 ms into the note.
    fn part_pitch_after(freq: f32, keys: &str, ev: Event) -> f32 {
        let e = fresh();
        e.post(Event::NoteOn(instrument(
            1,
            &format!("return {{ freq = {freq}, model = 2, timbre = 0, {HELD}, {keys} }}"),
        )));
        render_ms(&e, 20);
        e.post(ev);
        pitch_hz(&render_ms(&e, 300)[frames(150)..])
    }

    #[test]
    fn set_freq_moves_every_unpinned_part_and_keeps_its_offset() {
        let retune = || Event::SetParam {
            id: 1,
            freq_hz: Some(330.0),
            volume: None,
        };
        assert_near(
            part_pitch_after(220.0, "transpose = 12", retune()),
            660.0,
            "transposed",
        );
        assert_near(
            part_pitch_after(220.0, "pin = 600", retune()),
            600.0,
            "pinned",
        );
    }

    #[test]
    fn a_glide_moves_every_unpinned_part_and_keeps_its_offset() {
        let glide = || Event::Glide {
            id: 1,
            freq_hz: 330.0,
            glide_ms: 50.0,
        };
        assert_near(
            part_pitch_after(220.0, "transpose = 12", glide()),
            660.0,
            "transposed",
        );
        assert_near(
            part_pitch_after(220.0, "pin = 600", glide()),
            600.0,
            "pinned",
        );

        // A `PSL` glide into a note leaves a pinned part where it is.
        let e = fresh();
        let mut p = instrument(
            1,
            &format!("return {{ freq = 440, model = 2, timbre = 0, {HELD}, pin = 600 }}"),
        );
        p.glide_from_semitones = -12.0;
        p.glide_ms = 100.0;
        e.post(Event::NoteOn(p));
        assert_near(
            pitch_hz(&render_ms(&e, 50)),
            600.0,
            "pinned through the glide",
        );
    }

    #[test]
    fn set_volume_scales_both_parts() {
        let two_parts = || {
            instrument(
                1,
                &format!(
                    "return {{ freq = 220, volume = 0.4, parts = {{
                        {{ model = 2, timbre = 0, {HELD} }},
                        {{ model = 0, {HELD}, transpose = 7 }} }} }}"
                ),
            )
        };
        let loud = fresh();
        loud.post(Event::NoteOn(two_parts()));
        let quiet = fresh();
        quiet.post(Event::NoteOn(two_parts()));
        quiet.post(Event::SetParam {
            id: 1,
            freq_hz: None,
            volume: Some(0.2),
        });
        let (loud, quiet) = (render_ms(&loud, 100), render_ms(&quiet, 100));
        // Past the 5 ms ramp every sample is half as loud, before the
        // mixer's soft clip (tanh) bends it.
        for (l, q) in loud.iter().zip(&quiet).skip(frames(10)) {
            assert!((l.atanh() * 0.5 - q.atanh()).abs() < 1e-4, "{l} -> {q}");
        }
    }

    #[test]
    fn stealing_takes_a_whole_instrument_scored_by_its_loudest_part() {
        let e = fresh();
        // Voice 1: a blip that has ended, and a part held at full level.
        e.post(Event::NoteOn(instrument(
            1,
            "return { freq = 220, volume = 0.05, parts = {
                { model = 2, timbre = 0, decay = 1 },
                { model = 2, timbre = 0, shape = 1, attack = 1, decay = 1, sustain = 1 } } }",
        )));
        // The rest: two parts each, held a little lower.
        for id in 2..=MAX_VOICES as u32 {
            e.post(Event::NoteOn(instrument(
                id,
                "return { freq = 220, volume = 0.05, parts = {
                    { model = 2, timbre = 0, shape = 1, attack = 1, decay = 1, sustain = 0.8 },
                    { model = 0, shape = 1, attack = 1, decay = 1, sustain = 0.8 } } }",
            )));
        }
        render_ms(&e, 20);
        e.post(Event::NoteOn(instrument(
            99,
            &format!("return {{ freq = 220, volume = 0.05, model = 2, timbre = 0, {HELD} }}"),
        )));
        render_ms(&e, 1);

        let voices = unsafe { &*e.voices.get() };
        let ids: Vec<u32> = voices.iter().filter(|v| v.active).map(|v| v.id).collect();
        assert!(ids.contains(&99), "the new instrument plays: {ids:?}");
        assert!(ids.contains(&1), "its loudest part kept voice 1: {ids:?}");
        assert_eq!(ids.len(), MAX_VOICES, "one instrument made way");
        for v in voices
            .iter()
            .filter(|v| v.active && v.id != 1 && v.id != 99)
        {
            assert!(
                v.parts.iter().all(|p| p.active),
                "voice {} kept both parts",
                v.id
            );
        }
    }

    #[test]
    fn a_model_voice_decaying_to_silence_renders_no_subnormal_samples() {
        let e = fresh();
        let mut p = va(1, 220.0);
        first(&mut p).mods = level(
            ModShape::Ahd,
            EnvSpec {
                decay_ms: 2000.0,
                ..held(0.0)
            },
        );
        e.post(Event::NoteOn(p));
        let mono = render_ms(&e, 2500);
        assert!(peak(&mono) > 0.3);
        assert!(
            mono.iter().all(|s| *s == 0.0 || s.is_normal()),
            "a subnormal sample in the decay"
        );
        assert!(e.active_owners().is_empty(), "the decay ended the voice");
    }

    #[test]
    fn self_decaying_models_strike_on_every_note_on_and_ring_out_and_end_under_a_held_amp() {
        let percussive = [
            Model::String,
            Model::Modal,
            Model::BassDrum,
            Model::Snare,
            Model::HiHat,
            Model::Ride,
        ];
        for model in percussive {
            let e = fresh();
            // A plain amp: full level for as long as the note is held.
            let struck = |id| {
                let mut p = sine(id, 110.0, 0.0);
                first(&mut p).model = ModelSettings {
                    model,
                    harmonics: 0.5,
                    timbre: 0.5,
                    morph: 0.3,
                    dx7: Default::default(),
                    words: None,
                };
                p
            };
            for id in 1..=2 {
                e.post(Event::NoteOn(struck(id)));
                let hit = peak(&render_ms(&e, 100));
                assert!(hit > 0.05, "{model:?} note {id} strikes: peak {hit}");
                render_ms(&e, 2900);
                let tail = peak(&render_ms(&e, 100));
                assert!(
                    tail < hit * 0.01,
                    "{model:?} note {id} rings out while held: {tail} after {hit}"
                );
                // Rung out, the voice ends though the note is still held.
                assert!(e.active_owners().is_empty(), "{model:?} ends once silent");
            }
        }
    }

    /// A patch read from a Lua options table's `fields`, as `synth.sfx`
    /// reads one.
    fn lua_patch(id: u32, fields: &str) -> Instrument {
        let lua = mlua::Lua::new();
        let tbl: mlua::Table = lua.load(format!("return {{ {fields} }}")).eval().unwrap();
        InstrumentOpts::from_lua_table(&tbl)
            .unwrap()
            .resolve(id, Bus::Sfx)
    }

    /// The models that shape their own decay, each as an options table
    /// that gives it no envelope.
    fn self_enveloping_patches() -> [(Model, String); 7] {
        let m = |model: Model| model as i32;
        [
            (
                Model::String,
                format!("model = {}, freq = 110, morph = 0.4", m(Model::String)),
            ),
            (
                Model::Modal,
                format!("model = {}, freq = 220, morph = 0.4", m(Model::Modal)),
            ),
            (
                Model::BassDrum,
                format!("model = {}, freq = 55, morph = 0.7", m(Model::BassDrum)),
            ),
            (
                Model::Snare,
                format!("model = {}, freq = 180, morph = 0.7", m(Model::Snare)),
            ),
            (
                Model::HiHat,
                format!("model = {}, freq = 440, morph = 0.8", m(Model::HiHat)),
            ),
            (
                Model::Ride,
                format!("model = {}, freq = 260, morph = 0.6", m(Model::Ride)),
            ),
            (
                Model::SixOp,
                format!("model = {}, freq = 220, dx7 = 'bell'", m(Model::SixOp)),
            ),
        ]
    }

    #[test]
    fn a_self_enveloping_model_without_an_envelope_rings_out_its_own_decay_and_ends() {
        for (model, fields) in self_enveloping_patches() {
            let e = fresh();
            // A fire-and-forget sfx: nobody stops it.
            e.post(Event::NoteOn(lua_patch(1, &fields)));
            let hit = peak(&render_ms(&e, 100));
            assert!(hit > 0.05, "{model:?} strikes: peak {hit}");
            // The default AHD would have ended the voice by 160 ms.
            render_ms(&e, 100);
            let ring = peak(&render_ms(&e, 100));
            assert!(
                ring > hit * 0.01,
                "{model:?} still rings at 200 ms: {ring} after {hit}"
            );
            render_ms(&e, 7700);
            assert!(
                e.active_owners().is_empty(),
                "{model:?} ends once its own decay is over"
            );
        }
    }

    #[test]
    fn a_low_pass_gate_leaves_a_self_enveloping_model_alone() {
        for (model, fields) in self_enveloping_patches() {
            let play = |fields: &str| {
                let e = fresh();
                e.post(Event::NoteOn(lua_patch(1, fields)));
                render_ms(&e, 300)
            };
            let plain = play(&fields);
            let gated = play(&format!("{fields}, low_pass_gate = true, gate_decay = 0"));
            assert_eq!(gated, plain, "{model:?} skips the gate");
        }
    }

    #[test]
    fn a_gated_part_without_a_level_envelope_plays_the_whole_pluck_and_ends() {
        let fields = format!(
            "model = {}, freq = 220, low_pass_gate = true, gate_decay = 0.7",
            Model::Va as i32
        );
        let e = fresh();
        e.post(Event::NoteOn(lua_patch(1, &fields)));
        let hit = peak(&render_ms(&e, 100));
        assert!(hit > 0.05, "plucks: peak {hit}");
        // The default AHD would have ended the voice by 160 ms.
        render_ms(&e, 100);
        let ring = peak(&render_ms(&e, 100));
        assert!(
            ring > hit * 0.01,
            "still rings at 200 ms: {ring} after {hit}"
        );
        render_ms(&e, 7700);
        assert!(
            e.active_owners().is_empty(),
            "ends once the gate has closed"
        );
    }

    #[test]
    fn note_off_releases_a_self_enveloping_model_that_would_ring_on() {
        let fields = format!("model = {}, freq = 110, morph = 1", Model::String as i32);
        let e = fresh();
        e.post(Event::NoteOn(lua_patch(1, &fields)));
        render_ms(&e, 100);
        e.post(Event::NoteOff { id: 1 });
        render_ms(&e, 1100);
        assert!(e.active_owners().is_empty(), "released by note-off");
    }

    #[test]
    fn a_sustaining_six_op_voice_without_an_envelope_releases_after_a_second_and_ends() {
        let fields = format!("model = {}, freq = 220, dx7 = 'brass'", Model::SixOp as i32);
        let e = fresh();
        // A fire-and-forget sfx: nobody stops it.
        e.post(Event::NoteOn(lua_patch(1, &fields)));
        render_ms(&e, 800);
        let held = peak(&render_ms(&e, 100));
        assert!(held > 0.05, "sustains through the default hold: {held}");
        render_ms(&e, 6000);
        assert!(
            e.active_owners().is_empty(),
            "released after the default hold, then ended once silent"
        );
    }

    /// A level envelope open from the note's start, with `more` keys, and
    /// an LFO beside it, as a `mods` list.
    fn open_envelope_and_vibrato(more: &str) -> String {
        format!(
            "mods = {{ {{ shape = 1, dest = 0, amount = 1, attack = 0, decay = 0, \
             sustain = 1, release = 1000{more} }}, \
             {{ lfo = 1, rate = 5, dest = 1, amount = 0.3 }} }}"
        )
    }

    /// Parts whose level something other than an envelope shapes, each
    /// with a sound a held gate keeps going.
    fn sustaining_self_shaped_parts() -> [String; 2] {
        [
            format!("model = {}, freq = 220, dx7 = 'brass'", Model::SixOp as i32),
            format!(
                "model = {}, freq = 220, low_pass_gate = true, gate_decay = 1",
                Model::Va as i32
            ),
        ]
    }

    #[test]
    fn a_mods_list_holds_the_model_s_gate_for_the_whole_note() {
        for source in sustaining_self_shaped_parts() {
            let e = fresh();
            let mods = open_envelope_and_vibrato("");
            e.post(Event::NoteOn(lua_patch(1, &format!("{source}, {mods}"))));
            render_ms(&e, 1500);
            let held = peak(&render_ms(&e, 100));
            assert!(held > 0.02, "{source}: {held} after 1.5 s");
        }
    }

    /// Instrument files list every part's modulators (ADR 0048), so the
    /// default envelope must be one they can write.
    #[test]
    fn a_level_envelope_with_a_model_gate_closes_it_then_whatever_the_note_s_length() {
        let render = |fields: &str| {
            let e = fresh();
            e.post(Event::NoteOn(lua_patch(1, fields)));
            render_ms(&e, 2500)
        };
        for source in sustaining_self_shaped_parts() {
            let written = format!(
                "{source}, mods = {{ {{ shape = 1, attack = 0, decay = 0, release = 1000, \
                 model_gate = 1000 }} }}"
            );
            assert!(
                render(&written) == render(&source),
                "{source}: as its default"
            );
        }
        let brass = &sustaining_self_shaped_parts()[0];
        let gated = |ms: u32| {
            let mods = open_envelope_and_vibrato(&format!(", model_gate = {ms}"));
            peak(&render(&format!("{brass}, {mods}"))[frames(2000)..])
        };
        let (short, long) = (gated(300), gated(2400));
        assert!(short < 0.01, "released after 300 ms: {short}");
        assert!(long > 0.05, "held until 2400 ms: {long}");
    }

    #[test]
    fn a_self_shaped_part_that_never_sounds_still_ends() {
        let m = |model: Model| model as i32;
        for fields in [
            format!("model = {}, freq = 55, amp = 0", m(Model::BassDrum)),
            format!(
                "model = {}, freq = 220, dx7 = 'brass', amp = 0",
                m(Model::SixOp)
            ),
            format!(
                "model = {}, freq = 220, low_pass_gate = true, amp = 0.00001",
                m(Model::Va)
            ),
        ] {
            let e = fresh();
            e.post(Event::NoteOn(lua_patch(1, &fields)));
            render_ms(&e, 3000);
            assert!(e.active_owners().is_empty(), "{fields}: ends though silent");
        }
    }

    #[test]
    fn a_part_whose_level_never_runs_out_holds_until_note_off_then_fades_in_5_ms() {
        let m = Model::Va as i32;
        for fields in [
            // A level envelope at less than full amount.
            format!("model = {m}, freq = 220, mods = {{ {{ dest = 0, amount = 0.5 }} }}"),
            // A level LFO and no envelope.
            format!("model = {m}, freq = 220, mods = {{ {{ lfo = 1, dest = 0, amount = 0.5 }} }}"),
            // Only a pitch modulator.
            format!("model = {m}, freq = 220, mods = {{ {{ lfo = 1, dest = 1, amount = 2 }} }}"),
        ] {
            let e = fresh();
            e.post(Event::NoteOn(lua_patch(1, &fields)));
            render_ms(&e, 3000);
            assert!(peak(&render_ms(&e, 100)) > 0.05, "{fields}: held");
            assert_eq!(e.active_owners().len(), 1, "{fields}: still held");
            e.post(Event::NoteOff { id: 1 });
            render_ms(&e, 10);
            assert!(e.active_owners().is_empty(), "{fields}: note-off frees it");
        }
    }

    #[test]
    fn an_explicit_envelope_still_shapes_a_self_enveloping_model() {
        let fields = format!(
            "model = {}, freq = 55, morph = 0.9, decay = 40",
            Model::BassDrum as i32
        );
        let e = fresh();
        e.post(Event::NoteOn(lua_patch(1, &fields)));
        assert!(peak(&render_ms(&e, 40)) > 0.05, "strikes");
        render_ms(&e, 60);
        assert_eq!(peak(&render_ms(&e, 100)), 0.0, "cut short by its decay");
        assert!(e.active_owners().is_empty(), "ended with its envelope");
    }

    /// The hex digits of a word `nekomata word` would encode from `ms` of a
    /// sawtooth buzz at `hz`, or of noise when `hz` is 0.
    fn word_hex(hz: f32, ms: u32) -> String {
        let rate = 16_000;
        let mut seed = 7u32;
        let samples: Vec<f32> = (0..rate * ms / 1000)
            .map(|i| {
                if hz > 0.0 {
                    (i as f32 * hz / rate as f32).fract() - 0.5
                } else {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    (seed >> 8) as f32 / (1 << 24) as f32 - 0.5
                }
            })
            .collect();
        crate::plaits::lpc_encoder::encode_word(&samples, rate)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// A speech patch read from Lua `fields`, at 110 Hz with no envelope
    /// of its own.
    fn speech(id: u32, fields: &str) -> mlua::Result<Instrument> {
        let lua = mlua::Lua::new();
        let src = format!(
            "return {{ model = {}, freq = 110, {fields} }}",
            Model::Speech as i32
        );
        let tbl: mlua::Table = lua.load(src).eval().unwrap();
        Ok(InstrumentOpts::from_lua_table(&tbl)?.resolve(id, Bus::Sfx))
    }

    #[test]
    fn a_speech_part_speaks_the_word_its_harmonics_pick() {
        // A long word, then a short one.
        let words = format!(
            "words = {{ '{}', '{}' }}",
            word_hex(120.0, 500),
            word_hex(120.0, 100)
        );
        let e = fresh();
        let speak = |id, harmonics| {
            e.post(Event::NoteOn(
                speech(id, &format!("{words}, harmonics = {harmonics}")).unwrap(),
            ));
            let start = peak(&render_ms(&e, 80));
            let later = peak(&render_ms(&e, 300)[SAMPLE_RATE as usize / 5..]);
            e.post(Event::StopAll);
            render_ms(&e, 200);
            (start, later)
        };
        let (start, later) = speak(1, 0.2);
        assert!(start > 0.05, "the long word sounds: {start}");
        assert!(later > 0.05, "and goes on past 300 ms: {later}");
        let (start, later) = speak(2, 0.8);
        assert!(start > 0.05, "the short word sounds: {start}");
        assert!(later < start * 0.01, "and is over by 300 ms: {later}");
    }

    #[test]
    fn har_picks_the_word_on_the_speech_model() {
        // A long word, then a short one; the patch picks the long one.
        let words = format!(
            "words = {{ '{}', '{}' }}, harmonics = 0.2",
            word_hex(120.0, 500),
            word_hex(120.0, 100)
        );
        let e = fresh();
        e.post(Event::NoteOn(speech(1, &words).unwrap()));
        e.post(Event::SetSound {
            id: 1,
            control: SoundControl::Harmonics,
            value: Some(0.8),
        });
        let start = peak(&render_ms(&e, 80));
        let later = peak(&render_ms(&e, 300)[SAMPLE_RATE as usize / 5..]);
        assert!(start > 0.05, "the short word sounds: {start}");
        assert!(later < start * 0.01, "and is over by 300 ms: {later}");
    }

    #[test]
    fn a_spoken_word_plays_out_its_own_length_and_ends() {
        let e = fresh();
        // A fire-and-forget sfx: nobody stops it.
        let words = format!("words = {{ '{}' }}", word_hex(120.0, 600));
        e.post(Event::NoteOn(speech(1, &words).unwrap()));
        render_ms(&e, 100);
        // The default AHD would have ended the voice by 130 ms.
        let late = peak(&render_ms(&e, 400));
        assert!(late > 0.05, "still speaking at 500 ms: {late}");
        render_ms(&e, 2000);
        assert!(e.active_owners().is_empty(), "ends once the word is over");
    }

    #[test]
    fn mixing_every_model_neither_allocates_nor_frees() {
        let e = fresh();
        // Built before counting: reading words or a DX7 voice registers it,
        // on the game thread, as `synth.sfx` does.
        let spoken = speech(1, &format!("words = {{ '{}' }}", word_hex(120.0, 300))).unwrap();
        // Every shipped DX7 voice, then an imported one (a shipped voice
        // renamed, so it isn't shipped), each as two parts.
        let mut imported = dx7::SHIPPED[0].1.hex();
        imported.replace_range(imported.len() - 2.., "41");
        let dx7_voices: Vec<Instrument> = dx7::SHIPPED
            .iter()
            .map(|(name, _)| format!("dx7 = '{name}'"))
            .chain([format!("dx7 = '{imported}'")])
            .enumerate()
            .map(|(i, voice)| {
                let mut p = six_op(100 + i as u32, &voice);
                p.parts[1] = Some(Part {
                    transpose: 12.0,
                    ..p.parts[0].unwrap()
                });
                p
            })
            .collect();
        assert!(
            dx7::shipped_id("e_piano")
                != Some(dx7_voices.last().unwrap().parts[0].unwrap().model.dx7),
            "the imported voice is registered apart from the shipped ones"
        );
        let shapes: Vec<LfoShape> = LfoShape::LUA_CONSTS.iter().map(|c| c.2).collect();
        // Each model as two parts, the second a fifth up, 5 ms late and
        // through a gated low-pass, so the whole part chain runs. Each part
        // also runs an LFO: the first in Hz on the timbre, the second synced
        // to the beat on the cutoff, cycling through every LFO shape.
        let two_parts = |id: u32, model: Model| {
            let mut p = va(id, 110.0);
            first(&mut p).model = ModelSettings {
                model,
                harmonics: 0.5,
                timbre: 0.5,
                morph: 0.5,
                ..first(&mut p).model
            };
            p.parts[1] = Some(Part {
                transpose: 7.0,
                delay_ms: 5.0,
                tone: ToneSettings {
                    filter: Some(FilterType::LowPass),
                    resonance: 0.5,
                    ..gate(0.5, 0.5)
                },
                ..p.parts[0].unwrap()
            });
            let shape = |n: u32| shapes[n as usize % shapes.len()];
            let hz = ModSpec::lfo(shape(id), LfoRate::Hz(7.0), ModDest::Timbre, 0.3);
            let synced = ModSpec::lfo(shape(id + 1), LfoRate::Beats(0.25), ModDest::Cutoff, 0.5);
            assert!(first(&mut p).mods.push(hz), "a free slot");
            assert!(
                p.parts[1].as_mut().unwrap().mods.push(synced),
                "a free slot"
            );
            p
        };
        let mut buf = vec![0.0f32; 2048 * 2];
        let mut silent = Vec::new();

        let before = alloc_counter::heap_calls();
        for (i, &model) in Model::ALL.iter().enumerate() {
            // More models than voice slots: the later ones steal.
            e.post(Event::NoteOn(two_parts(i as u32 + 2, model)));
            unsafe { e.render(&mut buf, 2048) };
            if buf.iter().all(|s| *s == 0.0) {
                silent.push(model);
            }
        }
        e.post(Event::NoteOn(spoken));
        unsafe { e.render(&mut buf, 2048) };
        let words_sounded = buf.iter().any(|s| *s != 0.0);
        let mut silent_voices = Vec::new();
        for (i, &voice) in dx7_voices.iter().enumerate() {
            e.post(Event::NoteOn(voice));
            unsafe { e.render(&mut buf, 2048) };
            if buf.iter().all(|s| *s == 0.0) {
                silent_voices.push(i);
            }
        }
        e.post(Event::StopAll);
        for _ in 0..8 {
            unsafe { e.render(&mut buf, 2048) };
        }
        let calls = alloc_counter::heap_calls() - before;

        assert_eq!(calls, 0, "the mixer touched the heap");
        assert!(silent.is_empty(), "these models made no sound: {silent:?}");
        assert!(words_sounded, "the spoken word made no sound");
        assert!(
            silent_voices.is_empty(),
            "these DX7 voices made no sound: {silent_voices:?} (the last is the imported one)"
        );
    }

    #[test]
    fn words_that_are_not_lpc_words_are_an_error() {
        let truncated = word_hex(120.0, 100);
        let truncated = &truncated[..truncated.len() - 2];
        for (words, reason) in [
            ("'x'".to_string(), "must be a list"),
            ("{}".into(), "lists no words"),
            ("{ 'xyz' }".into(), "hex digits"),
            (format!("{{ '{truncated}' }}"), "before its stop code"),
        ] {
            let err = speech(1, &format!("words = {words}")).unwrap_err();
            assert!(err.to_string().contains(reason), "{words}: {err}");
        }
    }

    /// A 6-op FM patch read from Lua `fields`, on top of a sustained note
    /// at 220 Hz.
    fn six_op(id: u32, fields: &str) -> Instrument {
        let lua = mlua::Lua::new();
        let src = format!(
            "return {{ model = {}, freq = 220, shape = 1, {fields} }}",
            Model::SixOp as i32
        );
        let tbl: mlua::Table = lua.load(src).eval().unwrap();
        InstrumentOpts::from_lua_table(&tbl)
            .unwrap()
            .resolve(id, Bus::Sfx)
    }

    #[test]
    fn a_six_op_patch_plays_the_dx7_voice_it_names() {
        let e = fresh();
        e.post(Event::NoteOn(six_op(1, "dx7 = 'bell'")));
        let bell = render_ms(&e, 150);
        e.post(Event::StopAll);
        render_ms(&e, 100);
        e.post(Event::NoteOn(six_op(2, "dx7 = 'brass'")));
        let brass = render_ms(&e, 150);
        assert!(peak(&bell) > 0.05, "bell sounds: {}", peak(&bell));
        assert!(peak(&brass) > 0.05, "brass sounds: {}", peak(&brass));
        assert_ne!(bell, brass);
    }

    /// The DX7 voice part `i` of a patch carries.
    fn dx7_of(p: &Instrument, i: usize) -> dx7::Dx7VoiceId {
        p.parts[i].unwrap().model.dx7
    }

    #[test]
    fn a_dx7_voice_reads_from_its_hex_digits_as_from_its_name() {
        let hex = dx7::SHIPPED[1].1.hex();
        let by_name = dx7_of(&six_op(1, "dx7 = 'bell'"), 0);
        let by_hex = dx7_of(&six_op(1, &format!("dx7 = '{hex}'")), 0);
        assert_eq!(dx7::voice(by_hex), dx7::voice(by_name));
        // Without one, the model plays the first shipped voice.
        let default = dx7_of(&six_op(1, ""), 0);
        assert_eq!(*dx7::voice(default), dx7::SHIPPED[0].1);
    }

    #[test]
    fn each_part_carries_its_own_dx7_voice() {
        let lua = mlua::Lua::new();
        let src = format!(
            "return {{ freq = 220, parts = {{ \
             {{ model = {m}, shape = 1, dx7 = 'bell' }}, \
             {{ model = {m}, shape = 1, dx7 = 'bass' }} }} }}",
            m = Model::SixOp as i32
        );
        let tbl: mlua::Table = lua.load(src).eval().unwrap();
        let p = InstrumentOpts::from_lua_table(&tbl)
            .unwrap()
            .resolve(1, Bus::Sfx);
        assert_eq!(*dx7::voice(dx7_of(&p, 0)), dx7::SHIPPED[1].1);
        assert_eq!(*dx7::voice(dx7_of(&p, 1)), dx7::SHIPPED[2].1);
        // Each part's renderer starts its note with its own voice: the pair
        // sounds unlike either part's voice doubled.
        let e = fresh();
        e.post(Event::NoteOn(p));
        let both = render_ms(&e, 150);
        e.post(Event::StopAll);
        render_ms(&e, 100);
        e.post(Event::NoteOn(six_op(2, "dx7 = 'bell'")));
        let bell = render_ms(&e, 150);
        assert!(peak(&both) > 0.05, "the pair sounds: {}", peak(&both));
        assert_ne!(both, bell);
    }

    #[test]
    fn patch_opts_rejects_a_dx7_voice_it_cannot_read() {
        let lua = mlua::Lua::new();
        let tbl: mlua::Table = lua.load("return { dx7 = 'harpsichord' }").eval().unwrap();
        let err = InstrumentOpts::from_lua_table(&tbl)
            .unwrap_err()
            .to_string();
        assert!(err.contains("e_piano, bell, bass, brass"), "{err}");
        assert!(err.contains("nekomata dx7"), "{err}");
    }

    /// How a short form instrument sounded before modulator slots: one amplitude
    /// envelope, ticked with the gate, and a pitch slide that ramps over
    /// `slide_ms` and then holds, note-off or not. Renders `n` samples
    /// through the soft-clip, dropping the gate at sample `off`.
    fn flat_patch_reference(opts: InstrumentOpts, n: usize, off: usize) -> Vec<f32> {
        let part = opts.parts[0].unwrap_or_default();
        let env = EnvSpec::default_ahd();
        let attack = part.attack_ms.unwrap_or(env.attack_ms);
        let hold = part.hold_ms.unwrap_or(env.hold_ms);
        let decay = part.decay_ms.unwrap_or(env.decay_ms);
        let sustain = part.sustain.unwrap_or(env.sustain);
        let release = part.release_ms.unwrap_or(env.release_ms);
        let shape = ModShape::from_i32(part.shape.unwrap_or(0));
        let freq = opts.freq_hz.unwrap_or(440.0);
        let volume = opts.volume.unwrap_or(1.0).clamp(0.0, 1.0);
        let slide_ms = part.slide_ms.unwrap_or(decay);
        let slide = part.slide_semitones.unwrap_or(0.0);
        let slide = if slide_ms > 0.0 { slide } else { 0.0 };
        let mut amp = Envelope::new(shape, attack, hold, decay, sustain, release);
        let mut pitch = Envelope::ramp_hold(slide_ms);
        let mut renderer = PartRenderer::new();
        renderer.start(Model::from_i32(part.model.unwrap_or(0)).unwrap());
        let mut out = Vec::with_capacity(n);
        let mut done = false;
        // The model's offset, as a 5 Hz low-pass follows it.
        let follow = 1.0 - (-std::f32::consts::TAU * 5.0 / SAMPLE_RATE as f32).exp();
        let mut offset = 0.0;
        for i in 0..n {
            if done {
                out.push(0.0);
                continue;
            }
            let gate = i < off;
            let g = amp.tick(gate);
            let mut semis = 0.0;
            if slide != 0.0 {
                semis += slide * pitch.tick(true);
            }
            let raw = renderer
                .next_sample(gate, || Controls {
                    note: hz_to_note(freq) + semis,
                    harmonics: control(part.harmonics),
                    timbre: control(part.timbre),
                    morph: control(part.morph),
                    accent: DEFAULT_ACCENT,
                })
                .0;
            offset += (raw - offset) * follow;
            out.push(((raw - offset) * g * volume).tanh());
            done = amp.is_done();
        }
        out
    }

    /// An AHD envelope that jumps to full, holds `hold_ms`, then drops.
    fn step(hold_ms: f32) -> EnvSpec {
        EnvSpec {
            attack_ms: 0.0,
            hold_ms,
            decay_ms: 0.0,
            sustain: 0.0,
            release_ms: 0.0,
        }
    }

    /// `p` with these modulators added after its own.
    fn with_mods(mut p: Instrument, mods: &[ModSpec]) -> Instrument {
        for m in mods {
            assert!(first(&mut p).mods.push(*m), "a free slot");
        }
        p
    }

    #[test]
    fn an_envelope_aimed_at_the_pitch_moves_it_by_its_amount() {
        for (semitones, want) in [(12.0, 440.0), (7.0, 329.6), (-12.0, 110.0)] {
            let e = fresh();
            let bend = ModSpec::envelope(ModShape::Ahd, step(100.0), ModDest::Pitch, semitones);
            e.post(Event::NoteOn(with_mods(sine(1, 220.0, 0.0), &[bend])));
            let mono = render_ms(&e, 200);
            assert_near(
                pitch_hz(&mono[..frames(100)]),
                want,
                "while the envelope holds",
            );
            assert_near(pitch_hz(&mono[frames(110)..]), 220.0, "once it drops");
        }
    }

    #[test]
    fn an_lfo_aimed_at_the_pitch_repeats_its_contour_at_its_rate_in_hz() {
        // A 2 Hz square swings the note an octave up for 250 ms, then an
        // octave down for 250 ms, and again.
        let e = fresh();
        let wobble = ModSpec::lfo(LfoShape::Square, LfoRate::Hz(2.0), ModDest::Pitch, 12.0);
        e.post(Event::NoteOn(with_mods(sine(1, 220.0, 0.0), &[wobble])));
        let mono = render_ms(&e, 1000);
        let ms = |a: usize, b: usize| &mono[frames(a)..frames(b)];
        for cycle in [0, 500] {
            assert_near(pitch_hz(ms(cycle + 10, cycle + 240)), 440.0, "up");
            assert_near(pitch_hz(ms(cycle + 260, cycle + 490)), 110.0, "down");
        }
    }

    /// A held sine at 220 Hz whose pitch a square LFO, synced to `beats`,
    /// swings an octave either way.
    fn synced_wobble(beats: f32) -> InstrumentOpts {
        let mut mods = level(ModShape::Adsr, held(0.0));
        mods.push(ModSpec::lfo(
            LfoShape::Square,
            LfoRate::Beats(beats),
            ModDest::Pitch,
            12.0,
        ));
        PartOpts {
            model: Some(2),
            timbre: Some(0.0),
            mods: Some(mods),
            ..Default::default()
        }
        .into()
    }

    #[test]
    fn a_synced_lfo_in_a_song_completes_its_cycle_in_its_steps_at_the_song_tempo() {
        use crate::pattern::{Step, StepParams};
        // 150 bpm, 4 steps a beat: a step is 100 ms. A one-beat LFO cycles
        // in 4 steps: up for steps 0-1, down for 2-3, up again for 4-5.
        let mut steps = vec![Step::Pitch(220.0, StepParams::default())];
        steps.extend(
            [Step::Tie {
                volume: None,
                cmds: crate::step_command::StepCommands::NONE,
            }; 7],
        );
        let e = fresh();
        let song = one_row_song(vec![(steps, synced_wobble(1.0))], 150.0, 4.0, false);
        start_song(&e, 0, 1, song);
        let mono = render_ms(&e, 800);
        let step = |a: usize, b: usize| &mono[frames(a * 100 + 10)..frames(b * 100 - 10)];
        assert_near(pitch_hz(step(0, 2)), 440.0, "steps 0-1");
        assert_near(pitch_hz(step(2, 4)), 110.0, "steps 2-3");
        assert_near(pitch_hz(step(4, 6)), 440.0, "steps 4-5");
        assert_near(pitch_hz(step(6, 8)), 110.0, "steps 6-7");
    }

    #[test]
    fn four_modulators_run_at_once_on_one_part() {
        let e = fresh();
        // The sine's own level envelope, two pitch envelopes ending at 100
        // and 200 ms, and a half-amount level envelope ending at 300 ms.
        let p = with_mods(
            sine(1, 220.0, 0.0),
            &[
                ModSpec::envelope(ModShape::Ahd, step(100.0), ModDest::Pitch, 12.0),
                ModSpec::envelope(ModShape::Ahd, step(200.0), ModDest::Pitch, 7.0),
                ModSpec::envelope(ModShape::Ahd, step(300.0), ModDest::Level, 0.5),
            ],
        );
        let mut full = p.parts[0].unwrap().mods;
        let fifth = ModSpec::envelope(ModShape::Ahd, step(1.0), ModDest::Morph, 1.0);
        assert!(!full.push(fifth), "a part has four slots");
        e.post(Event::NoteOn(p));
        let mono = render_ms(&e, 400);
        let ms = |a: usize, b: usize| &mono[frames(a)..frames(b)];
        assert_near(
            pitch_hz(ms(0, 100)),
            220.0 * 2f32.powf(19.0 / 12.0),
            "both bends",
        );
        assert_near(pitch_hz(ms(100, 200)), 329.6, "the longer bend");
        assert_near(pitch_hz(ms(200, 400)), 220.0, "no bend");
        let (full, half) = (peak(ms(200, 300)), peak(ms(310, 400)));
        assert!((full - SINE_PEAK.tanh()).abs() < 0.02, "full level: {full}");
        let want = (0.5 * SINE_PEAK).tanh();
        assert!((half - want).abs() < 0.02, "half level: {half}");
    }

    #[test]
    fn an_adsr_modulator_holds_while_the_note_is_held_and_releases_on_note_off() {
        let e = fresh();
        let mut p = sine(1, 220.0, 0.0);
        // A slow level release, so the voice still sounds after note-off.
        first(&mut p).mods = level(
            ModShape::Adsr,
            EnvSpec {
                release_ms: 300.0,
                ..held(0.0)
            },
        );
        let bend = ModSpec::envelope(ModShape::Adsr, held(0.0), ModDest::Pitch, 12.0);
        let up = ModSpec::envelope(ModShape::Ahd, step(1000.0), ModDest::Morph, 1.0);
        e.post(Event::NoteOn(with_mods(p, &[bend, up])));
        let mono = render_ms(&e, 300);
        assert_near(pitch_hz(&mono[frames(100)..]), 440.0, "held: bent up");
        e.post(Event::NoteOff { id: 1 });
        let mono = render_ms(&e, 100);
        assert_near(pitch_hz(&mono[frames(10)..]), 220.0, "released: back down");
        assert!(peak(&mono[frames(50)..]) > 0.2, "the level still releasing");
    }

    #[test]
    fn an_ahd_modulator_aimed_away_from_the_level_runs_its_course_past_note_off() {
        let e = fresh();
        let mut p = sine(1, 220.0, 0.0);
        first(&mut p).mods = level(
            ModShape::Adsr,
            EnvSpec {
                release_ms: 300.0,
                ..held(0.0)
            },
        );
        let bend = ModSpec::envelope(ModShape::Ahd, step(1000.0), ModDest::Pitch, 12.0);
        e.post(Event::NoteOn(with_mods(p, &[bend])));
        render_ms(&e, 50);
        e.post(Event::NoteOff { id: 1 });
        let mono = render_ms(&e, 100);
        assert_near(pitch_hz(&mono[frames(10)..]), 440.0, "still bent up");
    }

    #[test]
    fn an_envelope_aimed_at_a_model_control_moves_it_by_its_amount() {
        // A plain triangle: the VA's timbre at 0. An envelope lifting the
        // timbre changes the sound; one with no amount leaves it alone.
        let render = |mods: &[ModSpec]| {
            let e = fresh();
            e.post(Event::NoteOn(with_mods(va(1, 220.0), mods)));
            render_ms(&e, 100)
        };
        let plain = render(&[]);
        for dest in [ModDest::Harmonics, ModDest::Timbre, ModDest::Morph] {
            let none = ModSpec::envelope(ModShape::Ahd, step(500.0), dest, 0.0);
            assert_eq!(render(&[none]), plain, "{dest:?} at amount 0");
            let lift = ModSpec::envelope(ModShape::Ahd, step(500.0), dest, 0.8);
            let moved = render(&[lift]);
            let diff = moved
                .iter()
                .zip(&plain)
                .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
            assert!(diff > 0.05, "{dest:?} at amount 0.8 changed it by {diff}");
        }
    }

    #[test]
    fn an_envelope_aimed_at_a_tone_control_moves_it_by_its_amount() {
        // Held at full for the whole render, an envelope moves the control
        // as if it were set there; at amount 0 it leaves it alone.
        let render = |tone: ToneSettings, mods: &[ModSpec]| {
            let e = fresh();
            e.post(Event::NoteOn(with_mods(toned_va(1, tone), mods)));
            render_ms(&e, 200)[frames(20)..].to_vec()
        };
        let low = |cutoff, resonance| ToneSettings {
            filter: Some(FilterType::LowPass),
            cutoff,
            resonance,
            ..ToneSettings::default()
        };
        let main = ToneSettings::default();
        let aux = ToneSettings { aux: 0.75, ..main };
        for (dest, from, amount, to) in [
            (ModDest::Cutoff, low(0.3, 0.0), 0.4, low(0.7, 0.0)),
            (ModDest::Cutoff, low(0.7, 0.0), -0.4, low(0.3, 0.0)),
            (ModDest::Resonance, low(0.6, 0.2), 0.6, low(0.6, 0.8)),
            (ModDest::Aux, main, 0.75, aux),
        ] {
            let none = ModSpec::envelope(ModShape::Ahd, step(500.0), dest, 0.0);
            assert_eq!(render(from, &[none]), render(from, &[]), "{dest:?} at 0");
            let lift = ModSpec::envelope(ModShape::Ahd, step(500.0), dest, amount);
            let (moved, want) = (render(from, &[lift]), render(to, &[]));
            let off = moved
                .iter()
                .zip(&want)
                .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
            assert!(
                off < 1e-4,
                "{dest:?} by {amount}: {off} from the set control"
            );
        }
    }

    /// How far into the aux output each 22-sample window of `moved` sits
    /// (0: all main, 1: all aux), against the same quiet held VA rendered
    /// with its aux at 0 (`main`) and at 1 (`aux`). The crossfade is
    /// linear and after the model, so the renders differ only by it.
    fn aux_fades(moved: &[f32], main: &[f32], aux: &[f32]) -> Vec<f32> {
        moved
            .chunks(22)
            .zip(main.chunks(22).zip(aux.chunks(22)))
            .map(|(m, (a, b))| {
                let (mut num, mut den) = (0.0, 0.0);
                for ((m, a), b) in m.iter().zip(a).zip(b) {
                    num += (m - a) * (b - a);
                    den += (b - a) * (b - a);
                }
                num / den
            })
            .collect()
    }

    /// The quiet held VA of [`toned_va`] with `mods`, aux at `aux`: its
    /// first 30 ms, then (with `set`) what a sound change posted then
    /// makes of the next `ms`.
    fn held_aux(
        aux: f32,
        mods: &[ModSpec],
        set: Option<Option<f32>>,
        ms: usize,
    ) -> (Box<AudioEngine>, Vec<f32>) {
        let e = fresh();
        let tone = ToneSettings {
            aux,
            ..ToneSettings::default()
        };
        e.post(Event::NoteOn(with_mods(toned_va(1, tone), mods)));
        let _ = render_ms(&e, 30);
        if let Some(value) = set {
            e.post(Event::SetSound {
                id: 1,
                control: SoundControl::Aux,
                value,
            });
        }
        let out = render_ms(&e, ms);
        (e, out)
    }

    #[test]
    fn a_sound_change_ramps_over_about_five_ms_instead_of_jumping() {
        let (_, main) = held_aux(0.0, &[], None, 15);
        let (_, aux) = held_aux(1.0, &[], None, 15);
        let (e, moved) = held_aux(0.0, &[], Some(Some(1.0)), 15);
        let fades = aux_fades(&moved, &main, &aux);
        // 0.5 ms in: barely moved.
        assert!(fades[0] < 0.15, "no jump: {:?}", &fades[..4]);
        // ~2.5 ms in: about halfway.
        assert!((0.35..0.65).contains(&fades[5]), "mid-ramp: {fades:?}");
        // From ~6 ms on: there.
        for (w, fade) in fades.iter().enumerate().skip(12) {
            // The two outputs' offsets take a little longer to settle.
            assert!((fade - 1.0).abs() < 0.02, "settled, window {w}: {fades:?}");
        }

        // `None` heads back to the note-on's value, ramped the same way.
        e.post(Event::SetSound {
            id: 1,
            control: SoundControl::Aux,
            value: None,
        });
        let back = render_ms(&e, 15);
        let (_, main) = held_aux(0.0, &[], None, 30);
        let (_, aux) = held_aux(1.0, &[], None, 30);
        let fades = aux_fades(&back, &main[frames(15)..], &aux[frames(15)..]);
        assert!(fades[0] > 0.85, "no jump back: {:?}", &fades[..4]);
        for (w, fade) in fades.iter().enumerate().skip(12) {
            assert!(fade.abs() < 0.01, "home again, window {w}: {fades:?}");
        }
    }

    #[test]
    fn a_sound_change_on_a_voice_not_yet_sounded_lands_at_once() {
        // A pattern's note with a sound command: the note-on, then the
        // change, before the voice renders: as if the patch had it.
        let e = fresh();
        let mut p = va(1, 220.0);
        e.post(Event::NoteOn(p));
        e.post(Event::SetSound {
            id: 1,
            control: SoundControl::Timbre,
            value: Some(0.8),
        });
        let set = render_ms(&e, 50);
        first(&mut p).model.timbre = 0.8;
        let e = fresh();
        e.post(Event::NoteOn(p));
        assert_eq!(set, render_ms(&e, 50));
    }

    #[test]
    fn a_modulator_keeps_moving_on_top_of_a_new_sound_base() {
        // An LFO swings the aux ±0.25 at 20 Hz around a base the sound
        // change moves from 0 to 0.5.
        let lfo = ModSpec::lfo(LfoShape::Sine, LfoRate::Hz(20.0), ModDest::Aux, 0.25);
        let (_, main) = held_aux(0.0, &[], None, 100);
        let (_, aux) = held_aux(1.0, &[], None, 100);
        let (_, moved) = held_aux(0.0, &[lfo], Some(Some(0.5)), 100);
        let fades = &aux_fades(&moved, &main, &aux)[20..];
        let lowest = fades.iter().copied().fold(1.0f32, f32::min);
        let highest = fades.iter().copied().fold(0.0f32, f32::max);
        assert!(
            (0.2..0.3).contains(&lowest) && (0.7..0.8).contains(&highest),
            "swings 0.25 to 0.75 around the new base: {lowest}..{highest}"
        );
    }

    #[test]
    fn a_voice_without_a_sound_change_keeps_its_patchs_values() {
        // A change to another voice leaves this one as its patch says.
        let (_, plain) = held_aux(0.3, &[], None, 50);
        let e = fresh();
        let tone = ToneSettings {
            aux: 0.3,
            ..ToneSettings::default()
        };
        e.post(Event::NoteOn(toned_va(1, tone)));
        let _ = render_ms(&e, 30);
        e.post(Event::SetSound {
            id: 2,
            control: SoundControl::Aux,
            value: Some(1.0),
        });
        assert_eq!(render_ms(&e, 50), plain);
    }

    #[test]
    fn har_picks_the_chord_on_the_chord_model() {
        let chords = |harmonics| {
            let mut p = va(1, 220.0);
            p.volume = 0.2;
            first(&mut p).model = ModelSettings {
                model: Model::Chords,
                harmonics,
                ..first(&mut p).model
            };
            p
        };
        let render = |p| {
            let e = fresh();
            e.post(Event::NoteOn(p));
            render_ms(&e, 100)
        };
        let e = fresh();
        e.post(Event::NoteOn(chords(0.1)));
        e.post(Event::SetSound {
            id: 1,
            control: SoundControl::Harmonics,
            value: Some(0.9),
        });
        let set = render_ms(&e, 100);
        assert_eq!(set, render(chords(0.9)), "plays the chord HAR picks");
        assert_ne!(set, render(chords(0.1)), "not the patch's chord");
    }

    #[test]
    fn a_tone_modulator_moves_only_its_own_parts_tone() {
        // Two identical low-passed parts; a cutoff envelope on the first
        // opens its filter and leaves the second's alone.
        let low = ToneSettings {
            filter: Some(FilterType::LowPass),
            cutoff: 0.3,
            ..ToneSettings::default()
        };
        let lift = ModSpec::envelope(ModShape::Ahd, step(500.0), ModDest::Cutoff, 0.4);
        let e = fresh();
        let mut p = with_mods(toned_va(1, low), &[lift]);
        p.parts[1] = Some(Part {
            tone: low,
            mods: toned_va(1, low).parts[0].unwrap().mods,
            ..p.parts[0].unwrap()
        });
        e.post(Event::NoteOn(p));
        let mono = render_ms(&e, 200)[frames(20)..].to_vec();

        let want = fresh();
        want.post(Event::NoteOn(toned_va(
            1,
            ToneSettings { cutoff: 0.7, ..low },
        )));
        want.post(Event::NoteOn(toned_va(2, low)));
        let want = render_ms(&want, 200)[frames(20)..].to_vec();
        let off = mono
            .iter()
            .zip(&want)
            .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
        assert!(off < 1e-4, "{off} from one part opened, one not");
    }

    #[test]
    fn a_level_envelope_scales_the_level_by_its_amount() {
        // Half amount, sustaining at 0: the level settles at one half.
        let e = fresh();
        let mut p = sine(1, 220.0, 0.0);
        first(&mut p).mods = ModSlots::default();
        first(&mut p).mods.push(ModSpec::envelope(
            ModShape::Adsr,
            EnvSpec {
                sustain: 0.0,
                decay_ms: 10.0,
                ..held(0.0)
            },
            ModDest::Level,
            0.5,
        ));
        e.post(Event::NoteOn(p));
        let level = peak(&render_ms(&e, 100)[frames(50)..]);
        let want = (0.5 * SINE_PEAK).tanh();
        assert!((level - want).abs() < 0.02, "half level: {level}");
        // No level envelope at full amount ends it: note-off fades it out.
        e.post(Event::NoteOff { id: 1 });
        render_ms(&e, 10);
        assert!(e.active_owners().is_empty(), "note-off ended the voice");
    }

    #[test]
    fn an_attack_of_a_few_ms_starts_without_a_click() {
        // A square jumps straight to full: the onset is a step. Over a
        // 3 ms attack its first samples stay near silence and rise.
        let onset = |attack_ms: f32| {
            let e = fresh();
            let mut p = patch(1, 1.0);
            first(&mut p).mods = level(ModShape::Adsr, held(attack_ms));
            e.post(Event::NoteOn(p));
            let mono = render_ms(&e, 10);
            peak(&mono[..frames(1) / 10])
        };
        assert!(onset(0.0) > 0.05, "no attack clicks: {}", onset(0.0));
        assert!(onset(3.0) < onset(0.0) / 5.0, "3 ms attack: {}", onset(3.0));
    }

    #[test]
    fn mixing_with_four_modulators_a_voice_neither_allocates_nor_frees() {
        let e = fresh();
        let mut buf = vec![0.0f32; 4096 * 2];
        let four = |id| {
            with_mods(
                va(id, 110.0 * id as f32),
                &[
                    ModSpec::envelope(ModShape::Drum, step(30.0), ModDest::Pitch, -5.0),
                    ModSpec::envelope(ModShape::Adsr, held(20.0), ModDest::Timbre, 0.5),
                    ModSpec::envelope(ModShape::Ahd, step(40.0), ModDest::Level, 0.3),
                ],
            )
        };
        let before = alloc_counter::heap_calls();
        for id in 1..=MAX_VOICES as u32 + 2 {
            e.post(Event::NoteOn(four(id)));
        }
        unsafe { e.render(&mut buf, 4096) };
        e.post(Event::NoteOff { id: 4 });
        unsafe { e.render(&mut buf, 4096) };
        e.post(Event::StopAll);
        unsafe { e.render(&mut buf, 4096) };
        assert_eq!(
            alloc_counter::heap_calls(),
            before,
            "the mixer touched the heap"
        );
    }

    #[test]
    fn a_flat_patch_envelope_and_slide_play_as_they_did_before_modulator_slots() {
        let flat = |shape: i32, model: i32, slide: f32| InstrumentOpts {
            freq_hz: Some(330.0),
            volume: Some(0.7),
            ..PartOpts {
                shape: Some(shape),
                attack_ms: Some(3.0),
                hold_ms: Some(5.0),
                decay_ms: Some(80.0),
                sustain: Some(0.6),
                release_ms: Some(40.0),
                slide_semitones: Some(slide),
                slide_ms: Some(60.0),
                model: Some(model),
                timbre: Some(0.3),
                ..Default::default()
            }
            .into()
        };
        let cases = [
            ("AHD FM sliding up", flat(0, 2, 7.0)),
            ("ADSR waveshaper sliding down", flat(1, 1, -12.0)),
            ("DRUM particles", flat(2, 10, 0.0)),
            ("ADSR VA sliding up", flat(1, 0, 5.0)),
            ("defaults", InstrumentOpts::default()),
        ];
        let n = frames(300);
        // Note-off lands mid-slide, while the ADSR sustains.
        let off = frames(40);
        for (what, opts) in cases {
            let e = fresh();
            e.post(Event::NoteOn(opts.resolve(1, Bus::Sfx)));
            let mut mono = render_ms(&e, 40);
            e.post(Event::NoteOff { id: 1 });
            mono.extend(render_ms(&e, 260));
            let want = flat_patch_reference(opts, n, off);
            assert!(
                want.iter().any(|s| *s != 0.0),
                "{what}: reference is silent"
            );
            // The modulators ramp across each block (`MOD_BLOCK`) where the
            // reference ticks every sample: the same contour, to within
            // 60 dB of full scale.
            for (i, (got, want)) in mono.iter().zip(&want).enumerate() {
                assert!(
                    (got - want).abs() < 1e-3,
                    "{what}: sample {i} is {got}, want {want}"
                );
            }
        }
    }

    /// The reverb send (ADR 0027): voices feed it post-fader by their
    /// instrument's `reverb` level, and it returns in stereo over the dry
    /// mix.
    mod reverb_send {
        use super::*;

        /// A held square at `reverb`.
        fn wet(id: u32, reverb: f32) -> Instrument {
            Instrument {
                reverb,
                ..patch(id, 0.8)
            }
        }

        /// Plays `instrument` for 50 ms, releases it, and renders `after`
        /// ms more: the stereo buffer of the whole run, and the frame the
        /// voice had ended by.
        fn note_then(e: &AudioEngine, instrument: Instrument, after: usize) -> (Vec<f32>, usize) {
            let id = instrument.id;
            e.post(Event::NoteOn(instrument));
            let mut out = e.render_for_test(frames(50));
            e.post(Event::NoteOff { id });
            // The release is 5 ms; the voice has ended by 20 ms.
            out.extend(e.render_for_test(frames(20)));
            let ended = out.len() / 2;
            out.extend(e.render_for_test(frames(after)));
            (out, ended)
        }

        /// The RMS of `buf`'s stereo frames from `from` on, both channels.
        fn rms_from(buf: &[f32], from: usize) -> f32 {
            rms(&buf[from * 2..])
        }

        #[test]
        fn a_voice_with_reverb_leaves_a_tail_after_its_note_ends_and_a_dry_one_none() {
            let (dry, ended) = note_then(&fresh(), wet(1, 0.0), 300);
            assert!(
                dry[ended * 2..].iter().all(|s| *s == 0.0),
                "a dry voice leaves nothing once it ends"
            );

            let (wet_run, ended) = note_then(&fresh(), wet(1, 0.8), 300);
            let tail = rms_from(&wet_run, ended + frames(100));
            assert!(tail > 1e-3, "the reverb rings on after the note: {tail}");
        }

        /// The correlation of two equal-length signals, `-1.0..=1.0`.
        fn correlation(a: &[f32], b: &[f32]) -> f32 {
            let dot = |x: &[f32], y: &[f32]| x.iter().zip(y).map(|(x, y)| x * y).sum::<f32>();
            dot(a, b) / (dot(a, a) * dot(b, b)).sqrt()
        }

        #[test]
        fn the_dry_mix_stays_mono_and_only_the_reverb_return_tells_left_from_right() {
            let (dry, _) = note_then(&fresh(), wet(1, 0.0), 100);
            for (i, frame) in dry.chunks(2).enumerate() {
                assert_eq!(frame[0], frame[1], "frame {i}: the dry mix is mono");
            }
            assert!(dry.iter().any(|s| *s != 0.0), "the dry voice sounded");

            // The same note, quiet enough that the soft clip stays out of
            // the way, with a send: each channel is the dry mix plus its
            // own return.
            let quiet = |reverb| Instrument {
                volume: 0.05,
                ..wet(1, reverb)
            };
            let (dry, _) = note_then(&fresh(), quiet(0.0), 300);
            let (wet_run, ended) = note_then(&fresh(), quiet(1.0), 300);
            let (left, right) = (returned(&wet_run, &dry, 0), returned(&wet_run, &dry, 1));
            assert!(rms(&left) > 1e-4, "the left return sounds");
            assert!(rms(&right) > 1e-4, "the right return sounds");
            let tail = ended + frames(50);
            let c = correlation(&left[tail..], &right[tail..]);
            assert!(
                c.abs() < 0.5,
                "the left and right tails are decorrelated: {c}"
            );
        }

        #[test]
        fn a_muted_bus_silences_both_the_voice_and_its_reverb() {
            for bus in [Bus::Sfx, Bus::Music] {
                let e = fresh();
                e.set_sfx_volume(0.0);
                e.set_music_volume(0.0);
                let (out, _) = note_then(&e, Instrument { bus, ..wet(1, 1.0) }, 300);
                assert!(
                    out.iter().all(|s| *s == 0.0),
                    "{bus:?}: a muted bus leaves neither note nor tail"
                );
            }
        }

        /// Whether `e`'s reverb is doing its work.
        fn reverb_ringing(e: &AudioEngine) -> bool {
            unsafe { &*e.reverb.get() }
                .as_ref()
                .is_some_and(|r| r.is_ringing())
        }

        #[test]
        fn the_reverb_does_no_work_while_silent_and_resumes_when_fed() {
            let e = fresh();
            note_then(&e, wet(1, 0.0), 10);
            assert!(!reverb_ringing(&e), "a dry voice leaves the reverb idle");

            let (out, ended) = note_then(&e, wet(2, 0.8), 0);
            assert!(reverb_ringing(&e), "a wet voice wakes the reverb");
            assert!(out[ended * 2 - 2..].iter().any(|s| *s != 0.0));

            // The tail dies out, and the reverb goes back to sleep.
            let out = e.render_for_test(frames(10_000));
            assert!(!reverb_ringing(&e), "the reverb sleeps once its tail dies");
            let last = &out[out.len() - frames(100) * 2..];
            assert!(last.iter().all(|s| *s == 0.0), "and returns silence");

            let (out, ended) = note_then(&e, wet(3, 0.8), 100);
            assert!(reverb_ringing(&e), "fed again, it wakes");
            assert!(rms_from(&out, ended) > 1e-3, "and rings again");
        }

        #[test]
        fn clearing_the_sends_silences_a_ringing_tail_at_once() {
            let e = fresh();
            note_then(&e, wet(1, 0.8), 0);
            assert!(
                rms_from(&e.render_for_test(frames(20)), 0) > 1e-3,
                "it rings"
            );
            e.post(Event::ClearSends);
            let out = e.render_for_test(frames(100));
            assert!(out.iter().all(|s| *s == 0.0), "the tail is gone");
            assert!(!reverb_ringing(&e), "and the reverb idles");
        }

        #[test]
        fn mixing_with_the_reverb_ringing_neither_allocates_nor_frees() {
            let e = fresh();
            let mut buf = vec![0.0f32; 4096 * 2];
            let before = alloc_counter::heap_calls();
            for id in 1..=4 {
                e.post(Event::NoteOn(wet(id, 0.25 * id as f32)));
            }
            unsafe { e.render(&mut buf, 4096) };
            e.post(Event::StopAll);
            // The tail rings, then is cleared mid-ring, then rings again
            // and dies out on its own.
            unsafe { e.render(&mut buf, 4096) };
            e.post(Event::ClearSends);
            e.post(Event::NoteOn(wet(5, 1.0)));
            unsafe { e.render(&mut buf, 4096) };
            e.post(Event::StopAll);
            for _ in 0..frames(10_000) / 4096 {
                unsafe { e.render(&mut buf, 4096) };
            }
            assert_eq!(
                alloc_counter::heap_calls(),
                before,
                "the mixer touched the heap"
            );
            assert!(!reverb_ringing(&e), "the tail died out along the way");
        }

        #[test]
        fn an_instrument_reads_its_reverb_level_beside_its_parts_or_in_its_one_part() {
            let flat = instrument(1, "{ model = 0, reverb = 0.4 }");
            assert_eq!(flat.reverb, 0.4);
            let listed = instrument(
                1,
                "{ reverb = 0.7, parts = { { model = 0 }, { model = 2 } } }",
            );
            assert_eq!(listed.reverb, 0.7);
            assert_eq!(instrument(1, "{ model = 0 }").reverb, 0.0, "dry by default");
            assert_eq!(instrument(1, "{ reverb = 3 }").reverb, 1.0, "clamped");
            assert_eq!(instrument(1, "{ reverb = -1 }").reverb, 0.0, "clamped");
            assert_eq!(
                instrument(1, "{ reverb = 0/0 }").reverb,
                0.0,
                "a NaN plays dry"
            );
            assert!(read("{ reverb = 'hall' }").is_err(), "a level is a number");
        }

        /// A held square feeding both sends.
        fn sent(id: u32) -> Instrument {
            Instrument {
                delay_send: 0.5,
                ..wet(id, 0.8)
            }
        }

        #[test]
        fn step_commands_leave_a_voice_feeding_its_sends() {
            let e = fresh();
            e.post(Event::NoteOn(sent(1)));
            e.post(Event::SetSound {
                id: 1,
                control: SoundControl::Timbre,
                value: Some(0.2),
            });
            e.post(Event::PitchMotion {
                id: 1,
                motion: PitchMotion::Vibrato {
                    hz: 5.0,
                    semitones: 0.5,
                },
            });
            let _ = e.render_for_test(frames(30));
            assert_eq!(send_levels(&e, 1), Some((0.8, 0.5)), "sound and pitch");
            e.post(Event::SetSound {
                id: 1,
                control: SoundControl::Timbre,
                value: None,
            });
            // A legato PSL note relabels the voice: it keeps its sends.
            e.post(Event::GlideNote {
                from: 1,
                note: Instrument {
                    glide_ms: 20.0,
                    ..sent(2)
                },
            });
            let _ = e.render_for_test(frames(30));
            assert_eq!(send_levels(&e, 1), None, "relabelled");
            assert_eq!(send_levels(&e, 2), Some((0.8, 0.5)), "after a legato note");
        }

        #[test]
        fn a_killed_voice_falls_silent_but_leaves_its_reverb_ringing() {
            let e = fresh();
            e.post(Event::NoteOn(wet(1, 0.8)));
            let _ = e.render_for_test(frames(50));
            e.post(Event::Kill { id: 1 });
            let _ = e.render_for_test(frames(10));
            assert!(e.held_parts().is_empty(), "the voice is gone");
            assert!(reverb_ringing(&e), "the room still rings");
            let tail = e.render_for_test(frames(100));
            assert!(rms_from(&tail, 0) > 1e-3, "a tail after the kill");
        }

        #[test]
        fn step_command_events_with_the_sends_ringing_neither_allocate_nor_free() {
            let e = fresh();
            let mut buf = vec![0.0f32; 4096 * 2];
            let before = alloc_counter::heap_calls();
            e.post(Event::NoteOn(sent(1)));
            e.post(Event::NoteOn(sent(2)));
            for control in SoundControl::ALL {
                e.post(Event::SetSound {
                    id: 1,
                    control,
                    value: Some(0.7),
                });
            }
            e.post(Event::PitchMotion {
                id: 2,
                motion: PitchMotion::Bend {
                    semitones_per_second: 6.0,
                },
            });
            unsafe { e.render(&mut buf, 4096) };
            // Legato (1 still sounds), then a retrigger off a killed voice.
            e.post(Event::GlideNote {
                from: 1,
                note: Instrument {
                    glide_ms: 30.0,
                    ..sent(3)
                },
            });
            e.post(Event::Kill { id: 2 });
            unsafe { e.render(&mut buf, 4096) };
            e.post(Event::GlideNote {
                from: 2,
                note: Instrument {
                    glide_ms: 30.0,
                    ..sent(4)
                },
            });
            e.post(Event::PitchMotion {
                id: 3,
                motion: PitchMotion::Reset,
            });
            for control in SoundControl::ALL {
                e.post(Event::SetSound {
                    id: 3,
                    control,
                    value: None,
                });
            }
            unsafe { e.render(&mut buf, 4096) };
            e.post(Event::StopAll);
            for _ in 0..4 {
                unsafe { e.render(&mut buf, 4096) };
            }
            assert_eq!(
                alloc_counter::heap_calls(),
                before,
                "the mixer touched the heap"
            );
        }

        #[test]
        fn mixing_through_both_sends_neither_allocates_nor_frees() {
            use crate::plaits::{DelaySettings, ReverbSettings};
            let e = fresh();
            let mut buf = vec![0.0f32; 4096 * 2];
            // Built before counting: reading a space isn't the mixer's work.
            let cave = crate::sends::Sends {
                reverb: ReverbSettings {
                    decay: 0.9,
                    tone: 0.2,
                    level: 0.8,
                },
                delay: DelaySettings {
                    time_ms: 120.0,
                    feedback: 0.3,
                    tone: 0.4,
                    width: 1.0,
                    level: 0.6,
                },
            };
            let before = alloc_counter::heap_calls();
            for id in 1..=4 {
                e.post(Event::NoteOn(sent(id)));
            }
            unsafe { e.render(&mut buf, 4096) };
            e.post(Event::StopAll);
            unsafe { e.render(&mut buf, 4096) };
            // A switch of space mid-ring: both tails ring on, the delay
            // gliding to its new time.
            e.post(Event::SetSends(cave));
            for _ in 0..4 {
                unsafe { e.render(&mut buf, 4096) };
            }
            // Cleared mid-ring, fed again, then left to die out.
            e.post(Event::ClearSends);
            e.post(Event::NoteOn(sent(5)));
            unsafe { e.render(&mut buf, 4096) };
            e.post(Event::StopAll);
            for _ in 0..frames(20_000) / 4096 {
                unsafe { e.render(&mut buf, 4096) };
            }
            assert_eq!(
                alloc_counter::heap_calls(),
                before,
                "the mixer touched the heap"
            );
            assert!(!reverb_ringing(&e), "the reverb's tail died out");
            assert!(
                unsafe { &*e.delay.get() }
                    .as_ref()
                    .is_some_and(|d| !d.is_ringing()),
                "and so did the delay's"
            );
        }
    }

    /// The delay send (ADR 0027): voices feed it post-fader by their
    /// instrument's `delay_send` level, and it echoes in stereo over the
    /// dry mix, beside the reverb.
    mod delay_send {
        use super::*;
        use crate::plaits::DelaySettings;

        /// A held square at `delay_send`, quiet enough that the soft clip
        /// stays out of the way.
        fn fed(id: u32, delay_send: f32) -> Instrument {
            Instrument {
                delay_send,
                ..patch(id, 0.1)
            }
        }

        /// The default echo time, in frames.
        fn echo_frames() -> usize {
            (DelaySettings::default().time_ms * SAMPLE_RATE as f32 / 1000.0).round() as usize
        }

        /// Plays `instrument` for 30 ms, releases it and renders the rest
        /// of `total` frames: the stereo buffer.
        fn blip(e: &AudioEngine, instrument: Instrument, total: usize) -> Vec<f32> {
            let id = instrument.id;
            e.post(Event::NoteOn(instrument));
            let mut out = e.render_for_test(frames(30));
            e.post(Event::NoteOff { id });
            out.extend(e.render_for_test(total - frames(30)));
            out
        }

        /// How bright `x` is: the RMS of its slope over its own RMS.
        fn brightness(x: &[f32]) -> f32 {
            let slope: Vec<f32> = x.windows(2).map(|w| w[1] - w[0]).collect();
            rms(&slope) / rms(x)
        }

        /// The `n`th echo's frames in `channel` (1 is the first): the blip
        /// and its 5 ms release, `n` echo times on.
        fn echo(channel: &[f32], n: usize) -> &[f32] {
            let at = n * echo_frames();
            &channel[at..at + frames(35)]
        }

        /// Echoes 1..=4 of one blip at the default settings: the left and
        /// right returns.
        fn four_echoes() -> (Vec<f32>, Vec<f32>) {
            let total = 4 * echo_frames() + frames(100);
            let dry = blip(&fresh(), fed(1, 0.0), total);
            let wet = blip(&fresh(), fed(1, 1.0), total);
            (returned(&wet, &dry, 0), returned(&wet, &dry, 1))
        }

        #[test]
        fn a_fed_voice_repeats_at_the_default_time_each_repeat_quieter_and_darker() {
            let (left, right) = four_echoes();
            let both: Vec<f32> = left.iter().zip(&right).map(|(l, r)| l + r).collect();
            assert!(
                rms(&both[..echo_frames()]) < 1e-6,
                "nothing returns before the first echo"
            );
            let echoes: Vec<&[f32]> = (1..=4).map(|n| echo(&both, n)).collect();
            for n in 1..4 {
                let gap = &both[n * echo_frames() + frames(40)..(n + 1) * echo_frames()];
                assert!(
                    rms(gap) < rms(echoes[n - 1]) * 0.05,
                    "echo {n} ends before the next begins"
                );
            }
            for n in 1..4 {
                let (this, next) = (echoes[n - 1], echoes[n]);
                assert!(
                    rms(next) < rms(this),
                    "echo {} is quieter: {} < {}",
                    n + 1,
                    rms(next),
                    rms(this)
                );
                assert!(
                    brightness(next) < brightness(this),
                    "echo {} is darker: {} < {}",
                    n + 1,
                    brightness(next),
                    brightness(this)
                );
            }
        }

        #[test]
        fn the_default_width_alternates_the_echoes_left_and_right() {
            let (left, right) = four_echoes();
            for n in 1..=4 {
                let (l, r) = (rms(echo(&left, n)), rms(echo(&right, n)));
                if n % 2 == 1 {
                    assert!(l > r * 2.0, "echo {n} sits left: {l} vs {r}");
                } else {
                    assert!(r > l * 2.0, "echo {n} sits right: {l} vs {r}");
                }
            }
        }

        #[test]
        fn feeding_the_delay_leaves_the_reverb_return_unchanged() {
            // Very quiet, so the soft clip is all but linear and the
            // returns add up as they would without it.
            let note = |reverb, delay_send| Instrument {
                reverb,
                delay_send,
                ..patch(1, 0.02)
            };
            let total = 3 * echo_frames();
            let dry = blip(&fresh(), note(0.0, 0.0), total);
            let reverb_only = blip(&fresh(), note(1.0, 0.0), total);
            let delay_only = blip(&fresh(), note(0.0, 1.0), total);
            let both = blip(&fresh(), note(1.0, 1.0), total);
            for channel in 0..2 {
                let reverb_return = returned(&reverb_only, &dry, channel);
                // What `both` returns besides the delay: the reverb's
                // return, unless the delay fed it too.
                let besides_delay = returned(&both, &delay_only, channel);
                let error: Vec<f32> = besides_delay
                    .iter()
                    .zip(&reverb_return)
                    .map(|(b, r)| b - r)
                    .collect();
                assert!(
                    rms(&error) < rms(&reverb_return) * 0.01,
                    "channel {channel}: the reverb hears only the voices: {} vs {}",
                    rms(&error),
                    rms(&reverb_return)
                );
            }
        }

        #[test]
        fn a_muted_bus_silences_both_the_voice_and_its_echoes() {
            for bus in [Bus::Sfx, Bus::Music] {
                let e = fresh();
                e.set_sfx_volume(0.0);
                e.set_music_volume(0.0);
                let out = blip(&e, Instrument { bus, ..fed(1, 1.0) }, 2 * echo_frames());
                assert!(
                    out.iter().all(|s| *s == 0.0),
                    "{bus:?}: a muted bus leaves neither note nor echo"
                );
            }
        }

        /// Whether `e`'s delay is doing its work.
        fn delay_ringing(e: &AudioEngine) -> bool {
            unsafe { &*e.delay.get() }
                .as_ref()
                .is_some_and(|d| d.is_ringing())
        }

        #[test]
        fn the_delay_does_no_work_while_silent_and_resumes_when_fed() {
            let e = fresh();
            blip(&e, fed(1, 0.0), frames(100));
            assert!(!delay_ringing(&e), "a dry voice leaves the delay idle");

            blip(&e, fed(2, 1.0), frames(100));
            assert!(delay_ringing(&e), "a fed voice wakes the delay");
            // Between two echoes the delay keeps working.
            e.render_for_test(echo_frames());
            assert!(delay_ringing(&e), "the gap between echoes isn't the end");

            // The echoes die out, and the delay goes back to sleep.
            let out = e.render_for_test(frames(10_000));
            assert!(!delay_ringing(&e), "the delay sleeps once its echoes die");
            let last = &out[out.len() - frames(100) * 2..];
            assert!(last.iter().all(|s| *s == 0.0), "and returns silence");

            let total = echo_frames() + frames(100);
            let again = blip(&e, fed(3, 1.0), total);
            let dry = blip(&fresh(), fed(3, 0.0), total);
            assert!(delay_ringing(&e), "fed again, it wakes");
            assert!(
                rms(echo(&returned(&again, &dry, 0), 1)) > 1e-3,
                "and echoes again"
            );
        }

        #[test]
        fn clearing_the_sends_silences_ringing_echoes_at_once() {
            let e = fresh();
            blip(&e, fed(1, 1.0), echo_frames() / 2);
            e.post(Event::ClearSends);
            let out = e.render_for_test(3 * echo_frames());
            assert!(out.iter().all(|s| *s == 0.0), "the echoes are gone");
            assert!(!delay_ringing(&e), "and the delay idles");
        }

        #[test]
        fn mixing_with_the_delay_echoing_neither_allocates_nor_frees() {
            let e = fresh();
            let mut buf = vec![0.0f32; 4096 * 2];
            let before = alloc_counter::heap_calls();
            for id in 1..=4 {
                e.post(Event::NoteOn(Instrument {
                    reverb: 0.5,
                    ..fed(id, 0.25 * id as f32)
                }));
            }
            unsafe { e.render(&mut buf, 4096) };
            e.post(Event::StopAll);
            // The echoes sound, are cleared mid-echo, sound again and die
            // out on their own.
            unsafe { e.render(&mut buf, 4096) };
            e.post(Event::ClearSends);
            e.post(Event::NoteOn(fed(5, 1.0)));
            unsafe { e.render(&mut buf, 4096) };
            e.post(Event::StopAll);
            for _ in 0..frames(10_000) / 4096 {
                unsafe { e.render(&mut buf, 4096) };
            }
            assert_eq!(
                alloc_counter::heap_calls(),
                before,
                "the mixer touched the heap"
            );
            assert!(!delay_ringing(&e), "the echoes died out along the way");
        }

        #[test]
        fn an_instrument_reads_its_delay_send_level_beside_its_parts_or_in_its_one_part() {
            let flat = instrument(1, "{ model = 0, delay_send = 0.4 }");
            assert_eq!(flat.delay_send, 0.4);
            let listed = instrument(
                1,
                "{ delay_send = 0.7, parts = { { model = 0 }, { model = 2 } } }",
            );
            assert_eq!(listed.delay_send, 0.7);
            assert_eq!(
                instrument(1, "{ model = 0 }").delay_send,
                0.0,
                "dry by default"
            );
            assert_eq!(
                instrument(1, "{ model = 0, delay = 300 }").delay_send,
                0.0,
                "a part's `delay` is its start offset, not the send"
            );
            assert_eq!(
                instrument(1, "{ delay_send = 3 }").delay_send,
                1.0,
                "clamped"
            );
            assert_eq!(
                instrument(1, "{ delay_send = -1 }").delay_send,
                0.0,
                "clamped"
            );
            assert_eq!(
                instrument(1, "{ delay_send = 0/0 }").delay_send,
                0.0,
                "a NaN plays dry"
            );
            assert!(
                read("{ delay_send = 'echo' }").is_err(),
                "a level is a number"
            );
        }

        /// An engine whose delay returns one plain echo 10 ms on, at half
        /// the voices' feed on each side: no feedback, centred, full level.
        fn one_echo_engine() -> Box<AudioEngine> {
            let e = fresh();
            e.post(Event::SetSends(crate::sends::Sends {
                delay: DelaySettings {
                    time_ms: 10.0,
                    feedback: 0.0,
                    tone: 1.0,
                    width: 0.0,
                    level: 1.0,
                },
                ..Default::default()
            }));
            e
        }

        /// Plays a held square fed to the delay at `delay_send` for 20 ms,
        /// posts `then` and renders 40 ms more: the left channel of it all.
        fn send_changed(delay_send: f32, then: &[Event]) -> Vec<f32> {
            let e = one_echo_engine();
            e.post(Event::NoteOn(fed(1, delay_send)));
            let mut out = e.render_for_test(frames(20));
            for ev in then {
                e.post(*ev);
            }
            out.extend(e.render_for_test(frames(40)));
            out.chunks(2).map(|f| f[0]).collect()
        }

        /// How much of the full send's echo `stepped`'s return carries at
        /// each frame from `from` on, where the full echo is loud enough
        /// to tell.
        fn share_of_full(
            stepped: &[f32],
            full: &[f32],
            dry: &[f32],
            from: usize,
        ) -> Vec<(usize, f32)> {
            (from..dry.len())
                .filter(|&i| (full[i] - dry[i]).abs() > 1e-3)
                .map(|i| (i, (stepped[i] - dry[i]) / (full[i] - dry[i])))
                .collect()
        }

        #[test]
        fn a_step_send_level_ramps_what_reaches_the_send() {
            let set = |value| Event::SetSound {
                id: 1,
                control: SoundControl::DelaySend,
                value,
            };
            let dry = send_changed(0.0, &[]);
            let full = send_changed(1.0, &[]);
            let stepped = send_changed(0.0, &[set(Some(1.0))]);
            let (changed, echo, ramp) = (frames(20), frames(10), VOLUME_RAMP_SAMPLES as usize);
            let heard = changed + echo;
            assert!(
                stepped[..heard]
                    .iter()
                    .zip(&dry)
                    .all(|(s, d)| (s - d).abs() < 1e-6),
                "nothing reaches the send before the change"
            );
            let shares = share_of_full(&stepped, &full, &dry, heard);
            let ramping: Vec<f32> = shares
                .iter()
                .filter(|(i, _)| *i < heard + ramp)
                .map(|&(_, r)| r)
                .collect();
            assert!(ramping.len() > ramp / 2, "the echo sounds through the ramp");
            assert!(ramping[0] < 0.1, "it fades in, not jumps: {}", ramping[0]);
            assert!(
                ramping.windows(2).all(|w| w[1] >= w[0] - 0.02),
                "and keeps rising: {ramping:?}"
            );
            assert!(
                shares
                    .iter()
                    .filter(|(i, _)| *i > heard + ramp)
                    .all(|(_, r)| (r - 1.0).abs() < 0.02),
                "then the voice feeds the send in full"
            );

            // An `SDL00` on a voice that feeds the send fades it out.
            let back = send_changed(1.0, &[set(Some(0.0))]);
            let shares = share_of_full(&back, &full, &dry, heard);
            let first = shares[0].1;
            assert!(first > 0.9, "it fades out, not drops: {first}");
            assert!(
                back[heard + ramp + 1..]
                    .iter()
                    .zip(&dry[heard + ramp + 1..])
                    .all(|(b, d)| (b - d).abs() < 1e-6),
                "then nothing more reaches the send"
            );
        }

        #[test]
        fn srv_moves_the_reverb_send_alone_and_sdl_the_delay_send() {
            use SoundControl::{DelaySend, ReverbSend};
            let e = fresh();
            e.post(Event::NoteOn(Instrument {
                reverb: 0.8,
                delay_send: 0.5,
                ..fed(1, 0.0)
            }));
            // Set before the voice sounds, it lands at once.
            set_send(&e, 1, ReverbSend, Some(0.25));
            let _ = e.render_for_test(1);
            assert_eq!(send_levels(&e, 1), Some((0.25, 0.5)), "SRV");
            set_send(&e, 1, DelaySend, Some(1.0));
            let _ = e.render_for_test(frames(10));
            assert_eq!(send_levels(&e, 1), Some((0.25, 1.0)), "SDL");
            set_send(&e, 1, ReverbSend, None);
            set_send(&e, 1, DelaySend, None);
            let _ = e.render_for_test(frames(10));
            assert_eq!(
                send_levels(&e, 1),
                Some((0.8, 0.5)),
                "back to the instrument's"
            );
        }

        #[test]
        fn moving_send_levels_neither_allocates_nor_frees() {
            let e = fresh();
            for id in 1..=4 {
                e.post(Event::NoteOn(fed(id, 0.2)));
                set_send(&e, id, SoundControl::DelaySend, Some(0.9));
            }
            renders_without_the_heap(&e, 1);
            for id in 1..=4 {
                set_send(&e, id, SoundControl::ReverbSend, Some(0.6));
            }
            renders_without_the_heap(&e, 2);
        }
    }

    mod set_sends {
        use super::*;
        use crate::plaits::{DelaySettings, ReverbSettings};
        use crate::sends::Sends;

        /// The sends at their defaults but for the reverb's and the
        /// delay's return levels.
        fn levels(reverb: f32, delay: f32) -> Sends {
            Sends {
                reverb: ReverbSettings {
                    level: reverb,
                    ..ReverbSettings::default()
                },
                delay: DelaySettings {
                    level: delay,
                    ..DelaySettings::default()
                },
            }
        }

        /// Plays a 50 ms note through both sends and renders on until
        /// only their tails ring, then gives the sends `settings` and
        /// renders `ms` more: those last frames.
        fn tail_under(settings: Sends, ms: usize) -> Vec<f32> {
            let e = fresh();
            e.post(Event::NoteOn(Instrument {
                reverb: 0.8,
                delay_send: 0.8,
                ..patch(1, 0.2)
            }));
            e.render_for_test(frames(50));
            e.post(Event::NoteOff { id: 1 });
            // The voice has ended by 20 ms after its release.
            e.render_for_test(frames(30));
            e.post(Event::SetSends(settings));
            e.render_for_test(frames(ms))
        }

        #[test]
        fn new_settings_reach_ringing_tails_without_clearing_them() {
            // The reverb's tail alone, before the first echo comes back...
            let before = tail_under(levels(0.5, 0.5), 100);
            let after = tail_under(levels(1.0, 0.5), 100);
            assert!(rms(&before) > 1e-3, "the reverb rings on");
            let ratio = rms(&after) / rms(&before);
            assert!(
                (1.9..2.1).contains(&ratio),
                "twice the level, twice as loud: {ratio}"
            );

            // ...and the delay's echo, with the reverb muted.
            let before = tail_under(levels(0.0, 0.5), 400);
            let after = tail_under(levels(0.0, 1.0), 400);
            assert!(rms(&before) > 1e-3, "the delay echoes on");
            let ratio = rms(&after) / rms(&before);
            assert!(
                (1.9..2.1).contains(&ratio),
                "twice the level, twice as loud: {ratio}"
            );
        }
    }

    /// Pan (ADR 0031, ADR 0032): an instrument's place between left and
    /// right, and each part's and a voice's offset from it.
    mod pan {
        use super::*;
        use crate::plaits::DelaySettings;
        use crate::sends::Sends;

        /// A held square, quiet enough that the soft clip stays out of the
        /// way, played for `ms`: the stereo buffer.
        fn played(e: &AudioEngine, instrument: Instrument, ms: usize) -> Vec<f32> {
            e.post(Event::NoteOn(instrument));
            e.render_for_test(frames(ms))
        }

        fn channel(buf: &[f32], channel: usize) -> Vec<f32> {
            buf.chunks(2).map(|f| f[channel]).collect()
        }

        #[test]
        fn a_hard_left_instrument_is_silent_on_the_right() {
            let out = played(&fresh(), instrument(1, "{ model = 0, pan = -1 }"), 50);
            assert!(rms(&channel(&out, 0)) > 1e-3, "the left sounds");
            assert!(
                channel(&out, 1).iter().all(|s| *s == 0.0),
                "the right is silent"
            );

            let out = played(&fresh(), instrument(1, "{ model = 0, pan = 1 }"), 50);
            assert!(
                channel(&out, 0).iter().all(|s| *s == 0.0),
                "hard right: the left is silent"
            );
            assert!(rms(&channel(&out, 1)) > 1e-3, "the right sounds");
        }

        #[test]
        fn an_instrument_reads_its_pan_beside_its_parts_or_in_its_flat_table() {
            assert_eq!(instrument(1, "{ model = 0, pan = -0.25 }").pan, -0.25);
            let listed = instrument(1, "{ pan = 0.5, parts = { { model = 0 }, { model = 2 } } }");
            assert_eq!(listed.pan, 0.5);
            assert_eq!(
                instrument(1, "{ model = 0 }").pan,
                0.0,
                "centred by default"
            );
            assert_eq!(instrument(1, "{ pan = 3 }").pan, 1.0, "clamped");
            assert_eq!(instrument(1, "{ pan = -3 }").pan, -1.0, "clamped");
            assert_eq!(
                instrument(1, "{ pan = 0/0 }").pan,
                0.0,
                "a NaN plays centred"
            );
            assert!(read("{ pan = 'left' }").is_err(), "a pan is a number");
        }

        #[test]
        fn a_centred_voice_is_as_loud_as_before_and_a_hard_panned_one_root_two_on_its_side() {
            let quiet =
                |pan: &str| instrument(1, &format!("{{ model = 0, volume = 0.05, pan = {pan} }}"));
            let centre = played(&fresh(), quiet("0"), 50);
            let left = played(&fresh(), quiet("-1"), 50);
            for (i, f) in centre.chunks(2).enumerate() {
                assert_eq!(
                    f[0], f[1],
                    "frame {i}: a centred voice is the same on both sides"
                );
            }
            // The same samples before the soft clip, so √2 louder on the
            // left, to within the clip's bend at this level.
            let ratio = rms(&channel(&left, 0)) / rms(&channel(&centre, 0));
            assert!(
                (ratio - std::f32::consts::SQRT_2).abs() < 1e-3,
                "hard left is √2 the centre: {ratio}"
            );
        }

        #[test]
        fn a_voice_keeps_its_power_as_it_moves_across() {
            let quiet =
                |pan: f32| instrument(1, &format!("{{ model = 0, volume = 0.05, pan = {pan} }}"));
            let power = |pan: f32| {
                let out = played(&fresh(), quiet(pan), 50);
                let (l, r) = (rms(&channel(&out, 0)), rms(&channel(&out, 1)));
                l * l + r * r
            };
            let centre = power(0.0);
            for pan in [-1.0, -0.6, -0.3, 0.2, 0.5, 0.9, 1.0] {
                let p = power(pan);
                assert!(
                    (p / centre - 1.0).abs() < 2e-3,
                    "pan {pan}: power {p} against {centre} in the centre"
                );
            }
        }

        /// What the sends return for `instrument` held for `ms`, left and
        /// right: the render with its sends less the one without. The
        /// delay is at `width`, 50 ms long, with one echo and no filter.
        fn send_return(instrument: Instrument, width: f32, ms: usize) -> (Vec<f32>, Vec<f32>) {
            let render = |instrument| {
                let e = fresh();
                e.post(Event::SetSends(Sends {
                    delay: DelaySettings {
                        time_ms: 50.0,
                        feedback: 0.0,
                        tone: 1.0,
                        width,
                        level: 1.0,
                    },
                    ..Sends::default()
                }));
                e.post(Event::ClearSends);
                played(&e, instrument, ms)
            };
            let dry = render(Instrument {
                reverb: 0.0,
                delay_send: 0.0,
                ..instrument
            });
            let wet = render(instrument);
            (returned(&wet, &dry, 0), returned(&wet, &dry, 1))
        }

        /// A held square at `pan` feeding the delay alone, quiet enough
        /// that the soft clip stays out of the way.
        fn echoing(pan: f32) -> Instrument {
            Instrument {
                pan,
                delay_send: 1.0,
                volume: 0.05,
                ..instrument(1, "{ model = 0 }")
            }
        }

        /// The largest sample of `x`.
        fn peak(x: &[f32]) -> f32 {
            x.iter().fold(0.0, |m, s| m.max(s.abs()))
        }

        #[test]
        fn at_width_0_a_panned_voice_echoes_from_its_own_side() {
            let (l, r) = send_return(echoing(-1.0), 0.0, 90);
            assert!(rms(&l) > 1e-3, "hard left echoes on the left");
            assert!(r.iter().all(|s| *s == 0.0), "and only there");

            let (l, r) = send_return(echoing(1.0), 0.0, 90);
            assert!(l.iter().all(|s| *s == 0.0), "hard right: not on the left");
            assert!(rms(&r) > 1e-3, "but on the right");
        }

        #[test]
        fn at_width_1_the_ping_pong_starts_on_the_left_whatever_the_pan() {
            for pan in [-1.0, 0.0, 1.0] {
                // Over the first echo alone.
                let (l, r) = send_return(echoing(pan), 1.0, 90);
                assert!(rms(&l) > 1e-3, "pan {pan}: the first echo is on the left");
                assert!(peak(&r) < 1e-6, "pan {pan}: and not on the right");
            }
        }

        #[test]
        fn a_parts_pan_reaches_the_delay() {
            let pair = |low: &str, high: &str| {
                instrument(
                    1,
                    &format!(
                        "{{ volume = 0.05, delay_send = 1, parts = {{ \
                         {{ {LOW}, pan = -1, {low} }}, {{ {HIGH}, pan = 1, {high} }} }} }}"
                    ),
                )
            };
            let (l, r) = send_return(pair("amp = 1", "amp = 0"), 0.0, 90);
            assert!(rms(&l) > 1e-3, "the left part echoes on the left");
            assert!(r.iter().all(|s| *s == 0.0), "and only there");

            let (l, r) = send_return(pair("amp = 0", "amp = 1"), 0.0, 90);
            assert!(l.iter().all(|s| *s == 0.0), "the right part: not there");
            assert!(rms(&r) > 1e-3, "but on the right");
        }

        #[test]
        fn the_reverb_hears_a_hard_panned_voice_in_the_middle_3_db_down() {
            let roomy = |pan: f32| Instrument {
                reverb: 1.0,
                delay_send: 0.0,
                ..echoing(pan)
            };
            let (centre_l, centre_r) = send_return(roomy(0.0), 0.0, 200);
            assert!(rms(&centre_l) > 1e-4, "the reverb sounds");
            for pan in [-1.0, 1.0] {
                let (l, r) = send_return(roomy(pan), 0.0, 200);
                // Half of the √2 a hard-panned voice has on its one side.
                for (panned, centre) in [(&l, &centre_l), (&r, &centre_r)] {
                    let off: Vec<f32> = panned
                        .iter()
                        .zip(centre)
                        .map(|(p, c)| p - c * std::f32::consts::FRAC_1_SQRT_2)
                        .collect();
                    assert!(peak(&off) < 1e-5, "pan {pan}: the same room");
                }
            }
        }

        fn set_pan(e: &AudioEngine, id: u32, pan: Option<f32>) {
            e.post(Event::SetSound {
                id,
                control: SoundControl::Pan,
                value: pan,
            });
        }

        /// Whether every frame of `buf` is the same on both sides.
        fn centred(buf: &[f32]) -> bool {
            buf.chunks(2).all(|f| f[0] == f[1])
        }

        #[test]
        fn a_voices_pan_adds_to_its_instruments_and_is_clamped() {
            let e = fresh();
            // Set before the voice sounds, it lands at once.
            e.post(Event::NoteOn(instrument(1, "{ model = 0, pan = 0.5 }")));
            set_pan(&e, 1, Some(-0.5));
            let out = e.render_for_test(frames(30));
            assert!(centred(&out), "0.5 - 0.5 sits in the centre");
            assert!(rms(&out) > 1e-3, "and sounds");

            let e = fresh();
            e.post(Event::NoteOn(instrument(1, "{ model = 0, pan = 0.5 }")));
            set_pan(&e, 1, Some(1.0));
            let out = e.render_for_test(frames(30));
            assert!(
                channel(&out, 0).iter().all(|s| *s == 0.0),
                "0.5 + 1 is clamped hard right"
            );
        }

        #[test]
        fn a_sounding_voices_pan_glides_to_its_new_place() {
            let e = fresh();
            e.post(Event::NoteOn(instrument(1, "{ model = 0, volume = 0.05 }")));
            let before = e.render_for_test(frames(30));
            set_pan(&e, 1, Some(-1.0));
            let out = e.render_for_test(frames(30));
            let right = channel(&out, 1);
            let ramp = VOLUME_RAMP_SAMPLES as usize;
            assert!(
                rms(&right[..ramp / 2]) > rms(&channel(&before, 1)) * 0.25,
                "the right fades out rather than dropping"
            );
            assert!(
                right[ramp + 1..].iter().all(|s| *s == 0.0),
                "and is silent once the glide is done"
            );

            // Back to the instrument's pan.
            set_pan(&e, 1, None);
            let back = e.render_for_test(frames(30));
            assert!(
                centred(&back[ramp * 2 + 2..]),
                "None goes back to the centre"
            );
        }

        #[test]
        fn panning_a_voice_that_has_ended_changes_nothing() {
            let e = fresh();
            set_pan(&e, 7, Some(1.0));
            e.post(Event::NoteOn(instrument(1, "{ model = 0 }")));
            assert!(
                centred(&e.render_for_test(frames(20))),
                "another voice stays put"
            );
        }

        #[test]
        fn a_pan_step_command_places_its_note_and_the_next_note_plays_centred() {
            let a4 = || crate::pattern::parse_note_token("A4").unwrap();
            // One step a second: the first note carries the command, the
            // second, a fresh note, doesn't.
            let song = |cmd: &str| playing_psl(vec![psl_note("A4", cmd), a4()], psl_patch(true));
            let first_step = |e: &AudioEngine| {
                let _ = e.render_for_test(frames(100));
                e.render_for_test(frames(500))
            };

            let e = song("PAN00");
            let out = first_step(&e);
            assert!(
                channel(&out, 1).iter().all(|s| *s == 0.0),
                "PAN00: hard left"
            );
            assert!(rms(&channel(&out, 0)) > 1e-3, "and sounds");
            // Into the second step, past the first note's release.
            let _ = e.render_for_test(frames(450));
            let next = e.render_for_test(frames(300));
            assert!(
                centred(&next),
                "the next note plays at the instrument's pan"
            );
            assert!(rms(&next) > 1e-3, "and sounds");

            let out = first_step(&song("PANFF"));
            assert!(
                channel(&out, 0).iter().all(|s| *s == 0.0),
                "PANFF: hard right"
            );
            let out = first_step(&song("PAN80"));
            assert!(centred(&out), "PAN80: the centre");
        }

        /// A held sine and, an octave and a fifth up, another: the parts
        /// `spread` pans, quiet enough that the soft clip stays out.
        const LOW: &str = "model = 2, timbre = 0, shape = 1";
        const HIGH: &str = "model = 2, timbre = 0, shape = 1, transpose = 19";

        /// [`LOW`] and [`HIGH`] at part pans `low` and `high`, the
        /// instrument at `pan`.
        fn spread(pan: f32, low: f32, high: f32) -> Instrument {
            instrument(
                1,
                &format!(
                    "{{ volume = 0.01, pan = {pan}, parts = {{ {{ {LOW}, pan = {low} }}, \
                     {{ {HIGH}, pan = {high} }} }} }}"
                ),
            )
        }

        /// `part` alone at `pan`.
        fn alone(part: &str, pan: f32) -> Instrument {
            instrument(1, &format!("{{ volume = 0.01, pan = {pan}, {part} }}"))
        }

        /// Fails unless `a` and `b` are the same sound, to within the soft
        /// clip's bend.
        fn assert_same(a: &[f32], b: &[f32], what: &str) {
            assert!(rms(b) > 1e-3, "{what}: it sounds");
            let off = a
                .iter()
                .zip(b)
                .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
            assert!(off < 1e-5, "{what}: off by {off}");
        }

        #[test]
        fn parts_panned_hard_apart_play_one_on_each_side() {
            let out = played(&fresh(), spread(0.0, -1.0, 1.0), 50);
            let low = played(&fresh(), alone(LOW, -1.0), 50);
            let high = played(&fresh(), alone(HIGH, 1.0), 50);
            assert_same(&channel(&out, 0), &channel(&low, 0), "left: the first part");
            assert_same(
                &channel(&out, 1),
                &channel(&high, 1),
                "right: the second part",
            );
        }

        #[test]
        fn a_parts_pan_adds_to_its_instruments_and_the_sum_is_clamped() {
            // 0.5 + 0.75 is hard right, 0.5 - 0.5 the centre.
            let out = played(&fresh(), spread(0.5, 0.75, -0.5), 50);
            let low = played(&fresh(), alone(LOW, 1.0), 50);
            let high = played(&fresh(), alone(HIGH, 0.0), 50);
            assert_same(
                &channel(&out, 0),
                &channel(&high, 0),
                "left: only the centred part",
            );
            let both: Vec<f32> = channel(&low, 1)
                .iter()
                .zip(channel(&high, 1))
                .map(|(a, b)| a + b)
                .collect();
            assert_same(&channel(&out, 1), &both, "right: both parts");
        }

        #[test]
        fn a_voices_pan_moves_both_parts_by_the_same_offset() {
            let moved = |offset: f32| {
                let e = fresh();
                e.post(Event::NoteOn(spread(0.0, -0.5, 0.0)));
                set_pan(&e, 1, Some(offset));
                e.render_for_test(frames(50))
            };
            let there = played(&fresh(), spread(0.0, 0.0, 0.5), 50);
            assert_eq!(moved(0.5), there, "both half a side to the right");
            // -0.5 - 0.5 and 0 - 0.5.
            let there = played(&fresh(), spread(0.0, -1.0, -0.5), 50);
            assert_eq!(moved(-0.5), there, "both half a side to the left");
        }

        #[test]
        fn a_sounding_voices_parts_glide_together() {
            let e = fresh();
            e.post(Event::NoteOn(spread(0.0, -1.0, 1.0)));
            let _ = e.render_for_test(frames(30));
            set_pan(&e, 1, Some(1.0));
            let _ = e.render_for_test(frames(10));
            let out = e.render_for_test(frames(40));
            // -1 + 1 is the centre; 1 + 1 stays hard right.
            let low = {
                let e = fresh();
                e.post(Event::NoteOn(alone(LOW, 0.0)));
                let _ = e.render_for_test(frames(40));
                e.render_for_test(frames(40))
            };
            assert_same(
                &channel(&out, 0),
                &channel(&low, 0),
                "left: only the first part",
            );
        }

        #[test]
        fn a_pan_inside_a_parts_entry_is_that_parts() {
            let pans = |src: &str| {
                let i = instrument(1, src);
                (i.pan, i.parts.map(|p| p.map(|p| p.pan)))
            };
            assert_eq!(
                pans("{ pan = 0.5, parts = { { pan = -0.25 }, { model = 2 } } }"),
                (0.5, [Some(-0.25), Some(0.0)])
            );
            assert_eq!(
                pans("{ model = 0, pan = 0.5 }"),
                (0.5, [Some(0.0), None]),
                "a flat instrument's pan is the instrument's alone"
            );
            assert_eq!(
                pans("{ parts = { { pan = 3 }, { pan = 0/0 } } }"),
                (0.0, [Some(1.0), Some(0.0)]),
                "clamped, and a NaN is no offset"
            );
            assert!(read("{ parts = { { pan = 'left' } } }").is_err());
        }

        /// A held sine (as [`LOW`]) whose pan `pan_mods`, Lua `mods`
        /// entries, move.
        fn swept(pan_mods: &str) -> String {
            format!("model = 2, timbre = 0, mods = {{ {{ shape = 1 }}, {pan_mods} }}")
        }

        /// The RMS of `buf`'s stereo channel `channel` over `from..to` ms.
        fn level_between(buf: &[f32], channel: usize, from: usize, to: usize) -> f32 {
            rms(&self::channel(buf, channel)[frames(from)..frames(to)])
        }

        #[test]
        fn a_pan_lfo_swings_a_one_part_instrument_between_left_and_right() {
            // A sine LFO at 2 Hz: hard right at 125 ms, the centre at
            // 250 ms, hard left at 375 ms, and round again.
            let lfo = "{ lfo = 1, rate = 2, dest = 12, amount = 1 }";
            let out = played(&fresh(), alone(&swept(lfo), 0.0), 700);
            let balance = |at: usize| {
                let (l, r) = (
                    level_between(&out, 0, at - 10, at + 10),
                    level_between(&out, 1, at - 10, at + 10),
                );
                assert!(l + r > 1e-3, "{at} ms: it sounds");
                (r - l) / (r + l)
            };
            for at in [125, 625] {
                assert!(balance(at) > 0.9, "{at} ms: right, {}", balance(at));
            }
            assert!(balance(375) < -0.9, "375 ms: left, {}", balance(375));
            assert!(
                balance(250).abs() < 0.2,
                "250 ms: centred, {}",
                balance(250)
            );
        }

        #[test]
        fn a_pan_modulator_on_one_part_leaves_the_other_where_it_sits() {
            let lfo = "{ lfo = 1, rate = 2, dest = 12, amount = 1 }";
            let both = instrument(
                1,
                &format!(
                    "{{ volume = 0.01, parts = {{ {{ {} }}, {{ {HIGH} }} }} }}",
                    swept(lfo)
                ),
            );
            let out = played(&fresh(), both, 500);
            let first = played(&fresh(), alone(&swept(lfo), 0.0), 500);
            let second = played(&fresh(), alone(HIGH, 0.0), 500);
            let sum: Vec<f32> = first.iter().zip(&second).map(|(a, b)| a + b).collect();
            assert_same(&out, &sum, "the first part swings, the second stays put");
        }

        #[test]
        fn pan_modulators_on_one_part_add_up_and_the_sum_is_clamped() {
            // A square LFO holds 1 for its first half second.
            let pair = |amount: f32| {
                format!(
                    "{{ lfo = 4, rate = 1, dest = 12, amount = {amount} }}, \
                     {{ lfo = 4, rate = 1, dest = 12, amount = {amount} }}"
                )
            };
            let out = played(&fresh(), alone(&swept(&pair(0.25)), 0.0), 400);
            let there = played(&fresh(), alone(LOW, 0.5), 400);
            assert_same(&out, &there, "0.25 + 0.25: half a side right");

            let out = played(&fresh(), alone(&swept(&pair(0.75)), 0.5), 400);
            assert!(
                channel(&out, 0).iter().all(|s| *s == 0.0),
                "0.5 + 0.75 + 0.75: hard right, the left silent"
            );
            let there = played(&fresh(), alone(LOW, 1.0), 400);
            assert_same(&out, &there, "and as loud as hard right");
        }

        #[test]
        fn a_pan_modulator_reaches_the_delay() {
            // A square LFO holds the part hard right for 500 ms.
            let right = "{ lfo = 4, rate = 1, dest = 12, amount = 1 }";
            let src = format!("{{ volume = 0.05, delay_send = 1, {} }}", swept(right));
            let (l, r) = send_return(instrument(1, &src), 0.0, 90);
            assert!(l.iter().all(|s| *s == 0.0), "no echo on the left");
            assert!(rms(&r) > 1e-3, "it echoes on the right");
        }

        #[test]
        fn panning_voices_neither_allocates_nor_frees() {
            let e = fresh();
            for id in 1..=4 {
                e.post(Event::NoteOn(Instrument {
                    pan: -1.0 + 0.5 * id as f32,
                    ..instrument(id, "{ parts = { { pan = -0.5 }, { pan = 0.5 } } }")
                }));
                set_pan(&e, id, Some(-0.3));
            }
            renders_without_the_heap(&e, 1);
            for id in 1..=4 {
                set_pan(&e, id, Some(0.8));
            }
            renders_without_the_heap(&e, 2);
            let lfo = "{ lfo = 1, rate = 3, dest = 12, amount = 1 }";
            for id in 5..=8 {
                e.post(Event::NoteOn(instrument(
                    id,
                    &format!("{{ parts = {{ {{ {} }}, {{ pan = 0.5 }} }} }}", swept(lfo)),
                )));
            }
            renders_without_the_heap(&e, 3);
        }
    }
}
