//! The project's image, music and sample names, offered where one is
//! typed.

use serde_json::{Value, json};

use crate::client::{Folder, Server, uri};

/// A project with each kind of file, and some the engine doesn't load.
fn project() -> Folder {
    Folder::project(&[
        ("main.lua", ""),
        ("images/title.png", ""),
        ("images/hero.png", ""),
        ("images/notes.txt", ""),
        ("music/theme.ogg", ""),
        ("music/boss.mp3", ""),
        ("music/boss.wav", ""),
        ("music/theme.mid", ""),
        ("sfx/jump.wav", ""),
        ("sfx/coin.wav", ""),
        ("sfx/coin.mp3", ""),
        ("instruments/lead.lua", "return {}"),
    ])
}

const IMAGES: [&str; 2] = ["hero", "title"];
const MUSIC: [&str; 2] = ["boss", "theme"];
const SAMPLES: [&str; 2] = ["coin", "jump"];
const NOTHING: [&str; 0] = [];

/// A server with `main.lua` open, and what it answers there.
struct Typing<'a> {
    folder: &'a Folder,
    server: Server,
}

impl<'a> Typing<'a> {
    fn in_folder(folder: &'a Folder) -> Self {
        let mut server = Server::start(Value::Null);
        server.open(&folder.path("main.lua"), "");
        Self { folder, server }
    }

    /// The answer in `code`, where `|` is the cursor.
    fn ask(&mut self, code: &str) -> Value {
        let (before, after) = code.split_once('|').unwrap();
        let file = self.folder.path("main.lua");
        self.server.change(&file, &format!("{before}{after}"));
        let line = before.rsplit('\n').next().unwrap();
        self.server.request(
            "textDocument/completion",
            json!({
                "textDocument": { "uri": uri(&file) },
                "position": {
                    "line": before.matches('\n').count(),
                    "character": line.encode_utf16().count(),
                },
            }),
        )["result"]
            .take()
    }

    /// The names offered, in the order they are listed.
    fn names(&mut self, code: &str) -> Vec<String> {
        let mut items = self.ask(code).as_array().cloned().unwrap_or_default();
        items.sort_by_key(|item| item["sortText"].to_string());
        items
            .iter()
            .map(|item| item["label"].as_str().unwrap().to_string())
            .collect()
    }

    /// `code` once the first name is picked.
    fn picked(&mut self, code: &str) -> String {
        let edit = self.ask(code)[0]["textEdit"].clone();
        let lines: Vec<&str> = code.split('\n').collect();
        let place = |end: &str| {
            let at = &edit["range"][end];
            (
                at["line"].as_u64().unwrap() as usize,
                at["character"].as_u64().unwrap() as usize,
            )
        };
        let ((line, start), (end_line, end)) = (place("start"), place("end"));
        assert_eq!(line, end_line, "the protocol wants one line");
        let units: Vec<u16> = lines[line].replace('|', "").encode_utf16().collect();
        let text = |units: &[u16]| String::from_utf16(units).unwrap();
        let new = edit["newText"].as_str().unwrap();
        format!("{}{new}{}", text(&units[..start]), text(&units[end..]))
    }
}

#[test]
fn each_place_offers_the_names_of_its_kind() {
    let game = project();
    let mut typing = Typing::in_folder(&game);
    for code in [
        r#"gfx.img("|", 1, 2)"#,
        r#"gfx.img_ex("|")"#,
        r#"gfx.img_sspr("|")"#,
        r#"gfx.img_sspr_ex("|")"#,
        r#"local w, h = gfx.img_size("|")"#,
        r#"if gfx.has_img("|") then"#,
        r#"gfx.tri_batch(tris, { image = "|" })"#,
        "gfx.tri_batch({ f(1), 2 }, {\n  image = '|',\n})",
        r#"gfx.tri_batch(tris, { rect = { x = 0, y = 0, w = 8, h = 8 }, image = "|" })"#,
    ] {
        assert_eq!(typing.names(code), IMAGES, "{code}");
    }
    for code in [
        r#"music.play("|")"#,
        r#"music.loop("|")"#,
        r#"music.play_ex("|", 1, 1, 0, true)"#,
    ] {
        assert_eq!(typing.names(code), MUSIC, "{code}");
    }
    for code in [
        r#"return { sample = "|" }"#,
        "return {\n  gain = 1,\n  sample = \"|\",\n}",
        r#"synth.sfx({ instrument = { { model = 1 }; sample = "|" } })"#,
        r#"return { ["sample"] = "|" }"#,
        r#"Lead.sample = "|""#,
    ] {
        assert_eq!(typing.names(code), SAMPLES, "{code}");
    }
}

