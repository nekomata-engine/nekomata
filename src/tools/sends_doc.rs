//! The Sends tab's document: the project's **spaces** as the tab sees
//! them. No drawing: [`SendsDoc`] holds one space's settings, their undo
//! history and the edits the knobs make, [`write()`] turns them back into
//! file text, and [`SendsEditor`] holds the project's spaces, opens one
//! (which the tools window then plays through) and ties a document to its
//! file, saving every finished change and reopening the file when
//! something else writes it. It also creates, renames and deletes the
//! spaces other than the default.
//!
//! A file is opened with the game's own reader ([`crate::sends::read_named`]),
//! so the tab and the game can't disagree about the settings. One that
//! isn't plain data (checked by the restricted loader, never run for that)
//! opens read-only and is never overwritten. The tab writes every setting,
//! as plain data under a header comment.

use super::editor_file::{ConfirmDelete, Fingerprint};
use super::encoder::geometry::{self, Curve, Scale, Snap};
use super::instrument_doc::format_number;
use crate::audio_engine::AudioEngine;
use crate::plaits::DELAY_MAX_TIME_MS;
use crate::sends::{SETTINGS, Section, Sends, Setting};
use crate::spaces::{Space, Spaces};
use crate::vfs::FsBacked;
use std::path::{Path, PathBuf};

/// The first lines of every space file the tab writes.
const HEADER: &str = "\
-- Sends settings written by the nekomata tools window.
-- Hand edits that aren't plain data are lost when the tools save.
";

/// One setting of the sends, a knob on the tab, named as in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Knob {
    ReverbDecay,
    ReverbTone,
    ReverbLevel,
    DelayTime,
    DelayFeedback,
    DelayTone,
    DelayWidth,
    DelayLevel,
}

impl Knob {
    /// Every knob, in the file's and the tab's order.
    pub(crate) const ALL: [Knob; 8] = [
        Knob::ReverbDecay,
        Knob::ReverbTone,
        Knob::ReverbLevel,
        Knob::DelayTime,
        Knob::DelayFeedback,
        Knob::DelayTone,
        Knob::DelayWidth,
        Knob::DelayLevel,
    ];

    /// The setting the knob turns: its row of the reader's table, which
    /// lists the settings in [`Knob::ALL`]'s order.
    fn setting(self) -> &'static Setting {
        &SETTINGS[self as usize]
    }

    /// The file's section holding the setting.
    pub(crate) fn section(self) -> Section {
        self.setting().section
    }

    /// The setting's key in its section.
    pub(crate) fn key(self) -> &'static str {
        self.setting().key
    }

    /// How the knob's sweep maps onto the setting: a 0-1 setting evenly in
    /// thousandths, snapping to 0.05; the delay time squared in whole ms,
    /// so short times get most of the sweep, snapping to 10 ms.
    pub(crate) fn scale(self) -> Scale {
        match self {
            Knob::DelayTime => Scale {
                curve: Curve::Time {
                    max: DELAY_MAX_TIME_MS,
                },
                snap: Snap::Step(10.0),
                per_unit: 1.0,
            },
            _ => Scale {
                curve: Curve::Linear { min: 0.0, max: 1.0 },
                snap: Snap::Step(0.05),
                per_unit: 1000.0,
            },
        }
    }

    /// The setting's value when the file doesn't set it.
    pub(crate) fn default_value(self) -> f32 {
        self.get(&Sends::default())
    }

    /// The value shown beside the knob (`300ms`, `0.50`).
    pub(crate) fn format(self, v: f32) -> String {
        match self {
            Knob::DelayTime => format!("{}ms", v.round()),
            _ => format!("{v:.2}"),
        }
    }

    /// The setting's value in `sends`.
    pub(crate) fn get(self, sends: &Sends) -> f32 {
        self.setting().get(sends)
    }

    /// Sets the setting in `sends` to `v`, kept inside its range.
    fn set(self, sends: &mut Sends, v: f32) {
        self.setting().set(sends, v);
    }
}

/// A value typed into a knob's text box, `None` when it's no number.
pub(crate) fn parse_value(text: &str) -> Option<f32> {
    text.trim().parse::<f32>().ok().filter(|v| v.is_finite())
}

/// An edit to the sends, from the tab's knobs and keys.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Command {
    /// A drag starts: one undo step until [`Command::End`].
    Begin,
    /// Turn `knob` by `travel` of its sweep. Outside a drag (a wheel tick)
    /// it is a gesture of its own.
    Turn {
        knob: Knob,
        travel: f32,
        fine: bool,
        snap: bool,
    },
    /// The drag ends.
    End,
    /// Back to the setting's default.
    Reset(Knob),
    /// A typed value.
    Set(Knob, f32),
    /// Take back the last finished change.
    Undo,
}

/// The drag in progress: the sends before it, and the unsnapped sweep
/// position of the knob being turned, so a slow snapped drag keeps moving.
struct Gesture {
    before: Sends,
    turning: Option<(Knob, f32)>,
}

/// The sends as the tab edits them, with the undo history.
pub(crate) struct SendsDoc {
    sends: Sends,
    /// Why the file can't be edited (it isn't plain data), if so.
    read_only: Option<String>,
    /// The sends before each finished change, oldest first.
    undo: Vec<Sends>,
    gesture: Option<Gesture>,
}

impl SendsDoc {
    /// Opens a `sends.lua`'s `text` ([`SendsDoc::open_file`]).
    #[cfg(test)]
    pub(crate) fn open(text: Option<&str>) -> (Self, Vec<String>) {
        Self::open_file(crate::sends::FILE, text)
    }

