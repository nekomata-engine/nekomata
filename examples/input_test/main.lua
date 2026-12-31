-- Input test: every action, both analog sticks and both triggers.
--
-- Left: one row per action with its glyph or key label, a held box
-- (yellow outline on press, red on release, for a few frames) and
-- press/release counts. Pressing one physical button should bump
-- exactly one row.
--
-- Right: both sticks as a dot in a box plus x, y and length r (rest
-- reads 0.00, full tilt about 1.00), and both triggers as bars (L2/R2
-- fire from 0.50).
--
-- On keyboard, stick 1 reads WASD and stick 2 the arrow keys. On a
-- touch screen both touch sticks are on: a finger landing in the left
-- half, off the buttons, drives stick 1 and the four directions, and one
-- in the right half drives stick 2. Every other action has a button.
--
-- Start opens the pause menu (remap screens, input tester).

local ACTIONS = {
  { "LEFT", input.LEFT },
  { "RIGHT", input.RIGHT },
  { "UP", input.UP },
  { "DOWN", input.DOWN },
  { "BTN1", input.BTN1 },
  { "BTN2", input.BTN2 },
  { "BTN3", input.BTN3 },
  { "BTN4", input.BTN4 },
  { "L1", input.L1 },
  { "L2", input.L2 },
  { "R1", input.R1 },
  { "R2", input.R2 },
  { "SELECT", input.SELECT },
}

local FLASH_FRAMES = 12
local ROW_Y = 16
local ROW_H = 12
local STICK_SIZE = 36
local BAR_W = 90

function _config()
  -- The directions are in the list too, and the left stick replaces them.
  local touch_buttons = {}
  for i, entry in ipairs(ACTIONS) do
    touch_buttons[i] = entry[2]
  end
  return { name = "Input Test", touch_buttons = touch_buttons, touch_stick = "both" }
end

function _init()
  State = { rows = {} }
  for i = 1, #ACTIONS do
    State.rows[i] = { presses = 0, releases = 0, pressed_t = 0, released_t = 0 }
  end
end

function _update(_dt)
  for i, entry in ipairs(ACTIONS) do
    local name, action = entry[1], entry[2]
    local row = State.rows[i]
    row.pressed_t = math.max(row.pressed_t - 1, 0)
    row.released_t = math.max(row.released_t - 1, 0)
    if input.pressed(action) then
      row.presses = row.presses + 1
      row.pressed_t = FLASH_FRAMES
      print(name .. " pressed (" .. (input.mapping_for(action) or "--") .. ")")
    end
    if input.released(action) then
      row.releases = row.releases + 1
      row.released_t = FLASH_FRAMES
    end
  end
end

local function fmt(v)
  return string.format("%5.2f", v)
end

local function draw_action_row(i, name, action)
  local row = State.rows[i]
  local y = ROW_Y + (i - 1) * ROW_H
  local held = input.held(action)

  if held then
    gfx.rect_fill(8, y, 8, 8, gfx.COLOR_GREEN)
  end
  local border = gfx.COLOR_DARK_GRAY
  if row.pressed_t > 0 then
    border = gfx.COLOR_YELLOW
  elseif row.released_t > 0 then
    border = gfx.COLOR_RED
  end
  gfx.rect(8, y, 8, 8, border)

  gfx.text(name, 20, y, held and gfx.COLOR_WHITE or gfx.COLOR_LIGHT_GRAY)
  gfx.text(input.mapping_for(action) or "--", 60, y, gfx.COLOR_PEACH)
  gfx.text(row.presses .. "/" .. row.releases, 136, y, gfx.COLOR_DARK_GRAY)
end

local function draw_stick(n, x, y)
  local sx, sy = input.stick(n)
  local half = STICK_SIZE / 2
  local cx, cy = x + half, y + half

  gfx.rect(x, y, STICK_SIZE, STICK_SIZE, gfx.COLOR_DARK_GRAY)
  gfx.line(cx, y, cx, y + STICK_SIZE - 1, gfx.COLOR_DARK_BLUE)
  gfx.line(x, cy, x + STICK_SIZE - 1, cy, gfx.COLOR_DARK_BLUE)
  gfx.circ_fill(cx + sx * (half - 2), cy + sy * (half - 2), 2, gfx.COLOR_GREEN)

  local tx = x + STICK_SIZE + 6
  gfx.text("STICK " .. n, tx, y, gfx.COLOR_WHITE)
  gfx.text("x " .. fmt(sx), tx, y + 10, gfx.COLOR_LIGHT_GRAY)
  gfx.text("y " .. fmt(sy), tx, y + 19, gfx.COLOR_LIGHT_GRAY)
  gfx.text("r " .. fmt(math.sqrt(sx * sx + sy * sy)), tx, y + 28, gfx.COLOR_LIGHT_GRAY)
end

local function draw_trigger(n, name, action, x, y)
  local v = input.trigger(n)
  local fired = input.held(action)

  gfx.text(name, x, y, fired and gfx.COLOR_WHITE or gfx.COLOR_LIGHT_GRAY)
  local bx = x + 16
  gfx.rect_fill(bx, y, BAR_W * v, 8, fired and gfx.COLOR_GREEN or gfx.COLOR_BLUE)
  gfx.rect(bx, y, BAR_W, 8, gfx.COLOR_DARK_GRAY)
  gfx.line(bx + BAR_W / 2, y - 1, bx + BAR_W / 2, y + 8, gfx.COLOR_YELLOW)
  gfx.text(fmt(v), bx + BAR_W + 4, y, gfx.COLOR_LIGHT_GRAY)
end

function _draw(_dt)
  gfx.clear(gfx.COLOR_BLACK)

  gfx.text("INPUT TEST", 8, 3, gfx.COLOR_WHITE)
  gfx.text("SOURCE: " .. string.upper(input.last_source()), 180, 3, gfx.COLOR_PEACH)

  for i, entry in ipairs(ACTIONS) do
    draw_action_row(i, entry[1], entry[2])
  end

  draw_stick(1, 172, 18)
  draw_stick(2, 172, 62)
  draw_trigger(1, "L2", input.L2, 172, 110)
  draw_trigger(2, "R2", input.R2, 172, 124)

  gfx.text("START: PAUSE MENU", 172, 166, gfx.COLOR_DARK_GRAY)
end
