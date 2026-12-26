//! The **game record**: what a running `nekomata dev` leaves in the user's
//! cache folder for the language server (`src/lsp/running_games.rs`), so a
//! code editor can mark the game's script error whoever started the game.
//!
//! Each project has a folder there, named after it, and each game running
//! on it two files with a name of its own:
//!
//! - `<name>.lock`, locked as long as the game runs. The system lets go of
//!   the lock when the game crashes or is killed, which tells its record
//!   from a running game's;
//! - `<name>.json`, the script error the game has now
//!   ([`RecordedError`]). There is none while it has no error.
//!
//! They are two files because a locked file can't be read on Windows. An
//! engine can read a record another version wrote, so a change to the
//! names or the fields has to keep the old ones working.

use std::fs::{File, TryLockError};
use std::io::{Error, ErrorKind, Result};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::game::Game;

/// The shortest time between two writes: an error whose text changes every
/// frame must not write a file every frame.
const WRITE_EVERY: Duration = Duration::from_millis(200);

/// A running game's script error, as its record holds it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct RecordedError {
    /// The phase it happened in, as [`ScriptError::phase`] names it.
    ///
    /// [`ScriptError::phase`]: crate::script_error::ScriptError::phase
    pub(crate) phase: Option<String>,
    pub(crate) message: String,
    /// Relative to the project's folder, with `/`: the code editor may
    /// spell that folder another way than the game does.
    pub(crate) file: String,
    /// From 1.
    pub(crate) line: u32,
}

/// The folder every project's records are in.
pub(crate) fn records_dir() -> crate::Result<PathBuf> {
    Ok(crate::templates::cache_dir()?.join("running"))
}

/// The folder in `records` for the games running on `project`:
/// `<folder name>-<hash of its path>`, the same however the path is
/// spelled.
fn project_records(records: &Path, project: &Path) -> Result<PathBuf> {
    let project = project.canonicalize()?;
    let name: String = project
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .take(40)
        .collect();
    let hash = Sha256::digest(project.to_string_lossy().as_bytes());
    let hash: String = hash[..8].iter().map(|b| format!("{b:02x}")).collect();
    Ok(records.join(format!("{name}-{hash}")))
}

