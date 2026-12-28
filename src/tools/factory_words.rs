//! Factory words (ADR 0022): the word files in the `examples/presets`
//! game's `words/` folder, their only copy, which the engine embeds at
//! build time (`build.rs` lists the folder). Each word comes in a male and
//! a female voice, `<word>_m` and `<word>_f`.
//!
//! The instrument editor's words picker lists [`WORDS`] and [`copy`]s the
//! picked one into the project, whose own it is from then on: a game never
//! links to a factory word.
//!
//! Adding a word is adding it to `scripts/gen_factory_words.py`, which makes
//! the files, to the example game's `Words` list in
//! `examples/presets/main.lua` (Lua can't list a folder; a session test
//! checks the two agree), and to the manual's list.

use super::factory_presets::write_new;
use std::path::Path;

/// The embedded word files, `(name, text)`, sorted by name.
pub(crate) const WORDS: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/factory_words.rs"));

/// Copies factory word `name` into the `words/` folder of the project at
/// `project`, leaving a file already there alone: that one may be the
/// author's recording. Whether it wrote one.
pub(crate) fn copy(name: &str, project: &Path) -> Result<bool, String> {
    let (_, text) = WORDS
        .iter()
        .find(|(n, _)| *n == name)
        .ok_or_else(|| format!("no factory word {name}"))?;
    let file = format!("words/{name}.lua");
    write_new(&project.join(&file), text.as_bytes()).map_err(|e| format!("can't save {file}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plaits::lpc_words::word_from_hex;
    use crate::tools::instrument_doc::word_file;

    #[test]
    fn a_copied_factory_word_reads_as_the_projects_own() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(copy("ready_m", dir.path()), Ok(true));
        let word = word_file(dir.path(), "ready_m").unwrap();
        assert_eq!(word.link.as_deref(), Some("ready_m"));
        assert!(word_from_hex(&word.hex).is_ok());
    }

    #[test]
    fn a_word_already_in_the_project_is_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("words/ready_m.lua");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "a recording").unwrap();
        assert_eq!(copy("ready_m", dir.path()), Ok(false));
        assert_eq!(std::fs::read(&path).unwrap(), b"a recording");
    }

    /// Every factory word is a word the engine speaks, in both voices.
    #[test]
    fn every_factory_word_reads_as_a_word_in_both_voices() {
        let dir = tempfile::tempdir().unwrap();
        for (name, _) in WORDS {
            copy(name, dir.path()).unwrap();
            let word = word_file(dir.path(), name).unwrap();
            word_from_hex(&word.hex).unwrap_or_else(|e| panic!("{name}: {e}"));
            let (word, voice) = name.rsplit_once('_').unwrap();
            let other = match voice {
                "m" => format!("{word}_f"),
                "f" => format!("{word}_m"),
                _ => panic!("{name} names no voice"),
            };
            assert!(WORDS.iter().any(|(n, _)| *n == other), "{other} is missing");
        }
        assert_eq!(WORDS.len(), 96, "48 words in two voices");
    }
}
