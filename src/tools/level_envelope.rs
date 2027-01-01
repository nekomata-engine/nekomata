//! The conversion that gives every part of an instrument a `mods` list
//! with its **level envelope** first (ADR 0048), from the **short form** or
//! from a list without one there. Nothing sounds different. No drawing.
//!
//! - The short form becomes its level envelope and, when it slides, a
//!   pitch envelope. A part that sets no envelope because something else
//!   shapes its level gets the default one it plays ([`ModSpec::self_shaped`]).
//! - A list whose level envelope isn't first has it moved there; the other
//!   modulators keep their order. An LFO aimed at the level is no level
//!   envelope.
//! - A list with none gets one that is open while the note is held and
//!   fades as the part does without it ([`ModSpec::unshaped`]). When all
//!   its slots are taken there is no room for one, and the instrument stays
//!   as it is.
//!
//! `nekomata migrate` rewrites instrument files with it
//! ([`InstrumentDoc::list_modulators`]).

use super::instrument_doc::{InstrumentDoc, PartDoc};
use crate::modulator::{EnvSpec, ModDest, ModKind, ModShape, ModSlots, ModSpec};

/// How long the envelope of a part whose file sets the default one itself
/// holds, in ms: see [`from_short_form`].
const INAUDIBLE_HOLD_MS: f32 = 1.0;

impl InstrumentDoc {
    /// Gives every part a `mods` list with its level envelope first (see
    /// the module doc). Returns whether that changed anything, or why it
    /// can't be done, and then changes neither part.
    pub(crate) fn list_modulators(&mut self) -> Result<bool, String> {
        let mut converted = self.clone();
        let mut changed = converted.first.list_modulators();
        if let Some(second) = &mut converted.second {
            changed = changed
                .map_err(|why| format!("part 1: {why}"))
                .and_then(|first| {
                    let second = second.list_modulators();
                    Ok(second.map_err(|why| format!("part 2: {why}"))? || first)
                });
        }
        if changed == Ok(true) {
            *self = converted;
        }
        changed
    }
}

impl PartDoc {
    /// [`InstrumentDoc::list_modulators`] for this part alone.
    pub(crate) fn list_modulators(&mut self) -> Result<bool, String> {
        let mods = match &self.mods {
            Some(mods) if mods.iter().next().is_some_and(ModSpec::is_level_envelope) => {
                return Ok(false);
            }
            Some(mods) => level_envelope_first(mods)?,
            None => from_short_form(self),
        };
        self.set_mods(mods);
        Ok(true)
    }
}

/// `mods` with its first level envelope in slot 1, or an open one there
/// when it has none.
fn level_envelope_first(mods: &ModSlots) -> Result<ModSlots, String> {
    let mut rest: Vec<ModSpec> = mods.iter().copied().collect();
    let level = match rest.iter().position(ModSpec::is_level_envelope) {
        Some(at) => rest.remove(at),
        None => ModSpec::unshaped(),
    };
    let mut listed = ModSlots::default();
    for m in std::iter::once(level).chain(rest) {
        if !listed.push(m) {
            return Err(
                "its four modulators leave no slot for a level envelope; remove one, or \
                 aim an envelope at synth.LEVEL"
                    .into(),
            );
        }
    }
    Ok(listed)
}

/// The modulators `part`'s short form plays as.
fn from_short_form(part: &PartDoc) -> ModSlots {
    let mut listed = ModSlots::default();
    for mut m in part.flat_mods().iter().copied() {
        // In a list, the default envelope closes its model's gate after a
        // second, where one the file sets itself follows the note. A hold
        // at full level keeps them apart, and isn't heard.
        let set_by_file = m == ModSpec::self_shaped() && !part.plays_default_envelope();
        if let ModKind::Envelope { shape, env } = &mut m.kind {
            if set_by_file {
                env.hold_ms = INAUDIBLE_HOLD_MS;
            }
            // What the contour doesn't use, as the reader fills it in: a
            // file doesn't write it.
            if *shape != ModShape::Adsr {
                env.sustain = EnvSpec::default_ahd().sustain;
                if m.dest != ModDest::Level {
                    env.release_ms = EnvSpec::default_ahd().release_ms;
                }
            }
        }
        listed.push(m);
    }
    listed
}

#[cfg(test)]
mod tests {
    use super::super::bounce::load_samples;
    use super::super::instrument_doc::{InstrumentDoc, load, load_in, save};
    use crate::audio_engine::{AudioEngine, Bus, Instrument, InstrumentOpts};
    use crate::synth::SAMPLE_RATE;
    use std::path::{Path, PathBuf};

    /// `text`'s document with its modulators listed, and whether that
    /// changed it.
    fn listed(text: &str) -> (InstrumentDoc, bool) {
        let mut doc = load(text).unwrap_or_else(|e| panic!("{text}: {e}"));
        let changed = doc
            .list_modulators()
            .unwrap_or_else(|e| panic!("{text}: {e}"));
        (doc, changed)
    }

