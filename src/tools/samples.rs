//! The project's **samples** as the tools window holds them: a
//! [`SampleBank`] of every `.wav` under `sfx/`, read at start and again
//! when a file changes (**live reload**), handing them to the tools
//! window's mixer so an instrument auditioned in any tab plays its
//! sample parts. The instrument editor lists the files by stem and draws
//! the chosen one's [`Waveform`]. No drawing.

use super::waveform::Waveform;
use crate::audio_engine::AudioEngine;
use crate::sample::bank::{SampleBank, SharedSamples};
use crate::vfs::FsBacked;
use std::path::Path;

/// A project's samples, read from its `sfx/` folder.
pub(crate) struct ProjectSamples {
    vfs: FsBacked,
    bank: SharedSamples,
    /// The last outline drawn: its stem, width, and the outline, kept
    /// until the file changes or another is asked for.
    drawn: Option<(String, usize, Waveform)>,
}

impl ProjectSamples {
    /// Reads every sample of the project at `project` and hands them to
    /// `mixer`.
    pub(crate) fn load(project: &Path, mixer: &'static AudioEngine) -> Self {
        let vfs = FsBacked::from_project_dir(project.to_path_buf());
        let bank = SampleBank::shared(mixer);
        bank.borrow_mut().load(&vfs);
        Self {
            vfs,
            bank,
            drawn: None,
        }
    }

    /// Reads again the files saved since they were read, picks up new
    /// ones and drops removed ones. Returns the files that changed.
    pub(crate) fn poll(&mut self) -> Vec<String> {
        let changed = self.bank.borrow_mut().reload_if_changed(&self.vfs);
        if !changed.is_empty() {
            self.drawn = None;
        }
        changed
    }

    /// The stem of every `.wav` file under `sfx/`, sorted, playable or
    /// not: what a part can pick.
    pub(crate) fn stems(&self) -> Vec<String> {
        let bank = self.bank.borrow();
        bank.files().map(|(stem, _)| stem.to_string()).collect()
    }

    /// The outline of sample `stem` across `columns`, or why there is none
    /// (no such file, or one that can't be a sample), as a sentence.
    pub(crate) fn waveform(&mut self, stem: &str, columns: usize) -> Result<&Waveform, String> {
        let fresh = matches!(&self.drawn, Some((s, w, _)) if s == stem && *w == columns);
        if !fresh {
            let bank = self.bank.borrow();
            let data = match bank.files().find(|(s, _)| *s == stem) {
                Some((_, Ok(data))) => data,
                Some((_, Err(why))) => return Err(format!("sfx/{stem}.wav {why}")),
                None => return Err(format!("there is no sfx/{stem}.wav")),
            };
            self.drawn = Some((stem.to_string(), columns, Waveform::of(data, columns)));
        }
        let (_, _, wave) = self.drawn.as_ref().expect("drawn above");
        Ok(wave)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_engine::{Bus, Event, InstrumentOpts};
    use crate::sample::test_support::wav16;
    use std::time::{Duration, SystemTime};

    fn mixer() -> &'static AudioEngine {
        Box::leak(Box::new(AudioEngine::new()))
    }

    fn write(dir: &Path, stem: &str, channels: u16, values: &[i16]) {
        let path = dir.join("sfx").join(format!("{stem}.wav"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, wav16(44_100, channels, values)).unwrap();
    }

    #[test]
    fn it_lists_every_wav_under_sfx_by_stem() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "snare", 1, &[0, 1]);
        write(dir.path(), "kick", 2, &[0, 1]);
        std::fs::write(dir.path().join("sfx/broken.wav"), b"not a wav").unwrap();
        std::fs::write(dir.path().join("sfx/notes.txt"), b"").unwrap();
        let samples = ProjectSamples::load(dir.path(), mixer());
        assert_eq!(samples.stems(), ["broken", "kick", "snare"]);
    }

    #[test]
    fn a_stereo_sample_draws_both_channels_and_a_bad_one_says_why() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "wide", 2, &[16384, -16384]);
        std::fs::write(dir.path().join("sfx/broken.wav"), b"not a wav").unwrap();
        let mut samples = ProjectSamples::load(dir.path(), mixer());
        assert_eq!(samples.waveform("wide", 8).unwrap().lanes.len(), 2);
        let why = samples.waveform("broken", 8).unwrap_err();
        assert!(why.starts_with("sfx/broken.wav "), "{why}");
        let why = samples.waveform("gone", 8).unwrap_err();
        assert_eq!(why, "there is no sfx/gone.wav");
    }

    #[test]
    fn live_reload_refreshes_the_list_and_the_waveform() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "kick", 1, &[0, 0]);
        let mut samples = ProjectSamples::load(dir.path(), mixer());
        assert_eq!(samples.waveform("kick", 2).unwrap().lanes[0][0], (0.0, 0.0));

        write(dir.path(), "kick", 1, &[16384, 16384]);
        let later = SystemTime::now() + Duration::from_secs(5);
        crate::vfs::touch(&dir.path().join("sfx/kick.wav"), later);
        write(dir.path(), "snare", 1, &[0]);
        let changed = samples.poll();
        assert_eq!(changed, ["sfx/kick.wav", "sfx/snare.wav"]);
        assert_eq!(samples.stems(), ["kick", "snare"]);
        assert_eq!(samples.waveform("kick", 2).unwrap().lanes[0][0], (0.5, 0.5));
    }

    #[test]
    fn the_mixer_plays_a_sample_part_from_the_project() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "tone", 1, &[16384; 4096]);
        let mixer = mixer();
        let _samples = ProjectSamples::load(dir.path(), mixer);
        let lua = mlua::Lua::new();
        let opts: mlua::Table = lua
            .load("return { sample = 'tone', freq = 261.63 }")
            .eval()
            .unwrap();
        let opts = InstrumentOpts::from_lua_table(&opts).unwrap();
        mixer.post(Event::NoteOn(opts.resolve(mixer.next_id(), Bus::Sfx)));
        let out = mixer.render_for_test(256);
        assert!(out.iter().any(|s| s.abs() > 0.1), "the sample sounds");
    }
}
