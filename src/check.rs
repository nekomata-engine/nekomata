//! `nekomata check`: runs a **game** without a window for a fixed number
//! of frames and fails on its first script error, so an agent that can't
//! see the window can tell the game runs.
//!
//! A **check** builds the game in dev mode on a headless engine link,
//! which runs `_config` and `_init`, then steps `frames` frames at a fixed
//! 1/60 s: the game's clock and effects advance as in a session,
//! `_update` runs, then `_draw` runs against stand-ins for the drawing
//! functions that check their arguments and draw nothing. No button is
//! ever pressed.
//!
//! With `--report <file>`, a check also writes how it went to that file as
//! JSON ([`report_json`]), for a program that marks the error in the code.
//! A file of its own keeps it apart from what the game prints. It appears
//! whole once the check is over, so a check that was killed, or a game
//! that ended the process itself, leaves none.
use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use mlua::prelude::*;

use crate::api::draw_fns::{PIXEL_READS, StandIns};
use crate::config::Config;
use crate::game::{EngineLink, Game};
use crate::lua_vm::LuaVm;
use crate::script_error::ScriptError;
use crate::vfs::VirtualFs;

/// The fixed frame time a check steps the game by.
const DT: f32 = 1.0 / 60.0;

/// How a check that found no error ended.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    /// Every frame ran.
    Ran { frames: u32 },
    /// The game called `neko.quit()`: during `_init` (frame 0), or in
    /// `frame`, whose `_draw` still ran, as in a session.
    Quit { frame: u32 },
}

/// Why a check failed.
#[derive(Debug)]
enum Failure {
    /// A script error, named by the phase it came from
    /// (`_init: main.lua:3: ...`), in `frame`: 0 for the initial load,
    /// `_config` and `_init`. It was already printed as it happened.
    Script {
        #[cfg_attr(
            not(test),
            expect(
                dead_code,
                reason = "the CLI prints it as it happens; tests read it here"
            )
        )]
        error: String,
        /// The first error, in parts. A hang has no place.
        parts: ScriptError,
        frame: u32,
    },
    /// The project couldn't be built at all.
    Build(crate::Error),
}

/// How long one phase of a check may run before it fails as a hang.
const DEADLINE: Duration = Duration::from_secs(10);

/// How many Lua instructions run between looks at the deadline.
const DEADLINE_EVERY: u32 = 10_000;

/// `nekomata check [path] [--frames N] [--report FILE]`: checks the game
/// at `path_arg` and says how it went, in `report` too when there is one.
/// A script error fails it, after the error itself was printed.
pub(crate) fn run(path_arg: &str, frames: u32, report: Option<&Path>) -> crate::Result<()> {
    if let Some(file) = report {
        // Before anything can end the check early: an earlier check's
        // report must not pass for this one's.
        match std::fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(report_error(file, &e));
            }
            _ => {}
        }
    }
    let result = open_and_check(path_arg, frames);
    if let Some(file) = report {
        write_report(file, &report_json(&result)).map_err(|e| report_error(file, &e))?;
    }
    match result {
        Ok(outcome) => {
            crate::msg::info!("{}", outcome_line(&outcome));
            Ok(())
        }
        Err(Failure::Build(e)) => Err(e),
        Err(Failure::Script { frame, .. }) => Err(crate::Error::Cli(failure_line(frame))),
    }
}

/// Checks the game at `path_arg` for `frames` frames. A `luajit` game goes
/// on in `nekomata-jit`, which gets the same arguments and writes the
/// report.
fn open_and_check(path_arg: &str, frames: u32) -> Result<Outcome, Failure> {
    let vfs = crate::open_game(path_arg, true).map_err(Failure::Build)?;
    let lua_vm = declared_lua_vm(&vfs, DEADLINE)?;
    crate::jit_handoff::hand_off_declared(|| lua_vm).map_err(Failure::Build)?;
    // After the hand-off, so the `nekomata` that waits for its
    // `nekomata-jit` on Windows doesn't keep the turn from it.
    let turn = Turn::take();
    check_on(&turn, &vfs, lua_vm, frames, DEADLINE)
}

/// A check's turn: no other check runs while it lasts, whichever process
/// started it. Every check has the same save, and each one empties it. The
/// system lets go of the lock when a check is killed. It holds no file
/// where that can't be locked, such as a home folder that can't be written:
/// the check runs all the same, but can overlap another.
struct Turn {
    _lock: Option<std::fs::File>,
}

