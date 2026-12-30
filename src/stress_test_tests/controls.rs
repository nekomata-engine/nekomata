//! The start screen, skipping, ending and going back, by keyboard, gamepad,
//! mouse and touch. On a touch screen the engine reports the first finger
//! as the mouse, so a tap here is a click.

use super::{LATE, ON_TIME, PRETEND, StressTest, on_time_up_to};
use crate::audio_engine::engine;
use crate::input::{self, GamepadFamily, InputSource, InputState};
use crate::synth::SAMPLE_RATE;

/// Two scenes in place of the real ones, so that a run is short.
fn two_scenes() -> String {
    format!(
        "local scenes = require('scenes')
         for i = #scenes, 1, -1 do scenes[i] = nil end
         {PRETEND}
         {PRETEND}
         scenes[1].name = 'First'
         scenes[2].name = 'Second'"
    )
}

impl StressTest {
    /// The start screen, over `setup`'s scenes.
    fn at_start_screen(setup: &str) -> Self {
        let mut test = Self::start_after(setup, &[]);
        test.eval::<()>("_init()");
        test
    }

    fn set_input(&mut self, state: InputState) {
        self.game.link().input.state.set(state);
    }

    /// Runs a frame with `action` just pressed on `source`, and the frame
    /// after it, with the action still down.
    fn press_on(&mut self, source: InputSource, action: u32) {
        let bit = input::action_bit(action);
        for pressed in [bit, 0] {
            let family = GamepadFamily::Xbox;
            self.set_input(InputState::for_test(bit, pressed, 0, source, family));
            self.update(ON_TIME);
        }
        let family = GamepadFamily::Xbox;
        self.set_input(InputState::for_test(0, 0, bit, source, family));
        self.update(ON_TIME);
        self.set_input(InputState::for_test(0, 0, 0, source, family));
    }

    pub(super) fn press(&mut self, action: u32) {
        self.press_on(InputSource::Keyboard, action);
    }

    /// Where the button whose label starts with `label` is.
    #[track_caller]
    fn button(&mut self, label: &str) -> (i32, i32) {
        let texts = self.draw_texts();
        let shown: Vec<_> = texts.iter().map(|t| &t.text).collect();
        let text = texts.iter().rfind(|t| t.text.starts_with(label));
        let text = text.unwrap_or_else(|| panic!("no {label} in {shown:?}"));
        (text.x as i32, text.y as i32)
    }

    /// Puts a finger or the mouse button down on `from` for a frame, and
    /// lifts it from `to` in a later one.
    fn drag(&mut self, from: (i32, i32), to: (i32, i32)) {
        let at = |(x, y)| InputState::with_mouse_for_test(x, y, true);
        for state in [
            at(from).with_left_button_for_test(true, true, false),
            at(to).with_left_button_for_test(true, false, false),
            at(to).with_left_button_for_test(false, false, true),
            at(to),
        ] {
            self.set_input(state);
            self.update(ON_TIME);
        }
    }

    #[track_caller]
    fn tap(&mut self, label: &str) {
        let at = self.button(label);
        self.drag(at, at);
    }

    #[track_caller]
    fn assert_at_start_screen(&mut self) {
        assert_eq!(self.draw()[0], "Stress test");
    }

    /// Runs on until the scene called `scene` runs.
    #[track_caller]
    fn run_to(&mut self, scene: &str) {
        self.run_until(on_time_up_to(100), |t| t.scene().as_deref() == Some(scene));
    }
}

/// The lines below the one that names the engine.
#[track_caller]
fn below_engine(results: &[String]) -> &[String] {
    assert!(results[0].starts_with("nekomata "), "{results:#?}");
    &results[1..]
}

#[test]
fn the_start_screen_lists_all_scenes_each_scene_and_fullscreen() {
    let mut test = StressTest::at_start_screen(&two_scenes());
    assert_eq!(
        test.draw(),
        [
            "Stress test",
            "W A S D: choose  J: start",
            "Go fullscreen first: a shader costs more in it",
            "All scenes",
            "First",
            "Second",
            "Fullscreen: off",
        ]
    );
    // Nothing starts by itself.
    for _ in 0..600 {
        test.update(ON_TIME);
    }
    test.assert_at_start_screen();
    assert!(test.log.borrow().is_empty());
}

