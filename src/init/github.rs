//! What `nekomata init --github` adds to a project: the workflow that checks
//! the game on GitHub and releases its new versions, and the version of
//! nekomata it is checked on. Also the hints about them that `init` and
//! `nekomata refresh` print. The jobs themselves are nekomata's
//! `game-check.yml` and `game-release.yml`, which the workflow calls.

use super::{Ownership, TemplateFile};
use std::fs;
use std::path::Path;

/// The jobs of the manual's "Checking a game on GitHub" and "Releasing a game
/// on GitHub".
const CHECK_YML: &str = include_str!("../../templates/init/github_check.yml");
/// Where GitHub reads workflows, from the root of the repository.
const WORKFLOWS: &str = ".github/workflows";
const WORKFLOW: &str = ".github/workflows/check.yml";
const ENGINE_VERSION: &str = ".nekomata-version";

/// What `init --github` adds to a project.
#[derive(Default)]
pub(super) struct Additions {
    /// The files to write where there are none yet. `refresh` doesn't know
    /// them, so they are the developer's once written.
    pub files: Vec<TemplateFile>,
    /// What the developer has to know about them, or about those left out.
    pub notes: Vec<String>,
}

/// What to add to the project in `dir`, whose `main.lua` is there already,
/// from nekomata `engine_version`. Nothing in a subfolder of a repository, no
/// second workflow for a game that has one that checks it, and no release job
/// for a game that is released already.
pub(super) fn additions(dir: &Path, engine_version: &str) -> Additions {
    let mut additions = Additions::default();
    if is_in_subfolder(dir) {
        additions.notes.push(
            "nothing written for GitHub: it only reads workflows at the root of a repository, \
             and this game is in a subfolder of one. If the game gets a repository of its own, \
             run `git init` in its folder and then this command again. If not, add the workflow \
             at the root by hand: manual/github.md, \"Checking a game on GitHub\", has it, with a \
             `folder` setting."
                .into(),
        );
        return additions;
    }

    let workflows = Workflows::read(dir);
    let workflow_exists = dir.join(WORKFLOW).exists();
    match &workflows.check {
        Some(check) if !workflow_exists => additions.notes.push(format!(
            "no {WORKFLOW}: {WORKFLOWS}/{} checks this game already",
            check.file
        )),
        _ => {
            let mut contents = CHECK_YML;
            if workflows.release {
                contents = split_release_job().0;
            } else if !workflow_exists {
                additions.notes.extend(version_hint(dir));
            }
            additions.files.push(TemplateFile {
                rel: WORKFLOW,
                contents: contents.to_string(),
                ownership: Ownership::User,
            });
        }
    }

    // A development build's version has no release to install.
    if !engine_version.contains('-') {
        additions.files.push(TemplateFile {
            rel: ENGINE_VERSION,
            contents: format!("{engine_version}\n"),
            ownership: Ownership::User,
        });
    } else if !dir.join(ENGINE_VERSION).exists() {
        additions.notes.push(format!(
            "no {ENGINE_VERSION}: this nekomata is a development build, so GitHub checks the \
             game on the latest release"
        ));
    }
    additions
}

/// The workflow without its release job, and that job.
fn split_release_job() -> (&'static str, &'static str) {
    let at = CHECK_YML
        .find("  release:")
        .expect("the workflow has a release job");
    CHECK_YML.split_at(at)
}

/// Whether `dir` is in a git repository without being its root. A folder in no
/// repository isn't: it's a new game, to become one.
fn is_in_subfolder(dir: &Path) -> bool {
    let Ok(dir) = dir.canonicalize() else {
        return false;
    };
    // `.git` is a file in a submodule and in a worktree.
    !dir.join(".git").exists() && dir.ancestors().skip(1).any(|d| d.join(".git").exists())
}

/// What to know about the version in `main.lua` before the workflow's first
/// run: the release job fails without one or when it isn't three numbers, and
/// the first push releases a finished one. `None` for one such as `0.1.0-dev`,
/// which a new project has.
fn version_hint(dir: &Path) -> Option<String> {
    let main_lua = fs::read(dir.join("main.lua")).unwrap_or_default();
    let main_lua = String::from_utf8_lossy(&main_lua);
    let Some(version) = main_lua.lines().find_map(version_in) else {
        return Some(
            "main.lua has no version, and the release job fails without one; add a line such as \
             `local VERSION = \"0.1.0-dev\"`, or set `version_file` in the workflow to the file \
             that has it"
                .into(),
        );
    };
    let (numbers, unfinished) = match version.split_once('-') {
        Some((numbers, _)) => (numbers, true),
        None => (version, false),
    };
    let is_number = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    if numbers.split('.').count() != 3 || !numbers.split('.').all(is_number) {
        return Some(format!(
            "the version in main.lua is {version}, not three numbers such as 1.2.3, so the \
             release job fails; change it"
        ));
    }
    (!unfinished).then(|| {
        format!(
            "the first push to the main branch releases {version}, the version in main.lua, \
             unless v{version} is already a tag; make it {version}-dev to release nothing yet"
        )
    })
}

