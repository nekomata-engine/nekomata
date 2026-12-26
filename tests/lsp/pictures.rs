//! An image name shows the image itself: beside the completion list and on
//! hover, for a code editor that asks for pictures.

use base64::Engine;
use serde_json::{Value, json};

use crate::client::{Folder, Server, uri};

const CLEAR: Pixel = [0, 0, 0, 0];
/// Two of Pico-8's colors, and one that isn't.
const RED: Pixel = [0xff, 0x00, 0x4d, 0xff];
const BLUE: Pixel = [0x29, 0xad, 0xff, 0xff];
const ODD: Pixel = [1, 2, 3, 0xff];

type Pixel = [u8; 4];

/// A picture as the code editor would draw it.
#[derive(Debug, PartialEq)]
struct Picture {
    width: usize,
    pixels: Vec<Pixel>,
}

impl Picture {
    fn size(&self) -> (usize, usize) {
        (self.width, self.pixels.len() / self.width)
    }

    /// The one picture in `markdown`, `None` when there is none.
    fn in_markdown(markdown: &str) -> Option<Self> {
        let (_, rest) = markdown.split_once("](data:image/png;base64,")?;
        let (data, _) = rest.split_once(')').expect("the picture's end");
        let bytes = base64::prelude::BASE64_STANDARD.decode(data).unwrap();
        let mut decoder = png::Decoder::new(&bytes[..]);
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
        let mut reader = decoder.read_info().unwrap();
        let mut rgba = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut rgba).unwrap();
        assert_eq!(info.color_type, png::ColorType::Rgba);
        Some(Self {
            width: info.width as usize,
            pixels: rgba.chunks(4).map(|p| p.try_into().unwrap()).collect(),
        })
    }
}