impl Turn {
    /// Waits until no other check runs.
    fn take() -> Self {
        Self { _lock: lock_save() }
    }
}

fn lock_save() -> Option<std::fs::File> {
    let dir = crate::save::save_dir(&save_id()).ok()?;
    std::fs::create_dir_all(&dir).ok()?;
    let file = std::fs::File::create(dir.join("check.lock")).ok()?;
    file.lock().ok()?;
    Some(file)
}

/// How a check went, for another program: `status` is
///
/// - `ok`: it found no error;
/// - `script_error`: with the `phase` (`load`, `_config`, `_init`,
///   `_update` or `_draw`), the `message`, and the `file` and `line`,
///   both null when the error has none, as a hang;
/// - `not_run`: the game couldn't be checked at all, with a `message`.
fn report_json(result: &Result<Outcome, Failure>) -> serde_json::Value {
    match result {
        Ok(_) => serde_json::json!({ "status": "ok" }),
        Err(Failure::Script { parts, .. }) => serde_json::json!({
            "status": "script_error",
            "phase": parts.phase,
            "message": parts.message,
            "file": parts.place.as_ref().map(|p| p.file.to_string_lossy()),
            "line": parts.place.as_ref().map(|p| p.line),
        }),
        Err(Failure::Build(e)) => serde_json::json!({
            "status": "not_run",
            "message": e.to_string(),
        }),
    }
}

/// Writes `report` to `file` in one step, so a reader finds all of it or
/// no file.
fn write_report(file: &Path, report: &serde_json::Value) -> std::io::Result<()> {
    let dir = match file.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    };
    let mut whole = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut whole, report)?;
    whole.persist(file)?;
    Ok(())
}

fn report_error(file: &Path, e: &std::io::Error) -> crate::Error {
    crate::Error::Cli(format!("writing the report {}: {e}", file.display()))
}

/// The line a passing check ends on.
fn outcome_line(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Ran { frames } => format!("ok: _config, _init, {frames} frames"),
        Outcome::Quit { frame: 0 } => "ok: quit in _init".into(),
        Outcome::Quit { frame } => format!("ok: quit at frame {frame}"),
    }
}

/// The line a failed check ends on, after the error itself.
fn failure_line(frame: u32) -> String {
    match frame {
        0 => "check failed before the first frame".into(),
        n => format!("check failed at frame {n}"),
    }
}

/// The **Lua VM** the game in `vfs` declares, failing as a hang when
/// reading it, which runs the main script and `_config`, takes longer
/// than `within`. Any other failure to read it reads `lua55`, and the
/// check that follows shows the real error.
fn declared_lua_vm(vfs: &Rc<dyn VirtualFs>, within: Duration) -> Result<LuaVm, Failure> {
    let deadline = Deadline::new(within);
    let read = crate::config::declared_lua_vm_with(vfs, |lua| arm_deadline(lua, deadline.clone()));
    match read {
        Ok(lua_vm) => Ok(lua_vm),
        Err(e) if e.error.to_string().contains(&deadline.message()) => {
            let error = format!("{}: {}", e.phase, deadline.message());
            crate::msg::err!("{error}");
            Err(Failure::Script {
                parts: ScriptError::parse(&error, &[], |_| None),
                error,
                frame: 0,
            })
        }
        Err(_) => Ok(LuaVm::Lua55),
    }
}