#[test]
fn all_scenes_and_one_scene_start_by_keyboard_gamepad_and_tap() {
    type Start = fn(&mut StressTest);
    let all: [Start; 3] = [
        |t| t.press(input::ACTION_BTN1),
        |t| t.press_on(InputSource::Gamepad, input::ACTION_BTN1),
        |t| t.tap("All scenes"),
    ];
    for start in all {
        let mut test = StressTest::at_start_screen(&two_scenes());
        start(&mut test);
        let results = test.finish(on_time_up_to(99));
        let limit = "under 100 things, 20.00 ms";
        assert_eq!(
            below_engine(&results),
            [format!("First: {limit}"), format!("Second: {limit}")]
        );
    }
    // "Second" is below "All scenes".
    let second: [Start; 3] = [
        |t| {
            t.press(input::ACTION_DOWN);
            t.press(input::ACTION_BTN1);
        },
        |t| {
            t.press_on(InputSource::Gamepad, input::ACTION_DOWN);
            t.press_on(InputSource::Gamepad, input::ACTION_BTN1);
        },
        |t| t.tap("Second"),
    ];
    for start in second {
        let mut test = StressTest::at_start_screen(&two_scenes());
        start(&mut test);
        let results = test.finish(on_time_up_to(99));
        assert_eq!(
            below_engine(&results),
            ["Second: under 100 things, 20.00 ms"]
        );
    }
}

/// Every button can be reached with the directions, and none leads off the
/// list.
#[test]
fn the_directions_stay_on_the_list() {
    use input::{ACTION_DOWN, ACTION_LEFT, ACTION_RIGHT, ACTION_UP};
    let mut test = StressTest::at_start_screen(&two_scenes());
    for (action, picked) in [
        (ACTION_UP, 1),
        (ACTION_LEFT, 1),
        (ACTION_RIGHT, 2),
        (ACTION_RIGHT, 2),
        (ACTION_DOWN, 4),
        (ACTION_DOWN, 4),
        (ACTION_LEFT, 3),
        (ACTION_UP, 1),
    ] {
        test.press(action);
        assert_eq!(test.eval::<i64>("State.picked"), picked);
    }
}

#[test]
fn fullscreen_is_switched_from_the_start_screen_and_starts_nothing() {
    let mut test = StressTest::at_start_screen(&two_scenes());
    test.tap("Fullscreen: off");
    assert!(test.game.link().fullscreen.get());
    assert_eq!(test.draw()[2], "All scenes", "still asks for fullscreen");
    test.press(input::ACTION_RIGHT);
    test.press(input::ACTION_DOWN);
    test.press(input::ACTION_BTN1);
    assert!(!test.game.link().fullscreen.get());
    test.assert_at_start_screen();
}

/// A browser gives a finger fullscreen only once it lifts, and refuses a
/// gamepad: asking anyway would leave the engine with the wrong state.
#[test]
fn in_a_browser_fullscreen_waits_for_the_lift_and_refuses_a_gamepad() {
    let mut test = StressTest::at_start_screen(&two_scenes());
    test.eval::<()>("(function() neko.PLATFORM = 'web' end)()");
    let (x, y) = test.button("Fullscreen");
    let finger = InputState::with_mouse_for_test(x, y, true);
    test.set_input(finger.with_left_button_for_test(true, true, false));
    test.update(ON_TIME);
    assert!(!test.game.link().fullscreen.get());
    test.set_input(finger.with_left_button_for_test(false, false, true));
    test.update(ON_TIME);
    assert!(test.game.link().fullscreen.get());

    test.press_on(InputSource::Gamepad, input::ACTION_RIGHT);
    test.press_on(InputSource::Gamepad, input::ACTION_DOWN);
    test.press_on(InputSource::Gamepad, input::ACTION_BTN1);
    assert!(test.game.link().fullscreen.get());
    test.press(input::ACTION_BTN1);
    assert!(!test.game.link().fullscreen.get());
}

