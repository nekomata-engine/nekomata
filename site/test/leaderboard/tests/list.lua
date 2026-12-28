-- The top 10 and the player's own place.

local Expect = require("expect")
local Leaderboard = require("leaderboard")
local StandIn = require("stand_in")

local LIST = StandIn.LIST
local tests = {}

tests["the list is asked for while the game shows it, and again after each pause"] = function()
  local game = StandIn.game()
  game:step(5)
  Expect.equal(#game.connections, 0, "connections before the game shows it")
  game.wants_list = true
  game:open()
  Expect.equal(game:asked().type, "list")
  Expect.equal(game:asked().player, nil, "someone who doesn't post stays unknown: the id")
  game:answer(LIST)
  Expect.equal(#game.board.list.entries, 2, "entries")
  Expect.equal(#game:connection().sent, 1, "messages")
  game:step(29)
  Expect.equal(#game.connections, 1, "connections during the pause")
  game:step(2)
  Expect.equal(#game.connections, 2, "connections after it")
end

tests["a player who posts sees their own place"] = function()
  local game = StandIn.game(StandIn.posting())
  game.wants_list = true
  game:open()
  Expect.equal(game:asked().player, StandIn.ID)
  game:answer(LIST .. "\nown\t37\t120")
  Expect.equal(game.board.list.own.rank, 37)
  Expect.equal(game.board.list.own.score, 120)
end

tests["a list that the game stopped showing isn't asked for later"] = function()
  local game = StandIn.game()
  game.wants_list, game.allowed = true, false
  game:step(1)
  game.wants_list, game.allowed = false, true
  game:step(60)
  Expect.equal(#game.connections, 0, "connections")
end

tests["lines and fields that the library doesn't know are skipped"] = function()
  local game = StandIn.game()
  game.wants_list = true
  game:open()
  game:answer("list\tv2\nnews\thello\nentry\t1\tNEK\t900\tgold\nentry\tone\tBAD\t5\nentry\t2\tbad\t5\nentry\t2\nentry\nown\t1\n\t\nentry\t2\tOMA\t650")
  Expect.equal(#game.board.list.entries, 2, "entries")
  Expect.equal(game.board.list.entries[1].score, 900)
  Expect.equal(game.board.list.entries[2].letters, "OMA")
  Expect.equal(game.board.list.own, nil, "a place without a score")
end

tests["a list has ten entries at most"] = function()
  local game = StandIn.game()
  game.wants_list = true
  game:open()
  local lines = { "list" }
  for rank = 1, 12 do table.insert(lines, ("entry\t%d\tNEK\t%d"):format(rank, 100 - rank)) end
  game:answer(table.concat(lines, "\n"))
  Expect.equal(#game.board.list.entries, 10, "entries")
end

tests["the list is fresh until the game can't renew it, and has the date it arrived"] = function()
  local game = StandIn.game()
  Expect.equal(game.board.fresh, false, "fresh without a list")
  game.wants_list = true
  game:open()
  local before = os.time()
  game:answer(LIST)
  game:step()
  Expect.equal(game.board.fresh, true, "fresh once it arrived")
  local date = game.board.list.date
  Expect.equal(date >= before and date <= os.time(), true, "the date is right")
  game:step(31)
  Expect.equal(game.board.fresh, true, "fresh while it's renewed")
  game:lose()
  Expect.equal(game.board.fresh, false, "fresh once that failed")
  Expect.equal(game.board.failed, true, "failed")
  Expect.equal(#game.board.list.entries, 2, "the entries that stay")
end

tests["a list from the save isn't fresh"] = function()
  local game = StandIn.game()
  game.wants_list = true
  game:open()
  game:answer(LIST)
  local again = StandIn.game(Leaderboard.to_save(game.board))
  Expect.equal(#again.board.list.entries, 2, "entries")
  Expect.equal(again.board.fresh, false, "fresh")
end

tests["a refused list isn't asked for again before the pause"] = function()
  local game = StandIn.game()
  game.wants_list = true
  game:open()
  game:answer("refused\trules")
  Expect.equal(#game:connection().sent, 1, "messages")
  Expect.equal(game.board.fresh, false, "fresh")
  game:step(29)
  Expect.equal(#game.connections, 1, "connections")
end

tests["the list stays fresh when only a run was refused, and not when the list was"] = function()
  local game = StandIn.game(StandIn.posting())
  game.wants_list = true
  game:open()
  game:answer(LIST)
  game:step()
  game.wants_list = false
  Leaderboard.post(game.board, { score = 5, seconds = 1 })
  game:open()
  game:answer("refused\ttoo-high")
  game:step()
  Expect.equal(game.board.fresh, true, "fresh after a refused run")
  game:step(30)
  game.wants_list = true
  game:open()
  game:answer("refused\ttoo-often")
  Expect.equal(game.board.fresh, false, "fresh after a refused list")
end

tests["the list that the game shows is still asked for after a refusal"] = function()
  for _, reason in ipairs({ "too-high", "letters" }) do
    local game = StandIn.game(StandIn.posting())
    Leaderboard.post(game.board, { score = 650, seconds = 60 })
    game.wants_list = true
    game:open()
    Expect.equal(game:asked().type, "post")
    game:answer("refused\t" .. reason)
    Expect.equal(game:asked().type, "list", reason .. ": the next message")
  end
end

tests["a run that can't be posted yet doesn't cut the list's pause short"] = function()
  local game = StandIn.game()
  game.wants_list = true
  game:open()
  Leaderboard.post(game.board, { score = 650, seconds = 60 })
  game:lose()
  game:step(29)
  Expect.equal(#game.connections, 1, "connections")
end

return tests
