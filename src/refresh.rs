//! `nekomata refresh`: re-sync engine-managed files (the manual,
//! `meta/nekomata.lua`, `.luarc.json`, `NEKOMATA_AGENTS.md`) from the running
//! engine version, and create the seeded `AGENTS.md` / `CLAUDE.md` when
//! missing (never overwritten; see `init::Ownership`).
//!
//! The manual counts as one item, however many files it has: one prompt, one
//! line in the report. Its folder may hold the developer's files too, so a
//! file there is overwritten, or removed when this version has no such
//! chapter, only when its first line says nekomata wrote it.
//!
//! Interactive by default — for each item that would change, prompts
//! `[y/N/a/q]` (yes / no / yes-to-all / quit). Pass `--yes` to
//! overwrite without prompting; `--dry-run` to preview without
//! writing. Never touches `main.lua` or `.gitignore` — those are
//! owned by the user once `nekomata init` lays them down. To inspect
//! what would change before accepting, use `git diff` after running
//! with `--yes` (or revert via `git restore`).
//!
//! It ends with hints about files it won't edit: guidance no agent is led to,
//! and a game checked on GitHub that nothing releases.

use crate::init::{self, Ownership, TemplateFile};
use crate::{Error, Result, msg};
use std::fs;
use std::io::{BufRead, IsTerminal, Write};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

pub fn run(path: &str, yes: bool, dry_run: bool) -> Result<()> {
    let dir = Path::new(path);
    if !dir.is_dir() {
        return Err(Error::Cli(format!(
            "{} is not a directory; pass a project root.",
            dir.display()
        )));
    }
    if !yes && !dry_run && !std::io::stdin().is_terminal() {
        return Err(Error::Cli(
            "stdin is not a terminal; pass --yes to overwrite or --dry-run to preview.".into(),
        ));
    }

    let stdin = std::io::stdin();
    let refresh = Refresh {
        dir,
        dry_run,
        yes_to_all: yes,
        prompter: LinePrompter::new(stdin.lock()),
        say: |line| msg::info!("{line}"),
        tally: Tally::default(),
    };
    refresh.run(&init::template_files())
}

/// One run of `nekomata refresh` on the project in `dir`. `say` gets each line
/// it reports.
struct Refresh<'a, R: BufRead, S: FnMut(String)> {
    dir: &'a Path,
    dry_run: bool,
    yes_to_all: bool,
    prompter: LinePrompter<R>,
    say: S,
    tally: Tally,
}

