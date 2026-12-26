//! The project's color beside each `gfx.COLOR_*` (#528): the **palette
//! slot** the constant names, in the **palette** as the game loads it. The
//! files are read at each request, so a changed palette needs no notice.

use std::ops::Range;

use gen_lsp_types as lt;

use super::documents::Documents;
use super::lua_text::{self, Kind, Token};
use super::text;
use crate::palette::{COLOR_NAMES, Palette};

pub(super) fn capability() -> Option<lt::ColorProvider> {
    Some(true.into())
}

pub(super) fn answer(
    documents: &Documents,
    params: &lt::DocumentColorParams,
) -> Vec<lt::ColorInformation> {
    let Some((project, text)) = documents.in_project(&params.text_document.uri) else {
        return vec![];
    };
    let vfs = crate::vfs::FsBacked::from_project_dir(project.root().to_path_buf());
    let palette = crate::assets::project_palette(&vfs);
    constants(text)
        .into_iter()
        .filter_map(|(code, slot)| {
            Some(lt::ColorInformation {
                range: lt::Range {
                    start: text::position_at(text, code.start),
                    end: text::position_at(text, code.end),
                },
                color: color(&palette, slot)?,
            })
        })
        .collect()
}

/// The Lua to write for a color picked in the code editor: none, the
/// swatches are read-only.
pub(super) fn presentations(_params: &lt::ColorPresentationParams) -> Vec<lt::ColorPresentation> {
    vec![]
}

/// Each `gfx.COLOR_*` in the code of `text`: its bytes and its slot.
fn constants(text: &str) -> Vec<(Range<usize>, i32)> {
    let tokens = lua_text::tokens(text);
    let is = |i: usize, kind: Kind, wanted: &str| {
        let token: &Token = &tokens[i];
        token.kind == kind && text[token.range.clone()] == *wanted
    };
    (0..tokens.len().saturating_sub(2))
        .filter(|&i| is(i, Kind::Name, "gfx") && is(i + 1, Kind::Symbol, "."))
        // Another table's field, such as `theme.gfx`.
        .filter(|&i| i == 0 || !is(i - 1, Kind::Symbol, "."))
        .filter_map(|i| {
            let (table, name) = (&tokens[i], &tokens[i + 2]);
            let slot = slot(&text[name.range.clone()])?;
            (name.kind == Kind::Name).then_some((table.range.start..name.range.end, slot))
        })
        .collect()
}

/// The slot the constant `name` stands for.
fn slot(name: &str) -> Option<i32> {
    if name == "COLOR_TRUE_WHITE" {
        return Some(0);
    }
    (1..)
        .zip(COLOR_NAMES)
        .find_map(|(slot, n)| (n == name).then_some(slot))
}

/// The slot's color, `None` when `palette` doesn't have the slot: the game
/// draws magenta there, a warning and not a color of the project.
fn color(palette: &Palette, slot: i32) -> Option<lt::Color> {
    if slot as usize > palette.len() {
        return None;
    }
    let color = palette.lookup(slot);
    let channel = |c: u8| f32::from(c) / 255.0;
    Some(lt::Color::new(
        channel(color.r),
        channel(color.g),
        channel(color.b),
        1.0,
    ))
}
