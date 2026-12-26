//! Each `gfx.COLOR_*` has a swatch of the project's own color.

use std::path::Path;

use serde_json::{Value, json};

use crate::client::{Folder, Server, uri};

/// A swatch: its line from 1, the code it stands beside and its color.
type Swatch = (u64, String, String);

fn swatch(line: u64, code: &str, color: &str) -> Swatch {
    (line, code.into(), color.into())
}

/// The swatches of the open file `path`, whose text there is `text`.
fn swatches(server: &mut Server, path: &Path, text: &str) -> Vec<Swatch> {
    let answer = server.request(
        "textDocument/documentColor",
        json!({ "textDocument": { "uri": uri(path) } }),
    );
    let swatch = |s: &Value| {
        let (start, end) = (&s["range"]["start"], &s["range"]["end"]);
        assert_eq!(start["line"], end["line"]);
        let line = start["line"].as_u64().unwrap();
        let units: Vec<u16> = text
            .lines()
            .nth(line as usize)
            .unwrap()
            .encode_utf16()
            .collect();
        let at = |p: &Value| p["character"].as_u64().unwrap() as usize;
        let code = String::from_utf16(&units[at(start)..at(end)]).unwrap();
        assert_eq!(s["color"]["alpha"], 1.0);
        let channel = |name: &str| (s["color"][name].as_f64().unwrap() * 255.0).round() as u8;
        let color = format!(
            "{:02x}{:02x}{:02x}",
            channel("red"),
            channel("green"),
            channel("blue")
        );
        (line + 1, code, color)
    };
    answer["result"]
        .as_array()
        .unwrap_or_else(|| panic!("{answer}"))
        .iter()
        .map(swatch)
        .collect()
}

#[test]
fn without_a_palette_the_swatches_are_pico8s_colors() {
    let game = Folder::project(&[("main.lua", "")]);
    let mut server = Server::start(Value::Null);
    assert_eq!(server.about["capabilities"]["colorProvider"], true);
    // As typed, not saved.
    let text = "gfx.clear(gfx.COLOR_BLACK)\nlocal é, c = '🐱', gfx.COLOR_ORANGE\n\
                gfx.spr_ex(1, 0, 0, false, false, 0, gfx.COLOR_TRUE_WHITE)\n";
    let main = game.path("main.lua");
    server.open(&main, text);
    assert_eq!(
        swatches(&mut server, &main, text),
        [
            swatch(1, "gfx.COLOR_BLACK", "000000"),
            swatch(2, "gfx.COLOR_ORANGE", "ffa300"),
            swatch(3, "gfx.COLOR_TRUE_WHITE", "ffffff"),
        ]
    );
}

/// Writes `palette.png` with one pixel for each of `colors`.
fn write_palette(game: &Folder, colors: &[[u8; 3]]) {
    let file = std::fs::File::create(game.path("palette.png")).unwrap();
    let mut png = png::Encoder::new(file, colors.len() as u32, 1);
    png.set_color(png::ColorType::Rgb);
    png.write_header()
        .unwrap()
        .write_image_data(&colors.concat())
        .unwrap();
}

#[test]
fn the_swatches_follow_the_projects_palette_and_its_edits() {
    let text = "return { gfx.COLOR_BLACK, gfx.COLOR_DARK_BLUE, gfx.COLOR_DARK_PURPLE, \
                gfx.COLOR_TRUE_WHITE }\n";
    let game = Folder::project(&[("main.lua", ""), ("enemies/colors.lua", text)]);
    let module = game.path("enemies/colors.lua");
    let mut server = Server::start(Value::Null);
    server.open(&module, text);
    let mut colors = || {
        swatches(&mut server, &module, text)
            .into_iter()
            .map(|(_, code, color)| format!("{code} {color}"))
            .collect::<Vec<_>>()
    };

    // Two slots: the third constant has none.
    write_palette(&game, &[[0x10, 0x20, 0x30], [0x40, 0x50, 0x60]]);
    assert_eq!(
        colors(),
        [
            "gfx.COLOR_BLACK 102030",
            "gfx.COLOR_DARK_BLUE 405060",
            "gfx.COLOR_TRUE_WHITE ffffff",
        ]
    );

    // Swapped, the first recolored, and one added.
    game.write(
        "palette/edits.lua",
        "return { { from = 2, color = \"abcdef\" }, { from = 1 }, { color = \"00ff00\" } }\n",
    );
    assert_eq!(
        colors(),
        [
            "gfx.COLOR_BLACK abcdef",
            "gfx.COLOR_DARK_BLUE 102030",
            "gfx.COLOR_DARK_PURPLE 00ff00",
            "gfx.COLOR_TRUE_WHITE ffffff",
        ]
    );
}

