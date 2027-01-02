//! A project's **spaces** (ADR 0029): the sets of the **sends'** settings
//! a game switches between. The root `sends.lua` is the **default space**
//! (the engine's defaults without it); every `sends/<name>.lua` is another,
//! named by its file stem, in the same format ([`crate::sends::read_named`]).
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

/// The name the default space goes by. A `sends/default.lua` (in any
/// letter case) would be a second space of that name, so it is skipped.
const DEFAULT_NAME: &str = "default";

/// The project's spaces, shared by the session and the game's
/// `synth.space` binding.
pub(crate) type SharedSpaces = Rc<RefCell<Spaces>>;

/// A space of the project: the default, or one named by its file's stem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Space {
    Default,
    Named(String),
}

impl Space {
    /// The space's file, relative to the project root: `sends.lua` for the
    /// default, else `sends/<name>.lua`.
    #[cfg(desktop)]
    pub(crate) fn file(&self) -> String {
        match self {
            Space::Default => FILE.to_string(),
            Space::Named(name) => file_of(name),
        }
    }

    /// The name the tools window shows: the file stem, or `default`.
    #[cfg(desktop)]
    pub(crate) fn label(&self) -> &str {
        match self {
            Space::Default => DEFAULT_NAME,
            Space::Named(name) => name,
        }
    }
}

/// A space's settings as last read, and its file's mtime then, for **live
/// reload**.
struct SpaceFile {
    sends: Sends,
    mtime: Option<SystemTime>,
}

impl SpaceFile {
    /// Reads `file` ([`read_space`]).
    fn read(vfs: &dyn VirtualFs, file: &str) -> Self {
        SpaceFile {
            sends: read_space(vfs, file),
            mtime: vfs.file_mtime(file),
        }
    }
}

/// The project's spaces, and which one the mixer plays through.
pub(crate) struct Spaces {
    mixer: &'static AudioEngine,
    /// `sends.lua`.
    default: SpaceFile,
    /// Every space but the default, by name.
    named: BTreeMap<String, SpaceFile>,
    /// The playing space. A named space whose file was removed while it
    /// plays stays playing, out of `named`.
    playing: Space,
}

impl Spaces {
    /// Only the default, at the engine's defaults, on `mixer`; nothing is
    /// handed over yet.
    fn empty(mixer: &'static AudioEngine) -> Self {
        Spaces {
            mixer,
            default: SpaceFile {
                sends: Sends::default(),
                mtime: None,
            },
            named: BTreeMap::new(),
            playing: Space::Default,
        }
    }

    /// The spaces of the project behind `vfs`, on `mixer`
    /// ([`Spaces::read_project`]).
    pub(crate) fn load(vfs: &dyn VirtualFs, mixer: &'static AudioEngine) -> Self {
        let mut spaces = Self::empty(mixer);
        spaces.read_project(vfs);
        spaces
    }

    /// Reads every space of the project behind `vfs` into spaces that hold
    /// none yet, logging each file's problems as a warning, and hands the
    /// default's settings to the mixer.
    pub(crate) fn read_project(&mut self, vfs: &dyn VirtualFs) {
        self.default = SpaceFile::read(vfs, FILE);
        for name in vfs.space_names() {
            if is_reserved(&name) {
                crate::msg::warn!(
                    "{} is skipped: `{DEFAULT_NAME}` names the default space, {FILE}",
                    file_of(&name)
                );
                continue;
            }
            let file = SpaceFile::read(vfs, &file_of(&name));
            self.named.insert(name, file);
        }
        self.hand_over();
    }

    /// [`Spaces::load`], shared.
    pub(crate) fn shared(vfs: &dyn VirtualFs, mixer: &'static AudioEngine) -> SharedSpaces {
        Rc::new(RefCell::new(Self::load(vfs, mixer)))
    }

    /// Spaces with only the default, at the engine's defaults, on a test
    /// mixer of their own that nothing renders: for a link with no audio
    /// device behind it (tests, and `nekomata check`, which then reads the
    /// project's with [`Spaces::read_project`]).
    #[cfg(desktop)]
    pub(crate) fn headless() -> SharedSpaces {
        let mixer = Box::leak(AudioEngine::boxed());
        Rc::new(RefCell::new(Self::empty(mixer)))
    }

