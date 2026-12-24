//! Model inits: the settings a model gives a part when it is picked in the
//! instrument editor, chosen so the first note shows what the model does.
//! No drawing; [`apply`] is the whole of it, and only the editor calls it.
//! A file that leaves a part's fields out still plays the engine's plain
//! defaults.
//!
//! A model init sets the part's model controls, aux mix, low-pass gate (on
//! or off, decay, colour) and modulators, and for `synth.SIX_OP` its DX7
//! voice; it clears the part's words and flat slide ([`apply`] says why).
//! It leaves the part's placement (transpose, detune, pin, delay), filter,
//! amp and pan alone, and the instrument's other part. Every init plays the
//! model's main output with the low-pass gate off, and a speech part sings
//! its vowels: the aux output, the gate and words are the author's to
//! reach for.
//!
//! The level follows the model: one that shapes its own decay
//! ([`Model::shapes_own_decay`]) gets no level envelope, so its own decay
//! is what plays; a sustained model gets an ADSR. Every init is tuned to
//! sit within 3 dB of the VA init's loudness at middle C (measured as
//! the test-only `measure` module does), so switching models compares
//! sounds, not levels.

#[cfg(test)]
use super::instrument_doc::InstrumentDoc;
use super::instrument_doc::PartDoc;
use crate::modulator::{EnvSpec, LfoRate, LfoShape, ModDest, ModShape, ModSlots, ModSpec};
use crate::plaits::{Model, dx7};

/// How a model init shapes the part's level.
#[derive(Debug, Clone, Copy)]
enum Level {
    /// No level envelope: the model shapes its own decay.
    Own,
    /// An ADSR aimed at the level.
    Adsr {
        attack_ms: f32,
        decay_ms: f32,
        sustain: f32,
        release_ms: f32,
    },
}

/// A modulator a model init adds after its level envelope.
#[derive(Debug, Clone, Copy)]
enum Mod {
    /// An LFO of `shape` at `hz`, aimed at `dest` by `amount`.
    Lfo {
        shape: LfoShape,
        hz: f32,
        dest: ModDest,
        amount: f32,
    },
    /// An AHD envelope aimed at `dest` by `amount`.
    Ahd {
        attack_ms: f32,
        hold_ms: f32,
        decay_ms: f32,
        dest: ModDest,
        amount: f32,
    },
}

/// The low-pass gate a model init sets.
#[derive(Debug, Clone, Copy)]
struct Gate {
    on: bool,
    decay: f32,
    colour: f32,
}

/// The gate off, its decay and colour at the engine's defaults: what
/// every row sets unless it names a gate of its own.
const GATE_OFF: Gate = Gate {
    on: false,
    decay: 0.5,
    colour: 0.5,
};

/// One model's init: a row of [`INITS`].
#[derive(Debug, Clone, Copy)]
struct Init {
    model: Model,
    harmonics: f32,
    timbre: f32,
    morph: f32,
    level: Level,
    mods: &'static [Mod],
    gate: Gate,
    /// The shipped DX7 voice `synth.SIX_OP` plays.
    dx7: Option<&'static str>,
}

/// A row with the given controls and level, no other modulators and the
/// gate off ([`GATE_OFF`]; no init gates its part yet).
const fn init(model: Model, harmonics: f32, timbre: f32, morph: f32, level: Level) -> Init {
    Init {
        model,
        harmonics,
        timbre,
        morph,
        level,
        mods: &[],
        gate: GATE_OFF,
        dx7: None,
    }
}

impl Init {
    const fn mods(mut self, mods: &'static [Mod]) -> Self {
        self.mods = mods;
        self
    }
    const fn dx7(mut self, name: &'static str) -> Self {
        self.dx7 = Some(name);
        self
    }
}

