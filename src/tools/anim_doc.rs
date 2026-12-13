//! The animation document: one **animation file**'s contents as the
//! animation editor sees them. No drawing: [`load`] turns file text into an
//! [`AnimFile`] (or the reason the file opens read-only) and [`save`] turns
//! one back into file text.

use super::restricted_loader::{self, Data};
use crate::anim::{Animation, Frame, Mode};
use std::fmt;

/// An animation file's named animations, in file order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct AnimFile {
    pub animations: Vec<Named>,
}

/// One **animation** and the name a game looks it up by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Named {
    pub name: String,
    pub animation: Animation,
}

/// Why an animation file opens read-only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReadOnly(pub String);

impl fmt::Display for ReadOnly {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The first lines of every file the editor writes.
const HEADER: &str = "\
-- Animation file written by the nekomata animation editor.
-- Hand edits that aren't plain data are lost when the editor saves.
";

/// Lua's reserved words, which can't name an animation.
const KEYWORDS: [&str; 22] = [
    "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "goto", "if", "in",
    "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while",
];

/// Whether `name` can name an animation: a snake_case Lua identifier that
/// isn't a keyword, so `Anims.<name>` works in a game.
pub(crate) fn is_animation_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        && !KEYWORDS.contains(&name)
}

/// Reads an animation file's text, or the reason it opens read-only. The
/// text is parsed, never run, and may hold nothing but plain data.
pub(crate) fn load(text: &str) -> Result<AnimFile, ReadOnly> {
    let data = restricted_loader::read_plain(text).map_err(ReadOnly)?;
    let Data::Table(entries) = data else {
        return Err(ReadOnly("it doesn't return a table".into()));
    };
    let mut animations = Vec::with_capacity(entries.len());
    for (key, value) in entries {
        let Data::Str(name) = key else {
            return Err(ReadOnly(format!(
                "it has a {} key; an animation file only has named animations",
                kind(&key)
            )));
        };
        if !is_animation_name(&name) {
            return Err(ReadOnly(format!(
                "`{name}` isn't an animation name (a snake_case Lua name)"
            )));
        }
        let animation = animation(&name, value)?;
        animations.push(Named { name, animation });
    }
    Ok(AnimFile { animations })
}

fn animation(name: &str, value: Data) -> Result<Animation, ReadOnly> {
    let Data::Table(fields) = value else {
        return Err(ReadOnly(format!(
            "`{name}` is a {}, not an animation table",
            kind(&value)
        )));
    };
    let mut mode = None;
    let mut frames = None;
    for (key, value) in fields {
        match &key {
            Data::Str(k) if k == "mode" => {
                mode = Some(
                    match &value {
                        Data::Str(s) => Mode::from_name(s),
                        _ => None,
                    }
                    .ok_or_else(|| {
                        ReadOnly(format!("`{name}.mode` must be \"loop\" or \"once\""))
                    })?,
                );
            }
            Data::Str(k) if k == "frames" => frames = Some(frame_list(name, value)?),
            Data::Str(k) => {
                return Err(ReadOnly(format!("`{name}.{k}` isn't an animation field")));
            }
            other => {
                return Err(ReadOnly(format!(
                    "`{name}` has a {} key; an animation only has `mode` and `frames`",
                    kind(other)
                )));
            }
        }
    }
    Ok(Animation {
        mode: mode.ok_or_else(|| ReadOnly(format!("`{name}` has no mode")))?,
        frames: frames.ok_or_else(|| ReadOnly(format!("`{name}` has no frames")))?,
    })
}

fn frame_list(name: &str, value: Data) -> Result<Vec<Frame>, ReadOnly> {
    let not_a_list = || ReadOnly(format!("`{name}.frames` isn't a list of frames"));
    let Data::Table(entries) = value else {
        return Err(not_a_list());
    };
    let mut frames = Vec::with_capacity(entries.len());
    for (i, (key, value)) in entries.into_iter().enumerate() {
        if key != Data::Int(i as i64 + 1) {
            return Err(not_a_list());
        }
        frames.push(frame(&format!("{name}.frames[{}]", i + 1), value)?);
    }
    Ok(frames)
}