    /// Switches to `space`: the mixer gets its settings at once, and tails
    /// already ringing ring on under them. An unknown name is an error
    /// naming the file looked for and the spaces there are.
    pub(crate) fn select(&mut self, space: &Space) -> Result<(), String> {
        if let Space::Named(name) = space
            && !self.named.contains_key(name)
        {
            let mut files = vec![FILE.to_string()];
            files.extend(self.named.keys().map(|n| file_of(n)));
            return Err(format!(
                "no space `{name}`: there is no {} (the spaces are {})",
                file_of(name),
                files.join(", ")
            ));
        }
        self.playing = space.clone();
        self.hand_over();
        Ok(())
    }

    /// Switches back to the default space, as [`Spaces::select`] does.
    pub(crate) fn select_default(&mut self) {
        self.playing = Space::Default;
        self.hand_over();
    }

    /// **Live reload**: reads again every space file saved since it was
    /// read, picks up space files added, and drops those removed, so they
    /// can't be selected. Only the playing space reaches the mixer; when
    /// its file is removed it keeps playing with a warning. Returns the
    /// files that changed. A VFS without mtimes (a **bundle**) never
    /// changes.
    pub(crate) fn reload_if_changed(&mut self, vfs: &dyn VirtualFs) -> Vec<String> {
        let mut changed = Vec::new();
        let mut replay = false;
        if vfs.file_mtime(FILE) != self.default.mtime {
            self.default = SpaceFile::read(vfs, FILE);
            replay |= self.playing == Space::Default;
            changed.push(FILE.to_string());
        }

        let mut names = vfs.space_names();
        names.retain(|name| !is_reserved(name));
        let removed: Vec<String> = self
            .named
            .keys()
            .filter(|n| !names.contains(n))
            .cloned()
            .collect();
        for name in removed {
            self.named.remove(&name);
            if self.is_playing(&name) {
                crate::msg::warn!(
                    "{} was removed while its space plays; keeping its settings",
                    file_of(&name)
                );
            }
            changed.push(file_of(&name));
        }
        for name in names {
            let file = file_of(&name);
            let read = self.named.get(&name);
            if read.is_some_and(|read| read.mtime == vfs.file_mtime(&file)) {
                continue;
            }
            replay |= self.is_playing(&name);
            self.named.insert(name, SpaceFile::read(vfs, &file));
            changed.push(file);
        }

        if replay {
            self.hand_over();
        }
        changed
    }

    /// The space `old`'s file was moved to `new`'s: reloads as
    /// [`Spaces::reload_if_changed`] does, and when `old` was playing,
    /// `new` plays on in its place, with no warning about the removed file.
    #[cfg(desktop)]
    pub(crate) fn renamed(&mut self, vfs: &dyn VirtualFs, old: &str, new: &str) -> Vec<String> {
        if self.is_playing(old) {
            self.playing = Space::Named(new.to_string());
        }
        self.reload_if_changed(vfs)
    }

    /// The names of every space but the default, in name order.
    #[cfg(desktop)]
    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        self.named.keys().map(String::as_str)
    }

    /// The playing space.
    #[cfg(desktop)]
    pub(crate) fn playing(&self) -> &Space {
        &self.playing
    }

    /// Whether the named space `name` plays.
    fn is_playing(&self, name: &str) -> bool {
        matches!(&self.playing, Space::Named(n) if n == name)
    }

    /// Hands the playing space's settings to the mixer. A playing space
    /// whose file was removed hands nothing: the mixer keeps its settings.
    fn hand_over(&self) {
        let sends = match &self.playing {
            Space::Default => self.default.sends,
            Space::Named(name) => match self.named.get(name) {
                Some(file) => file.sends,
                None => return,
            },
        };
        self.mixer.post(Event::SetSends(sends));
    }
}

/// Whether a space file's stem `name` is the default space's name, which
/// no space file may take.
fn is_reserved(name: &str) -> bool {
    name.eq_ignore_ascii_case(DEFAULT_NAME)
}

