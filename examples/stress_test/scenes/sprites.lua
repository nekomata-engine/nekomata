-- One unit of load: a sprite moves in a straight line, wraps at the screen's
-- edge, and is drawn with its own gfx.spr call.
--
-- Exactly: sprite 1 or 2, taking turns. Each starts at a random whole pixel
-- and moves 1 to 3 whole pixels a frame on each axis, either way. One that
-- has left the screen comes back in on the other side.

local Rng = require("rng")

local MAX_SPEED = 3 -- pixels per frame

local function random_speed(rng)
  local speed = Rng.int(rng, 1, MAX_SPEED)
  return Rng.int(rng, 0, 1) == 0 and -speed or speed
end

local function new_sprite(rng, index)
  return {
    index = index,
    x = Rng.int(rng, 1 - neko.SPRITE_SIZE, neko.GAME_W - 1),
    y = Rng.int(rng, 1 - neko.SPRITE_SIZE, neko.GAME_H - 1),
    vx = random_speed(rng),
    vy = random_speed(rng),
  }
end

local Sprites = {
  name = "Sprites",
  unit = "sprites",
  start_load = 500,
}

function Sprites.enter(data)
  data.sprites = {}
end

function Sprites.set_load(data, load)
  local sprites = data.sprites
  for i = #sprites + 1, load do
    sprites[i] = new_sprite(data.rng, i % 2 + 1)
  end
  for i = #sprites, load + 1, -1 do
    sprites[i] = nil
  end
end

function Sprites.update(data)
  local size = neko.SPRITE_SIZE
  local width, height = neko.GAME_W, neko.GAME_H
  local sprites = data.sprites
  for i = 1, #sprites do
    local sprite = sprites[i]
    local x = sprite.x + sprite.vx
    local y = sprite.y + sprite.vy
    if x >= width then
      x = x - width - size
    elseif x <= -size then
      x = x + width + size
    end
    if y >= height then
      y = y - height - size
    elseif y <= -size then
      y = y + height + size
    end
    sprite.x = x
    sprite.y = y
  end
end

function Sprites.draw(data)
  local spr = gfx.spr
  local sprites = data.sprites
  for i = 1, #sprites do
    local sprite = sprites[i]
    spr(sprite.index, sprite.x, sprite.y)
  end
end

return Sprites
