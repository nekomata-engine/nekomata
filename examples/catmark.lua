-- catmark: a bunnymark for sprite throughput. Spawn batches of cats
-- (sprite 1 from sprites.png) that fall and bounce, and watch the frame
-- time climb. By default every cat is one plain gfx.spr call: the
-- comparable number across releases. Batched mode draws them all with
-- one gfx.spr_batch call (a sprite batch), with the same physics.
--
-- Controls:
--   left/right       move the spawner crosshair
--   btn1 (J / pad-A) add 10,000 cats
--   btn2 (K / pad-B) add 500 cats
--   down             remove 10,000 cats
--   btn3 (L / pad-Y) switch between plain and batched drawing
--   ` (backtick)     debug overlay: Lua VM, cat count and smoothed frame
--                    time (dev mode only: `just example catmark`)
--   btn4 (; / pad-X) benchmark ramp: add 10,000 cats every 3 seconds,
--                    printing each new count to the log, up to 500,000
--                    cats or until frames average four times the 60 Hz
--                    budget; press again to stop (also "Benchmark ramp"
--                    in the pause menu)
--
-- To compare the Lua VMs (ADR 0012), `just catmark` runs it on lua55
-- and `just catmark luajit` on nekomata-jit: release builds with the
-- verbose per-second frame stats described below. Press btn4 to start
-- the benchmark ramp, and read each "[catmark] N cats" line against the
-- stats lines that follow it.
--
-- Baseline, 2026-12-08, release builds, 60 Hz budget (16.7 ms), with
-- the generated per-binding argument validators (#60).
-- Stats come from the verbose log (NEKOMATA_VERBOSE=1 natively,
-- ?verbose on the web), one line per 1-second window (~60 frames):
-- average, p99 and how many frames went over 16.7 ms. A script added
-- cats in steps (native 1,000, web 500) every 3 seconds, ignoring the
-- first window after each step; each target was run twice. Two
-- criteria, side by side:
--   p99: the highest count before every later step has more than 3
--     late frames a second
--   avg: the highest count before every later step has a window
--     averaging over 16.75 ms (vsync pins it at 16.67 ms until frames
--     are late)
-- Machine: AMD Ryzen AI 9 HX 370, Radeon 890M, Arch Linux (Wayland).
--   native (`nekomata run`, on a headless 1920x1080@60 output):
--     p99: on budget at 76,000 in both runs; from 66,000 up, a few
--       windows had 4-12 late frames and there were one-off hitches;
--       over from 77,000 (8-37 of 60 frames late); nearly every frame
--       late by 80,000-82,000
--     avg: on budget at 76,000 / 79,000; over at 77,000-81,000
--       (16.8-17.5 ms); 18-19 ms at 83,000-85,000
--     Before #60, on the same output: p99 30,000 / 29,000, avg
--       36,000 / 33,000.
--   web (Chromium 155 headless, GPU via ANGLE/Vulkan on the 890M):
--     browser frame timing jitters around 16.7 ms, so even at 500 cats
--     ~40% of frames read 16.8 ms and p99 is 18-25 ms. Judged against
--     that floor (20-30 of 60 frames late):
--     p99: on budget at 27,000 / 28,500; over at 27,500 / 29,000 (55-57
--       of 60 frames late)
--     avg: on budget at 26,500 / 28,000; over at 27,000 / 28,500
--       (17.0-17.5 ms); ~20 ms at 31,500-32,000
--     Before #60: 12,000 on both criteria.
-- Batched mode (btn3), 2026-12-08, same method, same machine; plain was
-- re-measured alongside in the same sessions:
--   native: p99 96,000 / 98,000, avg 96,000 / 101,000 (plain: p99
--     72,000 / 74,000, avg 75,000 / 74,000). Both runs had a burst of
--     late frames at 84,000-86,000, then settled; over from 99,000-101,000
--   web: p99 50,000 / 50,000, avg 49,500 / 50,000 (plain: p99 27,500 /
--     27,500, avg 27,500 / 27,000); over from 50,500 (43-57 of 60 late)
-- Lua VMs (ADR 0012), batched mode, 2026-12-13, Linux, release builds
-- (`just catmark` / `just catmark luajit`), cats added by hand with
-- btn1/btn2 until frames first dipped below 60 fps (a rougher method
-- than the stepped one above):
--   lua55: 93,500    luajit: 140,000 (about 1.5x)
-- The on-screen "frame ms" is a smoothed average of _update's dt (see
-- FRAME_SMOOTHING), not the 1-second windows above.

local SPAWN_Y = 16
local SPAWNER_SPEED = 240 -- px/s, dpad slide rate
local BIG_STEP = 10000 -- cats per btn1 / down press
local SMALL_STEP = 500 -- cats per btn2 press, and the starting count
-- Benchmark ramp: the stepped method the baselines below were taken with.
local RAMP_STEP = 10000 -- cats per step
local RAMP_INTERVAL = 3 -- seconds per step
local RAMP_MAX = 500000 -- cats that end the ramp
-- Smoothed frame time that ends the ramp early: past ~15 fps there's
-- nothing left to measure. (The readout tops out at 100 ms; see below.)
local RAMP_STOP_MS = 4000 / 60
-- Weight of the newest frame in the on-screen frame-time average. It
-- reads _update's dt, which the engine caps at 0.1 s, so the readout
-- tops out at 100 ms however slow a frame really is.
local FRAME_SMOOTHING = 0.05

-- Physics: per-second units; original Playdate code was per-frame at 60fps.
local GRAVITY = 1800
local DAMPING = 0.85
local MIN_SPEED = 30
local INITIAL_VX_RANGE = 600 -- px/s, +/- this around 0
local INITIAL_VY_RANGE = 600 -- px/s, biased upward (see spawn)
local BOUNCE_KICK_MIN = 180 -- px/s upward impulse on floor bounce
local BOUNCE_KICK_RANGE = 240

local function spawn(n)
  local x, y = State.spawner_x, SPAWN_Y
  for _ = 1, n do
    State.count = State.count + 1
    State.cats[State.count] = {
      x = x,
      y = y,
      vx = (math.random() - 0.5) * INITIAL_VX_RANGE,
      vy = (math.random() - 0.8) * INITIAL_VY_RANGE,
    }
  end
end

local function despawn(n)
  local keep = math.max(State.count - n, 0)
  for i = State.count, keep + 1, -1 do
    State.cats[i] = nil
  end
  State.count = keep
end

local function mode_name()
  return State.batched and "batched" or "plain"
end

local function toggle_ramp()
  State.ramp = not State.ramp
  State.ramp_timer = RAMP_INTERVAL
  if State.ramp then
    print(string.format("[catmark] ramp on %s: +%d cats every %ds from %d cats",
      _VERSION, RAMP_STEP, RAMP_INTERVAL, State.count))
  else
    print(string.format("[catmark] ramp off at %d cats", State.count))
  end
end

-- One step of the benchmark ramp, every RAMP_INTERVAL seconds.
local function step_ramp(dt)
  State.ramp_timer = State.ramp_timer - dt
  if State.ramp_timer > 0 then return end
  State.ramp_timer = RAMP_INTERVAL
  if State.frame_ms > RAMP_STOP_MS or State.count >= RAMP_MAX then
    State.ramp = false
    print(string.format("[catmark] ramp done at %d cats %s (%.1f ms/frame)",
      State.count, mode_name(), State.frame_ms))
    return
  end
  spawn(RAMP_STEP)
  print(string.format("[catmark] %d cats %s", State.count, mode_name()))
end

function _config()
  return {
    name = "catmark",
    game_id = "com.neko.catmark",
  }
end

function _init()
  State = {
    cats = {},
    count = 0,
    spawner_x = neko.GAME_W / 2,
    frame_ms = 1000 / 60,
    bound_r = neko.GAME_W - neko.SPRITE_SIZE,
    bound_b = neko.GAME_H - neko.SPRITE_SIZE,
    batched = false,
    -- Batched mode's positions {x1, y1, x2, y2, ...}, reused every frame.
    positions = {},
    ramp = false,
    ramp_timer = 0,
  }
  spawn(SMALL_STEP)
  neko.menu_item("Benchmark ramp", toggle_ramp)
end

function _update(dt)
  State.frame_ms = State.frame_ms + (dt * 1000 - State.frame_ms) * FRAME_SMOOTHING

  -- Slide spawner with left/right.
  local dx = 0
  if input.held(input.LEFT) then dx = dx - SPAWNER_SPEED * dt end
  if input.held(input.RIGHT) then dx = dx + SPAWNER_SPEED * dt end
  if dx ~= 0 then
    State.spawner_x = util.clamp(State.spawner_x + dx, 0, neko.GAME_W)
  end

  if input.pressed(input.BTN3) then State.batched = not State.batched end
  if input.pressed(input.BTN4) then toggle_ramp() end
  if State.ramp then step_ramp(dt) end

  if input.pressed(input.BTN1) then
    spawn(BIG_STEP)
  elseif input.pressed(input.BTN2) then
    spawn(SMALL_STEP)
  elseif input.pressed(input.DOWN) then
    despawn(BIG_STEP)
  end

  -- Localize for the hot loop.
  local g = GRAVITY * dt
  local br, bb = State.bound_r, State.bound_b
  local dmp = DAMPING
  local ms = MIN_SPEED
  local abs = math.abs
  local rnd = math.random
  local bs = State.cats

  for i = 1, State.count do
    local b = bs[i]
    local vx = b.vx
    local vy = b.vy + g
    local x = b.x + vx * dt
    local y = b.y + vy * dt

    if x < 0 then
      x = 0
      vx = abs(vx) * dmp
      if vx < ms then vx = ms end
    elseif x > br then
      x = br
      vx = -(abs(vx) * dmp)
      if vx > -ms then vx = -ms end
    end

    if y < 0 then
      y = 0
      vy = abs(vy) * dmp
      if vy < ms then vy = ms end
    elseif y > bb then
      y = bb
      vy = -(abs(vy) * dmp)
      if rnd() < 0.5 then
        vy = vy - (BOUNCE_KICK_MIN + rnd() * BOUNCE_KICK_RANGE)
      end
    end

    b.vx = vx
    b.vy = vy
    b.x = x
    b.y = y
  end

  neko.debug.set("lua", _VERSION)
  neko.debug.set("cats", State.count)
  neko.debug.set("frame ms", string.format("%.1f", State.frame_ms))
end

function _draw(_)
  gfx.clear(gfx.COLOR_BLACK)

  local bs = State.cats
  local floor = math.floor
  if State.batched then
    -- Same pixels as plain mode: floor here, as plain mode does.
    local pos = State.positions
    for i = 1, State.count do
      local b = bs[i]
      pos[2 * i - 1] = floor(b.x)
      pos[2 * i] = floor(b.y)
    end
    for i = #pos, 2 * State.count + 1, -1 do
      pos[i] = nil
    end
    gfx.spr_batch(1, pos)
  else
    local spr = gfx.spr
    for i = 1, State.count do
      local b = bs[i]
      spr(1, floor(b.x), floor(b.y))
    end
  end

  -- Spawner crosshair on the horizontal track.
  local sx = math.floor(State.spawner_x)
  gfx.line(sx - 5, SPAWN_Y, sx + 5, SPAWN_Y, gfx.COLOR_WHITE)
  gfx.line(sx, SPAWN_Y - 5, sx, SPAWN_Y + 5, gfx.COLOR_WHITE)

  -- The overlay is dev-only, so the count stays on screen for release runs.
  local label = "Cats: " .. State.count .. " " .. mode_name() .. (State.ramp and " ramp" or "")
  gfx.rect_fill(0, neko.GAME_H - 14, 160, 14, gfx.COLOR_WHITE)
  gfx.text(label, 4, neko.GAME_H - 12, gfx.COLOR_BLACK)
  -- Control hints name each action's current binding (keyboard or pad).
  local function key(action) return input.mapping_for(action) or "?" end
  gfx.text(key(input.BTN4) .. (State.ramp and ": stop ramp" or ": benchmark ramp"), 4, 4, gfx.COLOR_WHITE)
  gfx.text(string.format("%s: +10k  %s: +500  %s: -10k  %s: plain/batched",
    key(input.BTN1), key(input.BTN2), key(input.DOWN), key(input.BTN3)), 4, 14, gfx.COLOR_LIGHT_GRAY)
end