impl<R: BufRead, S: FnMut(String)> Refresh<'_, R, S> {
    fn run(mut self, templates: &[TemplateFile]) -> Result<()> {
        self.update(templates)?;
        for hint in init::hints(self.dir) {
            msg::warn!("{hint}");
        }
        let Tally {
            written,
            created,
            unchanged,
            kept,
            skipped,
            pending,
        } = self.tally;
        (self.say)(if self.dry_run {
            format!("dry-run: {pending} would change, {unchanged} unchanged, {kept} kept")
        } else {
            format!(
                "{written} updated, {created} created, {unchanged} unchanged, {kept} kept, {skipped} skipped"
            )
        });
        Ok(())
    }

    /// Goes through the files in order, until the developer quits. The manual
    /// takes its turn where its first file is.
    fn update(&mut self, templates: &[TemplateFile]) -> Result<()> {
        let manual: Vec<&TemplateFile> = templates
            .iter()
            .filter(|t| t.ownership == Ownership::Manual)
            .collect();
        let mut manual_done = false;
        for tf in templates {
            let next = match tf.ownership {
                Ownership::User => ControlFlow::Continue(()),
                Ownership::Seeded | Ownership::Engine => self.update_file(tf)?,
                Ownership::Manual if manual_done => ControlFlow::Continue(()),
                Ownership::Manual => {
                    manual_done = true;
                    self.update_manual(&manual)?
                }
            };
            if next.is_break() {
                break;
            }
        }
        Ok(())
    }

    /// Updates all files of the manual with one question. Breaks when the
    /// developer quits.
    fn update_manual(&mut self, files: &[&TemplateFile]) -> Result<ControlFlow<()>> {
        let changes = ManualChanges::find(self.dir, files)?;
        for rel in &changes.kept {
            (self.say)(format!(
                "{rel}: kept (nekomata didn't write it; rename it to get the manual's chapter)"
            ));
            self.tally.kept += 1;
        }
        if changes.is_empty() {
            (self.say)("manual: identical".to_string());
            self.tally.unchanged += 1;
            return Ok(ControlFlow::Continue(()));
        }
        let to_do = changes.count(["to create", "to overwrite", "to remove"]);
        if self.dry_run {
            (self.say)(format!("manual: would update ({to_do})"));
            self.tally.pending += 1;
            return Ok(ControlFlow::Continue(()));
        }
        match self.approve(&format!("update the manual ({to_do})?"))? {
            Approval::Quit => return Ok(ControlFlow::Break(())),
            Approval::No => self.tally.skipped += 1,
            Approval::Yes => {
                changes.apply(self.dir)?;
                let done = changes.count(["created", "overwritten", "removed"]);
                (self.say)(format!("updated the manual ({done})"));
                self.tally.written += 1;
            }
        }
        Ok(ControlFlow::Continue(()))
    }

    /// Breaks when the developer quits.
    fn update_file(&mut self, tf: &TemplateFile) -> Result<ControlFlow<()>> {
        let rel = tf.rel;
        let target = self.dir.join(rel);
        let action = classify(&target, &tf.contents)?;
        let (verb, done) = match action {
            Action::Identical => {
                (self.say)(format!("{rel}: identical"));
                self.tally.unchanged += 1;
                return Ok(ControlFlow::Continue(()));
            }
            Action::Differs(_) if tf.ownership == Ownership::Seeded => {
                (self.say)(format!("{rel}: kept (yours to edit)"));
                self.tally.kept += 1;
                return Ok(ControlFlow::Continue(()));
            }
            Action::Missing => ("create", "created"),
            Action::Differs(_) => ("overwrite", "wrote"),
        };
        if self.dry_run {
            (self.say)(format!("{rel}: would {verb}"));
            self.tally.pending += 1;
            return Ok(ControlFlow::Continue(()));
        }
        match self.approve(&format!("{verb} {rel}?"))? {
            Approval::Quit => return Ok(ControlFlow::Break(())),
            Approval::No => self.tally.skipped += 1,
            Approval::Yes => {
                write_file(&target, &tf.contents)?;
                (self.say)(format!("{done} {rel}"));
                match action {
                    Action::Missing => self.tally.created += 1,
                    _ => self.tally.written += 1,
                }
            }
        }
        Ok(ControlFlow::Continue(()))
    }

    /// Asks the developer, unless they said yes to everything.
    fn approve(&mut self, question: &str) -> Result<Approval> {
        if self.yes_to_all {
            return Ok(Approval::Yes);
        }
        Ok(
            match self.prompter.ask(&format!("{question} [y/N/a/q]: "))? {
                Decision::Yes => Approval::Yes,
                Decision::No => Approval::No,
                Decision::All => {
                    self.yes_to_all = true;
                    Approval::Yes
                }
                Decision::Quit => Approval::Quit,
            },
        )
    }
}

/// What it takes to bring a project's manual to this version.
#[derive(Default)]
struct ManualChanges<'a> {
    create: Vec<&'a TemplateFile>,
    overwrite: Vec<&'a TemplateFile>,
    /// Nekomata's files in the manual's folder that this version doesn't have.
    remove: Vec<PathBuf>,
    /// The developer's files that have a chapter's name.
    kept: Vec<&'static str>,
}

