//! `nekomata share`: prints a link to the website's "Share a game" form
//! with what the project says about itself filled in. Nothing is sent: the
//! developer opens the link, answers the rest and submits it.

use std::path::Path;
use std::process::Command;

use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};

use crate::config::Config;
use crate::error::{Error, Result};
use crate::project_name::ProjectName;

const FORM: &str =
    "https://github.com/nekomata-engine/nekomata/issues/new?template=community_game.yml";

/// Prints the link for the project at `path_arg`.
pub fn run(path_arg: &str) -> Result<()> {
    let script = crate::cli::resolve_script_path(path_arg)?;
    // So that `.` has a folder name. Not `canonicalize`, whose Windows paths
    // git can't read.
    let script = std::path::absolute(&script)
        .map_err(|e| Error::Cli(format!("can't resolve {script}: {e}")))?;
    if script.file_name().is_none_or(|name| name != "main.lua") {
        return Err(Error::Cli(
            "the website takes a game that starts at a main.lua".into(),
        ));
    }
    let dir = script.parent().unwrap_or(Path::new("."));
    let source = Source::read(dir)?;
    if !source.tagged {
        crate::msg::warn!(
            "this commit has no tag, so the link names the commit. Tag the version you publish."
        );
    }
    let config = Config::read_for_export(&script);
    let hint = dir.file_name().and_then(|name| name.to_str());
    let name = ProjectName::resolve(config.name.as_deref(), hint);
    crate::msg::info!(
        "Push {} first. Then open this link, answer the rest and submit it:",
        source.version
    );
    println!(
        "{}",
        form_link(name.display(), &source, env!("CARGO_PKG_VERSION"))
    );
    Ok(())
}

/// Where a game's source is, as its git repository says.
#[derive(Debug, PartialEq)]
struct Source {
    repository: String,
    /// The game's folder in the repository, empty at the root.
    folder: String,
    /// The tag of the commit that is checked out, or the commit itself.
    version: String,
    tagged: bool,
}

impl Source {
    fn read(dir: &Path) -> Result<Self> {
        let commit = git(dir, &["rev-parse", "HEAD"]).ok_or_else(|| {
            Error::Cli(format!(
                "{} isn't in a git repository with a commit: the website takes games from one",
                dir.display()
            ))
        })?;
        let remote = git(dir, &["remote", "get-url", "origin"]).ok_or_else(|| {
            Error::Cli(
                "the repository has no `origin` remote: push it to a public place first".into(),
            )
        })?;
        let repository = https_address(&remote).ok_or_else(|| {
            Error::Cli(format!(
                "`origin` is {remote}, which isn't an address the website can read"
            ))
        })?;
        let folder = git(dir, &["rev-parse", "--show-prefix"]).unwrap_or_default();
        let tag = git(dir, &["describe", "--tags", "--exact-match", "HEAD"]);
        Ok(Self {
            repository,
            folder: folder.trim_end_matches('/').to_string(),
            tagged: tag.is_some(),
            version: tag.unwrap_or(commit),
        })
    }
}

/// What a git command prints, or `None` when it fails.
fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    out.status.success().then(|| text.trim().to_string())
}

/// A remote's address as the form takes it: over https, without a sign-in.
/// `None` for one that isn't on a server, such as a folder.
fn https_address(remote: &str) -> Option<String> {
    let rest = match remote.split_once("://") {
        Some(("https" | "http" | "ssh" | "git", rest)) => rest.to_string(),
        Some(_) => return None,
        // git@github.com:you/your-game.git
        None => {
            let (host, path) = remote.split_once(':')?;
            // `C:\games` and `./a:b` are folders.
            if host.len() < 2 || host.contains('/') {
                return None;
            }
            format!("{host}/{path}")
        }
    };
    let (host, path) = rest.split_once('/')?;
    let host = host.rsplit('@').next()?;
    // A port is ssh's own, so it says nothing about https.
    let host = host.split(':').next()?;
    let path = path.trim_end_matches('/').trim_end_matches(".git");
    Some(format!("https://{host}/{path}"))
}

