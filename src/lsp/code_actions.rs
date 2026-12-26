//! Opening an instrument, song or animation file in its **tools window**
//! tab (#529). Not built yet: the code editor isn't told of it, so it
//! never asks.

use gen_lsp_types as lt;

use super::documents::Documents;

pub(super) fn capability() -> Option<lt::CodeActionProvider> {
    None
}

/// The commands the actions run, which the code editor sends back to
/// [`execute`].
pub(super) fn command_capability() -> Option<lt::ExecuteCommandOptions> {
    None
}

pub(super) fn answer(
    documents: &Documents,
    params: &lt::CodeActionParams,
) -> Option<Vec<lt::CodeActionResponse>> {
    let (_project, _text) = documents.in_project(&params.text_document.uri)?;
    None
}

pub(super) fn execute(_params: &lt::ExecuteCommandParams) -> Option<lt::LspAny> {
    None
}
