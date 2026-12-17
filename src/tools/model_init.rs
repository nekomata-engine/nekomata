//! Model inits: the settings a model gives a part when it is picked in the
//! instrument editor, chosen so the first note shows what the model does.
//! No drawing; [`apply`] is the whole of it, and only the editor calls it.
//! A file that leaves a part's fields out still plays the engine's plain
//! defaults.
//!
//! A model init sets the part's model controls, aux mix, low-pass gate and
//! modulators, and for `synth.SIX_OP` its DX7 voice. It leaves the part's
//! placement (transpose, detune, pin, delay), filter and amp alone, and
//! the instrument's other part. Every init plays the model's main output
//! with the low-pass gate off, and a speech part sings its vowels: the aux
//! output, the gate and words are the author's to reach for.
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
use crate::audio_engine::PartOpts;
use crate::modulator::{EnvSpec, LfoRate, LfoShape, ModDest, ModShape, ModSlots, ModSpec};
use crate::plaits::{Model, dx7};

/// How a model init shapes the part's level.
#[derive(Debug, Clone, Copy)]
enum Level {
    /// No level envelope: the model shapes its own decay.
    Own,
    /// An ADSR aimed at the level: attack, decay, sustain, release.
    Adsr(f32, f32, f32, f32),
}

/// A modulator a model init adds after its level envelope.
#[derive(Debug, Clone, Copy)]
enum Mod {
    /// An LFO of a shape at a rate in Hz, aimed at a parameter.
    Lfo(LfoShape, f32, ModDest, f32),
    /// An AHD envelope (attack, hold, decay) aimed at a parameter.
    Ahd(f32, f32, f32, ModDest, f32),
}

/// One model's init: a row of [`INITS`].
#[derive(Debug, Clone, Copy)]
struct Init {
    model: Model,
    harmonics: f32,
    timbre: f32,
    morph: f32,
    level: Level,
    mods: &'static [Mod],
    /// The shipped DX7 voice `synth.SIX_OP` plays.
    dx7: Option<&'static str>,
}