/// Every model's init, one row each: harmonics, timbre, morph, then the
/// level and any other modulators. Each is tuned by measurement to sit
/// within 3 dB of the VA row's loudness (`just measure-instrument`).
#[rustfmt::skip]
const INITS: &[Init] = &[
    init(Model::Va, 0.5, 0.3, 0.3, Level::Adsr { attack_ms: 5.0, decay_ms: 150.0, sustain: 0.08, release_ms: 300.0 })
        .mods(&[Mod::Lfo { shape: LfoShape::Triangle, hz: 0.5, dest: ModDest::Timbre, amount: 0.1 }]),
    init(Model::Waveshaping, 0.3, 0.4, 0.3, Level::Adsr { attack_ms: 5.0, decay_ms: 200.0, sustain: 0.08, release_ms: 300.0 })
        .mods(&[Mod::Ahd { attack_ms: 2.0, hold_ms: 0.0, decay_ms: 400.0, dest: ModDest::Timbre, amount: 0.3 }]),
    // 2:1, a whole ratio: 0.5 would sit on a detuned one.
    init(Model::Fm2, 0.47, 0.4, 0.5, Level::Adsr { attack_ms: 2.0, decay_ms: 200.0, sustain: 0.04, release_ms: 400.0 })
        .mods(&[Mod::Ahd { attack_ms: 0.0, hold_ms: 0.0, decay_ms: 300.0, dest: ModDest::Timbre, amount: 0.3 }]),
    init(Model::Formant, 0.5, 0.5, 0.5, Level::Adsr { attack_ms: 20.0, decay_ms: 200.0, sustain: 0.2, release_ms: 300.0 })
        .mods(&[Mod::Lfo { shape: LfoShape::Sine, hz: 0.3, dest: ModDest::Timbre, amount: 0.2 }]),
    init(Model::Additive, 0.1, 0.35, 0.4, Level::Adsr { attack_ms: 10.0, decay_ms: 300.0, sustain: 0.2, release_ms: 400.0 })
        .mods(&[Mod::Lfo { shape: LfoShape::Triangle, hz: 0.2, dest: ModDest::Timbre, amount: 0.15 }]),
    init(Model::Wavetable, 0.3, 0.5, 0.6, Level::Adsr { attack_ms: 5.0, decay_ms: 300.0, sustain: 0.25, release_ms: 300.0 })
        .mods(&[Mod::Lfo { shape: LfoShape::Triangle, hz: 0.25, dest: ModDest::Morph, amount: 0.3 }]),
    init(Model::Chords, 0.5, 0.4, 0.3, Level::Adsr { attack_ms: 15.0, decay_ms: 400.0, sustain: 0.4, release_ms: 500.0 }),
    // SAM's vowels, moved through by a slow LFO on morph.
    init(Model::Speech, 0.5, 0.5, 0.3, Level::Adsr { attack_ms: 10.0, decay_ms: 200.0, sustain: 1.0, release_ms: 200.0 })
        .mods(&[Mod::Lfo { shape: LfoShape::Triangle, hz: 0.5, dest: ModDest::Morph, amount: 0.4 }]),
    init(Model::Swarm, 0.4, 0.7, 0.6, Level::Adsr { attack_ms: 200.0, decay_ms: 300.0, sustain: 0.2, release_ms: 600.0 }),
    init(Model::FilteredNoise, 0.5, 0.9, 0.6, Level::Adsr { attack_ms: 5.0, decay_ms: 200.0, sustain: 0.25, release_ms: 300.0 })
        .mods(&[Mod::Lfo { shape: LfoShape::Sine, hz: 0.3, dest: ModDest::Harmonics, amount: 0.1 }]),
    init(Model::Particle, 0.3, 0.9, 0.7, Level::Adsr { attack_ms: 5.0, decay_ms: 300.0, sustain: 0.25, release_ms: 400.0 }),
    init(Model::String, 0.2, 0.8, 0.8, Level::Own),
    // A soft strike: from a timbre of about 0.2 it peaks past full scale.
    init(Model::Modal, 0.3, 0.1, 0.6, Level::Own),
    init(Model::BassDrum, 0.2, 0.5, 0.7, Level::Own),
    init(Model::Snare, 0.6, 0.5, 0.5, Level::Own),
    init(Model::HiHat, 0.9, 0.1, 0.8, Level::Own),
    init(Model::VaVcf, 0.7, 0.35, 0.3, Level::Adsr { attack_ms: 2.0, decay_ms: 200.0, sustain: 0.07, release_ms: 300.0 })
        .mods(&[Mod::Ahd { attack_ms: 0.0, hold_ms: 0.0, decay_ms: 300.0, dest: ModDest::Timbre, amount: 0.35 }]),
    init(Model::PhaseDistortion, 0.3, 0.5, 0.5, Level::Adsr { attack_ms: 2.0, decay_ms: 150.0, sustain: 0.04, release_ms: 300.0 })
        .mods(&[Mod::Ahd { attack_ms: 0.0, hold_ms: 0.0, decay_ms: 400.0, dest: ModDest::Timbre, amount: 0.4 }]),
    // A soft velocity: the e-piano is the loudest init at 0.5.
    init(Model::SixOp, 0.1, 0.5, 0.5, Level::Own).dx7("e_piano"),
    init(Model::WaveTerrain, 0.2, 0.5, 0.5, Level::Adsr { attack_ms: 10.0, decay_ms: 200.0, sustain: 0.07, release_ms: 400.0 })
        .mods(&[Mod::Lfo { shape: LfoShape::Sine, hz: 0.3, dest: ModDest::Morph, amount: 0.25 }]),
    init(Model::StringMachine, 0.0, 0.6, 0.3, Level::Adsr { attack_ms: 150.0, decay_ms: 300.0, sustain: 0.8, release_ms: 700.0 }),
    init(Model::Chiptune, 0.0, 0.5, 0.3, Level::Adsr { attack_ms: 2.0, decay_ms: 200.0, sustain: 0.8, release_ms: 150.0 }),
    init(Model::Ride, 0.4, 0.5, 0.7, Level::Own),
];

