use super::{StressTest, assert_just_below, limit_of, on_time_up_to};

/// Lua that starts the scene by itself, as `scene` and its `data`.
const SCENE: &str = "
    local scene = require('scenes.memory_churn')
    local data = { rng = require('rng').new() }
    scene.enter(data)
";

#[test]
fn the_memory_churn_scene_finds_its_limit() {
    let results = StressTest::start(&["Memory churn"]).finish(on_time_up_to(1234));
    assert_just_below(limit_of("Memory churn", "tables", &results), 1234);
}

#[test]
fn the_memory_churn_scene_draws() {
    StressTest::start(&["Memory churn"]).draw_scene(5);
}

/// Against the memory that as many tables take when they are all kept: a
/// table that the Lua VM optimised away, or a string it already had, would
/// take less.
#[test]
fn every_table_of_the_memory_churn_takes_new_memory_each_frame() {
    let mut test = StressTest::start(&["Memory churn"]);
    let (churned, kept): (f64, f64) = test.eval(&format!(
        "(function()
           {SCENE}
           local LOAD, FRAMES = 1000, 20
           scene.set_load(data, LOAD)
           scene.update(data)
           local all = {{}}
           for i = 1, LOAD * FRAMES do all[i] = false end
           collectgarbage()
           collectgarbage('stop')
           local before = collectgarbage('count')
           for _ = 1, FRAMES do scene.update(data) end
           local churned = collectgarbage('count') - before
           before = collectgarbage('count')
           for i = 1, LOAD * FRAMES do
             all[i] = {{ a = i, b = i, c = string.format('kept%08d', i), d = {{ e = i, f = i }} }}
           end
           local kept = collectgarbage('count') - before
           collectgarbage('restart')
           return churned, kept
         end)()"
    ));
    assert!(
        churned > kept * 0.95,
        "{churned} KB of tables made, where {kept} KB were due"
    );
}

/// The same 200 tables from the first frame to the last, whatever the load.
#[test]
fn the_memory_churn_keeps_the_same_200_tables_alive() {
    let mut test = StressTest::start(&["Memory churn"]);
    let kept: usize = test.eval(&format!(
        "(function()
           {SCENE}
           local first = {{}}
           for i, item in ipairs(data.kept) do first[i] = item end
           for _, load in ipairs({{ 500, 750, 500 }}) do
             scene.set_load(data, load)
             scene.update(data)
           end
           for i, item in ipairs(data.kept) do assert(item == first[i]) end
           assert(#first == #data.kept)
           return #first
         end)()"
    ));
    assert_eq!(kept, 200);
}
