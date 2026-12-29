use super::{StressTest, assert_just_below, limit_of, on_time_up_to};

#[test]
fn the_lua_work_scene_finds_its_limit() {
    let results = StressTest::start(&["Lua work"]).finish(on_time_up_to(2345));
    assert_just_below(limit_of("Lua work", "points", &results), 2345);
}

#[test]
fn the_lua_work_scene_draws_only_the_readout() {
    let mut test = StressTest::start(&["Lua work"]);
    test.draw_scene(5);
    // `gfx` has no functions here, so any drawing would raise.
    test.eval::<()>("require('scenes.lua_work').draw(State.run.data)");
}

/// 20,000 frames are over 5 minutes at 60 fps, longer than the scene runs.
/// The points take up to 10,000 of them to settle into circling. One that
/// came to rest or flew off could end up as a number that is cheaper or
/// dearer to work with.
#[test]
fn the_points_keep_moving_and_stay_in_range_however_long_a_step_runs() {
    let mut test = StressTest::start(&["Lua work"]);
    let (farthest, slowest, fastest): (f64, f64, f64) = test.eval(
        "(function()
           local scene = require('scenes.lua_work')
           local data = { rng = require('rng').new() }
           if scene.enter then scene.enter(data) end
           scene.set_load(data, 50)
           local farthest, slowest, fastest = 0, math.huge, 0
           for frame = 1, 20000 do
             scene.update(data)
             for _, point in ipairs(data.points) do
               local speed = math.sqrt(point.vx ^ 2 + point.vy ^ 2)
               assert(speed == speed and point.x == point.x and point.y == point.y)
               farthest = math.max(farthest, math.abs(point.x), math.abs(point.y))
               fastest = math.max(fastest, speed)
               if frame > 10000 then slowest = math.min(slowest, speed) end
             end
           end
           return farthest, slowest, fastest
         end)()",
    );
    assert!(farthest < 400.0, "a point went as far as {farthest}");
    assert!(fastest < 10.0, "a point went as fast as {fastest}");
    assert!(slowest > 1.0, "a point slowed down to {slowest}");
}
