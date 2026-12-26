//! The files open in the code editor, with their text as it is there,
//! saved or not.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use gen_lsp_types as lt;

use super::project::Project;
use super::uri;

#[derive(Default)]
pub(super) struct Documents {
    open: BTreeMap<PathBuf, Document>,
}

struct Document {
    /// As the code editor writes it: it may know the file by no other.
    uri: lt::Uri,
    text: String,
}

impl Documents {
    pub(super) fn open(&mut self, document: lt::TextDocumentItem) {
        if let Some(path) = uri::to_path(&document.uri) {
            let lt::TextDocumentItem { uri, text, .. } = document;
            self.open.insert(path, Document { uri, text });
        }
    }

    pub(super) fn change(&mut self, change: lt::DidChangeTextDocumentParams) {
        let uri = change.text_document.text_document_identifier.uri;
        let document = uri::to_path(&uri).and_then(|path| self.open.get_mut(&path));
        // The server asks for the whole text at each change.
        let text = change
            .content_changes
            .into_iter()
            .rev()
            .find_map(|c| match c {
                lt::TextDocumentContentChangeEvent::TextDocumentContentChangeWholeDocument(
                    whole,
                ) => Some(whole.text),
                lt::TextDocumentContentChangeEvent::TextDocumentContentChangePartial(_) => None,
            });
        if let (Some(document), Some(text)) = (document, text) {
            document.text = text;
        }
    }

    pub(super) fn close(&mut self, uri: &lt::Uri) {
        if let Some(path) = uri::to_path(uri) {
            self.open.remove(&path);
        }
    }

    /// What a request about the open file `uri` works on: the file's
    /// project and its text. `None` when it is in no project.
    pub(super) fn in_project(&self, uri: &lt::Uri) -> Option<(Project, &str)> {
        let path = uri::to_path(uri)?;
        let document = self.open.get(&path)?;
        Some((Project::of(&path)?, &document.text))
    }

    /// The project of each open file that is in one. The same one can come
    /// several times.
    pub(super) fn projects(&self) -> impl Iterator<Item = Project> {
        self.open.keys().filter_map(|path| Project::of(path))
    }

    /// The text of the file at `path`: the code editor's when it's open
    /// there, else the saved one. Empty when there is none.
    pub(super) fn text_at(&self, path: &Path) -> String {
        match self.open.get(path) {
            Some(document) => document.text.clone(),
            None => std::fs::read(path)
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                .unwrap_or_default(),
        }
    }

    /// The URI of the file at `path`: the code editor's own when it's open
    /// there.
    pub(super) fn uri_of(&self, path: &Path) -> lt::Uri {
        match self.open.get(path) {
            Some(document) => document.uri.clone(),
            None => uri::from_path(path),
        }
    }
}
