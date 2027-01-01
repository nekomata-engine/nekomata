//! File sound effects become sample instruments (ADR 0033). Each
//! `sfx/<stem>.wav` gets `instruments/<stem>.lua`, one sample part at C4
//! (the sample's recorded speed), unless the file exists. Then every
//! `sfx.play("x")` with a literal name plays that instrument with
//! `synth.sfx`, and `sfx.play_ex("x", volume, pitch, pan)` the same with
//! its volume, pan and pitch (as a transpose) laid over it. A wav whose
//! stem no `require` can name (`hit.big.wav`) gets no instrument and is
//! listed. Every other use of the `sfx` table (`stop`, `stop_all`,
//! `is_playing`, a computed name, a name with no instrument file,
//! `sfx["play"]`, `local s = sfx`) is left as it is and listed.

use crate::preprocess::{CodeToken, CodeTokenKind, code_tokens, is_field_name};
use crate::tools::instrument_doc::format_number;
use crate::tools::step_doc::lua_string;
use std::path::{Path, PathBuf};

/// C4 in Hz, as an instrument file writes it: `synth.sfx` plays a part at
/// the instrument's `freq` (440 Hz when it has none), and a sample plays at
/// its recorded speed at C4.
const C4_HZ: &str = "261.63";

/// What the move from file sound effects did.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct SfxReport {
    /// Stems whose sample instrument file migrate wrote.
    pub instruments: Vec<String>,
    /// Lua files whose `sfx.play` and `sfx.play_ex` calls now play
    /// instruments, relative to the project.
    pub rewritten: Vec<PathBuf>,
    /// The `sfx` uses left as they are: file, line, and why.
    pub left: Vec<(PathBuf, usize, String)>,
    /// The wav files that got no instrument, relative to the project, and
    /// why.
    pub wavs_left: Vec<(PathBuf, String)>,
}

/// Moves the project at `dir` from file sound effects to sample
/// instruments (see the module doc). Running it again changes nothing.
pub(crate) fn migrate(dir: &Path, lua_files: &[PathBuf]) -> Result<SfxReport, String> {
    let io = |what: &Path, e: std::io::Error| format!("{}: {e}", what.display());
    let mut report = SfxReport::default();
    let instruments = dir.join("instruments");
    for stem in wav_stems(&dir.join("sfx")) {
        if let Some(why) = module_name_problem(&stem) {
            let file = Path::new("sfx").join(format!("{stem}.wav"));
            let why = format!("{why}; rename the file and run `nekomata migrate` again");
            report.wavs_left.push((file, why));
            continue;
        }
        let to = instruments.join(format!("{stem}.lua"));
        if to.exists() {
            continue;
        }
        std::fs::create_dir_all(&instruments).map_err(|e| io(&instruments, e))?;
        std::fs::write(&to, instrument_text(&stem)).map_err(|e| io(&to, e))?;
        report.instruments.push(stem);
    }
    for path in lua_files {
        let rel = path.strip_prefix(dir).unwrap_or(path).to_path_buf();
        if rel == Path::new("meta").join("nekomata.lua") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        let has_instrument = |stem: &str| instruments.join(format!("{stem}.lua")).is_file();
        let (new, left) = rewrite(&text, has_instrument);
        if new != text {
            std::fs::write(path, &new).map_err(|e| io(path, e))?;
            report.rewritten.push(rel.clone());
        }
        report
            .left
            .extend(left.into_iter().map(|(line, why)| (rel.clone(), line, why)));
    }
    Ok(report)
}

/// The stems of the `.wav` files directly in `sfx`, sorted.
fn wav_stems(sfx: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(sfx) else {
        return Vec::new();
    };
    let mut stems: Vec<String> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "wav"))
        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .collect();
    stems.sort();
    stems
}

/// Why `require("instruments.<stem>")` can't find `instruments/<stem>.lua`,
/// or `None` when it can: a `.` would name a folder, and a quote or
/// backslash would need escaping in the call, so a name keeps to ASCII
/// letters, digits, `_` and `-`.
fn module_name_problem(stem: &str) -> Option<String> {
    let named = stem
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    let why = if stem.is_empty() {
        "an instrument file needs a name"
    } else if named {
        return None;
    } else if stem.contains('.') {
        "`require` reads a `.` as a folder"
    } else {
        "a name `require` finds is ASCII letters, digits, `_` and `-`"
    };
    Some(format!("no instrument file can be named \"{stem}\": {why}"))
}

