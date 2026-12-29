-- Stress test: finds how much a game can do at 60 frames per second. Each
-- scene pushes one limit: it gets heavier until the game no longer averages
-- 60 frames per second, and the last load that did is the scene's limit. Pick
-- all scenes or one on the start screen: it then runs by itself and shows every
-- limit on one screen. The same lines are in the log.
--
-- limit.lua has the rule that finds a limit, scenes.lua the scenes and what
-- one is made of, scenes/ each scene with its exact load, and run.lua takes
-- the scenes one by one. start_screen.lua and buttons.lua are the controls.
--
-- Start it with `just stress-test`, or `just stress-test luajit` for that Lua
-- VM. docs/stress-test.md says how to run it on the web and Android and what a
-- limit means, and keeps the results of real machines.
-- `just example stress_test` runs it in dev mode, on a debug build: good for
-- working on a scene, not for its limit. The results say so.

local Buttons = require("buttons")
local Layout = require("layout")
local Run = require("run")
local StartScreen = require("start_screen")

local MARGIN = Layout.MARGIN
local LINE_HEIGHT = Layout.LINE_HEIGHT
local MIN_LINE_HEIGHT = 9 -- the font's letters are this high
local INDENT = 12 -- of the rest of a result too long for the screen
local READOUT_W = 130

local BUTTON_W = 80
local BUTTON_H = 27
local BUTTON_Y = neko.GAME_H - BUTTON_H - 2
local LEFT_X = MARGIN
local MIDDLE_X = math.floor((neko.GAME_W - BUTTON_W) / 2)
local RIGHT_X = neko.GAME_W - MARGIN - BUTTON_W

local RUN_BUTTONS = {
  { name = "skip", label = "Skip", action = input.BTN3, x = LEFT_X, y = BUTTON_Y, w = BUTTON_W, h = BUTTON_H },
  { name = "end", label = "End", action = input.BTN2, x = RIGHT_X, y = BUTTON_Y, w = BUTTON_W, h = BUTTON_H },
}
-- Between where "Skip" and "End" were, so that a second tap on one of them
-- doesn't close the results.
local RESULTS_BUTTONS = {
  { name = "back", label = "Back", action = input.BTN1, x = MIDDLE_X, y = BUTTON_Y, w = BUTTON_W, h = BUTTON_H },
}

function _config()
  return { name = "Stress test", game_id = "com.neko.stresstest" }
end

function _init()
  -- A reset leaves a scene without its `exit`. The engine stops the sound,
  -- but keeps the shader.
  gfx.shader_set(nil)
  State = {
    picked = 1, -- the button the start screen is on
    pointer = Buttons.new_pointer(),
    run = nil, -- the run, its results included; nil on the start screen
  }
end

function _update(dt)
  local run = State.run
  if not run then
    local scenes
    State.picked, scenes = StartScreen.update(State.picked, State.pointer)
    if scenes then State.run = Run.new(scenes) end
    return
  end

  local used = Buttons.used(run.finished and RESULTS_BUTTONS or RUN_BUTTONS, State.pointer)
  if used == "back" then
    State.run = nil
    return
  elseif used == "skip" then
    Run.skip(run)
  elseif used == "end" then
    Run.stop(run)
  end
  Run.update(run, dt)
end

-- Breaks `text` between words where the screen ends. Adds the pieces to
-- `rows`, each with its color and indent.
local function add_wrapped(rows, text, color)
  local indent = 0
  local fitting = ""
  for word in text:gmatch("%S+") do
    local longer = fitting == "" and word or fitting .. " " .. word
    if fitting ~= "" and neko.measure_text(longer) > neko.GAME_W - 2 * MARGIN - indent then
      rows[#rows + 1] = { text = fitting, color = color, indent = indent }
      indent = INDENT
      longer = word
    end
    fitting = longer
  end
  rows[#rows + 1] = { text = fitting, color = color, indent = indent }
end

local function draw_readout(run)
  local name, load = Run.describe(run)
  gfx.rect_fill(0, 0, READOUT_W, 2 * MARGIN + 3 * LINE_HEIGHT, gfx.COLOR_BLACK)
  gfx.text(name, MARGIN, MARGIN, gfx.COLOR_YELLOW)
  gfx.text(load, MARGIN, MARGIN + LINE_HEIGHT, gfx.COLOR_WHITE)
  gfx.text(string.format("%.1f ms per frame", run.frame_ms), MARGIN, MARGIN + 2 * LINE_HEIGHT, gfx.COLOR_WHITE)
end

-- Every line has to be on this one screen, so many of them move closer.
local function draw_results(run)
  local rows = {}
  for i, line in ipairs(run.lines) do
    add_wrapped(rows, line, run.warnings[i] and gfx.COLOR_ORANGE or gfx.COLOR_WHITE)
  end
  local fitting_height = math.floor((BUTTON_Y - MARGIN) / #rows)
  local line_height = math.max(MIN_LINE_HEIGHT, math.min(LINE_HEIGHT, fitting_height))
  for i, row in ipairs(rows) do
    gfx.text(row.text, MARGIN + row.indent, MARGIN + (i - 1) * line_height, row.color)
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  local run = State.run
  if not run then
    StartScreen.draw(State.picked, State.pointer)
  elseif run.finished then
    draw_results(run)
    Buttons.draw(RESULTS_BUTTONS, State.pointer)
  else
    Run.draw_scene(run)
    draw_readout(run)
    Buttons.draw(RUN_BUTTONS, State.pointer)
  end
end
