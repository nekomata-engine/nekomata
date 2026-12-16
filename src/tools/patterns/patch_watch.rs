//! The patches an open pattern links, kept loaded and re-read when their
//! files change: a save in the patch editor or a hand edit. The pattern
//! editor swaps a reloaded patch into the playing preview, and marks a
//! patch that stopped loading (deleted, or not plain data) on its track
//! headers.

use crate::audio_engine::PatchOpts;
use crate::modulator::ModShape;
use crate::tools::editor_file::Fingerprint;
use crate::tools::patch_doc;
use std::collections::BTreeMap;
use std::path::Path;

struct Entry {
    /// The file as last read: a change means it was written since.
    fingerprint: Fingerprint,
    /// The patch, or why it doesn't load.
    loaded: Result<PatchOpts, String>,
}

#[derive(Default)]
pub(super) struct PatchWatch {
    entries: BTreeMap<String, Entry>,
}

impl PatchWatch {
    /// Reads each patch in `names` from `dir` that's new to the watch or
    /// whose file changed since, and forgets the rest. Returns the ones
    /// that (re)loaded.
    pub fn refresh<'a>(
        &mut self,
        dir: &Path,
        names: impl IntoIterator<Item = &'a str>,
    ) -> Vec<(String, PatchOpts)> {
        let mut reloaded = Vec::new();
        let mut entries = BTreeMap::new();
        for name in names {
            if entries.contains_key(name) {
                continue;
            }
            let path = dir.join(format!("{name}.lua"));
            let fingerprint = Fingerprint::of(&path);
            let entry = match self.entries.remove(name) {
                Some(old) if old.fingerprint == fingerprint => old,
                _ => {
                    let loaded = read(&path);
                    if let Ok(opts) = loaded {
                        reloaded.push((name.to_string(), opts));
                    }
                    Entry {
                        fingerprint,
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

    /// Whether the patch `name` sustains (a part's shape is ADSR), so a tie
    /// can hold it; `None` when it isn't loaded.
    pub fn sustains(&self, name: &str) -> Option<bool> {
        let opts = self.entries.get(name)?.loaded.as_ref().ok()?;
        Some(
            opts.parts
                .iter()
                .flatten()
                .any(|p| ModShape::from_i32(p.shape.unwrap_or(0)) == ModShape::Adsr),
        )
    }
}

fn read(path: &Path) -> Result<PatchOpts, String> {
    let text = std::fs::read_to_string(path).map_err(|_| "missing".to_string())?;
    patch_doc::load(&text)
        .map(|doc| doc.to_opts())
        .map_err(|r| format!("read-only: {r}"))
}
