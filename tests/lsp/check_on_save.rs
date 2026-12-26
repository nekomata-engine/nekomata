//! A check runs when a project's Lua file is saved, and its script error
//! is marked.

use std::time::Duration;

use serde_json::{Value, json};

use crate::client::{Folder, Marks, Server, is_marks, uri};

const PASSES: &str = "function _update() end\n";

/// `file` of `folder` with one mark.
fn one(folder: &Folder, file: &str, line: u64, message: &str) -> Marks {
    Marks {
        file: folder.path(file),
        marks: vec![(line, message.into())],
    }
}

fn none(folder: &Folder, file: &str) -> Marks {
    Marks {
        file: folder.path(file),
        marks: vec![],
    }
}

fn set_check_on_save(server: &mut Server, on: bool) {
    server.notify(
        "workspace/didChangeConfiguration",
        json!({ "settings": { "nekomata": { "checkOnSave": on } } }),
    );
}

#[test]
fn an_error_is_marked_on_its_line_until_a_check_passes() {
    let game = Folder::project(&[]);
    let mut server = Server::start(Value::Null);
    assert_eq!(server.about["serverInfo"]["name"], "nekomata");
    for (main, line, message) in [
        ("\nerror('boom')\n", 2, "load: boom"),
        (
            "function _config()\n  error('boom')\nend\n",
            2,
            "_config: boom",
        ),
        ("function _init()\n  error('boom')\nend\n", 2, "_init: boom"),
        (
            "\n\nfunction _update() error('boom') end\n",
            3,
            "_update: boom",
        ),
        ("function _draw() error('boom') end\n", 1, "_draw: boom"),
    ] {
        game.write("main.lua", main);
        server.save(&game.path("main.lua"));
        assert_eq!(server.marks(), one(&game, "main.lua", line, message));
    }
    game.write("main.lua", "x = = 1\n");
    server.save(&game.path("main.lua"));
    let marks = server.marks().marks;
    assert_eq!(marks[0].0, 1, "{marks:?}");

    game.write("main.lua", PASSES);
    server.save(&game.path("main.lua"));
    assert_eq!(server.marks(), none(&game, "main.lua"));
}

#[test]
fn an_error_in_a_module_is_marked_in_its_file() {
    let long = "a_folder_with_a_long_name/".repeat(4);
    let enemy = format!("{long}enemy.lua");
    let main = format!("require('{}enemy')\n", long.replace('/', "."));
    let game = Folder::project(&[("main.lua", &main), (&enemy, "\n\nerror('boom')\n")]);
    let mut server = Server::start(Value::Null);
    server.save(&game.path("main.lua"));
    assert_eq!(server.marks(), one(&game, &enemy, 3, "load: boom"));
    // The mark moves with the error.
    game.write("main.lua", "error('mine')\n");
    server.save(&game.path("main.lua"));
    assert_eq!(server.marks(), none(&game, &enemy));
    assert_eq!(server.marks(), one(&game, "main.lua", 1, "load: mine"));
}

#[test]
fn a_mark_covers_the_code_on_its_line() {
    let main = "function _init()\n  error('é🐱')  \nend\n";
    let game = Folder::project(&[("main.lua", main)]);
    let path = game.path("main.lua");
    let mut server = Server::start(Value::Null);
    let range = |server: &mut Server| {
        server.save(&path);
        // On Windows the opened file's URI is spelled in another way than
        // the server's own, whose mark goes away in a message before.
        let range = |m: &Value| m["params"]["diagnostics"][0]["range"].clone();
        range(&server.wait_for(|m| is_marks(m) && range(m).is_object()))
    };
    let columns = |start: u32, end: u32| {
        json!({
            "start": { "line": 1, "character": start },
            "end": { "line": 1, "character": end },
        })
    };
    assert_eq!(range(&mut server), columns(2, 14));

    // Where the code is in the code editor counts, not on disk.
    server.open(&game.path("main.lua"), main);
    server.change(
        &game.path("main.lua"),
        "function _init()\n\terror('bo')\nend\n",
    );
    game.write("main.lua", "function _init()\n error('bo')\nend\n");
    assert_eq!(range(&mut server), columns(1, 12));
}

#[test]
fn a_mark_names_an_open_file_as_the_code_editor_does() {
    let game = Folder::project(&[("main.lua", "error('boom')\n")]);
    let mut server = Server::start(Value::Null);
    let own_uri = uri(&game.path("main.lua")).replace("main.lua", "%6Dain.lua");
    server.open_as(&own_uri, "");
    server.save(&game.path("main.lua"));
    assert_eq!(server.wait_for(is_marks)["params"]["uri"], own_uri);
}