/// The file of the space `name`, relative to the project root.
pub(crate) fn file_of(name: &str) -> String {
    format!("{DIR}/{name}.lua")
}

/// The settings of the space in `file`: read ([`crate::sends::read_named`]),
/// each problem logged as a warning, or the defaults when it is missing.
pub(crate) fn read_space(vfs: &dyn VirtualFs, file: &str) -> Sends {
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
        let space = name.map_or(Space::Default, Space::Named);
        caught(
            spaces
                .borrow_mut()
                .select(&space)
                .map_err(|e| mlua::Error::runtime(format!("synth.space: {e}"))),
        )
    })?;
    let space = fallible_at_caller(lua, space)?;
    synth.set("space", wrap(lua, space, "synth.space", &["string?"])?)?;
    Ok(())
}

/// What the tests of the spaces and of the tools' Sends tab share.
#[cfg(test)]
pub(crate) mod test_support {
    use super::Space;
    use crate::audio_engine::AudioEngine;
    use crate::plaits::{DelaySettings, ReverbSettings};
    use crate::sends::Sends;
    use std::fs;
    use tempfile::TempDir;

    /// A project folder holding `main.lua` and each of `files`, by path.
    pub(crate) fn project(files: &[(&str, &str)]) -> TempDir {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("main.lua"), "function _init() end").unwrap();
        for (path, text) in files {
            let path = dir.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        dir
    }

