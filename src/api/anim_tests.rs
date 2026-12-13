//! Seam 1 for the `anim` core: Lua chunks call `anim.frame` and
//! `anim.events` in the engine's real Lua state, as a game would.

use super::*;

/// Runs `body` after the engine API and a few helpers are installed:
/// `eq(got, want, label)`, `list(t)` (a list rendered as `"a,b"`) and
/// `WALK`, a three-frame `loop` animation of 125 + 250 + 125 ms.
fn run(body: &str) {
    let lua = Lua::new();
    setup_api_lua55(&lua);
    let prelude = r#"
      local function eq(got, want, label)
        assert(got == want, label .. ": expected " .. tostring(want) .. ", got " .. tostring(got))
      end
      local function list(t)
        local parts = {}
        for i, v in ipairs(t) do parts[i] = tostring(v) end
        return table.concat(parts, ",")
      end
      local WALK = {
        mode = "loop",
        frames = {
          { spr = 10, ms = 125, event = "step" },
          { spr = 11, ms = 250 },
          { spr = 12, ms = 125, event = "land" },
        },
      }
    "#;
    lua.load(format!("{prelude}\n{body}"))
        .set_name("anim_test")
        .exec()
        .unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn frame_picks_the_frame_showing_at_t() {
    run(r#"
      eq(anim.frame(WALK, 0), 10, "start")
      eq(anim.frame(WALK, 0.1), 10, "inside first")
      eq(anim.frame(WALK, 0.125), 11, "second starts at its boundary")
      eq(anim.frame(WALK, 0.374), 11, "end of the held frame")
      eq(anim.frame(WALK, 0.375), 12, "third")
    "#);
}

#[test]
fn a_loop_wraps_at_and_around_its_cycle_boundaries() {
    run(r#"
      eq(anim.frame(WALK, 0.5), 10, "exactly one cycle")
      eq(anim.frame(WALK, 0.499), 12, "just before the wrap")
      eq(anim.frame(WALK, 0.625), 11, "second cycle")
      eq(anim.frame(WALK, 2.875), 12, "sixth cycle")
    "#);
}

#[test]
fn a_loop_wraps_negative_time_backwards() {
    run(r#"
      eq(anim.frame(WALK, -0.0625), 12, "just before zero shows the last frame")
      eq(anim.frame(WALK, -0.125), 12, "the last frame starts a frame back")
      eq(anim.frame(WALK, -0.25), 11, "inside the held frame")
      eq(anim.frame(WALK, -0.5), 10, "one whole cycle back")
      eq(anim.frame(WALK, -1e-12), 12, "a hair below zero")
    "#);
}

#[test]
fn a_loop_keeps_wrapping_at_very_large_t() {
    run(r#"
      eq(anim.frame(WALK, 1e6), 10, "a million seconds is a whole number of cycles")
      eq(anim.frame(WALK, 1e6 + 0.125), 11, "and keeps its phase")
      eq(anim.frame(WALK, 2 ^ 60), 10, "beyond integer precision")
    "#);
}

#[test]
fn a_once_animation_holds_its_last_frame_from_its_end_onward() {
    run(r#"
      local hit = { mode = "once", frames = WALK.frames }
      eq(anim.frame(hit, 0.375), 12, "last frame")
      eq(anim.frame(hit, 0.5), 12, "at its end")
      eq(anim.frame(hit, 7), 12, "long after")
      eq(anim.frame(hit, 1e300), 12, "far after")
      eq(anim.frame(hit, -1), 10, "before it starts shows the first frame")
    "#);
}

#[test]
fn events_fire_when_their_frame_starts_at_the_start_of_a_range() {
    run(r#"
      eq(list(anim.events(WALK, 0, 0.1)), "step", "first frame at the range start")
      eq(list(anim.events(WALK, 0.375, 0.4)), "land", "third frame at the range start")
      eq(list(anim.events(WALK, 0.3, 0.375)), "", "a range ending on a start excludes it")
      eq(list(anim.events(WALK, 0.01, 0.3)), "", "no frame starts inside")
    "#);
}

#[test]
fn back_to_back_ranges_report_each_event_exactly_once() {
    run(r#"
      local got, t = {}, 0
      for _ = 1, 64 do
        for _, e in ipairs(anim.events(WALK, t, t + 1 / 32)) do got[#got + 1] = e end
        t = t + 1 / 32
      end
      eq(list(got), "step,land,step,land,step,land,step,land", "two seconds in 1/32 s steps")
    "#);
}

#[test]
fn a_range_spanning_several_cycles_reports_every_cycle_in_time_order() {
    run(r#"
      eq(list(anim.events(WALK, 0.2, 1.4)), "land,step,land,step,land", "2.4 cycles")
      eq(list(anim.events(WALK, -0.5, 0)), "step,land", "a whole cycle before zero")
    "#);
}

#[test]
fn a_frame_shorter_than_the_range_still_reports_its_event() {
    run(r#"
      local blink = {
        mode = "loop",
        frames = { { spr = 1, ms = 300 }, { spr = 2, ms = 1, event = "flash" }, { spr = 3, ms = 99 } },
      }
      eq(list(anim.events(blink, 0.29, 0.31)), "flash", "a 1 ms frame inside a 20 ms range")
      eq(list(anim.events(blink, 0.31, 0.71)), "flash", "and on the next cycle, 400 ms later")
    "#);
}

#[test]
fn a_once_animation_reports_only_its_first_pass() {
    run(r#"
      local hit = { mode = "once", frames = WALK.frames }
      eq(list(anim.events(hit, 0, 10)), "step,land", "one pass in a long range")
      eq(list(anim.events(hit, 0.5, 10)), "", "nothing after the end")
      eq(list(anim.events(hit, -10, 0)), "", "nothing before the start")
    "#);
}

#[test]
fn an_empty_or_backward_range_reports_nothing() {
    run(r#"
      eq(list(anim.events(WALK, 0, 0)), "", "empty range")
      eq(list(anim.events(WALK, 0.375, 0.375)), "", "empty range on a start")
      eq(list(anim.events(WALK, 1, 0)), "", "backward range")
    "#);
}

#[test]
fn an_animation_with_no_frames_shows_nothing_and_fires_nothing() {
    run(r#"
      for _, mode in ipairs({ "loop", "once" }) do
        local empty = { mode = mode, frames = {} }
        eq(anim.frame(empty, 0), nil, mode .. " frame")
        eq(anim.frame(empty, -3), nil, mode .. " frame before zero")
        eq(list(anim.events(empty, 0, 10)), "", mode .. " events")
      end
    "#);
}

#[test]
fn events_keep_their_cycle_at_very_large_t() {
    run(r#"
      eq(list(anim.events(WALK, 1e6, 1e6 + 0.5)), "step,land", "one cycle a million seconds in")
    "#);
}

#[test]
fn a_malformed_animation_or_time_raises_an_error_naming_the_problem() {
    run(r#"
      local function fails(f, want)
        local ok, err = pcall(f)
        assert(not ok, want .. ": expected an error")
        assert(tostring(err):find(want, 1, true), "expected '" .. want .. "' in: " .. tostring(err))
      end
      fails(function() anim.frame({ mode = "pingpong", frames = {} }, 0) end, "anim.frame: mode must be")
      fails(function() anim.frame({ mode = "loop" }, 0) end, "frames must be a list")
      fails(function() anim.frame({ mode = "loop", frames = { { spr = 1, ms = 0 } } }, 0) end, "frames[1].ms")
      fails(function() anim.frame({ mode = "loop", frames = { { spr = 1.5, ms = 10 } } }, 0) end, "frames[1].spr")
      fails(function() anim.events({ mode = "loop", frames = { { spr = 1, ms = 10, event = 3 } } }, 0, 1) end,
        "anim.events: frames[1].event")
      fails(function() anim.frame(WALK, 0 / 0) end, "t must be a finite number")
      fails(function() anim.events(WALK, 0, math.huge) end, "t1 must be a finite number")
      fails(function() anim.frame(WALK) end, "anim.frame")
    "#);
}