fn frame(at: &str, value: Data) -> Result<Frame, ReadOnly> {
    let Data::Table(fields) = value else {
        return Err(ReadOnly(format!(
            "`{at}` is a {}, not a frame table",
            kind(&value)
        )));
    };
    let mut spr = None;
    let mut ms = None;
    let mut event = None;
    for (key, value) in fields {
        let Data::Str(k) = key else {
            return Err(ReadOnly(format!(
                "`{at}` has a {} key; a frame only has `spr`, `ms` and `event`",
                kind(&key)
            )));
        };
        match k.as_str() {
            "spr" => {
                spr = Some(integer(&value).ok_or_else(|| {
                    ReadOnly(format!("`{at}.spr` must be an integer sprite index"))
                })?);
            }
            "ms" => {
                ms = Some(
                    integer(&value)
                        .and_then(|ms| u32::try_from(ms).ok())
                        .filter(|&ms| ms >= 1)
                        .ok_or_else(|| ReadOnly(format!("`{at}.ms` must be a positive integer")))?,
                );
            }
            "event" => {
                let Data::Str(s) = value else {
                    return Err(ReadOnly(format!("`{at}.event` must be a string")));
                };
                event = Some(s);
            }
            _ => return Err(ReadOnly(format!("`{at}.{k}` isn't a frame field"))),
        }
    }
    Ok(Frame {
        spr: spr.ok_or_else(|| ReadOnly(format!("`{at}` has no spr")))?,
        ms: ms.ok_or_else(|| ReadOnly(format!("`{at}` has no ms")))?,
        event,
    })
}

/// A whole number, written with or without a fraction (`125` or `125.0`).
fn integer(value: &Data) -> Option<i64> {
    match *value {
        Data::Int(i) => Some(i),
        Data::Num(n) if n.fract() == 0.0 && n.abs() < 2f64.powi(53) => Some(n as i64),
        _ => None,
    }
}

fn kind(data: &Data) -> &'static str {
    match data {
        Data::Bool(_) => "boolean",
        Data::Int(_) | Data::Num(_) => "number",
        Data::Str(_) => "string",
        Data::Table(_) => "table",
        Data::PatchLink(_) => "patch link",
    }
}

/// The file text for `file`: the header, then each animation in order with
/// `mode` before `frames`, and each frame as `spr`, `ms`, then `event` when
/// it has one.
pub(crate) fn save(file: &AnimFile) -> String {
    let mut out = String::from(HEADER);
    out.push_str("return {\n");
    for Named { name, animation } in &file.animations {
        let mode = match animation.mode {
            Mode::Loop => "loop",
            Mode::Once => "once",
        };
        out.push_str(&format!("  {name} = {{\n    mode = \"{mode}\",\n"));
        if animation.frames.is_empty() {
            out.push_str("    frames = {},\n");
        } else {
            out.push_str("    frames = {\n");
            for Frame { spr, ms, event } in &animation.frames {
                out.push_str(&format!("      {{ spr = {spr}, ms = {ms}"));
                if let Some(event) = event {
                    out.push_str(&format!(", event = {}", lua_string(event)));
                }
                out.push_str(" },\n");
            }
            out.push_str("    },\n");
        }
        out.push_str("  },\n");
    }
    out.push_str("}\n");
    out
}

/// `s` as a double-quoted Lua string the restricted loader reads back.
fn lua_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_ascii_control() => out.push_str(&format!("\\{:03}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// One edit to a [`Document`]. A gesture (a mouse press to its release)
/// is the commands between [`Command::Begin`] and [`Command::End`]; any
/// other command is a gesture on its own. Undo takes back one gesture.
/// Animations and frames are addressed by their index in the file; an
/// index past the end changes nothing.
#[cfg_attr(not(test), expect(dead_code, reason = "editing lands in #194"))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Command {
    /// A gesture starts (mouse press).
    Begin,
    /// The gesture ends (mouse release).
    End,
    SetMode {
        animation: usize,
        mode: Mode,
    },
    /// Takes back the last gesture.
    Undo,
    /// Back to the file as it was when opened.
    Revert,
}

/// An animation file being edited: the [`AnimFile`] plus its undo history
/// and the state "revert" goes back to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Document {
    file: AnimFile,
    opened: AnimFile,
    undo: Vec<AnimFile>,
    /// The file before the open gesture, while one is open.
    gesture: Option<AnimFile>,
}

