//! The export gate for `luajit` games (ADR 0012): a `luajit` game has to
//! run unchanged on `lua55`, which runs it on every target without a
//! LuaJIT build.

use crate::bundle::Bundle;
use crate::lua_vm::LuaVm;
use crate::templates::Target;
use crate::{Error, Result};

/// Refuses a `luajit` game whose `.lua` files don't all compile on Lua 5.5.
///
/// Each file goes through the same [`crate::preprocess::preprocess`] the
/// engine applies before loading and is compiled, never run, under the
/// same chunk name, so the error reads `file:line:` as it would in the
/// game. This catches what `dev`'s lexical check can't: an assignment to
/// a `for` loop variable, and a label repeated in a nested block. A
/// `lua55` game passes untouched: the engine already loads it on Lua 5.5.
///
/// `declared` is `_config().lua_vm` as
/// [`crate::config::Config::read_for_export_declaring`] reads it; a game
/// that names `lua_vm` but whose `main.lua` doesn't compile on Lua 5.5
/// never gets here, since that read already refuses it.
pub fn check(bundle: &Bundle, declared: LuaVm) -> Result<()> {
    if declared == LuaVm::Lua55 {
        return Ok(());
    }
    compile_on_lua55(bundle)
}

/// The informational line export prints for a `target` where a game
/// that declares `declared` runs on `lua55` instead of LuaJIT, or `None`.
pub fn lua55_note(target: Target, declared: LuaVm) -> Option<String> {
    let runs_on_lua55 = !target.has_luajit();
    (declared == LuaVm::Luajit && runs_on_lua55).then(|| {
        format!(
            "{}: this luajit game runs on lua55 there (no LuaJIT build)",
            target.as_str()
        )
    })
}

/// `nekomata-jit` links LuaJIT, not Lua 5.5 (mlua can't link both), so
/// it can't run the gate. Rather than ship a `luajit` game unchecked, it
/// refuses and points at `nekomata`, which is where `export` runs: only
/// `run` and `dev` hand off to `nekomata-jit`.
#[cfg(luajit)]
fn compile_on_lua55(_bundle: &Bundle) -> Result<()> {
    Err(Error::Cli(
        "nekomata-jit can't check a luajit game compiles on Lua 5.5; \
         use `nekomata export` instead"
            .into(),
    ))
}

