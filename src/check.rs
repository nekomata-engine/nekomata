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
mod deadline;

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use mlua::prelude::*;

use crate::api::draw_fns::{PIXEL_READS, StandIns};
use crate::bindings::Bindings;
use crate::config::Config;
use crate::game::{EngineLink, Game, PhaseWatch};
use crate::lua_vm::LuaVm;
use crate::script_error::ScriptError;
use crate::vfs::VirtualFs;
use deadline::Deadline;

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
    /// `_config` and `_init`. It's printed as it happens, by whatever
    /// found it.
    Script {
        error: String,
        /// The first error, in parts. A hang has no place.
        parts: ScriptError,
        frame: u32,
    },
    /// The project couldn't be built at all.
    Build(crate::Error),
}

/// How long one phase of a check may run before it fails as a hang.
const LIMIT: Duration = Duration::from_secs(10);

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
    let deadline = Deadline::new(LIMIT);
    deadline::watch_over(deadline.clone(), report.map(Path::to_path_buf));
    let result = open_and_check(path_arg, frames, &deadline);
    deadline.over();
    conclude(result, report)
}

/// Writes how a check went to `report`, when there is one, and gives what
/// is left to say of it: an `Err` for one that failed.
fn conclude(result: Result<Outcome, Failure>, report: Option<&Path>) -> crate::Result<()> {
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
fn open_and_check(
    path_arg: &str,
    frames: u32,
    deadline: &Arc<Deadline>,
) -> Result<Outcome, Failure> {
    let vfs = crate::open_game(path_arg, true).map_err(Failure::Build)?;
    let lua_vm = declared_lua_vm_within(deadline, &vfs)?;
    crate::jit_handoff::hand_off_declared(|| lua_vm).map_err(Failure::Build)?;
    // After the hand-off, so the `nekomata` that waits for its
    // `nekomata-jit` on Windows doesn't keep the turn from it.
    let turn = Turn::take();
    check_on(&turn, &vfs, lua_vm, frames, deadline)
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
/// reading it, which runs the main script and `_config`, runs past
/// `deadline`. Any other failure to read it reads `lua55`, and the check
/// that follows shows the real error.
fn declared_lua_vm_within(
    deadline: &Arc<Deadline>,
    vfs: &Rc<dyn VirtualFs>,
) -> Result<LuaVm, Failure> {
    let declared = crate::config::declared_lua_vm_with(vfs, deadline);
    deadline.leave();
    if let Some(hang) = deadline.hang() {
        if let Failure::Script { error, .. } = &hang {
            crate::msg::err!("{error}");
        }
        return Err(hang);
    }
    Ok(declared.unwrap_or_default())
}

/// Checks the game `vfs` holds, which declares `lua_vm`, for `frames`
/// frames, failing as a hang when a phase runs past `deadline`, which stays
/// on for what the game does as its Lua state closes. It empties
/// the checks' save, so it needs a `Turn`.
fn check_on(
    _turn: &Turn,
    vfs: &Rc<dyn VirtualFs>,
    lua_vm: LuaVm,
    frames: u32,
    deadline: &Arc<Deadline>,
) -> Result<Outcome, Failure> {
    let link = |config: &Config| headless_link(config, vfs.as_ref());
    let mut game = Game::build_with(vfs, true, lua_vm, link, deadline).map_err(Failure::Build)?;
    fail_on_error(&game, 0, deadline)?;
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
            deadline.start("_update", n);
            let result = with_fns(frame.lua, stand_ins.fns(Some(PIXEL_READS)), || {
                update.call::<()>(dt)
            });
            crate::api::record_err(frame.last_error, "_update", result);
        }
        fail_on_error(&game, n, deadline)?;
        let frame = game.frame();
        if let Some(draw) = frame.callbacks.draw.as_ref() {
            stand_ins.reset_camera();
            deadline.start("_draw", n);
            let result = with_fns(frame.lua, stand_ins.fns(None), || draw.call::<()>(DT));
            crate::api::record_err(frame.last_error, "_draw", result);
        }
        fail_on_error(&game, n, deadline)?;
        if quit_requested(&game) {
            return Ok(Outcome::Quit { frame: n });
        }
    }
    Ok(Outcome::Ran { frames })
}