// The animation editor opens files read-only until its editing commands
// land (#194); until then only the tests edit a document.
#[cfg_attr(not(test), expect(dead_code, reason = "editing lands in #194"))]
impl Document {
    /// Opens `file` for editing; "revert" goes back to it.
    pub(crate) fn new(file: AnimFile) -> Self {
        Document {
            opened: file.clone(),
            file,
            undo: Vec::new(),
            gesture: None,
        }
    }

    pub(crate) fn file(&self) -> &AnimFile {
        &self.file
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether a gesture is open (between `Begin` and `End`).
    pub(crate) fn in_gesture(&self) -> bool {
        self.gesture.is_some()
    }

    /// Whether the file differs from the file as opened.
    pub(crate) fn is_changed(&self) -> bool {
        self.file != self.opened
    }

    fn end_gesture(&mut self) {
        if let Some(before) = self.gesture.take()
            && before != self.file
        {
            self.undo.push(before);
        }
    }
}

/// The document after `command`.
#[cfg_attr(not(test), expect(dead_code, reason = "editing lands in #194"))]
pub(crate) fn apply(mut doc: Document, command: Command) -> Document {
    match command {
        Command::Begin => {
            doc.end_gesture();
            doc.gesture = Some(doc.file.clone());
        }
        Command::End => doc.end_gesture(),
        Command::Undo => {
            doc.end_gesture();
            if let Some(before) = doc.undo.pop() {
                doc.file = before;
            }
        }
        edit => {
            let own_gesture = doc.gesture.is_none();
            if own_gesture {
                doc = apply(doc, Command::Begin);
            }
            change(&mut doc, edit);
            if own_gesture {
                doc.end_gesture();
            }
        }
    }
    doc
}

/// Applies an edit inside the open gesture.
#[cfg_attr(not(test), expect(dead_code, reason = "editing lands in #194"))]
fn change(doc: &mut Document, edit: Command) {
    match edit {
        Command::SetMode { animation, mode } => {
            if let Some(named) = doc.file.animations.get_mut(animation) {
                named.animation.mode = mode;
            }
        }
        Command::Revert => doc.file = doc.opened.clone(),
        Command::Begin | Command::End | Command::Undo => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two animations exactly as the editor writes them.
    const PLAYER_FILE: &str = "\
-- Animation file written by the nekomata animation editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  walk = {
    mode = \"loop\",
    frames = {
      { spr = 249, ms = 125, event = \"step\" },
      { spr = 250, ms = 125 },
    },
  },
  attack = {
    mode = \"once\",
    frames = {
      { spr = 260, ms = 80 },
      { spr = 261, ms = 200, event = \"hit\" },
    },
  },
}
";

    #[test]
    fn an_unchanged_editor_written_file_saves_to_identical_text() {
        let file = load(PLAYER_FILE).unwrap();
        assert_eq!(save(&file), PLAYER_FILE);
    }

    #[test]
    fn hand_written_plain_data_saves_in_canonical_order() {
        let text = "return {
  idle = { frames = { { ms = 500.0, spr = 1 }, { event = 'blink', ms = 90, spr = 2 } }, mode = 'loop' };
  empty = { mode = 'once', frames = {} },
}";
        let expected = "\
-- Animation file written by the nekomata animation editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  idle = {
    mode = \"loop\",
    frames = {
      { spr = 1, ms = 500 },
      { spr = 2, ms = 90, event = \"blink\" },
    },
  },
  empty = {
    mode = \"once\",
    frames = {},
  },
}
";
        assert_eq!(save(&load(text).unwrap()), expected);
    }

    #[test]
    fn an_event_name_with_quotes_and_newlines_survives_a_save() {
        let file = AnimFile {
            animations: vec![Named {
                name: "walk".into(),
                animation: Animation {
                    mode: Mode::Loop,
                    frames: vec![Frame {
                        spr: 1,
                        ms: 10,
                        event: Some("say \"hi\"\\\n\u{1}2 ✓".into()),
                    }],
                },
            }],
        };
        assert_eq!(load(&save(&file)).unwrap(), file);
    }

