//! The patches an open pattern links, kept loaded and re-read when their
//! files change: a save in the patch editor or a hand edit. The pattern
//! editor swaps a reloaded patch into the playing preview, and marks a
//! patch that stopped loading (deleted, or not plain data) on its track
//! headers.

use crate::audio_engine::PatchOpts;
use crate::modulator::ModShape;
use crate::tools::patch_doc;
use std::collections::BTreeMap;
use std::path::Path;
use std::time::SystemTime;

/// What a patch file's metadata looked like when it was last read: a
/// change to either means it was written since.
type Stamp = Option<(SystemTime, u64)>;

struct Entry {
    stamp: Stamp,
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
            let stamp = std::fs::metadata(&path)
                .and_then(|m| Ok((m.modified()?, m.len())))
                .ok();
            let entry = match self.entries.remove(name) {
                Some(old) if old.stamp == stamp => old,
                _ => {
                    let loaded = read(&path);
                    if let Ok(opts) = loaded {
                        reloaded.push((name.to_string(), opts));
                    }
                    Entry { stamp, loaded }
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

    /// Whether the patch `name` sustains (its shape is ADSR), so a tie
    /// can hold it; `None` when it isn't loaded.
    pub fn sustains(&self, name: &str) -> Option<bool> {
        let opts = self.entries.get(name)?.loaded.as_ref().ok()?;
        Some(ModShape::from_i32(opts.shape.unwrap_or(0)) == ModShape::Adsr)
    }

    /// The volume the patch `name` plays at (1 when it sets none), or
    /// `None` when it isn't loaded.
    pub fn volume(&self, name: &str) -> Option<f32> {
        let opts = self.entries.get(name)?.loaded.as_ref().ok()?;
        Some(opts.volume.unwrap_or(1.0))
    }
}

fn read(path: &Path) -> Result<PatchOpts, String> {
    let text = std::fs::read_to_string(path).map_err(|_| "missing".to_string())?;
    patch_doc::load(&text)
        .map(|doc| doc.to_opts())
        .map_err(|r| format!("read-only: {r}"))
}
