//! `nekomata init`: bootstrap a new project. Templates are baked into the
//! binary at build time via `include_str!`, so the docs and LSP stubs in
//! a freshly-init'd project always match the version of `nekomata` that
//! created it.

use crate::{Error, Result};
use clap::ValueEnum;
use std::fs;
use std::path::Path;

mod github;

const MAIN_LUA: &str = include_str!("../templates/init/main.lua");
// The engine repo dogfoods its own .luarc.json; reuse it as the user
// template so config improvements flow into new projects automatically.
const LUARC_JSON: &str = include_str!("../.luarc.json");
const GITIGNORE: &str = include_str!("../templates/init/gitignore");
const META_NEKOMATA_LUA: &str = include_str!("../meta/nekomata.lua");
// The full user manual. `README.md` is only the repo's short front page.
const MANUAL_MD: &str = include_str!("../NEKOMATA_MANUAL.md");
// The manual's chapters, by their path in a project: every `.md` file in the
// repo's `manual/`, listed by `build.rs`. None while the manual is one file.
const MANUAL_CHAPTERS: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/manual_chapters.rs"));
// Agent guidance: the engine's part, and the two stubs that lead to it. The
// sources drop the special casing (`agents.md`, not `AGENTS.md`) so agents
// working in the engine repo don't load them as the repo's own memory.
const NEKOMATA_AGENTS_MD: &str = include_str!("../templates/init/nekomata_agents.md");
const AGENTS_MD: &str = include_str!("../templates/init/agents.md");
const CLAUDE_MD: &str = include_str!("../templates/init/claude.md");
// Zed fills in `$ZED_FILE` itself, and offers a task that uses it only while a
// file is open. A task with no `cwd` runs in the folder that is open in Zed.
const ZED_TASKS_JSON: &str = include_str!("../templates/init/zed_tasks.json");
// Where the docs and the guidance land in a project, and the import that makes
// CLAUDE.md read AGENTS.md.
const MANUAL: &str = "NEKOMATA_MANUAL.md";
/// The folder of the manual's chapters in a project.
pub(crate) const MANUAL_DIR: &str = "manual";
const GUIDANCE: &str = "NEKOMATA_AGENTS.md";
const AGENTS: &str = "AGENTS.md";
const CLAUDE: &str = "CLAUDE.md";
const CLAUDE_IMPORT: &str = "@AGENTS.md";

/// Who owns a template file once `init` has written it, which decides what
/// `nekomata refresh` does with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ownership {
    /// The developer's from the start (`main.lua`, `.gitignore`, a code
    /// editor's files, GitHub's): `refresh` never touches it, even when it's missing.
    User,
    /// The developer's to edit, but every project should have one
    /// (`AGENTS.md`, `CLAUDE.md`): `refresh` creates it when missing and
    /// never overwrites it.
    Seeded,
    /// The engine's, matching its version (`meta/nekomata.lua`,
    /// `.luarc.json`, `NEKOMATA_AGENTS.md`): `refresh` creates it when
    /// missing and overwrites it when it differs.
    Engine,
    /// The engine's too, and one of the files that make up the manual:
    /// `refresh` updates them all as one item, and removes those of
    /// nekomata's in [`MANUAL_DIR`] that this version doesn't have.
    Manual,
}

/// One template file written at init time.
pub(crate) struct TemplateFile {
    pub rel: &'static str,
    pub contents: String,
    pub ownership: Ownership,
}