    fn reason(text: &str) -> String {
        load(text).unwrap_err().0
    }

    #[test]
    fn files_that_are_not_plain_animation_data_load_read_only_with_a_reason() {
        assert_eq!(
            reason("return require(\"animations.base\")"),
            "it uses `require`; only plain data is allowed"
        );
        assert_eq!(
            reason("return { walk = { mode = 'loop', frames = make_frames() } }"),
            "it uses `make_frames`; only plain data is allowed"
        );
        assert_eq!(
            reason("return { walk = { mode = 'loop', frames = { { spr = 1, ms = 1000/8 } } } }"),
            "`/` on line 1 isn't plain data"
        );
        assert_eq!(
            reason("local A = {}\nreturn A"),
            "`local` on line 1 isn't plain data"
        );
        assert_eq!(reason("return 5"), "it doesn't return a table");
    }

    #[test]
    fn missing_or_invalid_fields_load_read_only_with_a_reason() {
        let cases = [
            (
                "return { 1 }",
                "it has a number key; an animation file only has named animations",
            ),
            (
                "return { Walk = {} }",
                "`Walk` isn't an animation name (a snake_case Lua name)",
            ),
            (
                "return { ['end'] = {} }",
                "`end` isn't an animation name (a snake_case Lua name)",
            ),
            (
                "return { walk = 3 }",
                "`walk` is a number, not an animation table",
            ),
            ("return { walk = { frames = {} } }", "`walk` has no mode"),
            (
                "return { walk = { mode = 'loop' } }",
                "`walk` has no frames",
            ),
            (
                "return { walk = { mode = 'pingpong', frames = {} } }",
                "`walk.mode` must be \"loop\" or \"once\"",
            ),
            (
                "return { walk = { mode = 'loop', frames = {}, speed = 2 } }",
                "`walk.speed` isn't an animation field",
            ),
            (
                "return { walk = { mode = 'loop', frames = { [2] = { spr = 1, ms = 1 } } } }",
                "`walk.frames` isn't a list of frames",
            ),
            (
                "return { walk = { mode = 'loop', frames = { 249 } } }",
                "`walk.frames[1]` is a number, not a frame table",
            ),
            (
                "return { walk = { mode = 'loop', frames = { { ms = 100 } } } }",
                "`walk.frames[1]` has no spr",
            ),
            (
                "return { walk = { mode = 'loop', frames = { { spr = 1 } } } }",
                "`walk.frames[1]` has no ms",
            ),
            (
                "return { walk = { mode = 'loop', frames = { { spr = 1, ms = 0 } } } }",
                "`walk.frames[1].ms` must be a positive integer",
            ),
            (
                "return { walk = { mode = 'loop', frames = { { spr = 1, ms = 12.5 } } } }",
                "`walk.frames[1].ms` must be a positive integer",
            ),
            (
                "return { walk = { mode = 'loop', frames = { { spr = '1', ms = 10 } } } }",
                "`walk.frames[1].spr` must be an integer sprite index",
            ),
            (
                "return { walk = { mode = 'loop', frames = { { spr = 1, ms = 10, event = true } } } }",
                "`walk.frames[1].event` must be a string",
            ),
            (
                "return { walk = { mode = 'loop', frames = { { spr = 1, ms = 10, flip = true } } } }",
                "`walk.frames[1].flip` isn't a frame field",
            ),
        ];
        for (text, expected) in cases {
            assert_eq!(reason(text), expected, "for {text}");
        }
    }

    fn document(text: &str, commands: &[Command]) -> Document {
        commands
            .iter()
            .cloned()
            .fold(Document::new(load(text).unwrap()), apply)
    }

    /// The saved text of `text` after `commands`.
    fn edit(text: &str, commands: &[Command]) -> String {
        save(document(text, commands).file())
    }

    const ATTACK_ONCE_AND_LOOPING: [Command; 2] = [
        Command::SetMode {
            animation: 0,
            mode: Mode::Once,
        },
        Command::SetMode {
            animation: 1,
            mode: Mode::Loop,
        },
    ];

    #[test]
    fn set_mode_changes_the_saved_mode() {
        let saved = edit(PLAYER_FILE, &ATTACK_ONCE_AND_LOOPING[..1]);
        assert_eq!(saved, PLAYER_FILE.replacen("\"loop\"", "\"once\"", 1));
    }

