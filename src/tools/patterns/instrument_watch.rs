//! The patches an open pattern links, kept loaded and re-read when their
//! files change, or a word file they link does: a save in the instrument
//! editor, a new `nekomata word`, or a hand edit. The pattern
//! editor swaps a reloaded patch into the playing preview, and marks a
//! patch that stopped loading (deleted, or not plain data) on its track
//! headers.

use crate::audio_engine::InstrumentOpts;
use crate::tools::editor_file::{Fingerprint, Links};
use crate::tools::instrument_doc;
use std::collections::BTreeMap;
use std::path::Path;

struct Entry {
    /// The file as last read: a change means it was written since.
    fingerprint: Fingerprint,
    /// The word files it links, as last read: a change re-reads it too.
    links: Links,
    /// The instrument, or why it doesn't load.
    loaded: Result<instrument_doc::InstrumentDoc, String>,
}

#[derive(Default)]
pub(super) struct InstrumentWatch {
    entries: BTreeMap<String, Entry>,
}

impl InstrumentWatch {
    /// Reads each patch in `names` from `dir` that's new to the watch or
    /// whose file changed since, and forgets the rest. Returns the ones
    /// that (re)loaded.
    pub fn refresh<'a>(
        &mut self,
        dir: &Path,
        names: impl IntoIterator<Item = &'a str>,
    ) -> Vec<(String, InstrumentOpts)> {
        let mut reloaded = Vec::new();
        let mut entries = BTreeMap::new();
        for name in names {
            if entries.contains_key(name) {
                continue;
            }
            let path = dir.join(format!("{name}.lua"));
            let fingerprint = Fingerprint::of(&path);
            let entry = match self.entries.remove(name) {
                Some(old) if old.fingerprint == fingerprint && !old.links.changed() => old,
                _ => {
                    let (loaded, links) = read(&path);
                    if let Ok(doc) = &loaded {
                        reloaded.push((name.to_string(), doc.to_opts()));
                    }
                    Entry {
                        fingerprint,
                        links,
                        loaded,
                    }
                }
            };
            entries.insert(name.to_string(), entry);
        }
        self.entries = entries;
        reloaded
    }

    /// Why the patch `name` doesn't load, or `None` when it does. A patch
    /// the watch hasn't read yet has no error.
    pub fn error(&self, name: &str) -> Option<&str> {
        self.entries
            .get(name)?
            .loaded
            .as_ref()
            .err()
            .map(String::as_str)
    }

    /// Whether the instrument `name` holds while its note does
    /// ([`InstrumentDoc::sustains`](instrument_doc::InstrumentDoc::sustains)), so a tie
    /// can hold it; `None` when it isn't loaded.
    pub fn sustains(&self, name: &str) -> Option<bool> {
        let doc = self.entries.get(name)?.loaded.as_ref().ok()?;
        Some(doc.sustains())
    }
}

/// The instrument file at `path`, or why it doesn't load, and the word
/// files it links in its project.
fn read(path: &Path) -> (Result<instrument_doc::InstrumentDoc, String>, Links) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return (Err("missing".to_string()), Links::default());
    };
    let project = path.parent().and_then(Path::parent);
    let loaded = instrument_doc::load_in(&text, project).map_err(|r| format!("read-only: {r}"));
    let links = Links::of(instrument_doc::linked_word_files(&text, project));
    (loaded, links)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    /// Two LPC words: a short saw `nekomata word` encoded, and one hand-
    /// packed unvoiced frame.
    const HELLO: &str = "a7e832cccd6cdffce6378707";
    const BYE: &str = "9a7c";

    /// Writes `words/hello.lua` holding `hex`, modified at `secs`.
    fn write_word(project: &Path, hex: &str, secs: u64) {
        let path = project.join("words/hello.lua");
        std::fs::write(&path, format!("return \"{hex}\"\n")).unwrap();
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
            .unwrap();
    }

    #[test]
    fn an_instrument_reloads_when_a_word_file_it_links_changes() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path();
        std::fs::create_dir_all(project.join("words")).unwrap();
        std::fs::create_dir_all(project.join("instruments")).unwrap();
        std::fs::write(
            project.join("instruments/talk.lua"),
            "return { model = synth.SPEECH, words = { require(\"words.hello\") } }",
        )
        .unwrap();
        write_word(project, HELLO, 1_000);
        let instruments = project.join("instruments");
        let mut watch = InstrumentWatch::default();
        let first = watch.refresh(&instruments, ["talk"]);
        assert_eq!(first.len(), 1);
        assert!(
            watch.refresh(&instruments, ["talk"]).is_empty(),
            "unchanged"
        );

        write_word(project, BYE, 2_000);
        let again = watch.refresh(&instruments, ["talk"]);
        assert_eq!(again.len(), 1, "the word file changed");
        let words = |opts: &InstrumentOpts| opts.parts[0].unwrap().words;
        assert_ne!(
            words(&again[0].1),
            words(&first[0].1),
            "it speaks the new word"
        );
    }
}
