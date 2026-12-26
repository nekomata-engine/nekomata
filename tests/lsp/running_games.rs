//! The script errors of the `nekomata dev`s running on a project. A game
//! needs a window, so [`RunningGame`] stands in for one: it writes the
//! files `src/game_record.rs` does, whose own tests hold it to the same
//! ones.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::client::{Folder, Marks, Server};

/// Long enough for the server to look at the records a few times.
const A_WHILE: Duration = Duration::from_secs(1);

struct RunningGame {
    /// Holds the lock. `None` once the game was killed.
    lock: Option<File>,
    lock_file: PathBuf,
}

impl RunningGame {
    /// A game without an error on the project in `folder`, for the user
    /// `server` runs for.
    fn start(server: &Server, folder: &Folder, name: &str) -> Self {
        let project = folder.path("main.lua").canonicalize().unwrap();
        let project = project.parent().unwrap();
        let hash = Sha256::digest(project.to_str().unwrap().as_bytes());
        let hash: String = hash[..8].iter().map(|b| format!("{b:02x}")).collect();
        let folder_name = project.file_name().unwrap().to_str().unwrap();
        let folder_name = folder_name.replace(|c: char| !c.is_ascii_alphanumeric(), "");
        let dir = server
            .cache()
            .join("running")
            .join(format!("{folder_name}-{hash}"));
        std::fs::create_dir_all(&dir).unwrap();
        let lock_file = dir.join(format!("{name}.lock"));
        let lock = File::create(&lock_file).unwrap();
        lock.lock().unwrap();
        Self {
            lock: Some(lock),
            lock_file,
        }
    }

    fn fails(&self, phase: &str, file: &str, line: u32, message: &str) {
        self.records(&json!({
            "phase": phase, "message": message, "file": file, "line": line,
        }));
    }

    fn records(&self, error: &Value) {
        let new = self.lock_file.with_extension("new");
        std::fs::write(&new, error.to_string()).unwrap();
        let json = self.lock_file.with_extension("json");
        // Windows refuses while the server reads the old one.
        for _ in 0..100 {
            if std::fs::rename(&new, &json).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("can't replace {}", json.display());
    }

    fn is_fixed(&self) {
        std::fs::remove_file(self.lock_file.with_extension("json")).unwrap();
    }

    /// Ends without tidying up: only the system lets go of the lock.
    fn is_killed(&mut self) {
        self.lock = None;
    }
}

impl Drop for RunningGame {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.lock_file.with_extension("json"));
        let _ = std::fs::remove_file(&self.lock_file);
        let _ = std::fs::remove_dir(self.lock_file.parent().unwrap());
    }
}

const MAIN: &str = "function _update()\n  hit()\nend\n";

fn project() -> Folder {
    Folder::project(&[("main.lua", MAIN), ("world/enemy.lua", "return {}\n")])
}

fn open(server: &mut Server, folder: &Folder) -> PathBuf {
    let main = folder.path("main.lua");
    server.open(&main, &folder.read("main.lua"));
    main
}

fn marked(file: &Path, marks: &[(u64, &str)]) -> Marks {
    Marks {
        file: file.to_path_buf(),
        marks: marks.iter().map(|(l, m)| (*l, m.to_string())).collect(),
    }
}

#[test]
fn a_running_games_error_is_marked_until_it_is_fixed() {
    let folder = project();
    let mut server = Server::start(Value::Null);
    open(&mut server, &folder);
    let game = RunningGame::start(&server, &folder, "game");
    server.expect_no_marks(A_WHILE);

    game.fails("_update", "world/enemy.lua", 1, "ouch");
    let enemy = folder.path("world/enemy.lua");
    assert_eq!(server.marks(), marked(&enemy, &[(1, "_update: ouch")]));
    server.expect_no_marks(A_WHILE);

    game.is_fixed();
    assert_eq!(server.marks(), marked(&enemy, &[]));
}

#[test]
fn a_game_already_running_when_the_file_opens_is_marked_too() {
    let folder = project();
    let mut server = Server::start(Value::Null);
    let game = RunningGame::start(&server, &folder, "game");
    game.fails("_draw", "main.lua", 2, "boom");
    server.expect_no_marks(A_WHILE);

    let main = open(&mut server, &folder);
    assert_eq!(server.marks(), marked(&main, &[(2, "_draw: boom")]));
}

#[test]
fn a_killed_games_mark_goes_away() {
    let folder = project();
    let mut server = Server::start(Value::Null);
    let main = open(&mut server, &folder);
    let mut game = RunningGame::start(&server, &folder, "game");
    game.fails("_draw", "main.lua", 2, "boom");
    assert_eq!(server.marks(), marked(&main, &[(2, "_draw: boom")]));

    game.is_killed();
    assert_eq!(server.marks(), marked(&main, &[]));
}

#[test]
fn two_games_errors_are_both_marked_and_one_they_share_once() {
    let folder = project();
    let mut server = Server::start(Value::Null);
    let main = open(&mut server, &folder);
    let one = RunningGame::start(&server, &folder, "one");
    let two = RunningGame::start(&server, &folder, "two");
    one.fails("_update", "main.lua", 1, "first");
    assert_eq!(server.marks(), marked(&main, &[(1, "_update: first")]));
    two.fails("_update", "main.lua", 1, "first");
    server.expect_no_marks(A_WHILE);

    two.fails("_draw", "main.lua", 2, "second");
    let both = [(1, "_update: first"), (2, "_draw: second")];
    assert_eq!(server.marks(), marked(&main, &both));

    drop(one);
    assert_eq!(server.marks(), marked(&main, &[(2, "_draw: second")]));
}

#[test]
fn an_error_the_check_finds_too_is_marked_once() {
    let folder = project();
    let mut server = Server::start(Value::Null);
    let main = open(&mut server, &folder);
    let message = "global 'hit' is not callable (a nil value)";
    server.save(&main);
    let checked = server.marks();
    let [(2, text)] = checked.marks.as_slice() else {
        panic!("{checked:?}");
    };
    let text = text.strip_prefix("_update: ").unwrap_or(message);

    let game = RunningGame::start(&server, &folder, "game");
    game.fails("_update", "main.lua", 2, text);
    server.expect_no_marks(A_WHILE);

    // The check passes now, and the game still runs the old code.
    folder.write("main.lua", "function _update()\nend\n");
    server.save(&main);
    server.expect_no_marks(A_WHILE * 2);
    game.is_fixed();
    assert_eq!(server.marks(), marked(&main, &[]));
}

#[test]
fn turning_off_the_check_leaves_running_games_marked() {
    let folder = project();
    let mut server = Server::start(Value::Null);
    let main = open(&mut server, &folder);
    let game = RunningGame::start(&server, &folder, "game");
    game.fails("_update", "main.lua", 2, "boom");
    assert_eq!(server.marks(), marked(&main, &[(2, "_update: boom")]));
    server.notify(
        "workspace/didChangeConfiguration",
        json!({ "settings": { "nekomata": { "checkOnSave": false } } }),
    );
    server.expect_no_marks(A_WHILE);
}

#[test]
fn a_game_on_another_project_is_not_marked() {
    let folder = project();
    let other = project();
    let mut server = Server::start(Value::Null);
    open(&mut server, &folder);
    let game = RunningGame::start(&server, &other, "game");
    game.fails("_update", "main.lua", 2, "boom");
    server.expect_no_marks(A_WHILE);

    // Opened later, it is.
    let main = open(&mut server, &other);
    assert_eq!(server.marks(), marked(&main, &[(2, "_update: boom")]));
}