impl<'a> ManualChanges<'a> {
    fn find(dir: &Path, files: &[&'a TemplateFile]) -> Result<Self> {
        let mut changes = Self::default();
        for &tf in files {
            let target = dir.join(tf.rel);
            if !target.exists() {
                changes.create.push(tf);
                continue;
            }
            let existing = read_bytes(&target)?;
            // Outside the folder is only the contents page, whose name is
            // always nekomata's.
            let in_folder = Path::new(tf.rel).starts_with(init::MANUAL_DIR);
            if in_folder && !init::is_generated_markdown(&existing) {
                changes.kept.push(tf.rel);
            } else if existing != tf.contents.as_bytes() {
                changes.overwrite.push(tf);
            }
        }
        changes.remove = dropped_chapters(dir, files)?;
        Ok(changes)
    }

    fn is_empty(&self) -> bool {
        self.create.is_empty() && self.overwrite.is_empty() && self.remove.is_empty()
    }

    /// How many files are created, overwritten and removed, each count with
    /// its word: "3 files to create, 1 to remove".
    fn count(&self, words: [&str; 3]) -> String {
        let counts = [self.create.len(), self.overwrite.len(), self.remove.len()];
        let mut parts: Vec<String> = Vec::new();
        for (n, word) in counts.into_iter().zip(words).filter(|&(n, _)| n > 0) {
            let noun = match (parts.is_empty(), n) {
                (false, _) => "",
                (true, 1) => " file",
                (true, _) => " files",
            };
            parts.push(format!("{n}{noun} {word}"));
        }
        parts.join(", ")
    }

    fn apply(&self, dir: &Path) -> Result<()> {
        for tf in self.create.iter().chain(&self.overwrite) {
            write_file(&dir.join(tf.rel), &tf.contents)?;
        }
        for path in &self.remove {
            fs::remove_file(path)
                .map_err(|e| Error::Cli(format!("removing {}: {e}", path.display())))?;
        }
        Ok(())
    }
}

/// The Markdown files in the project's manual folder that nekomata wrote and
/// that aren't among `files`. Subfolders and links are the developer's.
fn dropped_chapters(dir: &Path, files: &[&TemplateFile]) -> Result<Vec<PathBuf>> {
    let folder = dir.join(init::MANUAL_DIR);
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let failed = |e| Error::Cli(format!("reading {}: {e}", folder.display()));
    let mut dropped = Vec::new();
    for entry in fs::read_dir(&folder).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        let name = entry.file_name();
        // Nekomata's own names are UTF-8.
        let Some(name) = name.to_str().filter(|n| n.ends_with(".md")) else {
            continue;
        };
        // Case is ignored because `Synth.md` and `synth.md` are one file on
        // most Windows and macOS disks.
        let rel = format!("{}/{name}", init::MANUAL_DIR);
        if files.iter().any(|tf| tf.rel.eq_ignore_ascii_case(&rel)) {
            continue;
        }
        let path = entry.path();
        if entry.file_type().map_err(failed)?.is_file()
            && init::is_generated_markdown(&read_bytes(&path)?)
        {
            dropped.push(path);
        }
    }
    Ok(dropped)
}

fn read_bytes(path: &Path) -> Result<Vec<u8>> {
    fs::read(path).map_err(|e| Error::Cli(format!("reading {}: {e}", path.display())))
}

#[derive(Default)]
struct Tally {
    written: usize,
    created: usize,
    unchanged: usize,
    /// The developer's files, left as they are: seeded files that exist, and
    /// files of theirs with a chapter's name.
    kept: usize,
    skipped: usize,
    pending: usize,
}

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Identical,
    Missing,
    Differs(String),
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Decision {
    Yes,
    No,
    All,
    Quit,
}

/// What the developer wants done with one item.
enum Approval {
    Yes,
    No,
    Quit,
}

fn classify(target: &Path, new_contents: &str) -> Result<Action> {
    if !target.exists() {
        return Ok(Action::Missing);
    }
    let existing = fs::read_to_string(target)
        .map_err(|e| Error::Cli(format!("reading {}: {e}", target.display())))?;
    if existing == new_contents {
        Ok(Action::Identical)
    } else {
        Ok(Action::Differs(existing))
    }
}

fn write_file(target: &Path, contents: &str) -> Result<()> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| Error::Cli(format!("creating {}: {e}", parent.display())))?;
    }
    fs::write(target, contents)
        .map_err(|e| Error::Cli(format!("writing {}: {e}", target.display())))
}

/// Decision parser split off from the IO side so prompt logic is
/// unit-testable without mocking stdin.
fn parse_decision(line: &str) -> Option<Decision> {
    match line.trim() {
        "y" | "Y" | "yes" => Some(Decision::Yes),
        "" | "n" | "N" | "no" => Some(Decision::No),
        "a" | "A" | "all" => Some(Decision::All),
        "q" | "Q" | "quit" => Some(Decision::Quit),
        _ => None,
    }
}

struct LinePrompter<R: BufRead> {
    reader: R,
    buf: String,
}

impl<R: BufRead> LinePrompter<R> {
    fn new(reader: R) -> Self {
        Self {
            reader,
            buf: String::new(),
        }
    }