    #[test]
    fn undo_takes_back_one_whole_gesture() {
        let [a, b] = ATTACK_ONCE_AND_LOOPING;
        let doc = document(
            PLAYER_FILE,
            &[Command::Begin, a, b, Command::End, Command::Undo],
        );
        assert_eq!(save(doc.file()), PLAYER_FILE);
        assert!(!doc.can_undo());
    }

    #[test]
    fn an_edit_outside_a_gesture_is_a_gesture_of_its_own() {
        let [a, b] = ATTACK_ONCE_AND_LOOPING;
        let saved = edit(PLAYER_FILE, &[a.clone(), b, Command::Undo]);
        assert_eq!(saved, edit(PLAYER_FILE, &[a]));
    }

    #[test]
    fn a_gesture_that_changes_nothing_leaves_nothing_to_undo() {
        let unchanged = Command::SetMode {
            animation: 0,
            mode: Mode::Loop,
        };
        let doc = document(PLAYER_FILE, &[Command::Begin, unchanged, Command::End]);
        assert!(!doc.can_undo());
        assert!(!doc.is_changed());
    }

    #[test]
    fn a_gesture_is_open_from_begin_to_end() {
        assert!(document(PLAYER_FILE, &[Command::Begin]).in_gesture());
        assert!(!document(PLAYER_FILE, &[Command::Begin, Command::End]).in_gesture());
    }

    #[test]
    fn revert_goes_back_to_the_file_as_opened_and_can_be_undone() {
        let [a, b] = ATTACK_ONCE_AND_LOOPING;
        let edited = edit(PLAYER_FILE, &[a.clone(), b.clone()]);
        assert_eq!(
            edit(PLAYER_FILE, &[a.clone(), b.clone(), Command::Revert]),
            PLAYER_FILE
        );
        assert_eq!(
            edit(PLAYER_FILE, &[a, b, Command::Revert, Command::Undo]),
            edited
        );
    }

    #[test]
    fn an_edit_to_a_missing_animation_changes_nothing() {
        let doc = document(
            PLAYER_FILE,
            &[Command::SetMode {
                animation: 9,
                mode: Mode::Once,
            }],
        );
        assert!(!doc.is_changed());
    }

    /// The bridge between the editor and the game: the file's text run in
    /// Lua and played through `anim` shows the same sprites and fires the
    /// same events as the document's preview, at sampled times.
    #[test]
    fn the_document_plays_exactly_as_anim_plays_the_same_text_in_lua() {
        use mlua::{Function, Lua, Table};
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        let anim: Table = lua.globals().get("anim").unwrap();
        let frame: Function = anim.get("frame").unwrap();
        let events: Function = anim.get("events").unwrap();
        let in_lua: Table = lua.load(PLAYER_FILE).eval().unwrap();

        let file = load(PLAYER_FILE).unwrap();
        assert_eq!(file.animations.len(), 2);
        for Named { name, animation } in &file.animations {
            let a: Table = in_lua.get(name.as_str()).unwrap();
            for i in -40..80 {
                let t = f64::from(i) * 0.0125;
                let spr: Option<i64> = frame.call((&a, t)).unwrap();
                assert_eq!(animation.frame_at(t).map(|f| f.spr), spr, "{name} at {t}");
                let fired: Vec<String> = events.call((&a, t, t + 0.0125)).unwrap();
                assert_eq!(
                    animation.events_between(t, t + 0.0125),
                    fired,
                    "{name} over [{t}, {})",
                    t + 0.0125
                );
            }
        }
    }

    #[test]
    fn the_example_animation_file_opens_for_editing() {
        let text = include_str!("../../examples/animation/animations/cat.lua");
        assert!(!load(text).unwrap().animations.is_empty());
    }

    #[test]
    fn animation_names_are_snake_case_lua_names() {
        for name in ["walk", "attack_2", "_hidden"] {
            assert!(is_animation_name(name), "{name}");
        }
        for name in ["", "Walk", "2walk", "walk-left", "while", "nil", "wälk"] {
            assert!(!is_animation_name(name), "{name}");
        }
    }
}
