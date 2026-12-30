//! The **stress test** (`examples/stress_test/`) on machines that don't
//! exist: each test makes up the frame times and reads what the screen and
//! the log say.
//!
//! The tests here are about the rule that finds a **limit** and the
//! results, on a [`PRETEND`] scene that costs nothing to run. The start
//! screen and the controls are in `controls.rs`, and each real scene has a
//! file of its own next to `sprites.rs`.

mod controls;
mod lua_work;
mod memory_churn;
mod mixed;
mod shader;
mod shapes;
mod sprites;
mod text;
mod triangles;
mod voices;

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use mlua::prelude::*;

use crate::api::draw_fns::StandIns;
use crate::audio_engine::{Event, engine};
use crate::game::{EngineLink, Game};
use crate::input::{self, InputState};
use crate::synth::SAMPLE_RATE;
use crate::vfs::{FsBacked, VirtualFs};

/// The file the maintainer keeps the results of real machines in.
const RESULTS_FILE: &str = "docs/stress-test.md";
/// The frame time of a machine that keeps up with a 60 Hz display.
const ON_TIME: f32 = 1.0 / 60.0;
/// One that doesn't.
const LATE: f32 = 1.0 / 50.0;
/// More frames than any run of one scene takes: a run still going then
/// never ends.
const MAX_FRAMES: usize = 60 * 60 * 10;

