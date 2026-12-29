-- One unit of load: a short-lived table is made, with four fields: two
-- numbers, a new string and a small table. Nothing is drawn for it.
--
-- Exactly: `made` counts the tables since the scene began, from 1. The i-th
-- table of a frame is
--   x     i
--   y     made
--   name  a text of 12 characters: "id" and `made` in 10 digits, such as
--         "id0000000042". No two tables share one, so each is a new text in
--         memory, even where the language keeps equal texts only once
--   size  a table with two numbers, w = i and h = made
--
-- 200 tables stay alive from the scene's start to its end, so that the
-- collector has something to walk through. They take turns holding the new
-- tables, one each: a new table goes in the `item` field of the next of the
-- 200, starting over at the first one each frame, and the table it takes the
-- place of is garbage. So no new table can be left out as unused, and up to
-- 600 tables are alive at a time: the 200, the newest table each one holds, and
-- that table's small one.

local KEPT = 200

local MemoryChurn = {
  name = "Memory churn",
  unit = "tables",
  start_load = 500,
}

function MemoryChurn.enter(data)
  data.made = 0
  data.kept = {}
  for i = 1, KEPT do
    data.kept[i] = { item = false }
  end
end

function MemoryChurn.set_load(data, load)
  data.load = load
end

function MemoryChurn.update(data)
  local format = string.format
  local kept = data.kept
  local made = data.made
  for i = 1, data.load do
    made = made + 1
    kept[(i - 1) % KEPT + 1].item = {
      x = i,
      y = made,
      name = format("id%010d", made),
      size = { w = i, h = made },
    }
  end
  data.made = made
end

-- The readout is all there is to see.
function MemoryChurn.draw() end

return MemoryChurn
