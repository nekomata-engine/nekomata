-- leaderboard.lua at work. Nothing here goes online: the server is a stand-in,
-- in the second half of this file. A real game leaves `connect` out of the
-- setup, and has `network = true` in `_config`.

Leaderboard = require("leaderboard")

local GAME_ID = "com.nekomata.leaderboard_demo"
local REFUSED = "BAD"
local connect

Leaderboard.setup({
  server = "stand-in",
  game_id = GAME_ID,
  rules = 1,
  connect = function(url) return connect(url) end,
})

local RIGHT = 172

function _config()
  return { name = "Leaderboard", game_id = GAME_ID }
end

function _init()
  local entries = {}
  for i, letters in ipairs({ "NEK", "OMA", "TAM", "KIT", "MEW", "PAW", "SUN", "ZED", "IVY", "FOX", "RAY" }) do
    entries[i] = { letters = letters, score = 5000 - i * 400 }
  end
  State = {
    board = Leaderboard.new(), -- a real game gives it what its save holds
    server = { entries = entries, is_down = false },
    scene = "menu", choice = 1,
  }
end

local function go_to(scene)
  State.scene, State.choice = scene, 1
end

local function pick_letters()
  State.picker, State.was_refused = Leaderboard.new_picker(State.board.player.letters), false
  go_to("picker")
end

local function leave()
  Leaderboard.leave(State.board)
  go_to("menu")
end

local function play_run()
  State.score = math.random(10, 500) * 10
  Leaderboard.post(State.board, { score = State.score, seconds = 60 })
  if State.board.player.posting == nil then go_to("question") end
end

local function break_server()
  State.server.is_down = not State.server.is_down
end

local function choices()
  if State.scene == "question" then
    return { { "Yes", pick_letters }, { "No", leave } }
  end
  local posting = State.board.player.posting
  local list = {
    { "Play a run", play_run },
    { posting and "Change letters" or "Post my scores", pick_letters },
    { State.server.is_down and "Repair the server" or "Break the server", break_server },
  }
  if posting then table.insert(list, { "Stop posting", leave }) end
  return list
end