/// A scene that does nothing but note what the run asks of it, in the
/// global `Calls`. It starts at 100 things, up to the global `Cap`.
const PRETEND: &str = r#"
Calls = {}
local function note(call) Calls[#Calls + 1] = call end
table.insert(require("scenes"), {
  name = "Pretend",
  unit = "things",
  start_load = 100,
  cap = Cap,
  enter = function(data) data.updates = 0; note("enter") end,
  set_load = function(_, load) note("load " .. load) end,
  update = function(data) data.updates = data.updates + 1 end,
  draw = function() end,
  exit = function(data) note("exit after " .. (data.updates > 0 and "updates" or "nothing")) end,
})
"#;

/// A text on the screen, at `x`, `y`.
struct Text {
    text: String,
    x: f32,
    y: f32,
}

/// The stress test, running without a window.
struct StressTest {
    game: Game,
    stand_ins: StandIns,
    log: Rc<RefCell<Vec<String>>>,
    /// A scene may play voices, on the engine all tests share. So a test
    /// has one stress test at a time.
    _audio: std::sync::MutexGuard<'static, ()>,
}

impl StressTest {
    /// Starts a run of the scenes with these names, and no others.
    fn start(scenes: &[&str]) -> Self {
        Self::start_after("", scenes)
    }

    /// Starts a run of the [`PRETEND`] scene.
    fn pretend() -> Self {
        Self::start_after(PRETEND, &["Pretend"])
    }

    /// Starts a run of `scenes` once `setup`, which may add some, has run.
    fn start_after(setup: &str, scenes: &[&str]) -> Self {
        let audio = crate::audio_engine::lock_engine_for_test();
        silence_engine();
        assert_eq!(engine().sounding_for_test(), 0);
        let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(Path::new(
            "examples/stress_test/main.lua",
        )));
        let id = crate::game_id::GameId::resolve(Some("com.nekomata.test"), None, None);
        let lua_vm = crate::config::declared_lua_vm(&vfs);
        let mut game =
            Game::build(&vfs, true, lua_vm, move |_| Ok(EngineLink::headless(id))).unwrap();
        assert_eq!(game.last_error(), None);
        let idle = InputState::idle(&crate::bindings::Bindings::default());
        game.link().input.state.set(idle);
        let log = Rc::new(RefCell::new(Vec::new()));
        let lua = game.frame().lua;
        let sink = log.clone();
        crate::api::install_print(lua, move |line| sink.borrow_mut().push(line.to_owned()))
            .unwrap();
        lua.load(setup).exec().unwrap();
        let stand_ins = StandIns::new(lua).unwrap();
        let mut test = Self {
            game,
            stand_ins,
            log,
            _audio: audio,
        };
        test.run(scenes);
        test
    }

    /// Starts a run of the scenes with these names, whatever ran before.
    fn run(&mut self, scenes: &[&str]) {
        let names = LuaVariadic::from_iter(scenes.iter().copied());
        let lua = self.game.frame().lua;
        lua.load(
            "local by_name, scenes = {}, {}
             for _, scene in ipairs(require('scenes')) do by_name[scene.name] = scene end
             for i, name in ipairs({ ... }) do scenes[i] = assert(by_name[name], name) end
             State.run = require('run').new(scenes)",
        )
        .call::<()>(names)
        .unwrap();
    }

    fn eval<T: FromLuaMulti>(&mut self, expression: &str) -> T {
        self.game
            .frame()
            .lua
            .load(format!("return {expression}"))
            .eval()
            .unwrap()
    }

    /// Runs one `_update`, after a frame that took `dt` seconds.
    fn update(&mut self, dt: f32) {
        let frame = self.game.frame();
        let update = frame.callbacks.update.as_ref().unwrap();
        update.call::<()>(dt).unwrap();
    }

    /// Runs one `_draw` with the headless drawing functions, which check
    /// their arguments, and gives the texts it drew. Without a font every
    /// text measures 0 wide, so a line of the results is never broken.
    fn draw(&mut self) -> Vec<String> {
        self.draw_texts().into_iter().map(|t| t.text).collect()
    }

    /// Like [`Self::draw`], with where each text is.
    fn draw_texts(&mut self) -> Vec<Text> {
        let frame = self.game.frame();
        let texts = Rc::new(RefCell::new(Vec::new()));
        let sink = texts.clone();
        let text = frame
            .lua
            .create_function(
                move |_, (text, x, y, _): (String, f32, f32, LuaMultiValue)| {
                    sink.borrow_mut().push(Text { text, x, y });
                    Ok(())
                },
            )
            .unwrap();
        let text = [("text", text)];
        self.stand_ins.reset_camera();
        let fns = self.stand_ins.fns(None).chain(&text);
        let draw = frame.callbacks.draw.as_ref().unwrap();
        crate::check::with_fns(frame.lua, fns, || draw.call::<()>(ON_TIME)).unwrap();
        texts.take()
    }

    /// The load the running scene is at: 0 while the display is checked.
    fn load(&mut self) -> i64 {
        self.eval("State.run.search.load")
    }

    fn finished(&mut self) -> bool {
        self.eval("State.run.finished")
    }

    /// The name of the scene that runs now.
    fn scene(&mut self) -> Option<String> {
        self.eval("State.run.scene and State.run.scene.name")
    }

    /// The names of every scene, in the order they run.
    fn scenes(&mut self) -> Vec<String> {
        self.eval(
            "(function()
               local names = {}
               for i, scene in ipairs(require('scenes')) do names[i] = scene.name end
               return names
             end)()",
        )
    }

    /// Runs until `done`, asked before every frame, on a machine whose
    /// frames take what `machine` says of the load.
    #[track_caller]
    fn run_until(
        &mut self,
        mut machine: impl FnMut(i64) -> f32,
        mut done: impl FnMut(&mut Self) -> bool,
    ) {
        for _ in 0..MAX_FRAMES {
            if done(self) {
                return;
            }
            let dt = machine(self.load());
            self.update(dt);
        }
        panic!("it never comes; the log is {:#?}", self.log.borrow());
    }

    /// Runs to the results, with `check` before every frame.
    #[track_caller]
    fn run_to_end(&mut self, machine: impl FnMut(i64) -> f32, mut check: impl FnMut(&mut Self)) {
        self.run_until(machine, |test| {
            let finished = test.finished();
            if !finished {
                check(test);
            }
            finished
        });
    }

    /// Runs to the results on a machine whose frames take what `machine`
    /// says of the load, and gives the results: the lines on the screen,
    /// without the button below them.
    #[track_caller]
    fn finish(&mut self, machine: impl FnMut(i64) -> f32) -> Vec<String> {
        self.run_to_end(machine, |_| ());
        self.results()
    }

    /// The lines of the results on the screen, without the button below.
    fn results(&mut self) -> Vec<String> {
        assert!(self.finished());
        let mut texts = self.draw();
        assert!(texts.pop().is_some_and(|t| t.starts_with("Back")));
        texts
    }

    /// Runs and draws `frames` frames of the scene that runs now, or of the
    /// first one while the display is still checked.
    fn draw_scene(&mut self, frames: usize) {
        self.run_until(|_| ON_TIME, |test| test.load() > 0);
        for _ in 0..frames {
            self.update(ON_TIME);
            self.draw();
        }
    }
}

