//! Completion of the project's asset names: inside the string that names
//! an **image**, a music track or a **sample**.
//!
//! The names come from the listings the engine loads the assets with, read
//! at each request, so a new file is offered at once. A `require`d
//! **instrument file** isn't completed here: lua-language-server does it.

use gen_lsp_types as lt;

use super::documents::Documents;
use super::lua_text::{Kind, Token, tokens};
use super::project::Project;
use super::text::{offset_at, position_at};
use crate::vfs::{FsBacked, VirtualFs};

pub(super) fn capability() -> Option<lt::CompletionOptions> {
    Some(lt::CompletionOptions {
        // VS Code doesn't ask by itself inside a string.
        trigger_characters: Some(vec!["\"".into(), "'".into()]),
        ..Default::default()
    })
}

pub(super) fn answer(
    documents: &Documents,
    params: &lt::CompletionParams,
) -> Option<lt::CompletionResponse> {
    let at = &params.text_document_position_params;
    let (project, text) = documents.in_project(&at.text_document.uri)?;
    let cursor = offset_at(text, at.position);
    let tokens = tokens(text);
    let index = tokens.iter().position(|token| {
        matches!(token.kind, Kind::String { .. })
            && (token.range.start..=token.range.end).contains(&cursor)
    })?;
    let string = &tokens[index];
    let asset = asset_named_after(text, &tokens[..index])?;

    // What follows the cursor in a string that isn't closed is code, or
    // the rest of the file.
    let contents = &text[string.range.clone()];
    let whole = string.kind == Kind::String { closed: true } && !contents.contains('\n');
    let end = if whole { string.range.end } else { cursor };
    let range = lt::Range {
        start: position_at(text, string.range.start),
        end: position_at(text, end),
    };
    if range.start.line != range.end.line {
        return None;
    }
    let quote = text[..string.range.start].chars().next_back()?;
    let item = |name: String| {
        let written = escaped(&name, quote);
        lt::CompletionItem {
            kind: Some(lt::CompletionItemKind::File),
            // Before the words of the file, which lua-language-server
            // offers in any string and sorts by number. Neovim sorts each
            // server's list apart unless it's given a `cmp`.
            sort_text: Some(format!("!{name}")),
            // The label by default, but Neovim 0.11 filters by this alone.
            filter_text: Some(name.clone()),
            text_edit: Some(lt::TextEdit::new(range, written).into()),
            label: name,
            ..Default::default()
        }
    };
    let items: Vec<_> = asset.names(&project).into_iter().map(item).collect();
    Some(items.into())
}

#[derive(Debug, Clone, Copy)]
enum Asset {
    Image,
    Music,
    Sample,
}

impl Asset {
    fn names(self, project: &Project) -> Vec<String> {
        let files = FsBacked::from_project_dir(project.root().to_path_buf());
        let mut names = match self {
            Asset::Image => files.image_names(),
            Asset::Music => files.music_entries().into_iter().map(|(n, _)| n).collect(),
            Asset::Sample => files.sfx_stems(),
        };
        names.sort();
        // A track can be there in two formats.
        names.dedup();
        names
    }
}

/// The kind of asset a string names when `before` are the tokens in front
/// of it: the first argument of a call that takes one, or the value of a
/// `sample` field.
fn asset_named_after(text: &str, before: &[Token]) -> Option<Asset> {
    // From the string back to the start. A string's own text is no code.
    let code = |i: usize| -> &str {
        match before.iter().nth_back(i) {
            Some(token) if !matches!(token.kind, Kind::String { .. }) => &text[token.range.clone()],
            _ => "",
        }
    };
    if code(0) == "=" {
        let quoted = || {
            let name = before.iter().nth_back(2);
            code(1) == "]"
                && code(3) == "["
                && name.is_some_and(|name| {
                    matches!(name.kind, Kind::String { .. })
                        && &text[name.range.clone()] == "sample"
                })
        };
        let field = code(1) == "sample"
            && (code(2) == "." || (matches!(code(2), "{" | "," | ";") && in_a_table(text, before)));
        return (field || quoted()).then_some(Asset::Sample);
    }
    // Lua takes a call with one string without the brackets.
    let i = usize::from(code(0) == "(");
    if code(i + 1) != "." || matches!(code(i + 3), "." | ":") {
        return None;
    }
    match (code(i + 2), code(i)) {
        ("gfx", "img" | "img_ex" | "img_sspr" | "img_sspr_ex" | "img_size" | "has_img") => {
            Some(Asset::Image)
        }
        ("music", "play" | "loop" | "play_ex") => Some(Asset::Music),
        _ => None,
    }
}

/// Whether the innermost bracket still open after `before` is a table's.
fn in_a_table(text: &str, before: &[Token]) -> bool {
    let mut closed = 0;
    for token in before.iter().rev().filter(|t| t.kind == Kind::Symbol) {
        match &text[token.range.clone()] {
            ")" | "]" | "}" => closed += 1,
            "(" | "[" | "{" if closed > 0 => closed -= 1,
            open @ ("(" | "[" | "{") => return open == "{",
            _ => {}
        }
    }
    false
}

/// `name` as Lua writes it in a string that opens with `quote`. A long
/// string, `[[...]]`, takes it as it is.
fn escaped(name: &str, quote: char) -> String {
    if quote == '[' {
        return name.to_string();
    }
    let mut written = String::new();
    for c in name.chars() {
        if c == '\\' || c == quote {
            written.push('\\');
        }
        written.push(c);
    }
    written
}