    fn ask(&mut self, prompt: &str) -> Result<Decision> {
        loop {
            let mut out = std::io::stdout().lock();
            let _ = write!(out, "{prompt}");
            let _ = out.flush();
            drop(out);
            self.buf.clear();
            let n = self
                .reader
                .read_line(&mut self.buf)
                .map_err(|e| Error::Cli(format!("reading prompt response: {e}")))?;
            if n == 0 {
                // EOF on stdin — treat as quit so we don't loop forever.
                return Ok(Decision::Quit);
            }
            if let Some(d) = parse_decision(&self.buf) {
                return Ok(d);
            }
            // Unknown input: re-prompt.
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn classifies_missing_file() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("nope.txt");
        assert_eq!(classify(&p, "anything").unwrap(), Action::Missing);
    }

    #[test]
    fn classifies_identical_file() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("same.txt");
        fs::write(&p, "hello\n").unwrap();
        assert_eq!(classify(&p, "hello\n").unwrap(), Action::Identical);
    }

    #[test]
    fn classifies_differing_file() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("diff.txt");
        fs::write(&p, "old\n").unwrap();
        match classify(&p, "new\n").unwrap() {
            Action::Differs(prev) => assert_eq!(prev, "old\n"),
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn parse_decision_accepts_common_inputs() {
        assert_eq!(parse_decision("y\n"), Some(Decision::Yes));
        assert_eq!(parse_decision("Y"), Some(Decision::Yes));
        assert_eq!(parse_decision("yes"), Some(Decision::Yes));
        assert_eq!(parse_decision("\n"), Some(Decision::No));
        assert_eq!(parse_decision("n"), Some(Decision::No));
        assert_eq!(parse_decision("a"), Some(Decision::All));
        assert_eq!(parse_decision("q"), Some(Decision::Quit));
    }

    #[test]
    fn parse_decision_rejects_garbage() {
        assert_eq!(parse_decision("maybe"), None);
        assert_eq!(parse_decision("yy"), None);
    }

    #[test]
    fn errors_when_target_is_not_a_directory() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("not-a-dir");
        fs::write(&file, b"x").unwrap();
        let err = run(file.to_str().unwrap(), true, false).unwrap_err();
        assert!(format!("{err}").contains("not a directory"));
    }

    #[test]
    fn dry_run_writes_nothing_on_clean_project() {
        let dir = tempdir().unwrap();
        crate::init::run(dir.path().to_str().unwrap(), None, false).unwrap();
        let before: Vec<_> = init::template_files()
            .into_iter()
            .filter(|t| matches!(t.ownership, Ownership::Engine | Ownership::Manual))
            .map(|t| (t.rel, fs::read_to_string(dir.path().join(t.rel)).unwrap()))
            .collect();
        run(dir.path().to_str().unwrap(), false, true).unwrap();
        for (rel, prev) in before {
            let now = fs::read_to_string(dir.path().join(rel)).unwrap();
            assert_eq!(now, prev, "{rel} changed during dry-run");
        }
    }

    #[test]
    fn yes_overwrites_diverged_engine_files_but_leaves_user_files() {
        let dir = tempdir().unwrap();
        crate::init::run(dir.path().to_str().unwrap(), None, false).unwrap();
        // Diverge an engine-managed file and a user file.
        let nekomata_md = dir.path().join("NEKOMATA_MANUAL.md");
        let main_lua = dir.path().join("main.lua");
        fs::write(&nekomata_md, "stale\n").unwrap();
        fs::write(&main_lua, "-- mine\n").unwrap();
        run(dir.path().to_str().unwrap(), true, false).unwrap();
        // Engine-managed file restored.
        assert_ne!(fs::read_to_string(&nekomata_md).unwrap(), "stale\n");
        assert!(
            fs::read_to_string(&nekomata_md)
                .unwrap()
                .starts_with("<!-- Generated by nekomata")
        );
        // User file untouched.
        assert_eq!(fs::read_to_string(&main_lua).unwrap(), "-- mine\n");
    }

