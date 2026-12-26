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
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use mlua::prelude::*;

use crate::api::draw_fns::{PIXEL_READS, StandIns};
use crate::config::Config;
use crate::game::{EngineLink, Game};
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
        frame: u32,
    },
    /// The project couldn't be built at all.
    Build(crate::Error),
}

/// How long one phase of a check may run before it fails as a hang.
const DEADLINE: Duration = Duration::from_secs(10);

/// How many Lua instructions run between looks at the deadline.
const DEADLINE_EVERY: u32 = 10_000;

/// `nekomata check [path] [--frames N]`: checks the game at `path_arg`
/// and says how it went. A script error fails it, after the error itself
/// was printed.
pub(crate) fn run(path_arg: &str, frames: u32) -> crate::Result<()> {
    let vfs = crate::open_project(path_arg, true)?;
    match check(&vfs, frames) {
        Ok(outcome) => {
            crate::msg::info!("{}", outcome_line(&outcome));
            Ok(())
        }
        Err(Failure::Build(e)) => Err(e),
        Err(Failure::Script { frame, .. }) => Err(crate::Error::Cli(failure_line(frame))),
    }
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

/// Checks the game `vfs` holds for `frames` frames.
fn check(vfs: &Rc<dyn VirtualFs>, frames: u32) -> Result<Outcome, Failure> {
    check_within(vfs, frames, DEADLINE)
}

/// [`check`], failing as a hang when a phase runs past `deadline`.
fn check_within(
    vfs: &Rc<dyn VirtualFs>,
    frames: u32,
    deadline: Duration,
) -> Result<Outcome, Failure> {
    let lua_vm = crate::config::declared_lua_vm(vfs);
    let deadline = Deadline::new(deadline);
    let mut game = Game::build_with(vfs, true, lua_vm, headless_link, |lua| {
        arm_deadline(lua, deadline.clone())
    })
    .map_err(Failure::Build)?;
    fail_on_error(&game, 0)?;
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
        fail_on_error(&game, n)?;
        let frame = game.frame();
        if let Some(draw) = frame.callbacks.draw.as_ref() {
            stand_ins.reset_camera();
            deadline.restart();
            let result = with_fns(frame.lua, stand_ins.fns(None), || draw.call::<()>(DT));
            crate::api::record_err(frame.last_error, "_draw", result);
        }
        fail_on_error(&game, n)?;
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
/// own chunks still run, so the build can finish and report the error. LuaJIT calls no hooks from
/// compiled code, so its compiler is turned off: a check is about errors,
/// not speed.
fn arm_deadline(lua: &Lua, deadline: Rc<Deadline>) -> LuaResult<()> {
    if cfg!(luajit) {
        lua.load("jit.off()").exec()?;
    }
    lua.set_hook(
        LuaHookTriggers::new().every_nth_instruction(DEADLINE_EVERY),
        move |lua, _| {
            if !deadline.passed() {
                return Ok(LuaVmState::Continue);
            }
            let message = deadline.message();
            let raise = message.clone();
            lua.set_hook(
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
fn fail_on_error(game: &Game, frame: u32) -> Result<(), Failure> {
    match game.last_error() {
        Some(err) => Err(Failure::Script {
            error: err.to_string(),
            frame,
        }),
        None => Ok(()),
    }
}

/// The engine link a check builds the game on: no window, no audio
/// device, input with nothing held, and a save of the check's own,
/// emptied first, so every check starts as a fresh install would and
/// none touches the developer's save.
fn headless_link(_config: &Config) -> crate::Result<EngineLink> {
    let id = crate::game_id::GameId::resolve(Some(CHECK_GAME_ID), None, None);
    crate::save::clear_save(&id)
        .map_err(|e| crate::Error::Cli(format!("clearing the check's save: {e}")))?;
    let link = EngineLink::headless(id);
    link.input.state.set(crate::input::InputState::idle());
    Ok(link)
}

/// The game id every check saves under.
const CHECK_GAME_ID: &str = "com.nekomata.check";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lua_vm::LuaVm;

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
        ] {
            let started = std::time::Instant::now();
            let err = script_error(check_within(&project(main), 60, Duration::from_millis(200)));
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
        // The examples test saves under the same id: hold the lock it holds.
        let _audio = crate::audio_engine::lock_engine_for_test();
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
                    Err(Failure::Script { error, frame }) => {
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
}