    /// Opens the space file `file`'s `text`, or the defaults when there's
    /// no file, with the reader's warnings, which name `file`. A file that
    /// isn't plain data shows its settings but opens read-only, so a save
    /// never loses it.
    pub(crate) fn open_file(file: &str, text: Option<&str>) -> (Self, Vec<String>) {
        let Some(text) = text else {
            return (Self::new(Sends::default(), None), Vec::new());
        };
        let read_only = super::restricted_loader::read_plain(text).err();
        let (sends, warnings) = crate::sends::read_named(file, text);
        (Self::new(sends, read_only), warnings)
    }

    fn new(sends: Sends, read_only: Option<String>) -> Self {
        SendsDoc {
            sends,
            read_only,
            undo: Vec::new(),
            gesture: None,
        }
    }

    /// Runs `command`: `Ok(true)` when it finished a change the file
    /// should get, the refusal when the file is read-only.
    pub(crate) fn run(&mut self, command: Command) -> Result<bool, String> {
        if let Some(reason) = &self.read_only {
            return Err(format!("read-only: {reason}"));
        }
        Ok(match command {
            Command::Begin => {
                self.begin();
                false
            }
            Command::Turn {
                knob,
                travel,
                fine,
                snap,
            } => {
                let alone = self.gesture.is_none();
                if alone {
                    self.begin();
                }
                self.turn(knob, travel, fine, snap);
                alone && self.end_gesture()
            }
            Command::End => self.end_gesture(),
            Command::Reset(knob) => self.change(|s| knob.set(s, knob.default_value())),
            Command::Set(knob, v) => self.change(|s| knob.set(s, v)),
            Command::Undo => match self.undo.pop() {
                Some(before) => {
                    self.gesture = None;
                    self.sends = before;
                    true
                }
                None => false,
            },
        })
    }

    /// Whether there's a change to take back.
    pub(crate) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    fn begin(&mut self) {
        self.gesture = Some(Gesture {
            before: self.sends,
            turning: None,
        });
    }

    fn turn(&mut self, knob: Knob, travel: f32, fine: bool, snap: bool) {
        let scale = knob.scale();
        let Some(gesture) = &mut self.gesture else {
            return;
        };
        let from = match gesture.turning {
            Some((k, n)) if k == knob => n,
            _ => scale.to_n(knob.get(&self.sends)),
        };
        let n = geometry::turned(from, travel, fine);
        gesture.turning = Some((knob, n));
        knob.set(&mut self.sends, scale.value_at(n, snap));
    }

    /// A change outside a drag: one undo step of its own.
    fn change(&mut self, edit: impl FnOnce(&mut Sends)) -> bool {
        self.begin();
        edit(&mut self.sends);
        self.end_gesture()
    }

    /// Ends the gesture; whether it changed anything (one undo step).
    fn end_gesture(&mut self) -> bool {
        match self.gesture.take() {
            Some(g) if g.before != self.sends => {
                self.undo.push(g.before);
                true
            }
            _ => false,
        }
    }

    pub(crate) fn sends(&self) -> &Sends {
        &self.sends
    }

    /// Why the file opened read-only, if it did.
    pub(crate) fn read_only(&self) -> Option<&str> {
        self.read_only.as_deref()
    }
}

/// The project behind the tab: its folder, and its spaces, which play
/// through the tools window's mixer.
struct Project {
    root: PathBuf,
    vfs: FsBacked,
    spaces: Spaces,
}

/// The project's spaces as the tab edits them: the open space's file as a
/// document, saved at every finished change and reopened when something
/// else writes it. The open space is the one the tools window's mixer
/// plays through, so every tab hears it.
pub(crate) struct SendsEditor {
    /// `None` with no project open.
    project: Option<Project>,
    /// The open space's file and how it looked when last read or written;
    /// `None` with no project open.
    file: Option<(PathBuf, Fingerprint)>,
    doc: SendsDoc,
    /// Armed by a first Delete press, for the space open then.
    delete: ConfirmDelete,
}

/// What a press of Delete did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Deleting {
    /// The first press: a second within [`ConfirmDelete::SECS`] deletes
    /// this file.
    Asked(String),
    /// The second: this file is gone, and the default space is open.
    Deleted(String),
}

impl SendsEditor {
    /// Opens the default space of the project at `project`, with the
    /// reader's warnings, and hands its settings to `mixer`. With no
    /// project, the defaults show read-only.
    pub(crate) fn open(project: Option<&Path>, mixer: &'static AudioEngine) -> (Self, Vec<String>) {
        let project = project.map(|root| {
            let vfs = FsBacked::from_project_dir(root.to_path_buf());
            let spaces = Spaces::load(&vfs, mixer);
            Project {
                root: root.to_path_buf(),
                vfs,
                spaces,
            }
        });
        let mut editor = SendsEditor {
            project,
            file: None,
            doc: SendsDoc::new(Sends::default(), Some("no project is open".into())),
            delete: ConfirmDelete::default(),
        };
        let warnings = editor.reopen();
        (editor, warnings)
    }

    /// Every space the picker lists: the default first, then the others
    /// by name.
    pub(crate) fn spaces(&self) -> Vec<Space> {
        let named = self.project.iter().flat_map(|p| p.spaces.names());
        std::iter::once(Space::Default)
            .chain(named.map(|name| Space::Named(name.to_string())))
            .collect()
    }

    /// The open space, which the tools window plays through; the default
    /// with no project open.
    pub(crate) fn space(&self) -> &Space {
        self.project
            .as_ref()
            .map_or(&Space::Default, |p| p.spaces.playing())
    }

    /// Opens `space`: the tools window's mixer gets its settings, and the
    /// tab edits its file, dropping the undo history. Returns the reader's
    /// warnings; the error is the toast.
    pub(crate) fn open_space(&mut self, space: &Space) -> Result<Vec<String>, String> {
        let Some(project) = &mut self.project else {
            return Err("no project is open".into());
        };
        project.spaces.select(space)?;
        Ok(self.reopen())
    }