    /// The `mods` entries of `text` with its modulators listed, a part
    /// after the other, as its file writes them.
    fn mods(text: &str) -> Vec<String> {
        let saved = save(&listed(text).0);
        let entries = saved.lines().map(str::trim);
        entries
            .filter(|l| l.starts_with("{ "))
            .map(|l| l.trim_end_matches(',').to_string())
            .collect()
    }

    #[test]
    fn a_short_form_envelope_and_slide_become_a_level_and_a_pitch_envelope() {
        assert_eq!(
            mods(
                "return { model = synth.VA, shape = synth.DRUM, attack = 2, hold = 10, \
                 decay = 90, slide = -7, slide_ms = 60 }"
            ),
            [
                "{ shape = synth.DRUM, dest = synth.LEVEL, amount = 1, attack = 2, hold = 10, \
                 decay = 90 }",
                "{ shape = synth.AHD, dest = synth.PITCH, amount = -7, attack = 60, \
                 hold = synth.FOREVER, decay = 0 }",
            ]
        );
    }

    const DEFAULT: &str = "{ shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, \
                           decay = 0, sustain = 1, release = 1000 }";
    const OPEN: &str = "{ shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, \
                        decay = 0, sustain = 1, release = 5 }";
    const VIBRATO: &str = "{ lfo = synth.LFO_SINE, rate = 5, dest = synth.PITCH, amount = 0.3 }";
    const TREMOLO: &str = "{ lfo = synth.LFO_SINE, rate = 9, dest = synth.LEVEL, amount = 0.4 }";
    const WAH: &str = "{ shape = synth.AHD, dest = synth.TIMBRE, amount = 0.4, attack = 50, \
                       hold = 0, decay = 200 }";
    const PLUCK: &str = "{ shape = synth.DRUM, dest = synth.LEVEL, amount = 1, attack = 1, \
                         hold = 0, decay = 400 }";

    /// A part's text of `source` with `list` as its `mods`.
    fn with_mods(source: &str, list: &[&str]) -> String {
        format!("return {{ {source}, mods = {{ {} }} }}", list.join(", "))
    }

    #[test]
    fn a_part_something_else_shapes_gets_the_default_envelope_it_plays_written_out() {
        for source in [
            "model = synth.BASS_DRUM",
            "model = synth.VA, low_pass_gate = true",
            "sample = \"kick\"",
        ] {
            assert_eq!(mods(&format!("return {{ {source} }}")), [DEFAULT]);
        }
        assert_eq!(
            mods("return { model = synth.STRING, slide = 2, slide_ms = 30 }"),
            [
                DEFAULT,
                "{ shape = synth.AHD, dest = synth.PITCH, amount = 2, attack = 30, \
                 hold = synth.FOREVER, decay = 0 }"
            ]
        );
    }

    #[test]
    fn a_list_without_a_level_envelope_gets_an_open_one_before_its_modulators() {
        assert_eq!(
            mods(&with_mods("model = synth.VA", &[VIBRATO, WAH])),
            [OPEN, VIBRATO, WAH]
        );
        // An LFO on the level is no level envelope.
        assert_eq!(
            mods(&with_mods("model = synth.SIX_OP", &[TREMOLO])),
            [OPEN, TREMOLO]
        );
        assert_eq!(mods("return { model = synth.VA, mods = {} }"), [OPEN]);
    }

    #[test]
    fn a_level_envelope_moves_to_the_first_slot_past_the_others_in_order() {
        assert_eq!(
            mods(&with_mods(
                "model = synth.VA",
                &[TREMOLO, VIBRATO, PLUCK, WAH]
            )),
            [PLUCK, TREMOLO, VIBRATO, WAH]
        );
    }

    #[test]
    fn a_full_list_without_a_level_envelope_changes_neither_part_and_says_why() {
        let full = [VIBRATO, WAH, TREMOLO, VIBRATO].join(", ");
        let text = format!(
            "return {{ parts = {{ {{ model = synth.VA, decay = 90 }}, \
             {{ model = synth.VA, mods = {{ {full} }} }} }} }}"
        );
        let mut doc = load(&text).unwrap();
        let before = doc.clone();
        let why = doc.list_modulators().unwrap_err();
        assert!(
            why.contains("part 2") && why.contains("level envelope"),
            "{why}"
        );
        assert_eq!(doc, before);
    }

    #[test]
    fn both_parts_are_converted() {
        assert_eq!(
            mods(&format!(
                "return {{ parts = {{ {{ model = synth.SNARE }}, \
                 {{ model = synth.VA, mods = {{ {WAH} }} }} }} }}"
            )),
            [DEFAULT, OPEN, WAH]
        );
    }