/// Checks the game `vfs` holds, which declares `lua_vm`, for `frames`
/// frames, failing as a hang when a phase runs past `deadline`. It empties
/// the checks' save, so it needs a `Turn`.
fn check_on(
    _turn: &Turn,
    vfs: &Rc<dyn VirtualFs>,
    lua_vm: LuaVm,
    frames: u32,
    deadline: Duration,
) -> Result<Outcome, Failure> {
    let deadline = Deadline::new(deadline);
    let mut game = Game::build_with(vfs, true, lua_vm, headless_link, |lua| {
        arm_deadline(lua, deadline.clone())
    })
    .map_err(Failure::Build)?;
    fail_on_error(&game, 0, &deadline)?;
    if quit_requested(&game) {
        return Ok(Outcome::Quit { frame: 0 });
    }
    let stand_ins = StandIns::new(game.frame().lua).map_err(engine_error)?;
    let mut elapsed = 0.0;
    for n in 1..=frames {
        elapsed += f64::from(DT);
        game.set_elapsed(elapsed);
        let update_dt = game.advance_effects(DT);
        let frame = game.frame();
        if let (Some(update), Some(dt)) = (frame.callbacks.update.as_ref(), update_dt) {
            deadline.restart();
            let result = with_fns(frame.lua, stand_ins.fns(Some(PIXEL_READS)), || {
                update.call::<()>(dt)
            });
            crate::api::record_err(frame.last_error, "_update", result);
        }
        fail_on_error(&game, n, &deadline)?;
        let frame = game.frame();
        if let Some(draw) = frame.callbacks.draw.as_ref() {
            stand_ins.reset_camera();
            deadline.restart();
            let result = with_fns(frame.lua, stand_ins.fns(None), || draw.call::<()>(DT));
            crate::api::record_err(frame.last_error, "_draw", result);
        }
        fail_on_error(&game, n, &deadline)?;
        if quit_requested(&game) {
            return Ok(Outcome::Quit { frame: n });
        }
    }
    Ok(Outcome::Ran { frames })
}

/// Runs `body` with `fns` set on `gfx`, then puts back what `gfx` held
/// before, as the session's per-frame bindings go away after their
/// frame.
fn with_fns<'a>(
    lua: &Lua,
    fns: impl Iterator<Item = &'a (&'static str, LuaFunction)>,
    body: impl FnOnce() -> LuaResult<()>,
) -> LuaResult<()> {
    let gfx: LuaTable = lua.globals().get("gfx")?;
    let mut before = Vec::new();
    for (name, f) in fns {
        before.push((*name, gfx.get::<LuaValue>(*name)?));
        gfx.set(*name, f)?;
    }
    let result = body();
    for (name, value) in before {
        gfx.set(name, value)?;
    }
    result
}

/// An engine-side Lua error setting up the check, not the game's.
fn engine_error(e: LuaError) -> Failure {
    Failure::Build(crate::Error::Cli(format!("setting up the check: {e}")))
}

/// How long each phase of a check may run: the build (initial load,
/// `_config` and `_init`), then each `_update` and each `_draw`. Past it,
/// the game fails as a hang.
struct Deadline {
    within: Duration,
    at: Cell<Instant>,
}

impl Deadline {
    fn new(within: Duration) -> Rc<Self> {
        Rc::new(Self {
            within,
            at: Cell::new(Instant::now() + within),
        })
    }

    /// Starts the next phase's time.
    fn restart(&self) {
        self.at.set(Instant::now() + self.within);
    }

    fn passed(&self) -> bool {
        Instant::now() >= self.at.get()
    }

    fn message(&self) -> String {
        format!("check timed out after {} s", self.within.as_secs_f64())
    }
}

/// Makes Lua code still running once `deadline` passes raise `check timed
/// out after <within> s`, so a game stuck in a loop fails the check
/// instead of hanging it. From then on every instruction of the game's
/// raises it, so a `pcall` round the stuck code can't swallow it: the
/// first instruction back outside the `pcall` raises again. The engine's
/// own chunks still run, so the build can finish and report the error. The
/// hook is the global one, which the game's coroutines get too.
#[cfg(not(luajit))]
fn arm_deadline(lua: &Lua, deadline: Rc<Deadline>) -> LuaResult<()> {
    lua.set_global_hook(
        LuaHookTriggers::new().every_nth_instruction(DEADLINE_EVERY),
        move |lua, _| {
            if !deadline.passed() {
                return Ok(LuaVmState::Continue);
            }
            let message = deadline.message();
            let raise = message.clone();
            lua.set_global_hook(
                LuaHookTriggers::new().every_nth_instruction(1),
                move |_, debug| {
                    if is_engine_chunk(debug.source().source.as_deref().unwrap_or("")) {
                        Ok(LuaVmState::Continue)
                    } else {
                        Err(LuaError::runtime(&raise))
                    }
                },
            )?;
            Err(LuaError::runtime(message))
        },
    )
}

