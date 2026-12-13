-- luajit: a game that opts into the LuaJIT Lua VM (ADR 0012).
--
-- `lua_vm = "luajit"` in _config() makes `nekomata run` / `nekomata dev`
-- hand the game to the `nekomata-jit` next to them on Linux x64 and
-- Windows x64. On every other platform the same file runs
-- on lua55, so it sticks to syntax both VMs accept: no `//`, no bitwise
-- operators, no `<const>`, no LuaJIT-only number literals.
--
-- The top line shows which VM is running (_VERSION is "Lua 5.1" on
-- LuaJIT). The swarm below is plain Lua maths, the kind of loop LuaJIT
-- speeds up; Up/Down change its size, and the frame time is drawn on
-- screen under the VM line.
--
-- Run it with `just example luajit` (builds nekomata-jit first).

local STEP = 500
local MAX_POINTS = 50000

function _config()
  return { name = "LuaJIT", lua_vm = "luajit" }
end

function _init()
  State = { count = 2000, t = 0 }
end

function _update(dt)
  State.t = State.t + dt
  if input.pressed(input.UP) then
    State.count = math.min(State.count + STEP, MAX_POINTS)
  elseif input.pressed(input.DOWN) then
    State.count = math.max(State.count - STEP, STEP)
  end
end

function _draw(dt)
  gfx.clear(gfx.COLOR_BLACK)
  local cx, cy = neko.GAME_W / 2, neko.GAME_H / 2 + 8
  local t = State.t
  local n = State.count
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
  gfx.text(_VERSION, 4, 4, gfx.COLOR_WHITE)
  gfx.text(string.format("%d points  %.1f ms", n, dt * 1000), 4, 14, gfx.COLOR_PINK)
  gfx.text("up/down: more/fewer", 4, neko.GAME_H - 12, gfx.COLOR_LIGHT_GRAY)
end
