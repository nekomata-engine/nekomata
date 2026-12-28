-- achievements.lua at work, with a pretend shop beside the game's own list.
-- Take the shop offline, beat a boss, and see what a restart does.

Achievements = require("achievements")

local LIST = {
  { id = "first_boss", name = "First blood" },
  { id = "untouched", name = "Untouched" },
  { id = "bosses_3", name = "Hunter", goal = 3 },
}
local POPUP_TIME = 1.5 -- seconds
local RIGHT = 172

-- A real shop would hand these to its SDK, under its own ids. It can be told
-- the same thing twice.
local function shop_unlock(id)
  if State.shop.is_online then State.shop.unlocked[id] = true end
end

local function shop_progress(id, count)
  if State.shop.is_online then State.shop.counts[id] = count end
end

Achievements.setup({ list = LIST, shop = { unlock = shop_unlock, progress = shop_progress } })

function _init()
  State = { choice = 1, popup_time = 0, shop = { is_online = true, unlocked = {}, counts = {} } }
  State.book = Achievements.new() -- a real game gives it what its save holds
end

-- A real game would save when either returns true.
local function beat_boss()
  Achievements.unlock(State.book, "first_boss")
  Achievements.add(State.book, "bosses_3")
end

local function beat_boss_unhurt()
  beat_boss()
  Achievements.unlock(State.book, "untouched")
end

local function switch_shop()
  State.shop.is_online = not State.shop.is_online
end

local function restart()
  State.book, State.popup = Achievements.new(Achievements.to_save(State.book)), nil
end

local function choices()
  return {
    { "Beat a boss", beat_boss },
    { "Beat one unhurt", beat_boss_unhurt },
    { State.shop.is_online and "Take shop offline" or "Put shop online", switch_shop },
    { "Restart the game", restart },
  }
end

local function update_popup(dt)
  State.popup_time = State.popup_time - dt
  if State.popup_time > 0 and State.popup then return end
  State.popup, State.popup_time = Achievements.next_unlocked(State.book), POPUP_TIME
end

function _update(dt)
  local list = choices()
  if input.pressed(input.UP) then State.choice = State.choice - 1 end
  if input.pressed(input.DOWN) then State.choice = State.choice + 1 end
  State.choice = util.wrap(State.choice, 1, #list + 1)
  if input.pressed(input.BTN1) then list[State.choice][2]() end
  update_popup(dt)
end

-- `progress` is the game's book, or what the shop has.
local function draw_list(title, progress, y)
  gfx.text(title, 10, y, gfx.COLOR_YELLOW)
  for i, entry in ipairs(LIST) do
    local color = progress.unlocked[entry.id] and gfx.COLOR_GREEN or gfx.COLOR_LIGHT_GRAY
    local line = y + 3 + i * 14
    gfx.text(entry.name, 10, line, color)
    if entry.goal then gfx.text((progress.counts[entry.id] or 0) .. "/" .. entry.goal, 120, line, color) end
  end
end

local function draw_choices()
  gfx.text("ACHIEVEMENTS", RIGHT, 8, gfx.COLOR_YELLOW)
  for i, choice in ipairs(choices()) do
    local is_chosen = i == State.choice
    gfx.text((is_chosen and "> " or "  ") .. choice[1], RIGHT, 14 + i * 14, is_chosen and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end
end

local function draw_popup()
  if not State.popup then return end
  gfx.rect_fill(RIGHT - 4, 98, 146, 38, gfx.COLOR_DARK_PURPLE)
  gfx.text("Unlocked!", RIGHT + 2, 102, gfx.COLOR_PEACH)
  gfx.text(State.popup.name, RIGHT + 2, 117, gfx.COLOR_WHITE)
end

function _draw(_dt)
  gfx.clear(gfx.COLOR_DARK_BLUE)
  gfx.rect_fill(162, 0, 158, 180, gfx.COLOR_BLACK)
  draw_list("THE GAME", State.book, 8)
  draw_list(State.shop.is_online and "THE SHOP" or "THE SHOP, OFFLINE", State.shop, 88)
  draw_choices()
  draw_popup()
  gfx.text("Arrows and " .. (input.mapping_for(input.BTN1) or "button 1"), RIGHT, 158, gfx.COLOR_LIGHT_GRAY)
end
