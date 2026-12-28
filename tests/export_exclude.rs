//! `_config().export_exclude` through the built binary: what `nekomata
//! export` prints, and that development still finds what it leaves out.

mod binary;

use std::process::{Command, Output};

use binary::NEKOMATA;

/// Runs the binary with `args`, then the project's folder, on a game whose
/// `main.lua` requires `tests.a` and whose `export_exclude` is the Lua list
/// `exclude`.
fn run(args: &[&str], exclude: &str) -> Output {
    let dir = tempfile::TempDir::new().unwrap();
    let write = |file: &str, text: &str| std::fs::write(dir.path().join(file), text).unwrap();
    std::fs::create_dir(dir.path().join("tests")).unwrap();
    write("tests/a.lua", "return {}");
    write(
        "main.lua",
        &format!(
            "local A = require(\"tests.a\")\n\
             function _config() return {{ export_exclude = {exclude} }} end\n"
        ),
    );
    let output = Command::new(NEKOMATA)
        .args(args)
        .arg(dir.path())
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    output
}

#[test]
fn an_export_succeeds_and_prints_each_problem_once() {
    let output = run(
        &["export", "--target", "bundle", "--output", "game.neko"],
        r#"{ "tests", "drafts", "main.lua", 1 }"#,
    );
    let printed = String::from_utf8_lossy(&output.stderr);
    for problem in [
        "main.lua:1: requires \"tests.a\"",
        "\"drafts\", which matches nothing",
        "can't leave out the main script, main.lua",
        "export_exclude[4] must be a path",
    ] {
        assert_eq!(printed.matches(problem).count(), 1, "{problem}: {printed}");
    }
}

#[test]
fn development_still_finds_an_excluded_module() {
    run(&["check", "--frames", "2"], r#"{ "tests" }"#);
}
