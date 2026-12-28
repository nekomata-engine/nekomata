-- What a shop is told, during play and as the game starts.

local Achievements = require("achievements")
local Expect = require("expect")
local Fixture = require("fixture")

local tests = {}

tests["the shop hears of each unlock once"] = function()
  local shop = Fixture.shop()
  local book = Fixture.start(nil, nil, shop)
  Expect.equal(shop.take(), "", "a new player's start")
  Achievements.unlock(book, "first_boss")
  Achievements.unlock(book, "first_boss")
  Expect.equal(shop.take(), "unlock first_boss")
end

tests["the shop hears the total of a count, then the unlock"] = function()
  local shop = Fixture.shop()
  local book = Fixture.start(nil, nil, shop)
  Achievements.add(book, "bosses_3")
  Expect.equal(shop.take(), "progress bosses_3 1/3")
  Achievements.add(book, "bosses_3", 5)
  Expect.equal(shop.take(), "progress bosses_3 3/3, unlock bosses_3")
  Achievements.add(book, "bosses_3")
  Expect.equal(shop.take(), "", "after the goal")
end

tests["what a shop missed reaches it at the next start"] = function()
  local shop = Fixture.shop()
  local book = Fixture.start(nil, nil, shop)
  shop.is_down = true
  Achievements.unlock(book, "untouched")
  Achievements.add(book, "bosses_3", 2)
  shop.is_down = false
  Expect.equal(shop.take(), "", "while it was down")
  Fixture.start(Fixture.saved(book), nil, shop)
  Expect.equal(shop.take(), "progress bosses_3 2/3, unlock untouched")
end

tests["a shop added later hears everything from before it"] = function()
  local book = Fixture.start()
  Achievements.unlock(book, "first_boss")
  Achievements.add(book, "bosses_3", 3)
  local shop = Fixture.shop()
  Fixture.start(Fixture.saved(book), nil, shop)
  Expect.equal(shop.take(), "unlock first_boss, progress bosses_3 3/3, unlock bosses_3")
end

tests["the shop hears once of a goal that was lowered to what the player did"] = function()
  local shop = Fixture.shop()
  Fixture.start({ counts = { bosses_3 = 2 } }, { { id = "bosses_3", goal = 2 } }, shop)
  Expect.equal(shop.take(), "progress bosses_3 2/2, unlock bosses_3")
end

tests["the shop never hears of an achievement that this version doesn't know"] = function()
  local shop = Fixture.shop()
  Fixture.start({ unlocked = { secret_boss = true }, counts = { coins_9 = 4 } }, nil, shop)
  Expect.equal(shop.take(), "")
end

tests["a shop that fails doesn't lose the unlock"] = function()
  local shop = Fixture.shop()
  local book = Fixture.start(nil, nil, shop)
  ---@diagnostic disable-next-line: duplicate-set-field
  shop.progress = function() error("the shop broke") end
  Expect.equal(pcall(Achievements.add, book, "bosses_3", 3), false, "the add")
  Expect.equal(book.unlocked.bosses_3, true, "the unlock")
  Expect.equal(Fixture.announced(book), "Hunter")
end

return tests
