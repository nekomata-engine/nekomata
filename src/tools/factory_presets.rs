//! Factory presets (ADR 0022): the instrument files in the `examples/presets`
//! game's `instruments/` folder, their only copy, which the engine embeds at
//! build time (`build.rs` lists the folder). [`library`] is the one way in:
//! the instrument editor's preset picker, New and the tests all read it.
//!
//! A preset's name is flat with its category first (`fx_coin`); the
//! [`CATEGORIES`] table gives the categories' prefixes, order and picker
//! labels. Adding a preset is adding its file to the folder, which is all
//! the engine needs, and its name to the example game's `Presets` list in
//! `examples/presets/main.lua` (Lua can't list a folder), in [`library`]
//! order: a session test checks the two agree.
//!
//! A preset's **sample** part plays a **stand-in**: a `.wav` in the example
//! game's `sfx/`, rendered from nekomata's own synth and embedded too.
//! [`copy_stand_ins`] puts it in the project beside the copied preset, for
//! the author to replace with a recording.

use super::instrument_doc;
use std::path::Path;

/// A category of factory presets: the prefix that names its presets, and
/// its label in the picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Category {
    /// A preset belongs to the category when its name starts with
    /// `<prefix>_`.
    pub prefix: &'static str,
    pub label: &'static str,
}

/// The categories, in picker order.
pub(crate) const CATEGORIES: [Category; 9] = [
    Category {
        prefix: "drums",
        label: "drums",
    },
    Category {
        prefix: "bass",
        label: "bass",
    },
    Category {
        prefix: "lead",
        label: "lead",
    },
    Category {
        prefix: "keys",
        label: "keys",
    },
    Category {
        prefix: "pad",
        label: "pad/strings",
    },
    Category {
        prefix: "pluck",
        label: "pluck",
    },
    Category {
        prefix: "orch",
        label: "orchestral",
    },
    Category {
        prefix: "fx",
        label: "FX",
    },
    Category {
        prefix: "voice",
        label: "voice",
    },
];

/// One factory preset: an instrument file's name and text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FactoryPreset {
    /// The category its name's prefix names, if it names one.
    pub category: Option<Category>,
    /// The file name without `.lua`: what a copy is numbered after.
    pub name: &'static str,
    /// The file's text, as the editor's reader reads it.
    pub text: &'static str,
}

/// The embedded files, `(name, text)`, sorted by name.
const EMBEDDED: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/factory_presets.rs"));

/// The embedded stand-ins, `(stem, file)`, sorted by stem.
const STAND_INS: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/stand_ins.rs"));

/// The stand-ins `preset`'s sample parts play, `(stem, file)`. The library
/// test checks that every sample a preset names has one.
fn stand_ins(preset: &FactoryPreset) -> Vec<(&'static str, &'static [u8])> {
    let Ok(doc) = instrument_doc::load_in(preset.text, None) else {
        return Vec::new();
    };
    STAND_INS
        .iter()
        .copied()
        .filter(|(stem, _)| doc.parts().any(|p| p.sample.as_deref() == Some(*stem)))
        .collect()
}

/// Copies the stand-ins `preset` plays into the `sfx/` folder of the
/// project at `project`, leaving a file already there alone: that one may
/// be the author's recording. Returns the files it wrote.
pub(crate) fn copy_stand_ins(
    preset: &FactoryPreset,
    project: &Path,
) -> Result<Vec<String>, String> {
    let mut written = Vec::new();
    for (stem, bytes) in stand_ins(preset) {
        let file = crate::sample::file_of(stem);
        if write_new(&project.join(&file), bytes).map_err(|e| format!("can't save {file}: {e}"))? {
            written.push(file);
        }
    }
    Ok(written)
}

/// Writes `bytes` to a new file at `path`, making its folder; whether it
/// did (`false`: something is there already). A write that fails partway
/// leaves no file, which a later copy would take for the author's.
pub(super) fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<bool> {
    use std::io::{ErrorKind, Write};
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut file = match std::fs::File::create_new(path) {
        Err(e) if e.kind() == ErrorKind::AlreadyExists => return Ok(false),
        file => file?,
    };
    if let Err(e) = file.write_all(bytes) {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(e);
    }
    Ok(true)
}

/// The category `name`'s prefix names.
fn category_of(name: &str) -> Option<Category> {
    CATEGORIES.iter().copied().find(|c| {
        name.strip_prefix(c.prefix)
            .is_some_and(|rest| rest.starts_with('_'))
    })
}

