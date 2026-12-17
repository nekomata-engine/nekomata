//! Platform cfg aliases (ADR 0009). Rust code gates on `desktop`, `web`
//! and `android` instead of naming `target_os` directly. `luajit` marks
//! the `nekomata-jit` build flavor (ADR 0012), for the places that have to
//! tell the Lua VMs apart.
//!
//! Also lists the factory presets (ADR 0022): every `.lua` file in
//! `examples/presets/instruments/`, their only copy, written to
//! `$OUT_DIR/factory_presets.rs` as a slice of `(name, text)` pairs that
//! the instrument editor embeds with `include!`.

use cfg_aliases::cfg_aliases;
use std::path::Path;

/// The factory presets' folder, under the crate root.
const PRESETS_DIR: &str = "examples/presets/instruments";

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
    write_factory_presets();
}

/// Writes `$OUT_DIR/factory_presets.rs`: each preset's name and
/// `include_str!` of its file, sorted by name.
fn write_factory_presets() {
    let root = std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR");
    let dir = Path::new(&root).join(PRESETS_DIR);
    let mut files: Vec<(String, String)> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "lua"))
                .filter_map(|p| {
                    let name = p.file_stem()?.to_str()?.to_string();
                    Some((name, p.to_str()?.to_string()))
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    let mut out = String::from("&[\n");
    for (name, path) in files {
        out.push_str(&format!("    ({name:?}, include_str!({path:?})),\n"));
    }
    out.push_str("]\n");
    let out_dir = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    std::fs::write(Path::new(&out_dir).join("factory_presets.rs"), out)
        .expect("can't write factory_presets.rs");
}