/// The version a line such as `VERSION = "1.2.3"` sets, read as
/// `game-release.yml` does with `sed`: in capitals or not, in either quotes,
/// starting with a digit.
fn version_in(line: &str) -> Option<&str> {
    const NAME: &str = "version";
    // Same length as `line`, so its positions hold there too.
    let lower = line.to_ascii_lowercase();
    lower.rmatch_indices(NAME).find_map(|(at, _)| {
        if line[..at].ends_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
            return None;
        }
        let value = line[at + NAME.len()..].trim_start().strip_prefix('=')?;
        let value = value.trim_start().strip_prefix(['"', '\''])?;
        let version = &value[..value.find(['"', '\''])?];
        version
            .starts_with(|c: char| c.is_ascii_digit())
            .then_some(version)
    })
}

/// What a project's workflows do for the game.
#[derive(Default)]
struct Workflows {
    /// The one that calls `game-check.yml`.
    check: Option<CheckJob>,
    /// Whether one releases the game, by calling `game-release.yml` or in its
    /// own way with `gh release create`.
    release: bool,
}

struct CheckJob {
    file: String,
    /// The job's id, for another job's `needs`.
    id: String,
}

impl Workflows {
    fn read(dir: &Path) -> Self {
        let mut found = Self::default();
        let Ok(entries) = fs::read_dir(dir.join(WORKFLOWS)) else {
            return found;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.extension().is_some_and(|e| e == "yml" || e == "yaml") {
                continue;
            }
            let text = fs::read_to_string(&path).unwrap_or_default();
            let lines: Vec<&str> = text
                .lines()
                .filter(|l| !l.trim_start().starts_with('#') && !l.trim().is_empty())
                .collect();
            found.release |= lines
                .iter()
                .any(|l| l.contains("/game-release.yml@") || l.contains("gh release create"));
            if let Some(call) = lines.iter().position(|l| l.contains("/game-check.yml@")) {
                found.check = Some(CheckJob {
                    file: entry.file_name().to_string_lossy().into_owned(),
                    id: job_of(&lines, call).unwrap_or("check").to_string(),
                });
            }
        }
        found
    }
}

/// The id of the job that the line at `at` is a setting of: the closest line
/// above that is indented less.
fn job_of<'a>(lines: &[&'a str], at: usize) -> Option<&'a str> {
    let indent = |l: &str| l.len() - l.trim_start().len();
    let job = lines[..at]
        .iter()
        .rfind(|l| indent(l) < indent(lines[at]))?;
    Some(job.split_once(':')?.0.trim())
}

/// The release job to add, for a project with a workflow that checks the game
/// and none that releases it. The files are the developer's, so nothing edits
/// them. `None` without a workflow: the project may not be on GitHub.
pub(super) fn release_hint(dir: &Path) -> Option<String> {
    let workflows = Workflows::read(dir);
    let CheckJob { file, id } = workflows.check.filter(|_| !workflows.release)?;
    let job = split_release_job()
        .1
        .trim_end()
        .replace("needs: check", &format!("needs: {id}"));
    Some(format!(
        "{WORKFLOWS}/{file} checks this game but nothing releases it. To release each new \
         version, add this job to it, with the file that has your `VERSION = \"1.2.3\"` line as \
         `version_file`. It releases on a push to the main branch, so the workflow has to run on \
         those (manual/github.md, \"Releasing a game on GitHub\"):\n\n{job}\n"
    ))
}

#[cfg(test)]
mod tests {
    use super::super::{CodeEditor, run};
    use super::*;
    use crate::manual_tests::chapter;
    use tempfile::tempdir;

    fn init_on_github(dir: &Path) {
        run(dir.to_str().unwrap(), None, true).unwrap();
    }

