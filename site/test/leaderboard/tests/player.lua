-- The player's yes or no, their letters and their entry.

local Expect = require("expect")
local Leaderboard = require("leaderboard")
local StandIn = require("stand_in")

local LIST = StandIn.LIST
local tests = {}

local function posts(game, score)
  Leaderboard.post(game.board, { score = score, seconds = 60 })
end

tests["not asked yet, yes and no are different"] = function()
  local game = StandIn.game()
  Expect.equal(game.board.player.posting, nil, "before the question")
  Leaderboard.leave(game.board)
  Expect.equal(game.board.player.posting, false, "after a no")
  game:step(60)
  Expect.equal(#game.connections, 0, "connections: there's no entry to remove")
  Expect.equal(Leaderboard.sign(game.board, "NEK"), true)
  Expect.equal(game.board.player.posting, true, "after a yes")
end

tests["a no drops the unsent run"] = function()
  local game = StandIn.game()
  posts(game, 300)
  Leaderboard.leave(game.board)
  Leaderboard.sign(game.board, "NEK")
  game:step(1)
  Expect.equal(#game.connections, 0, "connections")
end

tests["each player gets an id of their own, whatever the game's random seed"] = function()
  local ids = {}
  for i = 1, 50 do
    math.randomseed(1)
    local game = StandIn.game()
    Leaderboard.sign(game.board, "NEK")
    local id = game.board.player.id or "none"
    Expect.equal(id:match("^[0-9a-f]+$") and #id, 32, "the id's length")
    Expect.equal(ids[id], nil, "another player with id " .. i)
    ids[id] = i
  end
end

tests["other letters reach the server, after the run that waits"] = function()
  local game = StandIn.game(StandIn.posting())
  posts(game, 650)
  Leaderboard.sign(game.board, "NEK")
  game:open()
  Expect.equal(game:asked().type, "post", "the first message")
  Expect.equal(game:asked().letters, "NEK")
  game:answer(LIST)
  Expect.equal(game:asked().type, "letters", "the second message")
  Expect.equal(game:asked().letters, "NEK")
  Expect.equal(game:asked().player, StandIn.ID)
  game:answer(LIST)
  Expect.equal(#game:connection().sent, 2, "messages")
  Leaderboard.sign(game.board, "NEK")
  game:step(60)
  Expect.equal(#game.connections, 1, "connections after signing with the same letters")
end

tests["other letters chosen while an answer is awaited are sent next"] = function()
  local game = StandIn.game(StandIn.posting())
  posts(game, 650)
  game:open()
  Leaderboard.sign(game.board, "NEK")
  game:answer(LIST .. "\nown\t2\t650")
  Expect.equal(game:asked().type, "letters")
  Expect.equal(game:asked().letters, "NEK")
  Leaderboard.sign(game.board, "ZED")
  game:answer(LIST)
  Expect.equal(game:asked().letters, "ZED", "the last letters")
  game:answer(LIST)
  Expect.equal(game:connection().status, "closed")
end

tests["refused letters are never sent again, and the run waits for others"] = function()
  local game = StandIn.game(StandIn.posting())
  posts(game, 650)
  game:open()
  game:answer("refused\tletters")
  Expect.equal(game.board.unsent.score, 650, "the unsent score")
  Expect.equal(Leaderboard.needs_letters(game.board), true, "needs letters")
  game:step(60)
  Expect.equal(#game.connections, 1, "connections")
  Expect.equal(Leaderboard.sign(game.board, "OMA"), false, "signing with them again")
  Leaderboard.sign(game.board, "BAD")
  Expect.equal(Leaderboard.needs_letters(game.board), false, "needs letters, with others")
  game:open()
  game:answer("refused\tletters")
  Expect.equal(Leaderboard.sign(game.board, "OMA"), false, "signing with the first ones")
  Leaderboard.sign(game.board, "NEK")
  game:open()
  Expect.equal(game:asked().letters, "NEK")
  Expect.equal(game:asked().score, "650")
end

tests["a change to refused letters isn't sent again"] = function()
  local game = StandIn.game(StandIn.posting())
  Leaderboard.sign(game.board, "BAD")
  game:open()
  Expect.equal(game:asked().type, "letters")
  game:answer("refused\tletters")
  game:step(60)
  Expect.equal(#game.connections, 1, "connections")
  Leaderboard.sign(game.board, "NEK")
  game:open()
  Expect.equal(game:asked().type, "letters")
  Expect.equal(game:asked().letters, "NEK")
end

tests["letters refused after the player chose others don't stop the others"] = function()
  local game = StandIn.game(StandIn.posting())
  posts(game, 650)
  game:open()
  Leaderboard.sign(game.board, "NEK")
  game:answer("refused\tletters")
  Expect.equal(game:asked().letters, "NEK")
  Expect.equal(game:asked().score, "650")
  Expect.equal(Leaderboard.needs_letters(game.board), false, "needs letters")
end

tests["a change of letters stays for later when the server is too busy, and goes when it's refused for good"] = function()
  local game = StandIn.game(StandIn.posting())
  Leaderboard.sign(game.board, "NEK")
  game:open()
  game:answer("refused\ttoo-often")
  game:step(31)
  game:open()
  Expect.equal(#game.connections, 2, "connections")
  Expect.equal(game:asked().letters, "NEK")
  game:answer("refused\trules")
  game:step(60)
  Expect.equal(#game.connections, 2, "connections after the refusal")
end

tests["letters other than three from A to Z are an error"] = function()
  local game = StandIn.game()
  for _, letters in ipairs({ "nek", "NE", "NEKO", "N1K", 123, false }) do
    Expect.equal(pcall(Leaderboard.sign, game.board, letters), false, tostring(letters))
  end
  Expect.equal(game.board.player.posting, nil, "the player's answer")
end

tests["leaving drops the unsent run and removes the entry"] = function()
  local game = StandIn.game(StandIn.posting())
  posts(game, 650)
  Leaderboard.leave(game.board)
  Expect.equal(game.board.player.posting, false, "the player's answer")
  Expect.equal(game.board.unsent, nil, "the unsent run")
  game:open()
  Expect.equal(game:asked().type, "remove")
  Expect.equal(game:asked().player, StandIn.ID)
  game:answer(LIST .. "\nremoved")
  game:step(60)
  Expect.equal(#game.connections, 1, "connections once it's removed")
end

tests["nothing is posted until the server says that the entry is gone"] = function()
  for _, answer in ipairs({ LIST, "refused\ttoo-often", "refused\trules", "<html>" }) do
    local game = StandIn.game(StandIn.posting())
    Leaderboard.leave(game.board)
    Leaderboard.sign(game.board, "NEK")
    posts(game, 700)
    game:open()
    Expect.equal(game:asked().type, "remove", "the first message")
    game:answer(answer)
    Expect.equal(#game:connection().sent, 1, answer .. ": messages")
    game:step(31)
    game:open()
    Expect.equal(game:asked().type, "remove", answer .. ": the message after the pause")
    game:answer(LIST .. "\nremoved")
    Expect.equal(game:asked().type, "post")
    Expect.equal(game:asked().score, "700")
    Expect.equal(game:asked().letters, "NEK")
  end
end

tests["leaving while an answer is awaited removes the entry it made"] = function()
  local game = StandIn.game(StandIn.posting())
  posts(game, 650)
  game:open()
  Leaderboard.leave(game.board)
  game:answer(LIST .. "\nown\t2\t650")
  Expect.equal(game.board.posted, nil, "the run's place")
  Expect.equal(game.board.list.own, nil, "the player's place")
  Expect.equal(game:asked().type, "remove")
end

tests["a run made after leaving and coming back isn't taken for the one from before"] = function()
  local game = StandIn.game(StandIn.posting())
  posts(game, 650)
  game:open()
  Leaderboard.leave(game.board)
  Leaderboard.sign(game.board, "NEK")
  posts(game, 200)
  game:answer(LIST .. "\nown\t2\t650")
  Expect.equal(game:asked().type, "remove")
  game:answer(LIST .. "\nremoved")
  Expect.equal(game:asked().type, "post")
  Expect.equal(game:asked().score, "200")
end

tests["leaving while other letters are on their way still removes the entry"] = function()
  local game = StandIn.game(StandIn.posting())
  Leaderboard.sign(game.board, "NEK")
  game:open()
  Leaderboard.leave(game.board)
  game:answer(LIST .. "\nown\t2\t650")
  Expect.equal(game:asked().type, "remove")
end

tests["leaving takes the player's place off the list right away"] = function()
  local game = StandIn.game(StandIn.posting())
  posts(game, 650)
  game:open()
  game:answer(LIST .. "\nown\t2\t650")
  Leaderboard.leave(game.board)
  Expect.equal(game.board.list.own, nil, "the player's place")
  Expect.equal(game.board.posted, nil, "the run's place")
end

tests["new letters reach an entry whose old ones were damaged in the save"] = function()
  local game = StandIn.game({ player = { posting = true, id = StandIn.ID, letters = 5 } })
  Leaderboard.sign(game.board, "NEK")
  game:open()
  Expect.equal(game:asked().type, "letters")
  Expect.equal(game:asked().letters, "NEK")
end

return tests
