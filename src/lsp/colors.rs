//! The project's color beside each `gfx.COLOR_*` (#528). Not built yet:
//! the code editor isn't told of it, so it never asks.

use gen_lsp_types as lt;

use super::documents::Documents;

pub(super) fn capability() -> Option<lt::ColorProvider> {
    None
}

pub(super) fn answer(
    documents: &Documents,
    params: &lt::DocumentColorParams,
) -> Vec<lt::ColorInformation> {
    let Some((_project, _text)) = documents.in_project(&params.text_document.uri) else {
        return vec![];
    };
    vec![]
}

/// The Lua to write for a color picked in the code editor: none, the
/// swatches are read-only.
pub(super) fn presentations(_params: &lt::ColorPresentationParams) -> Vec<lt::ColorPresentation> {
    vec![]
}
