-- What the game keeps in its save, and what comes back from it.

local Expect = require("expect")
local Leaderboard = require("leaderboard")
local StandIn = require("stand_in")

local LIST = StandIn.LIST
local tests = {}

-- What a save gives back: `neko.save` refuses what JSON can't hold, and so does this.
local function saved(board)
  local kept = Leaderboard.to_save(board)
  neko.to_json(kept)
  return kept
end

tests["the player, the unsent run and the list come back from the save"] = function()
  local game = StandIn.game()
  Leaderboard.sign(game.board, "NEK")
  game.wants_list = true
  game:open()
  game:answer(LIST .. "\nown\t2\t650")
  Leaderboard.post(game.board, { score = 700, seconds = 61.5, start_wave = 2, wave = 4 })
  local again = StandIn.game(saved(game.board)).board
  Expect.equal(again.player.posting, true, "the answer")
  Expect.equal(again.player.letters, "NEK")
  Expect.equal(again.player.id, game.board.player.id, "the same id")
  Expect.equal(again.list.entries[2].letters, "OMA")
  Expect.equal(again.list.own.rank, 2)
  Expect.equal(again.list.date, game.board.list.date)
  for field, value in pairs({ score = 700, seconds = 61.5, start_wave = 2, wave = 4 }) do
    Expect.equal(again.unsent[field], value, field)
  end
end

tests["a recording waits in the save, with the version that made it"] = function()
  local game = StandIn.game(StandIn.posting(), { version = "1.2.0" })
  Leaderboard.post(game.board, { score = 700, seconds = 60, recording = "7:12-3-9" })
  game = StandIn.game(saved(game.board), { version = "1.3.0" })
  game:open()
  Expect.equal(game:asked().recording, "7:12-3-9")
  Expect.equal(game:asked().version, "1.2.0")
end

tests["a no, a removal and refused letters come back from the save"] = function()
  local game = StandIn.game(StandIn.posting())
  Leaderboard.post(game.board, { score = 700, seconds = 60 })
  game:open()
  game:answer("refused\tletters")
  Leaderboard.leave(game.board)
  game = StandIn.game(saved(game.board))
  Expect.equal(game.board.player.posting, false, "the answer")
  Expect.equal(Leaderboard.sign(game.board, "OMA"), false, "signing with refused letters")
  game:open()
  Expect.equal(game:asked().type, "remove")
end

tests["other letters that wait come back from the save"] = function()
  local game = StandIn.game(StandIn.posting())
  Leaderboard.sign(game.board, "NEK")
  game = StandIn.game(saved(game.board))
  game:open()
  Expect.equal(game:asked().type, "letters")
  Expect.equal(game:asked().letters, "NEK")
end

tests["the game is told once about each change to save"] = function()
  local game = StandIn.game()
  local function saves(what, wanted)
    game.saves = 0
    game:step(1)
    Expect.equal(game.saves, wanted, "saves after " .. what)
  end
  saves("nothing", 0)
  Leaderboard.post(game.board, { score = 700, seconds = 60 })
  saves("a run", 1)
  Leaderboard.post(game.board, { score = 600, seconds = 60 })
  saves("a run that isn't better", 0)
  Leaderboard.sign(game.board, "NEK")
  saves("a yes", 1)
  game:open()
  game.saves = 0
  game:answer(LIST)
  Expect.equal(game.saves, 1, "saves after an answer")
  Leaderboard.leave(game.board)
  saves("a no", 1)
end

