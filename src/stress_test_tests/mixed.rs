use super::shader::same_program;
use super::{ON_TIME, StressTest, assert_just_below, limit_of, on_time_up_to};
use crate::audio_engine::{Event, engine};
use crate::input;
use crate::synth::SAMPLE_RATE;

/// A run of the mixed scene, up to its first frame, on an engine that
/// played nothing before.
fn start() -> StressTest {
    let mut test = StressTest::start(&["Mixed"]);
    engine().install_part_renderers_for_test();
    engine().set_sequencing_paused(false);
    engine().post(Event::StopAll);
    engine().render_for_test(SAMPLE_RATE as usize);
    assert_eq!(engine().sounding_for_test(), 0);
    test.draw_scene(1);
    test
}

/// The loudest sample the mixer gives in the next `seconds`.
fn peak(seconds: usize) -> f32 {
    let samples = engine().render_for_test(SAMPLE_RATE as usize * seconds);
    samples.iter().fold(0.0, |peak, s| s.abs().max(peak))
}

fn shader(test: &StressTest) -> Option<String> {
    let shader = test.game.link().shader.clone();
    let shader = shader.borrow();
    let requested = shader.requested_for_test().expect("no shader was ever set");
    requested.map(str::to_owned)
}

/// Checks that the scene left neither its song nor its shader on.
#[track_caller]
fn assert_all_stopped(test: &StressTest) {
    assert_eq!(shader(test), None);
    // The song's last notes and their echoes fade first.
    engine().render_for_test(SAMPLE_RATE as usize * 10);
    assert_eq!(engine().sounding_for_test(), 0);
    let peak = peak(1);
    assert!(peak < 0.001, "still sounds, at {peak}");
}

/// Draws the running scene with `gfx` functions that count their calls.
/// Gives the sprites, the rectangles and the labels.
const DRAWN: &str = r#"(function()
  local sprites, rectangles, labels = 0, 0, {}
  gfx.spr = function() sprites = sprites + 1 end
  gfx.rect_fill = function() rectangles = rectangles + 1 end
  gfx.text = function(text) labels[#labels + 1] = text end
  require("run").draw_scene(State.run)
  return sprites, rectangles, labels
end)()"#;

#[test]
fn the_mixed_scene_finds_its_limit() {
    let results = StressTest::start(&["Mixed"]).finish(on_time_up_to(1234));
    assert_just_below(limit_of("Mixed", "enemies", &results), 1234);
}

#[test]
fn an_enemy_is_a_sprite_with_a_health_bar_and_every_10th_has_a_label() {
    let mut test = start();
    let load = test.load() as usize;
    let (sprites, rectangles, labels): (usize, usize, Vec<String>) = test.eval(DRAWN);
    assert_eq!(sprites, load);
    assert_eq!(rectangles, 2 * load);
    assert_eq!(labels.len(), load / 10);
    for label in labels {
        assert_eq!(label.chars().count(), 16, "{label:?}");
    }
}

#[test]
fn every_5th_enemy_makes_a_new_table_each_frame() {
    let mut test = start();
    let load = test.load() as usize;
    test.eval::<()>(
        "(function()
           Before = {}
           for i, enemy in ipairs(State.run.data.enemies) do Before[i] = enemy.crowd end
         end)()",
    );
    test.update(ON_TIME);
    let new: Vec<usize> = test.eval(
        "(function()
           local new = {}
           for i, enemy in ipairs(State.run.data.enemies) do
             if enemy.crowd and enemy.crowd ~= Before[i] then new[#new + 1] = i end
           end
           return new
         end)()",
    );
    let expected: Vec<usize> = (5..=load).step_by(5).collect();
    assert_eq!(new, expected);
}

/// What the neighbour search is for. Of 100 enemies at random places in the
/// area they move in, about 22 pairs would be closer than 8 pixels: each of
/// the 4950 pairs is with a chance of 201 / (304 * 144), the share of the
/// area that a circle of 8 pixels covers.
#[test]
fn enemies_that_look_for_their_neighbours_keep_apart_and_on_the_screen() {
    let mut test = start();
    let overlapping = "(function()
        local enemies, count = State.run.data.enemies, 0
        for i = 1, 100 do
          local a = enemies[i]
          assert(a.x >= 0 and a.x <= neko.GAME_W - neko.SPRITE_SIZE, a.x)
          assert(a.y >= 0 and a.y <= neko.GAME_H - neko.SPRITE_SIZE, a.y)
          for j = i + 1, 100 do
            local b = enemies[j]
            if (a.x - b.x) ^ 2 + (a.y - b.y) ^ 2 < 8 ^ 2 then count = count + 1 end
          end
        end
        return count
      end)()";
    let mut pairs = 0;
    for _ in 0..10 {
        for _ in 0..30 {
            test.update(ON_TIME);
        }
        pairs += test.eval::<usize>(overlapping);
    }
    assert!(pairs < 10 * 22 / 4, "{pairs} pairs overlap at 10 times");
}

/// With as many enemies in a swarm whatever the load, the neighbours each
/// one finds stay as many too.
#[test]
fn an_enemy_finds_about_as_many_neighbours_at_any_load() {
    let mut test = start();
    let mut found = |load: usize| -> f64 {
        test.eval(&format!(
            "(function()
               local scene, data = require('scenes.mixed'), State.run.data
               scene.set_load(data, {load})
               local found, looks = 0, 0
               for frame = 1, 120 do
                 scene.update(data)
                 for i = 5, {load}, 5 do
                   found, looks = found + data.enemies[i].crowd.count, looks + 1
                 end
               end
               return found / looks
             end)()"
        ))
    };
    let (few, many) = (found(100), found(3000));
    assert!(few > 0.5, "{few} neighbours at 100 enemies");
    assert!(
        (many / few - 1.0).abs() < 0.25,
        "{few} neighbours at 100 enemies, {many} at 3000"
    );
}

/// Until the scene is over, on a machine that takes it to its limit and
/// back. The mixer renders the time that passes.
#[test]
fn the_mixed_scene_plays_its_song_and_keeps_its_shader_on_until_it_ends() {
    let mut test = start();
    let mut machine = on_time_up_to(120);
    let mut seconds = 0;
    while !test.finished() {
        assert_eq!(shader(&test).as_deref(), Some("light"));
        let peak = peak(1);
        assert!(peak > 0.05, "silent after {seconds} s: {peak}");
        assert!(peak < 1.0, "clips after {seconds} s: {peak}");
        for _ in 0..60 {
            if !test.finished() {
                let load = test.load();
                test.update(machine(load));
            }
        }
        seconds += 1;
    }
    assert!(seconds > 12, "over after {seconds} s");
    assert_all_stopped(&test);
}

#[test]
fn skipping_the_mixed_scene_or_ending_the_run_stops_its_song_and_shader() {
    for action in [input::ACTION_BTN3, input::ACTION_BTN2] {
        let mut test = start();
        assert_eq!(shader(&test).as_deref(), Some("light"));
        assert!(peak(1) > 0.05);
        test.press(action);
        assert!(test.finished());
        assert_all_stopped(&test);
    }
}

#[test]
fn the_light_is_one_program_on_every_platform() {
    let program = same_program("light");
    assert!(program.contains("void main()"));
}
