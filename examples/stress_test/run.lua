-- A run: the display check, then one scene after another, each at the loads
-- its search asks for (limit.lua), and the lines of the results. It draws
-- only what the scene itself draws.
--
-- A run is a plain table. What the drawing reads of it:
--   scene     the name of the scene running now, nil during the display check
--   search    the search for its limit, with the `load` it is at
--   frame_ms  the smoothed frame time
--   lines     the results so far
--   warned    true when the first line is the warning about the display
--   finished  true once `lines` is complete

local Limit = require("limit")
local Rng = require("rng")
local Scenes = require("scenes")

local Run = {}

-- Weight of the newest frame in the frame time on screen.
local FRAME_SMOOTHING = 0.05

-- Adds a line to the results and logs it at once, so that a crash later
-- doesn't lose it, and the log says exactly what the screen does.
local function report(run, line)
  run.lines[#run.lines + 1] = line
  print(line)
end

-- The engine, the machine's kind and what makes the numbers not count.
local function describe_engine()
  local lua_vm = _VERSION == "Lua 5.5" and "lua55" or "luajit"
  local parts = { "nekomata " .. neko.VERSION, neko.PLATFORM, lua_vm }
  if neko.IS_DEV then parts[#parts + 1] = "dev mode" end
  -- An Android game always covers the screen, whatever the setting says.
  if neko.PLATFORM ~= "android" and not neko.is_fullscreen() then
    parts[#parts + 1] = "not in fullscreen"
  end
  return table.concat(parts, ", ")
end

local function describe_result(scene, search)
  local under = search.outcome == "under" and "under " or ""
  local line = string.format("%s: %s%d %s, %.2f ms", scene.name, under, search.limit, scene.unit, search.limit_ms)
  if search.outcome == "cap" then line = line .. ", reached its cap" end
  return line
end

-- The scene that runs now, nil during the display check and after the run.
local function current_scene(run)
  for _, scene in ipairs(Scenes) do
    if scene.name == run.scene then return scene end
  end
end

-- Leaves the running scene, whether or not it found its limit.
local function leave_scene(run)
  local scene = current_scene(run)
  if scene and scene.exit then scene.exit(run.data) end
  run.scene = nil
  run.data = nil
end

-- Starts the next scene of the run, or ends the run after the last one.
local function next_scene(run)
  run.position = run.position + 1
  run.scene = run.names[run.position]
  local scene = current_scene(run)
  if not scene then
    run.finished = true
    return
  end
  -- What the last scene left behind isn't this one's to clean up.
  collectgarbage()
  run.data = { rng = Rng.new() }
  run.search = Limit.new(scene.start_load, scene.cap)
  if scene.enter then scene.enter(run.data) end
  scene.set_load(run.data, run.search.load)
end

-- The names of every scene, in order.
function Run.all_scenes()
  local names = {}
  for i, scene in ipairs(Scenes) do names[i] = scene.name end
  return names
end

-- Starts a run of the scenes called `names`, in that order.
function Run.new(names)
  return {
    names = names,
    position = 0,
    -- The display check is a search with no load to add.
    search = Limit.new(0, 0),
    frame_ms = 1000 / 60,
    lines = {},
    warned = false,
    finished = false,
  }
end

local function finish_display_check(run)
  if run.search.outcome == "under" then
    run.warned = true
    report(run, string.format("WARNING: this display or browser doesn't hold 60 fps (%.2f ms)", run.search.limit_ms))
  end
  report(run, describe_engine())
  next_scene(run)
end

-- Goes on to the next scene without this one's limit, or to the first one
-- without the display check.
function Run.skip(run)
  if run.finished then return end
  if run.scene then
    report(run, run.scene .. ": skipped")
    leave_scene(run)
  else
    report(run, describe_engine())
    report(run, "Display check: skipped")
  end
  next_scene(run)
end

-- Ends the run now, with the results so far.
function Run.stop(run)
  if run.finished then return end
  if not run.scene then report(run, describe_engine()) end
  report(run, "Ended during " .. (run.scene or "the display check"))
  leave_scene(run)
  run.finished = true
end

-- Runs one frame, after one that took `dt` seconds.
function Run.update(run, dt)
  if run.finished then return end
  run.frame_ms = run.frame_ms + (dt * 1000 - run.frame_ms) * FRAME_SMOOTHING

  local scene = current_scene(run)
  local load = run.search.load
  Limit.frame(run.search, dt)
  if run.search.outcome and scene then
    report(run, describe_result(scene, run.search))
    leave_scene(run)
    next_scene(run)
  elseif run.search.outcome then
    finish_display_check(run)
  elseif scene and run.search.load ~= load then
    scene.set_load(run.data, run.search.load)
  end

  scene = current_scene(run)
  if scene then scene.update(run.data) end
end

-- Draws the running scene.
function Run.draw_scene(run)
  local scene = current_scene(run)
  if scene then scene.draw(run.data) end
end

-- What the running scene is called and its load, for the screen.
function Run.describe(run)
  local scene = current_scene(run)
  if not scene then return "Checking the display", "nothing else drawn" end
  return scene.name, string.format("%d %s", run.search.load, scene.unit)
end

return Run