/// The script errors of the games running on `project`.
pub(crate) fn errors_in(records: &Path, project: &Path) -> Result<Vec<RecordedError>> {
    let mut files: Vec<PathBuf> = match std::fs::read_dir(project_records(records, project)?) {
        Ok(entries) => entries.flatten().map(|entry| entry.path()).collect(),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e),
    };
    files.retain(|file| file.extension().is_some_and(|e| e == "json"));
    files.sort();
    let mut errors = Vec::new();
    for file in files {
        if !is_held(&file.with_extension("lock"))? {
            continue;
        }
        match std::fs::read(&file) {
            // One another version wrote in its own way says nothing here.
            Ok(json) => errors.extend(serde_json::from_slice::<RecordedError>(&json)),
            // Fixed since the folder was listed.
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(errors)
}

/// Whether a running game holds the lock on `file`. The lock tried here is
/// a shared one: two language servers looking at once don't take each
/// other for the game.
fn is_held(file: &Path) -> Result<bool> {
    let file = match File::open(file) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    match file.try_lock_shared() {
        Ok(()) => Ok(false),
        Err(TryLockError::WouldBlock) => Ok(true),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

/// The record of a game this process runs. Dropped, it's gone.
pub(crate) struct GameRecord {
    /// Holds the lock.
    _held: File,
    lock_file: PathBuf,
    /// The game's main script.
    script: PathBuf,
    /// The error as the record says it, in the game's own text.
    written: Option<String>,
    written_at: Option<Instant>,
}

impl GameRecord {
    /// Starts the record of the game whose main script is `script`, without
    /// an error. Clears away what killed games left there.
    pub(crate) fn start(records: &Path, script: &Path) -> Result<Self> {
        let script = std::path::absolute(script)?;
        let dir = project_records(records, project_of(&script))?;
        remove_leftovers(&dir);
        // Another game that starts or ends can take the folder or the
        // file away before it is locked.
        for _ in 0..10 {
            std::fs::create_dir_all(&dir)?;
            let new = tempfile::Builder::new()
                .prefix("game-")
                .suffix(".lock")
                .tempfile_in(&dir);
            let (held, lock_file) = match new {
                Ok(file) => file.keep().map_err(|e| e.error)?,
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            };
            if let Err(e) = held.lock() {
                let _ = std::fs::remove_file(&lock_file);
                return Err(e);
            }
            if lock_file.exists() {
                return Ok(Self {
                    _held: held,
                    lock_file,
                    script,
                    written: None,
                    written_at: None,
                });
            }
        }
        Err(Error::other("other games keep removing it"))
    }

    /// Makes the record say the script error `game` has at `now`. For each
    /// frame: it writes only when the error changed. A write that fails is
    /// tried again.
    pub(crate) fn update(&mut self, game: &Game, now: Instant) {
        let error = game.first_error_text();
        if error == self.written.as_deref()
            || self
                .written_at
                .is_some_and(|at| now.duration_since(at) < WRITE_EVERY)
        {
            return;
        }
        self.written_at = Some(now);
        let done = match game.first_error() {
            Some(error) => self.write(&self.recorded(error)),
            None => remove(&self.lock_file.with_extension("json")),
        };
        if done.is_ok() {
            self.written = error.map(String::from);
        }
    }

    fn recorded(&self, error: crate::script_error::ScriptError) -> RecordedError {
        let project = project_of(&self.script);
        let (file, line) = error
            .place
            .and_then(|place| Some((relative(&place.file, project)?, place.line)))
            .or_else(|| Some((relative(&self.script, project)?, 1)))
            .unwrap_or_default();
        RecordedError {
            phase: error.phase.map(String::from),
            message: error.message,
            file,
            line,
        }
    }

    /// In one step, so a reader finds all of the old error or all of the
    /// new one.
    fn write(&self, error: &RecordedError) -> Result<()> {
        let new = self.lock_file.with_extension("new");
        std::fs::write(&new, serde_json::to_vec(error)?)?;
        std::fs::rename(&new, self.lock_file.with_extension("json"))
    }
}

impl Drop for GameRecord {
    fn drop(&mut self) {
        remove_record(&self.lock_file);
        // Only goes when no other game has a record in it.
        if let Some(dir) = self.lock_file.parent() {
            let _ = std::fs::remove_dir(dir);
        }
    }
}

/// The folder of the game whose main script is `script`.
fn project_of(script: &Path) -> &Path {
    script.parent().unwrap_or(script)
}

/// `file` relative to `project`, with `/`.
fn relative(file: &Path, project: &Path) -> Option<String> {
    let parts: Option<Vec<&str>> = file
        .strip_prefix(project)
        .ok()?
        .components()
        .map(|part| match part {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect();
    Some(parts?.join("/"))
}

/// Removes the records in `dir` whose game is gone. One that can't be
/// removed stays, and is ignored.
fn remove_leftovers(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let file = entry.path();
        if file.extension().is_some_and(|e| e == "lock")
            && let Ok(lock) = File::open(&file)
            && lock.try_lock().is_ok()
        {
            remove_record(&file);
        }
    }
}

/// Removes a game's files, the lock last: without it, the others can't be
/// found again.
fn remove_record(lock_file: &Path) {
    let _ = std::fs::remove_file(lock_file.with_extension("new"));
    if remove(&lock_file.with_extension("json")).is_ok() {
        let _ = std::fs::remove_file(lock_file);
    }
}

/// Removes `file`, which may be gone already.
fn remove(file: &Path) -> Result<()> {
    match std::fs::remove_file(file) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::game::EngineLink;
    use crate::vfs::{FsBacked, VirtualFs};

    /// A `nekomata dev` without a window, on a project in a folder of its
    /// own.
    struct Dev {
        game: Game,
        record: GameRecord,
        now: Instant,
        saves: u64,
    }

    /// Keeps the tests that listen to songs out: a live reload and a reset
    /// stop every song there is.
    type EngineGuard = std::sync::MutexGuard<'static, ()>;

    /// A project and the folder its games' records are in.
    struct Folders {
        project: tempfile::TempDir,
        records: tempfile::TempDir,
        _engine: EngineGuard,
    }

    impl Folders {
        fn new(files: &[(&str, &str)]) -> Self {
            let folders = Self {
                project: tempfile::TempDir::new().unwrap(),
                records: tempfile::TempDir::new().unwrap(),
                _engine: crate::audio_engine::lock_engine_for_test(),
            };
            for (name, text) in files {
                folders.write(name, text);
            }
            folders
        }

        fn write(&self, name: &str, text: &str) -> PathBuf {
            let file = self.project.path().join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, text).unwrap();
            file
        }

        fn dev(&self) -> Dev {
            let script = self.project.path().join("main.lua");
            let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&script));
            let lua_vm = crate::config::declared_lua_vm(&vfs);
            let id = crate::game_id::GameId::resolve(Some("com.nekomata.record"), None, None);
            let game = Game::build(&vfs, true, lua_vm, |_| Ok(EngineLink::headless(id))).unwrap();
            let record = GameRecord::start(self.records.path(), &script).unwrap();
            let mut dev = Dev {
                game,
                record,
                now: Instant::now(),
                saves: 0,
            };
            dev.frame();
            dev
        }

        fn errors(&self) -> Vec<RecordedError> {
            errors_in(self.records.path(), self.project.path()).unwrap()
        }

        /// The one error recorded, as `phase file:line message`.
        fn error(&self) -> String {
            match self.errors().as_slice() {
                [e] => format!(
                    "{} {}:{} {}",
                    e.phase.as_deref().unwrap_or("-"),
                    e.file,
                    e.line,
                    e.message
                ),
                other => panic!("expected one error, got {other:?}"),
            }
        }
    }

    impl Dev {
        /// A frame as the session runs it, a second after the last one.
        fn frame(&mut self) {
            let _ = self.game.poll_reload();
            let frame = self.game.frame();
            if let Some(update) = frame.callbacks.update.as_ref() {
                crate::api::record_err(frame.last_error, "_update", update.call::<()>(0.0));
            }
            self.now += Duration::from_secs(1);
            self.record.update(&self.game, self.now);
        }

        fn save(&mut self, folders: &Folders, name: &str, text: &str) {
            let file = folders.write(name, text);
            self.saves += 1;
            let later = Duration::from_secs(3600 * self.saves);
            crate::vfs::touch(&file, std::time::SystemTime::now() + later);
            self.frame();
        }

        fn press(&mut self) {
            self.game
                .frame()
                .lua
                .globals()
                .set("Pressed", true)
                .unwrap();
        }
    }

    const FAILS_WHEN_PRESSED: &str = "\
Enemy = require('world.enemy')
function _update()
  if Pressed then Enemy.hit() end
end
";

    #[test]
    fn an_error_appears_when_it_happens_and_a_live_reload_fixes_it() {
        let folders = Folders::new(&[
            ("main.lua", FAILS_WHEN_PRESSED),
            (
                "world/enemy.lua",
                "return {\n  hit = function() error('ouch') end\n}\n",
            ),
        ]);
        let mut dev = folders.dev();
        assert_eq!(folders.errors(), []);

        dev.press();
        dev.frame();
        assert_eq!(folders.error(), "_update world/enemy.lua:2 ouch");

        dev.save(&folders, "world/enemy.lua", "return { hit = = }\n");
        let error = folders.error();
        assert!(error.starts_with("load world/enemy.lua:1 "), "{error}");
        // The old code still runs and fails, but the new one is in the
        // code editor.
        dev.frame();
        assert_eq!(folders.error(), error);

        dev.save(&folders, "world/enemy.lua", "\n\nerror('top')\n");
        assert_eq!(folders.error(), "load world/enemy.lua:3 top");

        dev.save(&folders, "world/enemy.lua", "return { hit = print }\n");
        assert_eq!(folders.errors(), []);
    }

    #[test]
    fn a_reset_fixes_an_error() {
        let folders = Folders::new(&[("main.lua", "function _init()\n  error('no')\nend\n")]);
        let mut dev = folders.dev();
        assert_eq!(folders.error(), "_init main.lua:2 no");

        // A live reload doesn't run `_init` again, so nothing fails now.
        dev.save(
            &folders,
            "main.lua",
            "function _init() error('still') end\n",
        );
        assert_eq!(folders.errors(), []);
        dev.game.reset();
        dev.frame();
        assert_eq!(folders.error(), "_init main.lua:1 still");

        folders.write("main.lua", "function _init() end\n");
        dev.game.reset();
        dev.frame();
        assert_eq!(folders.errors(), []);
    }

    #[test]
    fn a_menu_items_error_names_its_line() {
        let folders = Folders::new(&[(
            "main.lua",
            "neko.menu_item('Skip', function()\n  error('no level')\nend)\n",
        )]);
        let mut dev = folders.dev();
        dev.game.fire_menu_item(0);
        dev.frame();
        assert_eq!(folders.error(), "neko.menu_item main.lua:2 no level");
    }

    #[test]
    fn an_error_without_a_line_is_at_the_top_of_the_main_script() {
        let folders = Folders::new(&[("main.lua", "\n\n_init = error\n")]);
        let _dev = folders.dev();
        let error = folders.errors().remove(0);
        assert_eq!((error.file.as_str(), error.line), ("main.lua", 1));
    }

    #[test]
    fn an_error_that_changes_all_the_time_is_written_now_and_then() {
        let folders = Folders::new(&[(
            "main.lua",
            "N = 0\nfunction _update() N = N + 1; error('n' .. N) end\n",
        )]);
        let mut dev = folders.dev();
        assert_eq!(folders.error(), "_update main.lua:2 n1");
        let update = |dev: &mut Dev, ms| {
            let frame = dev.game.frame();
            let result = frame.callbacks.update.as_ref().unwrap().call::<()>(0.0);
            crate::api::record_err(frame.last_error, "_update", result);
            dev.record
                .update(&dev.game, dev.now + Duration::from_millis(ms));
        };
        update(&mut dev, 16);
        assert_eq!(folders.error(), "_update main.lua:2 n1");
        update(&mut dev, 1000);
        assert_eq!(folders.error(), "_update main.lua:2 n3");
    }

    #[test]
    fn two_games_on_one_project_keep_their_own_errors() {
        let folders = Folders::new(&[("main.lua", "function _update() error(Pressed or 'a') end")]);
        let one = folders.dev();
        let mut two = folders.dev();
        two.press();
        two.frame();
        assert_eq!(folders.errors().len(), 2);

        drop(one);
        assert_eq!(folders.errors().len(), 1);
        drop(two);
        assert_eq!(folders.errors(), []);
        let left = std::fs::read_dir(folders.records.path()).unwrap().count();
        assert_eq!(left, 0, "closed games leave nothing");
    }

    #[test]
    fn a_killed_games_record_is_ignored_and_the_next_game_clears_it() {
        let folders = Folders::new(&[("main.lua", "error('boom')")]);
        let dir = project_records(folders.records.path(), folders.project.path()).unwrap();
        drop(folders.dev());
        std::fs::create_dir_all(&dir).unwrap();
        // What a kill leaves: the files, and no lock.
        std::fs::write(dir.join("game-x.lock"), "").unwrap();
        let error = r#"{"phase":"load","message":"old","file":"main.lua","line":1}"#;
        std::fs::write(dir.join("game-x.json"), error).unwrap();
        assert_eq!(folders.errors(), []);

        let dev = folders.dev();
        assert_eq!(folders.error(), "load main.lua:1 boom");
        assert!(!dir.join("game-x.lock").exists());
        assert!(!dir.join("game-x.json").exists());
        drop(dev);
    }

    /// Any engine version can be at the other end.
    #[test]
    fn the_files_are_as_the_language_servers_tests_write_them() {
        let folders = Folders::new(&[("main.lua", "error('boom')")]);
        let _dev = folders.dev();
        let dir = project_records(folders.records.path(), folders.project.path()).unwrap();
        let json = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|file| file.extension().is_some_and(|e| e == "json"))
            .unwrap();
        assert!(json.with_extension("lock").is_file());
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&std::fs::read(json).unwrap()).unwrap(),
            serde_json::json!({
                "phase": "load", "message": "boom", "file": "main.lua", "line": 1,
            })
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_project_is_the_same_one_through_a_link() {
        let folders = Folders::new(&[("main.lua", "error('boom')")]);
        let _dev = folders.dev();
        let link = folders.records.path().join("link");
        std::os::unix::fs::symlink(folders.project.path(), &link).unwrap();
        assert_eq!(errors_in(folders.records.path(), &link).unwrap().len(), 1);
    }
}