/// `arm_deadline` on LuaJIT. The hook is a Lua function: an error a Rust
/// hook returns ends the whole process there, because LuaJIT can't unwind
/// the Rust frames of a binary built with `panic = "abort"`. LuaJIT also
/// calls no hooks from compiled code, so its compiler is turned off: a
/// check is about errors, not speed.
#[cfg(luajit)]
fn arm_deadline(lua: &Lua, deadline: Rc<Deadline>) -> LuaResult<()> {
    const HOOK: &str = r#"
jit.off()
local passed, is_engine_chunk, message, every = ...
local sethook, getinfo, error = debug.sethook, debug.getinfo, error
local function raise()
  if not is_engine_chunk(getinfo(2, "S").source) then
    error(message, 0)
  end
end
sethook(function()
  if passed() then
    sethook(raise, "", 1)
    error(message, 0)
  end
end, "", every)
"#;
    let message = deadline.message();
    let passed = lua.create_function(move |_, ()| Ok(deadline.passed()))?;
    let is_engine_chunk =
        lua.create_function(|_, source: LuaString| Ok(is_engine_chunk(&source.to_string_lossy())))?;
    lua.load(HOOK).set_name("=nekomata/deadline.lua").call((
        passed,
        is_engine_chunk,
        message,
        DEADLINE_EVERY,
    ))
}

/// Whether `source` (a chunk name) is one of the engine's own: the Lua
/// shipped in `runtime/` and the validators `wrap` builds, all named
/// `nekomata/...`.
fn is_engine_chunk(source: &str) -> bool {
    source
        .trim_start_matches(['=', '@'])
        .starts_with("nekomata/")
}

/// Whether the game called `neko.quit()`.
fn quit_requested(game: &Game) -> bool {
    game.link().quit_requested.get()
}

/// The game's error so far, as a failure in `frame`.
fn fail_on_error(game: &Game, frame: u32, deadline: &Deadline) -> Result<(), Failure> {
    let (Some(error), Some(mut parts)) = (game.last_error(), game.first_error()) else {
        return Ok(());
    };
    // The line a hang was stopped at isn't what is wrong with the game.
    if parts.message.contains(&deadline.message()) {
        parts.place = None;
    }
    Err(Failure::Script {
        error: error.to_string(),
        parts,
        frame,
    })
}

/// The engine link a check builds the game on: no window, no audio
/// device, input with nothing held, and a save of the check's own,
/// emptied first, so every check starts as a fresh install would and
/// none touches the developer's save.
fn headless_link(_config: &Config) -> crate::Result<EngineLink> {
    let id = save_id();
    crate::save::clear_save(&id)
        .map_err(|e| crate::Error::Cli(format!("clearing the check's save: {e}")))?;
    let link = EngineLink::headless(id);
    link.input.state.set(crate::input::InputState::idle());
    Ok(link)
}