/// Every factory preset, grouped by category in [`CATEGORIES`] order and
/// by name within one; presets of no known category come last.
pub(crate) fn library() -> &'static [FactoryPreset] {
    static LIBRARY: std::sync::OnceLock<Vec<FactoryPreset>> = std::sync::OnceLock::new();
    LIBRARY.get_or_init(|| sorted(EMBEDDED))
}

/// `files` (`(name, text)`) as presets, in [`library`] order.
fn sorted(files: &[(&'static str, &'static str)]) -> Vec<FactoryPreset> {
    let mut presets: Vec<FactoryPreset> = files
        .iter()
        .map(|&(name, text)| FactoryPreset {
            category: category_of(name),
            name,
            text,
        })
        .collect();
    let rank = |p: &FactoryPreset| {
        p.category
            .and_then(|c| CATEGORIES.iter().position(|k| *k == c))
            .unwrap_or(CATEGORIES.len())
    };
    presets.sort_by(|a, b| rank(a).cmp(&rank(b)).then(a.name.cmp(b.name)));
    presets
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plaits::Model;
    use crate::sample::{SampleId, SampleName, bank::sample_of};
    use crate::tools::instrument_doc::InstrumentDoc;
    use crate::tools::measure::{
        C4_HZ, LOUDNESS_TOLERANCE_DB, Measurement, TUNING_NOTES, cents, db, measure_with,
    };

    /// How far a pitched preset may play from the note, in cents.
    const TUNING_CENTS: f32 = 10.0;
    /// How many presets each model must appear in, counting either part,
    /// so that every model has examples of it in use.
    const MODEL_USES: usize = 2;
    /// Below this RMS a preset is silent, in dBFS.
    const SILENT_DB: f32 = -60.0;
    /// Categories whose presets don't follow the note: the kit pieces. A
    /// preset there still has to sound, not clip and sit at its category's
    /// loudness; only the tuning check skips it.
    const UNPITCHED: [&str; 1] = ["drums"];
    /// Sound effects that leave the note on purpose (a slide, a run of
    /// notes, a clash), so the tuning check skips them (the other checks
    /// still apply); every other FX preset that plays a pitch is checked
    /// like an instrument. One more plays its note, but too briefly to read
    /// a low pitch from. (Those that pin a part to a fixed pitch, such as
    /// the hit and the explosions, are skipped already.)
    const PITCH_MOVES: [(&str, &str); 29] = [
        ("fx_alarm", "two notes, back and forth"),
        ("fx_bounce", "falls onto its note and wobbles around it"),
        ("fx_bubble", "two chirps, each sliding up"),
        ("fx_cancel", "two notes, down a fourth"),
        ("fx_charge", "climbs for as long as it holds"),
        ("fx_clang", "inharmonic partials: struck metal"),
        (
            "fx_coin",
            "a second part a fourth up, 60 ms late: two notes",
        ),
        ("fx_confirm", "two notes, up a fifth"),
        ("fx_double_jump", "a step up, sliding an octave on top"),
        ("fx_enemy_defeat", "falls 28 semitones into a noise"),
        ("fx_error", "two parts a semitone apart, to clash"),
        ("fx_extra_life", "a run of notes"),
        ("fx_freeze", "inharmonic partials, sliding up"),
        ("fx_game_over", "a run of notes down"),
        ("fx_gem", "an arpeggio up to its note"),
        ("fx_heal", "an arpeggio up to its note"),
        ("fx_hurt", "falls 16 semitones, shaking"),
        ("fx_jump", "slides an octave up over its note"),
        ("fx_laser", "falls 30 semitones over its note"),
        ("fx_level_up", "an arpeggio up to a chord"),
        (
            "fx_notify",
            "a second part a fifth up, 120 ms late: two notes",
        ),
        ("fx_powerdown", "falls two octaves, wobbling"),
        ("fx_powerup", "a tritone up, sliding an octave and trilling"),
        ("fx_secret", "a run of notes"),
        ("fx_shoot", "falls two octaves over its note"),
        ("fx_spell", "slides an octave up in fast ramps"),
        ("fx_teleport", "climbs 30 semitones, wobbling"),
        (
            "fx_text",
            "30 ms long: under two cycles of the lowest notes",
        ),
        ("fx_zap", "jumps around its note, as a spark does"),
    ];
    /// Presets of sparse clicks over near silence: their RMS reads the gaps,
    /// so it can sit far below the category's median while the clicks are as
    /// loud as they can be without clipping. The loudness check lets these
    /// read quieter, never louder.
    const SPARSE: [&str; 1] = ["fx_fire"];
    /// Models that play no single pitch: a chord, a swarm of detuned
    /// grains, noise, or the noisy kit pieces. A preset all of whose parts
    /// play one of these has no note to be in tune with: the pitch reader
    /// hears a chord's common root an octave or more down, or nothing. One
    /// pitched part puts the preset back under the tuning check (a swarm
    /// over a VA part is checked), so the exemption covers only what can't
    /// be read; the loudness and clipping checks still apply.
    const NO_SINGLE_PITCH: [Model; 6] = [
        Model::Chords,
        Model::Swarm,
        Model::FilteredNoise,
        Model::Particle,
        Model::Snare,
        Model::HiHat,
    ];

    /// `preset` read by the instrument editor's own reader, as a project
    /// opens it. A factory preset links no word file: a copy must read the
    /// same in any project.
    fn read(preset: &FactoryPreset) -> InstrumentDoc {
        instrument_doc::load_in(preset.text, None)
            .unwrap_or_else(|e| panic!("{}: the editor can't read it: {e}", preset.name))
    }

    /// The samples `doc`'s parts play, each its stand-in.
    fn samples(preset: &FactoryPreset, doc: &InstrumentDoc) -> Vec<(SampleName, SampleId)> {
        let stand_ins = stand_ins(preset);
        doc.parts()
            .filter_map(|p| p.sample.as_deref())
            .map(|stem| {
                let (_, bytes) = stand_ins
                    .iter()
                    .find(|(s, _)| *s == stem)
                    .unwrap_or_else(|| panic!("{}: no stand-in for {stem}", preset.name));
                let id = sample_of(Some(bytes.to_vec())).unwrap();
                (SampleName::intern(stem).unwrap(), id)
            })
            .collect()
    }

    /// Whether the tuning check applies: not a drum ([`UNPITCHED`]) or a
    /// sound effect whose pitch moves ([`PITCH_MOVES`]), no part pinned to
    /// a fixed pitch, and some part playing a single pitch
    /// ([`NO_SINGLE_PITCH`]).
    fn pitched(preset: &FactoryPreset, doc: &InstrumentDoc) -> bool {
        let pinned = doc.parts().any(|p| p.pin.is_some());
        let unpitched = doc.parts().all(|p| NO_SINGLE_PITCH.contains(&p.model));
        let category = preset.category.map_or("", |c| c.prefix);
        let moves = PITCH_MOVES.iter().any(|(name, _)| *name == preset.name);
        !pinned && !unpitched && !moves && !UNPITCHED.contains(&category)
    }

    /// One preset as the library test hears it.
    struct Heard {
        preset: &'static FactoryPreset,
        /// Played at middle C.
        at_c4: Measurement,
        /// For a pitched preset, the pitch read at each of
        /// [`TUNING_NOTES`]; empty for the rest.
        tuning: Vec<(&'static str, f32, Option<f32>)>,
        /// The model each of its parts plays, but for a sample part.
        models: Vec<Model>,
    }

    /// Every preset, read and measured, one thread each.
    fn heard() -> Vec<Heard> {
        std::thread::scope(|s| {
            let handles: Vec<_> = library()
                .iter()
                .map(|preset| {
                    s.spawn(move || {
                        let doc = read(preset);
                        let samples = samples(preset, &doc);
                        let measure = |hz| measure_with(&doc, hz, &samples);
                        let tuning = if pitched(preset, &doc) {
                            TUNING_NOTES
                                .iter()
                                .map(|&(note, hz)| (note, hz, measure(hz).pitch_hz))
                                .collect()
                        } else {
                            Vec::new()
                        };
                        let models = doc
                            .parts()
                            .filter(|p| p.sample.is_none())
                            .map(|p| p.model)
                            .collect();
                        Heard {
                            preset,
                            at_c4: measure(C4_HZ),
                            tuning,
                            models,
                        }
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        })
    }

    /// The median of `values`.
    fn median(mut values: Vec<f32>) -> f32 {
        values.sort_by(f32::total_cmp);
        let n = values.len();
        if n % 2 == 1 {
            values[n / 2]
        } else {
            (values[n / 2 - 1] + values[n / 2]) / 2.0
        }
    }

    /// The library test: every factory preset, read by the editor's
    /// reader and rendered headless, sounds without clipping, plays in
    /// tune if pitched, sits near its category's loudness, and names a
    /// known category. Lists every failure at once.
    #[test]
    fn every_factory_preset_sounds_in_tune_and_level_with_its_category() {
        let heard = heard();
        assert!(!heard.is_empty(), "the library is empty");
        let mut failures = Vec::new();
        for Heard {
            preset,
            at_c4: m,
            tuning,
            ..
        } in &heard
        {
            let name = preset.name;
            let Some(category) = preset.category else {
                failures.push(format!(
                    "{name}: no known category prefix (one of {})",
                    CATEGORIES.map(|c| c.prefix).join(", ")
                ));
                continue;
            };
            if db(m.rms) < SILENT_DB {
                failures.push(format!("{name}: silent ({:.1} dBFS RMS)", db(m.rms)));
            }
            if m.peak >= 1.0 {
                failures.push(format!("{name}: clips (peak {:+.1} dBFS)", db(m.peak)));
            }
            let median = median(
                heard
                    .iter()
                    .filter(|h| h.preset.category == Some(category))
                    .map(|h| db(h.at_c4.rms))
                    .collect(),
            );
            let off = db(m.rms) - median;
            let quiet_is_fine = off < 0.0 && SPARSE.contains(&name);
            if off.abs() > LOUDNESS_TOLERANCE_DB && !quiet_is_fine {
                failures.push(format!(
                    "{name}: {off:+.1} dB from the {} median ({median:.1} dBFS RMS)",
                    category.label
                ));
            }
            for &(note, hz, pitch) in tuning {
                match pitch {
                    Some(got) if cents(got, hz).abs() <= TUNING_CENTS => {}
                    Some(got) => failures.push(format!(
                        "{name}: plays {:+.0} cents off at {note}",
                        cents(got, hz)
                    )),
                    None => failures.push(format!("{name}: no steady pitch at {note}")),
                }
            }
        }
        for &model in Model::ALL {
            let users: Vec<&str> = heard
                .iter()
                .filter(|h| h.models.contains(&model))
                .map(|h| h.preset.name)
                .collect();
            if users.len() < MODEL_USES {
                failures.push(format!(
                    "{}: in {} preset(s) ({}), wants at least {MODEL_USES}",
                    model.lua_name(),
                    users.len(),
                    users.join(", ")
                ));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn presets_are_grouped_by_category_in_table_order_then_by_name() {
        let names: Vec<&str> = sorted(&[
            ("voice_choir", ""),
            ("fx_laser", ""),
            ("bass_sub", ""),
            ("drumsy_kick", ""),
            ("fx_coin", ""),
            ("drums_kick", ""),
        ])
        .iter()
        .map(|p| p.name)
        .collect();
        assert_eq!(
            names,
            [
                "drums_kick",
                "bass_sub",
                "fx_coin",
                "fx_laser",
                "voice_choir",
                "drumsy_kick"
            ],
            "a name of no known category comes last"
        );
    }

    #[test]
    fn a_presets_category_is_the_prefix_before_its_first_underscore() {
        let label = |name| category_of(name).map(|c| c.label);
        assert_eq!(label("pad_warm"), Some("pad/strings"));
        assert_eq!(label("orch_timpani"), Some("orchestral"));
        assert_eq!(label("fx_coin"), Some("FX"));
        assert_eq!(label("fxcoin"), None);
        assert_eq!(label("coin"), None);
    }

    #[test]
    fn the_library_holds_the_example_games_instrument_files() {
        let coin = library()
            .iter()
            .find(|p| p.name == "fx_coin")
            .expect("fx_coin is a factory preset");
        assert_eq!(coin.category.map(|c| c.label), Some("FX"));
        assert_eq!(
            coin.text,
            std::fs::read_to_string("examples/presets/instruments/fx_coin.lua").unwrap()
        );
    }

    fn preset(name: &str) -> &'static FactoryPreset {
        library().iter().find(|p| p.name == name).unwrap()
    }

    #[test]
    fn a_sample_presets_stand_in_is_copied_and_one_of_models_copies_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let copy = |name| copy_stand_ins(preset(name), dir.path()).unwrap();
        assert!(copy("drums_hat_open").is_empty());
        assert!(!dir.path().join("sfx").exists());
        assert_eq!(copy("drums_sampled_hat"), ["sfx/hat.wav"]);
        assert!(sample_of(std::fs::read(dir.path().join("sfx/hat.wav")).ok()).is_ok());
        assert!(
            copy("drums_sampled_hat_open").is_empty(),
            "both hats play one file"
        );
    }

    #[test]
    fn a_recording_already_in_the_project_is_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sfx/crash.wav");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "a recording").unwrap();
        let written = copy_stand_ins(preset("drums_sampled_crash"), dir.path()).unwrap();
        assert!(written.is_empty());
        assert_eq!(std::fs::read(&path).unwrap(), b"a recording");
    }

    #[test]
    fn every_stand_in_is_played_by_a_preset() {
        for (stem, _) in STAND_INS {
            assert!(
                library()
                    .iter()
                    .any(|p| stand_ins(p).iter().any(|(s, _)| s == stem)),
                "{stem}.wav ships in every engine and no preset plays it"
            );
        }
    }
}
