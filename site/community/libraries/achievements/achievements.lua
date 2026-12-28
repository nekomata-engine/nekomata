-- achievements.lua: which achievements a game has, which ones the player has
-- unlocked, and how far they are with those that count. Saving, drawing and
-- sound are the game's.
--
-- 1. List them at the top of main.lua. `goal` makes one that counts. The other
--    fields are yours: the library gives them back as they are.
--
--      Achievements = require("achievements")
--      Achievements.setup({
--        list = {
--          { id = "first_boss", name = "First blood" },
--          { id = "bosses_10", name = "Hunter", goal = 10 },
--        },
--      })
--
--    An id is for good: it's in your players' saves, and at the shop. Once the
--    game is out, never rename one or use it again for something else.
--
-- 2. Keep the book in State, so it survives live reload, and what `to_save`
--    gives you in your save.
--
--      local function save()
--        neko.save({ achievements = Achievements.to_save(State.book) })
--      end
--
--      function _init()
--        local saved = neko.load() or {}
--        State = { book = Achievements.new(saved.achievements) }
--      end
--
-- 3. Unlock and count. Both return true when that unlocked the achievement, and
--    do nothing once it is.
--
--      if Achievements.unlock(State.book, "first_boss") then save() end
--      if Achievements.add(State.book, "bosses_10") then save() end
--
--    Save the counts at quiet moments too, such as the end of a level: the game
--    isn't told when the player quits.
--
-- 4. Show what's new. Take the next one when the last has left the screen, and
--    save then too: `new` unlocks an achievement when an update lowered its goal
--    to what the player already did.
--
--      if not State.popup then
--        State.popup = Achievements.next_unlocked(State.book)
--        if State.popup then save() end
--      end
--
--    For a list, go through yours, and read `State.book.unlocked[id]` and
--    `State.book.counts[id]`. Both are nil until something happens.
--
-- 5. For a shop, such as Steam or Google Play, give `setup` a `shop` with two
--    functions. The engine doesn't connect to any shop yet.
--
--      shop = {
--        unlock = function(id) ... end,
--        progress = function(id, count, goal) ... end,
--      }
--
--    `count` is the total so far. When it reaches the goal, `unlock` follows.
--    `new` tells the shop everything again, so what it missed while the player
--    was offline reaches it at the next start: hearing the same thing twice must
--    do no harm. The shop's own ids, the network and how often to send are for
--    your two functions to handle. An error in them stops the game's call.

local Achievements = {}

---@class Achievements.Settings
---@field list Achievements.Entry[]
---@field shop? Achievements.Shop

---@class Achievements.Entry
---@field id string
---@field goal? integer how much to count before it unlocks
---@field [string] any the game's own fields, such as a name

---@class Achievements.Shop
---@field unlock fun(id: string)
---@field progress fun(id: string, count: integer, goal: integer)

---@class Achievements.Book what the player has. Read `unlocked` and `counts`, and change them only through the functions.
---@field unlocked table<string, true> by id
---@field counts table<string, integer> by id, up to the goal
---@field queue string[] the ids that `next_unlocked` hasn't given yet
---@field others Achievements.Kept what the save holds for achievements that aren't in the list

---@class Achievements.Kept
---@field unlocked table<string, true>
---@field counts table<string, integer>

-- The largest whole number that JSON and LuaJIT keep exact.
local MAX_WHOLE = 2 ^ 53 - 1

-- A live reload runs this file again, and then the `setup` in main.lua.
---@type { list: Achievements.Entry[], by_id: table<string, Achievements.Entry>, shop?: Achievements.Shop }
local settings

-- A whole number from 1 up, or nil.
local function whole(value)
  if type(value) ~= "number" or value ~= math.floor(value) then return nil end
  return value >= 1 and value <= MAX_WHOLE and math.floor(value) or nil
end

-- An achievement's goal, 3 for 3.0. nil without one, or without the achievement.
local function goal_of(entry)
  return entry and entry.goal and whole(entry.goal)
end

local function table_or_empty(value)
  return type(value) == "table" and value or {}
end

-- Stops with an error at the line of the game that called the library.
local function check(passed, message)
  if not passed then error(message, 3) end
end

-- -- What a game calls.