/// What migrate says of a use of the `sfx` table other than an
/// `sfx.<member>` read.
const OTHER_USE: &str =
    "sfx is left as it is: migrate rewrites only `sfx.play(...)` and `sfx.play_ex(...)` calls";

/// The instrument file migrate writes for `sfx/<stem>.wav`: its level
/// envelope is the one a sample plays by default (ADR 0048).
pub(crate) fn instrument_text(stem: &str) -> String {
    format!(
        "-- Instrument file written by nekomata migrate from sfx/{stem}.wav: the\n\
         -- sample played once, at the speed it was recorded (C4).\n\
         return {{\n  sample = {},\n  freq = {C4_HZ},\n  mods = {{\n    \
         {{ shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, \
         sustain = 1, release = 1000, model_gate = 1000 }},\n  }},\n}}\n",
        lua_string(stem)
    )
}

/// Lua source `text` with its `sfx.play` and `sfx.play_ex` calls naming,
/// by a literal, a stem `has_instrument` knows, rewritten; with the lines
/// (from 1) of the other `sfx` uses, and why each is left.
fn rewrite(text: &str, has_instrument: impl Fn(&str) -> bool) -> (String, Vec<(usize, String)>) {
    let tokens = code_tokens(text.as_bytes());
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    let mut left = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if !is_sfx_table(text, &tokens, i) {
            i += 1;
            continue;
        }
        let line = tokens[i].line;
        let Some(member) = sfx_member(text, &tokens, i) else {
            left.push((line, OTHER_USE.to_string()));
            i += 1;
            continue;
        };
        let name = &text[tokens[member].start..tokens[member].end];
        let call = match name {
            "play" | "play_ex" => call_args(text, &tokens, member + 1),
            _ => None,
        };
        let replaced = call.as_ref().and_then(|(args, _)| {
            let (written, stem) = literal(text, &tokens, args.first()?)?;
            let leave = |why: String| {
                Some(Err(format!(
                    "sfx.{name}({written}) is left as it is: {why}"
                )))
            };
            if let Some(why) = module_name_problem(stem) {
                return leave(why);
            }
            if !has_instrument(stem) {
                return leave(format!("there is no instruments/{stem}.lua"));
            }
            let args: Vec<&str> = args.iter().map(|a| arg_text(text, &tokens, a)).collect();
            Some(match (name, args.len()) {
                ("play", 1) => Ok(play(stem, None)),
                ("play_ex", 4) => Ok(play(stem, Some((args[1], args[2], args[3])))),
                _ => Err(format!(
                    "sfx.{name} with {} arguments is left as it is",
                    args.len()
                )),
            })
        });
        match replaced {
            Some(Ok(new)) => {
                let (_, end) = call.expect("a rewritten call has arguments");
                out.push_str(&text[copied..tokens[i].start]);
                out.push_str(&new);
                copied = tokens[end].end;
                i = end + 1;
                continue;
            }
            Some(Err(why)) => left.push((line, why)),
            None if call.is_some() => left.push((
                line,
                format!("sfx.{name} with a computed name is left as it is"),
            )),
            None => left.push((line, format!("sfx.{name} is left as it is"))),
        }
        i = member + 1;
    }
    out.push_str(&text[copied..]);
    (out, left)
}

/// Whether token `i` is a use of the `sfx` table: the name `sfx`, not a
/// field of the same name (`t.sfx`, `t:sfx`) nor a key or a variable being
/// set (`{ sfx = 1 }`, `local sfx = t`).
fn is_sfx_table(text: &str, tokens: &[CodeToken], i: usize) -> bool {
    let t = tokens[i];
    if t.kind != CodeTokenKind::Name || &text[t.start..t.end] != "sfx" {
        return false;
    }
    let punct = |k: usize| {
        tokens
            .get(k)
            .filter(|t| t.kind == CodeTokenKind::Punct)
            .map(|t| (&text[t.start..t.end], t.start))
    };
    let set = match (punct(i + 1), punct(i + 2)) {
        (Some(("=", _)), Some(("=", at))) => at != tokens[i + 1].end,
        (Some(("=", _)), _) => true,
        _ => false,
    };
    !is_field_name(text.as_bytes(), t.start) && !set
}