/// The game id every check saves under.
fn save_id() -> crate::game_id::GameId {
    crate::game_id::GameId::resolve(Some("com.nekomata.check"), None, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(vfs: &Rc<dyn VirtualFs>, frames: u32) -> Result<Outcome, Failure> {
        check_within(vfs, frames, DEADLINE)
    }

    fn check_within(
        vfs: &Rc<dyn VirtualFs>,
        frames: u32,
        deadline: Duration,
    ) -> Result<Outcome, Failure> {
        check_in(&Turn::take(), vfs, frames, deadline)
    }

    fn check_in(
        turn: &Turn,
        vfs: &Rc<dyn VirtualFs>,
        frames: u32,
        deadline: Duration,
    ) -> Result<Outcome, Failure> {
        let lua_vm = declared_lua_vm(vfs, deadline)?;
        check_on(turn, vfs, lua_vm, frames, deadline)
    }

    fn project(main: &str) -> Rc<dyn VirtualFs> {
        let mut bundle = crate::bundle::Bundle::new();
        bundle.insert("main.lua", main.as_bytes().to_vec());
        Rc::new(crate::vfs::BundleBacked::new(bundle))
    }

    fn script_error(result: Result<Outcome, Failure>) -> String {
        match result {
            Err(Failure::Script { error, .. }) => error,
            other => panic!("expected a script error, got {other:?}"),
        }
    }

    #[test]
    fn a_clean_game_runs_every_frame() {
        let vfs = project(
            "function _init() State = { n = 0 } end\n\
             function _update(dt) State.n = State.n + 1 end\n\
             function _draw(dt) end\n",
        );
        assert_eq!(check(&vfs, 60).unwrap(), Outcome::Ran { frames: 60 });
    }

    #[test]
    fn an_error_in_each_phase_fails_the_check_naming_the_phase() {
        for (phase, main) in [
            ("_init", "function _init() error('boom') end"),
            ("_update", "function _update() error('boom') end"),
            ("_draw", "function _draw() error('boom') end"),
        ] {
            let err = script_error(check(&project(main), 60));
            assert!(err.starts_with(&format!("{phase}: ")), "{phase}: {err}");
            assert!(err.contains("main.lua:1: boom"), "{phase}: {err}");
        }
    }

    #[test]
    fn draw_calls_run_and_draw_nothing() {
        let vfs = project(
            "function _draw()\n\
             \x20 gfx.clear(gfx.COLOR_BLACK)\n\
             \x20 gfx.camera(10, 5)\n\
             \x20 gfx.spr(1, 10, 10)\n\
             \x20 gfx.rect_fill(0, 0, 4, 4, gfx.COLOR_RED)\n\
             \x20 gfx.text('hi', 2, 2, gfx.COLOR_WHITE)\n\
             \x20 gfx.img('missing', 0, 0)\n\
             \x20 gfx.camera()\n\
             \x20 assert(gfx.get_px(1, 1) == nil)\n\
             end\n",
        );
        assert_eq!(check(&vfs, 3).unwrap(), Outcome::Ran { frames: 3 });
    }

    #[test]
    fn a_bad_argument_to_a_draw_call_fails_the_check() {
        let vfs = project("function _draw()\n  gfx.spr('hero', 10, 10)\nend\n");
        let err = script_error(check(&vfs, 1));
        assert!(err.starts_with("_draw: "), "{err}");
        assert!(err.contains("gfx.spr"), "{err}");
        assert!(err.contains("main.lua:2"), "{err}");
    }

    #[test]
    fn input_reads_as_nothing_held_and_names_the_default_keys() {
        let vfs = project(
            "function _update()\n\
             \x20 assert(not input.held(input.BTN1))\n\
             \x20 assert(input.mapping_for(input.BTN1) == 'J', input.mapping_for(input.BTN1))\n\
             end\n",
        );
        assert_eq!(check(&vfs, 1).unwrap(), Outcome::Ran { frames: 1 });
    }

    #[test]
    fn update_reads_pixels_from_an_empty_screen() {
        let vfs = project(
            "function _update()\n\
             \x20 assert(gfx.get_px(1, 1) == nil)\n\
             \x20 assert(gfx.get_spr_px(1, 0, 0) == nil)\n\
             end\n",
        );
        assert_eq!(check(&vfs, 2).unwrap(), Outcome::Ran { frames: 2 });
    }

    #[test]
    fn the_games_clock_and_effects_advance_as_in_a_session() {
        // 10 frames: elapsed counts all of them; a 4-frame hitstop from
        // frame 2 skips _update on frames 3..=6 (the hitstop decays by
        // the frame's dt before _update), and slow-mo halves dt.
        let vfs = project(
            "function _init() Updates = 0; Draws = 0 end\n\
             function _update(dt)\n\
             \x20 Updates = Updates + 1\n\
             \x20 if Updates == 2 then effect.hitstop(4/60 + 0.001) end\n\
             \x20 if Updates == 4 then effect.slow_mo(10, 0.5) end\n\
             \x20 if Updates == 5 then assert(math.abs(dt - 0.5/60) < 1e-6, dt) end\n\
             end\n\
             function _draw()\n\
             \x20 Draws = Draws + 1\n\
             \x20 assert(math.abs(neko.elapsed - Draws/60) < 1e-6, neko.elapsed)\n\
             \x20 if Draws == 10 then assert(Updates == 6, Updates) end\n\
             end\n",
        );
        assert_eq!(check(&vfs, 10).unwrap(), Outcome::Ran { frames: 10 });
    }

    #[test]
    fn quitting_ends_the_check_early_without_failing_it() {
        let vfs = project(
            "function _init() N = 0 end\n\
             function _update() N = N + 1; if N == 23 then neko.quit() end end\n\
             function _draw() assert(N <= 23) end\n",
        );
        assert_eq!(check(&vfs, 60).unwrap(), Outcome::Quit { frame: 23 });
        let vfs =
            project("function _init() neko.quit() end\nfunction _update() error('ran') end\n");
        assert_eq!(check(&vfs, 60).unwrap(), Outcome::Quit { frame: 0 });
    }

    #[test]
    fn the_deadline_is_per_callback_so_a_long_check_of_a_slow_game_passes() {
        // Each `_update` takes ~20 ms; 20 frames take longer than the
        // 200 ms deadline, but no one callback does.
        let vfs = project(
            "function _update()\n\
             \x20 local t = os.clock()\n\
             \x20 while os.clock() - t < 0.02 do end\n\
             end\n",
        );
        let outcome = check_within(&vfs, 20, Duration::from_millis(200));
        assert_eq!(outcome.unwrap(), Outcome::Ran { frames: 20 });
    }

    #[test]
    fn a_game_that_hangs_fails_once_the_deadline_passes() {
        for (phase, main) in [
            ("initial load", "while true do end"),
            ("_init", "function _init() while true do end end"),
            (
                "_update",
                "function _update() local n = 0; while true do n = n + 1 end end",
            ),
            (
                "_draw",
                "function _draw() repeat gfx.clear(0) until false end",
            ),
            (
                "_update",
                "function _update() while true do pcall(function() while true do end end) end end",
            ),
            // Naming `lua_vm` runs the main script once more, to read it.
            (
                "initial load",
                "function _config() return { lua_vm = 'lua55' } end\nwhile true do end",
            ),
            (
                "_config",
                "function _config() while true do end return { lua_vm = 'lua55' } end",
            ),
            (
                "_init",
                "function _init() coroutine.wrap(function() while true do end end)() end",
            ),
            (
                "_init",
                "function _init()\n\
                 \x20 while true do\n\
                 \x20   pcall(coroutine.wrap(function() while true do end end))\n\
                 \x20 end\n\
                 end",
            ),
        ] {
            // Taken first, so the wait for it doesn't count.
            let turn = Turn::take();
            let started = std::time::Instant::now();
            let within = Duration::from_millis(200);
            let err = script_error(check_in(&turn, &project(main), 60, within));
            assert!(err.starts_with(&format!("{phase}: ")), "{phase}: {err}");
            assert!(
                err.contains("check timed out after 0.2 s"),
                "{phase}: {err}"
            );
            assert!(started.elapsed() < Duration::from_secs(5), "{phase}");
        }
    }

    #[test]
    fn every_check_starts_without_a_save_and_keeps_off_the_games_own() {
        let main = "function _config() return { game_id = 'com.nekomata.check-test-game' } end\n\
                    function _init()\n\
                    \x20 assert(neko.load() == nil, 'a save survived')\n\
                    \x20 neko.save({ runs = 1 })\n\
                    end\n";
        let own = crate::game_id::GameId::resolve(Some("com.nekomata.check-test-game"), None, None);
        crate::save::clear_save(&own).unwrap();
        for _ in 0..2 {
            assert_eq!(
                check(&project(main), 1).unwrap(),
                Outcome::Ran { frames: 1 }
            );
        }
        assert_eq!(crate::save::read_save(&own).unwrap(), None);
    }

    /// Every game in `examples/`: each `.lua` file there, and each
    /// folder with a `main.lua`.
    fn examples() -> Vec<std::path::PathBuf> {
        let mut games: Vec<_> = std::fs::read_dir("examples")
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter_map(|p| {
                if p.extension().is_some_and(|e| e == "lua") {
                    Some(p)
                } else {
                    Some(p.join("main.lua")).filter(|m| m.is_file())
                }
            })
            .collect();
        games.sort();
        games
    }

    #[test]
    fn every_example_passes_the_check() {
        let _audio = crate::audio_engine::lock_engine_for_test();
        let games = examples();
        assert!(games.len() > 40, "{games:?}");
        let failed: Vec<String> = games
            .iter()
            .filter_map(|main| {
                let vfs: Rc<dyn VirtualFs> = Rc::new(crate::vfs::FsBacked::from_script_path(main));
                // `nekomata` runs a `lua55` game itself: only a `luajit`
                // game ever reaches `nekomata-jit` (ADR 0012).
                if LuaVm::RUNNING == LuaVm::Luajit
                    && crate::config::declared_lua_vm(&vfs) == LuaVm::Lua55
                {
                    return None;
                }
                match check(&vfs, 60) {
                    Ok(_) => None,
                    Err(Failure::Script { error, frame, .. }) => {
                        Some(format!("{}: frame {frame}: {error}", main.display()))
                    }
                    Err(Failure::Build(e)) => Some(format!("{}: {e}", main.display())),
                }
            })
            .collect();
        assert!(failed.is_empty(), "{failed:#?}");
    }

    #[test]
    fn an_error_in_a_later_frame_fails_the_check() {
        let vfs = project(
            "function _init() N = 0 end\n\
             function _update() N = N + 1; if N == 30 then error('late') end end\n",
        );
        assert!(script_error(check(&vfs, 60)).contains("late"));
        assert_eq!(check(&vfs, 29).unwrap(), Outcome::Ran { frames: 29 });
    }

    // ---- the report ----

    use serde_json::{Value, json};

    /// What a check of `vfs` reports, for another program to read.
    fn report(vfs: &Rc<dyn VirtualFs>) -> Value {
        report_json(&check_within(vfs, 60, Duration::from_millis(500)))
    }

    /// A project on disk under `dir`, with `files` in it.
    fn project_in(dir: &std::path::Path, files: &[(&str, &str)]) -> Rc<dyn VirtualFs> {
        for (name, source) in files {
            let path = dir.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, source).unwrap();
        }
        Rc::new(crate::vfs::FsBacked::from_script_path(
            &dir.join("main.lua"),
        ))
    }

    /// `dir`'s file `name` as a report names it.
    fn path_in(dir: &std::path::Path, name: &str) -> String {
        let path = name.split('/').fold(dir.to_path_buf(), |p, s| p.join(s));
        path.to_str().unwrap().to_string()
    }

    #[test]
    fn a_report_gives_the_phase_message_file_and_line_of_an_error() {
        for (phase, main) in [
            ("load", "\nerror('boom')"),
            ("_config", "\nfunction _config() error('boom') end"),
            ("_init", "\nfunction _init() error('boom') end"),
            ("_update", "\nfunction _update() error('boom') end"),
            ("_draw", "\nfunction _draw() error('boom') end"),
        ] {
            let dir = tempfile::TempDir::new().unwrap();
            assert_eq!(
                report(&project_in(dir.path(), &[("main.lua", main)])),
                json!({
                    "status": "script_error",
                    "phase": phase,
                    "message": "boom",
                    "file": path_in(dir.path(), "main.lua"),
                    "line": 2,
                }),
            );
        }
    }

    #[test]
    fn a_report_places_a_syntax_error() {
        let dir = tempfile::TempDir::new().unwrap();
        let got = report(&project_in(dir.path(), &[("main.lua", "\n\nlocal = 1\n")]));
        assert_eq!(got["phase"], "load");
        assert_eq!(got["file"], path_in(dir.path(), "main.lua"));
        assert_eq!(got["line"], 3);
        let message = got["message"].as_str().unwrap();
        assert!(message.contains("expected near '='"), "{message}");
        assert!(!message.contains("main.lua"), "{message}");
    }

    #[test]
    fn a_report_names_the_module_an_error_comes_from() {
        for (module, line, contains) in [
            ("return {}\n\nlocal = 1", 1, "expected near"),
            ("\nlocal = 1", 2, "expected near '='"),
            ("\n\nerror('boom')", 3, "boom"),
            (
                "function _update()\n  local x = nil\n  x.y = 1\nend",
                3,
                "attempt to index",
            ),
        ] {
            let dir = tempfile::TempDir::new().unwrap();
            let got = report(&project_in(
                dir.path(),
                &[
                    ("main.lua", "require('world.level')"),
                    ("world/level.lua", "require('world.enemy')"),
                    ("world/enemy.lua", module),
                ],
            ));
            assert_eq!(got["file"], path_in(dir.path(), "world/enemy.lua"), "{got}");
            let message = got["message"].as_str().unwrap();
            assert!(message.contains(contains), "{message}");
            assert!(!message.contains("enemy"), "{message}");
            // LuaJIT reports the statement after a `return` on its own line.
            if line != 1 {
                assert_eq!(got["line"], line, "{got}");
            }
        }
    }

    #[test]
    fn a_report_places_an_error_whose_message_has_no_position() {
        for (main, line) in [
            ("function _init()\n  assert(false, 'boom')\nend", 2),
            ("function _init()\n  error('boom', 0)\nend", 2),
            ("function _init()\n  require('missing')\nend", 2),
            // The engine's own Lua is not where a game's error is.
            ("function _init()\n  gfx.rgb('red')\nend", 2),
        ] {
            let dir = tempfile::TempDir::new().unwrap();
            let got = report(&project_in(dir.path(), &[("main.lua", main)]));
            assert_eq!(got["file"], path_in(dir.path(), "main.lua"), "{got}");
            assert_eq!(got["line"], line, "{got}");
            let message = got["message"].as_str().unwrap();
            assert!(!message.contains("traceback"), "{message}");
        }
    }

    #[test]
    fn a_report_names_the_whole_path_where_lua_shortens_it() {
        // Lua keeps the last 56 bytes or so: with a two-byte letter all
        // along the path, one of these cuts a letter in half.
        for pad in ["", "x"] {
            let dir = tempfile::TempDir::new().unwrap();
            let root = dir.path().join("é".repeat(60)).join(pad);
            let long = format!("{}{pad}/enemy", "é".repeat(40));
            let main = format!("require('{}')", long.replace('/', "."));
            let module = format!("{long}.lua");
            for source in ["\nerror('boom')", "\nlocal = 1"] {
                let files = [("main.lua", main.as_str()), (&module, source)];
                let got = report(&project_in(&root, &files));
                assert_eq!(got["file"], path_in(&root, &module), "{got}");
                assert_eq!(got["line"], 2, "{got}");
            }
            let got = report(&project_in(&root, &[("main.lua", "\nerror('boom')")]));
            assert_eq!(got["file"], path_in(&root, "main.lua"), "{got}");
            assert_eq!(got["message"], "boom");
        }
    }

    #[test]
    fn a_report_names_no_file_when_the_shortened_path_fits_two() {
        let dir = tempfile::TempDir::new().unwrap();
        let same = "same".repeat(20);
        let (a, b) = (format!("a/{same}.lua"), format!("b/{same}.lua"));
        let main = format!("require('a.{same}')\nrequire('b.{same}')");
        let got = report(&project_in(
            dir.path(),
            &[("main.lua", &main), (&a, ""), (&b, "error('boom')")],
        ));
        assert_eq!(got["message"], "boom");
        assert_eq!((&got["file"], &got["line"]), (&Value::Null, &Value::Null));
        // A syntax error still says which: `require` names the module.
        let got = report(&project_in(dir.path(), &[(&b, "local = 1")]));
        assert_eq!(got["file"], path_in(dir.path(), &b), "{got}");
    }

    #[test]
    fn a_report_of_a_hang_has_no_file_or_line() {
        for (phase, main) in [
            ("load", "while true do end"),
            ("_update", "function _update() while true do end end"),
        ] {
            let dir = tempfile::TempDir::new().unwrap();
            assert_eq!(
                report(&project_in(dir.path(), &[("main.lua", main)])),
                json!({
                    "status": "script_error",
                    "phase": phase,
                    "message": "check timed out after 0.5 s",
                    "file": null,
                    "line": null,
                }),
            );
        }
    }

    #[test]
    fn a_report_gives_the_first_error_when_a_failed_load_breaks_init_too() {
        let main = "function _init() Player.x = 1 end\nerror('boom')\nPlayer = {}";
        let got = report(&project(main));
        assert_eq!((&got["phase"], &got["line"]), (&json!("load"), &json!(2)));
    }

    #[test]
    fn a_report_of_a_bad_config_value_has_no_line() {
        let got = report(&project("function _config() return { max_fps = -1 } end"));
        assert_eq!(got["phase"], "_config");
        assert_eq!(
            got["message"],
            "max_fps must be a positive whole number, got -1"
        );
        assert_eq!(got["line"], Value::Null);
    }

    #[test]
    fn a_passing_check_reports_ok() {
        for main in ["", "function _init() neko.quit() end"] {
            assert_eq!(report(&project(main)), json!({ "status": "ok" }));
        }
    }

    #[test]
    fn a_check_replaces_the_report_file_whether_or_not_it_can_run() {
        let dir = tempfile::TempDir::new().unwrap();
        let file = dir.path().join("report.json");
        std::fs::write(&file, "from an earlier check").unwrap();
        let game = dir.path().join("game");

        let missing = run(game.to_str().unwrap(), 1, Some(&file)).unwrap_err();
        let got: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(
            got,
            json!({ "status": "not_run", "message": missing.to_string() })
        );

        project_in(&game, &[("main.lua", "error('boom')")]);
        let failed = run(game.to_str().unwrap(), 1, Some(&file)).unwrap_err();
        assert_eq!(failed.to_string(), "check failed before the first frame");
        let got: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(got["message"], "boom");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }
}
