//! Checks the **manual** as a reader gets it: every **chapter** is on the
//! contents page once, and whatever leads to a chapter or a heading, inside
//! the manual or in the files that name it, finds it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::cheatsheet::CHEATSHEET_FILE;
use crate::init::{MANUAL as CONTENTS, MANUAL_CHAPTERS, MANUAL_DIR, MANUAL_MD, NEKOMATA_AGENTS_MD};

/// The files outside the manual that name its chapters, from the root of the
/// repository. A folder stands for the files in it with that extension, at
/// any depth.
const NAMING_FILES: [(&str, &str); 13] = [
    (".claude/skills", "md"),
    (".github/workflows", "yml"),
    ("CLAUDE.md", ""),
    ("CODING_STANDARDS.md", ""),
    ("DEVELOPING.md", ""),
    ("GLOSSARY.md", ""),
    ("README.md", ""),
    ("editors/neovim/README.md", ""),
    ("editors/vscode/README.md", ""),
    ("editors/zed/README.md", ""),
    ("meta", "lua"),
    ("src", "rs"),
    ("templates/init", ""),
];

/// The text of `manual/<name>.md`.
pub(crate) fn chapter(name: &str) -> &'static str {
    let path = format!("{MANUAL_DIR}/{name}.md");
    let found = MANUAL_CHAPTERS.iter().find(|(rel, _)| *rel == path);
    found.unwrap_or_else(|| panic!("no {path}")).1
}

/// The lines of a Markdown text that aren't in a code block.
fn prose(text: &str) -> impl Iterator<Item = &str> {
    let mut in_code = false;
    text.lines().filter(move |line| {
        let fence = line.trim_start().starts_with("```");
        in_code ^= fence;
        !in_code && !fence
    })
}

/// The address GitHub gives a heading.
fn slug(heading: &str) -> String {
    let kept = heading.trim().to_lowercase();
    kept.chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | ' '))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// A file of the manual, by what can lead into it.
struct Page {
    /// With their `#`s, as in the file.
    headings: Vec<String>,
    anchors: Vec<String>,
}

impl Page {
    fn read(text: &str) -> Self {
        let headings: Vec<String> = prose(text)
            .filter(|l| l.starts_with('#') && l.trim_start_matches('#').starts_with(' '))
            .map(|l| l.trim_end().to_string())
            .collect();
        let mut seen = BTreeMap::new();
        let anchors = headings
            .iter()
            .map(|h| {
                let slug = slug(h.trim_start_matches('#'));
                let count = seen.entry(slug.clone()).or_insert(0);
                *count += 1;
                match *count {
                    1 => slug,
                    n => format!("{slug}-{}", n - 1),
                }
            })
            .collect();
        Page { headings, anchors }
    }

    /// Whether it has the heading, given with its `#`s or by its text alone.
    fn has(&self, heading: &str) -> bool {
        self.headings
            .iter()
            .any(|h| h == heading || h.trim_start_matches('#').trim_start() == heading)
    }
}

/// Every file of the manual, by its path in a project.
fn manual() -> BTreeMap<&'static str, Page> {
    [(CONTENTS, MANUAL_MD)]
        .iter()
        .chain(MANUAL_CHAPTERS)
        .map(|&(rel, text)| (rel, Page::read(text)))
        .collect()
}

/// Where the links and pictures of a Markdown text lead.
fn links(text: &str) -> Vec<String> {
    let text = prose(text).collect::<Vec<_>>().join("\n");
    let after = |start| text.split(start).skip(1).map(str::to_string);
    after("](")
        .filter_map(|rest| Some(rest.split_once(')')?.0.to_string()))
        .chain(after("src=\"").filter_map(|rest| Some(rest.split_once('"')?.0.to_string())))
        .collect()
}