/// A test may leave in the middle of a scene: its song and voices stop, so
/// that the next test on the shared engine starts in silence.
impl Drop for StressTest {
    fn drop(&mut self) {
        silence_engine();
    }
}

/// Stops every song and voice on the engine all tests share, and renders
/// until they have faded.
fn silence_engine() {
    crate::song_registry::stop_all();
    engine().post(Event::StopAll);
    engine().render_for_test(SAMPLE_RATE as usize);
}

/// A machine that is on time up to a load of `most`, and late above it.
fn on_time_up_to(most: i64) -> impl FnMut(i64) -> f32 {
    move |load| if load <= most { ON_TIME } else { LATE }
}

/// The load a results line such as "Sprites: 1234 sprites, 16.67 ms" gives
/// as `scene`'s limit, which has to be a plain one: not "under" the
/// starting load, and no cap.
#[track_caller]
fn limit_of(scene: &str, unit: &str, results: &[String]) -> i64 {
    let start = format!("{scene}: ");
    let end = format!(" {unit}, 16.67 ms");
    results
        .iter()
        .find_map(|line| line.strip_prefix(&start)?.strip_suffix(&end)?.parse().ok())
        .unwrap_or_else(|| panic!("no limit of {scene} in {unit} in {results:#?}"))
}

/// Whether `limit` is at most 5% below `most`, the last load a machine
/// kept up with, and not above it.
#[track_caller]
fn assert_just_below(limit: i64, most: i64) {
    assert!(
        limit <= most && limit as f64 >= most as f64 * 0.95,
        "found {limit} on a machine that manages {most}"
    );
}

#[test]
fn a_limit_is_within_5_percent_below_what_the_machine_manages() {
    for most in [100, 101, 149, 150, 733, 5000, 76_543] {
        let results = StressTest::pretend().finish(on_time_up_to(most));
        assert_just_below(limit_of("Pretend", "things", &results), most);
    }
}

/// 60 fps is 16.67 ms, and a display is never exactly on it.
#[test]
fn a_step_passes_up_to_16_75_ms() {
    let capped = || StressTest::start_after(&format!("Cap = 200\n{PRETEND}"), &["Pretend"]);
    let results = capped().finish(|_| 0.01672);
    assert_eq!(
        results[1..],
        ["Pretend: 200 things, 16.72 ms, reached its cap"]
    );
    let results = capped().finish(|_| 0.01680);
    assert_eq!(results[2..], ["Pretend: under 100 things, 16.80 ms"]);
}

/// The loads a run of the [`PRETEND`] scene holds on this machine, each
/// with how many seconds, in whole ones.
fn held_loads(mut machine: impl FnMut(i64) -> f32) -> Vec<(i64, f32)> {
    let mut held: Vec<(i64, f32)> = Vec::new();
    StressTest::pretend().finish(|load| {
        let dt = machine(load);
        match held.last_mut() {
            Some((last, seconds)) if *last == load => *seconds += dt,
            _ => held.push((load, dt)),
        }
        dt
    });
    held.into_iter().map(|(l, s)| (l, s.round())).collect()
}

