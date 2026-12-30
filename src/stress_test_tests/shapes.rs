use super::{StressTest, assert_just_below, limit_of, on_time_up_to};

/// Draws the running scene with `gfx` functions that note their calls, and
/// gives each one's name and size: how far it reaches right and down.
const DRAWN_SHAPES: &str = r#"(function()
  local drawn = {}
  local function note(name, width, height)
    drawn[#drawn + 1] = string.format("%s %d x %d", name, width, height)
  end
  gfx.rect_fill = function(_, _, w, h) note("rectangle", w, h) end
  gfx.circ_fill = function(_, _, r) note("circle", 2 * r, 2 * r) end
  gfx.line = function(x1, y1, x2, y2) note("line", x2 - x1, y2 - y1) end
  gfx.tri_fill = function(x1, y1, x2, y2, x3, y3)
    note("triangle", math.max(x1, x2, x3) - math.min(x1, x2, x3), math.max(y1, y2, y3) - math.min(y1, y2, y3))
  end
  require("run").draw_scene(State.run)
  return drawn
end)()"#;

#[test]
fn the_shapes_scene_finds_its_limit() {
    let results = StressTest::start(&["Shapes"]).finish(on_time_up_to(1234));
    assert_just_below(limit_of("Shapes", "shapes", &results), 1234);
}

#[test]
fn the_shapes_scene_draws() {
    StressTest::start(&["Shapes"]).draw_scene(5);
}

#[test]
fn the_shapes_scene_takes_turns_between_four_shapes_of_fixed_sizes() {
    let mut test = StressTest::start(&["Shapes"]);
    test.draw_scene(1);
    let load = test.load() as usize;
    let drawn: Vec<String> = test.eval(DRAWN_SHAPES);
    let turns = [
        "rectangle 16 x 16",
        "circle 16 x 16",
        "line 16 x 16",
        "triangle 16 x 16",
    ];
    let expected: Vec<_> = turns.into_iter().cycle().take(load).collect();
    assert_eq!(drawn, expected);
}