/// Single source of truth for the files every project gets: `init` writes
/// them and `refresh` re-syncs them. Adding a new file here automatically
/// picks it up in both commands; its `ownership` decides what `refresh` does
/// with it. What only one code editor needs is in [`CodeEditor::files`], and
/// what only a game on GitHub needs in [`github::additions`].
pub(crate) fn template_files() -> Vec<TemplateFile> {
    let mut files = vec![
        TemplateFile {
            rel: "main.lua",
            contents: MAIN_LUA.to_string(),
            ownership: Ownership::User,
        },
        TemplateFile {
            rel: ".luarc.json",
            contents: LUARC_JSON.to_string(),
            ownership: Ownership::Engine,
        },
        TemplateFile {
            rel: ".gitignore",
            contents: GITIGNORE.to_string(),
            ownership: Ownership::User,
        },
        TemplateFile {
            rel: MANUAL,
            contents: stamp_markdown(MANUAL_MD),
            ownership: Ownership::Manual,
        },
        TemplateFile {
            rel: "meta/nekomata.lua",
            contents: stamp_meta_lua(META_NEKOMATA_LUA),
            ownership: Ownership::Engine,
        },
        TemplateFile {
            rel: GUIDANCE,
            contents: stamp_markdown(NEKOMATA_AGENTS_MD),
            ownership: Ownership::Engine,
        },
        TemplateFile {
            rel: AGENTS,
            contents: AGENTS_MD.to_string(),
            ownership: Ownership::Seeded,
        },
        TemplateFile {
            rel: CLAUDE,
            contents: CLAUDE_MD.to_string(),
            ownership: Ownership::Seeded,
        },
    ];
    let chapters = MANUAL_CHAPTERS.iter().map(|&(rel, text)| TemplateFile {
        rel,
        contents: stamp_markdown(text),
        ownership: Ownership::Manual,
    });
    files.extend(chapters);
    files
}

/// A code editor `init --editor` can write files for.
#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum CodeEditor {
    /// Adds `.zed/tasks.json`: nekomata's commands as Zed tasks.
    Zed,
}

impl CodeEditor {
    /// The files `init` adds for this code editor. `refresh` doesn't know
    /// them, so they are the developer's once written.
    fn files(self) -> Vec<TemplateFile> {
        match self {
            CodeEditor::Zed => vec![TemplateFile {
                rel: ".zed/tasks.json",
                contents: ZED_TASKS_JSON.to_string(),
                ownership: Ownership::User,
            }],
        }
    }
}

/// Asset dirs created empty at init so new users know where sound, image and
/// save files go. Harmless if unused; users can delete them.
const ASSET_DIRS: &[&str] = &["sfx", "music", "data", "images"];

/// Writes the bootstrap files into `path`, those `editor` needs when one is
/// given, and with `on_github` those that check and release the game on GitHub,
/// as far as the project needs them ([`github::additions`]).
/// Skips files that already exist so re-running on an in-progress
/// project never clobbers user edits.
pub fn run(path: &str, editor: Option<CodeEditor>, on_github: bool) -> Result<()> {
    let dir = Path::new(path);
    fs::create_dir_all(dir).map_err(|e| Error::Cli(format!("creating {}: {e}", dir.display())))?;
    for d in ASSET_DIRS {
        let target = dir.join(d);
        if !target.exists() {
            crate::msg::info!("created {d}/");
        }
        fs::create_dir_all(&target)
            .map_err(|e| Error::Cli(format!("creating {}: {e}", target.display())))?;
    }

    let mut tally = Tally::default();
    let code_editor_files = editor.map(CodeEditor::files).unwrap_or_default();
    write_missing(dir, template_files(), &mut tally)?;
    write_missing(dir, code_editor_files, &mut tally)?;
    let mut notes = Vec::new();
    if on_github {
        let additions = github::additions(dir, env!("CARGO_PKG_VERSION"));
        write_missing(dir, additions.files, &mut tally)?;
        notes = additions.notes;
    }

    for note in notes.into_iter().chain(hints(dir)) {
        crate::msg::warn!("{note}");
    }
    let Tally { created, skipped } = tally;
    crate::msg::info!(
        "initialized at {} ({created} created, {skipped} skipped)",
        dir.display()
    );
    if created > 0 {
        let next = if path == "." {
            "nekomata dev".to_string()
        } else {
            format!("nekomata dev {path}")
        };
        crate::msg::info!("  next: {next}");
    }
    Ok(())
}

#[derive(Default)]
struct Tally {
    created: usize,
    skipped: usize,
}

/// Writes the `files` that aren't in `dir` yet, and says which.
fn write_missing(dir: &Path, files: Vec<TemplateFile>, tally: &mut Tally) -> Result<()> {
    for tf in files {
        let target = dir.join(tf.rel);
        if target.exists() {
            crate::msg::info!("skipped {} (already exists)", tf.rel);
            tally.skipped += 1;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| Error::Cli(format!("creating {}: {e}", parent.display())))?;
        }
        fs::write(&target, &tf.contents)
            .map_err(|e| Error::Cli(format!("writing {}: {e}", target.display())))?;
        crate::msg::info!("created {}", tf.rel);
        tally.created += 1;
    }
    Ok(())
}

