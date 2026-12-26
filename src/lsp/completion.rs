//! Completion of the project's asset names (#527). Not built yet: the
//! code editor isn't told of it, so it never asks.

use gen_lsp_types as lt;

use super::documents::Documents;

pub(super) fn capability() -> Option<lt::CompletionOptions> {
    None
}

pub(super) fn answer(
    documents: &Documents,
    params: &lt::CompletionParams,
) -> Option<lt::CompletionResponse> {
    let at = &params.text_document_position_params;
    let (_project, _text) = documents.in_project(&at.text_document.uri)?;
    None
}
