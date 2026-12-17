//! Renaming an instrument file. The one cross-file operation of the instrument editor
//! (ADR 0014): every pattern file under `patterns/` that links the old name
//! through `require("instruments.<old>")` is rewritten to the new name.
//! Deleting one is refused while a pattern file links it
//! ([`linking_patterns`]).

use super::editor_file::is_file_name;
use std::path::Path;

/// `text` with every `require` link to patch `old` pointed at `new`, or
/// `None` when it has no such link (the file is then left untouched).
pub(crate) fn rewrite_links(text: &str, old: &str, new: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut changed = false;
    while let Some(at) = rest.find("require") {
        let after = &rest[at + "require".len()..];
        let starts_word = !rest[..at].chars().next_back().is_some_and(is_ident_char);
        match link_name_span(after, old).filter(|_| starts_word) {
            Some((name_at, name_len)) => {
                let split = at + "require".len() + name_at;
                out.push_str(&rest[..split]);
                out.push_str(new);
                rest = &rest[split + name_len..];
                changed = true;
            }
            None => {
                out.push_str(&rest[..at + "require".len()]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    changed.then_some(out)
}

/// Whether `text` links instrument `name` through a `require`.
fn links_to(text: &str, name: &str) -> bool {
    rewrite_links(text, name, name).is_some()
}

/// After the word `require`: where the name `old` sits in a
/// `("instruments.<old>")`, `('instruments.<old>')`, `"instruments.<old>"` or
/// `'instruments.<old>'` argument, as (offset, length). `None` when the
/// argument links some other module.
fn link_name_span(after: &str, old: &str) -> Option<(usize, usize)> {
    let trimmed = after.trim_start();
    let mut at = after.len() - trimmed.len();
    let mut arg = trimmed;
    if let Some(inner) = arg.strip_prefix('(') {
        let inner_trimmed = inner.trim_start();
        at += 1 + inner.len() - inner_trimmed.len();
        arg = inner_trimmed;
    }
    let quote = arg.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let name = arg[1..].strip_prefix("instruments.")?.strip_prefix(old)?;
    name.starts_with(quote)
        .then_some((at + 1 + "instruments.".len(), old.len()))
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// What a rename changed.
#[derive(Debug, PartialEq)]
pub(crate) struct Renamed {
    /// The pattern files (stems) whose links were rewritten, sorted.
    pub patterns: Vec<String>,
}

impl Renamed {
    /// The toast after renaming `old` to `new`: what changed, and a
    /// warning that game code's own `require` calls weren't touched.
    pub(crate) fn toast(&self, old: &str, new: &str) -> String {
        let n = self.patterns.len();
        let patterns = if n == 1 { "pattern" } else { "patterns" };
        format!(
            "renamed {old} to {new}\n\
             {n} {patterns} updated\n\
             fix require(\"instruments.{old}\") in game code by hand"
        )
    }
}

/// Renames `instruments/<old>.lua` to `instruments/<new>.lua` under `project_dir`
/// and rewrites the links in `patterns/*.lua`. Refuses, changing nothing,
/// when `new` isn't a valid patch name or a patch file already has it.
pub(crate) fn rename(project_dir: &Path, old: &str, new: &str) -> Result<Renamed, String> {
    if !is_file_name(new) {
        return Err(format!(
            "\"{new}\" isn't an instrument name: use letters, digits, _ and -"
        ));
    }
    if new == old {
        return Err(format!("the instrument is already named {old}"));
    }
    let patches = project_dir.join("instruments");
    let from = patches.join(format!("{old}.lua"));
    let to = patches.join(format!("{new}.lua"));
    // Case-insensitive, so the check holds on macOS and Windows file
    // systems too; changing only the case of the patch's own name is fine.
    if lua_files(&patches)
        .iter()
        .any(|(stem, _)| stem != old && stem.eq_ignore_ascii_case(new))
    {
        return Err(format!("an instrument named {new} already exists"));
    }

    // Work out every rewrite before touching anything, so an unreadable
    // pattern file stops the rename before the patch file moves.
    let mut rewrites = Vec::new();
    for (stem, path, text) in pattern_texts(project_dir)? {
        if let Some(text) = rewrite_links(&text, old, new) {
            rewrites.push((stem, path, text));
        }
    }

    std::fs::rename(&from, &to).map_err(|e| format!("can't rename {old}: {e}"))?;
    let mut renamed = Renamed {
        patterns: Vec::new(),
    };
    for (stem, path, text) in rewrites {
        std::fs::write(&path, text)
            .map_err(|e| format!("renamed {old} to {new}, but can't update pattern {stem}: {e}"))?;
        renamed.patterns.push(stem);
    }
    Ok(renamed)
}

/// The pattern files (stems, sorted) under `project_dir` that link
/// instrument `name`. Fails when a pattern file can't be read, since it
/// might link it.
pub(crate) fn linking_patterns(project_dir: &Path, name: &str) -> Result<Vec<String>, String> {
    Ok(pattern_texts(project_dir)?
        .into_iter()
        .filter(|(_, _, text)| links_to(text, name))
        .map(|(stem, _, _)| stem)
        .collect())
}

/// Every pattern file under `project_dir` as (stem, path, text), sorted
/// by stem, or why one can't be read.
fn pattern_texts(project_dir: &Path) -> Result<Vec<(String, std::path::PathBuf, String)>, String> {
    lua_files(&project_dir.join("patterns"))
        .into_iter()
        .map(|(stem, path)| match std::fs::read_to_string(&path) {
            Ok(text) => Ok((stem, path, text)),
            Err(e) => Err(format!("can't read pattern {stem}: {e}")),
        })
        .collect()
}

/// Every `*.lua` file in `dir` as (stem, path), sorted by stem. A missing
/// folder has none.
pub(crate) fn lua_files(dir: &Path) -> Vec<(String, std::path::PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<_> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "lua"))
        .filter_map(|p| {
            let stem = p.file_stem()?.to_str()?.to_string();
            Some((stem, p))
        })
        .collect();
    files.sort();
    files
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A throwaway project folder, removed on drop.
    struct Project(PathBuf);

    impl Project {
        fn new(tag: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("nekomata-rename-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("instruments")).unwrap();
            std::fs::create_dir_all(dir.join("patterns")).unwrap();
            Self(dir)
        }
        fn write(&self, rel: &str, text: &str) {
            std::fs::write(self.0.join(rel), text).unwrap();
        }
        fn read(&self, rel: &str) -> Option<String> {
            std::fs::read_to_string(self.0.join(rel)).ok()
        }
    }

    impl Drop for Project {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const BASS: &str = "return { model = synth.VA }\n";
    const LINKS_BASS: &str = "return { instruments = { b = require(\"instruments.bass\") } }\n";
    const LINKS_LEAD: &str = "return { instruments = { l = require(\"instruments.lead\") } }\n";

    #[test]
    fn rename_moves_the_patch_file_and_rewrites_the_linking_patterns() {
        let p = Project::new("moves");
        p.write("instruments/bass.lua", BASS);
        p.write("patterns/verse.lua", LINKS_BASS);
        p.write("patterns/intro.lua", LINKS_LEAD);

        let renamed = rename(&p.0, "bass", "sub").unwrap();

        assert_eq!(renamed.patterns, ["verse"]);
        assert_eq!(p.read("instruments/bass.lua"), None);
        assert_eq!(p.read("instruments/sub.lua").as_deref(), Some(BASS));
        assert_eq!(
            p.read("patterns/verse.lua").as_deref(),
            Some("return { instruments = { b = require(\"instruments.sub\") } }\n")
        );
        assert_eq!(p.read("patterns/intro.lua").as_deref(), Some(LINKS_LEAD));
    }

    #[test]
    fn a_name_another_patch_has_is_refused_and_nothing_changes() {
        let p = Project::new("clash");
        p.write("instruments/bass.lua", BASS);
        p.write("instruments/lead.lua", "return {}\n");
        p.write("patterns/verse.lua", LINKS_BASS);

        assert_eq!(
            rename(&p.0, "bass", "lead"),
            Err("an instrument named lead already exists".into())
        );
        assert_eq!(p.read("instruments/bass.lua").as_deref(), Some(BASS));
        assert_eq!(
            p.read("instruments/lead.lua").as_deref(),
            Some("return {}\n")
        );
        assert_eq!(p.read("patterns/verse.lua").as_deref(), Some(LINKS_BASS));
    }

    #[test]
    fn a_name_require_cant_link_is_refused() {
        let p = Project::new("invalid");
        p.write("instruments/bass.lua", BASS);
        for bad in ["", "low.bass", "low bass", "low/bass"] {
            assert_eq!(
                rename(&p.0, "bass", bad),
                Err(format!(
                    "\"{bad}\" isn't an instrument name: use letters, digits, _ and -"
                ))
            );
        }
        assert_eq!(
            rename(&p.0, "bass", "bass"),
            Err("the instrument is already named bass".into())
        );
        assert_eq!(p.read("instruments/bass.lua").as_deref(), Some(BASS));
    }

    #[test]
    fn a_link_to_the_old_name_is_rewritten() {
        assert_eq!(
            rewrite_links(
                r#"return { instruments = { bass = require("instruments.bass") } }"#,
                "bass",
                "low_bass"
            )
            .as_deref(),
            Some(r#"return { instruments = { bass = require("instruments.low_bass") } }"#)
        );
    }

    #[test]
    fn only_the_links_to_the_renamed_patch_are_rewritten_across_pattern_files() {
        let files = [
            // Two tracks on the renamed patch, in every call form, beside
            // names that merely start with it.
            concat!(
                "return {\n",
                "  instruments = {\n",
                "    a = require(\"instruments.bass\"),\n",
                "    b = require 'instruments.bass',\n",
                "    c = require ( 'instruments.bass' ),\n",
                "    d = require(\"instruments.bassline\"),\n",
                "    e = require(\"instruments.bass_2\"),\n",
                "  },\n",
                "}\n",
            ),
            // Links only other patches.
            "return { instruments = { lead = require(\"instruments.lead\") } }\n",
            // Mentions the name, but not as a link.
            "-- uses \"instruments.bass\" later\nreturn { name = \"instruments.bass\", x = myrequire(\"instruments.bass\") }\n",
        ];
        let rewritten: Vec<Option<String>> = files
            .iter()
            .map(|t| rewrite_links(t, "bass", "sub"))
            .collect();
        assert_eq!(
            rewritten[0].as_deref(),
            Some(concat!(
                "return {\n",
                "  instruments = {\n",
                "    a = require(\"instruments.sub\"),\n",
                "    b = require 'instruments.sub',\n",
                "    c = require ( 'instruments.sub' ),\n",
                "    d = require(\"instruments.bassline\"),\n",
                "    e = require(\"instruments.bass_2\"),\n",
                "  },\n",
                "}\n",
            ))
        );
        assert_eq!(rewritten[1], None);
        assert_eq!(rewritten[2], None);
    }

    #[test]
    fn the_patterns_linking_an_instrument_are_found_by_exact_name() {
        let project = Project::new("linking");
        project.write(
            "patterns/a.lua",
            "return { x = require(\"instruments.bass\") }",
        );
        project.write(
            "patterns/b.lua",
            "return { x = require(\"instruments.bass2\") }",
        );
        project.write(
            "patterns/c.lua",
            "return { x = require 'instruments.bass' }",
        );
        project.write("patterns/d.lua", "-- instruments.bass\nreturn {}");
        assert_eq!(linking_patterns(&project.0, "bass").unwrap(), ["a", "c"]);
        assert_eq!(linking_patterns(&project.0, "bass2").unwrap(), ["b"]);
        assert!(linking_patterns(&project.0, "lead").unwrap().is_empty());
        assert!(
            linking_patterns(&project.0.join("nothing"), "bass")
                .unwrap()
                .is_empty(),
            "no patterns folder links nothing"
        );
    }

    #[test]
    fn the_toast_counts_the_patterns_and_warns_about_game_code() {
        let two = Renamed {
            patterns: vec!["intro".into(), "verse".into()],
        };
        assert_eq!(
            two.toast("bass", "sub"),
            "renamed bass to sub\n\
             2 patterns updated\n\
             fix require(\"instruments.bass\") in game code by hand"
        );
        let one = Renamed {
            patterns: vec!["verse".into()],
        };
        assert!(one.toast("bass", "sub").contains("\n1 pattern updated\n"));
    }
}
