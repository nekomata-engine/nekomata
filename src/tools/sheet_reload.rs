//! Live reload of the **sprite sheet** for the tools window. [`LiveSheet`]
//! owns the sheet's textures shared by every tab that shows the sheet:
//! the composed one and the **source image**. [`ReloadWatch`] is the pure
//! decision of when to (re)load them.

use crate::vfs::VirtualFs;
use sola_raylib::prelude::*;

/// Seconds between retries of a sheet that failed to load.
pub(super) const RETRY_SECS: f64 = 0.5;

/// Decides when to (re)load the sheet. Pure: the caller stats its files
/// (into a stamp `S`, such as their mtimes), asks [`Self::should_load`], tries the load, and reports back
/// with [`Self::loaded`] or [`Self::failed`].
///
/// A missing sheet (no stamp) is never loaded, so the old texture stays
/// up while an editor rewrites the file. A load that fails (a
/// half-written PNG) is retried every [`RETRY_SECS`] until one succeeds,
/// even if the stamp doesn't move again.
pub(super) struct ReloadWatch<S> {
    /// Stamp of the last load attempted.
    seen: Option<S>,
    /// Clock time of the next retry, after a failed load.
    retry_at: Option<f64>,
}

impl<S: PartialEq> ReloadWatch<S> {
    /// A watch for a sheet already loaded (or found missing) at `stamp`.
    pub fn new(stamp: Option<S>) -> Self {
        Self {
            seen: stamp,
            retry_at: None,
        }
    }

    /// Whether to try loading the sheet now, given its stamp on disk
    /// and the clock in seconds.
    pub fn should_load(&mut self, disk: Option<S>, now: f64) -> bool {
        if disk.is_none() {
            return false;
        }
        let retry_due = self.retry_at.is_some_and(|at| now >= at);
        if disk == self.seen && !retry_due {
            return false;
        }
        self.seen = disk;
        self.retry_at = None;
        true
    }

    /// The load just tried succeeded.
    pub fn loaded(&mut self) {
        self.retry_at = None;
    }

    /// The load just tried failed at clock time `now`.
    pub fn failed(&mut self, now: f64) {
        self.retry_at = Some(now + RETRY_SECS);
    }
}

/// The project's sprite sheet textures, reloaded when `sprites.png`, its
/// cell edits or `palette.png` change on disk. Tabs keep their zoom, pan
/// and selection across a reload: they only hear the new size, through
/// their `sheet_reloaded(w, h)`.
pub(super) struct LiveSheet {
    /// The composed sheet, and the source image it was composed from.
    textures: Option<(Texture2D, Texture2D)>,
    watch: ReloadWatch<crate::assets::SheetStamp>,
    /// The cell size the textures were composed at.
    sprite_size: i32,
}

impl LiveSheet {
    /// An empty sheet cut into `sprite_size` cells; the first
    /// [`Self::poll`] loads it.
    pub fn new(sprite_size: i32) -> Self {
        Self {
            textures: None,
            watch: ReloadWatch::new(None),
            sprite_size,
        }
    }

    /// The composed sprite sheet.
    pub fn texture(&self) -> Option<&Texture2D> {
        self.textures.as_ref().map(|(composed, _)| composed)
    }

    /// The source image, before the cell edits.
    pub fn source(&self) -> Option<&Texture2D> {
        self.textures.as_ref().map(|(_, source)| source)
    }

    /// Loads the sheet again on the next [`Self::poll`], whatever its
    /// files' mtimes say.
    pub fn reload_now(&mut self) {
        self.watch = ReloadWatch::new(None);
    }

    /// Loads the sheet if any of its files changed on disk. Returns its
    /// new size when this call swapped the textures. A failed load keeps
    /// the old textures and is retried.
    pub fn poll(
        &mut self,
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        vfs: &dyn VirtualFs,
    ) -> Option<(i32, i32)> {
        let now = rl.get_time();
        if !self.watch.should_load(crate::assets::sheet_stamp(vfs), now) {
            return None;
        }
        let loaded = crate::assets::SheetImages::read(vfs, self.sprite_size).and_then(
            |(sheet, warnings)| {
                for warning in warnings {
                    crate::msg::warn!("{warning}");
                }
                let composed = crate::assets::sheet_texture(rl, thread, &sheet.composed)?;
                let source = crate::assets::sheet_texture(rl, thread, &sheet.source)?;
                Some((composed, source))
            },
        );
        let Some(textures) = loaded else {
            self.watch.failed(now);
            return None;
        };
        self.watch.loaded();
        let size = (textures.0.width, textures.0.height);
        self.textures = Some(textures);
        Some(size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    fn at(secs: u64) -> Option<SystemTime> {
        Some(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
    }

    #[test]
    fn an_unchanged_mtime_does_not_reload() {
        let mut watch = ReloadWatch::new(at(10));
        assert!(!watch.should_load(at(10), 0.0));
        assert!(!watch.should_load(at(10), 5.0));
    }

    #[test]
    fn a_changed_mtime_reloads_once() {
        let mut watch = ReloadWatch::new(at(10));
        assert!(watch.should_load(at(11), 0.0));
        watch.loaded();
        assert!(!watch.should_load(at(11), 0.1));
    }

    #[test]
    fn a_missing_file_keeps_the_old_sheet_and_loads_when_it_returns() {
        // An editor that saves by delete-and-rewrite leaves the file
        // briefly missing: nothing to load, so the old texture stays.
        let mut watch = ReloadWatch::new(at(10));
        assert!(!watch.should_load(None, 0.0));
        assert!(!watch.should_load(None, 1.0));
        assert!(watch.should_load(at(12), 1.1));
    }

    #[test]
    fn a_failed_load_retries_after_a_pause_at_the_same_mtime() {
        // A half-written PNG fails to decode. The finished write can
        // land within the same mtime tick, so the watch retries
        // without waiting for the mtime to move, but not every frame.
        let mut watch = ReloadWatch::new(at(10));
        assert!(watch.should_load(at(11), 1.0));
        watch.failed(1.0);
        assert!(!watch.should_load(at(11), 1.1));
        assert!(watch.should_load(at(11), 1.0 + RETRY_SECS));
        watch.loaded();
        assert!(!watch.should_load(at(11), 10.0));
    }

    #[test]
    fn a_new_mtime_after_a_failed_load_loads_at_once() {
        let mut watch = ReloadWatch::new(at(10));
        assert!(watch.should_load(at(11), 1.0));
        watch.failed(1.0);
        assert!(watch.should_load(at(12), 1.05));
    }
}