    /// The first YAML block under a heading of the manual's chapter.
    fn manual_yaml(heading: &str) -> &'static str {
        let (_, section) = chapter("github")
            .split_once(&format!("\n{heading}\n"))
            .unwrap();
        let (_, block) = section.split_once("```yaml\n").unwrap();
        block.split_once("```").unwrap().0
    }

    #[test]
    fn the_workflow_has_the_manuals_check_and_release_jobs() {
        let dir = tempdir().unwrap();
        init_on_github(dir.path());
        assert_eq!(
            fs::read_to_string(dir.path().join(WORKFLOW)).unwrap(),
            format!(
                "{}{}",
                manual_yaml("## Checking a game on GitHub"),
                manual_yaml("## Releasing a game on GitHub")
            )
        );
    }

    #[test]
    fn a_project_made_without_the_flag_has_no_files_for_github() {
        let dir = tempdir().unwrap();
        run(dir.path().to_str().unwrap(), None, false).unwrap();
        assert!(!dir.path().join(".github").exists());
        assert!(!dir.path().join(".nekomata-version").exists());
    }

    #[test]
    fn it_combines_with_a_code_editor() {
        let dir = tempdir().unwrap();
        run(dir.path().to_str().unwrap(), Some(CodeEditor::Zed), true).unwrap();
        assert!(dir.path().join(WORKFLOW).is_file());
        assert!(dir.path().join(".zed/tasks.json").is_file());
    }

    #[test]
    fn an_existing_workflow_and_version_are_left_alone() {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join(".github/workflows")).unwrap();
        for rel in [WORKFLOW, ".nekomata-version"] {
            fs::write(dir.path().join(rel), "mine").unwrap();
        }
        init_on_github(dir.path());
        for rel in [WORKFLOW, ".nekomata-version"] {
            let now = fs::read_to_string(dir.path().join(rel)).unwrap();
            assert_eq!(now, "mine", "{rel}");
        }
    }

    #[test]
    fn a_game_in_a_subfolder_of_a_repository_gets_no_files_for_github() {
        let repository = tempdir().unwrap();
        fs::create_dir(repository.path().join(".git")).unwrap();
        let game = repository.path().join("games/hop");
        init_on_github(&game);
        assert!(game.join("main.lua").is_file());
        assert!(!game.join(".github").exists());
        assert!(!game.join(".nekomata-version").exists());
    }

    #[test]
    fn a_game_at_the_root_of_a_repository_gets_them_even_inside_another() {
        let outer = tempdir().unwrap();
        fs::create_dir(outer.path().join(".git")).unwrap();
        let game = outer.path().join("hop");
        fs::create_dir(&game).unwrap();
        // A submodule's `.git` is a file.
        fs::write(game.join(".git"), "gitdir: ../.git/modules/hop\n").unwrap();
        init_on_github(&game);
        assert!(game.join(WORKFLOW).is_file());
    }

    #[test]
    fn a_release_writes_its_version_and_a_development_build_does_not() {
        let dir = tempdir().unwrap();
        let version_in = |engine| {
            additions(dir.path(), engine)
                .files
                .into_iter()
                .find(|f| f.rel == ".nekomata-version")
                .map(|f| f.contents)
        };
        assert_eq!(version_in("4.4.0").as_deref(), Some("4.4.0\n"));
        assert_eq!(version_in("4.4.0-dev"), None);
    }

    fn hint_for_main_lua(source: &str) -> Option<String> {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("main.lua"), source).unwrap();
        version_hint(dir.path())
    }

    #[test]
    fn a_new_project_starts_with_a_version_that_is_not_released() {
        let dir = tempdir().unwrap();
        init_on_github(dir.path());
        assert_eq!(version_hint(dir.path()), None);
        assert_eq!(hint_for_main_lua("VERSION = '1.3.0-dev'\n"), None);
    }

    #[test]
    fn a_main_lua_without_a_version_gets_the_line_to_add() {
        for source in [
            "",
            "local conversion = \"1.2.3\"\n",
            "VERSION = 3\n",
            "MYVERSION = \"1.2.3\"\n",
        ] {
            let hint = hint_for_main_lua(source).expect(source);
            assert!(hint.contains("`local VERSION = \"0.1.0-dev\"`"), "{hint}");
        }
    }

    #[test]
    fn a_finished_version_is_said_to_be_released_by_the_first_push() {
        for source in [
            "VERSION = \"1.2.3\"\nversion = \"2.0.0-dev\"\n",
            "return { [\"version\"] = 1, version='1.2.3' }",
            "-- é\nlocal Version   =   \"1.2.3\" -- the version\r\n",
        ] {
            let hint = hint_for_main_lua(source).expect(source);
            assert!(hint.contains("releases 1.2.3"), "{hint}");
        }
    }

    #[test]
    fn a_version_that_is_not_three_numbers_is_named() {
        for version in ["1.2", "1.2.3.4", "1.2.3b", "1..3", "1.2-dev"] {
            let hint = hint_for_main_lua(&format!("VERSION = \"{version}\"\n")).unwrap();
            assert!(hint.contains(&format!("is {version}, not three")), "{hint}");
        }
    }

    const CHECKS: &str = "jobs:\n  check:\n    \
        uses: nekomata-engine/nekomata/.github/workflows/game-check.yml@main\n";
    const RELEASES: &str = "jobs:\n  release:\n    \
        uses: nekomata-engine/nekomata/.github/workflows/game-release.yml@main\n";

    const OWN_RELEASE: &str = "      - run: gh release create \"$TAG\" --generate-notes\n";

    fn project_with(workflows: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join(".github/workflows")).unwrap();
        for (name, text) in workflows {
            fs::write(dir.path().join(".github/workflows").join(name), text).unwrap();
        }
        dir
    }

    fn hint_for_workflows(workflows: &[(&str, &str)]) -> Option<String> {
        release_hint(project_with(workflows).path())
    }

    #[test]
    fn a_game_checked_by_another_workflow_gets_no_second_one() {
        let dir = project_with(&[("tests.yml", CHECKS)]);
        init_on_github(dir.path());
        assert!(!dir.path().join(WORKFLOW).exists());
    }

    #[test]
    fn a_game_that_releases_itself_gets_the_check_job_alone() {
        let dir = project_with(&[("release.yml", OWN_RELEASE)]);
        init_on_github(dir.path());
        assert_eq!(
            fs::read_to_string(dir.path().join(WORKFLOW)).unwrap(),
            manual_yaml("## Checking a game on GitHub")
        );
    }

    #[test]
    fn the_release_job_to_add_waits_for_the_job_that_checks_the_game() {
        let named = CHECKS.replace("  check:\n", "  game:\n    # Ours.\n    name: Game\n");
        let hint = hint_for_workflows(&[("check.yml", &named)]).unwrap();
        assert!(hint.contains("    needs: game\n"), "{hint}");
    }

    #[test]
    fn a_version_is_read_from_a_main_lua_that_is_not_utf_8() {
        let dir = tempdir().unwrap();
        let source = b"-- \xff\nVERSION = \"1.3.0-dev\"\n";
        fs::write(dir.path().join("main.lua"), source).unwrap();
        assert_eq!(version_hint(dir.path()), None);
    }

    #[test]
    fn a_game_that_is_checked_but_not_released_gets_the_manuals_release_job() {
        let job = manual_yaml("## Releasing a game on GitHub");
        for name in ["check.yml", "tests.yaml"] {
            let hint = hint_for_workflows(&[(name, CHECKS)]).expect(name);
            assert!(hint.contains(name), "{hint}");
            assert!(hint.contains(job.trim_end()), "{hint}");
        }
        // A call that is commented out releases nothing.
        let off = "#    uses: nekomata-engine/nekomata/.github/workflows/game-release.yml@main\n";
        assert!(hint_for_workflows(&[("check.yml", &format!("{CHECKS}{off}"))]).is_some());
    }

    #[test]
    fn a_game_that_releases_itself_gets_no_release_hint() {
        assert_eq!(
            hint_for_workflows(&[("check.yml", CHECKS), ("release.yml", RELEASES)]),
            None
        );
        assert_eq!(
            hint_for_workflows(&[("check.yml", CHECKS), ("release.yml", OWN_RELEASE)]),
            None
        );
    }

    #[test]
    fn a_game_that_nekomata_does_not_check_on_github_gets_no_release_hint() {
        let dir = tempdir().unwrap();
        assert_eq!(release_hint(dir.path()), None);
        assert_eq!(hint_for_workflows(&[]), None);
        assert_eq!(hint_for_workflows(&[("site.yml", "jobs: {}\n")]), None);
        assert_eq!(hint_for_workflows(&[("notes.md", CHECKS)]), None);
    }

    #[test]
    fn a_project_made_for_github_gets_no_release_hint() {
        let dir = tempdir().unwrap();
        init_on_github(dir.path());
        assert_eq!(release_hint(dir.path()), None);
    }
}
