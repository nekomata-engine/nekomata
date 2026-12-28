//! What `_config().export_exclude` leaves out of a **bundle**, and what
//! `nekomata export` warns about it.

use crate::bundle::Bundle;
use crate::preprocess::{CodeTokenKind, code_tokens, is_field_name};
use std::path::Path;

/// The files `_config().export_exclude` leaves out while
/// [`Bundle::from_project`] gathers a project, and what it found: hand it
/// to `from_project`, then print its [`LeftOut::warnings`].
#[derive(Default)]
pub struct LeftOut {
    entries: Vec<Entry>,
    /// The main script's file name on disk, which may not be `main.lua`.
    script: String,
    /// The files left out so far, as paths from the project's folder.
    files: Vec<String>,
}

/// One path of the list: a file, or a folder with everything under it.
struct Entry {
    path: String,
    matched: bool,
}

impl Entry {
    fn covers(&self, file: &str) -> bool {
        file.strip_prefix(self.path.as_str())
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }
}

impl LeftOut {
    /// `paths` is [`crate::config::Config::export_exclude`], and
    /// `script_path` the project's main script.
    pub fn new(paths: &[String], script_path: &Path) -> Self {
        Self {
            entries: paths
                .iter()
                .map(|path| Entry {
                    path: path.clone(),
                    matched: false,
                })
                .collect(),
            script: script_path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            files: Vec::new(),
        }
    }

    /// Whether to leave out `file`, a path from the project's folder with
    /// `/` separators that the bundle would take. Never asked about the
    /// main script, which always ships.
    pub fn takes(&mut self, file: &str) -> bool {
        let mut left_out = false;
        for entry in self.entries.iter_mut().filter(|e| e.covers(file)) {
            entry.matched = true;
            left_out = true;
        }
        if left_out {
            self.files.push(file.to_string());
        }
        left_out
    }

    /// What to tell the developer once `bundle` is gathered: the entries
    /// that left nothing out, and the bundled files that `require` a
    /// module left out, which would fail in the exported game.
    pub fn warnings(&self, bundle: &Bundle) -> Vec<String> {
        let mut out = Vec::new();
        for Entry { path, .. } in self.entries.iter().filter(|e| !e.matched) {
            out.push(if *path == self.script {
                format!("_config: export_exclude can't leave out the main script, {path}, skipped")
            } else {
                format!("_config: export_exclude names {path:?}, which matches nothing in the game")
            });
        }
        if self.files.is_empty() {
            return out;
        }
        let mut names: Vec<&str> = bundle.names().filter(|n| n.ends_with(".lua")).collect();
        names.sort_unstable();
        for name in names {
            let file = if name == "main.lua" {
                &self.script
            } else {
                name
            };
            for (line, module) in literal_requires(bundle.get(name).unwrap_or_default()) {
                if self.has_module(&module, bundle) {
                    out.push(format!(
                        "{file}:{line}: requires {module:?}, which export_exclude leaves out \
                         of the game"
                    ));
                }
            }
        }
        out
    }

    /// Whether `require(module)` finds a left-out file in development:
    /// the first of the files it tries that the project has.
    fn has_module(&self, module: &str, bundle: &Bundle) -> bool {
        crate::vfs::module_candidates(module)
            .into_iter()
            .flatten()
            .find_map(|file| {
                if self.files.contains(&file) {
                    Some(true)
                } else {
                    bundle.get(&file).map(|_| false)
                }
            })
            .unwrap_or(false)
    }
}

/// The modules Lua file `src` requires by a literal name (`require "a"`,
/// `require("a")`, `require [[a]]`), each with its line (from 1). A name
/// built at runtime or a call in a comment doesn't count, nor does
/// `pcall(require, "a")`, which copes with a missing module.
fn literal_requires(src: &[u8]) -> Vec<(usize, String)> {
    code_tokens(src)
        .iter()
        .filter(|t| {
            t.kind == CodeTokenKind::Name
                && &src[t.start..t.end] == b"require"
                && !is_field_name(src, t.start)
        })
        .filter_map(|t| Some((t.line, literal_argument(&src[t.end..])?)))
        .collect()
}