/// Each step holds a load for 3 seconds: it grows by half until one fails
/// twice, then by 5% of the last that passed, until one fails twice again.
#[test]
fn the_load_grows_by_half_and_after_a_failure_by_5_percent() {
    assert_eq!(
        held_loads(on_time_up_to(240)),
        [
            (0, 3.0),
            (100, 3.0),
            (150, 3.0),
            (225, 3.0),
            (337, 6.0),
            (236, 3.0),
            (247, 6.0),
        ]
    );
}

/// This machine is late for nearly the whole first second of every step,
/// which has to count for nothing. Above its limit it is late in the second
/// second alone, which has to be enough to fail.
#[test]
fn exactly_the_first_second_of_a_step_is_not_measured() {
    let mut load_before = 0;
    let mut seconds = 0.0;
    let results = StressTest::pretend().finish(|load| {
        // A step is over after 3 seconds, or it is the same load's second try.
        if load != load_before || seconds >= 3.0 {
            (load_before, seconds) = (load, 0.0);
        }
        let late = if seconds < 1.0 {
            seconds < 0.95
        } else {
            load > 733 && seconds < 2.0
        };
        let dt = if late { LATE } else { ON_TIME };
        seconds += f64::from(dt);
        dt
    });
    assert_just_below(limit_of("Pretend", "things", &results), 733);
}

/// It goes on as if the late step had never been: by half, not by 5%.
#[test]
fn a_late_step_that_passes_on_its_second_try_does_not_end_the_scene() {
    let mut hiccup = 151; // frames: one step
    let held = held_loads(|load| {
        if load == 150 && hiccup > 0 {
            hiccup -= 1;
            return LATE;
        }
        on_time_up_to(240)(load)
    });
    assert_eq!(hiccup, 0);
    assert_eq!(
        held,
        [
            (0, 3.0),
            (100, 3.0),
            (150, 6.0),
            (225, 3.0),
            (337, 6.0),
            (236, 3.0),
            (247, 6.0),
        ]
    );
}

/// A machine can be busy with something else for longer than a step and its
/// second try. The failure that causes must not leave the scene to climb to a
/// limit far above it in 5% steps, which would take many minutes.
#[test]
fn a_load_that_failed_and_passes_later_makes_the_load_grow_by_half_again() {
    let mut busy = 302; // frames: a step and its second try
    let held = held_loads(|load| {
        if load == 150 && busy > 0 {
            busy -= 1;
            return LATE;
        }
        on_time_up_to(240)(load)
    });
    assert_eq!(busy, 0);
    let climb = (100..=150).step_by(5).skip(1).map(|load| (load, 3.0));
    let mut expected = vec![(0, 3.0), (100, 3.0), (150, 6.0)];
    expected.extend(climb);
    expected.extend([(225, 3.0), (337, 6.0), (236, 3.0), (247, 6.0)]);
    assert_eq!(held, expected);
}

#[test]
fn a_scene_that_fails_at_its_starting_load_reads_under_it() {
    let results = StressTest::pretend().finish(on_time_up_to(99));
    assert_eq!(results[1], "Pretend: under 100 things, 20.00 ms");
}

#[test]
fn a_scene_that_passes_at_its_cap_ends_there_and_says_so() {
    let capped =
        |cap: i64| StressTest::start_after(&format!("Cap = {cap}\n{PRETEND}"), &["Pretend"]);
    let mut most = 0;
    let results = capped(200).finish(|load| {
        most = most.max(load);
        ON_TIME
    });
    assert_eq!(most, 200);
    assert_eq!(results[1], "Pretend: 200 things, 16.67 ms, reached its cap");

    let results = capped(200).finish(on_time_up_to(180));
    assert_just_below(limit_of("Pretend", "things", &results), 180);
}