/// What `init` and `refresh` tell the developer to add to files that are
/// theirs, which nothing edits.
pub(crate) fn hints(dir: &Path) -> Vec<String> {
    let mut hints = unlinked_guidance(dir);
    hints.extend(github::release_hint(dir));
    hints
}

/// One hint per existing `AGENTS.md` / `CLAUDE.md` that never leads an agent
/// to `NEKOMATA_AGENTS.md`: a project that had its own before `init` or
/// `refresh` seeded them. The files are the developer's, so the hint says
/// what to add and nothing edits them. A `CLAUDE.md` that mentions
/// `@AGENTS.md` (Claude Code's import) leads there through `AGENTS.md`.
fn unlinked_guidance(dir: &Path) -> Vec<String> {
    // A missing file needs no hint: `init` and `refresh` create it.
    let mentions_any = |rel: &str, markers: &[&str]| {
        fs::read_to_string(dir.join(rel))
            .map_or(true, |text| markers.iter().any(|m| text.contains(m)))
    };
    let mut hints = Vec::new();
    if !mentions_any(AGENTS, &[GUIDANCE]) {
        hints.push(format!(
            "{AGENTS} doesn't mention {GUIDANCE}; add a line such as `Read {GUIDANCE} first.`"
        ));
    }
    if !mentions_any(CLAUDE, &[GUIDANCE, CLAUDE_IMPORT]) {
        hints.push(format!(
            "{CLAUDE} doesn't lead to {GUIDANCE}; add a `{CLAUDE_IMPORT}` line"
        ));
    }
    hints
}

/// Injects a version stamp on line 2 of the meta file (after `---@meta`).
/// The repo's `meta/nekomata.lua` stays clean; the stamp only appears in
/// generated copies, so users can tell which nekomata version produced
/// theirs.
fn stamp_meta_lua(source: &str) -> String {
    let stamp = format!(
        "-- Generated by nekomata {}. Run `nekomata refresh` to update.\n",
        env!("CARGO_PKG_VERSION"),
    );
    match source.split_once('\n') {
        Some((first, rest)) => format!("{first}\n{stamp}{rest}"),
        None => format!("{stamp}{source}"),
    }
}

/// How the first line of a Markdown file from [`stamp_markdown`] starts, in
/// every version.
const MARKDOWN_STAMP: &str = "<!-- Generated by nekomata ";

/// Whether nekomata wrote this Markdown file, by its first line.
pub(crate) fn is_generated_markdown(contents: &[u8]) -> bool {
    contents.starts_with(MARKDOWN_STAMP.as_bytes())
}

