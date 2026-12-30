//! `nekomata check --report` through the built binary, as another program
//! runs it.

mod binary;

use std::path::Path;
use std::process::{Command, Output};

use serde_json::{Value, json};

use binary::NEKOMATA;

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

/// Lua code that stays in one call of a C function for years, so nothing
/// that runs between two Lua instructions can stop it.
const STUCK_IN_C: &str = "('a'):rep(99):find(('a-'):rep(30) .. 'b')";

/// The check runs in another process than a language server's, which can be
/// gone by then, so it must end by itself.
#[test]
fn a_game_stuck_inside_one_call_is_reported_as_a_hang() {
    let dir = tempfile::TempDir::new().unwrap();
    for (main, phase, ends_with) in [
        (
            format!(
                "io.write('mine')\n\
                 local n = 0\n\
                 function _draw()\n\
                 \x20 n = n + 1\n\
                 \x20 if n == 2 then {STUCK_IN_C} end\n\
                 end\n"
            ),
            "_draw",
            "check failed at frame 2",
        ),
        (
            // Read once before the check, to pick the Lua VM.
            format!("function _config() {STUCK_IN_C} return {{ lua_vm = 'lua55' }} end"),
            "_config",
            "check failed before the first frame",
        ),
    ] {
        let (output, report) = check(dir.path(), &main);
        assert_eq!(
            report,
            json!({
                "status": "script_error",
                "phase": phase,
                "message": "check timed out after 10 s",
                "file": null,
                "line": null,
            })
        );
        let said = String::from_utf8_lossy(&output.stderr);
        let lines: Vec<&str> = said.lines().collect();
        let hang = format!("[nekomata] {phase}: check timed out after 10 s");
        assert_eq!(lines, [&hang, &format!("[nekomata] {ends_with}")]);
        assert_eq!(output.status.code(), Some(1));
        // What the game wrote before isn't lost.
        let wrote = if phase == "_draw" { "mine" } else { "" };
        assert_eq!(String::from_utf8_lossy(&output.stdout), wrote);
    }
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

/// Windows gives the main thread 1 MB of stack, and the tests seldom run
/// there: a check has to fit in it here too.
#[cfg(unix)]
#[test]
fn a_check_fits_in_the_stack_windows_gives_it() {
    let dir = tempfile::TempDir::new().unwrap();
    std::fs::write(dir.path().join("main.lua"), "function _update() end").unwrap();
    let output = Command::new("sh")
        .args(["-c", "ulimit -s 1024 && exec \"$0\" check \"$1\"", NEKOMATA])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}

/// Every check empties the same save first, so two that overlapped would
/// each read what the other did to it.
#[test]
fn a_check_waits_for_one_that_already_runs() {
    let main = "\
        function _init() neko.save({ mine = MINE }) end\n\
        function _update()\n\
        \x20 local t = os.clock()\n\
        \x20 while os.clock() - t < 0.01 do end\n\
        \x20 assert(neko.load().mine == MINE, 'another check changed the save')\n\
        end\n";
    let games = ["one", "two", "three"].map(|name| {
        let dir = tempfile::TempDir::new().unwrap();
        let main = format!("MINE = '{name}'\n{main}");
        std::fs::write(dir.path().join("main.lua"), main).unwrap();
        dir
    });
    let checks: Vec<_> = games
        .iter()
        .map(|game| {
            Command::new(NEKOMATA)
                .arg("check")
                .arg(game.path())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for check in checks {
        let output = check.wait_with_output().unwrap();
        assert!(output.status.success(), "{output:?}");
    }
}