tests["a run and a list from other rules are dropped"] = function()
  local game = StandIn.game(StandIn.posting())
  game.wants_list = true
  game:open()
  game:answer(LIST)
  Leaderboard.post(game.board, { score = 700, seconds = 60 })
  local kept = saved(game.board)
  game = StandIn.game(kept, { rules = 2 })
  Expect.equal(game.board.unsent, nil, "the unsent run")
  Expect.equal(game.board.list, nil, "the list")
  Expect.equal(game.board.player.letters, "OMA", "the player's letters")
  game:step(60)
  Expect.equal(#game.connections, 0, "connections")
end

tests["a run and a list from before a live reload with other rules are dropped"] = function()
  local game = StandIn.game(StandIn.posting())
  Leaderboard.post(game.board, { score = 700, seconds = 60 })
  game:open()
  local board, connection = game.board, game:connection()
  local reloaded = StandIn.game(nil, { rules = 2 })
  reloaded.board, reloaded.connections = board, { connection }
  Leaderboard.post(board, { score = 100, seconds = 60 })
  Expect.equal(board.unsent.score, 100, "the unsent score: the old one doesn't count")
  reloaded:answer(LIST .. "\nown\t2\t700")
  Expect.equal(reloaded:asked().score, "100", "the next score")
  Expect.equal(reloaded:asked().rules, "2", "its rules")
  reloaded:step()
  Expect.equal(board.list, nil, "the old rules' list")
  Expect.equal(board.posted, nil, "the old rules' place")
end

tests["a damaged save gives a working state"] = function()
  for _, damaged in ipairs({
    7, "text", true, {}, { player = 3, unsent = "x", list = false },
    { player = { posting = 1, letters = {}, id = 5, refused = "OMA", waiting = "dance" } },
    { player = { refused = { 1, "nek", { "OMA" } } }, unsent = {}, list = {} },
    { unsent = { rules = 1, score = "9", seconds = 1 }, list = { rules = 1, date = "x", entries = {} } },
    { unsent = { rules = 1, score = 9 }, list = { rules = 1, date = 1, entries = 3 } },
    { unsent = { rules = 1, score = 9.5, seconds = 1 }, list = { rules = 1, date = 1, entries = { 1, {}, "x" }, own = 3 } },
  }) do
    local game = StandIn.game(damaged)
    Expect.equal(game.board.player.posting, nil, "the player's answer")
    Expect.equal(game.board.unsent, nil, "the unsent run")
    Expect.equal(#(game.board.list or { entries = {} }).entries, 0, "entries")
    game:step(1)
    Expect.equal(#game.connections, 0, "connections")
    neko.to_json(Leaderboard.to_save(game.board))
    Leaderboard.sign(game.board, "NEK")
    Leaderboard.post(game.board, { score = 5, seconds = 1 })
    game:open()
    Expect.equal(game:asked().type, "post")
  end
end

tests["no one posts without an id and letters"] = function()
  local unsent = { rules = 1, score = 650, seconds = 60, start_wave = 1, wave = 1 }
  for name, player in pairs({
    ["no id"] = { posting = true, letters = "OMA" },
    ["a short id"] = { posting = true, letters = "OMA", id = "abc", waiting = "letters" },
    ["an id in capitals"] = { posting = true, letters = "OMA", id = StandIn.ID:upper(), waiting = "remove" },
    ["no letters"] = { posting = true, id = StandIn.ID, waiting = "letters" },
    ["bad letters"] = { posting = true, id = StandIn.ID, letters = "oma" },
  }) do
    local game = StandIn.game({ player = player, unsent = unsent })
    Expect.equal(game.board.player.posting, nil, name .. ": the answer")
    Expect.equal(game.board.unsent.score, 650, name .. ": the score that waits for one")
    game:step(1)
    Expect.equal(#game.connections, 0, name .. ": connections")
  end
end

tests["the entries of a damaged list that are right stay"] = function()
  local entries = { { rank = 1, letters = "NEK", score = 900 }, { rank = 2, letters = "OMA" }, { rank = 3, letters = "ZED", score = 5 } }
  local board = StandIn.game({ list = { rules = 1, date = 5, entries = entries, own = { rank = 3 } } }).board
  Expect.equal(#board.list.entries, 2, "entries")
  Expect.equal(board.list.entries[2].letters, "ZED")
  Expect.equal(board.list.own, nil, "a place without a score")
end

tests["the state holds no functions or metatables but the connection's"] = function()
  local game = StandIn.game(StandIn.posting())
  Leaderboard.post(game.board, { score = 650, seconds = 60 })
  game:open()
  local function look(value, path)
    Expect.equal(type(value) == "function" or getmetatable(value) ~= nil and type(value) == "table", false, path .. " is code")
    if type(value) ~= "table" then return end
    for name, inner in pairs(value) do
      if name ~= "connection" then look(inner, path .. "." .. name) end
    end
  end
  look(game.board, "board")
end

tests["setup names a setting that's missing or wrong"] = function()
  for name, wrong in pairs({ server = false, game_id = 3, rules = 1.5, connect = "x" }) do
    ---@type table<string, any>
    local setup = { server = "wss://example.com", game_id = "com.example.game", rules = 1 }
    setup[name] = wrong
    local passed, problem = pcall(Leaderboard.setup, setup --[[@as Leaderboard.Settings]])
    Expect.equal(passed, false, "setup with a wrong " .. name)
    Expect.contains(problem, name, "the error")
  end
end

return tests
