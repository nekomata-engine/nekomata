-- Unlocking, counting towards a goal, and the queue of what's new.

local Achievements = require("achievements")
local Expect = require("expect")
local Fixture = require("fixture")

local tests = {}

tests["an achievement unlocks once"] = function()
  local book = Fixture.start()
  Expect.equal(book.unlocked.first_boss, nil, "before")
  Expect.equal(Achievements.unlock(book, "first_boss"), true, "the first unlock")
  Expect.equal(book.unlocked.first_boss, true, "after")
  Expect.equal(Achievements.unlock(book, "first_boss"), false, "the second unlock")
  Expect.equal(Fixture.announced(book), "First blood")
end

tests["a count unlocks its achievement at the goal, and stops there"] = function()
  local book = Fixture.start()
  Expect.equal(Achievements.add(book, "bosses_3"), false, "the first add")
  Expect.equal(book.counts.bosses_3, 1, "the count after one")
  Expect.equal(book.unlocked.bosses_3, nil, "before the goal")
  Expect.equal(Achievements.add(book, "bosses_3", 5), true, "the add that passes the goal")
  Expect.equal(book.counts.bosses_3, 3, "the count at the goal")
  Expect.equal(book.unlocked.bosses_3, true, "at the goal")
  Expect.equal(Achievements.add(book, "bosses_3"), false, "an add after the goal")
  Expect.equal(book.counts.bosses_3, 3, "the count after the goal")
  Expect.equal(Fixture.announced(book), "Hunter")
end

tests["unlocks wait in the queue in their order, with the game's own fields"] = function()
  local book = Fixture.start()
  Achievements.unlock(book, "untouched")
  Achievements.add(book, "bosses_3", 3)
  Achievements.unlock(book, "first_boss")
  Expect.equal(Achievements.next_unlocked(book).name, "Untouched")
  Expect.equal(Achievements.next_unlocked(book).sprite, 7, "the sprite")
  Expect.equal(Fixture.announced(book), "First blood", "the rest")
  Expect.equal(Achievements.next_unlocked(book), nil, "an empty queue")
end

tests["a goal such as 3.0 counts in whole numbers"] = function()
  local book = Fixture.start(nil, { { id = "bosses_3", goal = 3.0 } })
  Achievements.add(book, "bosses_3", 2.0)
  Expect.equal(tostring(book.counts.bosses_3), "2", "the count")
  Achievements.add(book, "bosses_3", 4)
  Expect.equal(tostring(book.counts.bosses_3), "3", "the count at the goal")
end

return tests
