-- Images: PNGs in `images/`, drawn by name. No grid, no sprite index.
--
-- images/player.png and images/enemy.png are animation strips of
-- 256x256 frames in one row, drawn scaled down with `gfx.img_sspr_ex`.
-- images/arrow.png is a small image that shows the other draw calls:
-- whole, sub-rect, flip, rotate, tint and alpha.
--
-- WASD moves the player, IJKL the enemy. In `nekomata dev`, edit a PNG
-- and save: only that image reloads.

-- Source frame size in the strips.
local FRAME_W, FRAME_H = 256, 256
-- Drawn size in game pixels.
local DISPLAY_SIZE = 32
-- Seconds per animation frame.
local FRAME_TIME = 0.10
-- Walking speed in game pixels per second.
local MOVE_SPEED = 90
-- Actors stay in the top band, above the text and arrow demos.
local PLAY_AREA_H = 90

function _config()
  return { name = "Images" }
end

local function new_actor(name, x, y)
  -- The strip's width tells us how many frames it holds.
  local w = gfx.img_size(name) or FRAME_W
  return {
    name = name,
    x = x,
    y = y,
    speed = MOVE_SPEED,
    frames = w // FRAME_W,
    frame = 1,
    anim_t = 0,
    flip_x = false,
  }
end

function _init()
  State = {
    player = new_actor("player", 40, 40),
    enemy = new_actor("enemy", 240, 40),
    t = 0,
  }
end

local function update_actor(actor, dt, left, right, up, down)
  local dx, dy = 0, 0
  if input.key_held(left) then dx = dx - 1 end
  if input.key_held(right) then dx = dx + 1 end
  if input.key_held(up) then dy = dy - 1 end
  if input.key_held(down) then dy = dy + 1 end
  if dx ~= 0 then actor.flip_x = dx < 0 end

  actor.x = util.clamp(actor.x + dx * actor.speed * dt, 0, neko.GAME_W - DISPLAY_SIZE)
  actor.y = util.clamp(actor.y + dy * actor.speed * dt, 0, PLAY_AREA_H - DISPLAY_SIZE)

  -- Images animate by hand: step through the strip's frames on a timer.
  -- Sprite-sheet animation has an engine API instead: `anim.player`
  -- (see examples/animation).
  if dx ~= 0 or dy ~= 0 then
    actor.anim_t = actor.anim_t + dt
    while actor.anim_t >= FRAME_TIME do
      actor.anim_t = actor.anim_t - FRAME_TIME
      actor.frame = actor.frame % actor.frames + 1
    end
  else
    actor.frame = 1
    actor.anim_t = 0
  end
end

function _update(dt)
  State.t = State.t + dt
  update_actor(State.player, dt, input.KEY_A, input.KEY_D, input.KEY_W, input.KEY_S)
  update_actor(State.enemy, dt, input.KEY_J, input.KEY_L, input.KEY_I, input.KEY_K)
end

local function draw_actor(actor)
  gfx.img_sspr_ex(
    actor.name,
    (actor.frame - 1) * FRAME_W, 0, FRAME_W, FRAME_H, -- source rect: one frame
    actor.x, actor.y, DISPLAY_SIZE, DISPLAY_SIZE, -- dest rect: scaled down
    actor.flip_x, false,
    0,
    gfx.COLOR_TRUE_WHITE,
    1.0
  )
end

-- One labelled cell in the bottom row of arrow demos.
local function label(text, x)
  gfx.text(text, x, 148, gfx.COLOR_LIGHT_GRAY)
end

function _draw()
  gfx.clear(gfx.COLOR_DARK_BLUE)

  draw_actor(State.player)
  draw_actor(State.enemy)
  gfx.text("WASD: player  IJKL: enemy", 6, 92, gfx.COLOR_WHITE)

  local aw, ah = gfx.img_size("arrow")
  assert(aw and ah, "images/arrow.png is missing")
  gfx.text(
    string.format("arrow is %dx%d, has_img(\"missing\") = %s", aw, ah, gfx.has_img("missing")),
    6, 104, gfx.COLOR_LIGHT_GRAY
  )

  local y = 124
  local white = gfx.COLOR_TRUE_WHITE
  gfx.img("arrow", 8, y)
  label("img", 8)
  gfx.img_sspr("arrow", 0, 0, aw // 2, ah // 2, 50, y) -- top-left quarter
  label("sspr", 46)
  gfx.img_ex("arrow", 88, y, true, false, 0, white, 1.0)
  label("flip x", 84)
  gfx.img_ex("arrow", 132, y, false, true, 0, white, 1.0)
  label("flip y", 128)
  gfx.img_ex("arrow", 176, y, false, false, State.t * 2, white, 1.0)
  label("rotate", 172)
  gfx.img_ex("arrow", 220, y, false, false, 0, gfx.COLOR_GREEN, 1.0)
  label("tint", 220)
  local pulse = 0.5 + 0.5 * math.sin(State.t * 3)
  gfx.img("arrow", 262, y, pulse)
  label("alpha", 260)
  -- Twice the size, from the sspr_ex form.
  gfx.img_sspr_ex("arrow", 0, 0, aw, ah, 270, 60, aw * 2, ah * 2, false, false, 0, white, 1.0)

  -- A missing image draws nothing.
  gfx.img("missing", 0, 0)
end