/// The links of `text`, the file `rel` of the manual, that lead nowhere. A
/// project has no other file of the repository, so those links have to be
/// absolute.
fn broken_links(manual: &BTreeMap<&str, Page>, rel: &str, text: &str) -> Vec<String> {
    let leads_somewhere = |link: &str| {
        if link.contains("://") {
            return true;
        }
        let (path, anchor) = link.split_once('#').unwrap_or((link, ""));
        let target = match (path, rel == CONTENTS) {
            ("", _) => rel.to_string(),
            (_, true) => path.to_string(),
            (_, false) => match path.strip_prefix("../") {
                Some(up) => up.to_string(),
                None => format!("{MANUAL_DIR}/{path}"),
            },
        };
        manual
            .get(target.as_str())
            .is_some_and(|page| anchor.is_empty() || page.anchors.iter().any(|a| a == anchor))
    };
    let links = links(text).into_iter().filter(|l| !leads_somewhere(l));
    links.map(|l| format!("{rel}: {l}")).collect()
}

/// A place where a text names a file of the manual.
#[derive(Debug, PartialEq)]
struct Mention {
    file: String,
    /// What follows `#`, in a link.
    anchor: String,
    /// The headings named right after the file: `manual/x.md, "A" and "B"`, or
    /// in the agent guidance `` `manual/x.md`, `## A` ``.
    headings: Vec<String>,
}

fn mentions(text: &str) -> Vec<Mention> {
    // A Rust string that goes on in the next line, and quotes inside one.
    let mut joined = String::new();
    for part in text.split("\\\n") {
        joined.push_str(if joined.is_empty() {
            part
        } else {
            part.trim_start()
        });
    }
    let text = joined.replace("\\\"", "\"");
    let mut found = Vec::new();
    for (at, _) in text.match_indices(".md") {
        let is_path = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '/' | '.');
        let start = text[..at]
            .rfind(|c| !is_path(c))
            .map_or(0, |i| i + text[i..].chars().next().unwrap().len_utf8());
        let path = &text[start..at + 3];
        let file = match path.rfind(&format!("{MANUAL_DIR}/")) {
            Some(i) if i == 0 || path[..i].ends_with('/') => &path[i..],
            _ if path.ends_with(CONTENTS) => CONTENTS,
            _ => continue,
        };
        let mut rest = &text[at + 3..];
        let mut anchor = String::new();
        if let Some(after) = rest.strip_prefix('#') {
            let end = after
                .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-')))
                .unwrap_or(after.len());
            anchor = after[..end].to_string();
            rest = &after[end..];
        }
        let mut headings = Vec::new();
        rest = rest.strip_prefix('`').unwrap_or(rest);
        loop {
            // What can stand before the next heading, or start a comment's line.
            let next = rest.trim_start_matches(|c: char| c.is_whitespace() || ",/!-#".contains(c));
            let next = next.strip_prefix("and ").unwrap_or(next).trim_start();
            let ticks = next.chars().take_while(|&c| c == '`').count();
            let (quote, body) = match next.strip_prefix('"') {
                Some(body) => ("\"", body),
                None if ticks > 0 && next[ticks..].starts_with("##") => next.split_at(ticks),
                None => break,
            };
            // Without the comma it's the next word of the sentence.
            let between = &rest[..rest.len() - next.len()];
            if !between.contains(',') && !between.contains("and ") {
                break;
            }
            let Some((heading, after)) = body.split_once(quote) else {
                break;
            };
            let words = heading.split_whitespace();
            headings.push(
                words
                    .filter(|w| !matches!(*w, "#" | "--" | "---" | "//" | "///" | "//!"))
                    .collect::<Vec<_>>()
                    .join(" "),
            );
            rest = after;
        }
        found.push(Mention {
            file: file.to_string(),
            anchor,
            headings,
        });
    }
    found
}

/// What `text` names of the manual that isn't there.
fn missing(manual: &BTreeMap<&str, Page>, text: &str) -> Vec<String> {
    let mut missing = Vec::new();
    for Mention {
        file,
        anchor,
        headings,
    } in mentions(text)
    {
        let Some(page) = manual.get(file.as_str()) else {
            missing.push(file);
            continue;
        };
        if !anchor.is_empty() && !page.anchors.contains(&anchor) {
            missing.push(format!("{file}#{anchor}"));
        }
        let gone = headings.iter().filter(|h| !page.has(h));
        missing.extend(gone.map(|h| format!("{file}, {h:?}")));
    }
    missing
}

/// Whether `text` has `name` as a whole: `util.vec_dist` isn't in
/// `util.vec_dist_sq`.
fn names(text: &str, name: &str) -> bool {
    let is_name = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(name).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        // A method stands after its object, whatever a chapter calls that.
        let starts = before.is_some_and(is_name) == name.starts_with(':') && before != Some('.');
        starts && !text[at + name.len()..].starts_with(is_name)
    })
}

