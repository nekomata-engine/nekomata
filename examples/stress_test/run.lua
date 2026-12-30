-- A run: the display check, then one scene after another, each at the loads
-- its search asks for (limit.lua), and the lines of the results. It draws
-- only what the scene itself draws.
--
-- A run is a plain table. What the drawing reads of it:
--   scene     the scene running now, nil during the display check and once the
--             run is finished. Holding it is safe: a live reload updates a
--             module's table in place
--   search    the search for its limit, with the `load` it is at
--   frame_ms  the smoothed frame time
--   lines     the results so far
--   warnings  which of them are warnings: true at the line's place
--   finished  true once `lines` is complete

local Limit = require("limit")
local Platform = require("platform")
local Rng = require("rng")

local Run = {}

-- Weight of the newest frame in the frame time on screen.
local FRAME_SMOOTHING = 0.05

-- Adds a line to the results and logs it at once, so that a crash later
-- doesn't lose it, and the log says exactly what the screen does.
local function report(run, line)
  run.lines[#run.lines + 1] = line
  print(line)
end

local function warn(run, line)
  report(run, "WARNING: " .. line)
  run.warnings[#run.lines] = true
end

-- Reports the engine, the machine's kind and what makes the numbers not count.
local function report_engine(run)
  local lua_vm = _VERSION == "Lua 5.5" and "lua55" or "luajit"
  local parts = { "nekomata " .. neko.VERSION, neko.PLATFORM, lua_vm }
  if neko.IS_DEV then parts[#parts + 1] = "dev mode" end
  run.covers_screen = Platform.covers_screen()
  if not run.covers_screen then parts[#parts + 1] = "not in fullscreen" end
  report(run, table.concat(parts, ", "))
end

local function describe_result(scene, search)
  local under = search.outcome == "under" and "under " or ""
  local line = string.format("%s: %s%d %s, %.2f ms", scene.name, under, search.limit, scene.unit, search.limit_ms)
  if search.outcome == "cap" then line = line .. ", reached its cap" end
  return line
end

-- Leaves the running scene, whether or not it found its limit.
local function leave_scene(run)
  local scene = run.scene
  if scene and scene.exit then scene.exit(run.data) end
  run.scene = nil
  run.data = nil
end

-- Notes when the game no longer covers the screen it covered when the run's
-- first line was written.
local function watch_screen(run)
  if run.covers_screen and not Platform.covers_screen() then run.left_fullscreen = true end
end

local function finish(run)
  watch_screen(run)
  if run.left_fullscreen then warn(run, "fullscreen was left during the run") end
  run.finished = true
end

-- Starts the next scene of the run, or ends the run after the last one.
local function next_scene(run)
  run.position = run.position + 1
  local scene = run.scenes[run.position]
  if not scene then
    finish(run)
    return
  end
  run.scene = scene
  -- What the last scene left behind isn't this one's to clean up.
  collectgarbage()
  run.data = { rng = Rng.new() }
  run.search = Limit.new(scene.start_load, scene.cap)
  if scene.enter then scene.enter(run.data) end
  scene.set_load(run.data, run.search.load)
end

-- Starts a run of `scenes`, in that order.
function Run.new(scenes)
  return {
    scenes = scenes,
    position = 0,
    -- The display check is a search with no load to add.
    search = Limit.new(0, 0),
    frame_ms = 1000 / 60,
    lines = {},
    warnings = {},
    covers_screen = false, -- when the line about the engine was written
    left_fullscreen = false, -- since then
    finished = false,
  }
end

local function finish_display_check(run)
  if run.search.outcome == "under" then
    warn(run, string.format("this display or browser doesn't hold 60 fps (%.2f ms)", run.search.limit_ms))
  end
  report_engine(run)
  next_scene(run)
end

-- Goes on to the next scene without this one's limit, or to the first one
-- without the display check.
function Run.skip(run)
  if run.finished then return end
  if run.scene then
    report(run, run.scene.name .. ": skipped")
    leave_scene(run)
  else
    report_engine(run)
    report(run, "Display check: skipped")
  end
  next_scene(run)
end

-- Ends the run now, with the results so far.
function Run.stop(run)
  if run.finished then return end
  if not run.scene then report_engine(run) end
  report(run, "Ended during " .. (run.scene and run.scene.name or "the display check"))
  leave_scene(run)
  finish(run)
end

-- Runs one frame, after one that took `dt` seconds.
function Run.update(run, dt)
  if run.finished then return end
  watch_screen(run)
  run.frame_ms = run.frame_ms + (dt * 1000 - run.frame_ms) * FRAME_SMOOTHING

  local scene = run.scene
  local load = run.search.load
  local dropped = scene and scene.holds_load and not scene.holds_load(run.data)
  Limit.frame(run.search, dt, dropped)
  if run.search.outcome and scene then
    report(run, describe_result(scene, run.search))
    leave_scene(run)
    next_scene(run)
  elseif run.search.outcome then
    finish_display_check(run)
  elseif scene and (run.search.load ~= load or dropped and run.search.seconds == 0) then
    -- A second try at a load that was dropped starts with all of it again.
    scene.set_load(run.data, run.search.load)
  end

  if run.scene then run.scene.update(run.data) end
end

-- Draws the running scene.
function Run.draw_scene(run)
  if run.scene then run.scene.draw(run.data) end
end

-- What the running scene is called and its load, for the screen.
function Run.describe(run)
  local scene = run.scene
  if not scene then return "Checking the display", "nothing else drawn" end
  return scene.name, string.format("%d %s", run.search.load, scene.unit)
end

return Run