/// A row with the given controls and level, and no other modulators.
const fn init(model: Model, harmonics: f32, timbre: f32, morph: f32, level: Level) -> Init {
    Init {
        model,
        harmonics,
        timbre,
        morph,
        level,
        mods: &[],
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
    init(Model::Va, 0.5, 0.3, 0.3, Level::Adsr(5.0, 150.0, 0.08, 300.0))
        .mods(&[Mod::Lfo(LfoShape::Triangle, 0.5, ModDest::Timbre, 0.1)]),
    init(Model::Waveshaping, 0.3, 0.4, 0.3, Level::Adsr(5.0, 200.0, 0.08, 300.0))
        .mods(&[Mod::Ahd(2.0, 0.0, 400.0, ModDest::Timbre, 0.3)]),
    // 2:1, a whole ratio: 0.5 would sit on a detuned one.
    init(Model::Fm2, 0.47, 0.4, 0.5, Level::Adsr(2.0, 200.0, 0.04, 400.0))
        .mods(&[Mod::Ahd(0.0, 0.0, 300.0, ModDest::Timbre, 0.3)]),
    init(Model::Formant, 0.5, 0.5, 0.5, Level::Adsr(20.0, 200.0, 0.2, 300.0))
        .mods(&[Mod::Lfo(LfoShape::Sine, 0.3, ModDest::Timbre, 0.2)]),
    init(Model::Additive, 0.1, 0.35, 0.4, Level::Adsr(10.0, 300.0, 0.2, 400.0))
        .mods(&[Mod::Lfo(LfoShape::Triangle, 0.2, ModDest::Timbre, 0.15)]),
    init(Model::Wavetable, 0.3, 0.5, 0.6, Level::Adsr(5.0, 300.0, 0.25, 300.0))
        .mods(&[Mod::Lfo(LfoShape::Triangle, 0.25, ModDest::Morph, 0.3)]),
    init(Model::Chords, 0.5, 0.4, 0.3, Level::Adsr(15.0, 400.0, 0.4, 500.0)),
    // SAM's vowels, moved through by a slow LFO on morph.
    init(Model::Speech, 0.5, 0.5, 0.3, Level::Adsr(10.0, 200.0, 1.0, 200.0))
        .mods(&[Mod::Lfo(LfoShape::Triangle, 0.5, ModDest::Morph, 0.4)]),
    init(Model::Swarm, 0.4, 0.7, 0.6, Level::Adsr(200.0, 300.0, 0.2, 600.0)),
    init(Model::FilteredNoise, 0.5, 0.9, 0.6, Level::Adsr(5.0, 200.0, 0.25, 300.0))
        .mods(&[Mod::Lfo(LfoShape::Sine, 0.3, ModDest::Harmonics, 0.1)]),
    init(Model::Particle, 0.3, 0.9, 0.7, Level::Adsr(5.0, 300.0, 0.25, 400.0)),
    init(Model::String, 0.2, 0.8, 0.8, Level::Own),
    // A soft strike: from a timbre of about 0.2 it peaks past full scale.
    init(Model::Modal, 0.3, 0.1, 0.6, Level::Own),
    init(Model::BassDrum, 0.2, 0.5, 0.7, Level::Own),
    init(Model::Snare, 0.6, 0.5, 0.5, Level::Own),
    init(Model::HiHat, 0.9, 0.1, 0.8, Level::Own),
    init(Model::VaVcf, 0.7, 0.35, 0.3, Level::Adsr(2.0, 200.0, 0.07, 300.0))
        .mods(&[Mod::Ahd(0.0, 0.0, 300.0, ModDest::Timbre, 0.35)]),
    init(Model::PhaseDistortion, 0.3, 0.5, 0.5, Level::Adsr(2.0, 150.0, 0.04, 300.0))
        .mods(&[Mod::Ahd(0.0, 0.0, 400.0, ModDest::Timbre, 0.4)]),
    // A soft velocity: the e-piano is the loudest init at 0.5.
    init(Model::SixOp, 0.1, 0.5, 0.5, Level::Own).dx7("e_piano"),
    init(Model::WaveTerrain, 0.2, 0.5, 0.5, Level::Adsr(10.0, 200.0, 0.07, 400.0))
        .mods(&[Mod::Lfo(LfoShape::Sine, 0.3, ModDest::Morph, 0.25)]),
    init(Model::StringMachine, 0.0, 0.6, 0.3, Level::Adsr(150.0, 300.0, 0.8, 700.0)),
    init(Model::Chiptune, 0.0, 0.5, 0.3, Level::Adsr(2.0, 200.0, 0.8, 150.0)),
];

/// Makes `part` play `model` with the model's init (see the module doc).
pub(crate) fn apply(part: &mut PartDoc, model: Model) {
    part.model = model;
    let Some(init) = INITS.iter().find(|i| i.model == model) else {
        return;
    };
    part.harmonics = init.harmonics;
    part.timbre = init.timbre;
    part.morph = init.morph;
    part.aux = 0.0;
    let gate = PartOpts::default().gate_settings();
    part.low_pass_gate = false;
    part.gate_decay = gate.decay;
    part.gate_color = gate.colour;
    if let Some(name) = init.dx7 {
        part.dx7 = dx7::shipped_id(name).expect("a model init names a shipped DX7 voice");
    }
    part.words = None;
    // The flat slide is a pitch modulator too.
    part.slide = 0.0;
    let mut mods = ModSlots::default();
    if let Level::Adsr(attack_ms, decay_ms, sustain, release_ms) = init.level {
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
            Mod::Lfo(shape, hz, dest, amount) => ModSpec::lfo(shape, LfoRate::Hz(hz), dest, amount),
            Mod::Ahd(attack_ms, hold_ms, decay_ms, dest, amount) => ModSpec::envelope(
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
    use crate::audio_engine::{AudioEngine, Bus, InstrumentOpts};
    use crate::tools::instrument_doc::{self, Command, Document};
    use crate::tools::measure::{C4_HZ, LOUDNESS_TOLERANCE_DB, db, measure};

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
