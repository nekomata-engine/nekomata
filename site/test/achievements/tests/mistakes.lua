-- The errors a developer sees for a wrong list, shop, id or amount.

local Achievements = require("achievements")
local Expect = require("expect")
local Fixture = require("fixture")

local tests = {}

-- The call has to fail, and its message to hold `part`.
local function expect_error(part, call, ...)
  local passed, problem = pcall(call, ...)
  Expect.equal(passed, false, "the call for " .. part)
  Expect.equal(tostring(problem):find(part, 1, true) ~= nil, true, ("%q names %q: it"):format(problem, part))
end

tests["an id that isn't in the list is an error, which names it"] = function()
  local book = Fixture.start()
  expect_error("frist_boss", Achievements.unlock, book, "frist_boss")
  expect_error("boses_3", Achievements.add, book, "boses_3", 1)
  expect_error("nil", Achievements.unlock, book)
end

tests["unlock and add each name the other for the wrong kind of achievement"] = function()
  local book = Fixture.start()
  expect_error("Achievements.add", Achievements.unlock, book, "bosses_3")
  expect_error("Achievements.unlock", Achievements.add, book, "first_boss", 1)
  Achievements.add(book, "bosses_3", 3)
  expect_error("Achievements.add", Achievements.unlock, book, "bosses_3")
end

tests["an amount that isn't a whole number from 1 up is an error"] = function()
  local book = Fixture.start()
  for _, wrong in ipairs({ 0, -1, 1.5, 0 / 0, math.huge, "2" }) do
    ---@diagnostic disable-next-line: param-type-mismatch
    expect_error("amount", Achievements.add, book, "bosses_3", wrong)
  end
  Expect.equal(book.counts.bosses_3, nil, "the count")
end

tests["an error names the line of the game that made the mistake"] = function()
  local book = Fixture.start()
  local _, problem = pcall(function() Achievements.unlock(book, "frist_boss") end)
  Expect.equal(tostring(problem):find("mistakes.lua:", 1, true) ~= nil, true, ("%q names the file: it"):format(problem))
end

tests["setup names what's wrong in the list"] = function()
  for part, list in pairs({
    ["`list`"] = 3,
    ["achievement 2 "] = { { id = "a" }, "b" },
    ["achievement 1 "] = { { name = "no id" } },
    ["\"twice\""] = { { id = "twice" }, { id = "twice" } },
    ["\"half\""] = { { id = "half", goal = 1.5 } },
    ["\"zero\""] = { { id = "zero", goal = 0 } },
  }) do
    expect_error(part, Achievements.setup, { list = list })
  end
  expect_error("`list`", Achievements.setup, {})
end

tests["setup names what a shop is missing"] = function()
  local function nothing() end
  expect_error("`unlock`", Achievements.setup, { list = {}, shop = { progress = nothing } })
  expect_error("`progress`", Achievements.setup, { list = {}, shop = { unlock = nothing } })
  expect_error("`shop`", Achievements.setup, { list = {}, shop = true })
end

return tests
