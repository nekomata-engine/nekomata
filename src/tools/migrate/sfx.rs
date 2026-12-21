//! File sound effects become sample instruments (ADR 0033). Each
//! `sfx/<stem>.wav` gets `instruments/<stem>.lua`, one sample part at C4
//! (the sample's recorded speed), unless the file exists. Then every
//! `sfx.play("x")` with a literal name plays that instrument with
//! `synth.sfx`, and `sfx.play_ex("x", volume, pitch, pan)` the same with
//! its volume, pan and pitch (as a transpose) laid over it. The other
//! `sfx` calls (`stop`, `stop_all`, `is_playing`, a computed name, a name
//! with no instrument file) are left as they are and listed.

use crate::preprocess::{CodeToken, CodeTokenKind, code_tokens};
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
}

/// Moves the project at `dir` from file sound effects to sample
/// instruments (see the module doc). Running it again changes nothing.
pub(crate) fn migrate(dir: &Path, lua_files: &[PathBuf]) -> Result<SfxReport, String> {
    let io = |what: &Path, e: std::io::Error| format!("{}: {e}", what.display());
    let mut report = SfxReport::default();
    let instruments = dir.join("instruments");
    for stem in wav_stems(&dir.join("sfx")) {
        if !is_module_name(&stem) {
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
        .filter_map(|p| p.file_stem().and_then(|s| s.to_str()).map(String::from))
        .collect();
    stems.sort();
    stems
}

/// Whether `require("instruments.<stem>")` finds `instruments/<stem>.lua`:
/// a `.` would name a folder, and a quote or backslash would need escaping
/// in the call.
fn is_module_name(stem: &str) -> bool {
    !stem.is_empty()
        && stem
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// The instrument file migrate writes for `sfx/<stem>.wav`.
pub(crate) fn instrument_text(stem: &str) -> String {
    format!(
        "-- Instrument file written by nekomata migrate from sfx/{stem}.wav: the\n\
         -- sample played once, at the speed it was recorded (C4).\n\
         return {{\n  sample = {},\n  freq = {C4_HZ},\n}}\n",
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
        let Some(member) = sfx_member(text, &tokens, i) else {
            i += 1;
            continue;
        };
        let line = tokens[i].line;
        let name = &text[tokens[member].start..tokens[member].end];
        let call = match name {
            "play" | "play_ex" => call_args(text, &tokens, member + 1),
            _ => None,
        };
        let replaced = call.as_ref().and_then(|(args, _)| {
            let stem = literal_stem(text, &tokens, args.first()?)?;
            if !has_instrument(&stem) {
                return Some(Err(format!(
                    "sfx.{name}(\"{stem}\") is left as it is: there is no instruments/{stem}.lua"
                )));
            }
            let args: Vec<&str> = args.iter().map(|a| arg_text(text, &tokens, a)).collect();
            Some(match (name, args.len()) {
                ("play", 1) => Ok(play(&stem, None)),
                ("play_ex", 4) => Ok(play(&stem, Some((args[1], args[2], args[3])))),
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

/// The index of the member token when token `i` starts a use of the `sfx`
/// table (`sfx.<member>`), not a field of the same name (`t.sfx.play`).
fn sfx_member(text: &str, tokens: &[CodeToken], i: usize) -> Option<usize> {
    let t = tokens[i];
    if t.kind != CodeTokenKind::Name || &text[t.start..t.end] != "sfx" {
        return None;
    }
    let bytes = text.as_bytes();
    let before = t.start.checked_sub(1).map(|j| bytes[j]);
    let a_field = match before {
        Some(b':') => true,
        Some(b'.') => t.start < 2 || bytes[t.start - 2] != b'.',
        _ => false,
    };
    let member = tokens.get(i + 1)?;
    (!a_field
        && bytes.get(t.end) == Some(&b'.')
        && member.kind == CodeTokenKind::Name
        && member.start == t.end + 1)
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

/// The stem argument `arg` names when it is one quoted string of a
/// module name (see [`is_module_name`]).
fn literal_stem(
    text: &str,
    tokens: &[CodeToken],
    (first, last): &(usize, usize),
) -> Option<String> {
    let t = tokens[*first];
    if first != last || t.kind != CodeTokenKind::String || t.end - t.start < 2 {
        return None;
    }
    let stem = &text[t.start + 1..t.end - 1];
    is_module_name(stem).then(|| stem.to_string())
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
