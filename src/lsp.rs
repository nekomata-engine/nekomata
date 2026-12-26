//! `nekomata lsp`: the language server a **code editor** starts and talks
//! to over standard input and output (ADR 0042). It runs beside
//! lua-language-server and gives what only nekomata knows about a
//! **project**.
//!
//! This module holds the message loop: it reads what the code editor
//! sends, and between two messages looks at what goes on outside it (the
//! running check, the running games). Each feature has a file of its own:
//!
//! - [`checks`]: a **check** on each save, whose script error [`marks`]
//!   shows on its line;
//! - [`running_games`]: the script errors of the `nekomata dev`s on the
//!   same projects, as [`marks`] too;
//! - [`completion`]: the names of the project's images, music and samples;
//! - [`pictures`]: the image itself beside its listed name, and on hover;
//! - [`colors`]: the project's color beside each `gfx.COLOR_*`;
//! - [`code_actions`]: opening an instrument, song or animation file in the
//!   **tools window**.
//!
//! They share [`project`] (which project a file is in), [`documents`] (the
//! text in the code editor, saved or not), [`text`] (positions in it),
//! [`lua_text`] (its tokens) and [`uri`].
//!
//! Standard output belongs to the protocol. Nothing in this process may
//! print there, so nothing here may log with `msg::info!` or run a game's
//! code.

mod checks;
mod code_actions;
mod colors;
mod completion;
mod documents;
mod lua_text;
mod marks;
mod pictures;
mod project;
mod running_games;
mod text;
mod uri;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use gen_lsp_types as lt;
use gen_lsp_types::{LspNotificationMethod, LspRequestMethod};
use lsp_server::{Connection, ErrorCode, Message, Notification, Request, Response};
use sola_raylib::consts::TraceLogLevel;

use checks::{Checks, Outcome};
use documents::Documents;
use marks::{Marks, Source};
use project::Project;
use running_games::RunningGames;

/// How often a running check is looked at.
const CHECK_POLL: Duration = Duration::from_millis(20);

/// `nekomata lsp`: serves the code editor until it says to end or goes
/// away.
pub(crate) fn run() -> crate::Result<()> {
    let error = |e: String| crate::Error::Cli(format!("language server: {e}"));
    let nekomata = std::env::current_exe()
        .map_err(|e| error(format!("locating the nekomata executable: {e}")))?;
    // raylib, which decodes the palette and the images, logs to standard output.
    // SAFETY: only sets the level, before anything else calls raylib.
    unsafe {
        sola_raylib::ffi::SetTraceLogLevel(TraceLogLevel::LOG_NONE as i32);
    }
    let (connection, io_threads) = Connection::stdio();
    let (id, params) = connection
        .initialize_start()
        .map_err(|e| error(e.to_string()))?;
    let settings = &params["initializationOptions"];
    let pictures = settings["pictures"].as_bool().unwrap_or(false);
    let mut server = Server {
        connection,
        documents: Documents::default(),
        marks: Marks::default(),
        checks: Checks::new(nekomata.clone()),
        nekomata,
        running_games: RunningGames::default(),
        check_on_save: check_on_save(settings).unwrap_or(true),
        pictures,
        told: BTreeMap::new(),
        shut_down: false,
    };
    let about = lt::InitializeResult::new(
        capabilities(pictures),
        Some(lt::ServerInfo::new(
            "nekomata".into(),
            Some(env!("CARGO_PKG_VERSION").into()),
        )),
    );
    let end = match server.send(Response::new_ok(id, about)) {
        Ok(()) => server.serve(),
        Err(gone) => Err(gone),
    };
    let shut_down = server.shut_down;
    // Stops the running check, and closes the channel the threads wait on.
    drop(server);
    match end {
        // The code editor is gone, and the reader may still wait for it.
        Err(Gone) => Ok(()),
        Ok(End::Closed) => io_threads.join().map_err(|e| error(e.to_string())),
        Ok(End::Exit) => {
            io_threads.join().map_err(|e| error(e.to_string()))?;
            // The protocol asks for a failure here.
            if shut_down {
                Ok(())
            } else {
                Err(error("told to exit before being shut down".into()))
            }
        }
    }
}

