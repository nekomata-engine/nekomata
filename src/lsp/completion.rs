//! Completion of the project's asset names: inside the string that names
//! an **image**, a music track or a **sample**.
//!
//! The names come from the listings the engine loads the assets with, read
//! at each request, so a new file is offered at once. A `require`d
//! **instrument file** isn't completed here: lua-language-server does it.

use std::ops::Range;

use gen_lsp_types as lt;

use super::documents::Documents;
use super::lua_text::{Kind, Token, tokens};
use super::pictures;
use super::project::Project;
use super::text::{offset_at, position_at};
use crate::vfs::{FsBacked, VirtualFs};

/// With `pictures`, the code editor asks for each name's when it's
/// selected ([`pictures::resolve`]).
pub(super) fn capability(pictures: bool) -> lt::CompletionOptions {
    lt::CompletionOptions {
        resolve_provider: Some(pictures),
        // VS Code doesn't ask by itself inside a string.
        trigger_characters: Some(vec!["\"".into(), "'".into()]),
        ..Default::default()
    }
}

pub(super) fn answer(
    documents: &Documents,
    params: &lt::CompletionParams,
) -> Option<lt::CompletionResponse> {
    let at = &params.text_document_position_params;
    let (project, text) = documents.in_project(&at.text_document.uri)?;
    let string = asset_string(text, at.position)?;
    let range = string.range();
    if range.start.line != range.end.line {
        return None;
    }
    let item = |(name, file): (String, String)| {
        let written = escaped(&name, string.quote);
        lt::CompletionItem {
            kind: Some(lt::CompletionItemKind::File),
            // Tells the name from the words of the file beside it. Zed
            // lists `detail`, VS Code lists the description.
            detail: Some(file.clone()),
            label_details: Some(lt::CompletionItemLabelDetails {
                description: Some(file),
                ..Default::default()
            }),
            // Before the words of the file, which lua-language-server
            // offers in any string and sorts by number. Neovim sorts each
            // server's list apart unless it's given a `cmp`.
            sort_text: Some(format!("!{name}")),
            // The label by default, but Neovim 0.11 filters by this alone.
            filter_text: Some(name.clone()),
            text_edit: Some(lt::TextEdit::new(range, written).into()),
            data: match string.asset {
                Asset::Image => pictures::listed(&at.text_document.uri, &name),
                Asset::Music | Asset::Sample => None,
            },
            label: name,
            ..Default::default()
        }
    };
    let items: Vec<_> = string.asset.files(&project).into_iter().map(item).collect();
    Some(items.into())
}

/// A string that names an asset, as it is written in `text`.
pub(super) struct AssetString<'a> {
    pub asset: Asset,
    text: &'a str,
    /// The bytes of the name, or of its start in a string that isn't
    /// closed.
    name: Range<usize>,
    /// The character that opens the string.
    quote: char,
}

/// The string at `position` when it names an asset.
pub(super) fn asset_string(text: &str, position: lt::Position) -> Option<AssetString<'_>> {
    let cursor = offset_at(text, position);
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
    Some(AssetString {
        asset,
        text,
        name: string.range.start..end,
        quote: text[..string.range.start].chars().next_back()?,
    })
}

impl AssetString<'_> {
    pub(super) fn range(&self) -> lt::Range {
        lt::Range {
            start: position_at(self.text, self.name.start),
            end: position_at(self.text, self.name.end),
        }
    }

    /// Whether it names the asset `name`.
    pub(super) fn names(&self, name: &str) -> bool {
        self.text[self.name.clone()] == escaped(name, self.quote)
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Asset {
    Image,
    Music,
    Sample,
}

impl Asset {
    /// The name of each asset the project has, and the file it is, from
    /// the project's folder.
    pub(super) fn files(self, project: &Project) -> Vec<(String, String)> {
        let files = FsBacked::from_project_dir(project.root().to_path_buf());
        let in_folder = |folder: &str, extension: &str, names: Vec<String>| {
            let file = |name: String| {
                let path = format!("{folder}/{name}.{extension}");
                (name, path)
            };
            names.into_iter().map(file).collect()
        };
        let mut found: Vec<_> = match self {
            Asset::Image => in_folder("images", "png", files.image_names()),
            Asset::Music => files
                .music_entries()
                .into_iter()
                .map(|(name, extension)| {
                    let path = format!("music/{name}.{extension}");
                    (name, path)
                })
                .collect(),
            Asset::Sample => in_folder("sfx", "wav", files.sfx_stems()),
        };
        found.sort();
        // A track can be there in two formats.
        found.dedup_by(|a, b| a.0 == b.0);
        found
    }
}

/// The kind of asset a string names when `before` are the tokens in front
/// of it: the first argument of a call that takes one, the value of a
/// `sample` field, or that of `image` in `gfx.tri_batch`'s options.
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
        if field || quoted() {
            return Some(Asset::Sample);
        }
        let image = code(1) == "image" && matches!(code(2), "{" | "," | ";");
        return (image && in_tri_batch_options(text, before)).then_some(Asset::Image);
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
    open_bracket(text, before).is_some_and(|at| &text[before[at].range.clone()] == "{")
}

