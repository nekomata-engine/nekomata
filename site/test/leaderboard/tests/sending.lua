-- What goes to the server, and when.

local Expect = require("expect")
local Leaderboard = require("leaderboard")
local StandIn = require("stand_in")

local LIST = StandIn.LIST
local tests = {}

tests["nothing is sent before the player says yes, then their best run is"] = function()
  local game = StandIn.game()
  Leaderboard.post(game.board, { score = 300, seconds = 40 })
  Leaderboard.post(game.board, { score = 500, seconds = 60 })
  Leaderboard.post(game.board, { score = 400, seconds = 50 })
  game:step(60)
  Expect.equal(#game.connections, 0, "connections before a yes")
  Leaderboard.sign(game.board, "NEK")
  game:open()
  Expect.equal(game:connection().url, "wss://example.com/com.example.game")
  local wanted = { type = "post", rules = "1", letters = "NEK", score = "500", seconds = "60", start_wave = "1", wave = "1" }
  for field, value in pairs(wanted) do Expect.equal(game:asked()[field], value, field) end
  Expect.equal(#game:asked().player:match("^[0-9a-f]+$"), 32, "the id's length")
end

tests["an answer takes the run, tells the player's place and brings the list"] = function()
  local game = StandIn.game(StandIn.posting())
  Leaderboard.post(game.board, { score = 650, seconds = 60 })
  game:open()
  game:answer(LIST .. "\nown\t2\t650")
  Expect.equal(game.board.unsent, nil, "the unsent run")
  Expect.equal(game.board.posted.rank, 2, "the rank")
  Expect.equal(game.board.posted.score, 650, "the best score")
  Expect.equal(#game.board.list.entries, 2, "entries")
  Expect.equal(game.board.list.entries[1].letters, "NEK")
  Expect.equal(game.board.list.entries[2].score, 650)
  Expect.equal(game:connection().status, "closed", "with nothing more to say, the connection")
  Leaderboard.post(game.board, { score = 100, seconds = 30 })
  Expect.equal(game.board.posted, nil, "the last run's place")
  game:open()
  Expect.equal(#game.connections, 2, "connections, without a pause for something new")
end

tests["a run tells the waves it went through, and loses the fraction of its score"] = function()
  local game = StandIn.game(StandIn.posting())
  Leaderboard.post(game.board, { score = 650.7, seconds = 60.5, start_wave = 3, wave = 5 })
  game:open()
  local wanted = { score = "650", seconds = "60.5", start_wave = "3", wave = "5" }
  for field, value in pairs(wanted) do Expect.equal(game:asked()[field], value, field) end
end

tests["a recording goes with its run, and tells the version of the game that made it"] = function()
  local game = StandIn.game(StandIn.posting(), { version = "1.2.0" })
  Leaderboard.post(game.board, { score = 650, seconds = 60, recording = "7:12-3-9" })
  game:open()
  Expect.equal(game:asked().recording, "7:12-3-9")
  Expect.equal(game:asked().version, "1.2.0")
end

tests["a game without recordings sends neither a recording nor a version"] = function()
  local game = StandIn.game(StandIn.posting(), { version = "1.2.0" })
  Leaderboard.post(game.board, { score = 650, seconds = 60 })
  game:open()
  Expect.equal(game:asked().score, "650")
  Expect.equal(game:asked().recording, nil, "the recording")
  Expect.equal(game:asked().version, nil, "the version")
end

tests["a recording that isn't text, or a version that isn't, is an error"] = function()
  local game = StandIn.game(StandIn.posting(), { version = "1.2.0" })
  ---@type any[]
  local wrong = { 5, {}, "" }
  for _, recording in ipairs(wrong) do
    Expect.equal(pcall(Leaderboard.post, game.board, { score = 3, seconds = 3, recording = recording }), false, "a run")
  end
  Expect.equal(pcall(StandIn.game, nil, { version = 2 }), false, "the setup")
  game = StandIn.game(StandIn.posting())
  Expect.equal(pcall(Leaderboard.post, game.board, { score = 3, seconds = 3, recording = "7" }), false, "without a version")
end

tests["a run without points isn't posted, and one that can't be right is an error"] = function()
  local game = StandIn.game(StandIn.posting())
  Leaderboard.post(game.board, { score = 0, seconds = 60 })
  game:step(1)
  Expect.equal(#game.connections, 0, "connections")
  for name, run in pairs({
    ["no score"] = { seconds = 3 }, ["no seconds"] = { score = 3 }, ["a score as text"] = { score = "3", seconds = 3 },
    ["waves in the wrong order"] = { score = 3, seconds = 3, start_wave = 5, wave = 2 },
    ["no number"] = { score = 0 / 0, seconds = 3 }, ["no end"] = { score = 3, seconds = math.huge },
  }) do
    Expect.equal(pcall(Leaderboard.post, game.board, run), false, "a run with " .. name)
  end
end

tests["a run stays for later when the server can't be reached, says nothing, is too busy or isn't one"] = function()
  local failures = {
    unreachable = function(game)
      game:step()
      game:lose()
    end,
    ["never opens"] = function(game) game:step(16) end,
    ["silent"] = function(game)
      game:open()
      game:step(16)
    end,
    ["lost before the answer"] = function(game)
      game:open()
      game:lose()
    end,
    ["too busy"] = function(game)
      game:open()
      game:answer("refused\ttoo-often")
    end,
    ["not the server"] = function(game)
      game:open()
      game:answer("<html>\n\1\255")
    end,
    ["an empty answer"] = function(game)
      game:open()
      game:answer("")
    end,
    ["a refusal without a reason"] = function(game)
      game:open()
      game:answer("refused")
    end,
  }
  for name, fail in pairs(failures) do
    local game = StandIn.game(StandIn.posting())
    Leaderboard.post(game.board, { score = 650, seconds = 60 })
    fail(game)
    Expect.equal(game.board.unsent.score, 650, name .. ": the unsent score")
    Expect.equal(game.board.failed, name ~= "too busy", name .. ": failed")
    game:step(25)
    Expect.equal(#game.connections, 1, name .. ": connections during the pause")
    game:step(10)
    Expect.equal(#game.connections, 2, name .. ": connections after it")
  end
end

tests["something new doesn't wait for the pause after a failure"] = function()
  local game = StandIn.game(StandIn.posting())
  Leaderboard.post(game.board, { score = 300, seconds = 60 })
  game:step()
  game:lose()
  game:step(1)
  Expect.equal(#game.connections, 1, "connections")
  Leaderboard.post(game.board, { score = 500, seconds = 60 })
  game:step()
  Expect.equal(#game.connections, 2, "connections with a better score")
  game:lose()
  game:step(1)
  Expect.equal(#game.connections, 2, "connections after another failure")
end

tests["a run refused for good isn't sent again"] = function()
  for _, reason in ipairs({ "malformed", "too-long", "rules", "player", "score", "wave", "seconds", "too-high", "too-fast", "blocked", "recording", "version", "something-new" }) do
    local game = StandIn.game(StandIn.posting())
    Leaderboard.post(game.board, { score = 650, seconds = 60 })
    game:open()
    game:answer("refused\t" .. reason)
    Expect.equal(game.board.unsent, nil, reason .. ": the unsent run")
    Expect.equal(game.board.posted, nil, reason .. ": the player's place")
    game:step(60)
    Expect.equal(#game.connections, 1, reason .. ": connections")
  end
end

tests["a connection only opens when the game allows it, and an open one goes on"] = function()
  local game = StandIn.game(StandIn.posting())
  game.allowed = false
  Leaderboard.post(game.board, { score = 650, seconds = 60 })
  game:step(60)
  Expect.equal(#game.connections, 0, "connections")
  game.allowed = true
  game:open()
  game.allowed = false
  game:answer(LIST)
  Expect.equal(game.board.unsent, nil, "the unsent run")
end

tests["a better score than the one on its way is sent next"] = function()
  for _, answer in ipairs({ LIST .. "\nown\t3\t300", "refused\ttoo-high" }) do
    local game = StandIn.game(StandIn.posting())
    Leaderboard.post(game.board, { score = 300, seconds = 60 })
    game:open()
    Leaderboard.post(game.board, { score = 500, seconds = 60 })
    game:answer(answer)
    Expect.equal(game:asked().score, "500", answer .. ": the next score")
    Expect.equal(#game:connection().sent, 2, "messages")
    Expect.equal(game.board.posted, nil, answer .. ": the place of a run that isn't the last")
    game:lose()
    Expect.equal(game.board.failed, true, answer .. ": failed, when the second answer never came")
    Expect.equal(game.board.unsent.score, 500, answer .. ": the unsent score")
  end
end

tests["a connection only counts as failed once it is over"] = function()
  local game = StandIn.game(StandIn.posting())
  Leaderboard.post(game.board, { score = 300, seconds = 60 })
  game:open()
  Expect.equal(game.board.failed, false, "failed while the server is asked")
  game:lose()
  Expect.equal(game.board.failed, true, "failed after it was lost")
  game:step(31)
  Expect.equal(game.board.phase, "connecting")
  Expect.equal(game.board.failed, true, "failed until another connection ends well")
  game:open()
  game:answer(LIST)
  Expect.equal(game.board.failed, false, "failed after an answer")
end

return tests
