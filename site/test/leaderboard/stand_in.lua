-- A game with the leaderboard library, whose connections a test answers in the
-- server's place. A connection behaves as the manual says one from
-- `net.connect` does, with a server that answers a close at once.

local Leaderboard = require("leaderboard")

local StandIn = {}

StandIn.FRAME = 1 / 60
StandIn.LIST = "list\nentry\t1\tNEK\t900\nentry\t2\tOMA\t650"
StandIn.ID = ("0123456789abcdef"):rep(2)

local Connection = {}
Connection.__index = Connection

function Connection:events()
  return function()
    local event = table.remove(self.waiting, 1)
    if event and event.type == "close" then self.status = "closed" end
    return event
  end
end

function Connection:send(text)
  if self.status ~= "open" then return false end
  local message = {}
  for name, value in text:gmatch('"([%w_]+)":%s*"?([^",}%s]*)') do message[name] = value end
  table.insert(self.sent, message)
  return true
end

function Connection:close()
  if self.status == "closing" or self.status == "closed" then return end
  self.waiting, self.status = { { type = "close", code = 1000, reason = "", clean = true } }, "closing"
end

local Game = {}
Game.__index = Game

-- `saved` is what the save holds, and `settings` replaces some of the setup.
function StandIn.game(saved, settings)
  local game = setmetatable({ connections = {}, allowed = true, saves = 0 }, Game)
  local setup = { server = "wss://example.com", game_id = "com.example.game", rules = 1 }
  setup.connect = function(url)
    local connection = setmetatable({ url = url, status = "connecting", waiting = {}, sent = {} }, Connection)
    table.insert(game.connections, connection)
    return connection
  end
  for name, value in pairs(settings or {}) do setup[name] = value end
  Leaderboard.setup(setup)
  game.board = Leaderboard.new(saved)
  return game
end

-- The save of a player who agreed to post, with `more` fields.
function StandIn.posting(more)
  local player = { posting = true, letters = "OMA", id = StandIn.ID }
  for name, value in pairs(more or {}) do player[name] = value end
  return { player = player }
end

-- Runs `seconds` of the game, or one frame.
function Game:step(seconds)
  for _ = 1, math.floor((seconds or 0) * 60 + 0.5) + (seconds and 0 or 1) do
    if self.wants_list then Leaderboard.want_list(self.board) end
    if Leaderboard.update(self.board, StandIn.FRAME, self.allowed) then
      self.saves = self.saves + 1
    end
  end
end

function Game:connection()
  return self.connections[#self.connections]
end

-- The last message the game sent on its last connection.
function Game:asked()
  local connection = self:connection()
  return connection and connection.sent[#connection.sent] or {}
end

local function event(game, what)
  table.insert(game:connection().waiting, what)
  game:step()
end

-- The game's last connection opens. It starts a frame after there's something to send.
function Game:open()
  self:step()
  assert(self:connection() and self:connection().status == "connecting", "nothing connects")
  self:connection().status = "open"
  event(self, { type = "open" })
end

function Game:answer(text)
  assert(self:connection().status == "open", "the connection is over")
  event(self, { type = "message", data = text, binary = false })
end

-- The network fails.
function Game:lose()
  self:connection().status = "closed"
  table.insert(self:connection().waiting, { type = "error", message = "lost" })
  event(self, { type = "close", reason = "", clean = false })
end

return StandIn