/// Stamps an engine-managed Markdown file (the manual's files,
/// `NEKOMATA_AGENTS.md`) with an HTML comment so it doesn't render. Sits
/// above the title so anyone opening the file sees the version
/// immediately.
fn stamp_markdown(source: &str) -> String {
    format!(
        "{MARKDOWN_STAMP}{}. Run `nekomata refresh` to update. -->\n\n{source}",
        env!("CARGO_PKG_VERSION"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn writes_all_template_files() {
        let dir = tempdir().unwrap();
        run(dir.path().to_str().unwrap(), None, false).unwrap();
        assert!(dir.path().join("main.lua").is_file());
        assert!(dir.path().join(".luarc.json").is_file());
        let ignored = std::fs::read_to_string(dir.path().join(".gitignore")).unwrap();
        assert!(ignored.lines().any(|l| l == "bounces/"), "{ignored}");
        assert!(dir.path().join("NEKOMATA_MANUAL.md").is_file());
        assert!(dir.path().join("meta/nekomata.lua").is_file());
    }

    #[test]
    fn writes_agent_guidance_that_claude_md_and_agents_md_lead_to() {
        let dir = tempdir().unwrap();
        run(dir.path().to_str().unwrap(), None, false).unwrap();
        let guidance = fs::read_to_string(dir.path().join("NEKOMATA_AGENTS.md")).unwrap();
        assert!(guidance.starts_with("<!-- Generated by nekomata"));
        assert!(guidance.contains(env!("CARGO_PKG_VERSION")));
        let agents = fs::read_to_string(dir.path().join("AGENTS.md")).unwrap();
        assert!(agents.contains("NEKOMATA_AGENTS.md"));
        let claude = fs::read_to_string(dir.path().join("CLAUDE.md")).unwrap();
        assert!(claude.lines().any(|l| l.trim() == "@AGENTS.md"));
    }

    /// The headings `NEKOMATA_AGENTS.md` quotes as code spans (`` `### gfx` ``,
    /// or ``` ``#### Custom palettes (`palette.png`)`` ``` when the heading
    /// holds a backtick itself).
    fn quoted_headings(doc: &str) -> Vec<String> {
        let mut headings = Vec::new();
        let mut rest = doc;
        while let Some(start) = rest.find('`') {
            let ticks = rest[start..].chars().take_while(|&c| c == '`').count();
            let fence = &rest[start..start + ticks];
            let body_start = start + ticks;
            let Some(len) = rest[body_start..].find(fence) else {
                break;
            };
            let span = rest[body_start..body_start + len].trim();
            // A heading has a title after its hashes; a bare `###` in the
            // prose names a level, not a section.
            if span.starts_with('#') && span.trim_start_matches('#').starts_with(' ') {
                headings.push(span.to_string());
            }
            rest = &rest[body_start + len + ticks..];
        }
        headings
    }

    #[test]
    fn every_manual_heading_the_agent_guidance_names_is_in_the_manual() {
        let headings = quoted_headings(NEKOMATA_AGENTS_MD);
        assert!(
            headings.contains(&"#### Custom palettes (`palette.png`)".to_string()),
            "{headings:?}"
        );
        assert!(headings.len() >= 8, "{headings:?}");
        for heading in headings {
            assert!(
                MANUAL_MD.lines().any(|l| l.trim_end() == heading),
                "NEKOMATA_AGENTS.md names {heading:?}, which isn't a manual heading"
            );
        }
    }

    /// The developer's working mode is a `Mode:` line in AGENTS.md; a fresh
    /// one has none, so the first session asks (and records the answer).
    #[test]
    fn a_fresh_agents_md_leaves_the_working_mode_for_the_first_session_to_ask() {
        assert!(
            !AGENTS_MD.lines().any(|l| l.starts_with("Mode:")),
            "the seeded AGENTS.md must not pick a mode for the developer"
        );
        assert!(AGENTS_MD.contains("`Mode: coach`") && AGENTS_MD.contains("`Mode: code`"));
        let mode = NEKOMATA_AGENTS_MD
            .split("\n## ")
            .find(|s| s.starts_with("Working mode"))
            .expect("NEKOMATA_AGENTS.md has a Working mode section");
        for needle in ["Mode: coach", "Mode: code", "no `Mode:` line", "AGENTS.md"] {
            assert!(
                mode.contains(needle),
                "Working mode section lacks {needle:?}"
            );
        }
    }

    #[test]
    fn the_agent_guidance_has_no_repo_relative_links() {
        // It lives in a game project, not the engine repo.
        for relative in ["src=\"/", "src=\"./", "](/", "](./", "](../"] {
            assert!(
                !NEKOMATA_AGENTS_MD.contains(relative),
                "NEKOMATA_AGENTS.md has a repo-relative link ({relative:?})"
            );
        }
    }

    #[test]
    fn hints_at_an_agents_md_or_claude_md_that_doesnt_lead_to_the_guidance() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("AGENTS.md"), "Our own notes.\n").unwrap();
        fs::write(dir.path().join("CLAUDE.md"), "Be terse.\n").unwrap();
        let hints = unlinked_guidance(dir.path());
        assert_eq!(hints.len(), 2, "{hints:?}");
        assert!(hints[0].starts_with("AGENTS.md"), "{hints:?}");
        assert!(hints[1].starts_with("CLAUDE.md"), "{hints:?}");
        assert!(hints.iter().all(|h| h.contains("NEKOMATA_AGENTS.md")));
    }

    #[test]
    fn a_claude_md_importing_agents_md_or_naming_the_guidance_needs_no_hint() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("AGENTS.md"), "See NEKOMATA_AGENTS.md.\n").unwrap();
        fs::write(dir.path().join("CLAUDE.md"), "Be terse.\n\n@AGENTS.md\n").unwrap();
        assert!(unlinked_guidance(dir.path()).is_empty());
        fs::write(dir.path().join("CLAUDE.md"), "Read NEKOMATA_AGENTS.md.\n").unwrap();
        assert!(unlinked_guidance(dir.path()).is_empty());
        fs::write(dir.path().join("CLAUDE.md"), "Notes are in @AGENTS.md.\n").unwrap();
        assert!(unlinked_guidance(dir.path()).is_empty());
    }

    #[test]
    fn a_fresh_project_needs_no_guidance_hint() {
        let dir = tempdir().unwrap();
        run(dir.path().to_str().unwrap(), None, false).unwrap();
        assert!(unlinked_guidance(dir.path()).is_empty());
    }

    #[test]
    fn does_not_clobber_existing_files() {
        let dir = tempdir().unwrap();
        let main = dir.path().join("main.lua");
        fs::write(&main, b"-- user content").unwrap();
        let agents = dir.path().join("AGENTS.md");
        fs::write(&agents, b"Our notes. See NEKOMATA_AGENTS.md.\n").unwrap();
        run(dir.path().to_str().unwrap(), None, false).unwrap();
        assert_eq!(fs::read(&main).unwrap(), b"-- user content");
        assert_eq!(
            fs::read(&agents).unwrap(),
            b"Our notes. See NEKOMATA_AGENTS.md.\n"
        );
    }

    #[test]
    fn a_file_with_a_chapters_name_is_skipped_and_the_other_chapters_are_written() {
        let chapter = |rel| TemplateFile {
            rel,
            contents: stamp_markdown("# Chapter\n"),
            ownership: Ownership::Manual,
        };
        let dir = tempdir().unwrap();
        fs::create_dir(dir.path().join("manual")).unwrap();
        fs::write(dir.path().join("manual/synth.md"), "mine\n").unwrap();
        let mut tally = Tally::default();
        let files = vec![chapter("manual/input.md"), chapter("manual/synth.md")];
        write_missing(dir.path(), files, &mut tally).unwrap();
        assert_eq!((tally.created, tally.skipped), (1, 1));
        let read = |rel| fs::read_to_string(dir.path().join(rel)).unwrap();
        assert_eq!(read("manual/synth.md"), "mine\n");
        assert!(read("manual/input.md").starts_with("<!-- Generated by nekomata"));
    }

    #[test]
    fn creates_sfx_music_data_and_images_dirs() {
        let dir = tempdir().unwrap();
        run(dir.path().to_str().unwrap(), None, false).unwrap();
        for d in ["sfx", "music", "data", "images"] {
            assert!(dir.path().join(d).is_dir(), "{d}/ should exist");
        }
    }

    #[test]
    fn idempotent_on_rerun() {
        let dir = tempdir().unwrap();
        run(dir.path().to_str().unwrap(), None, false).unwrap();
        let main_before = fs::read(dir.path().join("main.lua")).unwrap();
        run(dir.path().to_str().unwrap(), None, false).unwrap();
        let main_after = fs::read(dir.path().join("main.lua")).unwrap();
        assert_eq!(main_before, main_after);
    }

    #[test]
    fn creates_target_dir_when_missing() {
        let parent = tempdir().unwrap();
        let nested = parent.path().join("new-game");
        run(nested.to_str().unwrap(), None, false).unwrap();
        assert!(nested.join("main.lua").is_file());
    }

    /// Each task in a project's `.zed/tasks.json` as the command line it
    /// starts, `nekomata` first.
    fn zed_command_lines(dir: &Path) -> Vec<String> {
        let text = fs::read_to_string(dir.join(".zed/tasks.json")).unwrap();
        let tasks: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
        tasks
            .iter()
            .map(|task| {
                assert!(!task["label"].as_str().unwrap().is_empty(), "{task}");
                let args = task["args"].as_array().unwrap();
                std::iter::once(&task["command"])
                    .chain(args)
                    .map(|word| word.as_str().unwrap())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect()
    }

    #[test]
    fn a_new_project_for_zed_has_the_commands_as_tasks() {
        let dir = tempdir().unwrap();
        run(dir.path().to_str().unwrap(), Some(CodeEditor::Zed), false).unwrap();
        assert!(dir.path().join("main.lua").is_file());
        assert_eq!(
            zed_command_lines(dir.path()),
            [
                "nekomata dev",
                "nekomata run",
                "nekomata check",
                "nekomata tools",
                "nekomata export",
                "nekomata refresh",
                "nekomata run $ZED_FILE",
                "nekomata check $ZED_FILE",
            ]
        );
    }

    #[test]
    fn a_project_made_without_an_editor_has_no_zed_folder() {
        let dir = tempdir().unwrap();
        run(dir.path().to_str().unwrap(), None, false).unwrap();
        assert!(!dir.path().join(".zed").exists());
    }

    #[test]
    fn zed_tasks_are_added_to_a_project_without_changing_its_files() {
        let dir = tempdir().unwrap();
        run(dir.path().to_str().unwrap(), None, false).unwrap();
        // One of the developer's files, one of the engine's, and one of
        // Zed's beside the tasks.
        fs::create_dir(dir.path().join(".zed")).unwrap();
        let edited = ["main.lua", ".luarc.json", ".zed/settings.json"];
        for rel in edited {
            fs::write(dir.path().join(rel), "mine").unwrap();
        }
        run(dir.path().to_str().unwrap(), Some(CodeEditor::Zed), false).unwrap();
        assert!(dir.path().join(".zed/tasks.json").is_file());
        for rel in edited {
            assert_eq!(
                fs::read_to_string(dir.path().join(rel)).unwrap(),
                "mine",
                "{rel}"
            );
        }
    }

    #[test]
    fn an_existing_zed_tasks_file_is_left_alone() {
        let dir = tempdir().unwrap();
        let tasks = dir.path().join(".zed/tasks.json");
        fs::create_dir(dir.path().join(".zed")).unwrap();
        fs::write(&tasks, "[] // mine").unwrap();
        run(dir.path().to_str().unwrap(), Some(CodeEditor::Zed), false).unwrap();
        assert_eq!(fs::read_to_string(&tasks).unwrap(), "[] // mine");
    }

    #[test]
    fn meta_lua_keeps_meta_annotation_on_line_one() {
        let stamped = stamp_meta_lua("---@meta\n-- existing comment\nfoo = 1\n");
        let mut lines = stamped.lines();
        assert_eq!(lines.next(), Some("---@meta"));
        let stamp_line = lines.next().unwrap();
        assert!(stamp_line.starts_with("-- Generated by nekomata"));
        assert!(stamp_line.contains(env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn manual_stamp_is_html_comment_at_top() {
        let stamped = stamp_markdown("# Title\n\nbody\n");
        let first = stamped.lines().next().unwrap();
        assert!(first.starts_with("<!-- Generated by nekomata"));
        assert!(first.contains(env!("CARGO_PKG_VERSION")));
        assert!(first.ends_with("-->"));
    }

    #[test]
    fn written_nekomata_md_is_the_full_manual() {
        let dir = tempdir().unwrap();
        run(dir.path().to_str().unwrap(), None, false).unwrap();
        let doc = fs::read_to_string(dir.path().join("NEKOMATA_MANUAL.md")).unwrap();
        assert!(doc.starts_with("<!-- Generated by nekomata"));
        // Headings that only exist in the full manual (NEKOMATA_MANUAL.md),
        // not in the short repo front page (README.md).
        for heading in ["## Lua API", "## Export"] {
            assert!(
                doc.lines().any(|l| l.trim_end() == heading),
                "NEKOMATA_MANUAL.md missing manual heading {heading:?}"
            );
        }
        // NEKOMATA_MANUAL.md lives in a game project, not the repo, so every link
        // and image must be absolute.
        for relative in ["src=\"/", "src=\"./", "](/", "](./"] {
            assert!(
                !doc.contains(relative),
                "NEKOMATA_MANUAL.md has a repo-relative link ({relative:?})"
            );
        }
    }

    #[test]
    fn written_meta_lua_contains_version_stamp() {
        let dir = tempdir().unwrap();
        run(dir.path().to_str().unwrap(), None, false).unwrap();
        let meta = fs::read_to_string(dir.path().join("meta/nekomata.lua")).unwrap();
        assert!(meta.starts_with("---@meta\n"));
        assert!(
            meta.lines()
                .nth(1)
                .unwrap()
                .contains(env!("CARGO_PKG_VERSION"))
        );
    }
}