-- Call it at the top of main.lua, where a live reload runs it again.
---@param given Achievements.Settings
function Achievements.setup(given)
  check(type(given.list) == "table", "setup needs `list`, the game's achievements")
  local by_id = {}
  for i, entry in ipairs(given.list) do
    local id = type(entry) == "table" and entry.id
    check(type(id) == "string" and id ~= "", ("achievement %d needs an `id`, a text"):format(i))
    check(not by_id[id], ("two achievements have the id %q"):format(id))
    check(entry.goal == nil or whole(entry.goal), ("the `goal` of %q must be a whole number from 1 up"):format(id))
    by_id[id --[[@as string]]] = entry
  end
  local shop = given.shop
  if shop ~= nil then
    check(type(shop) == "table", "`shop` must be a table")
    check(type(shop.unlock) == "function", "the shop needs a function `unlock`")
    check(type(shop.progress) == "function", "the shop needs a function `progress`")
  end
  settings = { list = given.list, by_id = by_id, shop = shop }
end

local function record_unlock(book, id)
  book.unlocked[id] = true
  table.insert(book.queue, id)
end

-- Moves what the save held for an achievement among the game's own, once it's in
-- the list. A live reload can add it at any time.
local function adopt(book, entry)
  local id, others = entry.id, book.others
  if others.unlocked[id] then
    book.unlocked[id], others.unlocked[id] = true, nil
  end
  if others.counts[id] and goal_of(entry) then
    book.counts[id], others.counts[id] = others.counts[id], nil
  end
end

-- Tells the shop all there is to know about an achievement.
local function tell_shop(book, entry)
  local shop, count, goal = settings.shop, book.counts[entry.id], goal_of(entry)
  if not shop then return end
  if count and goal then shop.progress(entry.id, count, goal) end
  if book.unlocked[entry.id] then shop.unlock(entry.id) end
end

-- The book to keep in State. `saved` is what `to_save` gave, or nil. What's
-- damaged in it is dropped. A count that reaches a goal you lowered unlocks here,
-- and isn't in the save yet.
---@param saved any
---@return Achievements.Book
function Achievements.new(saved)
  check(settings, "call Achievements.setup first")
  local raw = table_or_empty(saved)
  local book = { unlocked = {}, counts = {}, queue = {}, others = { unlocked = {}, counts = {} } }
  for id, value in pairs(table_or_empty(raw.unlocked)) do
    if type(id) == "string" and value == true then book.others.unlocked[id] = true end
  end
  for id, value in pairs(table_or_empty(raw.counts)) do
    if type(id) == "string" then book.others.counts[id] = whole(value) end
  end
  for _, entry in ipairs(settings.list) do
    adopt(book, entry)
    local count, goal = book.counts[entry.id], goal_of(entry)
    if count and count >= goal then
      book.counts[entry.id] = goal
      if not book.unlocked[entry.id] then record_unlock(book, entry.id) end
    end
    tell_shop(book, entry)
  end
  return book
end

local function joined(first, second)
  local all = {}
  for id, value in pairs(first) do all[id] = value end
  for id, value in pairs(second) do all[id] = value end
  return all
end

-- A plain table for `neko.save`.
---@param book Achievements.Book
---@return Achievements.Kept
function Achievements.to_save(book)
  return {
    unlocked = joined(book.others.unlocked, book.unlocked),
    counts = joined(book.others.counts, book.counts),
  }
end

-- Unlocks an achievement without a goal.
---@param book Achievements.Book
---@param id string
---@return boolean is_new
function Achievements.unlock(book, id)
  local entry = settings.by_id[id]
  check(entry, ("no achievement has the id %q"):format(tostring(id)))
  check(not entry.goal, ("%q has a goal: use Achievements.add"):format(id))
  adopt(book, entry)
  if book.unlocked[id] then return false end
  record_unlock(book, id)
  tell_shop(book, entry)
  return true
end

-- Counts towards an achievement with a goal, which unlocks it.
---@param book Achievements.Book
---@param id string
---@param amount? integer 1 without it
---@return boolean is_new whether this unlocked it
function Achievements.add(book, id, amount)
  local entry = settings.by_id[id]
  local goal = goal_of(entry)
  check(entry, ("no achievement has the id %q"):format(tostring(id)))
  check(goal, ("%q has no goal: use Achievements.unlock"):format(id))
  local added = whole(amount == nil and 1 or amount)
  check(added, "the amount must be a whole number from 1 up")
  adopt(book, entry)
  if book.unlocked[id] then return false end
  local count = math.min((book.counts[id] or 0) + added, goal)
  book.counts[id] = count
  if count == goal then record_unlock(book, id) end
  tell_shop(book, entry)
  return count == goal
end

-- Takes the oldest unlock that hasn't been shown out of the queue.
---@param book Achievements.Book
---@return Achievements.Entry? entry from the list, or nil when there's none
function Achievements.next_unlocked(book)
  while book.queue[1] do
    -- A live reload can have taken the achievement off the list
    local entry = settings.by_id[table.remove(book.queue, 1)]
    if entry then return entry end
  end
end

return Achievements