    /// New: saves the open space's settings as the space `name` and opens
    /// it. Refuses a name that isn't a file stem or that a space has.
    /// Returns the reader's warnings; the error is the toast.
    pub(crate) fn new_space(&mut self, name: &str) -> Result<Vec<String>, String> {
        let file = self.check_free(name, None)?;
        let root = &self.project.as_ref().expect("checked").root;
        let path = root.join(&file);
        let text = write(self.doc.sends());
        std::fs::create_dir_all(root.join(crate::spaces::DIR))
            .and_then(|()| {
                use std::io::Write;
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&path)?
                    .write_all(text.as_bytes())
            })
            .map_err(|e| format!("couldn't save {file}: {e}"))?;
        self.poll();
        self.open_space(&Space::Named(name.to_string()))
    }

    /// Rename: moves the open space's file to the space `new`'s, keeping
    /// it open with its undo history. Game code isn't touched, so a
    /// `synth.space` call with the old name now fails. Refused for the
    /// default space, and for a name [`new_space`](Self::new_space)
    /// refuses; changing only the letter case is fine.
    pub(crate) fn rename_space(&mut self, new: &str) -> Result<(), String> {
        let Space::Named(old) = self.space().clone() else {
            return Err("the default space is always sends.lua".into());
        };
        if new == old {
            return Err(format!("the space is already named {old}"));
        }
        let file = self.check_free(new, Some(&old))?;
        let project = self.project.as_mut().expect("checked");
        let path = project.root.join(&file);
        std::fs::rename(project.root.join(crate::spaces::file_of(&old)), &path)
            .map_err(|e| format!("couldn't rename {old}: {e}"))?;
        project.spaces.renamed(&project.vfs, &old, new);
        let seen = Fingerprint::of(&path);
        self.file = Some((path, seen));
        self.delete.disarm();
        Ok(())
    }

    /// Delete: the first press asks for a second, which within
    /// [`ConfirmDelete::SECS`] deletes the open space's file and opens the
    /// default space. There is no undo. Refused for the default space; when
    /// the file can't be deleted, the space stays open and playing.
    pub(crate) fn press_delete(&mut self) -> Result<Deleting, String> {
        let (Space::Named(name), Some(project)) = (self.space().clone(), &self.project) else {
            self.delete.disarm();
            return Err("the default space can't be deleted".into());
        };
        let file = crate::spaces::file_of(&name);
        if !self.delete.press() {
            return Ok(Deleting::Asked(file));
        }
        std::fs::remove_file(project.root.join(&file))
            .map_err(|e| format!("couldn't delete {file}: {e}"))?;
        // Switched away before the reload, which would warn that the
        // playing space's file was removed.
        self.open_space(&Space::Default)?;
        self.poll();
        Ok(Deleting::Deleted(file))
    }

    /// Whether a first Delete press waits for its second.
    pub(crate) fn delete_armed(&self) -> bool {
        self.delete.is_armed()
    }

    /// Counts down an unconfirmed Delete press by `dt` seconds.
    pub(crate) fn tick(&mut self, dt: f32) {
        self.delete.tick(dt);
    }

    /// The file of a new space `name`, or why the name can't be had: it
    /// isn't a file stem, or a space other than `renaming` has it in any
    /// letter case (as macOS and Windows file systems compare them).
    /// The default space's label, `default`, is taken too.
    fn check_free(&mut self, name: &str, renaming: Option<&str>) -> Result<String, String> {
        let Some(project) = &mut self.project else {
            return Err("no project is open".into());
        };
        if !super::editor_file::is_file_name(name) {
            return Err(format!(
                "\"{name}\" isn't a space name: use letters, digits, _ and -"
            ));
        }
        // Names on disk now, not as last polled.
        project.spaces.reload_if_changed(&project.vfs);
        let taken = name.eq_ignore_ascii_case(Space::Default.label())
            || project
                .spaces
                .names()
                .any(|n| Some(n) != renaming && n.eq_ignore_ascii_case(name));
        if taken {
            return Err(format!("a space named {name} already exists"));
        }
        Ok(crate::spaces::file_of(name))
    }

    /// Reads the open space's file into a fresh document; the reader's
    /// warnings.
    fn reopen(&mut self) -> Vec<String> {
        let Some(project) = &self.project else {
            return Vec::new();
        };
        let file = project.spaces.playing().file();
        let path = project.root.join(&file);
        let seen = Fingerprint::of(&path);
        let text = std::fs::read_to_string(&path).ok();
        let (doc, warnings) = SendsDoc::open_file(&file, text.as_deref());
        self.file = Some((path, seen));
        self.doc = doc;
        // An armed delete was for the space that was open.
        self.delete.disarm();
        warnings
    }

    pub(crate) fn doc(&self) -> &SendsDoc {
        &self.doc
    }

    /// Runs `command` on the document and saves the open space's file when
    /// it finished a change. The error is the toast: a refusal, or a
    /// failed write.
    pub(crate) fn run(&mut self, command: Command) -> Result<(), String> {
        if !self.doc.run(command)? {
            return Ok(());
        }
        let Some((path, seen)) = &mut self.file else {
            return Ok(());
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let written = std::fs::write(&*path, write(self.doc.sends()));
        *seen = Fingerprint::of(path);
        written.map_err(|e| format!("couldn't save {}: {e}", self.space().file()))
    }

    /// **Live reload**: the spaces re-read their changed files (the open
    /// one reaching the mixer), and when something else wrote (or
    /// removed) the open space's file since the tab last read or wrote
    /// it, the tab reopens it, dropping the undo history, and returns the
    /// reader's warnings.
    pub(crate) fn poll(&mut self) -> Option<Vec<String>> {
        let project = self.project.as_mut()?;
        for file in project.spaces.reload_if_changed(&project.vfs) {
            crate::msg::info!("tools reloaded {file}");
        }
        let (path, seen) = self.file.as_mut()?;
        let now = Fingerprint::of(path);
        if now == *seen {
            return None;
        }
        // A removed space keeps playing, so its settings stay open.
        if let Space::Named(_) = project.spaces.playing()
            && now.is_missing()
        {
            *seen = now;
            let file = project.spaces.playing().file();
            return Some(vec![format!("{file} was removed; an edit saves it again")]);
        }
        Some(self.reopen())
    }
}