/// The literal string a call is given, where `src` is what follows the
/// function's name: the string alone, or the first argument in parentheses.
fn literal_argument(src: &[u8]) -> Option<String> {
    let src = src.trim_ascii_start();
    let (in_parens, src) = match src.strip_prefix(b"(") {
        Some(inside) => (true, inside.trim_ascii_start()),
        None => (false, src),
    };
    let (open, close): (&[u8], &[u8]) = match src {
        [b'"', ..] => (b"\"", b"\""),
        [b'\'', ..] => (b"'", b"'"),
        [b'[', b'[', ..] => (b"[[", b"]]"),
        _ => return None,
    };
    let text = &src[open.len()..];
    let end = text.windows(close.len()).position(|w| w == close)?;
    // `require("a" .. b)` goes on after the string.
    let after = text[end + close.len()..].trim_ascii_start();
    let whole = !in_parens || matches!(after, [b')' | b',', ..]);
    whole.then(|| String::from_utf8_lossy(&text[..end]).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    /// Writes a project holding `files` (name and contents), and bundles it from `script` with
    /// `exclude` left out. Returns the names in the bundle, sorted, and
    /// the warnings.
    fn bundle_without(
        files: &[(&str, &str)],
        script: &str,
        exclude: &[&str],
    ) -> (Vec<String>, Vec<String>) {
        let dir = TempDir::new().unwrap();
        for (name, contents) in files {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, contents).unwrap();
        }
        let exclude: Vec<String> = exclude.iter().map(|e| e.to_string()).collect();
        let script = dir.path().join(script);
        let mut left_out = LeftOut::new(&exclude, &script);
        let bundle = Bundle::from_project(&script, &mut left_out).unwrap();
        let mut names: Vec<String> = bundle.names().map(String::from).collect();
        names.sort();
        (names, left_out.warnings(&bundle))
    }

    #[test]
    fn an_excluded_file_or_folder_stays_out_of_the_bundle() {
        let files = [
            ("main.lua", ""),
            ("tests/a.lua", ""),
            ("tests/deep/b.lua", ""),
            ("tests.lua", ""),
            ("tests_old/c.lua", ""),
            ("world/tests/d.lua", ""),
        ];
        let (names, warnings) = bundle_without(&files, "main.lua", &["tests"]);
        assert_eq!(
            names,
            [
                "main.lua",
                "tests.lua",
                "tests_old/c.lua",
                "world/tests/d.lua"
            ]
        );
        assert!(warnings.is_empty(), "{warnings:?}");

        let (names, _) = bundle_without(&files, "main.lua", &["tests.lua", "tests/deep"]);
        assert_eq!(
            names,
            [
                "main.lua",
                "tests/a.lua",
                "tests_old/c.lua",
                "world/tests/d.lua"
            ]
        );
    }

    #[test]
    fn every_kind_of_asset_can_be_excluded() {
        let assets = [
            "sprites.png",
            "palette.png",
            "font.png",
            "sfx/a.wav",
            "images/a.png",
            "shaders/a.fs",
            "music/a.ogg",
            "data/levels/a.json",
        ];
        let mut files = vec![("main.lua", "")];
        files.extend(assets.map(|a| (a, "")));
        for asset in assets {
            let (names, warnings) = bundle_without(&files, "main.lua", &[asset]);
            assert_eq!(names.len(), assets.len(), "{asset}: {names:?}");
            assert!(!names.iter().any(|n| n == asset), "{asset}: {names:?}");
            assert!(warnings.is_empty(), "{warnings:?}");
        }
    }

    #[test]
    fn an_excluded_path_that_matches_nothing_in_the_bundle_is_warned_about() {
        let (names, warnings) = bundle_without(
            &[
                ("main.lua", ""),
                ("notes.txt", "never bundled"),
                ("tests/a.lua", ""),
            ],
            "main.lua",
            &["test", "notes.txt", "tests", "tests/a.lua"],
        );
        assert_eq!(names, ["main.lua"]);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings[0].contains("\"test\""), "{warnings:?}");
        assert!(warnings[1].contains("\"notes.txt\""), "{warnings:?}");
    }

    #[test]
    fn the_main_script_cannot_be_excluded() {
        let files = [("game.lua", ""), ("tests.lua", "")];
        let (names, warnings) = bundle_without(&files, "game.lua", &["game.lua", "tests.lua"]);
        assert_eq!(names, ["main.lua"]);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0].contains("main script, game.lua"),
            "{warnings:?}"
        );
    }

    #[test]
    fn a_literal_require_of_an_excluded_module_is_warned_about() {
        let (_, warnings) = bundle_without(
            &[
                (
                    "game.lua",
                    "local a = 1\n\
                     if DEV then require(\"tests.a\") end\n\
                     require 'tests'\n",
                ),
                (
                    "world/map.lua",
                    "print('x'..require(\"tests.a\", 1))\nrequire [[tests]]\nrequire([[tests.a]])",
                ),
                ("tests/a.lua", "require('tests')"),
                ("tests/init.lua", ""),
            ],
            "game.lua",
            &["tests"],
        );
        assert_eq!(warnings.len(), 5, "{warnings:?}");
        for (warning, (place, module)) in warnings.iter().zip([
            ("game.lua:2:", "\"tests.a\""),
            ("game.lua:3:", "\"tests\""),
            ("world/map.lua:1:", "\"tests.a\""),
            ("world/map.lua:2:", "\"tests\""),
            ("world/map.lua:3:", "\"tests.a\""),
        ]) {
            assert!(warning.starts_with(place), "{warning}");
            assert!(warning.contains(module), "{warning}");
        }
    }

    #[test]
    fn a_require_that_is_no_literal_call_of_an_excluded_module_gives_no_warning() {
        let main = "-- require('tests.a')\n\
                    local s = \"require('tests.a')\"\n\
                    require('tests.' .. name)\n\
                    require('tests.a' .. name)\n\
                    require([[tests.a]] .. name)\n\
                    pcall(require, 'tests.a')\n\
                    loader.require('tests.a')\n\
                    loader:require('tests.a')\n\
                    require('kept')\n\
                    require('missing')\n";
        let (_, warnings) = bundle_without(
            &[
                ("main.lua", main),
                ("kept.lua", ""),
                ("kept/init.lua", ""),
                ("tests/a.lua", ""),
            ],
            "main.lua",
            &["tests", "kept/init.lua"],
        );
        assert!(warnings.is_empty(), "{warnings:?}");
    }
}