    /// A mixer of the test's own, its sends read back after a render.
    pub(crate) fn test_mixer() -> &'static AudioEngine {
        Box::leak(AudioEngine::new_for_test())
    }

    /// What `mixer` plays through, once it has applied what it was sent.
    pub(crate) fn heard(mixer: &AudioEngine) -> Sends {
        mixer.render_for_test(1);
        mixer.sends_for_test()
    }

    /// The named space `name`.
    pub(crate) fn named(name: &str) -> Space {
        Space::Named(name.to_string())
    }

    /// A space file, and the settings it reads as ([`hall`]).
    pub(crate) const HALL: &str = "return { reverb = { decay = 0.9, tone = 0.2 } }";
    /// A space file, and the settings it reads as ([`cave`]).
    pub(crate) const CAVE: &str = "return { delay = { time = 900 } }";

    pub(crate) fn hall() -> Sends {
        Sends {
            reverb: ReverbSettings {
                decay: 0.9,
                tone: 0.2,
                ..ReverbSettings::default()
            },
            ..Sends::default()
        }
    }

    pub(crate) fn cave() -> Sends {
        Sends {
            delay: DelaySettings {
                time_ms: 900.0,
                ..DelaySettings::default()
            },
            ..Sends::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;
    use crate::audio_engine::{Bus, InstrumentOpts, PartOpts};
    use crate::bundle::Bundle;
    use crate::vfs::{BundleBacked, FsBacked};
    use std::fs;
    use std::time::{Duration, SystemTime};
    use tempfile::TempDir;

    fn fs_vfs(dir: &TempDir) -> FsBacked {
        FsBacked::from_script_path(&dir.path().join("main.lua"))
    }

    /// Writes `text` to the project's `path`, stamped `secs` seconds past
    /// the epoch so a save always reads as new.
    fn save(dir: &TempDir, path: &str, text: &str, secs: u64) {
        let path = dir.path().join(path);
        fs::write(&path, text).unwrap();
        crate::vfs::touch(&path, SystemTime::UNIX_EPOCH + Duration::from_secs(secs));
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
        assert!(spaces.select(&named("cave")).is_err());
        assert_eq!(heard(mixer), Sends::default());
    }

    #[test]
    fn selecting_a_space_hands_its_settings_over_and_the_default_comes_back() {
        let dir = project(&[(FILE, HALL), ("sends/cave.lua", CAVE)]);
        let mixer = test_mixer();
        let mut spaces = Spaces::load(&fs_vfs(&dir), mixer);
        spaces.select(&named("cave")).unwrap();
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
        spaces.select(&named("cave")).unwrap();
        assert!(rings(mixer), "the tail rings on");
        assert_eq!(mixer.sends_for_test(), cave());
    }

    #[test]
    fn an_unknown_name_names_the_files_looked_for() {
        let dir = project(&[("sends/cave.lua", CAVE), ("sends/hall.lua", HALL)]);
        let mixer = test_mixer();
        let mut spaces = Spaces::load(&fs_vfs(&dir), mixer);
        spaces.select(&named("cave")).unwrap();
        assert_eq!(
            spaces.select(&named("cvae")),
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
        spaces.select(&named("cave")).unwrap();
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
        let bundle = Bundle::from_project(
            &dir.path().join("main.lua"),
            &mut crate::left_out::LeftOut::default(),
        )
        .unwrap();
        assert_eq!(bundle.get("sends/cave.lua"), Some(CAVE.as_bytes()));

        let mut bytes = Vec::new();
        bundle.serialize(&mut bytes).unwrap();
        let shipped = Bundle::deserialize(&mut std::io::Cursor::new(bytes)).unwrap();
        let mixer = test_mixer();
        let mut spaces = Spaces::load(&BundleBacked::new(shipped), mixer);
        assert_eq!(heard(mixer), hall());
        spaces.select(&named("cave")).unwrap();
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
        assert!(spaces.reload_if_changed(&vfs).is_empty(), "nothing changed");

        ring_a_tail(mixer);
        save(&dir, FILE, HALL, 2);
        assert_eq!(spaces.reload_if_changed(&vfs), [FILE], "a save reloads");
        assert!(rings(mixer), "the tail rings on");
        assert_eq!(mixer.sends_for_test(), hall());

        // Removing the file brings the engine's defaults back.
        fs::remove_file(dir.path().join(FILE)).unwrap();
        assert_eq!(spaces.reload_if_changed(&vfs), [FILE]);
        assert_eq!(heard(mixer), Sends::default());
    }

    #[test]
    fn saving_the_default_while_another_space_plays_changes_nothing_heard() {
        let dir = project(&[("sends/cave.lua", CAVE)]);
        save(&dir, FILE, "return {}", 1);
        let vfs = fs_vfs(&dir);
        let mixer = test_mixer();
        let mut spaces = Spaces::load(&vfs, mixer);
        spaces.select(&named("cave")).unwrap();
        save(&dir, FILE, HALL, 2);
        assert_eq!(spaces.reload_if_changed(&vfs), [FILE]);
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

    #[test]
    fn saving_the_playing_space_reaches_the_mixer_and_a_ringing_tail_rings_on() {
        let dir = project(&[("sends/cave.lua", "return {}")]);
        save(&dir, "sends/cave.lua", "return {}", 1);
        let vfs = fs_vfs(&dir);
        let mixer = test_mixer();
        let mut spaces = Spaces::load(&vfs, mixer);
        spaces.select(&named("cave")).unwrap();
        assert!(spaces.reload_if_changed(&vfs).is_empty(), "nothing changed");

        ring_a_tail(mixer);
        save(&dir, "sends/cave.lua", CAVE, 2);
        assert_eq!(spaces.reload_if_changed(&vfs), ["sends/cave.lua"]);
        assert!(rings(mixer), "the tail rings on");
        assert_eq!(mixer.sends_for_test(), cave());
    }

    #[test]
    fn saving_a_space_that_isnt_playing_changes_nothing_heard() {
        let dir = project(&[(FILE, HALL), ("sends/cave.lua", "return {}")]);
        save(&dir, "sends/cave.lua", "return {}", 1);
        let vfs = fs_vfs(&dir);
        let mixer = test_mixer();
        let mut spaces = Spaces::load(&vfs, mixer);
        save(&dir, "sends/cave.lua", CAVE, 2);
        assert_eq!(spaces.reload_if_changed(&vfs), ["sends/cave.lua"]);
        assert_eq!(heard(mixer), hall());
        spaces.select(&named("cave")).unwrap();
        assert_eq!(heard(mixer), cave(), "the save applies once it plays");
    }

    #[test]
    fn a_space_added_while_running_can_be_selected() {
        let dir = project(&[]);
        let vfs = fs_vfs(&dir);
        let mixer = test_mixer();
        let mut spaces = Spaces::load(&vfs, mixer);
        assert!(spaces.select(&named("cave")).is_err());

        fs::create_dir(dir.path().join(DIR)).unwrap();
        save(&dir, "sends/cave.lua", CAVE, 1);
        assert_eq!(spaces.reload_if_changed(&vfs), ["sends/cave.lua"]);
        spaces.select(&named("cave")).unwrap();
        assert_eq!(heard(mixer), cave());
    }

    #[test]
    fn a_removed_space_cant_be_selected() {
        let dir = project(&[("sends/cave.lua", CAVE), ("sends/hall.lua", HALL)]);
        let vfs = fs_vfs(&dir);
        let mixer = test_mixer();
        let mut spaces = Spaces::load(&vfs, mixer);
        fs::remove_file(dir.path().join("sends/cave.lua")).unwrap();
        assert_eq!(spaces.reload_if_changed(&vfs), ["sends/cave.lua"]);
        assert_eq!(
            spaces.select(&named("cave")),
            Err("no space `cave`: there is no sends/cave.lua \
                 (the spaces are sends.lua, sends/hall.lua)"
                .into())
        );
        assert_eq!(heard(mixer), Sends::default());
    }

    #[test]
    fn removing_the_playing_space_keeps_its_settings_and_warns() {
        let dir = project(&[("sends/cave.lua", CAVE)]);
        let vfs = fs_vfs(&dir);
        let mixer = test_mixer();
        let mut spaces = Spaces::load(&vfs, mixer);
        spaces.select(&named("cave")).unwrap();
        crate::msg::take_warnings();

        fs::remove_file(dir.path().join("sends/cave.lua")).unwrap();
        assert_eq!(spaces.reload_if_changed(&vfs), ["sends/cave.lua"]);
        assert_eq!(heard(mixer), cave(), "the sound doesn't jump");
        assert_eq!(
            crate::msg::take_warnings(),
            ["sends/cave.lua was removed while its space plays; keeping its settings"]
        );
        assert!(
            spaces.select(&named("cave")).is_err(),
            "it can't be switched back to"
        );
        assert_eq!(heard(mixer), cave(), "a failed switch changes nothing");

        // Written again while it still plays, it applies.
        save(&dir, "sends/cave.lua", HALL, 1);
        assert_eq!(spaces.reload_if_changed(&vfs), ["sends/cave.lua"]);
        assert_eq!(heard(mixer), hall());
    }

    #[test]
    fn a_bundle_never_reloads() {
        let dir = project(&[(FILE, HALL), ("sends/cave.lua", CAVE)]);
        let bundle = Bundle::from_project(
            &dir.path().join("main.lua"),
            &mut crate::left_out::LeftOut::default(),
        )
        .unwrap();
        let vfs = BundleBacked::new(bundle);
        let mixer = test_mixer();
        let mut spaces = Spaces::load(&vfs, mixer);
        spaces.select(&named("cave")).unwrap();
        assert!(spaces.reload_if_changed(&vfs).is_empty());
        assert_eq!(heard(mixer), cave());
    }

    #[test]
    fn a_space_file_named_default_is_skipped_with_a_warning() {
        let dir = project(&[
            (FILE, HALL),
            ("sends/Default.lua", CAVE),
            ("sends/cave.lua", CAVE),
        ]);
        let vfs = fs_vfs(&dir);
        let mixer = test_mixer();
        crate::msg::take_warnings();
        let mut spaces = Spaces::load(&vfs, mixer);
        assert_eq!(
            crate::msg::take_warnings(),
            ["sends/Default.lua is skipped: `default` names the default space, sends.lua"]
        );
        assert_eq!(spaces.names().collect::<Vec<_>>(), ["cave"]);
        assert!(spaces.select(&named("Default")).is_err());
        assert_eq!(heard(mixer), hall());
        assert!(
            spaces.reload_if_changed(&vfs).is_empty(),
            "a reload doesn't pick it up either"
        );
    }
}
