//! A code editor, as far as the server can tell: it starts the built
//! `nekomata lsp`, writes messages to it and reads what comes back. It
//! shares no code with the server, not even the protocol's crates.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

#[cfg(not(luajit))]
pub const NEKOMATA: &str = env!("CARGO_BIN_EXE_nekomata");
#[cfg(luajit)]
pub const NEKOMATA: &str = env!("CARGO_BIN_EXE_nekomata-jit");

/// How long to wait for a message before the test fails. A hang takes 10 s
/// to be found, and on Windows other tests' checks can come first.
const PATIENCE: Duration = Duration::from_secs(120);

/// A folder of files that goes away with the test.
pub struct Folder(tempfile::TempDir);

impl Folder {
    /// A nekomata project with `files` in it.
    pub fn project(files: &[(&str, &str)]) -> Self {
        let folder = Self::plain(files);
        folder.write("meta/nekomata.lua", "---@meta\n");
        folder
    }

    /// Just `files`: what other Lua programs look like.
    pub fn plain(files: &[(&str, &str)]) -> Self {
        let folder = Self(tempfile::TempDir::new().unwrap());
        for (name, text) in files {
            folder.write(name, text);
        }
        folder
    }

    pub fn path(&self, name: &str) -> PathBuf {
        name.split('/')
            .fold(self.0.path().to_path_buf(), |path, part| path.join(part))
    }

    pub fn write(&self, name: &str, text: &str) {
        let path = self.path(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// The file `name`'s text, empty when there is none.
    pub fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.path(name)).unwrap_or_default()
    }
}

/// The marks of one file, as the server last sent them.
#[derive(Debug, PartialEq)]
pub struct Marks {
    pub file: PathBuf,
    /// Each one's line, from 1 as developers count, and its text.
    pub marks: Vec<(u64, String)>,
}

pub struct Server {
    process: Child,
    stdin: Option<ChildStdin>,
    messages: Receiver<Value>,
    /// Read while waiting for something else.
    skipped: VecDeque<Value>,
    last_id: u64,
    /// The `initialize` answer.
    pub about: Value,
    /// The user's data folders, where checks keep their save and their
    /// lock, so that tests don't wait for each other. Windows has no
    /// variable for them.
    home: tempfile::TempDir,
}

impl Server {
    /// A server with the settings a code editor starts it with, `null` for
    /// none.
    pub fn start(settings: Value) -> Self {
        Self::start_at(Path::new(NEKOMATA), settings)
    }

