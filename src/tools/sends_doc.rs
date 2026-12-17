//! The Sends tab's document: the project's `sends.lua` as the tab sees it.
//! No drawing: [`SendsDoc`] holds the settings, their undo history and
//! the edits the knobs make, [`write()`] turns them back into file text,
//! and [`SendsEditor`] ties a document to the project's file, saving every
//! finished change and reopening the file when something else writes it.
//!
//! A file is opened with the game's own reader ([`crate::sends::read`]),
//! so the tab and the game can't disagree about the settings. One that
//! isn't plain data (checked by the restricted loader, never run for that)
//! opens read-only and is never overwritten. The tab writes every setting,
//! as plain data under a header comment.

use super::editor_file::Fingerprint;
use super::encoder::geometry::{self, Curve, Scale, Snap};
use super::instrument_doc::format_number;
use crate::plaits::{DELAY_MAX_TIME_MS, DELAY_MIN_TIME_MS};
use crate::sends::Sends;
use std::path::{Path, PathBuf};

/// The first lines of every `sends.lua` the tab writes.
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

    /// The file's section holding the setting: `reverb` or `delay`.
    pub(crate) fn section(self) -> &'static str {
        match self {
            Knob::ReverbDecay | Knob::ReverbTone | Knob::ReverbLevel => "reverb",
            _ => "delay",
        }
    }

    /// The setting's key in its section.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Knob::ReverbDecay => "decay",
            Knob::DelayTime => "time",
            Knob::DelayFeedback => "feedback",
            Knob::DelayWidth => "width",
            Knob::ReverbTone | Knob::DelayTone => "tone",
            Knob::ReverbLevel | Knob::DelayLevel => "level",
        }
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

    /// The setting's range, as the reader takes it.
    fn limits(self) -> (f32, f32) {
        match self {
            Knob::DelayTime => (DELAY_MIN_TIME_MS, DELAY_MAX_TIME_MS),
            _ => (0.0, 1.0),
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

    /// A typed value, `None` when it's no number.
    pub(crate) fn parse(self, text: &str) -> Option<f32> {
        text.trim().parse::<f32>().ok().filter(|v| v.is_finite())
    }

    /// The setting's value in `sends`.
    pub(crate) fn get(self, sends: &Sends) -> f32 {
        let (r, d) = (&sends.reverb, &sends.delay);
        match self {
            Knob::ReverbDecay => r.decay,
            Knob::ReverbTone => r.tone,
            Knob::ReverbLevel => r.level,
            Knob::DelayTime => d.time_ms,
            Knob::DelayFeedback => d.feedback,
            Knob::DelayTone => d.tone,
            Knob::DelayWidth => d.width,
            Knob::DelayLevel => d.level,
        }
    }

    /// Sets the setting in `sends` to `v`, kept inside its range.
    fn set(self, sends: &mut Sends, v: f32) {
        let (min, max) = self.limits();
        let (r, d) = (&mut sends.reverb, &mut sends.delay);
        let field = match self {
            Knob::ReverbDecay => &mut r.decay,
            Knob::ReverbTone => &mut r.tone,
            Knob::ReverbLevel => &mut r.level,
            Knob::DelayTime => &mut d.time_ms,
            Knob::DelayFeedback => &mut d.feedback,
            Knob::DelayTone => &mut d.tone,
            Knob::DelayWidth => &mut d.width,
            Knob::DelayLevel => &mut d.level,
        };
        *field = v.clamp(min, max);
    }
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
    /// Opens a `sends.lua`'s `text`, or the defaults when there's no file,
    /// with the reader's warnings. A file that isn't plain data shows its
    /// settings but opens read-only, so a save never loses it.
    pub(crate) fn open(text: Option<&str>) -> (Self, Vec<String>) {
        let Some(text) = text else {
            return (Self::new(Sends::default(), None), Vec::new());
        };
        let read_only = super::restricted_loader::read_plain(text).err();
        let (sends, warnings) = crate::sends::read(text);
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

/// The project's `sends.lua` open in the tab: the document, saved at
/// every finished change, and reopened when something else writes the
/// file.
pub(crate) struct SendsEditor {
    /// The file and how it looked when last read or written; `None` with
    /// no project open.
    file: Option<(PathBuf, Fingerprint)>,
    doc: SendsDoc,
}

impl SendsEditor {
    /// Opens the `sends.lua` of the project at `project`, with the
    /// reader's warnings. With no project, the defaults show read-only.
    pub(crate) fn open(project: Option<&Path>) -> (Self, Vec<String>) {
        let Some(project) = project else {
            let doc = SendsDoc::new(Sends::default(), Some("no project is open".into()));
            return (SendsEditor { file: None, doc }, Vec::new());
        };
        let path = project.join(crate::sends::FILE);
        let seen = Fingerprint::of(&path);
        let text = std::fs::read_to_string(&path).ok();
        let (doc, warnings) = SendsDoc::open(text.as_deref());
        let editor = SendsEditor {
            file: Some((path, seen)),
            doc,
        };
        (editor, warnings)
    }

    pub(crate) fn doc(&self) -> &SendsDoc {
        &self.doc
    }

    /// Runs `command` on the document and saves the file when it finished
    /// a change. The error is the toast: a refusal, or a failed write.
    pub(crate) fn run(&mut self, command: Command) -> Result<(), String> {
        if !self.doc.run(command)? {
            return Ok(());
        }
        let Some((path, seen)) = &mut self.file else {
            return Ok(());
        };
        let written = std::fs::write(&*path, write(self.doc.sends()));
        *seen = Fingerprint::of(path);
        written.map_err(|e| format!("couldn't save {}: {e}", crate::sends::FILE))
    }

    /// **Live reload**: when something else wrote (or removed) the file
    /// since the tab last read or wrote it, reopens it, dropping the undo
    /// history, and returns the reader's warnings.
    pub(crate) fn poll(&mut self) -> Option<Vec<String>> {
        let (path, seen) = self.file.as_ref()?;
        if Fingerprint::of(path) == *seen {
            return None;
        }
        let project = path.parent().map(Path::to_path_buf);
        let (editor, warnings) = Self::open(project.as_deref());
        *self = editor;
        Some(warnings)
    }
}

/// The text of a `sends.lua` setting `sends`: every setting, by section.
pub(crate) fn write(sends: &Sends) -> String {
    let mut text = format!("{HEADER}return {{\n");
    for section in ["reverb", "delay"] {
        let fields: Vec<String> = Knob::ALL
            .iter()
            .filter(|k| k.section() == section)
            .map(|k| format!("{} = {}", k.key(), format_number(k.get(sends))))
            .collect();
        text.push_str(&format!("  {section} = {{ {} }},\n", fields.join(", ")));
    }
    text.push_str("}\n");
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sends;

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
        assert_eq!(Knob::DelayTime.parse(" 450 "), Some(450.0));
        assert_eq!(Knob::ReverbLevel.parse("0.3"), Some(0.3));
        assert_eq!(Knob::ReverbLevel.parse("loud"), None);
        assert_eq!(Knob::ReverbLevel.parse("nan"), None);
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
            let (editor, warnings) = SendsEditor::open(Some(dir.path()));
            assert_eq!(*editor.doc().sends(), Sends::default());
            assert!(warnings.is_empty());
            assert_eq!(file_text(&dir), None);

            let dir = project(Some("return { delay = { time = 120 } }"));
            let (editor, _) = SendsEditor::open(Some(dir.path()));
            assert_eq!(editor.doc().sends().delay.time_ms, 120.0);
        }

        #[test]
        fn a_finished_change_saves_a_file_the_game_reads_the_same() {
            let dir = project(None);
            let (mut editor, _) = SendsEditor::open(Some(dir.path()));
            editor.run(Command::Begin).unwrap();
            editor.run(turn(Knob::DelayFeedback, 0.3)).unwrap();
            assert_eq!(file_text(&dir), None, "no save mid-drag");
            editor.run(Command::End).unwrap();
            editor.run(Command::Set(Knob::DelayTime, 480.0)).unwrap();

            let vfs = FsBacked::from_project_dir(dir.path().to_path_buf());
            assert_eq!(sends::read_project(&vfs), *editor.doc().sends());
            let (_, warnings) = sends::read(&file_text(&dir).unwrap());
            assert!(warnings.is_empty(), "{warnings:?}");
        }

        #[test]
        fn a_read_only_file_is_never_overwritten() {
            let text = "local t = { reverb = { level = 1 } }\nreturn t\n";
            let dir = project(Some(text));
            let (mut editor, _) = SendsEditor::open(Some(dir.path()));
            assert!(editor.run(Command::Reset(Knob::ReverbLevel)).is_err());
            assert_eq!(file_text(&dir).as_deref(), Some(text));
        }

        #[test]
        fn with_no_project_every_edit_is_refused() {
            let (mut editor, _) = SendsEditor::open(None);
            assert_eq!(*editor.doc().sends(), Sends::default());
            assert!(editor.run(Command::Reset(Knob::ReverbLevel)).is_err());
        }

        #[test]
        fn an_outside_change_reopens_the_file_and_its_own_save_does_not() {
            let dir = project(None);
            let (mut editor, _) = SendsEditor::open(Some(dir.path()));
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
