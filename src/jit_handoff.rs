//! The `nekomata` -> `nekomata-jit` hand-off for `run`, `dev` and `check` (ADR 0012).
//!
//! A source project or `.neko` bundle that declares `lua_vm = "luajit"` is
//! handed to `nekomata-jit`, with the same arguments, on platforms that have
//! LuaJIT: the one next to this executable, else the one in this engine
//! version's `*-luajit` runtime template, fetched (SHA-256 verified) the
//! first time a `luajit` game runs. `nekomata-jit` runs the whole
//! session, live reload included. Elsewhere the game runs here on `lua55`.
//! The decision itself is [`crate::lua_vm::handoff`]; this module is the
//! process side. On Unix the hand-off replaces this process (`exec`); on
//! Windows, which has no `exec`, it runs `nekomata-jit` as a child and
//! exits with its exit code. That child ends when this process does, so
//! killing `nekomata` stops the game on both.

#[cfg(windows)]
mod job;

use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::config::declared_lua_vm;
use crate::error::{Error, Result};
use crate::lua_vm::{Handoff, LuaVm, handoff};
use crate::templates::Target;
use crate::vfs::VirtualFs;

/// Hands `game` (a source project or a `.neko` bundle) to `nekomata-jit` if it declares
/// `luajit` and this platform has LuaJIT; otherwise returns so the caller
/// runs it here. The declared VM is [`declared_lua_vm`]'s decision,
/// which [`handoff`] asks for only when it matters.
pub fn maybe_hand_off(game: &Rc<dyn VirtualFs>) -> Result<()> {
    hand_off_declared(|| declared_lua_vm(game))
}

/// [`maybe_hand_off`] for a game whose Lua VM `declared` gives.
pub(crate) fn hand_off_declared(declared: impl FnOnce() -> LuaVm) -> Result<()> {
    let has_luajit = Target::host().is_some_and(Target::has_luajit);
    match handoff(LuaVm::RUNNING, has_luajit, declared) {
        Handoff::Stay => Ok(()),
        Handoff::StayOnLua55 => {
            crate::msg::info!(
                "lua_vm = \"luajit\": no LuaJIT on {}-{}, running on lua55",
                std::env::consts::OS,
                std::env::consts::ARCH
            );
            Ok(())
        }
        Handoff::ToNekomataJit => {
            let exe = std::env::current_exe()
                .map_err(|e| Error::Cli(format!("locating the nekomata executable: {e}")))?;
            let jit_target = Target::host()
                .map(|host| host.for_lua_vm(LuaVm::Luajit))
                .ok_or_else(|| Error::Cli("no LuaJIT runtime for this platform".into()))?;
            let jit = locate_nekomata_jit(&exe, jit_target, || {
                crate::templates::Source::release()?.ensure_cached(jit_target, false)
            })?;
            Err(replace_process(&jit))
        }
    }
}

/// Where the `nekomata-jit` next to `exe` lives, whether or not it
/// exists: the one place that names that sibling (hand-off, export).
pub(crate) fn sibling_nekomata_jit(exe: &Path) -> PathBuf {
    let dir = exe.parent().unwrap_or(Path::new("."));
    dir.join(format!("nekomata-jit{}", std::env::consts::EXE_SUFFIX))
}

/// The `nekomata-jit` to hand a `luajit` game to, in order: the one next
/// to `exe` (`just install`, a dev build); else the one in this engine
/// version's `jit_target` runtime template, which `fetch_template` returns
/// the cached directory of, downloading and verifying it the first time.
/// Never `lua55`: no `nekomata-jit` is an error saying how to get one.
fn locate_nekomata_jit(
    exe: &Path,
    jit_target: Target,
    fetch_template: impl FnOnce() -> Result<PathBuf>,
) -> Result<PathBuf> {
    let sibling = sibling_nekomata_jit(exe);
    if sibling.is_file() {
        return Ok(sibling);
    }
    let from_template =
        fetch_template().and_then(|dir| match crate::templates::locate(&dir, jit_target)? {
            crate::templates::Runtime::Native { exe } => Ok(exe),
            _ => Err(Error::Cli(format!(
                "{} holds no nekomata-jit",
                dir.display()
            ))),
        });
    from_template.map_err(|e| {
        Error::Cli(format!(
            "this game declares lua_vm = \"luajit\", but there's no nekomata-jit \
             next to nekomata ({}) and the {} runtime couldn't be fetched: {e}. \
             From source, `just install` puts nekomata-jit next to nekomata (or \
             `just build-jit` for target/debug); or set lua_vm = \"lua55\"",
            sibling.display(),
            jit_target.as_str()
        ))
    })
}

