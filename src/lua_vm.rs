//! The **Lua VM** a game declares (`_config().lua_vm`) and the one this
//! engine binary links (ADR 0012).
//!
//! The declared VM travels as a [`LuaVm`] from [`crate::config::Config`]
//! to whatever needs it (environment setup, the dev dialect check, the
//! export gate, template selection). [`handoff`] decides whether
//! `nekomata run`/`dev` should hand the game to `nekomata-jit`.

/// A Lua VM: `lua55` (the default) or `luajit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LuaVm {
    /// Lua 5.5, the default and the only VM on every platform except
    /// Linux x64 and Windows x64.
    #[default]
    Lua55,
    /// LuaJIT 2.1, opted into with `lua_vm = "luajit"`. Runs on LuaJIT
    /// where the platform has it, on `lua55` everywhere else.
    Luajit,
}

impl LuaVm {
    /// The Lua VM this binary links: `nekomata` is `lua55`,
    /// `nekomata-jit` is `luajit`.
    #[cfg(desktop)]
    pub const RUNNING: Self = if cfg!(luajit) {
        Self::Luajit
    } else {
        Self::Lua55
    };

    /// The VM a `_config().lua_vm` value names, or `None` if it names none.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "lua55" => Some(Self::Lua55),
            "luajit" => Some(Self::Luajit),
            _ => None,
        }
    }

    /// The `_config().lua_vm` value that names this VM.
    pub fn name(self) -> &'static str {
        match self {
            Self::Lua55 => "lua55",
            Self::Luajit => "luajit",
        }
    }
}

/// What `nekomata run`/`dev` does with a source project, given the Lua VM
/// it declares. See [`handoff`].
#[cfg(desktop)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handoff {
    /// Run the game in this process.
    Stay,
    /// Replace this process with `nekomata-jit` (see `crate::jit_handoff`),
    /// passing the same arguments. It runs the whole session.
    ToNekomataJit,
    /// The game declares `luajit` but this platform has no LuaJIT build:
    /// run it here on `lua55` (and say so once).
    StayOnLua55,
}

/// Decides the hand-off for a binary that links `running`, on a platform
/// that has LuaJIT or not ([`crate::templates::Target::has_luajit`] of the
/// host), for a game that declares `declared()`. Only `nekomata`
/// (`lua55`) ever hands off; `nekomata-jit` runs whatever it's given, so
/// it never calls `declared`, which runs the game's `main.lua`.
#[cfg(desktop)]
pub fn handoff(running: LuaVm, has_luajit: bool, declared: impl FnOnce() -> LuaVm) -> Handoff {
    if running == LuaVm::Luajit {
        return Handoff::Stay;
    }
    match declared() {
        LuaVm::Luajit if has_luajit => Handoff::ToNekomataJit,
        LuaVm::Luajit => Handoff::StayOnLua55,
        LuaVm::Lua55 => Handoff::Stay,
    }
}

#[cfg(all(test, desktop))]
mod tests {
    use super::*;

    #[test]
    fn a_luajit_game_on_lua55_hands_off_where_the_platform_has_luajit() {
        assert_eq!(
            handoff(LuaVm::Lua55, true, || LuaVm::Luajit),
            Handoff::ToNekomataJit
        );
    }

    #[test]
    fn a_luajit_game_runs_on_lua55_where_the_platform_has_no_luajit() {
        assert_eq!(
            handoff(LuaVm::Lua55, false, || LuaVm::Luajit),
            Handoff::StayOnLua55
        );
    }

    /// `nekomata-jit` runs whatever it's given, so it doesn't pay for
    /// reading `_config()` to find out.
    #[test]
    fn nekomata_jit_never_hands_off_or_reads_the_declaration() {
        assert_eq!(
            handoff(LuaVm::Luajit, true, || panic!("read the declared VM")),
            Handoff::Stay
        );
    }

    #[test]
    fn a_lua55_game_stays() {
        for has_luajit in [true, false] {
            assert_eq!(
                handoff(LuaVm::Lua55, has_luajit, || LuaVm::Lua55),
                Handoff::Stay
            );
        }
    }
}
