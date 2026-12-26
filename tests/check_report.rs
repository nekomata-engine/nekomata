//! `nekomata check --report` through the built binary, as another program
//! runs it: `nekomata` in the `lua55` flavor, `nekomata-jit` in the
//! `luajit` one.

use std::path::Path;
use std::process::{Command, Output};

use serde_json::{Value, json};

#[cfg(not(luajit))]
const NEKOMATA: &str = env!("CARGO_BIN_EXE_nekomata");
#[cfg(luajit)]
const NEKOMATA: &str = env!("CARGO_BIN_EXE_nekomata-jit");

/// Checks a game whose main script is `main`; its output and its report.
fn check(dir: &Path, main: &str) -> (Output, Value) {
    let game = dir.join("game");
    let report = dir.join("report.json");
    std::fs::create_dir_all(&game).unwrap();
    std::fs::write(game.join("main.lua"), main).unwrap();
    let output = Command::new(NEKOMATA)
        .args(["check", "--frames", "2", "--report"])
        .args([&report, &game])
        .output()
        .unwrap();
    let report = serde_json::from_slice(&std::fs::read(report).unwrap()).unwrap();
    (output, report)
}

/// Through the binary, because it aborts on a panic and a test build
/// unwinds, which changes what an error raised from a hook can do.
#[test]
fn a_hang_is_reported() {
    let dir = tempfile::TempDir::new().unwrap();
    let (output, report) = check(dir.path(), "function _update() while true do end end");
    assert_eq!(
        report,
        json!({
            "status": "script_error",
            "phase": "_update",
            "message": "check timed out after 10 s",
            "file": null,
            "line": null,
        })
    );
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn a_check_reports_to_its_file_and_prints_as_it_does_without_one() {
    let (vm, version) = if cfg!(luajit) {
        ("luajit", "Lua 5.1")
    } else {
        ("lua55", "Lua 5.5")
    };
    let config = format!("function _config() return {{ lua_vm = '{vm}' }} end\n");
    let dir = tempfile::TempDir::new().unwrap();

    let failing = format!(
        "{config}function _update()\n  print('{{\"status\":\"ok\"}}')\n  error('boom on ' .. _VERSION)\nend\n"
    );
    let (output, report) = check(dir.path(), &failing);
    assert_eq!(
        report,
        json!({
            "status": "script_error",
            "phase": "_update",
            "message": format!("boom on {version}"),
            "file": dir.path().join("game").join("main.lua"),
            "line": 4,
        })
    );
    let plain = Command::new(NEKOMATA)
        .args(["check", "--frames", "2"])
        .arg(dir.path().join("game"))
        .output()
        .unwrap();
    assert_eq!(output, plain);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim_end(),
        "{\"status\":\"ok\"}"
    );

    let (output, report) = check(dir.path(), &config);
    assert_eq!(report, json!({ "status": "ok" }));
    assert_eq!(output.status.code(), Some(0));
}
