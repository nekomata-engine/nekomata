//! Builds R3D from `vendor/r3d` with the C compiler alone: no CMake, no
//! Python. `glsl_processor.py` and `bin2c.py` of R3D are done here in Rust.
use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../vendor/r3d");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap();
    println!("cargo:rerun-if-changed={}", root.display());
    println!("cargo:rerun-if-changed=src/shim.c");
    println!("cargo:rerun-if-changed=build.rs");

    std::fs::create_dir_all(out.join("shaders")).unwrap();
    std::fs::create_dir_all(out.join("assets")).unwrap();
    for dir in ["generic", "prepare", "scene", "deferred", "post", "blit"] {
        for path in files(&root.join("shaders").join(dir)) {
            let text = shader(&path, &root.join("shaders/include"), &mut HashSet::new());
            header(&out.join("shaders"), &path, strip(&text).as_bytes(), "char");
        }
    }
    for path in files(&root.join("assets")) {
        let bytes = std::fs::read(&path).unwrap();
        header(&out.join("assets"), &path, &bytes, "unsigned char");
    }
    // What CMake makes of `r3d_config.h.in`.
    let config = std::fs::read_to_string(root.join("src/r3d_config.h.in"))
        .unwrap()
        .replace("@R3D_MAX_SHADER_CODE_LENGTH@", "16384")
        .replace("@R3D_MAX_SHADER_SAMPLERS@", "4")
        .replace("@R3D_ENABLE_TRACELOG@", "1")
        .replace("#cmakedefine R3D_SUPPORT_GLTF", "#define R3D_SUPPORT_GLTF")
        .replace("#cmakedefine R3D_SUPPORT_OBJ", "")
        .replace("#cmakedefine R3D_SUPPORT_FBX", "");
    std::fs::write(out.join("r3d_config.h"), config).unwrap();

    let mut build = cc::Build::new();
    build.std("c11").warnings(false).include(&out);
    for dir in [
        "include",
        "raylib",
        "external/tinycthread",
        "external/cgltf",
        "external/bcdec",
        "external/glad",
    ] {
        build.include(root.join(dir));
    }
    for dir in ["src", "src/common", "src/modules", "src/modules/loader"] {
        for path in files(&root.join(dir)) {
            // In no file list of R3D's own build.
            if path.extension().is_some_and(|e| e == "c") && !path.ends_with("r3d_list.c") {
                build.file(path);
            }
        }
    }
    build.file(root.join("external/cgltf/r3d_cgltf.c"));
    build.file(root.join("external/bcdec/r3d_bcdec.c"));
    build.file("src/shim.c");
    // macOS and older Android have no <threads.h>.
    if os != "linux" {
        build.define("R3D_NO_C11_THREADS", None);
        build.file(root.join("external/tinycthread/tinycthread.c"));
    }
    build.compile("r3d");
}

/// The files directly in `dir`, sorted.
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_file())
        .collect();
    files.sort();
    files
}

/// A shader with its `#include`s put in, each file once.
fn shader(path: &Path, include: &Path, seen: &mut HashSet<PathBuf>) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut out = String::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let Some(name) = line.trim_start().strip_prefix("#include") else {
            out.push_str(line);
            out.push('\n');
            continue;
        };
        let name = name.trim();
        let dir = if name.starts_with('<') {
            include
        } else {
            path.parent().unwrap()
        };
        let name = name[1..].split(['>', '"']).next().unwrap();
        let file = dir.join(name).canonicalize().unwrap_or_else(|e| {
            panic!("{}: #include {name}: {e}", path.display());
        });
        if seen.insert(file.clone()) {
            out.push_str(&shader(&file, include, seen));
        }
    }
    out
}

/// The text without comments, indents and empty lines.
fn strip(text: &str) -> String {
    let mut code = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('/') {
        code.push_str(&rest[..at]);
        rest = &rest[at..];
        if rest.starts_with("//") {
            rest = &rest[rest.find('\n').unwrap_or(rest.len())..];
        } else if rest.starts_with("/*") {
            rest = &rest[rest.find("*/").map_or(rest.len(), |end| end + 2)..];
            code.push(' ');
        } else {
            code.push('/');
            rest = &rest[1..];
        }
    }
    code.push_str(rest);
    code.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .fold(String::new(), |all, line| all + line + "\n")
}

/// Writes `<file name>.h` with the bytes as a C array that ends in a NUL.
fn header(dir: &Path, path: &Path, bytes: &[u8], kind: &str) {
    let file = path.file_name().unwrap().to_str().unwrap();
    let name = file.to_uppercase().replace(['.', '-'], "_");
    let mut out = format!("static const {kind} {name}[] = {{");
    for b in bytes {
        write!(out, "{b},").unwrap();
    }
    write!(out, "0}};\n#define {name}_SIZE {}\n", bytes.len()).unwrap();
    std::fs::write(dir.join(format!("{file}.h")), out).unwrap();
}
