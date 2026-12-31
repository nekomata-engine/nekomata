//! Platform cfg aliases (ADR 0009). Rust code gates on `desktop`, `web`
//! and `android` instead of naming `target_os` directly. `luajit` marks
//! the `nekomata-jit` build flavor (ADR 0012), for the places that have to
//! tell the Lua VMs apart.
//!
//! Also lists the factory presets (ADR 0022): every `.lua` file in
//! `examples/presets/instruments/`, their only copy, written to
//! `$OUT_DIR/factory_presets.rs` as a slice of `(name, text)` pairs that
//! the instrument editor embeds with `include!`; and their stand-in
//! samples, every `.wav` in `examples/presets/sfx/`, written to
//! `$OUT_DIR/stand_ins.rs` as `(stem, bytes)` pairs. The factory words,
//! every `.lua` file in `examples/presets/words/`, go to
//! `$OUT_DIR/factory_words.rs` as `(name, text)` pairs.
//!
//! And the manual's chapters: every `.md` file in `manual/`, written to
//! `$OUT_DIR/manual_chapters.rs` as `(path in a project, text)` pairs that
//! `init.rs` embeds.

use cfg_aliases::cfg_aliases;
use std::path::Path;

/// The factory presets' folder, under the crate root.
const PRESETS_DIR: &str = "examples/presets/instruments";
/// The folder of the samples they play, under the crate root.
const STAND_INS_DIR: &str = "examples/presets/sfx";
/// The factory words' folder, under the crate root.
const WORDS_DIR: &str = "examples/presets/words";
/// The folder of the manual's chapters, under the crate root and in a project.
const MANUAL_DIR: &str = "manual";
/// The manual's contents page, under the crate root.
const MANUAL_CONTENTS: &str = "NEKOMATA_MANUAL.md";

fn main() {
    cfg_aliases! {
        web: { target_os = "emscripten" },
        android: { target_os = "android" },
        desktop: { not(any(web, android)) },
        luajit: { feature = "luajit" },
    }
    println!("cargo:rerun-if-changed=build.rs");
    // Cargo scans a directory whole: a file added, removed or edited in it
    // reruns this.
    println!("cargo:rerun-if-changed={PRESETS_DIR}");
    println!("cargo:rerun-if-changed={STAND_INS_DIR}");
    println!("cargo:rerun-if-changed={WORDS_DIR}");
    let stem = |stem: &str| stem.to_string();
    write_embedded(
        PRESETS_DIR,
        "lua",
        "include_str",
        "factory_presets.rs",
        stem,
    );
    write_embedded(STAND_INS_DIR, "wav", "include_bytes", "stand_ins.rs", stem);
    write_embedded(WORDS_DIR, "lua", "include_str", "factory_words.rs", stem);
    write_manual_chapters();
}

/// Writes `$OUT_DIR/manual_chapters.rs`: no chapters while the manual is one
/// file.
fn write_manual_chapters() {
    let out_file = "manual_chapters.rs";
    if Path::new(MANUAL_DIR).is_dir() {
        println!("cargo:rerun-if-changed={MANUAL_DIR}");
        write_embedded(MANUAL_DIR, "md", "include_str", out_file, |stem| {
            format!("{MANUAL_DIR}/{stem}.md")
        });
    } else {
        // Watching a folder that doesn't exist would rerun this on every
        // build. The first chapters change the contents page too.
        println!("cargo:rerun-if-changed={MANUAL_CONTENTS}");
        write_out(out_file, "&[]\n");
    }
}

/// Writes `$OUT_DIR/<out>`: a slice of the `name` (made from the stem) and
/// `<include>!` of every `.<extension>` file in `dir`, sorted by stem.
fn write_embedded(
    dir: &str,
    extension: &str,
    include: &str,
    out_file: &str,
    name: impl Fn(&str) -> String,
) {
    let root = std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR");
    let dir = Path::new(&root).join(dir);
    // The engine needs these files: a build from a source tree missing the
    // folder, or with it empty, fails here rather than embed none.
    let entries =
        std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("reading {}: {e}", dir.display()));
    let mut files: Vec<(String, String)> = entries
        .map(|e| {
            e.unwrap_or_else(|e| panic!("listing {}: {e}", dir.display()))
                .path()
        })
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == extension))
        .map(|p| {
            let utf8 = |s: Option<&str>| {
                s.unwrap_or_else(|| panic!("{} isn't a UTF-8 path", p.display()))
                    .to_string()
            };
            (
                utf8(p.file_stem().and_then(|s| s.to_str())),
                utf8(p.to_str()),
            )
        })
        .collect();
    assert!(
        !files.is_empty(),
        "{} holds no .{extension} file",
        dir.display()
    );
    files.sort();
    let mut out = String::from("&[\n");
    for (stem, path) in files {
        let name = name(&stem);
        out.push_str(&format!("    ({name:?}, {include}!({path:?})),\n"));
    }
    out.push_str("]\n");
    write_out(out_file, &out);
}

/// Writes `text` to `$OUT_DIR/<out_file>`.
fn write_out(out_file: &str, text: &str) {
    let out_dir = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    std::fs::write(Path::new(&out_dir).join(out_file), text)
        .unwrap_or_else(|e| panic!("can't write {out_file}: {e}"));
}