#[test]
fn each_name_says_which_file_it_is() {
    let game = Folder::project(&[
        ("main.lua", ""),
        ("images/title.png", ""),
        ("music/theme.ogg", ""),
        ("sfx/jump.wav", ""),
    ]);
    let mut typing = Typing::in_folder(&game);
    for (code, file) in [
        (r#"gfx.img("|")"#, "images/title.png"),
        (r#"music.play("|")"#, "music/theme.ogg"),
        (r#"return { sample = "|" }"#, "sfx/jump.wav"),
    ] {
        let item = typing.ask(code)[0].take();
        assert_eq!(item["detail"], file, "{code}");
        assert_eq!(item["labelDetails"]["description"], file, "{code}");
    }
}

#[test]
fn names_are_offered_however_the_string_is_written() {
    let game = project();
    let mut typing = Typing::in_folder(&game);
    for code in [
        r#"gfx.img("|"#,
        r#"gfx.img("he|"#,
        r#"gfx.img("he|ro")"#,
        r#"gfx.img("hero|")"#,
        "gfx.img('|')",
        "gfx.img([[|]])",
        r#"gfx.img "|""#,
        "gfx . img ( -- which one?\n  '|'\n)",
        r#"local s = "é🐱" .. gfx.img("|")"#,
        "-- it's\ngfx.img('|')",
    ] {
        assert_eq!(typing.names(code), IMAGES, "{code}");
    }
}

#[test]
fn nothing_is_offered_anywhere_else() {
    let game = project();
    let mut typing = Typing::in_folder(&game);
    for code in [
        "|",
        r#"gfx.img(|"hero")"#,
        r#"gfx.img("hero"|)"#,
        r#"gfx.img(|)"#,
        r#"gfx.img("hero", "|")"#,
        r#"gfx.text("|")"#,
        r#"gfx.tri_batch("|")"#,
        r#"gfx.tri_batch(tris, { fog = "|" })"#,
        r#"gfx.tri_batch(tris, { fog = { image = "|" } })"#,
        r#"gfx.tri_batch(tris, { image = f("|") })"#,
        r#"my.gfx.tri_batch(tris, { image = "|" })"#,
        r#"return { image = "|" }"#,
        r#"my.gfx.img("|")"#,
        r#"img("|")"#,
        r#"music.stop("|")"#,
        r#"my.music.play("|")"#,
        r#"-- gfx.img("|")"#,
        r#"--[[ gfx.img("|") ]]"#,
        r#"local s = 'gfx.img("|")'"#,
        r#"local sample = "|""#,
        r#"local a, sample = "|""#,
        r#"sample = "|""#,
        r#"f(a, sample == "|")"#,
        r#"f({ x = sample == "|" })"#,
        r#"if part.sample == "|" then"#,
        r#"return { samples = "|" }"#,
        r#"return { model = "|" }"#,
        r#"return { "|" }"#,
        // lua-language-server's.
        r#"require("|")"#,
        r#"require "instruments.|""#,
    ] {
        assert_eq!(typing.names(code), NOTHING, "{code}");
    }
}

#[test]
fn a_picked_name_replaces_the_strings_contents() {
    let game = project();
    let mut typing = Typing::in_folder(&game);
    for (code, picked) in [
        (r#"gfx.img("|", 1, 2)"#, r#"gfx.img("hero", 1, 2)"#),
        (r#"gfx.img("ti|tle", 1, 2)"#, r#"gfx.img("hero", 1, 2)"#),
        (r#"gfx.img("é🐱|", "x")"#, r#"gfx.img("hero", "x")"#),
        // What follows an open string may be meant as code.
        (r#"gfx.img("h|, 1, 2)"#, r#"gfx.img("hero, 1, 2)"#),
    ] {
        assert_eq!(typing.picked(code), picked);
    }
}

#[test]
fn a_name_with_a_quote_in_it_is_written_so_that_lua_reads_it() {
    let game = Folder::project(&[("main.lua", ""), ("images/it's.png", "")]);
    let mut typing = Typing::in_folder(&game);
    assert_eq!(typing.picked("gfx.img('|')"), r"gfx.img('it\'s')");
    assert_eq!(typing.picked(r#"gfx.img("|")"#), r#"gfx.img("it's")"#);
    assert_eq!(typing.picked("gfx.img([[|]])"), "gfx.img([[it's]])");
}

#[test]
fn a_file_added_while_the_server_runs_is_offered() {
    let game = Folder::project(&[("main.lua", "")]);
    let mut typing = Typing::in_folder(&game);
    let code = r#"gfx.img("|")"#;
    assert_eq!(typing.names(code), NOTHING);
    game.write("images/new.png", "");
    assert_eq!(typing.names(code), ["new"]);
    std::fs::remove_file(game.path("images/new.png")).unwrap();
    assert_eq!(typing.names(code), NOTHING);
}

#[test]
fn nothing_is_offered_outside_a_project() {
    let game = Folder::plain(&[("main.lua", ""), ("images/hero.png", "")]);
    assert_eq!(Typing::in_folder(&game).names(r#"gfx.img("|")"#), NOTHING);
}

#[test]
fn a_quote_opens_the_list() {
    let server = Server::start(Value::Null);
    assert_eq!(
        server.about["capabilities"]["completionProvider"]["triggerCharacters"],
        json!(["\"", "'"])
    );
}
