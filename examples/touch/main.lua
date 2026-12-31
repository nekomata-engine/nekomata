-- Raw touch points and the touch overlay. Run the web build on a phone
-- or tablet, or in Chromium with DevTools touch emulation: each finger
-- gets a numbered ring that keeps its number until the finger lifts.
-- On-screen buttons (default look, no art needed) move the player dot
-- like a gamepad would. A phone or tablet shows them from the start, a
-- laptop with a touch screen from the first touch. Fingers on the
-- buttons don't show up as touch points. It lists every input action,
-- so the overlay shows its full layout: the BTN1-4 diamond, the L1/L2
-- and R1/R2 shoulders up top, and SELECT beside the pause button.
-- Native desktop reports no
-- touch points and never shows the buttons; the keyboard still moves
-- the player dot.

function _config()
  return {
    name = "Touch",
    touch_buttons = {
      input.LEFT,
      input.RIGHT,
      input.UP,
      input.DOWN,
      input.BTN1,
      input.BTN2,
      input.BTN3,
      input.BTN4,
      input.L1,
      input.L2,
      input.R1,
      input.R2,
      input.SELECT,
    },
  }
end

-- One color per touch index, so a finger keeps its color too.
local TOUCH_COLORS = {
  gfx.COLOR_RED,
  gfx.COLOR_ORANGE,
  gfx.COLOR_YELLOW,
  gfx.COLOR_GREEN,
  gfx.COLOR_BLUE,
  gfx.COLOR_INDIGO,
  gfx.COLOR_PINK,
  gfx.COLOR_PEACH,
}

-- How long a burst ring stays on screen after a press or lift.
local RING_LIFE = 0.4

-- Player dot speed in pixels per second.
local SPEED = 60

-- Non-direction buttons by their `input` field name, also shown as the
-- last pressed.
local BUTTONS = { "BTN1", "BTN2", "BTN3", "BTN4", "L1", "L2", "R1", "R2", "SELECT" }

function _init()
  State = {
    -- Expanding rings marking where fingers landed and lifted.
    rings = {},
    presses = 0,
    mouse_presses = 0,
    player = { x = neko.GAME_W / 2, y = neko.GAME_H / 2 },
    -- Last button pressed, through keys, pad or the overlay.
    last_button = "none",
  }
end

local function add_ring(x, y, color)
  State.rings[#State.rings + 1] = { x = x, y = y, color = color, t = 0 }
end

function _update(dt)
  for i = 1, input.MAX_TOUCHES do
    local x, y = input.touch(i)
    if input.touch_pressed(i) then
      State.presses = State.presses + 1
      add_ring(x, y, TOUCH_COLORS[i])
    end
    -- On the release frame input.touch still reports the lift spot.
    if input.touch_released(i) then
      add_ring(x, y, gfx.COLOR_WHITE)
    end
  end

  -- Overlay buttons read like any other input action.
  local player = State.player
  if input.held(input.LEFT) then
    player.x = player.x - SPEED * dt
  end
  if input.held(input.RIGHT) then
    player.x = player.x + SPEED * dt
  end
  if input.held(input.UP) then
    player.y = player.y - SPEED * dt
  end
  if input.held(input.DOWN) then
    player.y = player.y + SPEED * dt
  end
  player.x = math.max(0, math.min(neko.GAME_W, player.x))
  player.y = math.max(0, math.min(neko.GAME_H, player.y))
  for _, name in ipairs(BUTTONS) do
    if input.pressed(input[name]) then
      State.last_button = name
      add_ring(player.x, player.y, gfx.COLOR_YELLOW)
    end
  end

  -- A tap outside the overlay still counts as a mouse press on the web.
  if input.mouse_pressed(input.MOUSE_LEFT) then
    State.mouse_presses = State.mouse_presses + 1
  end

  for i = #State.rings, 1, -1 do
    local r = State.rings[i]
    r.t = r.t + dt
    if r.t >= RING_LIFE then
      table.remove(State.rings, i)
    end
  end
end

function _draw(_dt)
  gfx.clear(gfx.COLOR_DARK_BLUE)

  gfx.circ_fill(State.player.x, State.player.y, 5, gfx.COLOR_PEACH)

  for _, r in ipairs(State.rings) do
    gfx.circ(r.x, r.y, 6 + r.t * 40, r.color)
  end

  local down = 0
  local held = {}
  for i = 1, input.MAX_TOUCHES do
    if input.touch_held(i) then
      local x, y = input.touch(i)
      assert(x and y, "a held touch has a position")
      down = down + 1
      held[#held + 1] = tostring(i)
      gfx.circ_fill(x, y, 10, TOUCH_COLORS[i])
      gfx.text(tostring(i), x - 2, y - 4, gfx.COLOR_BLACK)
    end
  end

  -- Below the overlay's top row (shoulders, SELECT and pause).
  gfx.text("Touch the screen with one or more fingers", 4, 30, gfx.COLOR_WHITE)
  gfx.text("Fingers down: " .. down .. "  held: " .. table.concat(held, " "), 4, 40, gfx.COLOR_LIGHT_GRAY)
  gfx.text("Touch presses: " .. State.presses, 4, 50, gfx.COLOR_LIGHT_GRAY)
  gfx.text("Mouse presses: " .. State.mouse_presses, 4, 60, gfx.COLOR_LIGHT_GRAY)
  gfx.text("Last button: " .. State.last_button, 4, 70, gfx.COLOR_LIGHT_GRAY)
end
