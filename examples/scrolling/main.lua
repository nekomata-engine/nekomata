-- A world bigger than the screen, scrolled with the Camera.
--
--   arrows / d-pad : walk around the level
--   mouse          : hover a gem to highlight it, click to collect it
--   BTN1 (J / A)   : screen shake, which still works on top of the Camera
--
-- A `util.camera_follow` kept in `State` tracks the player: it holds
-- still while the player walks inside a deadzone in the middle of the
-- screen, eases after them, and never shows past the level's edges. It
-- advances in `_update`, so it slows and stops with the game.
--
-- `gfx.camera(x, y)` at the top of `_draw` shifts every draw call after it,
-- so the world is drawn in world coordinates. `gfx.camera()` puts the
-- Camera back at the origin for the HUD. The mouse stays in screen
-- pixels: add the Camera position to it to get the world point under the
-- cursor.

local LEVEL_W = 960
local LEVEL_H = 576
local TILE = 32
local SPEED = 90 -- px/s
local PLAYER_SIZE = 8
local GEM_SIZE = 6

function _config()
  -- Integer scaling: at a fractional scale some game pixels are a screen
  -- pixel taller than others, and scrolling makes those rows shimmer.
  return { name = "scrolling", pixel_perfect = true }
end

function _init()
  local gems = {}
  -- A loose grid of gems across the whole level, nudged off the grid
  -- lines so the layout doesn't look ruled.
  for gy = 1, 7 do
    for gx = 1, 13 do
      gems[#gems + 1] = {
        x = gx * 70 + (gy % 3) * 12,
        y = gy * 64 + (gx % 4) * 9,
        taken = false,
      }
    end
  end
  local player = { x = LEVEL_W / 2, y = LEVEL_H / 2 }
  local cam = util.camera_follow{
    deadzone_w = 48,
    deadzone_h = 32,
    half_life = 0.15,
    bounds = { x = 0, y = 0, w = LEVEL_W, h = LEVEL_H },
  }
  -- Start on the player instead of sweeping in from the origin.
  cam:snap(player.x + PLAYER_SIZE / 2, player.y + PLAYER_SIZE / 2)
  State = {
    player = player,
    cam = cam,
    gems = gems,
    taken = 0,
  }
end

-- The gem under the screen point (mx, my), or nil. The world point is the
-- screen point plus the Camera position.
local function gem_under(mx, my)
  local wx, wy = mx + State.cam.x, my + State.cam.y
  for _, gem in ipairs(State.gems) do
    if not gem.taken
        and util.point_in_rect(
          { x = wx, y = wy },
          { x = gem.x - 1, y = gem.y - 1, w = GEM_SIZE + 2, h = GEM_SIZE + 2 }) then
      return gem
    end
  end
  return nil
end

function _update(dt)
  local p = State.player
  local dx, dy = 0, 0
  if input.held(input.LEFT) then dx = dx - 1 end
  if input.held(input.RIGHT) then dx = dx + 1 end
  if input.held(input.UP) then dy = dy - 1 end
  if input.held(input.DOWN) then dy = dy + 1 end
  p.x = util.clamp(p.x + dx * SPEED * dt, 0, LEVEL_W - PLAYER_SIZE)
  p.y = util.clamp(p.y + dy * SPEED * dt, 0, LEVEL_H - PLAYER_SIZE)
  State.cam:update(p.x + PLAYER_SIZE / 2, p.y + PLAYER_SIZE / 2, dt)

  if input.mouse_pressed(input.MOUSE_LEFT) then
    local gem = gem_under(input.mouse())
    if gem then
      gem.taken = true
      State.taken = State.taken + 1
    end
  end
  if input.pressed(input.BTN1) then
    effect.screen_shake(0.3, 4)
  end
end

local function draw_world(cam_px, cam_py)
  -- A checkerboard floor, so the scrolling is visible.
  for ty = 0, LEVEL_H / TILE - 1 do
    for tx = 0, LEVEL_W / TILE - 1 do
      local c = (tx + ty) % 2 == 0 and gfx.COLOR_DARK_BLUE or gfx.COLOR_DARK_PURPLE
      gfx.rect_fill(tx * TILE, ty * TILE, TILE, TILE, c)
    end
  end
  gfx.rect(0, 0, LEVEL_W, LEVEL_H, gfx.COLOR_WHITE)

  local hovered = gem_under(input.mouse())
  for _, gem in ipairs(State.gems) do
    if not gem.taken then
      gfx.rect_fill(gem.x, gem.y, GEM_SIZE, GEM_SIZE, gfx.COLOR_YELLOW)
      if gem == hovered then
        gfx.rect(gem.x - 2, gem.y - 2, GEM_SIZE + 4, GEM_SIZE + 4, gfx.COLOR_WHITE)
      end
    end
  end

  -- The player is drawn at its whole-pixel distance from the camera, not at
  -- its own rounded position. The smoothed camera trails the player by a
  -- fraction of a pixel that changes every frame; rounding the two apart
  -- would make the player flicker by a pixel on screen.
  local p, cam = State.player, State.cam
  gfx.rect_fill(cam_px + util.round(p.x - cam.x), cam_py + util.round(p.y - cam.y),
    PLAYER_SIZE, PLAYER_SIZE, gfx.COLOR_PINK)
end

function _draw(_dt)
  gfx.clear(gfx.COLOR_BLACK)

  local cam_px, cam_py = util.round(State.cam.x), util.round(State.cam.y)
  gfx.camera(cam_px, cam_py)
  draw_world(cam_px, cam_py)

  -- The HUD, back at the origin: it stays put while the world scrolls.
  gfx.camera()
  gfx.rect_fill(0, 0, neko.GAME_W, 14, gfx.COLOR_BLACK)
  gfx.text(string.format("gems %d/%d", State.taken, #State.gems), 2, 0, gfx.COLOR_WHITE)
  local cam_label = string.format("camera %d,%d", util.round(State.cam.x), util.round(State.cam.y))
  gfx.text(cam_label, neko.GAME_W - neko.measure_text(cam_label) - 2, 0, gfx.COLOR_LIGHT_GRAY)
end
