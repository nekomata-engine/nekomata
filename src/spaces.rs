//! A project's **spaces** (ADR 0029): the sets of the **sends'** settings
//! a game switches between. The root `sends.lua` is the **default space**
//! (the engine's defaults without it); every `sends/<name>.lua` is another,
//! named by its file stem, in the same format ([`crate::sends::read`]).
//! All are read and checked when they load, so a switch reads no file.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::SystemTime;

use crate::audio_engine::{AudioEngine, Event};
use crate::sends::{FILE, Sends};
use crate::vfs::VirtualFs;

/// The folder holding the spaces other than the default, relative to the
/// project root.
pub(crate) const DIR: &str = "sends";

/// The project's spaces, shared by the session and the game's
/// `synth.space` binding.
pub(crate) type SharedSpaces = Rc<RefCell<Spaces>>;

/// The project's spaces, and which one the mixer plays through.
pub(crate) struct Spaces {
    mixer: &'static AudioEngine,
    default: Sends,
    /// `sends.lua`'s mtime when it was last read, for **live reload**.
    default_mtime: Option<SystemTime>,
    /// Every space but the default, by name.
    named: BTreeMap<String, Sends>,
    /// The playing space's name; `None` for the default.
    playing: Option<String>,
}

impl Spaces {
    /// Reads every space of the project behind `vfs`, logging each
    /// file's problems as a warning, and hands the default's settings to
    /// `mixer`.
    pub(crate) fn load(vfs: &dyn VirtualFs, mixer: &'static AudioEngine) -> Self {
        let named = vfs
            .space_names()
            .into_iter()
            .map(|name| {
                let sends = read_space(vfs, &file_of(&name));
                (name, sends)
            })
            .collect();
        let spaces = Self {
            mixer,
            default: read_space(vfs, FILE),
            default_mtime: vfs.file_mtime(FILE),
            named,
            playing: None,
        };
        spaces.hand_over();
        spaces
    }

    /// [`Spaces::load`], shared.
    pub(crate) fn shared(vfs: &dyn VirtualFs, mixer: &'static AudioEngine) -> SharedSpaces {
        Rc::new(RefCell::new(Self::load(vfs, mixer)))
    }

    /// Spaces with only the default, at the engine's defaults, on a test
    /// mixer of their own that nothing renders: for a link with no audio
    /// device behind it.
    #[cfg(test)]
    pub(crate) fn headless() -> SharedSpaces {
        Rc::new(RefCell::new(Self {
            mixer: Box::leak(Box::new(AudioEngine::new())),
            default: Sends::default(),
            default_mtime: None,
            named: BTreeMap::new(),
            playing: None,
        }))
    }

    /// Switches to the space `name`: the mixer gets its settings at once,
    /// and tails already ringing ring on under them. An unknown name is
    /// an error naming the file looked for and the spaces there are.
    pub(crate) fn select(&mut self, name: &str) -> Result<(), String> {
        if !self.named.contains_key(name) {
            let mut files = vec![FILE.to_string()];
            files.extend(self.named.keys().map(|n| file_of(n)));
            return Err(format!(
                "no space `{name}`: there is no {} (the spaces are {})",
                file_of(name),
                files.join(", ")
            ));
        }
        self.playing = Some(name.to_string());
        self.hand_over();
        Ok(())
    }

    /// Switches back to the default space, as [`Spaces::select`] does.
    pub(crate) fn select_default(&mut self) {
        self.playing = None;
        self.hand_over();
    }

    /// **Live reload**: when `sends.lua` changed since it was read, reads
    /// it again, and hands the new settings to the mixer if the default
    /// is playing. Returns whether it read the file. A VFS without mtimes
    /// (a **bundle**) never changes.
    pub(crate) fn reload_if_changed(&mut self, vfs: &dyn VirtualFs) -> bool {
        let mtime = vfs.file_mtime(FILE);
        if mtime == self.default_mtime {
            return false;
        }
        self.default_mtime = mtime;
        self.default = read_space(vfs, FILE);
        if self.playing.is_none() {
            self.hand_over();
        }
        true
    }

    /// The names of every space but the default, in name order.
    #[cfg(desktop)]
    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        self.named.keys().map(String::as_str)
    }

    /// The playing space's name; `None` for the default.
    #[cfg(desktop)]
    pub(crate) fn playing(&self) -> Option<&str> {
        self.playing.as_deref()
    }

    /// Hands the playing space's settings to the mixer.
    fn hand_over(&self) {
        let sends = match &self.playing {
            Some(name) => self.named[name],
            None => self.default,
        };
        self.mixer.post(Event::SetSends(sends));
    }
}

/// The file of the space `name`, relative to the project root.
pub(crate) fn file_of(name: &str) -> String {
    format!("{DIR}/{name}.lua")
}