#[test]
fn a_palette_that_cant_be_read_leaves_pico8s_colors() {
    let text = "return gfx.COLOR_RED\n";
    let game = Folder::project(&[("main.lua", text)]);
    let main = game.path("main.lua");
    let mut server = Server::start(Value::Null);
    server.open(&main, text);
    // As it is for a moment while a paint program saves it.
    for broken in ["", "not a PNG"] {
        game.write("palette.png", broken);
        assert_eq!(
            swatches(&mut server, &main, text),
            [swatch(1, "gfx.COLOR_RED", "ff004d")]
        );
    }
}

/// The server reads it in a folder the developer doesn't trust too.
#[test]
fn palette_edits_that_do_harm_leave_the_server_running() {
    let text = "return gfx.COLOR_RED\n";
    let game = Folder::project(&[("main.lua", text)]);
    let main = game.path("main.lua");
    let mut server = Server::start(Value::Null);
    server.open(&main, text);
    for edits in [
        "local s = 'x' while true do s = s .. s end",
        "while true do end",
        "print('Content-Length: 2\\r\\n\\r\\n{}') return {}",
        "return dofile('main.lua')",
    ] {
        game.write("palette/edits.lua", edits);
        assert_eq!(
            swatches(&mut server, &main, text),
            [swatch(1, "gfx.COLOR_RED", "ff004d")],
            "{edits}"
        );
    }
}

#[test]
fn only_the_constants_in_the_code_have_a_swatch() {
    let text = "-- gfx.COLOR_RED\n\
                --[[ gfx.COLOR_RED\n\
                gfx.COLOR_RED ]] local a = gfx.COLOR_BLUE\n\
                local b = 'gfx.COLOR_RED \\' gfx.COLOR_RED' .. gfx.COLOR_PINK\n\
                local c = [==[ ]] gfx.COLOR_RED ]==]..gfx.COLOR_GREEN\n\
                local d = gfx.COLOR_REDDISH, gfx.COLOR, gfx.color_red, my_gfx.COLOR_RED\n\
                local e = theme.gfx.COLOR_RED, \u{e9}gfx.COLOR_RED\n\
                local f = gfx.COLOR_\n";
    let game = Folder::project(&[("main.lua", "")]);
    let main = game.path("main.lua");
    let mut server = Server::start(Value::Null);
    server.open(&main, text);
    assert_eq!(
        swatches(&mut server, &main, text),
        [
            swatch(3, "gfx.COLOR_BLUE", "29adff"),
            swatch(4, "gfx.COLOR_PINK", "ff77a8"),
            swatch(5, "gfx.COLOR_GREEN", "00e436"),
        ]
    );
}

#[test]
fn a_file_outside_a_project_has_no_swatches() {
    let text = "return gfx.COLOR_RED\n";
    let love = Folder::plain(&[("main.lua", text)]);
    let main = love.path("main.lua");
    let mut server = Server::start(Value::Null);
    server.open(&main, text);
    assert_eq!(swatches(&mut server, &main, text), []);
}

#[test]
fn picking_another_color_changes_nothing() {
    let text = "return gfx.COLOR_RED\n";
    let game = Folder::project(&[("main.lua", text)]);
    let main = game.path("main.lua");
    let mut server = Server::start(Value::Null);
    server.open(&main, text);
    let answer = server.request(
        "textDocument/colorPresentation",
        json!({
            "textDocument": { "uri": uri(&main) },
            "color": { "red": 0.0, "green": 1.0, "blue": 0.0, "alpha": 1.0 },
            "range": {
                "start": { "line": 0, "character": 7 },
                "end": { "line": 0, "character": 20 },
            },
        }),
    );
    assert_eq!(answer["result"], json!([]));
}