/// Whether `before` ends in a table written in a call of `gfx.tri_batch`.
fn in_tri_batch_options(text: &str, before: &[Token]) -> bool {
    let code = |at: Option<usize>| at.map_or("", |i| &text[before[i].range.clone()]);
    let table = open_bracket(text, before);
    let call = table.and_then(|table| open_bracket(text, &before[..table]));
    let back = |n: usize| code(call.and_then(|call| call.checked_sub(n)));
    code(table) == "{"
        && code(call) == "("
        && (back(1), back(2), back(3)) == ("tri_batch", ".", "gfx")
        && !matches!(back(4), "." | ":")
}

/// The innermost bracket still open after `before`: its place in there.
fn open_bracket(text: &str, before: &[Token]) -> Option<usize> {
    let mut closed = 0;
    for (at, token) in before.iter().enumerate().rev() {
        if token.kind != Kind::Symbol {
            continue;
        }
        match &text[token.range.clone()] {
            ")" | "]" | "}" => closed += 1,
            "(" | "[" | "{" if closed > 0 => closed -= 1,
            "(" | "[" | "{" => return Some(at),
            _ => {}
        }
    }
    None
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

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use mlua::prelude::*;

    use super::*;
    use crate::api::draw_fns::StandIns;
    use crate::game::{EngineLink, Game};
    use crate::lua_vm::LuaVm;

    /// The functions of `gfx` and `music` whose first argument is a string
    /// that names no asset.
    const NOT_AN_ASSET: [&str; 1] = ["gfx.shader_uniform"];

    /// The functions of `gfx` and `music` that take a string first, as a
    /// game finds them in `_draw`.
    fn functions_with_a_string_first() -> Vec<String> {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::write(dir.path().join("main.lua"), "").unwrap();
        let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_project_dir(dir.path().into()));
        let id = crate::game_id::GameId::resolve(Some("com.nekomata.completion-test"), None, None);
        let link = |_: &_| Ok(EngineLink::headless(id));
        let mut game = Game::build(&vfs, true, LuaVm::Lua55, link).unwrap();
        let lua = game.frame().lua;
        let gfx: LuaTable = lua.globals().get("gfx").unwrap();
        for (name, f) in StandIns::new(lua).unwrap().fns(None) {
            gfx.set(*name, f).unwrap();
        }
        // The argument check says what it wanted instead of a table.
        lua.load(
            r#"
            local found = {}
            for table_name, functions in pairs({ gfx = gfx, music = music }) do
              for name, f in pairs(functions) do
                if type(f) == "function" then
                  local ok, e = pcall(f, {})
                  if not ok and tostring(e):find("argument .1 to '.*' %(string") then
                    found[#found + 1] = table_name .. "." .. name
                  end
                end
              end
            end
            return found
            "#,
        )
        .eval()
        .unwrap()
    }

    #[test]
    fn every_function_that_takes_an_image_or_a_track_completes_its_name() {
        let mut functions = functions_with_a_string_first();
        functions.sort();
        assert!(functions.contains(&"gfx.img".into()), "{functions:?}");
        let without_names: Vec<_> = functions
            .iter()
            .filter(|function| {
                let call = format!("{function}(");
                asset_named_after(&call, &tokens(&call)).is_none()
            })
            .collect();
        assert_eq!(
            without_names, NOT_AN_ASSET,
            "a function that takes an asset's name goes in `asset_named_after`, any other here"
        );
    }
}
