//! A script error taken apart for another program: the phase it came
//! from, its message, and the file and line it happened on.
//!
//! The **Game** keeps an error as the one text the terminal and the error
//! overlay show: `<phase>: <kind>: <short path>:<line>: <message>`, then
//! Lua's stack traceback. Lua shortens a long path there to its last
//! bytes, so the file is found by matching what is left against the
//! files the game loaded.

use std::path::PathBuf;

/// The phases an error comes from, as its text names each and as
/// [`ScriptError::phase`] does. A **check** runs the first five; the
/// others need a session.
const PHASES: [(&str, &str); 8] = [
    ("initial load", "load"),
    ("_config", "_config"),
    ("_init", "_init"),
    ("_update", "_update"),
    ("_draw", "_draw"),
    // The same phase for a **live reload** as for the start, so an error a
    // check finds there too reads the same.
    ("reload", "load"),
    ("reload skipped", "load"),
    ("menu_item callback", "neko.menu_item"),
];

/// A script error, in parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScriptError {
    /// `load` (running the main script and what it requires), or the
    /// **lifecycle callback** or the **menu item** (`neko.menu_item`) that
    /// raised it. `None` for an error from
    /// elsewhere, whose label stays in the message.
    pub(crate) phase: Option<&'static str>,
    /// What went wrong, without the phase, the position or the
    /// traceback.
    pub(crate) message: String,
    /// Where it happened. `None` when the error doesn't say, or when the
    /// shortened path fits more than one of the game's files.
    pub(crate) place: Option<Place>,
}

/// A line of one of the game's files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Place {
    pub(crate) file: PathBuf,
    /// From 1.
    pub(crate) line: u32,
}

impl ScriptError {
    /// Takes `text`, an error as the Game records it, apart. `loaded` are
    /// the files the game loaded, as Lua names them, and `module_file`
    /// gives the file behind a **module** name.
    pub(crate) fn parse(
        text: &str,
        loaded: &[PathBuf],
        module_file: impl Fn(&str) -> Option<PathBuf>,
    ) -> Self {
        let (phase, text) = PHASES
            .iter()
            .find_map(|(label, phase)| {
                let rest = text.strip_prefix(label)?.strip_prefix(": ")?;
                Some((Some(*phase), rest))
            })
            .unwrap_or((None, text));
        let (message, traceback) = match text.split_once("\nstack traceback:") {
            Some((message, traceback)) => (message, traceback),
            None => (text, ""),
        };
        let message = without_kind(message);

        // A module that doesn't compile: `require` names it in full.
        if let Some((module, error)) = message
            .strip_prefix("error loading module '")
            .and_then(|rest| rest.split_once("':\n  "))
            && let Some(file) = module_file(module)
            && let Some(at) = Position::read(without_kind(error), &[file])
        {
            return at.into_error(phase);
        }
        if let Some(at) = Position::read(message, loaded) {
            return at.into_error(phase);
        }
        // Raised with no position (`assert`, `error(msg, 0)`), or in the
        // engine's own Lua: the innermost line of the game's that was
        // running.
        let place = traceback
            .lines()
            .find_map(|line| Position::read(line.trim_start(), loaded))
            .and_then(|at| at.place);
        Self {
            phase,
            message: message.trim_end().to_string(),
            place,
        }
    }
}

/// `message` without the kind of error mlua puts first.
fn without_kind(message: &str) -> &str {
    ["runtime error: ", "syntax error: "]
        .iter()
        .find_map(|kind| message.strip_prefix(kind))
        .unwrap_or(message)
}

/// The `path:line:` a message or a traceback line starts with, when the
/// path is a file of the game's.
struct Position<'a> {
    /// `None` when the path fits several files.
    place: Option<Place>,
    /// The text after it.
    rest: &'a str,
}

impl<'a> Position<'a> {
    fn read(text: &'a str, files: &[PathBuf]) -> Option<Self> {
        // A path can hold colons itself (`C:\game\main.lua:3:`), so try
        // each `:<digits>:`.
        text.match_indices(':').find_map(|(colon, _)| {
            let (line, rest) = text[colon + 1..].split_once(':')?;
            let line = line.parse().ok()?;
            let path = &text[..colon];
            let mut fitting = files.iter().filter(|file| fits(path, file));
            let file = fitting.next()?;
            let place = fitting.next().is_none().then(|| Place {
                file: file.clone(),
                line,
            });
            Some(Self { place, rest })
        })
    }

    fn into_error(self, phase: Option<&'static str>) -> ScriptError {
        ScriptError {
            phase,
            message: self.rest.trim().to_string(),
            place: self.place,
        }
    }
}

/// Whether `path`, as an error gives it, is `file`: in full, or as the
/// `...` and last bytes Lua keeps of a long one. The cut can fall inside
/// a letter, which leaves replacement characters in front.
fn fits(path: &str, file: &std::path::Path) -> bool {
    let file = file.to_string_lossy();
    if path == file {
        return true;
    }
    path.strip_prefix("...")
        .map(|tail| tail.trim_start_matches(char::REPLACEMENT_CHARACTER))
        .is_some_and(|tail| !tail.is_empty() && file.ends_with(tail))
}
