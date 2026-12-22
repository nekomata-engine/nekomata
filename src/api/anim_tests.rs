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
fn an_animation_without_events_reports_nothing_over_any_range() {
    run(r#"
      local quiet = { mode = "loop", frames = { { spr = 1, ms = 1 } } }
      eq(list(anim.events(quiet, 0, 1e9)), "", "a billion seconds of a 1 ms loop")
      eq(list(anim.events(quiet, -1e15, 1e15)), "", "and far wider")
    "#);
}

#[test]
fn a_range_up_to_ten_thousand_cycles_reports_every_cycle() {
    run(r#"
      local n = #anim.events(WALK, 0, 5000)
      eq(n, 20000, "10000 cycles of two events")
      local hit = { mode = "once", frames = WALK.frames }
      eq(list(anim.events(hit, 0, 1e12)), "step,land", "a once animation over any range")
    "#);
}

#[test]
fn a_range_longer_than_ten_thousand_cycles_raises_an_error() {
    run(r#"
      local ok, err = pcall(anim.events, WALK, 0, 1e9)
      assert(not ok, "expected an error")
      assert(tostring(err):find("anim.events: the range spans", 1, true), tostring(err))
      assert(tostring(err):find("10000", 1, true), tostring(err))
      ok = pcall(anim.events, WALK, 0, 5000.5)
      assert(not ok, "just past the limit")
    "#);
}

#[test]
fn a_player_updated_past_ten_thousand_cycles_raises_an_error() {
    run(r#"
      local p = anim.player({ walk = WALK })
      p:play("walk")
      local ok, err = pcall(p.update, p, 1e9)
      assert(not ok, "expected an error")
      assert(tostring(err):find("the range spans", 1, true), tostring(err))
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

// The animation player (runtime/anim.lua): a clock advanced by the
// game's `dt`, looking its animation up by name on every call.

/// `SET` holds `WALK`, a `once` animation `hit` (50 + 50 ms, events on
/// both frames) and `idle`, a single 1 s frame.
const SET: &str = r#"
  local SET = {
    walk = WALK,
    hit = { mode = "once", frames = { { spr = 20, ms = 50, event = "swing" }, { spr = 21, ms = 50, event = "hit" } } },
    idle = { mode = "loop", frames = { { spr = 1, ms = 1000 } } },
  }
"#;

fn run_player(body: &str) {
    run(&format!("{SET}\n{body}"));
}

#[test]
fn a_player_shows_the_frame_its_clock_has_reached() {
    run_player(
        r#"
      local p = anim.player(SET)
      p:play("walk")
      eq(p:spr(), 10, "starts on the first frame")
      p:update(0.2)
      eq(p:spr(), 11, "0.2 s in")
      p:update(0.2)
      eq(p:spr(), 12, "0.4 s in")
      p:update(0.2)
      eq(p:spr(), 10, "wrapped to 0.1 s into the next cycle")
    "#,
    );
}

#[test]
fn playing_the_current_animation_again_keeps_its_clock() {
    run_player(
        r#"
      local p = anim.player(SET)
      p:play("walk")
      p:update(0.2)
      p:play("walk")
      eq(p:spr(), 11, "still 0.2 s in")
      eq(list(p:update(0.2)), "land", "and the clock carries on")
    "#,
    );
}

#[test]
fn a_restart_starts_the_animation_over_and_reports_its_first_event() {
    run_player(
        r#"
      local p = anim.player(SET)
      p:play("walk")
      eq(list(p:update(0.2)), "step", "the first update reports the first frame's event")
      p:play("walk", true)
      eq(p:spr(), 10, "back on the first frame")
      eq(list(p:update(0.01)), "step", "the first event again")
    "#,
    );
}

#[test]
fn switching_animations_reports_only_the_new_animations_events() {
    run_player(
        r#"
      local p = anim.player(SET)
      p:play("walk")
      p:update(0.3)
      p:play("hit")
      eq(list(p:update(0.08)), "swing,hit", "hit from its start, nothing from walk")
    "#,
    );
}

#[test]
fn update_returns_each_event_once_across_many_small_steps() {
    run_player(
        r#"
      local p = anim.player(SET)
      p:play("walk")
      local got = {}
      for _ = 1, 59 do
        for _, e in ipairs(p:update(1 / 60)) do got[#got + 1] = e end
      end
      eq(list(got), "step,land,step,land", "just under a second at 60 fps")
    "#,
    );
}

#[test]
fn speed_scales_how_far_an_update_advances() {
    run_player(
        r#"
      local p = anim.player(SET)
      eq(p.speed, 1, "speed defaults to 1")
      p:play("walk")
      p.speed = 0.5
      p:update(0.4)
      eq(p:spr(), 11, "half speed: 0.2 s in")
      p.speed = 0
      eq(list(p:update(10)), "", "speed 0 holds, as in hitstop")
      eq(p:spr(), 11, "still 0.2 s in")
      p.speed = 2
      p:update(0.1)
      eq(p:spr(), 12, "double speed: 0.4 s in")
    "#,
    );
}

#[test]
fn done_is_true_only_once_a_once_animation_reaches_its_end() {
    run_player(
        r#"
      local p = anim.player(SET)
      eq(p:done(), false, "nothing playing")
      p:play("hit")
      eq(p:done(), false, "at its start")
      p:update(0.099)
      eq(p:done(), false, "just before its end")
      p:update(0.001)
      eq(p:done(), true, "at its end")
      p:update(5)
      eq(p:done(), true, "long after")
      eq(p:spr(), 21, "holding its last frame")
      p:play("hit", true)
      eq(p:done(), false, "restarted")
      p:play("walk")
      p:update(100)
      eq(p:done(), false, "a loop is never done")
    "#,
    );
}

#[test]
fn done_with_a_name_is_true_only_once_that_animation_reaches_its_end() {
    run_player(
        r#"
      local p = anim.player(SET)
      eq(p:done("hit"), false, "nothing playing")
      p:play("hit")
      eq(p:done("hit"), false, "at its start")
      p:update(0.1)
      eq(p:done("hit"), true, "at its end")
      p:update(5)
      eq(p:done("hit"), true, "long after its end")
      eq(p:done("idle"), false, "another animation's name")
      eq(p:done(nil), true, "nil is the same as no name")
      p:play("walk")
      eq(p:done("hit"), false, "no longer the current animation")
      p:update(100)
      eq(p:done("walk"), false, "a loop is never done")
    "#,
    );
}

#[test]
fn playing_is_true_from_a_play_until_a_once_animation_reaches_its_end() {
    run_player(
        r#"
      local p = anim.player(SET)
      eq(p:playing(), false, "nothing playing")
      eq(p:playing("hit"), false, "nothing playing, named")
      p:play("hit")
      eq(p:playing(), true, "at its start")
      eq(p:playing("hit"), true, "at its start, named")
      eq(p:playing("idle"), false, "another animation's name")
      p.speed = 0
      p:update(10)
      eq(p:playing("hit"), true, "frozen by speed 0")
      p.speed = 1
      p:update(0.099)
      eq(p:playing("hit"), true, "just before its end")
      p:update(0.001)
      eq(p:playing("hit"), false, "at its end")
      eq(p:playing(), false, "holding its last frame is not playing")
      p:update(5)
      eq(p:playing("hit"), false, "long after its end")
      p:play("hit", true)
      eq(p:playing("hit"), true, "restarted")
      p:play("walk")
      p:update(100)
      eq(p:playing("walk"), true, "a loop plays on")
      eq(p:playing(nil), true, "nil is the same as no name")
      eq(p:playing("hit"), false, "no longer the current animation")
    "#,
    );
}

#[test]
fn a_player_before_its_first_play_shows_nothing() {
    run_player(
        r#"
      local p = anim.player(SET)
      eq(p:spr(), nil, "no sprite")
      eq(list(p:update(1)), "", "no events")
    "#,
    );
}

#[test]
fn playing_an_unknown_animation_raises_an_error_listing_the_known_ones() {
    run_player(
        r#"
      local p = anim.player(SET)
      local ok, err = pcall(p.play, p, "wlak")
      assert(not ok, "expected an error")
      err = tostring(err)
      assert(err:find('"wlak"', 1, true), err)
      assert(err:find("hit, idle, walk", 1, true), err)
    "#,
    );
}

#[test]
fn asking_done_or_playing_of_an_unknown_animation_raises_an_error_at_the_caller() {
    run_player(
        r#"
      local p = anim.player(SET)
      p:play("hit")
      for _, method in ipairs({ "done", "playing" }) do
        local ok, err = pcall(function() p[method](p, "hti") end)
        assert(not ok, method .. ": expected an error")
        err = tostring(err)
        assert(err:find('"hti"', 1, true), err)
        assert(err:find("hit, idle, walk", 1, true), err)
        assert(err:find("anim_test", 1, true), method .. ": raised at the caller: " .. err)
      end
    "#,
    );
}