#[test]
fn a_game_that_hangs_is_marked_at_the_top_of_its_main_script() {
    let game = Folder::project(&[
        ("main.lua", "local level = require('level')\n"),
        ("level.lua", "while true do end\n"),
    ]);
    let mut server = Server::start(Value::Null);
    server.save(&game.path("level.lua"));
    let hang = one(&game, "main.lua", 1, "load: check timed out after 10 s");
    assert_eq!(server.marks(), hang);
}

#[test]
fn a_game_stuck_inside_one_call_is_marked_and_the_next_check_runs() {
    let stuck = "function _init() ('a'):rep(99):find(('a-'):rep(30) .. 'b') end\n";
    let game = Folder::project(&[("main.lua", stuck)]);
    let mut server = Server::start(Value::Null);
    server.save(&game.path("main.lua"));
    let hang = one(&game, "main.lua", 1, "_init: check timed out after 10 s");
    assert_eq!(server.marks(), hang);
    game.write("main.lua", PASSES);
    server.save(&game.path("main.lua"));
    assert_eq!(server.marks(), none(&game, "main.lua"));
}

/// A game that writes `beat` as long as it runs, for up to 5 seconds, then
/// raises `message`.
fn slow_game(message: &str) -> String {
    format!(
        "local start = os.time()\n\
         while os.time() - start < 5 do\n\
         \x20 local beat = io.open('beat', 'a')\n\
         \x20 beat:write('.')\n\
         \x20 beat:close()\n\
         end\n\
         error('{message}')\n"
    )
}

fn wait_until_it_runs(game: &Folder) {
    wait_for_file(game, "beat");
}

