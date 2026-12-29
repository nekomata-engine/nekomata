use super::{ON_TIME, StressTest, assert_just_below, limit_of, on_time_up_to};

/// Draws the running scene, and gives every `gfx.spr` call's sprite, x and y.
const DRAWN: &str = r#"(function()
  local drawn = {}
  gfx.spr = function(index, x, y) drawn[#drawn + 1] = { index, x, y } end
  require("run").draw_scene(State.run)
  return drawn
end)()"#;

fn drawn(test: &mut StressTest) -> Vec<[i64; 3]> {
    test.eval(DRAWN)
}

#[test]
fn the_sprites_scene_finds_its_limit() {
    let results = StressTest::start(&["Sprites"]).finish(on_time_up_to(1234));
    assert_just_below(limit_of("Sprites", "sprites", &results), 1234);
}

/// Through its first load, a higher one, and a lower one after a failure.
#[test]
fn the_sprites_scene_draws_each_of_its_sprites_with_a_call() {
    let mut test = StressTest::start(&["Sprites"]);
    test.draw_scene(1);
    let mut loads = Vec::new();
    test.run_to_end(on_time_up_to(600), |test| {
        let load = test.load();
        if loads.last() == Some(&load) {
            return;
        }
        loads.push(load);
        let drawn = drawn(test);
        assert_eq!(drawn.len() as i64, load);
        assert!(drawn.iter().all(|[index, ..]| [1, 2].contains(index)));
    });
    assert_eq!(loads[..3], [500, 750, 525]);
}

/// In 340 frames even the slowest sprite crosses the screen and comes back
/// in on the other side, on both axes.
#[test]
fn a_sprite_moves_in_a_straight_line_and_wraps_at_the_edges() {
    // From just outside one edge to the other.
    const AROUND: [i64; 2] = [320 + 16, 180 + 16];
    let mut test = StressTest::start(&["Sprites"]);
    test.draw_scene(1);
    // A step long enough for the whole test, so that the load stays the same.
    test.eval::<()>("(function() State.run.search.seconds = -10 end)()");
    let first = drawn(&mut test);
    test.update(ON_TIME);
    let mut before = drawn(&mut test);
    let turn = |axis: usize, by: i64| by.rem_euclid(AROUND[axis]);
    let speeds: Vec<[i64; 2]> = first
        .iter()
        .zip(&before)
        .map(|(a, b)| [0, 1].map(|axis| turn(axis, b[axis + 1] - a[axis + 1])))
        .collect();
    let mut wraps = vec![[0; 2]; before.len()];
    for _ in 0..340 {
        test.update(ON_TIME);
        let after = drawn(&mut test);
        assert_eq!(after.len(), before.len());
        for (i, (a, b)) in before.iter().zip(&after).enumerate() {
            for axis in [0, 1] {
                let moved = b[axis + 1] - a[axis + 1];
                let speed = speeds[i][axis];
                assert_eq!(turn(axis, moved), speed, "sprite {i} turned");
                let [low, high] = [speed, AROUND[axis] - speed];
                assert!((1..=3).contains(&low.min(high)), "sprite {i}: {speed}");
                assert!((-16..=AROUND[axis] - 16).contains(&b[axis + 1]));
                wraps[i][axis] += i32::from(moved.abs() > 3);
            }
        }
        before = after;
    }
    assert!(wraps.iter().flatten().all(|&n| n > 0), "{wraps:?}");
}

/// The first sprites are the ones the seed 612 gives, on any day: a seed
/// taken from the clock would move them. Worked out by hand from the scene's
/// description, two frames after their start at 29, 73, at 162, 11 and at 88, 12.
#[test]
fn every_run_draws_the_same_sprites() {
    let mut test = StressTest::start(&["Sprites"]);
    test.draw_scene(1);
    let picture = drawn(&mut test);
    assert_eq!(picture[..3], [[2, 27, 69], [1, 156, 13], [2, 84, 8]]);
    // Again in the same game, and in one started afresh.
    test.run(&["Sprites"]);
    test.draw_scene(1);
    assert_eq!(drawn(&mut test), picture);
    drop(test); // it holds the engine
    let mut test = StressTest::start(&["Sprites"]);
    test.draw_scene(1);
    assert_eq!(drawn(&mut test), picture);
}
