use super::{ON_TIME, StressTest, assert_just_below, limit_of, on_time_up_to};

/// Draws the running scene, and gives the numbers of its one
/// `gfx.tri_batch` call, 16 a triangle.
const DRAWN: &str = r#"(function()
  local drawn
  gfx.tri_batch = function(triangles, options)
    assert(not drawn, "a second batch")
    assert(options.sheet, "no texture")
    drawn = triangles
  end
  require("run").draw_scene(State.run)
  return drawn
end)()"#;

fn drawn(test: &mut StressTest) -> Vec<[f64; 16]> {
    let numbers: Vec<f64> = test.eval(DRAWN);
    let (triangles, rest) = numbers.as_chunks();
    assert!(rest.is_empty());
    triangles.to_vec()
}

/// A triangle's corners: x, y and distance.
fn corners(triangle: &[f64; 16]) -> [[f64; 3]; 3] {
    [0, 5, 10].map(|at| [triangle[at], triangle[at + 1], triangle[at + 2]])
}

#[test]
fn the_triangles_scene_finds_its_limit() {
    let results = StressTest::start(&["Triangles"]).finish(on_time_up_to(1234));
    assert_just_below(limit_of("Triangles", "triangles", &results), 1234);
}

#[test]
fn the_triangles_scene_draws() {
    StressTest::start(&["Triangles"]).draw_scene(5);
}

/// Through its first load, a higher one, and a lower one after a failure,
/// which has to leave nothing behind in the table.
#[test]
fn the_triangles_scene_draws_all_its_triangles_in_one_batch() {
    let mut test = StressTest::start(&["Triangles"]);
    test.draw_scene(1);
    let mut loads = Vec::new();
    test.run_to_end(on_time_up_to(250), |test| {
        let load = test.load();
        if loads.last() != Some(&load) {
            loads.push(load);
            assert_eq!(drawn(test).len() as i64, load);
        }
    });
    assert_eq!(loads[..3], [200, 300, 210]);
}

/// New tables for every triangle would measure the garbage collector too.
#[test]
fn the_triangles_scene_reuses_its_tables() {
    let mut test = StressTest::start(&["Triangles"]);
    test.draw_scene(1);
    let kilobytes: f64 = test.eval(
        "(function()
           local scene, data = State.run.scene, State.run.data
           gfx.tri_batch = function() end
           collectgarbage()
           collectgarbage('stop')
           local before = collectgarbage('count')
           for _ = 1, 100 do scene.update(data); scene.draw(data) end
           local made = collectgarbage('count') - before
           collectgarbage('restart')
           return made
         end)()",
    );
    // One table a triangle would be over 1000 KB, and a new batch every frame
    // more. LuaJIT's compiled code counts too, and takes about 12 KB.
    assert!(kilobytes < 100.0, "{kilobytes} KB in 100 frames");
}

/// A triangle outside the screen would be cheaper to draw. In 850 frames
/// even the slowest crosses its box on every axis.
#[test]
fn every_triangle_stays_small_and_on_the_screen_and_every_corner_moves() {
    let mut test = StressTest::start(&["Triangles"]);
    test.draw_scene(1);
    // A step long enough for the whole test, so that the load stays the same.
    test.eval::<()>("(function() State.run.search.seconds = -20 end)()");
    let mut before = drawn(&mut test);
    for _ in 0..850 {
        test.update(ON_TIME);
        let after = drawn(&mut test);
        assert_eq!(after.len(), before.len());
        for (old, new) in before.iter().zip(&after) {
            let now = corners(new);
            for ([x, y, distance], then) in now.into_iter().zip(corners(old)) {
                assert!((0.0..=320.0).contains(&x), "x {x}");
                assert!((0.0..=180.0).contains(&y), "y {y}");
                assert!((9.0..=21.0).contains(&distance), "distance {distance}");
                assert_ne!([x, y, distance], then);
            }
            for axis in [0, 1] {
                let places = now.map(|corner| corner[axis]);
                let size = places.into_iter().fold(f64::MIN, f64::max)
                    - places.into_iter().fold(f64::MAX, f64::min);
                assert!(size < 20.0, "{size} pixels on axis {axis}");
            }
        }
        before = after;
    }
}

/// The first triangle two frames after its start, worked out by hand from the
/// scene's description, with the seed 612: from (2.84, -4.22, 17.62) at
/// 184 degrees, it moves by (-0.06, -0.04, 0.06) and 1 degree a frame.
#[test]
fn every_run_draws_the_same_triangles_as_the_description_says() {
    let mut test = StressTest::start(&["Triangles"]);
    test.draw_scene(1);
    let first = drawn(&mut test)[0];
    #[rustfmt::skip]
    let expected = [
        184.460, 55.803, 17.792, 8.0, 0.0,
        189.017, 46.683, 17.740, 0.0, 16.0,
        180.166, 46.527, 17.636, 16.0, 16.0,
    ];
    for (number, expected) in first.into_iter().zip(expected) {
        assert!((number - expected).abs() < 0.001, "{first:?}");
    }
    let tint: f64 = test.eval("gfx.COLOR_TRUE_WHITE");
    assert_eq!(first[15], tint);
}
