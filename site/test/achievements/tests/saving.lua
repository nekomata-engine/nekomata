-- What the game keeps in its save, and what comes back from it.

local Achievements = require("achievements")
local Expect = require("expect")
local Fixture = require("fixture")

local tests = {}

tests["unlocks and counts come back from the save, and aren't announced again"] = function()
  local book = Fixture.start()
  Achievements.unlock(book, "first_boss")
  Achievements.add(book, "bosses_3", 2)
  local again = Fixture.start(Fixture.saved(book))
  Expect.equal(again.unlocked.first_boss, true, "the unlock")
  Expect.equal(again.unlocked.untouched, nil, "what wasn't unlocked")
  Expect.equal(again.counts.bosses_3, 2, "the count")
  Expect.equal(Achievements.next_unlocked(again), nil, "the queue")
  Expect.equal(Achievements.add(again, "bosses_3"), true, "the last one")
end

tests["a game without a save starts from nothing"] = function()
  local book = Fixture.start(nil)
  Expect.equal(next(book.unlocked), nil, "unlocks")
  Expect.equal(next(book.counts), nil, "counts")
end

tests["what the save gets is apart from the book"] = function()
  local book = Fixture.start()
  local kept = Achievements.to_save(book)
  Achievements.unlock(book, "first_boss")
  Expect.equal(Fixture.start(kept).unlocked.first_boss, nil, "an unlock after the save")
end

tests["achievements that this version doesn't know are kept, out of sight"] = function()
  local newer = { { id = "first_boss" }, { id = "secret_boss" }, { id = "coins_9", goal = 9 } }
  local book = Fixture.start(nil, newer)
  Achievements.unlock(book, "secret_boss")
  Achievements.add(book, "coins_9", 4)
  local older = Fixture.start(Fixture.saved(book))
  Expect.equal(next(older.unlocked), nil, "unlocks in the older version")
  Expect.equal(next(older.counts), nil, "counts in the older version")
  Achievements.unlock(older, "first_boss")
  local updated = Fixture.start(Fixture.saved(older), newer)
  Expect.equal(updated.unlocked.secret_boss, true, "the unlock, back in the newer version")
  Expect.equal(updated.counts.coins_9, 4, "the count, back in the newer version")
  Expect.equal(updated.unlocked.first_boss, true, "the older version's unlock")
end

tests["a live reload that lists a kept achievement goes on from what the save had"] = function()
  local kept = { unlocked = { secret_boss = true }, counts = { coins_9 = 8 } }
  local book = Fixture.start(kept)
  Achievements.setup({ list = { { id = "secret_boss" }, { id = "coins_9", goal = 9 } } })
  Expect.equal(Achievements.unlock(book, "secret_boss"), false, "an unlock from before")
  Expect.equal(Achievements.add(book, "coins_9"), true, "the last coin")
  Expect.equal(Fixture.saved(book).counts.coins_9, 9, "the saved count")
end

tests["an unlock stays when its goal is raised"] = function()
  local book = Fixture.start()
  Achievements.add(book, "bosses_3", 3)
  local again = Fixture.start(Fixture.saved(book), { { id = "bosses_3", goal = 10 } })
  Expect.equal(again.unlocked.bosses_3, true, "the unlock")
  Expect.equal(Achievements.add(again, "bosses_3"), false, "an add")
end

tests["a goal lowered to what the player did unlocks as the game starts"] = function()
  local book = Fixture.start()
  Achievements.add(book, "bosses_3", 2)
  local again = Fixture.start(Fixture.saved(book), { { id = "bosses_3", name = "Hunter", goal = 1 } })
  Expect.equal(again.unlocked.bosses_3, true, "the unlock")
  Expect.equal(again.counts.bosses_3, 1, "the count")
  Expect.equal(Fixture.announced(again), "Hunter")
end

tests["an achievement that got a goal later stays unlocked"] = function()
  local book = Fixture.start()
  Achievements.unlock(book, "first_boss")
  local again = Fixture.start(Fixture.saved(book), { { id = "first_boss", goal = 5 } })
  Expect.equal(again.unlocked.first_boss, true, "the unlock")
  Expect.equal(Achievements.add(again, "first_boss"), false, "an add")
end

tests["a damaged save loses only what's damaged"] = function()
  for _, damaged in ipairs({
    7, "text", true, {}, { 1, 2 }, { unlocked = 3, counts = "x" },
    { unlocked = { "first_boss" }, counts = { 2 } },
    { unlocked = { first_boss = "yes" }, counts = { bosses_3 = "2" } },
    { unlocked = { first_boss = false }, counts = { bosses_3 = -1 } },
    { unlocked = { first_boss = {} }, counts = { bosses_3 = 1.5 } },
    { counts = { bosses_3 = 0 / 0 } }, { counts = { bosses_3 = math.huge } },
  }) do
    local book = Fixture.start(damaged)
    Expect.equal(next(book.unlocked), nil, "unlocks")
    Expect.equal(next(book.counts), nil, "counts")
    Expect.equal(Achievements.unlock(book, "first_boss"), true, "an unlock")
    Fixture.saved(book)
  end
  local book = Fixture.start({ unlocked = { first_boss = 1, untouched = true }, counts = { bosses_3 = 2, coins = {} } })
  Expect.equal(book.unlocked.untouched, true, "the unlock that's right")
  Expect.equal(book.counts.bosses_3, 2, "the count that's right")
  Fixture.saved(book)
end

tests["the book holds no functions or metatables, and outlives another setup"] = function()
  local book = Fixture.start(nil, nil, Fixture.shop())
  Achievements.unlock(book, "first_boss")
  Achievements.add(book, "bosses_3")
  local function look(value, path)
    Expect.equal(type(value) == "function" or type(value) == "table" and getmetatable(value) ~= nil, false, path .. " is code")
    if type(value) ~= "table" then return end
    for name, inner in pairs(value) do look(inner, path .. "." .. name) end
  end
  look(book, "book")
  -- A live reload runs setup again, here with first_boss gone from the list
  Achievements.setup({ list = { { id = "bosses_3", name = "Hunter", goal = 2 } } })
  Expect.equal(Achievements.add(book, "bosses_3"), true, "the add that reaches the new goal")
  Expect.equal(Fixture.announced(book), "Hunter")
end

return tests
