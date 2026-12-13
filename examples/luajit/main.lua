-- luajit: a game that opts into the LuaJIT Lua VM (ADR 0012).
--
-- `lua_vm = "luajit"` in _config() makes `nekomata run` / `nekomata dev`
-- hand the game to `nekomata-jit` on Linux x64 and Windows x64. On every
-- other platform the same files run on lua55, so they stick to syntax
-- both VMs accept: no `//`, no bitwise operators, no `<const>`, no
-- LuaJIT-only number literals.
--
-- The top line shows which VM is running (_VERSION is "Lua 5.1" on
-- LuaJIT). The swarm is plain Lua maths, the kind of loop LuaJIT speeds
-- up; Up/Down change its size, and the frame time is drawn under the VM
-- line.
--
-- It also checks the dev loop on whichever VM runs it:
--   live reload  save this file or checks.lua: "reloads" goes up and
--                the swarm keeps its time
--   F5 reset     "reloads" and the time both go back to 0
--   error overlay write `local half = 7 // 2` below and save: the
--                overlay names the line; delete it and save to clear it
--   btn1 (J)     show/hide the portable standard library checks
--                (checks.lua); every line should read "ok" on both VMs
--
-- Run it with `just example luajit` (builds nekomata-jit first).

local STEP = 500
local MAX_POINTS = 50000

-- Re-required on every reload, so edits to checks.lua show up too.
Checks = require("checks")

-- File scope re-runs on every live reload; F5 starts a fresh VM.
Reloads = Reloads and Reloads + 1 or 0

function _config()
  return { name = "LuaJIT", lua_vm = "luajit" }
end

function _init()
  State = { count = 2000, t = 0, show_checks = false }
end

function _update(dt)
  State.t = State.t + dt
  if input.pressed(input.UP) then
    State.count = math.min(State.count + STEP, MAX_POINTS)
  elseif input.pressed(input.DOWN) then
    State.count = math.max(State.count - STEP, STEP)
  end
  if input.pressed(input.BTN1) then
    State.show_checks = not State.show_checks
  end
end

local function draw_swarm(t, n)
  local cx, cy = neko.GAME_W / 2, neko.GAME_H / 2 + 8
  -- Lissajous-ish swarm: a few sin/cos per point, nothing cached.
  for i = 1, n do
    local a = i * 0.0137 + t * 0.6
    local r = 20 + 60 * math.sin(i * 0.0071 + t)
    local x = cx + math.cos(a * 3) * r * 1.6
    local y = cy + math.sin(a * 2) * r * 0.8
    if i % 8 == 0 then
      gfx.rect_fill(x, y, 1, 1, 1 + i % 15)
    end
  end
end

local function draw_checks()
  gfx.rect_fill(0, 34, neko.GAME_W, #Checks * 9 + 4, gfx.COLOR_BLACK)
  for i, check in ipairs(Checks) do
    local label, passed = check[1], check[2]
    local y = 36 + (i - 1) * 9
    gfx.text(passed and "ok" or "FAIL", 4, y, passed and gfx.COLOR_GREEN or gfx.COLOR_RED)
    gfx.text(label, 32, y, gfx.COLOR_LIGHT_GRAY)
  end
end

function _draw(dt)
  gfx.clear(gfx.COLOR_BLACK)
  draw_swarm(State.t, State.count)
  gfx.text(_VERSION, 4, 4, gfx.COLOR_WHITE)
  gfx.text(string.format("%d points  %.1f ms", State.count, dt * 1000), 4, 14, gfx.COLOR_PINK)
  gfx.text(string.format("reloads %d  time %.0fs", Reloads, State.t), 4, 24, gfx.COLOR_YELLOW)
  if State.show_checks then
    draw_checks()
  end
  gfx.text("up/down: points  J: checks  F5: reset", 4, neko.GAME_H - 12, gfx.COLOR_LIGHT_GRAY)
end