/// The functions of a meta file that no chapter but the cheatsheet has. An
/// example alone doesn't count. A method, `Timer:update`, is there as
/// `t:update` in the section that has `util.timer`, which makes its object.
fn undocumented(meta: &str, chapters: &[(&str, &str)]) -> Vec<String> {
    let sections: Vec<String> = chapters
        .iter()
        .filter(|(rel, _)| *rel != CHEATSHEET_FILE)
        .flat_map(|(_, text)| {
            let text = prose(text).collect::<Vec<_>>().join("\n");
            let sections: Vec<String> = text.split("\n## ").map(str::to_string).collect();
            sections
        })
        .collect();
    crate::cheatsheet::functions(meta)
        .into_iter()
        .filter(|f| {
            let has = |section: &String| match (f.name.split_once(':'), &f.made_by) {
                (Some((_, method)), Some(made_by)) => {
                    names(section, made_by) && names(section, &format!(":{method}"))
                }
                _ => names(section, &f.name),
            };
            !sections.iter().any(has)
        })
        .map(|f| match f.made_by {
            Some(made_by) => format!("{} (in a section with {made_by})", f.name),
            None => f.name,
        })
        .collect()
}

/// The files at `path`: itself, or those in the folder with `extension`.
fn files_at(path: &Path, extension: &str) -> Vec<PathBuf> {
    if path.is_file() {
        return vec![path.to_path_buf()];
    }
    let entries =
        std::fs::read_dir(path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
    let mut files = Vec::new();
    for entry in entries {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(files_at(&path, extension));
        } else if extension.is_empty() || path.extension().is_some_and(|e| e == extension) {
            files.push(path);
        }
    }
    files
}

#[test]
fn every_chapter_is_on_the_contents_page_once() {
    let listed = links(MANUAL_MD);
    for (rel, _) in MANUAL_CHAPTERS {
        let times = listed.iter().filter(|l| l == rel).count();
        assert_eq!(times, 1, "{rel} is on the contents page {times} times");
    }
}

#[test]
fn a_chapter_starts_with_its_title_from_the_contents_page() {
    for (rel, text) in MANUAL_CHAPTERS {
        let title = text.lines().next().unwrap().trim_start_matches("# ");
        assert!(
            MANUAL_MD.contains(&format!("\n- [{title}]({rel}): ")),
            "{rel}: the contents page has no \"- [{title}]({rel}): <description>\""
        );
    }
}

#[test]
fn every_link_in_the_manual_leads_to_a_chapter_and_heading_that_exist() {
    let manual = manual();
    let files = [(CONTENTS, MANUAL_MD)];
    let broken: Vec<String> = files
        .iter()
        .chain(MANUAL_CHAPTERS)
        .flat_map(|(rel, text)| broken_links(&manual, rel, text))
        .collect();
    assert!(broken.is_empty(), "{broken:#?}");
}

#[test]
fn every_chapter_and_heading_the_agent_guidance_names_exists() {
    let named = mentions(NEKOMATA_AGENTS_MD);
    let palettes = Mention {
        file: "manual/palettes.md".into(),
        anchor: String::new(),
        headings: vec!["## Custom palettes (`palette.png`)".into()],
    };
    assert!(named.contains(&palettes), "{named:#?}");
    let missing = missing(&manual(), NEKOMATA_AGENTS_MD);
    assert!(missing.is_empty(), "{missing:#?}");
}

