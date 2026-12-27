-- The web smoke test's second game (see net.spec.mjs). It sends a text and a
-- binary message to the echo server (echo.mjs), closes the connection once
-- both are back, floods a second one with empty messages, then connects where
-- no server listens. It prints what happens for the test to read in the
-- browser's console.

function _config()
  return { name = "Web net smoke test", network = true }
end

local ECHO_URL = "ws://127.0.0.1:3537"
local UNREACHABLE_URL = "ws://127.0.0.1:3538"

-- A zero byte and characters outside ASCII, the first one a byte order mark:
-- what a careless conversion between Lua's and the browser's strings loses.
local TEXT = "\u{FEFF}héllo\0 🐈"

-- Every byte there is, so not valid UTF-8.
local BYTES = {}
for byte = 0, 255 do
  BYTES[#BYTES + 1] = string.char(byte)
end
local BINARY = table.concat(BYTES)

-- A message that almost fills what may wait to be sent, and more empty ones
-- than still fit.
local BIG = ("x"):rep(15000000)
local EMPTY_MESSAGES = 50000

-- How many frames the game runs after its last event before it says so.
local FRAMES_AFTER = 30

local function report(line)
  print("net: " .. line)
end

local function describe_message(e)
  local sent = e.binary and BINARY or TEXT
  local kind = e.binary and "binary" or "text"
  return kind .. (e.data == sent and " came back" or " came back different")
end

local function describe_close(e)
  return ("close %s '%s' %s"):format(e.code, e.reason, e.clean and "clean" or "unclean")
end

function _init()
  State = { conn = net.connect(ECHO_URL), stage = "echo", echoed = 0, frames_left = FRAMES_AFTER }
end

local function on_open()
  report(State.stage .. ": open")
  if State.stage == "flood" then
    State.conn:send_binary(BIG)
    for _ = 1, EMPTY_MESSAGES do
      if not State.conn:send("") then
        break
      end
    end
  else
    State.conn:send(TEXT)
    State.conn:send_binary(BINARY)
  end
end

local function on_close()
  if State.stage == "echo" and State.echoed == 2 then
    State.stage = "flood"
    State.conn = net.connect(ECHO_URL)
  elseif State.stage ~= "unreachable" then
    State.stage = "unreachable"
    State.conn = net.connect(UNREACHABLE_URL)
  else
    State.stage = "over"
  end
end

function _update(_dt)
  for e in State.conn:events() do
    if e.type == "open" then
      on_open()
    elseif e.type == "message" then
      report(State.stage .. ": " .. describe_message(e))
      State.echoed = State.echoed + 1
      if State.echoed == 2 then
        State.conn:close(3000, "séen")
      end
    elseif e.type == "error" then
      report(State.stage .. ": error " .. e.message)
    elseif e.type == "close" then
      report(State.stage .. ": " .. describe_close(e))
      on_close()
      break
    end
  end
  if State.stage == "over" then
    State.frames_left = State.frames_left - 1
    if State.frames_left == 0 then
      report("still running")
    end
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("net smoke test: " .. State.stage, 4, 4, gfx.COLOR_WHITE)
end
