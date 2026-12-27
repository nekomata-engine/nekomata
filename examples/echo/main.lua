-- A connection to an echo server: BTN1 sends a message, and the server
-- sends it straight back. When the server can't be reached, the game says
-- so and BTN1 tries again.
--
-- The server is server.py, next to this file. It needs Python 3 and
-- nothing else. From the root of the repo, in two terminals:
--
--   python3 examples/echo/server.py
--   nekomata dev examples/echo
--
-- (On Windows it's `py examples/echo/server.py`.) Stop the server with
-- Ctrl+C while the game runs to see the connection get lost, then start it
-- again and press BTN1.

local URL = "ws://127.0.0.1:8080"
local MAX_ROWS = 7 -- messages on screen
local ROW_H = 12
local LEFT = 16

local STATUS_COLORS = {
  connecting = gfx.COLOR_YELLOW,
  open = gfx.COLOR_GREEN,
  closing = gfx.COLOR_ORANGE,
  closed = gfx.COLOR_RED,
}

function _config()
  return {
    name = "Echo",
    network = true, -- net.connect raises an error without it
    touch_buttons = { input.BTN1 },
  }
end

-- Starts over with a new connection: one that closed never opens again.
local function connect()
  State.conn = net.connect(URL)
  State.scene = "connecting" -- then "online", then "offline"
  State.problem = nil        -- why it's offline
  State.messages = {}        -- { text, sent_at, echo, took }, oldest first
  State.echoes = 0           -- how many of them came back
end

function _init()
  State = {}
  connect()
end

local function send_hello()
  local text = "hello " .. #State.messages + 1
  -- `send` returns false when the connection is no longer open.
  if State.conn:send(text) then
    table.insert(State.messages, { text = text, sent_at = neko.elapsed })
  end
end

local function on_event(e)
  if e.type == "open" then
    State.scene = "online"
  elseif e.type == "message" then
    -- Messages arrive in the order they were sent, so this is the echo of
    -- the oldest one still waiting. Another server may send what nobody
    -- waits for, which has no place here.
    local message = State.messages[State.echoes + 1]
    if message then
      State.echoes += 1
      message.echo = e.data
      message.took = neko.elapsed - message.sent_at
    end
  elseif e.type == "error" then
    -- `e.message` is for the developer. The player gets a plain sentence.
    print(e.message)
    State.problem = State.scene == "online" and "Connection lost" or "Server unreachable"
  elseif e.type == "close" then
    -- Always the last event, with or without an error before it.
    State.problem = State.problem or "Closed by the server"
    State.scene = "offline"
  end
end

function _update(_dt)
  for e in State.conn:events() do
    on_event(e)
  end

  if input.pressed(input.BTN1) then
    if State.scene == "online" then
      send_hello()
    elseif State.scene == "offline" then
      connect()
    end
  end
end

local function draw_messages()
  local first = math.max(1, #State.messages - MAX_ROWS + 1)
  for i = first, #State.messages do
    local message = State.messages[i]
    local y = 48 + (i - first) * ROW_H
    gfx.text("> " .. message.text, LEFT, y, gfx.COLOR_WHITE)
    if message.echo then
      gfx.text("< " .. message.echo, 120, y, gfx.COLOR_GREEN)
      gfx.text(string.format("%.0f ms", message.took * 1000), 240, y, gfx.COLOR_LIGHT_GRAY)
    else
      gfx.text("...", 120, y, gfx.COLOR_LIGHT_GRAY)
    end
  end
end

function _draw(_dt)
  gfx.clear(gfx.COLOR_DARK_BLUE)

  gfx.text(URL, LEFT, 12, gfx.COLOR_LIGHT_GRAY)
  local status = State.conn.status
  gfx.circ_fill(LEFT + 3, 30, 3, STATUS_COLORS[status])
  gfx.text(status, LEFT + 12, 24, STATUS_COLORS[status])

  local button = input.mapping_for(input.BTN1) or "BTN1"
  local hint
  if State.scene == "online" then
    draw_messages()
    hint = button .. ": send a message"
  elseif State.scene == "offline" then
    gfx.text_ex(State.problem, LEFT, 60, 2, 0, gfx.COLOR_RED, 1, 0)
    gfx.text("Start the server with: python3 server.py", LEFT, 88, gfx.COLOR_WHITE)
    hint = button .. ": try again"
  else
    -- Dots that move show that the game isn't stuck while it waits.
    local dots = string.rep(".", 1 + math.floor(neko.elapsed * 3) % 3)
    gfx.text("Connecting" .. dots, LEFT, 60, gfx.COLOR_WHITE)
  end
  if hint then
    gfx.text(hint, LEFT, neko.GAME_H - 24, gfx.COLOR_YELLOW)
  end
end