/// The index of the member token when the `sfx` table at token `i` (see
/// [`is_sfx_table`]) is read as `sfx.<member>`, spaces around the `.` or
/// not.
fn sfx_member(text: &str, tokens: &[CodeToken], i: usize) -> Option<usize> {
    let member = tokens.get(i + 1)?;
    (member.kind == CodeTokenKind::Name && text[tokens[i].end..member.start].trim() == ".")
        .then_some(i + 1)
}

/// The arguments (each a run of tokens, as first and last index) of the
/// call whose `(` is token `open`, and the index of its `)`; `None` when
/// token `open` isn't a `(` or the call never closes.
fn call_args(
    text: &str,
    tokens: &[CodeToken],
    open: usize,
) -> Option<(Vec<(usize, usize)>, usize)> {
    let punct = |t: &CodeToken| (t.kind == CodeTokenKind::Punct).then(|| &text[t.start..t.end]);
    if punct(tokens.get(open)?) != Some("(") {
        return None;
    }
    let mut args = Vec::new();
    let mut depth = 0;
    let mut first = open + 1;
    for (j, token) in tokens.iter().enumerate().skip(open + 1) {
        match punct(token) {
            Some("(" | "[" | "{") => depth += 1,
            Some(")") if depth == 0 => {
                if first < j {
                    args.push((first, j - 1));
                }
                return Some((args, j));
            }
            Some(")" | "]" | "}") => depth -= 1,
            Some(",") if depth == 0 => {
                args.push((first, j - 1));
                first = j + 1;
            }
            _ => {}
        }
    }
    None
}

/// The source text of argument `arg` (see [`call_args`]) as written.
fn arg_text<'a>(text: &'a str, tokens: &[CodeToken], (first, last): &(usize, usize)) -> &'a str {
    &text[tokens[*first].start..tokens[*last].end]
}

/// Argument `arg` as written and the text between its quotes, when it is
/// one quoted string.
fn literal<'a>(
    text: &'a str,
    tokens: &[CodeToken],
    (first, last): &(usize, usize),
) -> Option<(&'a str, &'a str)> {
    let t = tokens[*first];
    if first != last || t.kind != CodeTokenKind::String || t.end - t.start < 2 {
        return None;
    }
    Some((&text[t.start..t.end], &text[t.start + 1..t.end - 1]))
}

/// The `synth.sfx` call playing instrument `stem`, with `sfx.play_ex`'s
/// volume, pitch and pan source text laid over it where they aren't the
/// defaults (1, 1 and 0).
fn play(stem: &str, ex: Option<(&str, &str, &str)>) -> String {
    let instrument = format!("require(\"instruments.{stem}\")");
    let mut fields = Vec::new();
    if let Some((volume, pitch, pan)) = ex {
        let literal = |s: &str| s.trim().parse::<f64>().ok();
        if literal(volume) != Some(1.0) {
            fields.push(format!("volume = {}", volume.trim()));
        }
        match literal(pitch) {
            Some(1.0) => {}
            // A pitch ratio of `p` is `12 * log2(p)` semitones; `sfx`
            // played any ratio below 0.01 at 0.01.
            Some(p) => {
                let semitones = 12.0 * p.max(0.01).log2();
                fields.push(format!(
                    "transpose = {}",
                    format_number(((semitones * 1000.0).round() / 1000.0) as f32)
                ));
            }
            None => fields.push(format!("transpose = 12 * math.log({}, 2)", pitch.trim())),
        }
        if literal(pan) != Some(0.0) {
            fields.push(format!("pan = {}", pan.trim()));
        }
    }
    if fields.is_empty() {
        format!("synth.sfx({instrument})")
    } else {
        format!(
            "synth.sfx(setmetatable({{ {} }}, {{ __index = {instrument} }}))",
            fields.join(", ")
        )
    }
}

#[cfg(test)]
mod tests;
