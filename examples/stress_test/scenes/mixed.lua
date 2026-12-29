-- Every other scene pushes one thing. This one does a bit of everything, as
-- a busy game does.
--
-- One unit of load: an enemy moves, looks for its neighbours in a grid and
-- keeps away from them, and is drawn as a sprite with a small health bar.
-- Every 10th also has a label, and every 5th makes a short-lived table. A
-- song plays and a light shader stays on, whatever the load.
--
-- Exactly, at a game resolution of 320 x 180 and with 16 x 16 sprites, where x
-- and y are an enemy's top left corner:
--
-- Swarms. Enemies 1 to 100 are the first swarm, 101 to 200 the second, and
--   so on. An enemy only sees its own swarm, and every swarm is spread over
--   the whole screen. So a full swarm is as crowded at any load, and the
--   neighbour search costs the same per enemy as the load grows. Only the
--   last swarm can have fewer than 100, which makes its search cheaper.
-- Start. x is a random whole number from 0 to 304, y one from 4 to 148.
--   The speed is 1 pixel a frame on each axis, each way at random. Health is
--   a random whole number from 1 to 160.
-- Grid. Cells are 20 x 20 pixels, 16 across and 8 down, with a ring of empty
--   cells around them: 18 x 10. Each frame, one swarm after another, all 180
--   cells are emptied and the swarm's enemies are put in the cells their
--   corners are in. A cell is a linked list, so nothing is allocated.
-- Neighbours. Then each enemy of the swarm, in order, goes through all
--   enemies in its own cell and the 8 around it: about 8, itself included. For
--   each one but itself it works out dx and dy, from the other's corner to
--   its own, and d = dx * dx + dy * dy. The other one is a neighbour when d
--   is below 400, which is 20 pixels. It pushes the enemy away: 0.2 * (1 - d /
--   400) times dx and dy are added to a push that starts at 0.
-- Movement. The enemy moves by its speed plus the push, at once, so those
--   after it in the swarm see it where it is now. The grid keeps it in its
--   old cell until the next frame. Past an edge of the area it starts in, it
--   is put back on that edge, and its speed on that axis turns inwards.
-- Health. It goes down by 1 a frame, and from 1 back to 160.
-- Table. Every 5th enemy makes a new table each frame with four numbers: the
--   push on x and on y, how many neighbours it has, and the d of the nearest
--   one, 400 without any. It replaces the enemy's last one, which is garbage.
-- Drawing. Enemy by enemy, so that sprites, rectangles and text take turns:
--   - sprite 1 or 2 of 16 x 16 pixels, taking turns, at x, y
--   - the health bar, two filled rectangles 2 pixels high, 3 pixels above
--     the sprite: a dark one 16 wide, and over it one as wide as a tenth of
--     the health, rounded up. That one is green, but orange for an enemy
--     whose table says that its nearest neighbour is closer than 12 pixels
--   - for every 10th, a white label of 16 characters under the sprite, such
--     as "Enemy 010 hp 042": the last 3 digits of the enemy's number, and
--     its health, so at least 1 character changes every frame. It is 96
--     pixels wide, centred on the sprite but kept on the screen
-- Song. songs/mixed.lua, in a loop from the scene's start to its end: 5
--   tracks of 32 steps each, 4 steps a beat at 120 beats a minute, so 4
--   seconds. Each track plays one voice at a time, on an instrument of its
--   own in instruments/. The lead and the pad feed the reverb, and the lead
--   and the hat the delay. The instruments are copies of examples/band's, and
--   stay as they are when band's are tuned: a change to them would change the
--   load, and past results would no longer compare.
-- Shader. shaders/light.fs, and light_es.fs for the web and Android: a warm
--   light in the middle of the screen. For every pixel of the window, p is
--   its place in the picture, from (-1, -1) to (1, 1), and the color of the
--   game there is multiplied by
--     (1, 0.95, 0.85) + (0, 0.05, 0.15) * d - 0.25 * d, with d = dot(p, p)
--   It is one texture read and a handful of multiplications.

local Rng = require("rng")
local resize = require("resize")
local Song = require("songs.mixed")

local SWARM = 100 -- enemies

local MAX_X = neko.GAME_W - neko.SPRITE_SIZE
local MIN_Y = 4 -- leaves room for the health bar
local MAX_Y = 148 -- leaves room for the label
local SPEED = 1 -- pixels per frame on each axis
local MAX_HEALTH = 160

local CELL = 20 -- pixels
local GRID_W = 18 -- cells, with the empty one at each end
local GRID_H = 10
local FIRST_CELL = GRID_W + 2 -- the one at the top left of the screen

local SIGHT_SQUARED = 20 * 20
local PUSH = 0.2

local TABLE_EVERY = 5
local LABEL_EVERY = 10
local LABEL = "Enemy %03d hp %03d"
local LABEL_W = 96
local LABEL_NUMBERS = 1000

local BAR_H = 2
local BAR_Y = -3 -- from the sprite's top
local HEALTH_PER_PIXEL = 10
local CLOSE_SQUARED = 12 * 12