#[test]
fn an_android_game_has_no_fullscreen_button_and_no_key_names() {
    let mut test = StressTest::at_start_screen(&two_scenes());
    test.eval::<()>("(function() neko.PLATFORM = 'android' end)()");
    assert_eq!(
        test.draw(),
        [
            "Stress test",
            "Tap to start",
            "All scenes",
            "First",
            "Second"
        ]
    );
    test.tap("First");
    assert_eq!(test.draw()[3..], ["Skip", "End"]);
}

#[test]
fn a_tap_that_slides_off_its_button_does_nothing() {
    let mut test = StressTest::at_start_screen(&two_scenes());
    let (first, second) = (test.button("First"), test.button("Second"));
    test.drag(first, second);
    test.drag((0, 0), first);
    test.assert_at_start_screen();
}

#[test]
fn a_skipped_scene_is_marked_and_the_run_goes_on() {
    let skips: [fn(&mut StressTest); 3] = [
        |t| t.press(input::ACTION_BTN3),
        |t| t.press_on(InputSource::Gamepad, input::ACTION_BTN3),
        |t| t.tap("Skip"),
    ];
    for skip in skips {
        let mut test = StressTest::start_after(&two_scenes(), &["First", "Second"]);
        test.run_to("First");
        skip(&mut test);
        let results = test.finish(on_time_up_to(99));
        assert_eq!(
            below_engine(&results),
            ["First: skipped", "Second: under 100 things, 20.00 ms"]
        );
        assert_eq!(*test.log.borrow(), results);
    }
}

#[test]
fn ending_the_run_shows_the_results_so_far() {
    let ends: [fn(&mut StressTest); 3] = [
        |t| t.press(input::ACTION_BTN2),
        |t| t.press_on(InputSource::Gamepad, input::ACTION_BTN2),
        |t| t.tap("End"),
    ];
    for end in ends {
        let mut test = StressTest::start_after(&two_scenes(), &["First", "Second"]);
        test.run_to("Second");
        end(&mut test);
        let results = test.results();
        assert_eq!(
            below_engine(&results),
            ["First: 100 things, 16.67 ms", "Ended during Second"]
        );
        assert_eq!(*test.log.borrow(), results);
    }
}

/// A finger that taps twice where it tapped once, in the last scene, where
/// the first tap leads to the results.
#[test]
fn a_double_tap_on_skip_or_end_does_not_close_the_results() {
    for label in ["Skip", "End"] {
        let mut test = StressTest::start_after(&two_scenes(), &["First"]);
        test.run_to("First");
        let at = test.button(label);
        test.drag(at, at);
        assert!(test.finished(), "{label}");
        test.drag(at, at);
        assert!(test.draw()[0].starts_with("nekomata "), "{label}");
        test.tap("Back");
        test.assert_at_start_screen();
    }
}

const LEFT_FULLSCREEN: &str = "WARNING: fullscreen was left during the run";

/// Starts a run in fullscreen, and leaves it for a while in the first scene.
fn leaves_fullscreen(platform: &str) -> StressTest {
    let mut test = StressTest::start_after(&two_scenes(), &["First", "Second"]);
    test.eval::<()>(&format!("(function() neko.PLATFORM = '{platform}' end)()"));
    test.game.link().fullscreen.set(true);
    test.run_to("First");
    test.game.link().fullscreen.set(false);
    test.update(ON_TIME);
    test.game.link().fullscreen.set(true);
    test
}

#[test]
fn leaving_fullscreen_during_the_run_is_the_last_line_of_the_results() {
    let results = leaves_fullscreen("linux").finish(on_time_up_to(99));
    assert_eq!(results.len(), 4, "{results:#?}");
    assert!(!results[0].contains("fullscreen"), "{results:#?}");
    assert_eq!(results[3], LEFT_FULLSCREEN);

    let mut ended = leaves_fullscreen("linux");
    ended.press(input::ACTION_BTN2);
    let results = ended.results();
    assert_eq!(
        below_engine(&results),
        ["Ended during First", LEFT_FULLSCREEN]
    );
    assert_eq!(*ended.log.borrow(), results);
}