/// The settings of the space in `file`: read ([`crate::sends::read_named`]),
/// each problem logged as a warning, or the defaults when it is missing.
fn read_space(vfs: &dyn VirtualFs, file: &str) -> Sends {
    let Some(bytes) = vfs.read_file(file) else {
        return Sends::default();
    };
    let (sends, warnings) = crate::sends::read_named(file, &String::from_utf8_lossy(&bytes));
    for warning in warnings {
        crate::msg::warn!("{warning}");
    }
    sends
}

/// Registers `synth.space(name?)`: with a name, switches `spaces` to that
/// space; with none, back to the default. An unknown name raises at the
/// game's line.
pub(crate) fn register_api(lua: &mlua::Lua, spaces: &SharedSpaces) -> mlua::Result<()> {
    use crate::api::{caught, fallible_at_caller, wrap};
    let synth: mlua::Table = lua.globals().get("synth")?;
    let spaces = spaces.clone();
    let space = lua.create_function(move |_, name: Option<String>| {
        let mut spaces = spaces.borrow_mut();
        caught(match name {
            Some(name) => spaces
                .select(&name)
                .map_err(|e| mlua::Error::runtime(format!("synth.space: {e}"))),
            None => {
                spaces.select_default();
                Ok(())
            }
        })
    })?;
    let space = fallible_at_caller(lua, space)?;
    synth.set("space", wrap(lua, space, "synth.space", &["string?"])?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_engine::{Bus, InstrumentOpts, PartOpts};
    use crate::bundle::Bundle;
    use crate::plaits::{DelaySettings, ReverbSettings};
    use crate::vfs::{BundleBacked, FsBacked};
    use std::fs;
    use std::time::{Duration, SystemTime};
    use tempfile::TempDir;

    /// A project folder holding `main.lua` and each of `files`, by path.
    fn project(files: &[(&str, &str)]) -> TempDir {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("main.lua"), "function _init() end").unwrap();
        for (path, text) in files {
            let path = dir.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        dir
    }

    fn fs_vfs(dir: &TempDir) -> FsBacked {
        FsBacked::from_script_path(&dir.path().join("main.lua"))
    }

    /// A mixer of the test's own, its sends read back after a render.
    fn test_mixer() -> &'static AudioEngine {
        Box::leak(AudioEngine::new_for_test())
    }

    /// What `mixer` plays through, once it has applied what it was sent.
    fn heard(mixer: &AudioEngine) -> Sends {
        mixer.render_for_test(1);
        mixer.sends_for_test()
    }

    /// Writes `text` to the project's `path`, stamped `secs` seconds past
    /// the epoch so a save always reads as new.
    fn save(dir: &TempDir, path: &str, text: &str, secs: u64) {
        let path = dir.path().join(path);
        fs::write(&path, text).unwrap();
        crate::vfs::touch(&path, SystemTime::UNIX_EPOCH + Duration::from_secs(secs));
    }

    const HALL: &str = "return { reverb = { decay = 0.9, tone = 0.2 } }";
    const CAVE: &str = "return { delay = { time = 900 } }";

    fn hall() -> Sends {
        Sends {
            reverb: ReverbSettings {
                decay: 0.9,
                tone: 0.2,
                ..ReverbSettings::default()
            },
            ..Sends::default()
        }
    }

    fn cave() -> Sends {
        Sends {
            delay: DelaySettings {
                time_ms: 900.0,
                ..DelaySettings::default()
            },
            ..Sends::default()
        }
    }

    /// Plays a note into the reverb and ends it, so its tail rings.
    fn ring_a_tail(mixer: &AudioEngine) {
        let note = InstrumentOpts {
            reverb: Some(1.0),
            ..InstrumentOpts::from(PartOpts::default())
        };
        mixer.post(Event::NoteOn(note.resolve(1, Bus::Sfx)));
        mixer.render_for_test(2400);
        mixer.post(Event::NoteOff { id: 1 });
        mixer.render_for_test(2400);
    }

    fn rings(mixer: &AudioEngine) -> bool {
        mixer.render_for_test(2400).iter().any(|s| *s != 0.0)
    }

    #[test]
    fn a_game_starts_in_the_default_space() {
        let dir = project(&[(FILE, HALL), ("sends/cave.lua", CAVE)]);
        let mixer = test_mixer();
        Spaces::load(&fs_vfs(&dir), mixer);
        assert_eq!(heard(mixer), hall());
    }

    #[test]
    fn a_project_without_spaces_sounds_as_before() {
        let dir = project(&[]);
        let mixer = test_mixer();
        crate::msg::take_warnings();
        let mut spaces = Spaces::load(&fs_vfs(&dir), mixer);
        assert_eq!(heard(mixer), Sends::default());
        assert_eq!(crate::msg::take_warnings(), Vec::<String>::new());
        assert!(spaces.select("cave").is_err());
        assert_eq!(heard(mixer), Sends::default());
    }

    #[test]
    fn selecting_a_space_hands_its_settings_over_and_the_default_comes_back() {
        let dir = project(&[(FILE, HALL), ("sends/cave.lua", CAVE)]);
        let mixer = test_mixer();
        let mut spaces = Spaces::load(&fs_vfs(&dir), mixer);
        spaces.select("cave").unwrap();
        assert_eq!(heard(mixer), cave());
        spaces.select_default();
        assert_eq!(heard(mixer), hall());
    }

    #[test]
    fn a_tail_ringing_before_a_switch_rings_on() {
        let dir = project(&[("sends/cave.lua", CAVE)]);
        let mixer = test_mixer();
        let mut spaces = Spaces::load(&fs_vfs(&dir), mixer);
        ring_a_tail(mixer);
        spaces.select("cave").unwrap();
        assert!(rings(mixer), "the tail rings on");
        assert_eq!(mixer.sends_for_test(), cave());
    }

    #[test]
    fn an_unknown_name_names_the_files_looked_for() {
        let dir = project(&[("sends/cave.lua", CAVE), ("sends/hall.lua", HALL)]);
        let mixer = test_mixer();
        let mut spaces = Spaces::load(&fs_vfs(&dir), mixer);
        spaces.select("cave").unwrap();
        assert_eq!(
            spaces.select("cvae"),
            Err("no space `cvae`: there is no sends/cvae.lua \
                 (the spaces are sends.lua, sends/cave.lua, sends/hall.lua)"
                .into())
        );
        assert_eq!(heard(mixer), cave(), "a failed switch changes nothing");
    }

    #[test]
    fn a_space_file_with_problems_warns_when_it_loads() {
        let dir = project(&[("sends/cave.lua", "return { delay = { time = -1 } }")]);
        crate::msg::take_warnings();
        let mixer = test_mixer();
        let mut spaces = Spaces::load(&fs_vfs(&dir), mixer);
        assert_eq!(
            crate::msg::take_warnings(),
            ["sends/cave.lua: `delay.time` is -1, outside 1-2000; using 300"]
        );
        spaces.select("cave").unwrap();
        assert_eq!(heard(mixer), Sends::default());
        assert_eq!(
            crate::msg::take_warnings(),
            Vec::<String>::new(),
            "a switch reads no file"
        );
    }

    #[test]
    fn spaces_survive_a_bundle_round_trip() {
        let dir = project(&[(FILE, HALL), ("sends/cave.lua", CAVE)]);
        let bundle = Bundle::from_project(&dir.path().join("main.lua")).unwrap();
        assert_eq!(bundle.get("sends/cave.lua"), Some(CAVE.as_bytes()));

        let mut bytes = Vec::new();
        bundle.serialize(&mut bytes).unwrap();
        let shipped = Bundle::deserialize(&mut std::io::Cursor::new(bytes)).unwrap();
        let mixer = test_mixer();
        let mut spaces = Spaces::load(&BundleBacked::new(shipped), mixer);
        assert_eq!(heard(mixer), hall());
        spaces.select("cave").unwrap();
        assert_eq!(heard(mixer), cave());
    }

    #[test]
    fn saving_the_default_reaches_the_mixer_and_a_ringing_tail_rings_on() {
        let dir = project(&[]);
        save(&dir, FILE, "return {}", 1);
        let vfs = fs_vfs(&dir);
        let mixer = test_mixer();
        let mut spaces = Spaces::load(&vfs, mixer);
        assert_eq!(heard(mixer), Sends::default());
        assert!(!spaces.reload_if_changed(&vfs), "nothing changed");

        ring_a_tail(mixer);
        save(&dir, FILE, HALL, 2);
        assert!(spaces.reload_if_changed(&vfs), "a save reloads");
        assert!(rings(mixer), "the tail rings on");
        assert_eq!(mixer.sends_for_test(), hall());

        // Removing the file brings the engine's defaults back.
        fs::remove_file(dir.path().join(FILE)).unwrap();
        assert!(spaces.reload_if_changed(&vfs));
        assert_eq!(heard(mixer), Sends::default());
    }

    #[test]
    fn saving_the_default_while_another_space_plays_changes_nothing_heard() {
        let dir = project(&[("sends/cave.lua", CAVE)]);
        save(&dir, FILE, "return {}", 1);
        let vfs = fs_vfs(&dir);
        let mixer = test_mixer();
        let mut spaces = Spaces::load(&vfs, mixer);
        spaces.select("cave").unwrap();
        save(&dir, FILE, HALL, 2);
        assert!(spaces.reload_if_changed(&vfs));
        assert_eq!(heard(mixer), cave());
        spaces.select_default();
        assert_eq!(heard(mixer), hall(), "the save applies once it plays");
    }

    #[test]
    fn saving_a_space_file_doesnt_rerun_the_script() {
        let dir = project(&[("sends/cave.lua", "return {}")]);
        let before = fs_vfs(&dir).freshest_lua_mtime();
        save(&dir, "sends/cave.lua", CAVE, 4_000_000_000);
        assert_eq!(fs_vfs(&dir).freshest_lua_mtime(), before);
        assert!(
            fs_vfs(&dir)
                .lua_files_changed_since(None)
                .iter()
                .all(|f| !f.chunk_name.contains("cave")),
            "a script reload doesn't compile it either"
        );
    }
}