/// What the server can do, as the code editor is told once at the start.
/// Each feature gives its own part. `pictures` is whether it asked for them.
fn capabilities(pictures: bool) -> lt::ServerCapabilities {
    lt::ServerCapabilities {
        text_document_sync: Some(
            lt::TextDocumentSyncOptions {
                open_close: Some(true),
                change: Some(lt::TextDocumentSyncKind::Full),
                save: Some(true.into()),
                ..Default::default()
            }
            .into(),
        ),
        completion_provider: Some(completion::capability(pictures)),
        hover_provider: pictures.then(|| true.into()),
        color_provider: Some(colors::capability()),
        code_action_provider: Some(code_actions::capability()),
        execute_command_provider: Some(code_actions::command_capability()),
        ..Default::default()
    }
}

/// A `nekomata` to start beside the server, which nobody sees or hears:
/// standard output belongs to the protocol, and on Windows a console would
/// open, because a code editor has none.
fn quiet_command(nekomata: &Path) -> Command {
    let mut command = Command::new(nekomata);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    }
    command
}

/// The `checkOnSave` setting in `settings`, the code editor's settings for
/// nekomata. `None` when it isn't there.
fn check_on_save(settings: &serde_json::Value) -> Option<bool> {
    settings.get("checkOnSave")?.as_bool()
}

/// The code editor doesn't take messages any more.
struct Gone;

/// Why the server ends.
enum End {
    /// The code editor said `exit`.
    Exit,
    /// It closed standard input.
    Closed,
}

struct Server {
    connection: Connection,
    /// This engine's file, looked up at the start: `nekomata update` can
    /// replace it while the server runs.
    nekomata: PathBuf,
    documents: Documents,
    marks: Marks,
    checks: Checks,
    running_games: RunningGames,
    check_on_save: bool,
    /// The code editor asked for pictures, so it can draw them.
    pictures: bool,
    /// Per project root, what the developer was last told about a check
    /// that gave no result, so that each save doesn't repeat it.
    told: BTreeMap<PathBuf, String>,
    /// The code editor said `shutdown`: only `exit` is left.
    shut_down: bool,
}

impl Server {
    fn serve(&mut self) -> Result<End, Gone> {
        loop {
            let wait = if self.checks.running() {
                Some(CHECK_POLL)
            } else {
                self.running_games.poll_every()
            };
            let received = match wait {
                Some(wait) => self
                    .connection
                    .receiver
                    .recv_timeout(wait)
                    .map_err(|e| e.is_timeout()),
                None => self.connection.receiver.recv().map_err(|_| false),
            };
            match received {
                Ok(Message::Request(request)) => self.on_request(request)?,
                Ok(Message::Notification(n)) if n.method == "exit" => return Ok(End::Exit),
                Ok(Message::Notification(notification)) => self.on_notification(notification),
                // The server asks the code editor nothing.
                Ok(Message::Response(_)) => {}
                Err(true) => {}
                Err(false) => return Ok(End::Closed),
            }
            if let Some((project, outcome)) = self.checks.finished() {
                self.on_checked(&project, outcome)?;
            }
            self.running_games.poll(&self.documents, &mut self.marks);
            for changed in self.marks.changes(&self.documents) {
                self.notify::<lt::PublishDiagnosticsNotification>(changed)?;
            }
        }
    }

    fn on_request(&mut self, request: Request) -> Result<(), Gone> {
        if self.shut_down {
            return self.send(Response::new_err(
                request.id,
                ErrorCode::InvalidRequest as i32,
                "the server is shut down".into(),
            ));
        }
        let documents = &self.documents;
        let response = match LspRequestMethod::from(request.method.as_str()) {
            LspRequestMethod::Shutdown => {
                self.shut_down = true;
                self.checks.stop();
                Response::new_ok(request.id, ())
            }
            LspRequestMethod::TextDocumentCompletion => {
                reply::<lt::CompletionRequest>(request, |p| completion::answer(documents, &p))
            }
            LspRequestMethod::CompletionItemResolve if self.pictures => {
                reply::<lt::CompletionResolveRequest>(request, pictures::resolve)
            }
            LspRequestMethod::TextDocumentHover if self.pictures => {
                reply::<lt::HoverRequest>(request, |p| pictures::hover(documents, &p))
            }
            LspRequestMethod::TextDocumentDocumentColor => {
                reply::<lt::DocumentColorRequest>(request, |p| colors::answer(documents, &p))
            }
            LspRequestMethod::TextDocumentColorPresentation => {
                reply::<lt::ColorPresentationRequest>(request, |p| colors::presentations(&p))
            }
            LspRequestMethod::TextDocumentCodeAction => {
                reply::<lt::CodeActionRequest>(request, |p| code_actions::answer(documents, &p))
            }
            LspRequestMethod::WorkspaceExecuteCommand => {
                let id = request.id.clone();
                let mut done = Ok(());
                let response = reply::<lt::ExecuteCommandRequest>(request, |p| {
                    done = code_actions::execute(&self.nekomata, &p);
                    None
                });
                match done {
                    Ok(()) => response,
                    Err(why) => Response::new_err(id, ErrorCode::RequestFailed as i32, why),
                }
            }
            _ => Response::new_err(
                request.id,
                ErrorCode::MethodNotFound as i32,
                format!("nekomata doesn't answer {}", request.method),
            ),
        };
        self.send(response)
    }