#[test]
fn every_chapter_and_heading_an_engine_message_or_a_document_names_exists() {
    let manual = manual();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut wrong = Vec::new();
    for (path, extension) in NAMING_FILES {
        for file in files_at(&root.join(path), extension) {
            if file.ends_with("src/manual_tests.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&file).unwrap().replace('\r', "");
            // Tests make up chapters of their own.
            let text = text.split("#[cfg(test)]\nmod tests {").next().unwrap();
            let name = file.strip_prefix(root).unwrap().display().to_string();
            wrong.extend(
                missing(&manual, text)
                    .iter()
                    .map(|m| format!("{name}: {m}")),
            );
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn every_function_of_the_api_is_in_a_chapter_other_than_the_cheatsheet() {
    let meta = Path::new(env!("CARGO_MANIFEST_DIR")).join("meta/nekomata.lua");
    let meta = std::fs::read_to_string(meta).unwrap().replace('\r', "");
    let missing = undocumented(&meta, MANUAL_CHAPTERS);
    assert!(
        missing.is_empty(),
        "describe these in the text of a chapter in manual/: {missing:#?}"
    );
}

#[test]
fn a_function_counts_as_documented_only_where_a_reader_can_learn_it() {
    let meta = "-- ## A\n\n---A.\nfunction a.b() end\n\n---A timer.\n---@class N.Timer\n\
                local Timer = {}\n\n---Makes one.\n---@param s number\n---@return N.Timer\n\
                function a.timer(s) end\n\n---Runs it.\nfunction Timer:update() end\n";
    let missing = |rel, text| undocumented(meta, &[(rel, text)]);
    let timer = "Timer:update (in a section with a.timer)";
    let all = "`a.b()`, `a.timer(s)` and `t:update()`.";
    assert_eq!(missing("manual/a.md", all), Vec::<String>::new());
    assert_eq!(missing(CHEATSHEET_FILE, all), ["a.b", "a.timer", timer]);
    assert_eq!(
        missing("manual/a.md", "```lua\na.b()\n```\na.b_c, x.a.b, a.timer"),
        ["a.b", timer]
    );
    assert_eq!(
        missing("manual/a.md", "a.b, a.timer\n\n## Other\n\nt:update()"),
        [timer]
    );
}

#[test]
fn a_migration_message_names_the_chapter_and_the_heading() {
    for (message, heading) in [
        (
            crate::pattern::SLIDE_RETIRED,
            "Migrating from the step slide",
        ),
        (
            crate::audio_engine::STEP_SLIDE_MS_RETIRED,
            "Migrating from the step slide",
        ),
        (crate::audio_engine::MIGRATE_HINT, "Migrating from patches"),
    ] {
        let named = Mention {
            file: "manual/migrating.md".into(),
            anchor: String::new(),
            headings: vec![heading.into()],
        };
        assert_eq!(mentions(message), [named], "{message}");
    }
}

#[test]
fn a_name_that_leads_nowhere_is_found_however_it_is_written() {
    let pages = BTreeMap::from([
        (CONTENTS, Page::read("# Manual\n")),
        (
            "manual/a.md",
            Page::read("# A\n\n## One `x`\n\n```sh\n# Code\n```\n\n## One `x`\n"),
        ),
    ]);
    for fine in [
        "see manual/a.md, \"One `x`\")",
        "see manual/a.md, \\\n     \\\"One \\\n     `x`\\\" and \\\"A\\\")",
        "-- see manual/a.md, \"One\n-- `x`\"",
        "`manual/a.md`, ``## One `x` ``",
        "[a](https://github.com/x/y/blob/main/manual/a.md#one-x-1)",
        "[a](../../manual/a.md#one-x) \"Other\"",
        "says `manual/a.md` \"Other\"",
    ] {
        assert_eq!(missing(&pages, fine), Vec::<String>::new(), "{fine}");
    }
    for wrong in [
        "manual/b.md",
        "(see manual/a.md, \"Two\")",
        "manual/a.md, \"A\" and \"Two\"",
        "`manual/a.md`, `### A`",
        "manual/a.md, \"Code\"",
        "[a](manual/a.md#one-x-2)",
        "[a](NEKOMATA_MANUAL.md#one-x)",
        "NEKOMATA_MANUAL.md, \"One `x`\"",
    ] {
        assert_eq!(missing(&pages, wrong).len(), 1, "{wrong}");
    }
    let text = "[a](a.md) [b](#one-x) [c](../NEKOMATA_MANUAL.md) [d](https://e.org) \
                [e](b.md) [f](#two) [g](../README.md) ![h](pictures/h.png) [i](manual/a.md)";
    let broken = broken_links(&pages, "manual/a.md", text);
    let expected = [
        "b.md",
        "#two",
        "../README.md",
        "pictures/h.png",
        "manual/a.md",
    ];
    assert_eq!(broken, expected.map(|l| format!("manual/a.md: {l}")));
}
