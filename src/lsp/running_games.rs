//! The script errors of the `nekomata dev`s running on a project, however
//! they were started: each leaves a **game record**
//! ([`crate::game_record`]), looked at a few times a second.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::documents::Documents;
use super::marks::{Mark, Marks, Source};
use super::project::Project;
use crate::game_record::{self, RecordedError};

/// How often the records are looked at.
const EVERY: Duration = Duration::from_millis(250);

pub(super) struct RunningGames {
    /// `None` when the system has no cache folder: no game has a record.
    records: Option<PathBuf>,
    /// The projects a file was open of. They stay when it closes, as a
    /// check's marks do.
    projects: Vec<Project>,
    looked_at: Option<Instant>,
}

impl Default for RunningGames {
    fn default() -> Self {
        Self {
            records: game_record::records_dir().ok(),
            projects: Vec::new(),
            looked_at: None,
        }
    }
}

impl RunningGames {
    /// How often to call [`Self::poll`] when nothing else happens. `None`
    /// is never: a project only comes with a message.
    pub(super) fn poll_every(&self) -> Option<Duration> {
        (!self.projects.is_empty()).then_some(EVERY)
    }

    /// Puts what the running games' records say now in `marks`. Also
    /// called after each message and while a check runs, so it does
    /// nothing when it looked a moment ago.
    pub(super) fn poll(&mut self, documents: &Documents, marks: &mut Marks) {
        let Some(records) = &self.records else {
            return;
        };
        // Without a project nothing calls this again soon, so a file that
        // just opened can't wait.
        if !self.projects.is_empty() && self.looked_at.is_some_and(|at| at.elapsed() < EVERY) {
            return;
        }
        self.looked_at = Some(Instant::now());
        for project in documents.projects() {
            if !self.projects.contains(&project) {
                self.projects.push(project);
            }
        }
        // Without its folder, a project has nothing to mark.
        self.projects.retain(|project| {
            let stays = project.root().is_dir();
            if !stays {
                marks.set(project, Source::RunningGame, vec![]);
            }
            stays
        });
        for project in &self.projects {
            // Unreadable for a moment, such as while a game writes on
            // Windows: what it said last still holds.
            if let Ok(errors) = game_record::errors_in(records, project.root()) {
                let errors = errors.into_iter().map(|e| mark(project, e)).collect();
                marks.set(project, Source::RunningGame, errors);
            }
        }
    }
}

fn mark(project: &Project, error: RecordedError) -> Mark {
    let file = error
        .file
        .split('/')
        .fold(project.root().to_path_buf(), |path, part| path.join(part));
    Mark::new(
        project,
        error.phase,
        error.message,
        Some((file, error.line)),
    )
}