    fn on_notification(&mut self, notification: Notification) {
        if self.shut_down {
            return;
        }
        match LspNotificationMethod::from(notification.method.as_str()) {
            LspNotificationMethod::TextDocumentDidOpen => {
                with::<lt::DidOpenTextDocumentNotification>(notification, |p| {
                    self.documents.open(p.text_document);
                });
            }
            LspNotificationMethod::TextDocumentDidChange => {
                with::<lt::DidChangeTextDocumentNotification>(notification, |p| {
                    self.documents.change(p);
                });
            }
            LspNotificationMethod::TextDocumentDidClose => {
                with::<lt::DidCloseTextDocumentNotification>(notification, |p| {
                    self.documents.close(&p.text_document.uri);
                });
            }
            LspNotificationMethod::TextDocumentDidSave => {
                with::<lt::DidSaveTextDocumentNotification>(notification, |p| {
                    self.on_saved(&p.text_document.uri);
                });
            }
            LspNotificationMethod::WorkspaceDidChangeConfiguration => {
                let settings = &notification.params["settings"]["nekomata"];
                if let Some(on) = check_on_save(settings) {
                    self.set_check_on_save(on);
                }
            }
            _ => {}
        }
    }

    fn on_saved(&mut self, uri: &lt::Uri) {
        let Some(path) = uri::to_path(uri) else {
            return;
        };
        let is_lua = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("lua"));
        if self.check_on_save
            && is_lua
            && let Some(project) = Project::of(&path)
        {
            self.checks.start(project);
        }
    }

    /// Turned off, nothing would take an earlier check's marks away.
    fn set_check_on_save(&mut self, on: bool) {
        self.check_on_save = on;
        if !on {
            self.checks.stop();
            self.marks.clear(Source::Check);
        }
    }

    fn on_checked(&mut self, project: &Project, outcome: Outcome) -> Result<(), Gone> {
        let (marks, trouble) = match outcome {
            Outcome::Passed => (vec![], None),
            Outcome::ScriptError(mark) => (vec![mark], None),
            // An earlier error may be fixed by now: better none than an
            // old one.
            Outcome::NoResult(why) => (vec![], Some(why)),
        };
        self.marks.set(project, Source::Check, marks);
        let root = project.root().to_path_buf();
        let Some(why) = trouble else {
            self.told.remove(&root);
            return Ok(());
        };
        let message = format!("nekomata couldn't check {}: {why}", root.display());
        if self.told.insert(root, message.clone()).as_ref() == Some(&message) {
            return Ok(());
        }
        self.notify::<lt::ShowMessageNotification>(lt::ShowMessageParams {
            kind: lt::MessageType::Warning,
            message,
        })
    }

    fn notify<N: lt::Notification>(&self, params: N::Params) -> Result<(), Gone> {
        self.send(Notification::new(N::METHOD.as_str().into(), params))
    }

    fn send(&self, message: impl Into<Message>) -> Result<(), Gone> {
        self.connection
            .sender
            .send(message.into())
            .map_err(|_| Gone)
    }
}

/// Answers `request` with what `answer` makes of its parameters.
fn reply<R: lt::Request>(
    request: Request,
    answer: impl FnOnce(R::Params) -> R::Result,
) -> Response {
    match serde_json::from_value(request.params) {
        Ok(params) => Response::new_ok(request.id, answer(params)),
        Err(e) => Response::new_err(request.id, ErrorCode::InvalidParams as i32, e.to_string()),
    }
}

/// Runs `act` on `notification`'s parameters. One that can't be read is
/// skipped: a notification has no answer.
fn with<N: lt::Notification>(notification: Notification, act: impl FnOnce(N::Params)) {
    if let Ok(params) = serde_json::from_value(notification.params) {
        act(params);
    }
}
