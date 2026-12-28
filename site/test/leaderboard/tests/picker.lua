-- Picking three letters.

local Expect = require("expect")
local Leaderboard = require("leaderboard")

local tests = {}

tests["a letter turns from A to Z and around"] = function()
  local picker = Leaderboard.new_picker()
  Expect.equal(Leaderboard.word(picker), "AAA")
  Leaderboard.turn(picker, 1)
  Expect.equal(Leaderboard.word(picker), "BAA")
  Leaderboard.turn(picker, -2)
  Expect.equal(Leaderboard.word(picker), "ZAA")
  Leaderboard.turn(picker, 1)
  Expect.equal(Leaderboard.word(picker), "AAA")
end

tests["it moves between the three letters and OK, and stops at both ends"] = function()
  local picker = Leaderboard.new_picker("NEK")
  Leaderboard.move(picker, -1)
  Expect.equal(picker.place, 1)
  Leaderboard.move(picker, 1)
  Leaderboard.turn(picker, 1)
  Expect.equal(Leaderboard.word(picker), "NFK")
  Leaderboard.move(picker, 9)
  Expect.equal(picker.place, Leaderboard.OK)
  Leaderboard.turn(picker, 1)
  Expect.equal(Leaderboard.word(picker), "NFK", "OK doesn't turn: the letters")
end

tests["confirming goes on to the next letter, and gives the letters on OK"] = function()
  local picker = Leaderboard.new_picker("NEK")
  for place = 2, Leaderboard.OK do
    Expect.equal(Leaderboard.confirm(picker), nil)
    Expect.equal(picker.place, place, "the place")
  end
  Expect.equal(Leaderboard.confirm(picker), "NEK")
end

return tests