/// Makes `part` play `model` with the model's init (see the module doc).
pub(crate) fn apply(part: &mut PartDoc, model: Model) {
    part.model = model;
    part.sample = None;
    let Some(init) = INITS.iter().find(|i| i.model == model) else {
        return;
    };
    part.harmonics = init.harmonics;
    part.timbre = init.timbre;
    part.morph = init.morph;
    part.aux = 0.0;
    part.low_pass_gate = init.gate.on;
    part.gate_decay = init.gate.decay;
    part.gate_color = init.gate.colour;
    if let Some(name) = init.dx7 {
        part.dx7 = dx7::shipped_id(name).expect("a model init names a shipped DX7 voice");
    }
    // Words go, whatever the model: a speech part speaking a word replays
    // the word's own loudness and ignores the init's level envelope, so
    // the speech init sings its vowels instead. Other models ignore words,
    // and a part switched back to speech starts from that same init.
    part.words = None;
    // The flat slide goes too: it is a pitch modulator, and an init's
    // modulators are all the part has.
    part.slide = 0.0;
    let mut mods = ModSlots::default();
    if let Level::Adsr {
        attack_ms,
        decay_ms,
        sustain,
        release_ms,
    } = init.level
    {
        let env = EnvSpec {
            attack_ms,
            hold_ms: 0.0,
            decay_ms,
            sustain,
            release_ms,
        };
        mods.push(ModSpec::envelope(ModShape::Adsr, env, ModDest::Level, 1.0));
    }
    for m in init.mods {
        mods.push(match *m {
            Mod::Lfo {
                shape,
                hz,
                dest,
                amount,
            } => ModSpec::lfo(shape, LfoRate::Hz(hz), dest, amount),
            Mod::Ahd {
                attack_ms,
                hold_ms,
                decay_ms,
                dest,
                amount,
            } => ModSpec::envelope(
                ModShape::Ahd,
                EnvSpec {
                    attack_ms,
                    hold_ms,
                    decay_ms,
                    ..EnvSpec::default_ahd()
                },
                dest,
                amount,
            ),
        });
    }
    if mods.count() == 0 {
        // The model's own decay, as a file with no envelope plays it.
        part.mods = None;
        part.default_envelope = true;
    } else {
        part.mods = Some(mods);
        part.default_envelope = false;
    }
}