    #[test]
    fn yes_creates_missing_engine_files() {
        let dir = tempdir().unwrap();
        // Project with no engine files.
        fs::write(dir.path().join("main.lua"), "-- mine\n").unwrap();
        run(dir.path().to_str().unwrap(), true, false).unwrap();
        assert!(dir.path().join("NEKOMATA_MANUAL.md").is_file());
        assert!(dir.path().join("meta/nekomata.lua").is_file());
        assert!(dir.path().join(".luarc.json").is_file());
    }

    #[test]
    fn yes_creates_missing_agent_stubs_and_keeps_edited_ones() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("main.lua"), "-- mine\n").unwrap();
        // A project from before the stubs existed, whose developer has
        // already written an AGENTS.md of their own.
        let agents = dir.path().join("AGENTS.md");
        fs::write(&agents, "Our notes. See NEKOMATA_AGENTS.md.\n").unwrap();
        run(dir.path().to_str().unwrap(), true, false).unwrap();
        assert_eq!(
            fs::read_to_string(&agents).unwrap(),
            "Our notes. See NEKOMATA_AGENTS.md.\n"
        );
        let claude = fs::read_to_string(dir.path().join("CLAUDE.md")).unwrap();
        assert!(claude.lines().any(|l| l.trim() == "@AGENTS.md"));
        assert!(dir.path().join("NEKOMATA_AGENTS.md").is_file());
    }

    #[test]
    fn yes_does_not_create_user_managed_files() {
        let dir = tempdir().unwrap();
        run(dir.path().to_str().unwrap(), true, false).unwrap();
        assert!(!dir.path().join("main.lua").exists());
        assert!(!dir.path().join(".gitignore").exists());
    }

    #[test]
    fn yes_neither_adds_nor_changes_zed_tasks() {
        let dir = tempdir().unwrap();
        run(dir.path().to_str().unwrap(), true, false).unwrap();
        assert!(!dir.path().join(".zed").exists());
        let tasks = dir.path().join(".zed/tasks.json");
        fs::create_dir(dir.path().join(".zed")).unwrap();
        fs::write(&tasks, "[]").unwrap();
        run(dir.path().to_str().unwrap(), true, false).unwrap();
        assert_eq!(fs::read_to_string(&tasks).unwrap(), "[]");
    }

    const GENERATED: &str = "<!-- Generated by nekomata 1.0.0. -->\n\n";

    /// A version whose manual is a contents page and two chapters.
    fn manual_of_several() -> Vec<TemplateFile> {
        ["NEKOMATA_MANUAL.md", "manual/input.md", "manual/synth.md"]
            .map(|rel| TemplateFile {
                rel,
                contents: format!("{GENERATED}new {rel}\n"),
                ownership: Ownership::Manual,
            })
            .into()
    }

    /// A project folder holding `files`.
    fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempdir().unwrap();
        for (rel, contents) in files {
            write_file(&dir.path().join(rel), contents).unwrap();
        }
        dir
    }

    /// A project of an older version: one chapter is out of date, one is
    /// missing and one is gone from [`manual_of_several`].
    fn outdated_project() -> tempfile::TempDir {
        let old = format!("{GENERATED}old\n");
        project(&[
            ("NEKOMATA_MANUAL.md", &old),
            ("manual/input.md", &old),
            ("manual/patterns.md", &old),
        ])
    }

    /// Every file of a project with its contents, by path.
    fn files_of(dir: &tempfile::TempDir) -> Vec<(String, String)> {
        let mut files = Vec::new();
        let mut folders = vec![dir.path().to_path_buf()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let rel = path.strip_prefix(dir.path()).unwrap();
                    files.push((
                        rel.to_str().unwrap().replace('\\', "/"),
                        fs::read_to_string(&path).unwrap(),
                    ));
                }
            }
        }
        files.sort();
        files
    }

    fn up_to_date() -> Vec<(String, String)> {
        ["NEKOMATA_MANUAL.md", "manual/input.md", "manual/synth.md"]
            .map(|rel| (rel.to_string(), format!("{GENERATED}new {rel}\n")))
            .into()
    }

    /// What the developer does when `refresh` runs.
    enum With {
        /// Types these answers. A question after the last one quits.
        Answers(&'static str),
        Yes,
        DryRun,
    }

    /// Brings the project's manual to [`manual_of_several`]. Returns the lines
    /// reported.
    fn refresh_manual(dir: &tempfile::TempDir, with: With) -> Vec<String> {
        let mut lines = Vec::new();
        let answers = match with {
            With::Answers(typed) => typed,
            With::Yes | With::DryRun => "",
        };
        let refresh = Refresh {
            dir: dir.path(),
            dry_run: matches!(with, With::DryRun),
            yes_to_all: matches!(with, With::Yes),
            prompter: LinePrompter::new(answers.as_bytes()),
            say: |line| lines.push(line),
            tally: Tally::default(),
        };
        refresh.run(&manual_of_several()).unwrap();
        lines
    }

    #[test]
    fn one_yes_brings_every_file_of_the_manual_up_to_date() {
        let dir = outdated_project();
        let lines = refresh_manual(&dir, With::Answers("y\n"));
        assert_eq!(files_of(&dir), up_to_date());
        assert_eq!(
            lines,
            [
                "updated the manual (1 file created, 2 overwritten, 1 removed)",
                "1 updated, 0 created, 0 unchanged, 0 kept, 0 skipped",
            ]
        );
    }

    #[test]
    fn yes_updates_the_manual_without_a_question() {
        let dir = outdated_project();
        refresh_manual(&dir, With::Yes);
        assert_eq!(files_of(&dir), up_to_date());
        let lines = refresh_manual(&dir, With::Yes);
        assert_eq!(lines[0], "manual: identical");
    }

    #[test]
    fn a_no_leaves_every_file_of_the_manual_as_it_was() {
        let dir = outdated_project();
        let before = files_of(&dir);
        let lines = refresh_manual(&dir, With::Answers("n\ny\ny\ny\n"));
        assert_eq!(files_of(&dir), before);
        assert_eq!(
            lines,
            ["0 updated, 0 created, 0 unchanged, 0 kept, 1 skipped"]
        );
    }

    #[test]
    fn a_dry_run_counts_the_manuals_files_and_writes_nothing() {
        let dir = outdated_project();
        let before = files_of(&dir);
        let lines = refresh_manual(&dir, With::DryRun);
        assert_eq!(files_of(&dir), before);
        assert_eq!(
            lines,
            [
                "manual: would update (1 file to create, 2 to overwrite, 1 to remove)",
                "dry-run: 1 would change, 0 unchanged, 0 kept",
            ]
        );
    }

    #[test]
    fn only_files_nekomata_wrote_are_removed_from_the_manuals_folder() {
        let quoted = format!("# My notes\n\n{GENERATED}");
        let generated = format!("{GENERATED}old\n");
        let mine = [
            // No line, the line further down, not a Markdown file, and a
            // folder nekomata doesn't write to.
            ("manual/notes.md", "mine\n"),
            ("manual/quoted.md", quoted.as_str()),
            ("manual/page.txt", generated.as_str()),
            ("manual/old/patterns.md", generated.as_str()),
            ("other.md", generated.as_str()),
        ];
        let dir = project(&mine);
        write_file(&dir.path().join("manual/patterns.md"), &generated).unwrap();
        refresh_manual(&dir, With::Yes);
        assert!(!dir.path().join("manual/patterns.md").exists());
        for (rel, contents) in mine {
            let now = fs::read_to_string(dir.path().join(rel)).unwrap();
            assert_eq!(now, contents, "{rel}");
        }
    }

    #[test]
    fn a_file_of_the_developers_with_a_chapters_name_is_kept_and_reported() {
        let dir = project(&[]);
        let synth = dir.path().join("manual/synth.md");
        fs::create_dir(dir.path().join("manual")).unwrap();
        // Not UTF-8: it isn't nekomata's, so it needn't be.
        fs::write(&synth, b"my synth\xff").unwrap();
        for with in [With::DryRun, With::Yes] {
            let lines = refresh_manual(&dir, with);
            assert_eq!(fs::read(&synth).unwrap(), b"my synth\xff");
            assert!(lines[0].starts_with("manual/synth.md: kept"), "{lines:?}");
            assert!(lines.last().unwrap().contains("1 kept"), "{lines:?}");
        }
        assert!(dir.path().join("manual/input.md").is_file());
    }

    #[test]
    fn a_manual_from_before_the_line_becomes_the_contents_page() {
        let dir = project(&[("NEKOMATA_MANUAL.md", "# Nekomata\n")]);
        refresh_manual(&dir, With::Answers("y\n"));
        assert_eq!(files_of(&dir), up_to_date());
    }
}