/// The form's address with these answers in it. The names are the ids of the
/// form's fields.
fn form_link(title: &str, source: &Source, engine: &str) -> String {
    let answers = [
        ("game_title", title),
        ("repository", &source.repository),
        ("folder", &source.folder),
        ("commit", &source.version),
        ("engine", engine),
    ];
    let mut link = FORM.to_string();
    for (id, answer) in answers.iter().filter(|(_, answer)| !answer.is_empty()) {
        link += &format!("&{id}={}", utf8_percent_encode(answer, NON_ALPHANUMERIC));
    }
    link
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_with(remote: Option<&str>) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("game")).unwrap();
        std::fs::write(dir.path().join("game/main.lua"), "").unwrap();
        let run = |args: &[&str]| {
            let identity = ["-c", "user.name=T", "-c", "user.email=t@example.com"];
            let signing = ["-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false"];
            git(dir.path(), &[&identity, &signing, args].concat()).unwrap()
        };
        run(&["init", "-q"]);
        run(&["add", "-A"]);
        run(&["commit", "-q", "-m", "x"]);
        if let Some(remote) = remote {
            run(&["remote", "add", "origin", remote]);
        }
        dir
    }

    #[test]
    fn a_game_in_a_folder_at_a_tag_is_named_by_both() {
        let dir = repo_with(Some("git@github.com:ada/hop.git"));
        git(dir.path(), &["tag", "v1.2.0"]).unwrap();
        assert_eq!(
            Source::read(&dir.path().join("game")).unwrap(),
            Source {
                repository: "https://github.com/ada/hop".into(),
                folder: "game".into(),
                version: "v1.2.0".into(),
                tagged: true,
            }
        );
    }

    #[test]
    fn without_a_tag_the_commit_is_named() {
        let dir = repo_with(Some("https://github.com/ada/hop"));
        let source = Source::read(dir.path()).unwrap();
        assert_eq!(
            source.version,
            git(dir.path(), &["rev-parse", "HEAD"]).unwrap()
        );
        assert!(!source.tagged);
        assert_eq!(source.folder, "");
    }

    #[test]
    fn a_game_the_website_cant_fetch_is_an_error() {
        let read = |dir: &Path| Source::read(dir).unwrap_err().to_string();
        assert!(read(repo_with(None).path()).contains("no `origin` remote"));
        assert!(read(repo_with(Some("/srv/hop")).path()).contains("/srv/hop"));
        assert!(read(tempfile::tempdir().unwrap().path()).contains("isn't in a git repository"));
    }

    #[test]
    fn a_remote_becomes_an_https_address_without_its_sign_in() {
        for remote in [
            "https://github.com/ada/hop.git",
            "https://ada:secret@github.com/ada/hop/",
            "git@github.com:ada/hop.git",
            "ssh://git@github.com:22/ada/hop.git",
        ] {
            assert_eq!(
                https_address(remote).as_deref(),
                Some("https://github.com/ada/hop"),
                "{remote}"
            );
        }
        for remote in [r"C:\games\hop", "../hop", "file:///srv/hop", "./a:b/c"] {
            assert_eq!(https_address(remote), None, "{remote}");
        }
    }

    #[test]
    fn the_link_fills_in_the_form_and_leaves_out_what_is_empty() {
        let source = Source {
            repository: "https://github.com/ada/hop".into(),
            folder: String::new(),
            version: "v1".into(),
            tagged: true,
        };
        assert_eq!(
            form_link("Hop & Döner", &source, "4.3.0"),
            "https://github.com/nekomata-engine/nekomata/issues/new?template=community_game.yml\
             &game_title=Hop%20%26%20D%C3%B6ner&repository=https%3A%2F%2Fgithub%2Ecom%2Fada%2Fhop\
             &commit=v1&engine=4%2E3%2E0"
        );
    }

    #[test]
    fn the_form_has_every_field_the_link_fills_in() {
        let form = include_str!("../.github/ISSUE_TEMPLATE/community_game.yml");
        let source = Source {
            repository: "r".into(),
            folder: "f".into(),
            version: "v".into(),
            tagged: true,
        };
        let link = form_link("t", &source, "e");
        for answer in link.split('&').skip(1) {
            let id = answer.split('=').next().unwrap();
            assert!(form.contains(&format!("    id: {id}\n")), "{id}");
        }
    }
}