local function update_choices()
  local list = choices()
  if input.pressed(input.UP) then State.choice = State.choice - 1 end
  if input.pressed(input.DOWN) then State.choice = State.choice + 1 end
  State.choice = util.wrap(State.choice, 1, #list + 1)
  if input.pressed(input.BTN1) then list[State.choice][2]() end
end

local function update_picker()
  local picker = State.picker
  if input.pressed(input.UP) then Leaderboard.turn(picker, 1) end
  if input.pressed(input.DOWN) then Leaderboard.turn(picker, -1) end
  if input.pressed(input.LEFT) then Leaderboard.move(picker, -1) end
  if input.pressed(input.RIGHT) then Leaderboard.move(picker, 1) end
  local letters = input.pressed(input.BTN1) and Leaderboard.confirm(picker)
  if not letters then return end
  if Leaderboard.sign(State.board, letters) then
    go_to("menu")
  else
    State.was_refused, picker.place = true, 1
  end
end

function _update(dt)
  if State.scene == "picker" then update_picker() else update_choices() end
  Leaderboard.want_list(State.board)
  -- `update` returns true when a real game would save
  Leaderboard.update(State.board, dt, true)
end

-- What the leaderboard is doing, in up to three lines.
local function status()
  local board = State.board
  if board.phase ~= "idle" then return { "Asking the server..." } end
  if Leaderboard.needs_letters(board) then
    return { "The server refused " .. board.player.letters .. ".", "Choose other letters." }
  end
  if board.failed then
    local waits = board.unsent and "Your " .. board.unsent.score .. " points wait." or "The list may be old."
    return { "The connection was lost.", waits, ("Next try in %d s."):format(math.ceil(board.pause)) }
  end
  if board.posted then
    return { "This run: " .. State.score, "Your best: " .. board.posted.score, "Your rank: " .. board.posted.rank }
  end
  if board.player.posting then return { "You post as " .. board.player.letters .. "." } end
  return { "You don't post scores." }
end

local function draw_list()
  local list = State.board.list
  gfx.text(State.board.fresh and "TOP 10" or "TOP 10, not up to date", 10, 8, gfx.COLOR_YELLOW)
  if not list then return end
  local own = list.own
  for i, entry in ipairs(list.entries) do
    local color = own and own.rank == entry.rank and gfx.COLOR_GREEN or gfx.COLOR_WHITE
    local y = 10 + i * 13
    gfx.text(("%2d"):format(entry.rank), 10, y, color)
    gfx.text(entry.letters, 40, y, color)
    gfx.text(("%5d"):format(entry.score), 90, y, color)
  end
  if own and own.rank > #list.entries then
    gfx.text(("%2d  you"):format(own.rank), 10, 158, gfx.COLOR_GREEN)
    gfx.text(("%5d"):format(own.score), 90, 158, gfx.COLOR_GREEN)
  end
end

local function draw_picker()
  local picker = State.picker
  gfx.text("Sign with three letters", RIGHT, 8, gfx.COLOR_YELLOW)
  for place, letter in ipairs(picker.letters) do
    local color = place == picker.place and gfx.COLOR_GREEN or gfx.COLOR_WHITE
    gfx.text_ex(letter, RIGHT + place * 24 - 20, 34, 2, 0, color, 1, 0)
  end
  gfx.text("OK", RIGHT + 90, 42, picker.place == Leaderboard.OK and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  gfx.text(State.was_refused and "Those are refused." or "This server refuses " .. REFUSED .. ".", RIGHT, 78, gfx.COLOR_LIGHT_GRAY)
end

local function draw_choices()
  local title = State.scene == "question" and "Post your scores online?" or "ONLINE LEADERBOARD"
  gfx.text(title, RIGHT, 8, gfx.COLOR_YELLOW)
  for i, choice in ipairs(choices()) do
    local is_chosen = i == State.choice
    gfx.text((is_chosen and "> " or "  ") .. choice[1], RIGHT, 14 + i * 14, is_chosen and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end
end

function _draw(_dt)
  gfx.clear(gfx.COLOR_DARK_BLUE)
  gfx.rect_fill(162, 0, 158, 180, gfx.COLOR_BLACK)
  draw_list()
  if State.scene == "picker" then draw_picker() else draw_choices() end
  for i, line in ipairs(status()) do gfx.text(line, RIGHT, 92 + i * 14, gfx.COLOR_PEACH) end
  gfx.text("Arrows and " .. (input.mapping_for(input.BTN1) or "button 1"), RIGHT, 158, gfx.COLOR_LIGHT_GRAY)
end

-- The stand-in for the server.

local DELAY = 0.4 -- seconds

local Connection = {}
Connection.__index = Connection

-- Has an event arrive after a while.
local function arrive(connection, event)
  table.insert(connection.arriving, { at = neko.elapsed + DELAY, event = event })
end

function connect()
  local connection = setmetatable({ status = "connecting", arriving = {} }, Connection)
  arrive(connection, { type = "open" })
  return connection
end

local function add_places(lines, entries, player)
  table.sort(entries, function(a, b) return a.score > b.score end)
  for rank, entry in ipairs(entries) do
    if rank <= 10 then table.insert(lines, ("entry\t%d\t%s\t%d"):format(rank, entry.letters, entry.score)) end
  end
  for rank, entry in ipairs(entries) do
    if player and entry.player == player then table.insert(lines, ("own\t%d\t%d"):format(rank, entry.score)) end
  end
end

-- The answer to a message, as the real server's README describes it.
local function answer_to(message)
  local entries = State.server.entries
  if message.letters == REFUSED then return "refused\tletters" end
  local at
  for i, entry in ipairs(entries) do
    if message.player and entry.player == message.player then at = i end
  end
  if message.type == "post" then
    local score = tonumber(message.score)
    if not at then
      table.insert(entries, { player = message.player, letters = message.letters, score = score })
    elseif score > entries[at].score then
      entries[at].letters, entries[at].score = message.letters, score
    end
  elseif message.type == "letters" and at then
    entries[at].letters = message.letters
  elseif message.type == "remove" and at then
    table.remove(entries, at)
  end
  local lines = { "list" }
  add_places(lines, entries, message.player)
  if message.type == "remove" then table.insert(lines, "removed") end
  return table.concat(lines, "\n")
end

function Connection:send(text)
  if self.status ~= "open" then return false end
  if State.server.is_down then
    arrive(self, { type = "error", message = "the connection was lost" })
    arrive(self, { type = "close", reason = "", clean = false })
    return true
  end
  local message = {}
  for name, value in text:gmatch('"([%w_]+)":%s*"?([^",}%s]*)') do message[name] = value end
  arrive(self, { type = "message", data = answer_to(message), binary = false })
  return true
end

function Connection:close()
  if self.status == "closing" or self.status == "closed" then return end
  self.status, self.arriving = "closing", {}
  arrive(self, { type = "close", code = 1000, reason = "", clean = true })
end

function Connection:events()
  return function()
    local first = self.arriving[1]
    if not first or first.at > neko.elapsed then return nil end
    table.remove(self.arriving, 1)
    if first.event.type == "open" then self.status = "open" end
    if first.event.type == "close" then self.status = "closed" end
    return first.event
  end
end