    /// The same with the engine at `nekomata`.
    pub fn start_at(nekomata: &Path, settings: Value) -> Self {
        let home = tempfile::TempDir::new().unwrap();
        let mut process = Command::new(nekomata)
            .arg("lsp")
            .env("HOME", home.path())
            .env("XDG_DATA_HOME", home.path().join("data"))
            .env("XDG_CACHE_HOME", home.path().join("cache"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = process.stdin.take();
        let mut stdout = BufReader::new(process.stdout.take().unwrap());
        let (sender, messages) = channel();
        std::thread::spawn(move || {
            while let Some(message) = read_message(&mut stdout) {
                if sender.send(message).is_err() {
                    break;
                }
            }
        });
        let mut server = Self {
            process,
            stdin,
            messages,
            skipped: VecDeque::new(),
            last_id: 0,
            about: Value::Null,
            home,
        };
        let answer = server.request(
            "initialize",
            json!({
                "processId": std::process::id(),
                "rootUri": null,
                "capabilities": {},
                "initializationOptions": settings,
            }),
        );
        server.about = answer["result"].clone();
        server.notify("initialized", json!({}));
        server
    }

    /// The cache folder of the server and of any `nekomata` with the same
    /// `HOME`. Windows has only the user's own.
    pub fn cache(&self) -> PathBuf {
        if cfg!(windows) {
            let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
            local.join("nekomata").join("nekomata").join("cache")
        } else if cfg!(target_os = "macos") {
            self.home
                .path()
                .join("Library/Caches/com.nekomata.nekomata")
        } else {
            self.home.path().join("cache").join("nekomata")
        }
    }

    pub fn notify(&mut self, method: &str, params: Value) {
        self.send(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    /// Sends a request and waits for its answer, with its `result` or its
    /// `error`.
    pub fn request(&mut self, method: &str, params: Value) -> Value {
        self.last_id += 1;
        let id = self.last_id;
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        self.wait_for(|message| message["id"] == id)
    }

    fn send(&mut self, message: Value) {
        let body = message.to_string();
        let stdin = self.stdin.as_mut().unwrap();
        write!(stdin, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        stdin.flush().unwrap();
    }

    /// Opens a file with `text`, which can differ from what is on disk.
    pub fn open(&mut self, path: &Path, text: &str) {
        self.open_as(&uri(path), text);
    }

    pub fn open_as(&mut self, uri: &str, text: &str) {
        self.notify(
            "textDocument/didOpen",
            json!({ "textDocument": {
                "uri": uri, "languageId": "lua", "version": 1, "text": text,
            } }),
        );
    }

    /// Edits an open file: `text` is all of it, not saved.
    pub fn change(&mut self, path: &Path, text: &str) {
        self.notify(
            "textDocument/didChange",
            json!({
                "textDocument": { "uri": uri(path), "version": 2 },
                "contentChanges": [{ "text": text }],
            }),
        );
    }

    /// Says the file was saved: write it first.
    pub fn save(&mut self, path: &Path) {
        self.notify(
            "textDocument/didSave",
            json!({ "textDocument": { "uri": uri(path) } }),
        );
    }

    /// The next marks the server sends.
    pub fn marks(&mut self) -> Marks {
        let message = self.wait_for(is_marks);
        let mark = |d: &Value| {
            assert_eq!(d["severity"], 1);
            assert_eq!(d["source"], "nekomata");
            (
                d["range"]["start"]["line"].as_u64().unwrap() + 1,
                d["message"].as_str().unwrap().to_string(),
            )
        };
        let params = &message["params"];
        Marks {
            file: path(params["uri"].as_str().unwrap()),
            marks: params["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .map(mark)
                .collect(),
        }
    }

    /// Fails if the server sends marks within `time`.
    pub fn expect_no_marks(&mut self, time: Duration) {
        assert!(!self.skipped.iter().any(is_marks), "{:?}", self.skipped);
        let until = Instant::now() + time;
        while let Ok(message) = self.messages.recv_timeout(left(until)) {
            assert!(!is_marks(&message), "{message}");
            self.skipped.push_back(message);
        }
    }

    /// The first message, already here or still to come, that `wanted`
    /// accepts.
    pub fn wait_for(&mut self, wanted: impl Fn(&Value) -> bool) -> Value {
        if let Some(i) = self.skipped.iter().position(&wanted) {
            return self.skipped.remove(i).unwrap();
        }
        let until = Instant::now() + PATIENCE;
        loop {
            match self.messages.recv_timeout(left(until)) {
                Ok(message) if wanted(&message) => return message,
                Ok(message) => self.skipped.push_back(message),
                Err(RecvTimeoutError::Timeout) => {
                    panic!("no such message came, only {:?}", self.skipped)
                }
                Err(RecvTimeoutError::Disconnected) => {
                    panic!("the server ended after {:?}", self.skipped)
                }
            }
        }
    }

    /// Closes the connection, as a code editor that ends or crashes does,
    /// and waits for the server to end.
    pub fn disconnect(&mut self) -> ExitStatus {
        self.stdin = None;
        self.wait()
    }

    /// Waits for the server to end by itself.
    pub fn wait(&mut self) -> ExitStatus {
        let until = Instant::now() + PATIENCE;
        while Instant::now() < until {
            if let Some(status) = self.process.try_wait().unwrap() {
                return status;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the server didn't end");
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // Closed, the server stops its check. A kill would leave it.
        self.stdin = None;
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until && matches!(self.process.try_wait(), Ok(None)) {
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn left(until: Instant) -> Duration {
    until.saturating_duration_since(Instant::now())
}

pub fn is_marks(message: &Value) -> bool {
    message["method"] == "textDocument/publishDiagnostics"
}

/// The next message, or `None` at the end. Anything else on the server's
/// standard output fails the read, and the test with it.
fn read_message(from: &mut impl BufRead) -> Option<Value> {
    let mut length = None;
    loop {
        let mut line = String::new();
        if from.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        let (name, value) = line.split_once(": ")?;
        match name {
            "Content-Length" => length = Some(value.parse().ok()?),
            "Content-Type" => {}
            // A log line can look like a header.
            _ => return None,
        }
    }
    let mut body = vec![0; length?];
    from.read_exact(&mut body).ok()?;
    serde_json::from_slice(&body).ok()
}

/// `path` as VS Code writes it.
pub fn uri(path: &Path) -> String {
    let path = path.to_str().unwrap().replace('\\', "/");
    let path = path.trim_start_matches('/');
    let mut uri = String::from("file:///");
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            uri.push(byte as char);
        } else {
            uri += &format!("%{byte:02X}");
        }
    }
    uri
}

fn path(uri: &str) -> PathBuf {
    let path = uri.strip_prefix("file:///").unwrap();
    let path = percent_encoding::percent_decode_str(path)
        .decode_utf8()
        .unwrap();
    if cfg!(windows) {
        path.replace('/', "\\").into()
    } else {
        format!("/{path}").into()
    }
}