#[test]
fn a_display_that_does_not_hold_60_gives_a_warning_first_and_the_run_still_ends() {
    let results = StressTest::pretend().finish(|_| LATE);
    assert_eq!(results.len(), 3, "{results:#?}");
    assert!(results[0].starts_with("WARNING: "), "{results:#?}");
    assert!(results[0].contains("20.00 ms"), "{results:#?}");
    assert!(results[1].starts_with("nekomata "), "{results:#?}");
    assert!(results[2].starts_with("Pretend: under "), "{results:#?}");
}

#[test]
fn the_results_name_the_engine_and_what_makes_them_not_count() {
    let lua_vm = if cfg!(luajit) { "luajit" } else { "lua55" };
    let engine = format!(
        "nekomata {}, {}, {lua_vm}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS
    );
    let results = StressTest::pretend().finish(on_time_up_to(100));
    assert_eq!(results[0], format!("{engine}, dev mode, not in fullscreen"));

    let mut released = StressTest::pretend();
    released.game.link().fullscreen.set(true);
    released.eval::<()>("(function() neko.IS_DEV = false end)()");
    assert_eq!(released.finish(on_time_up_to(100))[0], engine);
}

/// Each result is in the log before the next scene is over, and the log
/// ends up with the lines the screen shows.
#[test]
fn a_result_is_logged_as_soon_as_it_is_known_and_reads_as_on_screen() {
    let mut test = StressTest::start_after(PRETEND, &["Pretend", "Pretend"]);
    test.run_until(on_time_up_to(100), |t| {
        t.eval::<i64>("State.run.position") == 2
    });
    assert_eq!(test.log.borrow().len(), 2, "{:#?}", test.log.borrow());
    let results = test.finish(on_time_up_to(100));
    assert_eq!(results.len(), 3);
    assert_eq!(*test.log.borrow(), results);
}

/// With the longest lines there can be, in the engine's font, where every
/// character is 6 pixels wide.
#[test]
fn the_results_of_every_scene_and_both_warnings_fit_above_the_button() {
    let mut test = StressTest::start(&[]);
    test.game.link().fullscreen.set(true);
    let scenes = test.scenes();
    test.run(&scenes.iter().map(String::as_str).collect::<Vec<_>>());
    test.eval::<()>(
        "(function()
           neko.measure_text = function(text) return 6 * #text, 16 end
           neko.VERSION, neko.PLATFORM = '10.10.10-dev', 'windows'
           for _, scene in ipairs(require('scenes')) do
             scene.start_load = scene.cap or 1000000
             scene.enter, scene.set_load, scene.update, scene.exit = nil, function() end, function() end, nil
             scene.holds_load = nil
           end
         end)()",
    );
    // The display check fails, then a scene with a cap reaches it.
    test.run_until(|_| LATE, |t| t.scene().is_some());
    test.game.link().fullscreen.set(false);
    let capped = ["Voices", "Shader"];
    while let Some(scene) = test.scene() {
        let dt = if capped.contains(&&*scene) {
            ON_TIME
        } else {
            LATE
        };
        test.update(dt);
    }
    assert_eq!(test.eval::<usize>("#State.run.lines"), 3 + scenes.len());
    let texts = test.draw_texts();
    let (button, rows) = texts.split_last().unwrap();
    assert!(button.text.starts_with("Back"));
    let button_top = test.eval::<f32>("neko.GAME_H") - 29.0;
    for (above, below) in rows.iter().zip(&rows[1..]) {
        assert!(below.y - above.y >= 9.0, "{} is too close", below.text);
    }
    for row in rows {
        assert!(row.x + 6.0 * row.text.len() as f32 <= 320.0, "{}", row.text);
        assert!(row.y + 9.0 <= button_top, "{} is on the button", row.text);
    }
}