local function random_speed(rng)
  return Rng.int(rng, 0, 1) == 0 and -SPEED or SPEED
end

local function new_enemy(rng, index)
  return {
    index = index,
    x = Rng.int(rng, 0, MAX_X),
    y = Rng.int(rng, MIN_Y, MAX_Y),
    vx = random_speed(rng),
    vy = random_speed(rng),
    health = Rng.int(rng, 1, MAX_HEALTH),
    cell = 0,
    next_in_cell = false, -- another enemy, or false at the list's end
    crowd = false, -- every 5th enemy's table
  }
end

-- Puts enemies `first` to `last` in the grid, and no others. A cell holds
-- its first enemy, or false.
local function fill_grid(grid, enemies, first, last)
  local floor = math.floor
  for cell = 1, GRID_W * GRID_H do
    grid[cell] = false
  end
  for i = first, last do
    local enemy = enemies[i]
    local cell = floor(enemy.y / CELL) * GRID_W + floor(enemy.x / CELL) + FIRST_CELL
    enemy.cell = cell
    enemy.next_in_cell = grid[cell]
    grid[cell] = enemy
  end
end

-- How far the enemy's neighbours push it on x and y, how many they are and
-- how far the nearest is, squared.
local function look_around(grid, enemy)
  local x, y = enemy.x, enemy.y
  local push_x, push_y = 0, 0
  local count, nearest = 0, SIGHT_SQUARED
  for row = enemy.cell - GRID_W, enemy.cell + GRID_W, GRID_W do
    for cell = row - 1, row + 1 do
      local other = grid[cell]
      while other do
        if other ~= enemy then
          local dx = x - other.x
          local dy = y - other.y
          local squared = dx * dx + dy * dy
          if squared < SIGHT_SQUARED then
            local push = PUSH * (1 - squared / SIGHT_SQUARED)
            push_x = push_x + push * dx
            push_y = push_y + push * dy
            count = count + 1
            if squared < nearest then nearest = squared end
          end
        end
        other = other.next_in_cell
      end
    end
  end
  return push_x, push_y, count, nearest
end

local function move(enemy, push_x, push_y)
  local x = enemy.x + enemy.vx + push_x
  local y = enemy.y + enemy.vy + push_y
  if x < 0 then
    x = 0
    enemy.vx = SPEED
  elseif x > MAX_X then
    x = MAX_X
    enemy.vx = -SPEED
  end
  if y < MIN_Y then
    y = MIN_Y
    enemy.vy = SPEED
  elseif y > MAX_Y then
    y = MAX_Y
    enemy.vy = -SPEED
  end
  enemy.x = x
  enemy.y = y
end

local function update_enemy(grid, enemy)
  local push_x, push_y, count, nearest = look_around(grid, enemy)
  move(enemy, push_x, push_y)
  enemy.health = enemy.health > 1 and enemy.health - 1 or MAX_HEALTH
  if enemy.index % TABLE_EVERY == 0 then
    enemy.crowd = { push_x = push_x, push_y = push_y, count = count, nearest = nearest }
  end
end

local function draw_enemy(enemy)
  local size = neko.SPRITE_SIZE
  local index, health = enemy.index, enemy.health
  local x, y = enemy.x, enemy.y
  gfx.spr(index % 2 + 1, x, y)

  local crowd = enemy.crowd
  local color = crowd and crowd.nearest < CLOSE_SQUARED and gfx.COLOR_ORANGE or gfx.COLOR_GREEN
  gfx.rect_fill(x, y + BAR_Y, size, BAR_H, gfx.COLOR_DARK_GRAY)
  gfx.rect_fill(x, y + BAR_Y, math.ceil(health / HEALTH_PER_PIXEL), BAR_H, color)

  if index % LABEL_EVERY == 0 then
    local label_x = util.clamp(x + (size - LABEL_W) / 2, 0, neko.GAME_W - LABEL_W)
    gfx.text(string.format(LABEL, index % LABEL_NUMBERS, health), label_x, y + size, gfx.COLOR_WHITE)
  end
end

local Mixed = {
  name = "Mixed",
  unit = "enemies",
  start_load = 100,
}

function Mixed.enter(data)
  data.enemies = {}
  data.grid = {}
  data.song = song.compile(Song)
  song.play(data.song)
  gfx.shader_set("light")
end

function Mixed.set_load(data, load)
  resize(data.enemies, load, function(i)
    return new_enemy(data.rng, i)
  end)
end

function Mixed.update(data)
  local grid, enemies = data.grid, data.enemies
  for first = 1, #enemies, SWARM do
    local last = math.min(first + SWARM - 1, #enemies)
    fill_grid(grid, enemies, first, last)
    for i = first, last do
      update_enemy(grid, enemies[i])
    end
  end
end

function Mixed.draw(data)
  local enemies = data.enemies
  for i = 1, #enemies do
    draw_enemy(enemies[i])
  end
end

function Mixed.exit(data)
  song.stop(data.song)
  gfx.shader_set(nil)
end

return Mixed