/// Makes `part` play the sample `sfx/<stem>.wav` (ADR 0033). A sample
/// has no init: from a model the part becomes the bare sample part the
/// reader plays ([`PartDoc::bare_sample`]: full level while held, no
/// modulators or gate), keeping its placement, filter, amp, pan and
/// `slide_ms`, so the
/// first note plays the file as recorded. From another sample only the
/// sample changes: the part's envelope was set for a sound like it.
pub(crate) fn apply_sample(part: &mut PartDoc, stem: &str) {
    if part.sample.is_some() {
        part.sample = Some(stem.to_string());
        return;
    }
    *part = PartDoc {
        transpose: part.transpose,
        detune: part.detune,
        pin: part.pin,
        delay: part.delay,
        filter: part.filter,
        cutoff: part.cutoff,
        resonance: part.resonance,
        amp: part.amp,
        pan: part.pan,
        degrade: part.degrade,
        // A model init leaves the step slide's time too.
        slide_ms: part.slide_ms,
        ..PartDoc::bare_sample(stem)
    };
}

/// An instrument of one part with the VA model's init: the loudness the
/// other inits are tuned to.
#[cfg(test)]
pub(crate) fn va_init_instrument() -> InstrumentDoc {
    let mut doc = InstrumentDoc::default();
    apply(&mut doc.first, Model::Va);
    doc
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_engine::{AudioEngine, Bus, InstrumentOpts, PartOpts};
    use crate::tools::instrument_doc::{self, Command, Document};
    use crate::tools::measure::{C4_HZ, LOUDNESS_TOLERANCE_DB, db, measure};

    #[test]
    fn the_gate_a_model_init_leaves_off_keeps_the_engines_default_decay_and_colour() {
        let engine = PartOpts::default().gate_settings();
        assert_eq!(
            (GATE_OFF.decay, GATE_OFF.colour),
            (engine.decay, engine.colour)
        );
    }

    #[test]
    fn every_model_has_a_model_init() {
        for &model in Model::ALL {
            assert!(
                INITS.iter().any(|i| i.model == model),
                "{model:?} has no model init"
            );
        }
        assert_eq!(INITS.len(), Model::ALL.len(), "one row per model");
    }

    /// A one-part instrument as picking `model` in the editor leaves it.
    fn picked(model: Model) -> InstrumentDoc {
        let doc = Document::new(InstrumentDoc::default());
        instrument_doc::apply(doc, Command::SetModel(model))
            .patch()
            .clone()
    }

    #[test]
    fn every_model_init_sounds_at_middle_c_and_peaks_below_full_scale() {
        for &model in Model::ALL {
            let m = measure(&picked(model), C4_HZ);
            assert!(
                db(m.rms) > -40.0,
                "{model:?} is silent: {:.1} dB",
                db(m.rms)
            );
            assert!(m.peak < 1.0, "{model:?} clips: {:+.1} dBFS", db(m.peak));
        }
    }

    #[test]
    fn every_model_init_sits_within_3_db_of_the_va_init() {
        let va = db(measure(&picked(Model::Va), C4_HZ).rms);
        for &model in Model::ALL {
            let m = measure(&picked(model), C4_HZ);
            let off = db(m.rms) - va;
            assert!(
                off.abs() <= LOUDNESS_TOLERANCE_DB,
                "{model:?} sits {off:+.1} dB from the VA init (measured as {})",
                if m.one_shot {
                    "a one-shot"
                } else {
                    "sustained"
                }
            );
        }
    }

    #[test]
    fn a_file_that_names_a_model_and_leaves_fields_out_plays_the_engine_defaults() {
        for &model in Model::ALL {
            let text = format!("return {{ model = synth.{} }}", model.lua_name());
            let doc = instrument_doc::load(&text).unwrap();
            let plain = PartOpts {
                model: Some(model as i32),
                ..PartOpts::default()
            };
            let render = |opts: InstrumentOpts| {
                AudioEngine::render_alone_for_test(opts.resolve(1, Bus::Sfx), 24_000)
            };
            assert_eq!(
                render(doc.to_opts()),
                render(InstrumentOpts::from(plain)),
                "{model:?}"
            );
            assert!(!instrument_doc::save(&doc).contains("mods"), "{model:?}");
        }
    }
}
