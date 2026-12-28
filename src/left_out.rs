//! What `_config().export_exclude` leaves out of a **bundle**, and what
//! `nekomata export` warns about it.

use crate::bundle::Bundle;
use crate::preprocess::{CodeToken, CodeTokenKind, code_tokens, is_field_name};
use std::path::Path;

/// The files `_config().export_exclude` leaves out while
/// [`Bundle::from_project`] gathers a project, and what it found: hand it
/// to `from_project`, then print its [`LeftOut::warnings`].
#[derive(Default)]
pub struct LeftOut {
    entries: Vec<Entry>,
    /// The main script's file name on disk, which may not be `main.lua`.
    script: String,
    /// The files left out so far, as paths from the project's folder.
    files: Vec<String>,
}

/// One path of the list: a file, or a folder with everything under it.
struct Entry {
    path: String,
    matched: bool,
}

impl Entry {
    fn covers(&self, file: &str) -> bool {
        file.strip_prefix(self.path.as_str())
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }
}

impl LeftOut {
    /// `paths` is [`crate::config::Config::export_exclude`], and
    /// `script_path` the project's main script.
    pub fn new(paths: &[String], script_path: &Path) -> Self {
        Self {
            entries: paths
                .iter()
                .map(|path| Entry {
                    path: path.clone(),
                    matched: false,
                })
                .collect(),
            script: script_path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            files: Vec::new(),
        }
    }

    /// Whether to leave out `file`, a path from the project's folder with
    /// `/` separators that the bundle would take. Never asked about the
    /// main script, which always ships.
    pub fn takes(&mut self, file: &str) -> bool {
        let mut left_out = false;
        for entry in self.entries.iter_mut().filter(|e| e.covers(file)) {
            entry.matched = true;
            left_out = true;
        }
        if left_out {
            self.files.push(file.to_string());
        }
        left_out
    }

    /// What to tell the developer once `bundle` is gathered: the entries
    /// that left nothing out, and the bundled files that `require` a
    /// module left out, which would fail in the exported game.
    pub fn warnings(&self, bundle: &Bundle) -> Vec<String> {
        let mut out = Vec::new();
        for Entry { path, .. } in self.entries.iter().filter(|e| !e.matched) {
            out.push(if *path == self.script {
                format!("_config: export_exclude can't leave out the main script, {path}, skipped")
            } else {
                format!("_config: export_exclude names {path:?}, which matches nothing in the game")
            });
        }
        if self.files.is_empty() {
            return out;
        }
        let mut names: Vec<&str> = bundle.names().filter(|n| n.ends_with(".lua")).collect();
        names.sort_unstable();
        for name in names {
            let file = if name == "main.lua" {
                &self.script
            } else {
                name
            };
            for (line, module) in literal_requires(bundle.get(name).unwrap_or_default()) {
                if self.has_module(&module, bundle) {
                    out.push(format!(
                        "{file}:{line}: requires {module:?}, which export_exclude leaves out \
                         of the game"
                    ));
                }
            }
        }
        out
    }

    /// Whether `require(module)` finds a left-out file in development:
    /// the first of the files it tries that the project has.
    fn has_module(&self, module: &str, bundle: &Bundle) -> bool {
        crate::vfs::module_candidates(module)
            .into_iter()
            .flatten()
            .find_map(|file| {
                if self.files.contains(&file) {
                    Some(true)
                } else {
                    bundle.get(&file).map(|_| false)
                }
            })
            .unwrap_or(false)
    }
}

/// The modules Lua file `src` requires by a quoted name, `require "a"` or
/// `require("a")`, each with its line (from 1). A name built at runtime, in
/// a comment or in a long string doesn't count, nor does
/// `pcall(require, "a")`, which copes with a missing module.
fn literal_requires(src: &[u8]) -> Vec<(usize, String)> {
    let tokens = code_tokens(src);
    let text = |t: &CodeToken| &src[t.start..t.end];
    let punct = |t: Option<&CodeToken>, wanted: &[u8]| {
        t.is_some_and(|t| t.kind == CodeTokenKind::Punct && wanted.contains(&src[t.start]))
    };
    let mut out = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        if token.kind != CodeTokenKind::Name
            || text(token) != b"require"
            || is_field_name(src, token)
        {
            continue;
        }
        let in_parens = punct(tokens.get(i + 1), b"(");
        let at = i + 1 + usize::from(in_parens);
        let Some(name) = tokens.get(at).filter(|t| t.kind == CodeTokenKind::String) else {
            continue;
        };
        // `require("a" .. b)` goes on after the string.
        if in_parens && !punct(tokens.get(at + 1), b"),") {
            continue;
        }
        let quoted = String::from_utf8_lossy(text(name));
        out.push((token.line, quoted.trim_matches(['"', '\'']).to_string()));
    }
    out
}