    /// Cases for the rules above, and for what a file can hold that the
    /// editor never wrote.
    fn made_up() -> Vec<String> {
        let full_level = "{ shape = synth.ADSR, dest = synth.LEVEL, amount = 0.5, attack = 30, \
                          decay = 50, sustain = 0.5, release = 200 }";
        let mut texts: Vec<String> = [
            "model = synth.VA",
            "model = synth.VA, shape = synth.AHD, hold = 50, decay = 900, release = 400",
            "model = synth.VA, shape = synth.ADSR, sustain = 0.4, release = 300, slide = 12, \
             slide_ms = 500",
            "model = synth.VA, decay = 900, slide = -12",
            "model = synth.VA, decay = 900, slide = -12, slide_ms = 0",
            "model = synth.BASS_DRUM, freq = 55",
            "model = synth.STRING, slide = 3, freq = 110, morph = 1",
            "model = synth.VA, low_pass_gate = true, gate_decay = 0.9",
            "model = synth.SIX_OP, dx7 = \"brass\"",
            // The default envelope set by hand: it follows the note.
            "model = synth.SIX_OP, dx7 = \"brass\", shape = synth.ADSR, attack = 0, decay = 0, \
             release = 1000",
            "parts = { { model = synth.VA, pan = 0.333 } }",
            "parts = { { model = synth.SNARE }, { model = synth.VA, delay = 40, slide = 5 } }",
        ]
        .map(|fields| format!("return {{ {fields} }}"))
        .into();
        for list in [
            &[][..],
            &[VIBRATO, WAH],
            &[TREMOLO],
            &[VIBRATO, PLUCK, WAH],
            &[WAH, full_level],
            &[
                TREMOLO,
                "{ shape = synth.DRUM, decay = 700, release = 250 }",
            ],
        ] {
            for source in ["model = synth.VA", "model = synth.SIX_OP, dx7 = \"brass\""] {
                texts.push(with_mods(source, list));
            }
        }
        texts
    }

    #[test]
    fn a_converted_instrument_reads_back_as_it_is_and_needs_no_conversion() {
        for text in made_up() {
            let (doc, _) = listed(&text);
            let saved = save(&doc);
            assert_eq!(load(&saved).unwrap(), doc, "{saved}");
            let (again, changed) = listed(&saved);
            assert!(!changed && again == doc, "{saved}");
        }
    }

    /// The instrument `text` plays in a game whose project is `dir`, read
    /// by the real `synth.sfx` reader.
    fn played(text: &str, dir: &Path) -> Instrument {
        let lua = mlua::Lua::new();
        crate::api::setup_api_lua55(&lua);
        let dir = dir.to_path_buf();
        let require = lua.create_function(move |lua, module: String| {
            let file = dir.join(format!("{}.lua", module.replace('.', "/")));
            let text = std::fs::read_to_string(file)?;
            lua.load(text).eval::<mlua::Value>()
        });
        lua.globals().set("require", require.unwrap()).unwrap();
        let table: mlua::Table = lua.load(text).eval().unwrap();
        InstrumentOpts::from_lua_table(&table)
            .unwrap()
            .resolve(1, Bus::Sfx)
    }

    /// How far two samples of one sound may be apart (-120 dB): with three
    /// level modulators, the order they multiply in moves the last bit.
    const ROUNDING: f32 = 1e-6;

    /// Asserts that the instrument `text` of the project `dir` sounds the
    /// same once converted: held past the second a struck model's gate
    /// lasts, and released.
    fn assert_sounds_the_same(text: &str, dir: &Path, what: &str) {
        let mut doc = load_in(text, Some(dir)).unwrap_or_else(|e| panic!("{what}: {e}"));
        doc.list_modulators()
            .unwrap_or_else(|e| panic!("{what}: {e}"));
        let samples = load_samples(&dir.join("sfx"), &doc).unwrap();
        let (before, after) = (played(text, dir), played(&save(&doc), dir));
        let ms = |ms: usize| SAMPLE_RATE as usize * ms / 1000;
        for (held, frames) in [(ms(1500), ms(1500)), (ms(150), ms(700))] {
            let render = |i| AudioEngine::render_samples_for_test(i, &samples, held, frames);
            let (a, b) = (render(before), render(after));
            let differs = a.iter().zip(&b).position(|(a, b)| (a - b).abs() > ROUNDING);
            assert_eq!(differs, None, "{what} held {held} frames");
        }
    }

    #[test]
    fn made_up_instruments_sound_the_same_converted() {
        for text in made_up() {
            assert_sounds_the_same(&text, Path::new("."), &text);
        }
    }

    /// The instrument files in the repo's `instruments/` folders under
    /// `dir`, but for the community games kept in their own repositories.
    fn instrument_files(dir: &Path, out: &mut Vec<PathBuf>) {
        for path in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
            if path.is_dir() {
                if !path.ends_with("source") && !path.ends_with("node_modules") {
                    instrument_files(&path, out);
                }
            } else if dir.ends_with("instruments") && path.extension().is_some_and(|x| x == "lua") {
                out.push(path);
            }
        }
    }

    #[test]
    fn every_instrument_file_in_the_repo_sounds_the_same_converted() {
        let mut files = Vec::new();
        for root in ["examples", "site/community", "tests"] {
            instrument_files(Path::new(root), &mut files);
        }
        assert!(files.len() > 200, "found {}", files.len());
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        std::thread::scope(|scope| {
            for files in files.chunks(files.len().div_ceil(threads)) {
                scope.spawn(move || {
                    for file in files {
                        let text = std::fs::read_to_string(file).unwrap();
                        let project = file.parent().unwrap().parent().unwrap();
                        assert_sounds_the_same(&text, project, &file.display().to_string());
                    }
                });
            }
        });
    }
}