/// Writes `images/<name>.png`, `width` pixels wide.
fn write_image(game: &Folder, name: &str, width: usize, pixels: &[Pixel]) {
    let path = game.path(&format!("images/{name}.png"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = std::fs::File::create(path).unwrap();
    let height = pixels.len() / width;
    let mut png = png::Encoder::new(file, width as u32, height as u32);
    png.set_color(png::ColorType::Rgba);
    png.write_header()
        .unwrap()
        .write_image_data(&pixels.concat())
        .unwrap();
}

/// A code editor that asks for pictures, with `main.lua` open.
struct Typing<'a> {
    game: &'a Folder,
    server: Server,
}

impl<'a> Typing<'a> {
    fn in_folder(game: &'a Folder) -> Self {
        Self::with(game, json!({ "pictures": true }))
    }

    fn with(game: &'a Folder, settings: Value) -> Self {
        let mut server = Server::start(settings);
        server.open(&game.path("main.lua"), "");
        Self { game, server }
    }

    /// The answer to `method` in `code`, where `|` is the cursor or the
    /// mouse.
    fn ask(&mut self, method: &str, code: &str) -> Value {
        let (before, after) = code.split_once('|').unwrap();
        assert!(!before.contains('\n') && before.is_ascii());
        let file = self.game.path("main.lua");
        self.server.change(&file, &format!("{before}{after}"));
        self.server.request(
            method,
            json!({
                "textDocument": { "uri": uri(&file) },
                "position": { "line": 0, "character": before.len() },
            }),
        )
    }

    /// The names listed in `code`.
    fn listed(&mut self, code: &str) -> Vec<Value> {
        let answer = self.ask("textDocument/completion", code);
        answer["result"].as_array().unwrap().clone()
    }

    /// What the code editor gets for `item` once it's selected.
    fn selected(&mut self, item: Value) -> Value {
        self.server.request("completionItem/resolve", item)["result"].take()
    }

    /// The picture beside the list when `name` is selected in it.
    fn beside_list(&mut self, name: &str) -> Option<Picture> {
        let mut listed = self.listed(r#"gfx.img("|")"#).into_iter();
        let item = listed.find(|item| item["label"] == name).unwrap();
        let mut selected = self.selected(item.clone());
        let documentation = selected.as_object_mut().unwrap().remove("documentation");
        assert_eq!(selected, item, "nothing else changes");
        let documentation = documentation?;
        assert_eq!(documentation["kind"], "markdown");
        let markdown = documentation["value"].as_str().unwrap();
        assert!(markdown.len() < 100_000, "VS Code cuts it");
        Some(Picture::in_markdown(markdown).expect("a picture"))
    }
}

#[test]
fn a_selected_image_shows_as_large_as_its_pixels_stay_whole() {
    let game = Folder::project(&[("main.lua", "")]);
    write_image(&game, "hero", 2, &[RED, CLEAR, ODD, BLUE]);
    let mut typing = Typing::in_folder(&game);
    // 90 times fits in 320x180.
    let row = |left, right| [[left; 90], [right; 90]].concat().repeat(90);
    let pixels = [row(RED, CLEAR), row(ODD, BLUE)].concat();
    let picture = typing.beside_list("hero").unwrap();
    assert_eq!(picture.size(), (180, 180));
    assert!(picture.pixels == pixels);
}

#[test]
fn the_picture_has_the_projects_palette_edits() {
    let game = Folder::project(&[("main.lua", "")]);
    write_image(&game, "hero", 1, &[RED]);
    let mut typing = Typing::in_folder(&game);
    let mut color = || typing.beside_list("hero").unwrap().pixels[0];
    assert_eq!(color(), RED);
    // Red is slot 9 of Pico-8's palette.
    let slots: Vec<_> = (1..=16)
        .map(|slot| match slot {
            9 => r#"{ from = 9, color = "abcdef" }"#.to_string(),
            _ => format!("{{ from = {slot} }}"),
        })
        .collect();
    game.write(
        "palette/edits.lua",
        &format!("return {{ {} }}\n", slots.join(", ")),
    );
    assert_eq!(color(), [0xab, 0xcd, 0xef, 0xff]);
}

#[test]
fn a_grayscale_image_has_the_palette_edits_too() {
    let game = Folder::project(&[("main.lua", ""), ("images/x.png", "")]);
    let write = |name: &str, color, pixels: &[u8], width| {
        let file = std::fs::File::create(game.path(name)).unwrap();
        let mut png = png::Encoder::new(file, width, 1);
        png.set_color(color);
        png.write_header()
            .unwrap()
            .write_image_data(pixels)
            .unwrap();
    };
    // 85 is a gray that a conversion can round to 84.
    write("palette.png", png::ColorType::Rgb, &[85; 3], 1);
    write("images/x.png", png::ColorType::Grayscale, &[85], 1);
    game.write(
        "palette/edits.lua",
        "return { { from = 1, color = \"abcdef\" } }\n",
    );
    let picture = Typing::in_folder(&game).beside_list("x").unwrap();
    assert_eq!(picture.pixels[0], [0xab, 0xcd, 0xef, 0xff]);
}

#[test]
fn a_changed_image_shows_as_it_is_now() {
    let game = Folder::project(&[("main.lua", "")]);
    write_image(&game, "hero", 1, &[RED]);
    let mut typing = Typing::in_folder(&game);
    assert_eq!(typing.beside_list("hero").unwrap().pixels[0], RED);
    write_image(&game, "hero", 1, &[BLUE]);
    assert_eq!(typing.beside_list("hero").unwrap().pixels[0], BLUE);
}

#[test]
fn a_large_image_shows_smaller_with_its_own_colors() {
    let game = Folder::project(&[("main.lua", "")]);
    let checks: Vec<Pixel> = (0..720 * 1280)
        .map(|i| match (i / 1280 / 80 + i % 1280 / 80) % 2 {
            0 => RED,
            _ => BLUE,
        })
        .collect();
    write_image(&game, "title", 1280, &checks);
    write_image(&game, "line", 4000, &[RED; 4000]);
    let mut typing = Typing::in_folder(&game);
    let title = typing.beside_list("title").unwrap();
    assert_eq!(title.size(), (320, 180));
    assert_eq!((title.pixels[0], title.pixels[20]), (RED, BLUE));
    assert!(title.pixels.iter().all(|p| [RED, BLUE].contains(p)));
    assert_eq!(typing.beside_list("line").unwrap().size(), (320, 1));
}

#[test]
fn a_noisy_image_shows_smaller_so_that_vs_code_doesnt_cut_it() {
    let game = Folder::project(&[("main.lua", "")]);
    let mut state = 1u32;
    let mut noise = |n: usize| -> Vec<Pixel> {
        let mut next = || {
            // xorshift32
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state.to_le_bytes()
        };
        (0..n).map(|_| next()).collect()
    };
    write_image(&game, "large", 640, &noise(640 * 360));
    write_image(&game, "exact", 320, &noise(320 * 180));
    let mut typing = Typing::in_folder(&game);
    for name in ["large", "exact"] {
        // `beside_list` looks at the length.
        let (width, height) = typing.beside_list(name).unwrap().size();
        assert!((100..320).contains(&width), "{name}: {width}");
        assert!((width * 9).abs_diff(height * 16) <= 16, "{width}x{height}");
    }
}

#[test]
fn an_image_that_cant_be_read_is_offered_without_a_picture() {
    let game = Folder::project(&[("main.lua", ""), ("images/broken.png", "no PNG")]);
    write_image(&game, "endless", 5000, &[RED; 5000]);
    write_image(&game, "gone", 1, &[RED]);
    write_image(&game, "hero", 1, &[RED]);
    let mut typing = Typing::in_folder(&game);
    assert_eq!(typing.beside_list("broken"), None);
    // More pixels to a side than the server takes.
    assert_eq!(typing.beside_list("endless"), None);
    let gone = typing.listed(r#"gfx.img("|")"#)[2].take();
    assert_eq!(gone["label"], "gone");
    std::fs::remove_file(game.path("images/gone.png")).unwrap();
    assert_eq!(typing.selected(gone.clone()), gone);
    assert!(typing.beside_list("hero").is_some(), "the server goes on");
}

#[test]
fn the_list_itself_holds_no_picture() {
    let game = Folder::project(&[("main.lua", "")]);
    write_image(&game, "hero", 1, &[RED]);
    let mut typing = Typing::in_folder(&game);
    for item in typing.listed(r#"gfx.img("|")"#) {
        assert_eq!(item["documentation"], Value::Null);
        assert!(!item.to_string().contains("data:"), "{item}");
    }
}

#[test]
fn a_track_and_a_sample_have_no_picture() {
    let game = Folder::project(&[
        ("main.lua", ""),
        ("music/hero.ogg", ""),
        ("sfx/hero.wav", ""),
    ]);
    write_image(&game, "hero", 1, &[RED]);
    let mut typing = Typing::in_folder(&game);
    for code in [r#"music.play("|")"#, r#"return { sample = "|" }"#] {
        let item = typing.listed(code)[0].take();
        assert_eq!(item["label"], "hero");
        assert_eq!(typing.selected(item.clone()), item, "{code}");
    }
}

#[test]
fn a_code_editor_that_doesnt_ask_for_pictures_gets_none() {
    let game = Folder::project(&[("main.lua", "")]);
    write_image(&game, "hero", 1, &[RED]);
    for settings in [Value::Null, json!({ "pictures": false })] {
        let mut typing = Typing::with(&game, settings);
        let about = &typing.server.about["capabilities"];
        assert_ne!(about["completionProvider"]["resolveProvider"], true);
        assert_eq!(about["hoverProvider"], Value::Null);
        // One that asks all the same.
        let item = typing.listed(r#"gfx.img("|")"#)[0].take();
        assert_eq!(typing.selected(item)["documentation"], Value::Null);
        let hover = typing.ask("textDocument/hover", r#"gfx.img("he|ro")"#);
        assert_eq!(hover["result"], Value::Null);
    }
}

/// The Markdown shown for the mouse at `|`, and the text it is about.
fn hovered(typing: &mut Typing, code: &str) -> Option<(String, String)> {
    let mut hover = typing.ask("textDocument/hover", code)["result"].take();
    if hover.is_null() {
        return None;
    }
    assert_eq!(hover["contents"]["kind"], "markdown");
    let markdown = hover["contents"]["value"].take();
    let at = |end: &str| {
        let at = &hover["range"][end];
        assert_eq!(at["line"], 0);
        at["character"].as_u64().unwrap() as usize
    };
    let about = code.replace('|', "")[at("start")..at("end")].to_string();
    Some((markdown.as_str().unwrap().into(), about))
}

#[test]
fn a_written_image_name_shows_the_image_on_hover() {
    let game = Folder::project(&[("main.lua", ""), ("images/broken.png", "no PNG")]);
    write_image(&game, "hero", 1, &[RED]);
    write_image(&game, "it's", 1, &[RED]);
    let mut typing = Typing::in_folder(&game);
    for (code, name) in [
        (r#"gfx.img("he|ro", 0, 0)"#, "hero"),
        (r#"gfx.img_sspr_ex("|hero", 0, 0)"#, "hero"),
        (r#"local w = gfx.img_size "hero|""#, "hero"),
        (r"gfx.has_img('it|\'s')", r"it\'s"),
    ] {
        let (markdown, about) = hovered(&mut typing, code).unwrap();
        assert_eq!(about, name, "{code}");
        let file = format!("`images/{}.png`\n\n![", name.replace('\\', ""));
        assert!(markdown.starts_with(&file), "{markdown}");
        let picture = Picture::in_markdown(&markdown).unwrap();
        assert_eq!((picture.size(), picture.pixels[0]), ((180, 180), RED));
    }
    let broken = hovered(&mut typing, r#"gfx.img("bro|ken")"#).unwrap();
    assert_eq!(broken.0, "`images/broken.png`");
}

#[test]
fn nothing_shows_on_hover_anywhere_else() {
    let game = Folder::project(&[("main.lua", ""), ("music/hero.ogg", "")]);
    write_image(&game, "hero", 1, &[RED]);
    let mut typing = Typing::in_folder(&game);
    for code in [
        r#"gfx.img("her|")"#,
        r#"gfx.img("no|body")"#,
        r#"gfx.i|mg("hero")"#,
        r#"gfx.text("he|ro")"#,
        r#"music.play("he|ro")"#,
        r#"-- gfx.img("he|ro")"#,
    ] {
        assert_eq!(hovered(&mut typing, code), None, "{code}");
    }
}