/// The export targets that run a `luajit` game on `lua55`, for messages:
/// every one without a LuaJIT build ([`Target::has_luajit`]).
#[cfg(not(luajit))]
fn lua55_targets() -> String {
    let names: Vec<&str> = Target::ALL
        .into_iter()
        .chain([Target::Android])
        .filter(|t| !t.has_luajit())
        .map(Target::as_str)
        .collect();
    match names.split_last() {
        Some((last, [])) => last.to_string(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

#[cfg(not(luajit))]
fn compile_on_lua55(bundle: &Bundle) -> Result<()> {
    use crate::assets::file_chunk_name;
    use crate::preprocess::preprocess;

    let lua = mlua::Lua::new();
    let mut names: Vec<&str> = bundle.names().filter(|n| n.ends_with(".lua")).collect();
    names.sort_unstable();
    let refuse = |e: &dyn std::fmt::Display| {
        Error::Cli(format!(
            "this luajit game doesn't compile on Lua 5.5, which runs it on {}: {e}",
            lua55_targets()
        ))
    };
    for name in names {
        // Prepared as the luajit game it is, so the dialect check runs too.
        let prepared = preprocess(bundle.get(name).unwrap_or_default(), LuaVm::Luajit)
            .map_err(|e| refuse(&format!("{name}:{}: {}", e.line, e.message)))?;
        if let Err(e) = lua
            .load(prepared.as_slice())
            .set_name(file_chunk_name(name))
            .into_function()
        {
            return Err(refuse(&e));
        }
    }
    Ok(())
}

#[cfg(test)]
mod note_tests {
    use super::*;

    #[test]
    fn a_luajit_game_gets_a_note_for_each_target_without_luajit() {
        for (target, name) in [
            (Target::Wasm, "web"),
            (Target::Macos, "macos"),
            (Target::Android, "android"),
            (Target::LinuxAarch64, "linux-aarch64"),
        ] {
            let note = lua55_note(target, LuaVm::Luajit).expect("a note");
            assert!(note.contains(name) && note.contains("lua55"), "{note}");
        }
    }

    #[test]
    fn a_luajit_game_gets_no_note_where_it_runs_on_luajit() {
        for target in [Target::Linux, Target::Windows] {
            assert_eq!(lua55_note(target, LuaVm::Luajit), None);
        }
    }

    #[test]
    fn a_lua55_game_never_gets_a_note() {
        for target in Target::ALL.into_iter().chain([Target::Android]) {
            assert_eq!(lua55_note(target, LuaVm::Lua55), None);
        }
    }
}

#[cfg(all(test, not(luajit)))]
mod tests {
    use super::*;

    fn game(files: &[(&str, &str)]) -> Bundle {
        let mut bundle = Bundle::new();
        for (name, src) in files {
            bundle.insert(*name, src.as_bytes().to_vec());
        }
        bundle
    }

    #[test]
    fn refuses_a_luajit_game_that_assigns_to_a_for_loop_variable() {
        let bundle = game(&[
            ("main.lua", "function _init() end\n"),
            (
                "world/tiles.lua",
                "local t = {}\nfor i = 1, 3 do\n  i = i + 1\nend\nreturn t\n",
            ),
        ]);
        let err = check(&bundle, LuaVm::Luajit).unwrap_err().to_string();
        assert!(err.contains("world/tiles.lua:3:"), "{err}");
    }

    #[test]
    fn the_refusal_names_every_target_that_runs_the_game_on_lua55() {
        let bundle = game(&[("main.lua", "local x = 0b1\n")]);
        let err = check(&bundle, LuaVm::Luajit).unwrap_err().to_string();
        for target in ["web", "macos", "linux-aarch64", "android"] {
            assert!(err.contains(target), "{target}: {err}");
        }
        assert!(!err.contains("windows"), "{err}");
    }

    #[test]
    fn refuses_a_luajit_game_that_repeats_a_label_in_a_nested_block() {
        let bundle = game(&[(
            "main.lua",
            "for _ = 1, 2 do\n  goto skip\n  ::skip::\n  do\n    ::skip::\n  end\nend\n",
        )]);
        let err = check(&bundle, LuaVm::Luajit).unwrap_err().to_string();
        assert!(err.contains("main.lua:5:"), "{err}");
    }

    #[test]
    fn refuses_a_luajit_game_that_fails_the_dialect_check() {
        let bundle = game(&[
            ("main.lua", "function _init() end\n"),
            ("bits.lua", "local a = 1\nlocal b = 0b101\nreturn a + b\n"),
        ]);
        let err = check(&bundle, LuaVm::Luajit).unwrap_err().to_string();
        assert!(err.contains("bits.lua:2:"), "{err}");
        assert!(err.contains("binary literal"), "{err}");
    }

    #[test]
    fn exports_the_same_game_declared_lua55() {
        let bundle = game(&[("main.lua", "for i = 1, 3 do\n  i = i + 1\nend\n")]);
        assert!(check(&bundle, LuaVm::Lua55).is_ok());
    }

    #[test]
    fn compiles_after_the_engine_preprocessing() {
        // Compound assignment and a shebang line are the engine's
        // dialect, not Lua 5.5's: the gate must see what the engine loads.
        let bundle = game(&[("main.lua", "#!/usr/bin/env nekomata\nlocal x = 1\nx += 2\n")]);
        assert!(check(&bundle, LuaVm::Luajit).is_ok());
    }

    #[test]
    fn only_compiles_lua_files() {
        let bundle = game(&[("main.lua", "return 1\n"), ("data/notes.txt", "x = = 1")]);
        assert!(check(&bundle, LuaVm::Luajit).is_ok());
    }

    #[test]
    fn never_runs_the_game() {
        let bundle = game(&[("main.lua", "error('ran')\n")]);
        assert!(check(&bundle, LuaVm::Luajit).is_ok());
    }
}

#[cfg(all(test, luajit))]
mod jit_tests {
    use super::*;

    fn game(src: &str) -> Bundle {
        let mut bundle = Bundle::new();
        bundle.insert("main.lua", src.as_bytes().to_vec());
        bundle
    }

    #[test]
    fn nekomata_jit_refuses_to_export_a_luajit_game_and_names_nekomata() {
        let err = check(&game("return 1\n"), LuaVm::Luajit)
            .unwrap_err()
            .to_string();
        assert!(err.contains("nekomata export"), "{err}");
    }

    #[test]
    fn nekomata_jit_exports_a_lua55_game() {
        assert!(check(&game("return 1\n"), LuaVm::Lua55).is_ok());
    }
}