/// One that was never in fullscreen says so in its first line, and an
/// Android game always covers the screen.
#[test]
fn only_a_run_that_began_in_fullscreen_can_leave_it() {
    let results = leaves_fullscreen("android").finish(on_time_up_to(99));
    assert_eq!(results.len(), 3, "{results:#?}");

    let mut test = StressTest::start_after(&two_scenes(), &["First"]);
    let results = test.finish(on_time_up_to(99));
    assert!(results[0].ends_with("not in fullscreen"), "{results:#?}");
    assert_eq!(results.len(), 2, "{results:#?}");
}

#[test]
fn the_display_check_can_be_skipped() {
    let mut test = StressTest::start_after(&two_scenes(), &["First"]);
    test.press(input::ACTION_BTN3);
    let results = test.finish(|_| LATE);
    assert_eq!(
        below_engine(&results),
        [
            "Display check: skipped",
            "First: under 100 things, 20.00 ms"
        ]
    );
}

#[test]
fn ending_the_run_during_the_display_check_still_names_the_engine() {
    let mut test = StressTest::start_after(&two_scenes(), &["First"]);
    test.press(input::ACTION_BTN2);
    assert_eq!(
        below_engine(&test.results()),
        ["Ended during the display check"]
    );
}

/// A scene that is left early stops what it started, as one that is over
/// does.
#[test]
fn a_scene_that_is_skipped_or_ended_cleans_up_once() {
    for action in [input::ACTION_BTN3, input::ACTION_BTN2] {
        let mut test = StressTest::start_after(&two_scenes(), &["First"]);
        test.run_to("First");
        test.press(action);
        assert!(test.finished());
        let calls: Vec<String> = test.eval("Calls");
        assert_eq!(calls, ["enter", "load 100", "exit after updates"]);
    }
}

/// The same with the two real scenes that leave something in the engine.
#[test]
fn leaving_early_silences_the_voices_and_turns_the_shader_off() {
    for leave in [input::ACTION_BTN3, input::ACTION_BTN2] {
        let mut test = StressTest::start(&["Voices"]);
        test.run_to("Voices");
        engine().render_for_test(1);
        assert!(!engine().held_voices().is_empty());
        test.press(leave);
        assert!(test.finished());
        engine().render_for_test(SAMPLE_RATE as usize);
        assert_eq!(engine().sounding_for_test(), 0);
        drop(test); // it holds the engine

        let mut test = StressTest::start(&["Shader"]);
        let shader = test.game.link().shader.clone();
        test.run_to("Shader");
        assert_eq!(shader.borrow().requested_for_test(), Some(Some("rounds")));
        test.press(leave);
        assert!(test.finished());
        assert_eq!(shader.borrow().requested_for_test(), Some(None));
    }
}

/// F5 leaves a scene without its `exit`, and the engine keeps the shader.
#[test]
fn a_reset_clears_the_shader() {
    let mut test = StressTest::start(&[]);
    test.eval::<()>(
        "(function()
           Shader = 'still on'
           gfx.shader_set = function(name) Shader = name end
           _init()
         end)()",
    );
    assert_eq!(test.eval::<Option<String>>("Shader"), None);
}

/// One press is one step: none that starts a run skips its first scene, and
/// none that leaves the results starts a run.
#[test]
fn a_press_never_acts_on_the_next_screen() {
    let mut test = StressTest::at_start_screen(&two_scenes());
    let start = test.button("All scenes");
    test.drag(start, start);
    test.drag(start, start);
    assert_eq!(test.draw()[0], "Checking the display");
    assert!(test.log.borrow().is_empty());

    test.press(input::ACTION_BTN2);
    assert!(test.finished());
    test.press(input::ACTION_BTN1);
    test.assert_at_start_screen();

    test.press(input::ACTION_BTN1);
    assert_eq!(test.draw()[0], "Checking the display");
    test.press(input::ACTION_BTN2);
    test.tap("Back");
    test.assert_at_start_screen();
    test.press_on(InputSource::Gamepad, input::ACTION_BTN1);
    test.press_on(InputSource::Gamepad, input::ACTION_BTN2);
    test.press_on(InputSource::Gamepad, input::ACTION_BTN1);
    test.assert_at_start_screen();
}