fn wait_for_file(game: &Folder, name: &str) {
    for _ in 0..6000 {
        if !game.read(name).is_empty() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the check didn't start");
}

fn assert_it_stopped(game: &Folder) {
    let beats = game.read("beat");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(game.read("beat").len(), beats.len());
}

#[test]
fn a_new_save_replaces_the_check_that_runs() {
    let game = Folder::project(&[("main.lua", &slow_game("first"))]);
    let mut server = Server::start(Value::Null);
    server.save(&game.path("main.lua"));
    wait_until_it_runs(&game);
    game.write("main.lua", "error('second')\n");
    server.save(&game.path("main.lua"));
    assert_eq!(server.marks(), one(&game, "main.lua", 1, "load: second"));
    assert_it_stopped(&game);
    server.expect_no_marks(Duration::from_millis(500));
}

#[test]
fn a_save_in_another_project_only_delays_a_check() {
    let slow = Folder::project(&[("main.lua", &slow_game("slow"))]);
    let quick = Folder::project(&[("main.lua", "error('quick')\n")]);
    let mut server = Server::start(Value::Null);
    server.save(&slow.path("main.lua"));
    wait_until_it_runs(&slow);
    server.save(&quick.path("main.lua"));
    assert_eq!(server.marks(), one(&quick, "main.lua", 1, "load: quick"));
    assert_eq!(server.marks(), one(&slow, "main.lua", 7, "load: slow"));
    // Each keeps its own.
    quick.write("main.lua", PASSES);
    server.save(&quick.path("main.lua"));
    assert_eq!(server.marks(), none(&quick, "main.lua"));
}

/// A game that writes a line to `runs` each time it's loaded.
const COUNTED: &str = "local runs = io.open('runs', 'ab')\n\
                       runs:write('run\\n')\n\
                       runs:close()\n\
                       error('boom')\n";

#[test]
fn a_save_runs_nothing_while_the_setting_is_off() {
    let game = Folder::project(&[("main.lua", COUNTED)]);
    let marked = one(&game, "main.lua", 4, "load: boom");
    let mut server = Server::start(json!({ "checkOnSave": false }));
    server.save(&game.path("main.lua"));
    server.expect_no_marks(Duration::from_millis(500));
    assert_eq!(game.read("runs"), "");

    set_check_on_save(&mut server, true);
    server.save(&game.path("main.lua"));
    assert_eq!(server.marks(), marked);
    // Turning it off takes the marks away: no check would.
    set_check_on_save(&mut server, false);
    assert_eq!(server.marks(), none(&game, "main.lua"));
    server.save(&game.path("main.lua"));
    server.expect_no_marks(Duration::from_millis(500));
    assert_eq!(game.read("runs"), "run\n");
}

#[test]
fn what_a_game_prints_stays_out_of_the_protocol() {
    let game = Folder::project(&[(
        "main.lua",
        "print('Content-Length: 2\\r\\n\\r\\n{}')\n\
         io.stdout:write('no newline')\n\
         io.stderr:write(('x'):rep(200000))\n\
         function _update() print(('y'):rep(9999)) end\n\
         function _draw() error('boom') end\n",
    )]);
    let mut server = Server::start(Value::Null);
    server.save(&game.path("main.lua"));
    assert_eq!(server.marks(), one(&game, "main.lua", 5, "_draw: boom"));
}

#[test]
fn a_file_outside_a_nekomata_project_gets_nothing() {
    let love = Folder::plain(&[("main.lua", COUNTED), ("conf.lua", "")]);
    let single_file = Folder::plain(&[("pong.lua", COUNTED)]);
    let project = Folder::project(&[("main.lua", COUNTED), ("notes.txt", "")]);
    let mut server = Server::start(Value::Null);
    server.save(&love.path("main.lua"));
    server.save(&love.path("conf.lua"));
    server.save(&single_file.path("pong.lua"));
    server.save(&project.path("notes.txt"));
    server.notify(
        "textDocument/didSave",
        json!({ "textDocument": { "uri": "untitled:Untitled-1" } }),
    );
    server.expect_no_marks(Duration::from_millis(500));
    for folder in [&love, &single_file, &project] {
        assert_eq!(folder.read("runs"), "");
    }
}

#[test]
fn a_project_inside_another_is_checked_by_itself() {
    let outer = Folder::project(&[
        ("main.lua", COUNTED),
        ("demos/one/main.lua", "error('inner')\n"),
        ("demos/one/meta/nekomata.lua", ""),
        ("demos/one/world/level.lua", ""),
    ]);
    let mut server = Server::start(Value::Null);
    server.save(&outer.path("demos/one/world/level.lua"));
    assert_eq!(
        server.marks(),
        one(&outer, "demos/one/main.lua", 1, "load: inner")
    );
    assert_eq!(outer.read("runs"), "");
}

#[test]
fn a_check_without_a_result_says_so_once_and_leaves_no_old_mark() {
    let game = Folder::project(&[("main.lua", "error('boom')\n")]);
    let main = game.path("main.lua");
    let mut server = Server::start(Value::Null);
    server.save(&main);
    assert_eq!(server.marks(), one(&game, "main.lua", 1, "load: boom"));
    game.write("main.lua", "os.exit(3)\n");
    server.save(&main);
    assert_eq!(server.marks(), none(&game, "main.lua"));
    let is_message = |m: &Value| m["method"] == "window/showMessage";
    let message = server.wait_for(is_message)["params"]["message"].to_string();
    assert!(message.contains("ended without a result"), "{message}");

    // The next one that ends the same way doesn't say it again.
    game.write(
        "main.lua",
        "io.open('ran', 'w'):write('yes'):close()\nos.exit(3)\n",
    );
    server.save(&main);
    wait_for_file(&game, "ran");
    game.write("main.lua", "error('later')\n");
    std::thread::sleep(Duration::from_millis(500));
    server.save(&main);
    let marks = server.wait_for(|m| is_marks(m) || is_message(m));
    assert!(is_marks(&marks), "{marks}");
}

#[test]
fn the_server_ends_and_stops_its_check_with_the_code_editor() {
    let says_so = |server: &mut Server| {
        let answer = server.request("shutdown", Value::Null);
        assert_eq!(answer["result"], Value::Null);
        assert!(answer.get("error").is_none(), "{answer}");
        server.notify("exit", Value::Null);
        server.wait()
    };
    let ends: [&dyn Fn(&mut Server) -> _; 2] = [&says_so, &Server::disconnect];
    for end in ends {
        let game = Folder::project(&[("main.lua", &slow_game("too late"))]);
        let mut server = Server::start(Value::Null);
        server.save(&game.path("main.lua"));
        wait_until_it_runs(&game);
        assert!(end(&mut server).success());
        assert_it_stopped(&game);
    }
}

#[test]
fn a_shut_down_server_starts_no_check() {
    let game = Folder::project(&[("main.lua", COUNTED)]);
    let mut server = Server::start(Value::Null);
    server.request("shutdown", Value::Null);
    server.save(&game.path("main.lua"));
    let answer = server.request("textDocument/completion", json!({}));
    assert!(answer["error"].is_object(), "{answer}");
    server.expect_no_marks(Duration::from_millis(300));
    assert_eq!(game.read("runs"), "");
}

#[test]
fn a_request_the_server_does_not_know_is_answered_with_an_error() {
    let mut server = Server::start(Value::Null);
    let answer = server.request("textDocument/hover", json!({}));
    assert_eq!(answer["error"]["code"], -32601);
}
