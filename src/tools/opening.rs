//! What `nekomata tools` opens: a project, or one of its instrument, song
//! and animation files, in the tab that edits it. The other **editor files**
//! each have one place in their tab, which opens on them by itself.

use std::path::{Path, PathBuf};

use super::instrument_rename::lua_files;

/// The tabs that list the files of a project folder and open one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ListTab {
    Instruments,
    Songs,
    Animations,
}

/// The project folders whose files a tab opens, and that tab.
const FOLDERS: [(&str, ListTab); 3] = [
    ("instruments", ListTab::Instruments),
    ("songs", ListTab::Songs),
    ("animations", ListTab::Animations),
];

/// An instrument, song or animation file of a project.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ListedFile {
    pub(super) project: PathBuf,
    pub(super) tab: ListTab,
    pub(super) name: String,
}

impl ListedFile {
    /// The file at `path`, which is absolute. `None` when no tab
    /// lists it: it isn't there, or it's another kind of file.
    pub(crate) fn at(path: &Path) -> Option<Self> {
        let folder = path.parent()?;
        let project = folder.parent()?;
        if !path.is_file() || !project.join("main.lua").is_file() {
            return None;
        }
        // Windows and macOS find a file by any spelling of its case, and
        // the tab knows it by one.
        let folder = folder.file_name()?.to_str()?;
        let (folder, tab) = FOLDERS
            .into_iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(folder))?;
        let file = path.file_name()?.to_str()?;
        let mut names: Vec<String> = lua_files(&project.join(folder))
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        let named = |n: &String| format!("{n}.lua") == file;
        let at = names.iter().position(named).or_else(|| {
            names
                .iter()
                .position(|n| format!("{n}.lua").eq_ignore_ascii_case(file))
        })?;
        Some(Self {
            project: project.to_path_buf(),
            tab,
            name: names.swap_remove(at),
        })
    }
}

/// The argument of `nekomata tools`, looked up.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Opening {
    /// The project, or the single-file game, as `cli::resolve_script_path`
    /// takes it.
    pub(super) project_path: Option<String>,
    /// `None` opens the window with no project loaded.
    pub(super) project_dir: Option<PathBuf>,
    /// The file to show. `None` starts on the first tab.
    pub(super) file: Option<ListedFile>,
}

impl Opening {
    /// Looks `arg` up:
    ///   - a directory is the project;
    ///   - an instrument, song or animation file of a project opens in it;
    ///   - `main.lua`, or a script outside any project, stands for the
    ///     folder it's in;
    ///   - any other file in a project is an error. A file deeper in is in
    ///     the nearest folder with `main.lua` and `meta/nekomata.lua`, as for
    ///     the language server;
    ///   - a path to nothing opens no project, unless it points into one.
    pub(super) fn of(arg: &str) -> Result<Self, String> {
        let project = |dir: &Path| Self {
            project_path: Some(arg.to_string()),
            project_dir: Some(dir.to_path_buf()),
            file: None,
        };
        let path = Path::new(arg);
        if path.is_dir() {
            return Ok(project(path));
        }
        let script = crate::cli::resolve_script_path(arg);
        let absolute = absolute(script.as_ref().map_or(path, Path::new));
        if let Some(file) = ListedFile::at(&absolute) {
            return Ok(Self {
                project_path: file.project.to_str().map(String::from),
                project_dir: Some(file.project.clone()),
                file: Some(file),
            });
        }
        let main = absolute
            .ancestors()
            .skip(1)
            .enumerate()
            // Further up, a `main.lua` alone can be any Lua program's.
            .filter(|(up, dir)| *up == 0 || dir.join("meta/nekomata.lua").is_file())
            .map(|(_, dir)| dir.join("main.lua"))
            .find(|main| main.is_file());
        match (script, main) {
            (Ok(script), main) if main.as_ref().is_none_or(|main| *main == absolute) => {
                Ok(Path::new(&script).parent().map(project).unwrap_or_default())
            }
            (Err(_), None) => Ok(Self {
                project_path: Some(arg.to_string()),
                ..Self::default()
            }),
            (Err(_), Some(_)) => Err(format!("there is no file {arg}")),
            (Ok(_), _) => Err(format!(
                "{arg} isn't an instrument, song or animation file. In a project, \
                 `nekomata tools` opens the project itself or a .lua file right in its \
                 instruments/, songs/ or animations/ folder"
            )),
        }
    }
}

