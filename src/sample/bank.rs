//! A game's **samples**: every `.wav` file under its `sfx/` folder, read
//! when the game builds and again on **live reload**, and handed to the
//! mixer's [`SampleSlots`](super::SampleSlots). An instrument is checked
//! against the bank when the game plays or compiles it, so a part naming
//! a missing or unreadable file fails there, naming the file.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::time::SystemTime;

#[cfg(desktop)]
use super::{SampleData, get};
use super::{SampleId, SampleName, file_of, register, wav};
use crate::audio_engine::{AudioEngine, InstrumentOpts};
use crate::vfs::VirtualFs;

/// A game's samples, shared by the session and the `synth` and `song`
/// bindings.
pub(crate) type SharedSamples = Rc<RefCell<SampleBank>>;

/// The samples of a project, by file stem, and the mixer that plays them.
pub(crate) struct SampleBank {
    mixer: &'static AudioEngine,
    /// Each file under `sfx/`: its sample, or why it can't be one.
    files: BTreeMap<String, Result<SampleId, String>>,
    /// Each file's mtime when last read, for live reload.
    manifest: HashMap<String, SystemTime>,
}

impl SampleBank {
    /// No samples yet, handing them to `mixer` once loaded.
    pub(crate) fn shared(mixer: &'static AudioEngine) -> SharedSamples {
        Rc::new(RefCell::new(Self {
            mixer,
            files: BTreeMap::new(),
            manifest: HashMap::new(),
        }))
    }

    /// [`SampleBank::shared`] on a mixer of its own that nothing renders:
    /// for a link with no audio device behind it (tests, `nekomata
    /// check`), so its instruments are still checked.
    #[cfg(desktop)]
    pub(crate) fn headless() -> SharedSamples {
        Self::shared(Box::leak(Box::new(AudioEngine::new())))
    }

    /// Reads every sample of the project behind `vfs`, in place of those
    /// read before, and hands them to the mixer.
    pub(crate) fn load(&mut self, vfs: &dyn VirtualFs) {
        let stems = vfs.sfx_stems();
        let gone: Vec<String> = self
            .files
            .keys()
            .filter(|stem| !stems.contains(stem))
            .cloned()
            .collect();
        for stem in gone {
            self.forget(&stem);
        }
        for stem in stems {
            self.read(vfs, &stem);
        }
        self.manifest = vfs.sfx_manifest();
    }

    /// **Live reload**: reads again every sample saved since it was read,
    /// picks up files added and drops those removed. Voices started from
    /// now on play the new files; those playing finish on the old ones.
    /// Returns the files that changed. A VFS without mtimes (a **bundle**)
    /// never changes.
    pub(crate) fn reload_if_changed(&mut self, vfs: &dyn VirtualFs) -> Vec<String> {
        let manifest = vfs.sfx_manifest();
        if manifest == self.manifest {
            return Vec::new();
        }
        let mut changed = Vec::new();
        let gone: Vec<String> = self
            .manifest
            .keys()
            .filter(|stem| !manifest.contains_key(*stem))
            .cloned()
            .collect();
        for stem in gone {
            self.forget(&stem);
            changed.push(file_of(&stem));
        }
        for (stem, mtime) in &manifest {
            if self.manifest.get(stem) != Some(mtime) {
                self.read(vfs, stem);
                changed.push(file_of(stem));
            }
        }
        self.manifest = manifest;
        changed.sort();
        changed
    }

    /// Checks that every sample part of `instrument` names a file the
    /// project holds and can play; the error names the file.
    pub(crate) fn check(&self, instrument: &InstrumentOpts) -> Result<(), String> {
        for name in instrument.parts.iter().flatten().filter_map(|p| p.sample) {
            let stem = name.stem();
            match self.files.get(stem) {
                Some(Ok(_)) => {}
                Some(Err(why)) => {
                    return Err(format!("sample \"{stem}\": {} {why}", name.file()));
                }
                None => {
                    return Err(format!("sample \"{stem}\": there is no {}", name.file()));
                }
            }
        }
        Ok(())
    }

    /// Reads the sample `stem` and hands it to the mixer; one that can't
    /// be read hands over none, and [`SampleBank::check`] says why.
    fn read(&mut self, vfs: &dyn VirtualFs, stem: &str) {
        let sample = vfs
            .read_sfx(stem)
            .ok_or_else(|| "could not be read".to_string())
            .and_then(wav::read)
            .and_then(register);
        if let Ok(name) = SampleName::intern(stem) {
            self.mixer.set_sample(name, sample.as_ref().ok().copied());
        }
        self.files.insert(stem.to_string(), sample);
    }

    /// Every file under `sfx/` by stem, sorted, with its audio or why it
    /// can't be a sample: what the instrument editor lists and draws.
    #[cfg(desktop)]
    pub(crate) fn files(&self) -> impl Iterator<Item = (&str, Result<&'static SampleData, &str>)> {
        self.files.iter().map(|(stem, sample)| {
            let data = match sample {
                Ok(id) => get(*id).ok_or("isn't registered"),
                Err(why) => Err(why.as_str()),
            };
            (stem.as_str(), data)
        })
    }

    /// Drops the sample `stem`, whose file is gone.
    fn forget(&mut self, stem: &str) {
        self.files.remove(stem);
        if let Ok(name) = SampleName::intern(stem) {
            self.mixer.set_sample(name, None);
        }
    }
}
