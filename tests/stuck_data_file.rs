//! A data file stuck in a loop, or one that eats all memory, read by the built binary: it aborts where
//! a test build unwinds, so only the binary shows that stopping the file
//! doesn't end the whole process.

mod binary;

use std::process::Command;

use binary::NEKOMATA;

/// What the engine says when it reads `text` as a project's `sends.lua`.
/// The file must not fail it.
fn reading_sends(text: &str) -> String {
    let dir = tempfile::TempDir::new().unwrap();
    let write = |file: &str, text: &str| std::fs::write(dir.path().join(file), text).unwrap();
    std::fs::create_dir(dir.path().join("instruments")).unwrap();
    write("main.lua", "");
    write("instruments/tick.lua", "return { model = synth.PARTICLE }");
    write("sends.lua", text);
    let output = Command::new(NEKOMATA)
        .args(["bounce", "--wet"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn a_stuck_sends_file_is_a_warning() {
    let said = reading_sends("while true do end");
    assert!(
        said.contains("sends.lua: it runs too long; using the default sends"),
        "{said}"
    );
}

#[test]
fn a_sends_file_that_eats_all_memory_is_a_warning() {
    let said = reading_sends("local s = 'x' while true do s = s .. s end");
    assert!(
        said.contains("sends.lua: it uses too much memory; using the default sends"),
        "{said}"
    );
}
