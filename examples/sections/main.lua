-- Sections example: one level song in sections, switched by game state.
--
-- songs/level.lua marks its rows with row markers: an intro that plays
-- once, a calm loop, a two-row combat loop and an outro that stops the
-- song. The game picks a section with `song.jump`, which waits for the
-- playing row to end, so the music changes on the bar, never mid-note.
--
--   BTN1 (J / A) : calm
--   BTN2 (K / B) : combat
--   BTN3 (L / Y) : end (the outro, then silence); after it, BTN1 or
--                  BTN2 starts the song again at that section
--
-- The screen shows the row playing (`song.row`), the section waiting to
-- start, and a dot that pulses on every beat.

local LEVEL = require("songs.level")

-- The section each row belongs to; the combat loop spans rows 2 and 3.
local SECTION_OF = { [0] = "intro", "calm", "combat", "combat", "outro" }
-- The row each section the player can pick starts on.
local FIRST_ROW = { calm = 1, combat = 2, outro = 4 }
-- Where each looping row goes when nothing is pending: the row its
-- markers send play to. A jump there cancels a pending one.
local LOOP_NEXT = { [1] = 1, [2] = 3, [3] = 2 }
local TRACKS = 6

local COLORS = {
  intro = gfx.COLOR_YELLOW,
  calm = gfx.COLOR_BLUE,
  combat = gfx.COLOR_RED,
  outro = gfx.COLOR_PINK,
}

-- Live reload stops every song, leaving the old handle dead; this flag
-- asks `_update` to start the song again. The handle lives outside
-- `State` because it only lasts until the next reload.
SongStale = true

local function start(row)
  Song = song.compile(LEVEL)
  song.play(Song, row)
  SongStale = false
end

-- Asks for `section`. A song that has ended starts again there; a playing
-- one jumps there when its row ends.
local function choose(section)
  local row = song.row(Song)
  if row == nil then
    if section ~= "outro" then start(FIRST_ROW[section]) end
    State.pending = nil
  elseif SECTION_OF[row] == section then
    -- Already here: undo any pending jump by jumping where the loop goes.
    if State.pending and LOOP_NEXT[row] then song.jump(Song, LOOP_NEXT[row]) end
    State.pending = nil
  else
    song.jump(Song, FIRST_ROW[section])
    State.pending = section
  end
end

function _config()
  return {
    name = "Sections -- a song in sections",
    touch_buttons = { input.BTN1, input.BTN2, input.BTN3 },
  }
end

function _init()
  State = { pending = nil }
  SongStale = true
end

function _update()
  if SongStale then start(0) end
  if input.pressed(input.BTN1) then choose("calm") end
  if input.pressed(input.BTN2) then choose("combat") end
  if input.pressed(input.BTN3) then choose("outro") end
  -- The pending section has started (or the song has ended).
  local row = song.row(Song)
  if row == nil or SECTION_OF[row] == State.pending then State.pending = nil end
end

-- The step the song is on within its beat (0 to 3) and the beat of the
-- bar (0 to 3), from the first track playing on this row (every phrase is
-- a bar of 16 steps); nothing once the song has ended.
local function step_in_beat()
  for track = 0, TRACKS - 1 do
    local _, _, step = song.position(Song, track)
    if step then return step % 4, math.floor(step / 4) end
  end
end

function _draw()
  gfx.clear(gfx.COLOR_DARK_BLUE)
  local row = song.row(Song)
  local section = row and SECTION_OF[row] or "ended"
  gfx.text("section: " .. section, 8, 8, COLORS[section] or gfx.COLOR_LIGHT_GRAY)
  if State.pending then
    gfx.text("next: " .. State.pending, 8, 20, COLORS[State.pending])
  end

  -- The song's rows: the playing one filled, the pending one outlined.
  local w = math.floor((neko.GAME_W - 16) / 5)
  for r = 0, 4 do
    local x, y = 8 + r * w, 46
    local name = SECTION_OF[r]
    if r == row then
      gfx.rect_fill(x, y, w - 2, 24, COLORS[name])
    else
      gfx.rect(x, y, w - 2, 24, gfx.COLOR_DARK_GRAY)
    end
    if State.pending and r == FIRST_ROW[State.pending] then
      gfx.rect(x - 1, y - 1, w, 26, gfx.COLOR_WHITE)
    end
    gfx.text("row " .. r, x + 2, y - 10, gfx.COLOR_DARK_GRAY)
    gfx.text(name, x + 3, y + 8, r == row and gfx.COLOR_BLACK or gfx.COLOR_LIGHT_GRAY)
  end

  -- A dot that is biggest on the beat and shrinks until the next one, and
  -- the beat of the bar, 1 to 4.
  local sub, beat = step_in_beat()
  if sub then
    local cx, cy = math.floor(neko.GAME_W / 2), 100
    gfx.circ_fill(cx, cy, 12 - sub * 3, COLORS[section])
    for b = 0, 3 do
      local color = b == beat and gfx.COLOR_WHITE or gfx.COLOR_DARK_GRAY
      gfx.circ_fill(cx - 18 + b * 12, cy + 22, 3, color)
    end
  end

  gfx.text("BTN1: calm   BTN2: combat   BTN3: end", 8, neko.GAME_H - 14, gfx.COLOR_DARK_GRAY)
end
