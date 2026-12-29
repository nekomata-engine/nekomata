-- Stress test: finds how much a game can do at 60 frames per second. Each
-- scene pushes one limit: it gets heavier until the game no longer averages
-- 60 frames per second, and the last load that did is the scene's limit. It
-- runs by itself, then shows every limit on one screen. The same lines are in
-- the log.
--
-- limit.lua has the rule that finds a limit, scenes.lua the scenes and what
-- one is made of, scenes/ each scene with its exact load, and run.lua takes
-- the scenes one by one.
--
-- To get numbers worth keeping, use a release build in fullscreen, and leave
-- the window focused: a game in the background is paused.
--   Desktop: `just stress-test` runs it on lua55 and `just stress-test luajit`
--     on nekomata-jit.
--   Web: `just package-web-zip stress_test` makes a release build in
--     target/web/, and `just serve-web` serves it. The results are in the
--     browser's console too.
--   Android: `just build-android` makes the release template, and
--     `cargo run -- export examples/stress_test --target android
--     --template-path target/android-template` the APK. The results are in
--     `adb logcat -s nekomata` too.
-- `just example stress_test` runs it in dev mode, on a debug build: good for
-- working on a scene, not for its limit. The results say so.

local Run = require("run")

local MARGIN = 4
local LINE_HEIGHT = 12
local INDENT = 12 -- of the rest of a result too long for the screen
local READOUT_W = 130

function _config()
  return { name = "Stress test", game_id = "com.neko.stresstest" }
end

function _init()
  State = { run = Run.new(Run.all_scenes()) }
end

function _update(dt)
  Run.update(State.run, dt)
end

local function draw_line(row, text, color, indent)
  gfx.text(text, MARGIN + (indent or 0), MARGIN + (row - 1) * LINE_HEIGHT, color)
end

-- Draws `text` from `row` on, breaking it between words where the screen
-- ends. Returns the row below it.
local function draw_wrapped(row, text, color)
  local indent = 0
  local fitting = ""
  for word in text:gmatch("%S+") do
    local longer = fitting == "" and word or fitting .. " " .. word
    if fitting ~= "" and neko.measure_text(longer) > neko.GAME_W - 2 * MARGIN - indent then
      draw_line(row, fitting, color, indent)
      row = row + 1
      indent = INDENT
      longer = word
    end
    fitting = longer
  end
  draw_line(row, fitting, color, indent)
  return row + 1
end

local function draw_readout(run)
  local name, load = Run.describe(run)
  gfx.rect_fill(0, 0, READOUT_W, 2 * MARGIN + 3 * LINE_HEIGHT, gfx.COLOR_BLACK)
  draw_line(1, name, gfx.COLOR_YELLOW)
  draw_line(2, load, gfx.COLOR_WHITE)
  draw_line(3, string.format("%.1f ms per frame", run.frame_ms), gfx.COLOR_WHITE)
end

local function draw_results(run)
  local row = 1
  for i, line in ipairs(run.lines) do
    row = draw_wrapped(row, line, i == 1 and run.warned and gfx.COLOR_ORANGE or gfx.COLOR_WHITE)
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  local run = State.run
  if run.finished then
    draw_results(run)
  else
    Run.draw_scene(run)
    draw_readout(run)
  end
end
