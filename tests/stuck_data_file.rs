//! A data file stuck in a loop, read by the built binary: it aborts where
//! a test build unwinds, so only the binary shows that stopping the file
//! doesn't end the whole process.

use std::process::Command;

#[cfg(not(luajit))]
const NEKOMATA: &str = env!("CARGO_BIN_EXE_nekomata");
#[cfg(luajit)]
const NEKOMATA: &str = env!("CARGO_BIN_EXE_nekomata-jit");

#[test]
fn a_stuck_sends_file_is_a_warning() {
    let dir = tempfile::TempDir::new().unwrap();
    let write = |file: &str, text: &str| std::fs::write(dir.path().join(file), text).unwrap();
    std::fs::create_dir(dir.path().join("instruments")).unwrap();
    write("main.lua", "");
    write("instruments/tick.lua", "return { model = synth.PARTICLE }");
    write("sends.lua", "while true do end");
    let output = Command::new(NEKOMATA)
        .args(["bounce", "--wet"])
        .arg(dir.path())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(
        said.contains("sends.lua: it runs too long; using the default sends"),
        "{output:?}"
    );
    assert!(output.status.success(), "{output:?}");
}