/// `path` from the root, without a `..` in it.
fn absolute(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    // Only Unix keeps them: there, `..` after a link isn't the folder the
    // link is in.
    if absolute.components().any(|c| c.as_os_str() == "..") {
        absolute.canonicalize().unwrap_or(absolute)
    } else {
        absolute
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder with these files, each a plain table.
    fn folder(files: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for file in files {
            let path = dir.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "return {}\n").unwrap();
        }
        dir
    }

    fn open(dir: &tempfile::TempDir, file: &str) -> Result<Opening, String> {
        Opening::of(dir.path().join(file).to_str().unwrap())
    }

    #[test]
    fn a_file_in_an_editor_s_folder_opens_in_its_tab() {
        let dir = folder(&[
            "main.lua",
            "instruments/kick.lua",
            "songs/boss.lua",
            "animations/cat.lua",
        ]);
        for (path, tab, name) in [
            ("instruments/kick.lua", ListTab::Instruments, "kick"),
            ("songs/boss.lua", ListTab::Songs, "boss"),
            ("animations/cat.lua", ListTab::Animations, "cat"),
            // `run` and `check` take a script without its ending too.
            ("songs/boss", ListTab::Songs, "boss"),
        ] {
            let opening = open(&dir, path).unwrap();
            assert_eq!(opening.project_dir.as_deref(), Some(dir.path()), "{path}");
            let file = opening.file.unwrap();
            assert_eq!((file.tab, file.name.as_str()), (tab, name), "{path}");
        }
    }

    #[test]
    fn an_instrument_named_main_is_an_instrument() {
        let dir = folder(&["main.lua", "instruments/main.lua"]);
        let file = open(&dir, "instruments/main.lua").unwrap().file.unwrap();
        assert_eq!(file.tab, ListTab::Instruments);
    }

    #[test]
    fn a_project_opens_on_no_file() {
        let dir = folder(&["main.lua", "instruments/kick.lua"]);
        for path in ["", "main.lua", "main"] {
            let opening = open(&dir, path).unwrap();
            assert_eq!(opening.file, None, "{path}");
            let project = opening.project_dir.unwrap();
            assert!(project.join("main.lua").is_file(), "{path}");
        }
    }

    #[test]
    fn a_single_file_game_opens_the_folder_it_is_in() {
        let dir = folder(&["pong.lua", "instruments/kick.lua"]);
        let opening = open(&dir, "pong.lua").unwrap();
        assert_eq!(opening.project_dir.as_deref(), Some(dir.path()));
        assert_eq!(opening.file, None);
        let script = dir.path().join("pong.lua");
        assert_eq!(opening.project_path.as_deref(), script.to_str());
    }

    #[test]
    fn a_main_script_further_up_does_not_take_over_a_single_file_game() {
        let dir = folder(&["main.lua", "games/pong/pong.lua"]);
        let opening = open(&dir, "games/pong/pong.lua").unwrap();
        let pong = dir.path().join("games").join("pong");
        assert_eq!(opening.project_dir, Some(pong));
    }

    #[test]
    fn another_file_in_a_project_is_an_error_that_says_what_opens() {
        let dir = folder(&[
            "main.lua",
            "meta/nekomata.lua",
            "enemy.lua",
            "world/tiles.lua",
            "sends/cave.lua",
            "instruments/old/kick.lua",
            "instruments/notes.txt",
        ]);
        for path in [
            "enemy.lua",
            "world/tiles.lua",
            "sends/cave.lua",
            "instruments/old/kick.lua",
            "instruments/notes.txt",
        ] {
            let error = open(&dir, path).unwrap_err();
            for part in [path, "instruments/", "songs/", "animations/"] {
                let part = part.replace('/', std::path::MAIN_SEPARATOR_STR);
                let error = error.replace('/', std::path::MAIN_SEPARATOR_STR);
                assert!(error.contains(&part), "{path}: {error}");
            }
        }
    }

    #[test]
    fn a_file_that_is_missing_from_a_project_is_an_error() {
        let dir = folder(&["main.lua", "meta/nekomata.lua", "songs/boss.lua"]);
        let error = open(&dir, "songs/bos.lua").unwrap_err();
        assert!(error.contains("there is no file"), "{error}");
    }

    #[test]
    fn a_path_to_nothing_opens_no_project() {
        let dir = folder(&[]);
        let opening = open(&dir, "gone").unwrap();
        assert_eq!((opening.project_dir, opening.file), (None, None));
    }

    #[test]
    fn a_path_that_goes_up_leaves_the_project() {
        let dir = folder(&["pong.lua", "game/main.lua", "game/songs/boss.lua"]);
        assert_eq!(open(&dir, "game/../pong.lua").unwrap().file, None);
        let file = open(&dir, "game/songs/../songs/boss.lua").unwrap().file;
        assert_eq!(file.unwrap().name, "boss");
    }
}
