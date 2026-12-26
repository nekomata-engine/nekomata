-- The web smoke test's second game (see net.spec.mjs). It sends a text and a
-- binary message to the echo server (echo.mjs), closes the connection once
-- both are back, then connects where no server listens. It prints what
-- happens for the test to read in the browser's console.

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
  State = { conn = net.connect(ECHO_URL), stage = "echo", messages = 0, frames_left = FRAMES_AFTER }
end

local function on_close()
  if State.stage == "echo" then
    State.stage = "unreachable"
    State.conn = net.connect(UNREACHABLE_URL)
  else
    State.stage = "over"
  end
end

function _update(_dt)
  for e in State.conn:events() do
    if e.type == "open" then
      report(State.stage .. ": open")
      State.conn:send(TEXT)
      State.conn:send_binary(BINARY)
    elseif e.type == "message" then
      report(State.stage .. ": " .. describe_message(e))
      State.messages = State.messages + 1
      if State.messages == 2 then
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