/// The text of a space file setting `sends`: every setting, by section.
pub(crate) fn write(sends: &Sends) -> String {
    let mut text = format!("{HEADER}return {{\n");
    for section in Section::ALL {
        let fields: Vec<String> = SETTINGS
            .iter()
            .filter(|s| s.section == section)
            .map(|s| format!("{} = {}", s.key, format_number(s.get(sends))))
            .collect();
        let key = section.key();
        text.push_str(&format!("  {key} = {{ {} }},\n", fields.join(", ")));
    }
    text.push_str("}\n");
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sends;
    use crate::spaces::test_support::test_mixer;

    #[test]
    fn written_defaults_read_back_the_same_with_no_warnings() {
        let (read, warnings) = sends::read(&write(&Sends::default()));
        assert_eq!(read, Sends::default());
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn with_no_file_it_opens_the_defaults_for_editing() {
        let (doc, warnings) = SendsDoc::open(None);
        assert_eq!(*doc.sends(), Sends::default());
        assert_eq!(doc.read_only(), None);
        assert!(warnings.is_empty());
    }

    #[test]
    fn it_opens_the_projects_settings_and_their_warnings() {
        let (doc, warnings) = SendsDoc::open(Some(
            "return { reverb = { decay = 0.9 }, delay = { time = 5000 } }",
        ));
        assert_eq!(doc.sends().reverb.decay, 0.9);
        assert_eq!(doc.sends().delay.time_ms, 300.0);
        assert_eq!(doc.read_only(), None);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
    }

    #[test]
    fn a_file_that_is_not_plain_data_opens_read_only_with_its_settings() {
        let text = "local level = 0.25\nreturn { reverb = { level = level } }";
        let (doc, _) = SendsDoc::open(Some(text));
        assert_eq!(doc.sends().reverb.level, 0.25);
        assert!(doc.read_only().is_some_and(|r| !r.is_empty()));
    }

    #[test]
    fn its_own_file_opens_for_editing() {
        let (doc, warnings) = SendsDoc::open(Some(&write(&Sends::default())));
        assert_eq!(doc.read_only(), None);
        assert!(warnings.is_empty());
    }

    fn turn(knob: Knob, travel: f32) -> Command {
        Command::Turn {
            knob,
            travel,
            fine: false,
            snap: false,
        }
    }

    /// Drags `knob` by `travel` as one gesture; whether it asked for a save.
    fn drag(doc: &mut SendsDoc, knob: Knob, travel: f32) -> bool {
        assert_eq!(doc.run(Command::Begin), Ok(false));
        assert_eq!(doc.run(turn(knob, travel)), Ok(false));
        doc.run(Command::End).unwrap()
    }

    #[test]
    fn a_drag_turns_its_knob_and_asks_for_one_save_when_it_ends() {
        let (mut doc, _) = SendsDoc::open(None);
        assert!(drag(&mut doc, Knob::ReverbDecay, 0.25));
        assert_eq!(doc.sends().reverb.decay, 0.75);
        assert_eq!(doc.sends().delay, Sends::default().delay);
    }

    #[test]
    fn knobs_stay_inside_their_settings_ranges() {
        let (mut doc, _) = SendsDoc::open(None);
        drag(&mut doc, Knob::ReverbLevel, 2.0);
        drag(&mut doc, Knob::DelayTime, -2.0);
        drag(&mut doc, Knob::DelayWidth, 2.0);
        assert_eq!(doc.sends().reverb.level, 1.0);
        assert_eq!(doc.sends().delay.time_ms, 1.0);
        drag(&mut doc, Knob::DelayTime, 2.0);
        assert_eq!(doc.sends().delay.time_ms, 2000.0);
    }

    #[test]
    fn a_drag_that_changes_nothing_asks_for_no_save() {
        let (mut doc, _) = SendsDoc::open(None);
        assert!(!drag(&mut doc, Knob::DelayWidth, 0.5));
        assert!(!doc.can_undo());
    }

    #[test]
    fn right_click_resets_a_knob_to_its_default() {
        let (mut doc, _) = SendsDoc::open(Some("return { delay = { feedback = 0.9 } }"));
        assert_eq!(doc.run(Command::Reset(Knob::DelayFeedback)), Ok(true));
        assert_eq!(doc.sends().delay.feedback, 0.4);
    }

    #[test]
    fn a_typed_value_is_set_inside_the_range() {
        let (mut doc, _) = SendsDoc::open(None);
        assert_eq!(doc.run(Command::Set(Knob::DelayTime, 125.0)), Ok(true));
        assert_eq!(doc.run(Command::Set(Knob::ReverbTone, 7.0)), Ok(true));
        assert_eq!(doc.sends().delay.time_ms, 125.0);
        assert_eq!(doc.sends().reverb.tone, 1.0);
    }

    #[test]
    fn typed_text_parses_as_a_number_or_not_at_all() {
        assert_eq!(parse_value(" 450 "), Some(450.0));
        assert_eq!(parse_value("0.3"), Some(0.3));
        assert_eq!(parse_value("loud"), None);
        assert_eq!(parse_value("nan"), None);
    }

    #[test]
    fn each_knob_turns_the_setting_of_its_name() {
        let names: Vec<String> = Knob::ALL
            .iter()
            .map(|k| format!("{}.{}", k.section().key(), k.key()))
            .collect();
        assert_eq!(
            names,
            [
                "reverb.decay",
                "reverb.tone",
                "reverb.level",
                "delay.time",
                "delay.feedback",
                "delay.tone",
                "delay.width",
                "delay.level",
            ]
        );
    }

    mod spaces {
        use super::*;
        use crate::spaces::test_support::{CAVE, HALL, heard, named, project};
        use std::fs;
        use std::time::{Duration, SystemTime};
        use tempfile::TempDir;

        /// The labels of the spaces the picker lists, in its order.
        fn listed(editor: &SendsEditor) -> Vec<String> {
            editor
                .spaces()
                .iter()
                .map(|s| s.label().to_string())
                .collect()
        }

        #[test]
        fn the_picker_lists_the_default_then_the_spaces_by_name() {
            let dir = project(&[("sends/hall.lua", HALL), ("sends/cave.lua", CAVE)]);
            let (editor, _) = SendsEditor::open(Some(dir.path()), test_mixer());
            assert_eq!(listed(&editor), ["default", "cave", "hall"]);
            assert_eq!(
                *editor.space(),
                Space::Default,
                "the default space opens first"
            );
        }

        #[test]
        fn opening_a_space_hands_its_settings_to_the_mixer_and_edits_them() {
            let dir = project(&[(sends::FILE, HALL), ("sends/cave.lua", CAVE)]);
            let mixer = test_mixer();
            let (mut editor, _) = SendsEditor::open(Some(dir.path()), mixer);
            assert_eq!(heard(mixer).reverb.decay, 0.9, "the default plays first");

            assert_eq!(editor.open_space(&named("cave")), Ok(Vec::new()));
            assert_eq!(*editor.space(), named("cave"));
            assert_eq!(heard(mixer).delay.time_ms, 900.0);
            assert_eq!(heard(mixer).reverb, Sends::default().reverb);
            assert_eq!(editor.doc().sends().delay.time_ms, 900.0);

            editor.open_space(&Space::Default).unwrap();
            assert_eq!(heard(mixer).reverb.decay, 0.9);
            assert_eq!(editor.doc().sends().reverb.decay, 0.9);
        }

        #[test]
        fn opening_a_space_drops_the_last_ones_undo_history() {
            let dir = project(&[("sends/cave.lua", CAVE)]);
            let (mut editor, _) = SendsEditor::open(Some(dir.path()), test_mixer());
            editor.run(Command::Set(Knob::ReverbDecay, 0.2)).unwrap();
            editor.open_space(&named("cave")).unwrap();
            assert!(!editor.doc().can_undo());
        }

        #[test]
        fn an_unknown_space_is_refused_and_changes_nothing() {
            let dir = project(&[("sends/cave.lua", CAVE)]);
            let mixer = test_mixer();
            let (mut editor, _) = SendsEditor::open(Some(dir.path()), mixer);
            editor.open_space(&named("cave")).unwrap();
            assert!(editor.open_space(&named("cvae")).is_err());
            assert_eq!(*editor.space(), named("cave"));
            assert_eq!(heard(mixer).delay.time_ms, 900.0);
        }

        #[test]
        fn with_no_project_only_the_default_is_listed() {
            let (mut editor, _) = SendsEditor::open(None, test_mixer());
            assert_eq!(listed(&editor), ["default"]);
            assert!(editor.open_space(&Space::Default).is_err());
        }

        fn text(dir: &TempDir, path: &str) -> Option<String> {
            fs::read_to_string(dir.path().join(path)).ok()
        }

        #[test]
        fn edits_save_to_the_open_spaces_own_file() {
            let dir = project(&[(sends::FILE, HALL), ("sends/cave.lua", CAVE)]);
            let (mut editor, _) = SendsEditor::open(Some(dir.path()), test_mixer());
            editor.open_space(&named("cave")).unwrap();
            editor.run(Command::Set(Knob::DelayLevel, 0.1)).unwrap();

            assert_eq!(text(&dir, sends::FILE).as_deref(), Some(HALL));
            let (cave, warnings) = sends::read(&text(&dir, "sends/cave.lua").unwrap());
            assert!(warnings.is_empty(), "{warnings:?}");
            assert_eq!(cave.delay.time_ms, 900.0);
            assert_eq!(cave.delay.level, 0.1);
        }

        #[test]
        fn a_space_that_isnt_plain_data_opens_read_only_and_is_never_overwritten() {
            let odd = "local t = 120\nreturn { delay = { time = t } }\n";
            let dir = project(&[("sends/cave.lua", odd)]);
            let mixer = test_mixer();
            let (mut editor, _) = SendsEditor::open(Some(dir.path()), mixer);
            editor.open_space(&named("cave")).unwrap();
            assert!(editor.doc().read_only().is_some());
            assert_eq!(heard(mixer).delay.time_ms, 120.0, "it still plays");
            assert!(editor.run(Command::Reset(Knob::DelayTime)).is_err());
            assert_eq!(text(&dir, "sends/cave.lua").as_deref(), Some(odd));
        }

        #[test]
        fn a_space_changed_outside_the_tab_is_reread() {
            let dir = project(&[("sends/cave.lua", CAVE)]);
            let (mut editor, _) = SendsEditor::open(Some(dir.path()), test_mixer());
            editor.open_space(&named("cave")).unwrap();
            editor.run(Command::Set(Knob::ReverbDecay, 0.2)).unwrap();
            assert_eq!(editor.poll(), None, "its own save isn't an outside change");

            let path = dir.path().join("sends/cave.lua");
            fs::write(&path, "return { delay = { time = 40, bogus = 1 } }").unwrap();
            crate::vfs::touch(&path, SystemTime::UNIX_EPOCH + Duration::from_secs(1));
            let warnings = editor.poll().expect("reopened");
            assert_eq!(warnings.len(), 1, "{warnings:?}");
            assert_eq!(*editor.space(), named("cave"));
            assert_eq!(editor.doc().sends().delay.time_ms, 40.0);
            assert!(!editor.doc().can_undo());
        }

        #[test]
        fn an_edit_reaches_the_mixer_once_the_spaces_reload() {
            let dir = project(&[("sends/cave.lua", CAVE)]);
            let mixer = test_mixer();
            let (mut editor, _) = SendsEditor::open(Some(dir.path()), mixer);
            editor.open_space(&named("cave")).unwrap();
            editor.run(Command::Set(Knob::DelayLevel, 0.1)).unwrap();
            // A save within the same mtime tick reads as unchanged.
            let path = dir.path().join("sends/cave.lua");
            crate::vfs::touch(&path, SystemTime::UNIX_EPOCH + Duration::from_secs(7));
            editor.poll();
            assert_eq!(heard(mixer).delay.level, 0.1);
        }

        #[test]
        fn removing_the_open_spaces_file_keeps_its_settings_open_and_warns() {
            let dir = project(&[("sends/cave.lua", CAVE)]);
            let mixer = test_mixer();
            let (mut editor, _) = SendsEditor::open(Some(dir.path()), mixer);
            editor.open_space(&named("cave")).unwrap();
            fs::remove_file(dir.path().join("sends/cave.lua")).unwrap();
            let warnings = editor.poll().expect("noticed");
            assert_eq!(
                warnings,
                ["sends/cave.lua was removed; an edit saves it again"]
            );
            assert_eq!(*editor.space(), named("cave"));
            assert_eq!(editor.doc().sends().delay.time_ms, 900.0);
            assert_eq!(heard(mixer).delay.time_ms, 900.0);
            assert_eq!(editor.poll(), None);

            editor.run(Command::Set(Knob::DelayLevel, 0.1)).unwrap();
            assert!(text(&dir, "sends/cave.lua").is_some());
        }

        #[test]
        fn new_copies_the_open_space_under_its_name_and_opens_it() {
            let dir = project(&[("sends/cave.lua", CAVE)]);
            let mixer = test_mixer();
            let (mut editor, _) = SendsEditor::open(Some(dir.path()), mixer);
            editor.open_space(&named("cave")).unwrap();
            editor.run(Command::Set(Knob::DelayLevel, 0.1)).unwrap();

            assert_eq!(editor.new_space("deep_cave"), Ok(Vec::new()));
            assert_eq!(*editor.space(), named("deep_cave"));
            assert_eq!(listed(&editor), ["default", "cave", "deep_cave"]);
            let (copy, warnings) = sends::read(&text(&dir, "sends/deep_cave.lua").unwrap());
            assert!(warnings.is_empty(), "{warnings:?}");
            assert_eq!(copy.delay.time_ms, 900.0);
            assert_eq!(copy.delay.level, 0.1);
            assert_eq!(heard(mixer).delay.level, 0.1);
            assert!(!editor.doc().can_undo());

            // Edits now go to the copy, not the space it came from.
            editor.run(Command::Set(Knob::DelayTime, 50.0)).unwrap();
            let (cave, _) = sends::read(&text(&dir, "sends/cave.lua").unwrap());
            assert_eq!(cave.delay.time_ms, 900.0);
        }

        #[test]
        fn new_and_rename_refuse_a_taken_or_bad_name_and_change_nothing() {
            let dir = project(&[("sends/cave.lua", CAVE), ("sends/hall.lua", HALL)]);
            let (mut editor, _) = SendsEditor::open(Some(dir.path()), test_mixer());
            editor.open_space(&named("cave")).unwrap();
            for name in ["hall", "HALL", "default", "", "deep cave", "a/b", "x.y"] {
                assert!(editor.new_space(name).is_err(), "new {name:?}");
                assert!(editor.rename_space(name).is_err(), "rename {name:?}");
            }
            assert_eq!(
                editor.new_space("Hall"),
                Err("a space named Hall already exists".into())
            );
            assert_eq!(listed(&editor), ["default", "cave", "hall"]);
            assert_eq!(*editor.space(), named("cave"));
            assert_eq!(text(&dir, "sends/cave.lua").as_deref(), Some(CAVE));
            assert_eq!(text(&dir, "sends/hall.lua").as_deref(), Some(HALL));
        }

        #[test]
        fn new_needs_a_project() {
            let (mut editor, _) = SendsEditor::open(None, test_mixer());
            assert!(editor.new_space("cave").is_err());
        }

        #[test]
        fn rename_moves_the_file_and_keeps_it_open_with_its_undo() {
            let dir = project(&[("sends/cave.lua", CAVE)]);
            let mixer = test_mixer();
            let (mut editor, _) = SendsEditor::open(Some(dir.path()), mixer);
            editor.open_space(&named("cave")).unwrap();
            editor.run(Command::Set(Knob::DelayLevel, 0.1)).unwrap();
            let saved = text(&dir, "sends/cave.lua");

            assert_eq!(editor.rename_space("grotto"), Ok(()));
            assert_eq!(*editor.space(), named("grotto"));
            assert_eq!(listed(&editor), ["default", "grotto"]);
            assert_eq!(text(&dir, "sends/cave.lua"), None);
            assert_eq!(text(&dir, "sends/grotto.lua"), saved);
            assert!(editor.doc().can_undo());
            assert_eq!(editor.poll(), None, "the move isn't an outside change");
            assert_eq!(heard(mixer).delay.level, 0.1);

            editor.run(Command::Undo).unwrap();
            let (grotto, _) = sends::read(&text(&dir, "sends/grotto.lua").unwrap());
            assert_eq!(grotto.delay.level, 0.5);
            assert_eq!(text(&dir, "sends/cave.lua"), None);
        }

        #[test]
        fn rename_can_change_only_the_letter_case() {
            let dir = project(&[("sends/cave.lua", CAVE)]);
            let (mut editor, _) = SendsEditor::open(Some(dir.path()), test_mixer());
            editor.open_space(&named("cave")).unwrap();
            assert_eq!(editor.rename_space("Cave"), Ok(()));
            assert_eq!(listed(&editor), ["default", "Cave"]);
            assert_eq!(text(&dir, "sends/Cave.lua").as_deref(), Some(CAVE));
        }

        #[test]
        fn the_default_space_cant_be_renamed() {
            let dir = project(&[(sends::FILE, HALL)]);
            let (mut editor, _) = SendsEditor::open(Some(dir.path()), test_mixer());
            assert!(editor.rename_space("hall").is_err());
            assert_eq!(listed(&editor), ["default"]);
            assert_eq!(text(&dir, sends::FILE).as_deref(), Some(HALL));
        }

        #[test]
        fn delete_asks_once_then_removes_the_file_and_opens_the_default() {
            let dir = project(&[(sends::FILE, HALL), ("sends/cave.lua", CAVE)]);
            let mixer = test_mixer();
            let (mut editor, _) = SendsEditor::open(Some(dir.path()), mixer);
            editor.open_space(&named("cave")).unwrap();

            assert_eq!(
                editor.press_delete(),
                Ok(Deleting::Asked("sends/cave.lua".into()))
            );
            assert!(editor.delete_armed());
            assert!(text(&dir, "sends/cave.lua").is_some(), "not yet");
            assert_eq!(
                editor.press_delete(),
                Ok(Deleting::Deleted("sends/cave.lua".into()))
            );
            assert!(!editor.delete_armed());
            assert_eq!(text(&dir, "sends/cave.lua"), None);
            assert_eq!(listed(&editor), ["default"]);
            assert_eq!(*editor.space(), Space::Default);
            assert_eq!(editor.doc().sends().reverb.decay, 0.9);
            assert_eq!(heard(mixer).reverb.decay, 0.9);
            assert_eq!(heard(mixer).delay, Sends::default().delay);
            assert_eq!(editor.poll(), None);
        }

        #[test]
        fn an_unconfirmed_delete_lapses_or_is_forgotten_on_opening_another_space() {
            let dir = project(&[("sends/cave.lua", CAVE), ("sends/hall.lua", HALL)]);
            let (mut editor, _) = SendsEditor::open(Some(dir.path()), test_mixer());
            editor.open_space(&named("cave")).unwrap();
            editor.press_delete().unwrap();
            editor.tick(ConfirmDelete::SECS + 0.1);
            assert!(matches!(editor.press_delete(), Ok(Deleting::Asked(_))));

            editor.open_space(&named("hall")).unwrap();
            assert!(!editor.delete_armed());
            assert!(matches!(editor.press_delete(), Ok(Deleting::Asked(_))));
            assert!(text(&dir, "sends/cave.lua").is_some());
            assert!(text(&dir, "sends/hall.lua").is_some());
        }

        #[test]
        fn delete_is_refused_for_the_default_space() {
            let dir = project(&[(sends::FILE, HALL)]);
            let (mut editor, _) = SendsEditor::open(Some(dir.path()), test_mixer());
            assert!(editor.press_delete().is_err());
            assert!(!editor.delete_armed());
            assert!(editor.press_delete().is_err());
            assert_eq!(text(&dir, sends::FILE).as_deref(), Some(HALL));
        }

        #[test]
        fn a_spaces_warnings_name_its_own_file() {
            let bad = "return { delay = { time = -1 } }";
            let dir = project(&[("sends/cave.lua", bad)]);
            let (mut editor, _) = SendsEditor::open(Some(dir.path()), test_mixer());
            assert_eq!(
                editor.open_space(&named("cave")),
                Ok(vec![
                    "sends/cave.lua: `delay.time` is -1, outside 1-2000; using 300".into()
                ])
            );
        }

        #[cfg(unix)]
        #[test]
        fn a_delete_that_fails_keeps_the_space_open_and_playing() {
            use std::os::unix::fs::PermissionsExt;
            let dir = project(&[(sends::FILE, HALL), ("sends/cave.lua", CAVE)]);
            let mixer = test_mixer();
            let (mut editor, _) = SendsEditor::open(Some(dir.path()), mixer);
            editor.open_space(&named("cave")).unwrap();
            editor.run(Command::Set(Knob::DelayLevel, 0.1)).unwrap();

            // A folder its files can't be removed from.
            let folder = dir.path().join(crate::spaces::DIR);
            let set_mode = |mode| fs::set_permissions(&folder, fs::Permissions::from_mode(mode));
            set_mode(0o555).unwrap();
            editor.press_delete().unwrap();
            let refused = editor.press_delete();
            set_mode(0o755).unwrap();

            let refused = refused.unwrap_err();
            assert!(
                refused.starts_with("couldn't delete sends/cave.lua: "),
                "{refused}"
            );
            assert!(text(&dir, "sends/cave.lua").is_some());
            assert_eq!(*editor.space(), named("cave"));
            assert_eq!(heard(mixer).delay.time_ms, 900.0);
            assert!(editor.doc().can_undo(), "its edits are still open");
        }
    }

    #[test]
    fn undo_takes_back_a_whole_gesture_and_asks_for_a_save() {
        let (mut doc, _) = SendsDoc::open(None);
        doc.run(Command::Begin).unwrap();
        doc.run(turn(Knob::ReverbDecay, 0.1)).unwrap();
        doc.run(turn(Knob::ReverbDecay, 0.1)).unwrap();
        doc.run(Command::End).unwrap();
        doc.run(Command::Reset(Knob::ReverbDecay)).unwrap();
        assert_eq!(doc.run(Command::Undo), Ok(true));
        assert!((doc.sends().reverb.decay - 0.7).abs() < 1e-6);
        assert_eq!(doc.run(Command::Undo), Ok(true));
        assert_eq!(*doc.sends(), Sends::default());
        assert!(!doc.can_undo());
        assert_eq!(doc.run(Command::Undo), Ok(false));
    }

    #[test]
    fn a_read_only_file_refuses_every_edit_and_says_why() {
        let (mut doc, _) = SendsDoc::open(Some("return nil"));
        let refusal = doc.run(Command::Reset(Knob::DelayLevel)).unwrap_err();
        assert!(refusal.starts_with("read-only: "), "{refusal}");
        assert!(doc.run(Command::Begin).is_err());
    }

    #[test]
    fn every_turned_knob_saves_a_file_that_reads_back_the_same() {
        let (mut doc, _) = SendsDoc::open(None);
        for (i, knob) in Knob::ALL.into_iter().enumerate() {
            drag(&mut doc, knob, 0.037 * (i as f32 + 1.0) - 0.2);
        }
        assert_ne!(*doc.sends(), Sends::default());
        let (read, warnings) = sends::read(&write(doc.sends()));
        assert_eq!(read, *doc.sends());
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    mod project_file {
        use super::*;
        use crate::vfs::FsBacked;
        use std::fs;
        use std::time::{Duration, SystemTime};
        use tempfile::TempDir;

        fn project(sends: Option<&str>) -> TempDir {
            let dir = TempDir::new().unwrap();
            fs::write(dir.path().join("main.lua"), "function _init() end").unwrap();
            if let Some(text) = sends {
                fs::write(dir.path().join(sends::FILE), text).unwrap();
            }
            dir
        }

        fn file_text(dir: &TempDir) -> Option<String> {
            fs::read_to_string(dir.path().join(sends::FILE)).ok()
        }

        #[test]
        fn it_opens_the_projects_file_and_writes_nothing_until_a_change() {
            let dir = project(None);
            let (editor, warnings) = SendsEditor::open(Some(dir.path()), test_mixer());
            assert_eq!(*editor.doc().sends(), Sends::default());
            assert!(warnings.is_empty());
            assert_eq!(file_text(&dir), None);

            let dir = project(Some("return { delay = { time = 120 } }"));
            let (editor, _) = SendsEditor::open(Some(dir.path()), test_mixer());
            assert_eq!(editor.doc().sends().delay.time_ms, 120.0);
        }

        #[test]
        fn a_finished_change_saves_a_file_the_game_reads_the_same() {
            let dir = project(None);
            let (mut editor, _) = SendsEditor::open(Some(dir.path()), test_mixer());
            editor.run(Command::Begin).unwrap();
            editor.run(turn(Knob::DelayFeedback, 0.3)).unwrap();
            assert_eq!(file_text(&dir), None, "no save mid-drag");
            editor.run(Command::End).unwrap();
            editor.run(Command::Set(Knob::DelayTime, 480.0)).unwrap();

            let vfs = FsBacked::from_project_dir(dir.path().to_path_buf());
            assert_eq!(
                crate::spaces::read_space(&vfs, sends::FILE),
                *editor.doc().sends()
            );
            let (_, warnings) = sends::read(&file_text(&dir).unwrap());
            assert!(warnings.is_empty(), "{warnings:?}");
        }

        #[test]
        fn a_read_only_file_is_never_overwritten() {
            let text = "local t = { reverb = { level = 1 } }\nreturn t\n";
            let dir = project(Some(text));
            let (mut editor, _) = SendsEditor::open(Some(dir.path()), test_mixer());
            assert!(editor.run(Command::Reset(Knob::ReverbLevel)).is_err());
            assert_eq!(file_text(&dir).as_deref(), Some(text));
        }

        #[test]
        fn with_no_project_every_edit_is_refused() {
            let (mut editor, _) = SendsEditor::open(None, test_mixer());
            assert_eq!(*editor.doc().sends(), Sends::default());
            assert!(editor.run(Command::Reset(Knob::ReverbLevel)).is_err());
        }

        #[test]
        fn an_outside_change_reopens_the_file_and_its_own_save_does_not() {
            let dir = project(None);
            let (mut editor, _) = SendsEditor::open(Some(dir.path()), test_mixer());
            editor.run(Command::Set(Knob::ReverbDecay, 0.2)).unwrap();
            assert_eq!(editor.poll(), None);
            assert!(editor.doc().can_undo());

            let path = dir.path().join(sends::FILE);
            fs::write(&path, "return { reverb = { decay = 0.95, bogus = 1 } }").unwrap();
            crate::vfs::touch(&path, SystemTime::UNIX_EPOCH + Duration::from_secs(1));
            let warnings = editor.poll().expect("reopened");
            assert_eq!(warnings.len(), 1, "{warnings:?}");
            assert_eq!(editor.doc().sends().reverb.decay, 0.95);
            assert!(!editor.doc().can_undo());
            assert_eq!(editor.poll(), None);
        }
    }

    #[test]
    fn the_written_file_is_the_documented_format() {
        assert_eq!(
            write(&Sends::default()),
            "\
-- Sends settings written by the nekomata tools window.
-- Hand edits that aren't plain data are lost when the tools save.
return {
  reverb = { decay = 0.5, tone = 0.5, level = 0.5 },
  delay = { time = 300, feedback = 0.4, tone = 0.5, width = 1, level = 0.5 },
}
"
        );
    }
}
