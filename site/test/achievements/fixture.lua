-- What the tests share: a list, a shop that records what it's told, and a save
-- that keeps only what JSON can hold.

local Achievements = require("achievements")

local Fixture = {}

Fixture.LIST = {
  { id = "first_boss", name = "First blood" },
  { id = "bosses_3", name = "Hunter", goal = 3, sprite = 7 },
  { id = "untouched", name = "Untouched" },
}

-- `heard` holds each call as text, such as "progress bosses_3 1/3".
function Fixture.shop()
  local shop = { heard = {}, is_down = false }
  local function hear(text)
    if not shop.is_down then table.insert(shop.heard, text) end
  end
  function shop.unlock(id) hear("unlock " .. id) end
  function shop.progress(id, count, goal) hear(("progress %s %d/%d"):format(id, count, goal)) end
  -- What it heard since the last call, in one line.
  function shop.take()
    local text = table.concat(shop.heard, ", ")
    shop.heard = {}
    return text
  end
  return shop
end

-- Starts a game with a list, or with LIST.
function Fixture.start(saved, list, shop)
  Achievements.setup({ list = list or Fixture.LIST, shop = shop })
  return Achievements.new(saved)
end

-- What a save gives back: `neko.save` refuses what JSON can't hold, and so does this.
function Fixture.saved(book)
  local kept = Achievements.to_save(book)
  neko.to_json(kept)
  return kept
end

-- The names in the queue, in one line. It empties the queue.
function Fixture.announced(book)
  local names = {}
  for entry in function() return Achievements.next_unlocked(book) end do table.insert(names, entry.name) end
  return table.concat(names, ", ")
end

return Fixture
