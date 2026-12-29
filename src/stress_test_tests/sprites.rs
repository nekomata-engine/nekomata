use super::{StressTest, assert_just_below, limit_of, on_time_up_to};

#[test]
fn the_sprites_scene_finds_its_limit() {
    let results = StressTest::start(&["Sprites"]).finish(on_time_up_to(1234));
    assert_just_below(limit_of("Sprites", "sprites", &results), 1234);
}

#[test]
fn the_sprites_scene_draws() {
    StressTest::start(&["Sprites"]).draw_scene(5);
}
