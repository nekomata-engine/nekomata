//! Opening an instrument, song or animation file in the tools window.

use serde_json::{Value, json};

use crate::client::{Folder, Server, uri};

const EMPTY: &str = "return {}\n";

fn project() -> Folder {
    Folder::project(&[
        ("main.lua", ""),
        ("enemy.lua", EMPTY),
        ("sends/cave.lua", EMPTY),
        ("instruments/kick.lua", EMPTY),
        ("instruments/old/kick.lua", EMPTY),
        ("songs/boss fight.lua", EMPTY),
        ("animations/cat.lua", EMPTY),
    ])
}

/// What the code editor offers in `file`, whose text there is `text`.
fn actions(server: &mut Server, folder: &Folder, file: &str, context: Value) -> Vec<Value> {
    let path = folder.path(file);
    server.open(&path, EMPTY);
    let start = json!({ "line": 0, "character": 0 });
    let answer = server.request(
        "textDocument/codeAction",
        json!({
            "textDocument": { "uri": uri(&path) },
            "range": { "start": start, "end": start },
            "context": context,
        }),
    );
    assert_eq!(answer["error"], Value::Null, "{answer}");
    answer["result"].as_array().cloned().unwrap_or_default()
}

fn any() -> Value {
    json!({ "diagnostics": [] })
}

/// Runs an action's command, as the code editor does once it's picked.
fn pick(server: &mut Server, action: &Value) -> Value {
    server.request(
        "workspace/executeCommand",
        json!({
            "command": action["command"]["command"],
            "arguments": action["command"]["arguments"],
        }),
    )
}

#[test]
fn an_instrument_song_or_animation_file_can_be_opened() {
    let folder = project();
    let mut server = Server::start(Value::Null);
    let commands = server.about["capabilities"]["executeCommandProvider"]["commands"].clone();
    for file in [
        "instruments/kick.lua",
        "songs/boss fight.lua",
        "animations/cat.lua",
    ] {
        let every = json!({ "diagnostics": [], "only": [""] });
        assert_eq!(actions(&mut server, &folder, file, every).len(), 1);
        let actions = actions(&mut server, &folder, file, any());
        assert_eq!(actions.len(), 1, "{file}");
        assert_eq!(actions[0]["title"], "Open in the tools window", "{file}");
        let command = &actions[0]["command"]["command"];
        assert!(commands.as_array().unwrap().contains(command), "{file}");
    }
}

#[test]
fn no_other_file_can_be_opened() {
    let folder = project();
    let mut server = Server::start(Value::Null);
    for file in [
        "main.lua",
        "enemy.lua",
        "sends/cave.lua",
        "instruments/old/kick.lua",
        // Not saved yet: there is nothing to open.
        "instruments/new.lua",
    ] {
        let actions = actions(&mut server, &folder, file, any());
        assert_eq!(actions, [] as [Value; 0], "{file}");
    }
    // LÖVE projects have such folders too.
    let love = Folder::plain(&[("main.lua", ""), ("songs/boss.lua", EMPTY)]);
    assert!(actions(&mut server, &love, "songs/boss.lua", any()).is_empty());
}

/// Some code editors run the actions of a kind on each save.
#[test]
fn a_code_editor_that_wants_fixes_is_offered_nothing() {
    let folder = project();
    let mut server = Server::start(Value::Null);
    let fixes = json!({ "diagnostics": [], "only": ["source.fixAll"] });
    assert!(actions(&mut server, &folder, "instruments/kick.lua", fixes).is_empty());
}

#[test]
fn a_file_deleted_since_is_an_error() {
    let folder = project();
    let mut server = Server::start(Value::Null);
    let action = actions(&mut server, &folder, "instruments/kick.lua", any()).remove(0);
    std::fs::remove_file(folder.path("instruments/kick.lua")).unwrap();
    let answer = pick(&mut server, &action);
    let message = answer["error"]["message"].as_str().unwrap();
    assert!(message.contains("kick.lua"), "{message}");
}

/// A script takes the server's file's place once it runs, as an update
/// does, and writes down how it was started: no window opens in a test.
#[cfg(unix)]
#[test]
fn picking_the_action_starts_the_tools_window_on_the_file() {
    use std::os::unix::fs::PermissionsExt;
    use std::time::{Duration, Instant};

    let bin = Folder::plain(&[(
        "stand-in",
        "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$0.tmp\"\nmv \"$0.tmp\" \"$0.args\"\n",
    )]);
    let stand_in = bin.path("stand-in");
    std::fs::set_permissions(&stand_in, PermissionsExt::from_mode(0o755)).unwrap();
    let nekomata = bin.path("nekomata");
    std::fs::copy(crate::binary::NEKOMATA, &nekomata).unwrap();

    let folder = project();
    let mut server = Server::start_at(&nekomata, Value::Null);
    let action = actions(&mut server, &folder, "songs/boss fight.lua", any()).remove(0);
    std::fs::rename(&stand_in, &nekomata).unwrap();
    let answer = pick(&mut server, &action);
    assert_eq!(answer["error"], Value::Null, "{answer}");

    let until = Instant::now() + Duration::from_secs(30);
    while bin.read("nekomata.args").is_empty() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    let file = folder.path("songs/boss fight.lua");
    assert_eq!(
        bin.read("nekomata.args"),
        format!("tools\n{}\n", file.display())
    );
}