/// Every scene is made to hold its load up and down on this machine. So
/// a scene has to keep either a list of that many things or the number
/// itself. (What it draws of the list is in the scene's own file.)
#[test]
fn every_scene_holds_the_load_it_reports_also_when_it_goes_down() {
    let mut test = StressTest::start(&[]);
    for scene in test.scenes() {
        let start: i64 = test.eval(&format!(
            "(function()
               for _, scene in ipairs(require('scenes')) do
                 if scene.name == '{scene}' then return scene.start_load end
               end
             end)()"
        ));
        test.run(&[&scene]);
        let mut loads: Vec<i64> = Vec::new();
        test.run_to_end(on_time_up_to(start * 5 / 4), |test| {
            let load = test.load();
            if load == 0 || loads.last() == Some(&load) {
                return;
            }
            loads.push(load);
            let held: bool = test.eval(
                "(function()
                   local load = State.run.search.load
                   for _, held in pairs(State.run.data) do
                     if held == load or type(held) == 'table' and #held == load then return true end
                   end
                   return false
                 end)()",
            );
            assert!(held, "{scene} doesn't hold {load}, after {loads:?}");
        });
        assert!(
            loads.windows(2).any(|pair| pair[1] < pair[0]),
            "{scene} never went down: {loads:?}"
        );
    }
}

#[test]
fn two_runs_with_the_same_frame_times_give_the_same_results() {
    let run = || StressTest::pretend().finish(|load| ON_TIME + load as f32 * 1e-7);
    assert_eq!(run(), run());
}

#[test]
fn the_screen_shows_the_scene_its_load_and_its_frame_time() {
    let mut test = StressTest::pretend();
    test.update(ON_TIME);
    assert_eq!(test.draw()[0], "Checking the display");
    test.draw_scene(1);
    assert_eq!(
        test.draw()[..3],
        ["Pretend", "100 things", "16.7 ms per frame"]
    );
}

/// A scene is entered before its first load, left once it is over, and
/// starts afresh when it runs again.
#[test]
fn a_scene_cleans_up_when_it_ends() {
    let mut test = StressTest::start_after(PRETEND, &["Pretend", "Pretend"]);
    test.finish(on_time_up_to(99));
    let calls: Vec<String> = test.eval("Calls");
    let once = ["enter", "load 100", "exit after updates"];
    assert_eq!(calls, [once, once].concat());
}

/// Every scene in the list, so a new one can't be left undrawn.
#[test]
fn all_scenes_runs_and_draws_every_scene_by_itself() {
    let mut test = StressTest::start(&[]);
    test.eval::<()>("_init()");
    test.press(input::ACTION_BTN1);
    let scenes = test.scenes();
    assert!(!scenes.is_empty());
    for scene in &scenes {
        // Late from its first load on: the quickest way to the next one.
        test.run_until(|_| LATE, |t| t.scene().as_ref() == Some(scene));
        test.draw_scene(3);
    }
    let results = test.finish(|_| LATE);
    // The warning, the engine and a line per scene.
    assert_eq!(results.len(), 2 + scenes.len(), "{results:#?}");
}

/// A run's row takes the limits in the order the results show them.
#[test]
fn the_results_file_has_a_column_for_every_scene_in_the_order_they_run() {
    let file = std::fs::read_to_string(RESULTS_FILE).unwrap();
    let header = file.lines().find(|l| l.starts_with("| Date")).unwrap();
    let columns: Vec<&str> = header.trim_matches('|').split('|').map(str::trim).collect();
    let scenes = StressTest::pretend().scenes();
    // The last one is the test's own.
    let real = &scenes[..scenes.len() - 1];
    assert_eq!(columns[columns.len() - real.len()..], *real);
}

/// The generator is the "minimal standard" one, whose authors give this
/// check: from seed 1, the 10,000th number is 1043618065.
#[test]
fn random_numbers_are_the_same_on_every_lua_vm() {
    let mut test = StressTest::start(&[]);
    let last: i64 = test.eval(
        "(function()
           local rng, n = { seed = 1 }, nil
           for _ = 1, 10000 do n = require('rng').int(rng, 0, 2147483646) end
           return n
         end)()",
    );
    assert_eq!(last, 1043618065);
}
