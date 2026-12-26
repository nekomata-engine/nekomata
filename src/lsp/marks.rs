//! The script errors marked in the code editor, whatever found them.
//!
//! Each [`Source`] keeps its own list per project. [`Marks::changes`]
//! merges them: an error both found is marked once.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use gen_lsp_types as lt;

use super::documents::Documents;
use super::project::Project;
use super::text;

/// What found an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Source {
    /// The check on save.
    Check,
    /// A `nekomata dev` on the project.
    #[cfg_attr(not(test), expect(dead_code, reason = "running_games isn't built yet"))]
    RunningGame,
}

/// A script error and its place in the code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Mark {
    file: PathBuf,
    /// From 0.
    line: u32,
    /// The phase it happened in, such as `_update`.
    phase: Option<String>,
    message: String,
}

impl Mark {
    /// `message` at `place`, a file and its line from 1, or at the top of
    /// `project`'s main script when the error has no place, as a hang.
    pub(super) fn new(
        project: &Project,
        phase: Option<String>,
        message: String,
        place: Option<(PathBuf, u32)>,
    ) -> Self {
        let (file, line) = place.unwrap_or_else(|| (project.main_script(), 1));
        Self {
            file,
            line: line.saturating_sub(1),
            phase,
            message,
        }
    }

    /// Whether both are the same error. The phase doesn't count: a file
    /// that fails to load fails a check's start and a live reload.
    fn same_error(&self, other: &Self) -> bool {
        self.file == other.file && self.line == other.line && self.message == other.message
    }

    fn diagnostic(&self, text: &str) -> lt::Diagnostic {
        let message = match &self.phase {
            Some(phase) => format!("{phase}: {}", self.message),
            None => self.message.clone(),
        };
        lt::Diagnostic {
            range: text::line_range(text, self.line),
            severity: Some(lt::DiagnosticSeverity::Error),
            source: Some("nekomata".into()),
            message: message.into(),
            code: None,
            code_description: None,
            tags: None,
            related_information: None,
            data: None,
        }
    }
}

#[derive(Default)]
pub(super) struct Marks {
    /// Per project root and source. The first source to list an error
    /// gives its text.
    found: BTreeMap<(PathBuf, Source), Vec<Mark>>,
    /// What the code editor shows now, under the URI it was given.
    shown: BTreeMap<PathBuf, (lt::Uri, Vec<Mark>)>,
}

impl Marks {
    /// Replaces what `source` found in `project`.
    pub(super) fn set(&mut self, project: &Project, source: Source, marks: Vec<Mark>) {
        let key = (project.root().to_path_buf(), source);
        if marks.is_empty() {
            self.found.remove(&key);
        } else {
            self.found.insert(key, marks);
        }
    }

    /// Forgets what `source` found, in every project.
    pub(super) fn clear(&mut self, source: Source) {
        self.found.retain(|(_, of), _| *of != source);
    }

    /// What to send so that the code editor shows the marks as they are
    /// now: each file whose marks changed, with all of them. Nothing when
    /// it already does.
    pub(super) fn changes(&mut self, documents: &Documents) -> Vec<lt::PublishDiagnosticsParams> {
        let mut now: BTreeMap<&Path, Vec<&Mark>> = BTreeMap::new();
        for mark in self.found.values().flatten() {
            let in_file = now.entry(&mark.file).or_default();
            if !in_file.iter().any(|other| other.same_error(mark)) {
                in_file.push(mark);
            }
        }
        let mut changes = Vec::new();
        self.shown.retain(|file, (uri, _)| {
            let stays = now.contains_key(file.as_path());
            if !stays {
                changes.push(lt::PublishDiagnosticsParams::new(uri.clone(), None, vec![]));
            }
            stays
        });
        for (file, marks) in now {
            let shown = self.shown.get(file);
            if shown.is_some_and(|(_, shown)| shown.iter().eq(marks.iter().copied())) {
                continue;
            }
            let uri = documents.uri_of(file);
            // Opened since, under a spelling of its own.
            if let Some((old, _)) = shown.filter(|(old, _)| *old != uri) {
                changes.push(lt::PublishDiagnosticsParams::new(old.clone(), None, vec![]));
            }
            let text = documents.text_at(file);
            let diagnostics = marks.iter().map(|mark| mark.diagnostic(&text)).collect();
            changes.push(lt::PublishDiagnosticsParams::new(
                uri.clone(),
                None,
                diagnostics,
            ));
            let marks = marks.into_iter().cloned().collect();
            self.shown.insert(file.to_path_buf(), (uri, marks));
        }
        changes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project on disk, and an error on each of `lines` of its main
    /// script.
    fn project() -> (tempfile::TempDir, Project) {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::create_dir(dir.path().join("meta")).unwrap();
        for file in ["main.lua", "meta/nekomata.lua"] {
            std::fs::write(dir.path().join(file), "one\ntwo\nthree\n").unwrap();
        }
        let project = Project::of(&dir.path().join("main.lua")).unwrap();
        (dir, project)
    }

    fn error(project: &Project, phase: &str, line: u32) -> Mark {
        let place = (project.main_script(), line);
        Mark::new(project, Some(phase.into()), "boom".into(), Some(place))
    }

    /// Each change as its lines, from 0.
    fn lines(changes: &[lt::PublishDiagnosticsParams]) -> Vec<Vec<u32>> {
        let lines = |c: &lt::PublishDiagnosticsParams| {
            c.diagnostics.iter().map(|d| d.range.start.line).collect()
        };
        changes.iter().map(lines).collect()
    }

    #[test]
    fn an_error_two_sources_found_is_marked_once_until_both_drop_it() {
        let (_dir, project) = project();
        let documents = Documents::default();
        let mut marks = Marks::default();
        marks.set(&project, Source::Check, vec![error(&project, "load", 2)]);
        assert_eq!(lines(&marks.changes(&documents)), [vec![1]]);

        let running = vec![error(&project, "_init", 2), error(&project, "_draw", 3)];
        marks.set(&project, Source::RunningGame, running);
        assert_eq!(lines(&marks.changes(&documents)), [vec![1, 2]]);
        assert_eq!(lines(&marks.changes(&documents)), Vec::<Vec<u32>>::new());

        marks.set(&project, Source::Check, vec![]);
        assert_eq!(lines(&marks.changes(&documents)), [vec![1, 2]]);
        marks.set(&project, Source::RunningGame, vec![]);
        assert_eq!(lines(&marks.changes(&documents)), [Vec::<u32>::new()]);
    }
}