/// Runs `jit` with this process's arguments in place of this process.
/// Returns only on failure.
#[cfg(unix)]
fn replace_process(jit: &Path) -> Error {
    use std::os::unix::process::CommandExt;
    let err = std::process::Command::new(jit)
        .args(std::env::args_os().skip(1))
        .exec();
    Error::Cli(format!("starting {}: {err}", jit.display()))
}

/// Windows has no `exec`: run `jit` as a child with this process's
/// arguments and exit with its exit code. Killing this process ends the
/// child too. Returns only on failure.
#[cfg(windows)]
fn replace_process(jit: &Path) -> Error {
    let run = || {
        let mut child = std::process::Command::new(jit)
            .args(std::env::args_os().skip(1))
            .spawn()?;
        // Without the tie the game still runs; only a kill would miss it.
        let tie = job::EndsWithUs::tie(&child);
        let status = child.wait()?;
        if let Ok(tie) = tie {
            tie.release();
        }
        Ok::<_, std::io::Error>(status)
    };
    match run() {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(err) => Error::Cli(format!("starting {}: {err}", jit.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JIT_TARGET: Target = Target::LinuxLuajit;

    fn no_fetch() -> Result<PathBuf> {
        panic!("fetched a template although nekomata-jit is next to nekomata")
    }

    #[test]
    fn uses_the_nekomata_jit_next_to_the_running_executable_without_fetching() {
        let dir = tempfile::TempDir::new().unwrap();
        let exe = dir
            .path()
            .join(format!("nekomata{}", std::env::consts::EXE_SUFFIX));
        let jit = dir
            .path()
            .join(format!("nekomata-jit{}", std::env::consts::EXE_SUFFIX));
        std::fs::write(&jit, b"").unwrap();
        assert_eq!(
            locate_nekomata_jit(&exe, JIT_TARGET, no_fetch).unwrap(),
            jit
        );
    }

    #[test]
    fn otherwise_uses_the_luajit_runtime_template() {
        let install = tempfile::TempDir::new().unwrap();
        let exe = install.path().join("nekomata");
        let template = tempfile::TempDir::new().unwrap();
        std::fs::create_dir(template.path().join("nested")).unwrap();
        let jit = template.path().join("nested/nekomata-jit");
        std::fs::write(&jit, b"").unwrap();

        let found =
            locate_nekomata_jit(&exe, JIT_TARGET, || Ok(template.path().to_path_buf())).unwrap();

        assert_eq!(found, jit);
    }

    #[test]
    fn no_nekomata_jit_anywhere_is_a_clear_error() {
        let dir = tempfile::TempDir::new().unwrap();
        let exe = dir.path().join("nekomata");
        let msg = locate_nekomata_jit(&exe, JIT_TARGET, || {
            Err(Error::Cli("downloading x: 404".into()))
        })
        .unwrap_err()
        .to_string();
        assert!(msg.contains("lua_vm = \"luajit\""), "{msg}");
        assert!(msg.contains(&dir.path().display().to_string()), "{msg}");
        assert!(msg.contains("404"), "{msg}");
        assert!(msg.contains("just install"), "{msg}");
        assert!(msg.contains("lua_vm = \"lua55\""), "{msg}");
    }

    #[test]
    fn a_template_without_nekomata_jit_is_an_error() {
        let dir = tempfile::TempDir::new().unwrap();
        let exe = dir.path().join("nekomata");
        let template = tempfile::TempDir::new().unwrap();
        std::fs::write(template.path().join("nekomata"), b"").unwrap();
        let msg = locate_nekomata_jit(&exe, JIT_TARGET, || Ok(template.path().to_path_buf()))
            .unwrap_err()
            .to_string();
        assert!(msg.contains("nekomata-jit"), "{msg}");
    }
}
