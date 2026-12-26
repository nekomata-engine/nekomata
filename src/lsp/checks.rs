//! The **checks** the server runs on save, one at a time: each is a
//! `nekomata check --report` in a process of its own, so what the game
//! prints stays out of the protocol, and a new save can stop it. Two
//! servers' checks don't overlap either: `check.rs` makes one wait for the
//! other.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};

use super::marks::Mark;
use super::project::Project;

/// How a check went.
pub(super) enum Outcome {
    Passed,
    ScriptError(Mark),
    /// It says nothing about the game, for this reason.
    NoResult(String),
}

pub(super) struct Checks {
    /// The `nekomata` to run: this one.
    nekomata: PathBuf,
    running: Option<Running>,
    /// Projects whose check a later save elsewhere stopped, the newest
    /// last.
    waiting: Vec<Project>,
}

struct Running {
    project: Project,
    /// The error is a check that couldn't start.
    process: std::io::Result<Process>,
}

struct Process {
    child: Child,
    /// Holds the report, and what a killed check leaves beside it.
    dir: tempfile::TempDir,
}

impl Checks {
    pub(super) fn new(nekomata: PathBuf) -> Self {
        Self {
            nekomata,
            running: None,
            waiting: Vec::new(),
        }
    }

    /// Checks `project` now, in place of the check that runs. When that
    /// one is another project's, it runs again afterwards.
    pub(super) fn start(&mut self, project: Project) {
        if let Some(mut running) = self.running.take() {
            running.stop();
            self.waiting.push(running.project);
        }
        self.waiting.retain(|waiting| *waiting != project);
        self.run(project);
    }

    fn run(&mut self, project: Project) {
        let process = Process::start(&self.nekomata, &project);
        self.running = Some(Running { project, process });
    }

    pub(super) fn running(&self) -> bool {
        self.running.is_some()
    }

    /// The check that ended since the last call. The next one starts.
    pub(super) fn finished(&mut self) -> Option<(Project, Outcome)> {
        let running = self.running.as_mut()?;
        let outcome = match &mut running.process {
            Ok(process) => match process.child.try_wait() {
                Ok(None) => return None,
                Ok(Some(status)) => outcome(&running.project, &process.dir, status),
                Err(e) => Outcome::NoResult(e.to_string()),
            },
            Err(e) => Outcome::NoResult(format!("it couldn't start: {e}")),
        };
        let project = self.running.take()?.project;
        if let Some(next) = self.waiting.pop() {
            self.run(next);
        }
        Some((project, outcome))
    }

    /// Stops the running check and drops the waiting ones.
    pub(super) fn stop(&mut self) {
        self.waiting.clear();
        if let Some(mut running) = self.running.take() {
            running.stop();
        }
    }
}

impl Drop for Checks {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Running {
    /// Ends the check, and waits until it's gone.
    fn stop(&mut self) {
        if let Ok(process) = &mut self.process {
            let _ = process.child.kill();
            let _ = process.child.wait();
        }
    }
}

impl Process {
    fn start(nekomata: &Path, project: &Project) -> std::io::Result<Self> {
        let dir = tempfile::TempDir::new()?;
        let mut command = Command::new(nekomata);
        command
            .args(["check", "--report"])
            .arg(report_in(&dir))
            .arg(project.root())
            // As in a terminal opened on the project, for a game that
            // opens files of its own.
            .current_dir(project.root())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // A code editor has no console, and a check would open one.
            command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
        }
        let child = command.spawn()?;
        Ok(Self { child, dir })
    }
}

fn report_in(dir: &tempfile::TempDir) -> PathBuf {
    dir.path().join("report.json")
}

/// What `check --report` writes, whatever the `status`.
#[derive(serde::Deserialize)]
struct Report {
    status: String,
    phase: Option<String>,
    message: Option<String>,
    file: Option<PathBuf>,
    line: Option<u32>,
}

/// What the check of `project` that ended with `status` left in `dir`.
fn outcome(project: &Project, dir: &tempfile::TempDir, status: ExitStatus) -> Outcome {
    // No report: it crashed, or the game ended the process itself.
    let Ok(report) = std::fs::read(report_in(dir)) else {
        return Outcome::NoResult(format!("it ended without a result ({status})"));
    };
    let report: Report = match serde_json::from_slice(&report) {
        Ok(report) => report,
        Err(e) => return Outcome::NoResult(format!("its report can't be read: {e}")),
    };
    let message = report.message.unwrap_or_default();
    match report.status.as_str() {
        "ok" => Outcome::Passed,
        "script_error" => Outcome::ScriptError(Mark::new(
            project,
            report.phase,
            message,
            report.file.zip(report.line),
        )),
        _ => Outcome::NoResult(message),
    }
}