/// Runs `body` with `fns` set on `gfx`, then puts back what `gfx` held
/// before, as the session's per-frame bindings go away after their
/// frame.
pub(crate) fn with_fns<'a>(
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

/// Whether the game called `neko.quit()`.
fn quit_requested(game: &Game) -> bool {
    game.link().quit_requested.get()
}

/// The game's error so far, as a failure in `frame`.
fn fail_on_error(game: &Game, frame: u32, deadline: &Deadline) -> Result<(), Failure> {
    let (Some(error), Some(mut parts)) = (game.last_error(), game.first_error()) else {
        return Ok(());
    };
    // The first error is an earlier phase's when that failed too.
    if let Some(Failure::Script { parts: hang, .. }) = deadline.hang()
        && hang.phase == parts.phase
    {
        parts = hang;
    }
    Err(Failure::Script {
        error: error.to_string(),
        parts,
        frame,
    })
}

/// The engine link a check builds the game on: no window, no audio
/// device, the **spaces** of the project behind `vfs`, input with nothing
/// held on the game's default bindings, and a save of the check's own,
/// emptied first, so every check starts as a fresh install would and
/// none touches the developer's save.
fn headless_link(config: &Config, vfs: &dyn VirtualFs) -> crate::Result<EngineLink> {
    let id = save_id();
    crate::save::clear_save(&id)
        .map_err(|e| crate::Error::Cli(format!("clearing the check's save: {e}")))?;
    let link = EngineLink::headless(id);
    link.spaces.borrow_mut().read_project(vfs);
    let bindings = Bindings::resolve(
        &config.default_bindings,
        &Default::default(),
        &Default::default(),
    );
    link.input
        .state
        .set(crate::input::InputState::idle(&bindings));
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
        check_within(vfs, frames, LIMIT)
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
        let deadline = Deadline::new(deadline);
        let lua_vm = declared_lua_vm_within(&deadline, vfs)?;
        check_on(turn, vfs, lua_vm, frames, &deadline)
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
    fn a_check_names_the_games_own_default_keys() {
        let vfs = project(
            "function _config() return { default_keys = { BTN1 = 'I' } } end\n\
             function _init()\n\
             \x20 assert(input.mapping_for(input.BTN1) == 'I', input.mapping_for(input.BTN1))\n\
             \x20 assert(input.mapping_for(input.BTN2) == 'K', input.mapping_for(input.BTN2))\n\
             end\n",
        );
        assert_eq!(check(&vfs, 1).unwrap(), Outcome::Ran { frames: 1 });
    }

    #[test]
    fn a_mistake_in_the_default_bindings_fails_the_check() {
        for mistake in [
            "default_keys = { BTN1 = 'F1' }",
            "default_pad = { BTN3 = 'FaceRight' }",
        ] {
            let vfs = project(&format!("function _config() return {{ {mistake} }} end\n"));
            let err = script_error(check(&vfs, 1));
            assert!(err.starts_with("_config: default_"), "{err}");
        }
    }

    #[test]
    fn a_mistake_in_the_action_names_fails_the_check() {
        let vfs = project("function _config() return { action_names = { L1 = 5 } } end\n");
        let err = script_error(check(&vfs, 1));
        assert!(err.starts_with("_config: action_names.L1"), "{err}");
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
    fn a_check_connects_to_nothing_and_the_game_reads_error_then_close() {
        let server = crate::net::test_server::TestServer::echo();
        let vfs = project(&format!(
            "function _config() return {{ network = true }} end\n\
             function _init() Conn = net.connect('{}'); Seen = {{}} end\n\
             function _update()\n\
             \x20 for e in Conn:events() do Seen[#Seen + 1] = e.type end\n\
             \x20 assert(table.concat(Seen, ' ') == 'error close', table.concat(Seen, ' '))\n\
             \x20 assert(Conn.status == 'closed' and not Conn:send('hi'))\n\
             end\n",
            server.url()
        ));
        assert_eq!(check(&vfs, 60).unwrap(), Outcome::Ran { frames: 60 });
        assert_eq!(server.clients(), 0);
    }

    #[test]
    fn a_check_still_fails_a_bad_url_and_a_game_without_network_access() {
        let err = script_error(check(
            &project("function _init() net.connect('nope') end"),
            1,
        ));
        assert!(err.contains("bad URL"), "{err}");
        let err = script_error(check(
            &project("function _init() net.connect('ws://127.0.0.1:1') end"),
            1,
        ));
        assert!(err.contains("network = true"), "{err}");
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

    #[test]
    fn a_game_that_switches_to_a_space_of_its_own_passes_on_disk_and_bundled() {
        let dir = tempfile::tempdir().unwrap();
        let on_disk = project_in(
            dir.path(),
            &[
                ("main.lua", "function _init() synth.space('cave') end"),
                ("sends/cave.lua", "return {}"),
            ],
        );
        assert_eq!(check(&on_disk, 1).unwrap(), Outcome::Ran { frames: 1 });

        let bundle = crate::bundle::Bundle::from_project(
            &dir.path().join("main.lua"),
            &mut crate::left_out::LeftOut::default(),
        )
        .unwrap();
        let bundled: Rc<dyn VirtualFs> = Rc::new(crate::vfs::BundleBacked::new(bundle));
        assert_eq!(check(&bundled, 1).unwrap(), Outcome::Ran { frames: 1 });
    }

    #[test]
    fn a_space_with_no_file_fails_the_check_naming_the_spaces_there_are() {
        let dir = tempfile::tempdir().unwrap();
        let vfs = project_in(
            dir.path(),
            &[
                ("main.lua", "function _init() synth.space('nope') end"),
                ("sends/cave.lua", "return {}"),
            ],
        );
        let err = script_error(check(&vfs, 1));
        assert!(
            err.contains(
                "no space `nope`: there is no sends/nope.lua \
                 (the spaces are sends.lua, sends/cave.lua)"
            ),
            "{err}"
        );
    }

    #[test]
    fn a_check_warns_of_the_problems_in_the_space_files() {
        let dir = tempfile::tempdir().unwrap();
        let bad = "return { delay = { time = -1 } }";
        let vfs = project_in(
            dir.path(),
            &[
                ("main.lua", "function _init() end"),
                ("sends.lua", bad),
                ("sends/cave.lua", bad),
            ],
        );
        crate::msg::take_warnings();
        check(&vfs, 1).unwrap();
        assert_eq!(
            crate::msg::take_warnings(),
            [
                "sends.lua: `delay.time` is -1, outside 1-2000; using 300",
                "sends/cave.lua: `delay.time` is -1, outside 1-2000; using 300",
            ]
        );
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

    /// In `_draw` the drawing calls only have stand-ins, and a triangle
    /// batch's still reads its table.
    #[test]
    fn a_bad_triangle_batch_in_draw_fails_the_check_at_its_line() {
        let vfs = project("function _draw()\n  gfx.tri_batch({ 1, 2, 3 })\nend\n");
        let error = script_error(check(&vfs, 1));
        assert!(
            error.contains("main.lua:2: gfx.tri_batch: triangles has 3 values"),
            "{error}"
        );
    }

    #[test]
    fn a_bad_fog_in_draw_fails_the_check_at_its_line() {
        let vfs = project(
            "function _draw()\n  gfx.tri_batch({}, { fog = { color = 1, from = 5 } })\nend\n",
        );
        let error = script_error(check(&vfs, 1));
        assert!(
            error.contains(
                "main.lua:2: bad options.fog.to to 'gfx.tri_batch' (number expected, got nil)"
            ),
            "{error}"
        );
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
