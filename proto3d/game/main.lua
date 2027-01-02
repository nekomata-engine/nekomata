-- The 3D prototype's scene (#735). Throwaway.
--
-- All that the keys do goes through `ACTIONS`, so that step 2 (#736) only has
-- to lay its touch buttons over the same table.
--
-- In a build without R3D there is no `g3d`, and only the 2D part runs: that is
-- how both builds are measured with one game.

local function env(name)
  return os and os.getenv and os.getenv(name)
end

local WIDTH, HEIGHT = (env("PROTO3D_RES") or "1280x720"):match("^(%d+)x(%d+)$")
WIDTH, HEIGHT = tonumber(WIDTH) or 1280, tonumber(HEIGHT) or 720

function _config()
  return {
    name = "3D prototype",
    game_id = "com.nekomata.proto3d",
    game_width = WIDTH,
    game_height = HEIGHT,
    pixel_perfect = false,
    max_fps = tonumber(env("PROTO3D_FPS") or "") or 60,
  }
end

local LAMPS = {
  { -5, 2.75, -6, 1.0, 0.72, 0.42 },
  { 5, 2.75, -6, 0.55, 0.75, 1.0 },
  { -5, 2.75, 6, 1.0, 0.80, 0.55 },
  { 5, 2.75, 6, 1.0, 0.55, 0.50 },
}
local AA = { [0] = "off", "FXAA", "SMAA" }
local RESOLUTIONS = { { 1280, 720 }, { 1920, 1080 }, { 640, 360 }, { 320, 180 } }
local ANIMATIONS = { "Walk", "Run", "Survey" }

local function fresh()
  return {
    time = 0,
    goal = false,        -- the spec's goal scene, or the ticket's plain one
    scene = true,        -- draw the 3D scene at all
    more = 0,            -- more models
    lamp_shadows = true,
    sun_shadows = true,
    sky = true,
    aa = 1,
    vsync = true,
    orbit = true,
    test2d = false,      -- 2D and gfx.tri_batch before and after the scene
    text = true,
    anim = 1,
    resolution = 1,
  }
end

-- { key, name, what it does, what it is now }
local ACTIONS = {
  { "G", "goal scene", function(s) s.goal = not s.goal end, function(s) return s.goal end },
  { "M", "10 more models", function(s) s.more = (s.more + 10) % 110 end, function(s) return s.more end },
  { "N", "animation", function(s) s.anim = s.anim % #ANIMATIONS + 1 end, function(s) return ANIMATIONS[s.anim] end },
  { "V", "vsync", function(s)
    s.vsync = not s.vsync
    g3d.vsync(s.vsync)
  end, function(s) return s.vsync end },
  { "R", "resolution", function(s)
    s.resolution = s.resolution % #RESOLUTIONS + 1
    g3d.resolution(table.unpack(RESOLUTIONS[s.resolution]))
  end, function() return ("%.0fx%.0f"):format(neko.GAME_W, neko.GAME_H) end },
  { "A", "smooth edges", function(s) s.aa = (s.aa + 1) % 3 end, function(s) return AA[s.aa] end },
  { "U", "sun's shadows", function(s) s.sun_shadows = not s.sun_shadows end, function(s) return s.sun_shadows end },
  { "L", "lamps' shadows", function(s) s.lamp_shadows = not s.lamp_shadows end, function(s) return s.lamp_shadows end },
  { "K", "sky", function(s) s.sky = not s.sky end, function(s) return s.sky end },
  { "T", "2D around 3D", function(s) s.test2d = not s.test2d end, function(s) return s.test2d end },
  { "C", "camera turns", function(s) s.orbit = not s.orbit end, function(s) return s.orbit end },
  { "X", "3D scene", function(s) s.scene = not s.scene end, function(s) return s.scene end },
  { "H", "this text", function(s) s.text = not s.text end, function(s) return s.text end },
}

local pending = {} -- actions to run in `_draw`, where `g3d` is

function _init()
  State = fresh()
  if env("PROTO3D_RES") then
    for i, r in ipairs(RESOLUTIONS) do
      if r[1] == WIDTH then State.resolution = i end
    end
  end
  -- PROTO3D_KEYS=GV presses G and V at the start, for the scripts.
  for key in (env("PROTO3D_KEYS") or ""):gmatch(".") do
    for _, a in ipairs(ACTIONS) do
      if a[1] == key then pending[#pending + 1] = a end
    end
  end
end

function _update(dt)
  if State.orbit then State.time = State.time + dt end
  for _, a in ipairs(ACTIONS) do
    if input.key_pressed(input["KEY_" .. a[1]]) then pending[#pending + 1] = a end
  end
end

-- A flat-sided cube through gfx.tri_batch, to see its depth work.
local SIDES = {
  { -1, -1, -1, 1, -1, -1, 1, 1, -1, -1, 1, -1, 8 },
  { 1, -1, 1, -1, -1, 1, -1, 1, 1, 1, 1, 1, 9 },
  { -1, -1, 1, -1, -1, -1, -1, 1, -1, -1, 1, 1, 10 },
  { 1, -1, -1, 1, -1, 1, 1, 1, 1, 1, 1, -1, 11 },
  { -1, -1, 1, 1, -1, 1, 1, -1, -1, -1, -1, -1, 12 },
  { -1, 1, -1, 1, 1, -1, 1, 1, 1, -1, 1, 1, 14 },
}
local function cube(x, y, size)
  local s, c = math.sin(0.6), math.cos(0.6)
  local batch = {}
  for _, side in ipairs(SIDES) do
    local p = {}
    for i = 0, 3 do
      local a, b, d = side[i * 3 + 1], side[i * 3 + 2], side[i * 3 + 3]
      a, d = c * a + s * d, c * d - s * a
      b, d = c * b - s * d, s * b + c * d
      d = d + 5
      p[i] = { x + a / d * size * 3, y + b / d * size * 3, d }
    end
    for _, t in ipairs({ { 0, 1, 2 }, { 0, 2, 3 } }) do
      for _, i in ipairs(t) do
        batch[#batch + 1] = p[i][1]
        batch[#batch + 1] = p[i][2]
        batch[#batch + 1] = p[i][3]
        batch[#batch + 1] = 0
        batch[#batch + 1] = 0
      end
      batch[#batch + 1] = side[13]
    end
  end
  gfx.tri_batch(batch)
end

-- The same shapes before the scene (top) and after it (bottom).
local function shapes(label, y, u)
  gfx.rect_fill(20 * u, y, 60 * u, 40 * u, gfx.COLOR_RED)
  gfx.rect_fill(50 * u, y + 15 * u, 60 * u, 40 * u, gfx.COLOR_BLUE, 0.5)
  gfx.circ_fill(140 * u, y + 25 * u, 22 * u, gfx.COLOR_YELLOW)
  gfx.line(170 * u, y, 210 * u, y + 50 * u, gfx.COLOR_WHITE)
  cube(260 * u, y + 28 * u, 24 * u)
  gfx.text_ex(label, 20 * u, y + 60 * u, math.max(1, u // 1), 0, gfx.COLOR_WHITE, 1, 0)
end

local function scene(s)
  local turn = s.time * 0.25 + 0.6
  local far, high, look = 5.2, 2.3, 0.7
  if s.goal then far, high, look = 6.2, 2.6, 1.0 end
  g3d.begin({
    x = math.sin(turn) * far, y = high, z = math.cos(turn) * far,
    look_x = 0, look_y = look, look_z = 0,
    fov = s.goal and 60 or 50, aa = s.aa, sky = s.sky,
  })
  g3d.sun({ shadows = s.sun_shadows, energy = 2.2 })
  g3d.model(s.goal and "level" or "floor", 0, 0, 0)
  for i, l in ipairs(LAMPS) do
    if s.goal or i == 1 then
      local x, y, z = l[1], l[2], l[3]
      if not s.goal then x, y, z = -1.6, 1.5, 1.2 end
      g3d.lamp({
        x = x, y = y, z = z, r = l[4], g = l[5], b = l[6],
        range = s.goal and 12 or 6, energy = 3, shadows = s.lamp_shadows,
      })
    end
  end
  local anim = ANIMATIONS[s.anim]
  g3d.model("fox", 0, 0, 0, { anim = anim, time = s.time, scale = 0.016, turn = 0.3 })
  for i = 1, s.more do
    -- Rings around the first one, each at its own moment of the animation.
    local ring = (i - 1) // 10 + 1
    local a = (i - 1) % 10 / 10 * 2 * math.pi + ring * 0.3
    local r = 1.2 + ring * 0.95
    g3d.model("fox", math.sin(a) * r, 0, math.cos(a) * r, {
      anim = anim, time = s.time + i * 0.13, scale = 0.008, turn = a + math.pi / 2,
    })
  end
  g3d.finish()
end

function _draw()
  local s = State
  local u = neko.GAME_H / 360
  if g3d then
    for _, a in ipairs(pending) do a[3](s) end
  end
  pending = {}

  gfx.clear(s.test2d and gfx.COLOR_DARK_PURPLE or gfx.COLOR_DARK_BLUE)
  if s.test2d then shapes("2D and tri_batch before the scene", 20 * u, u) end
  if g3d and s.scene then scene(s) end
  if s.test2d then shapes("2D and tri_batch after the scene", 260 * u, u) end

  local size = math.max(1, math.floor(neko.GAME_H / 360 + 0.5))
  if not s.test2d then
    gfx.text_ex("SCORE 10", 8 * size, 6 * size, 2 * size, 0, gfx.COLOR_WHITE, 1, 0)
  end
  if g3d and s.text then
    local t = g3d.stats()
    local lines = {
      ("%.2f ms a frame (%.0f FPS), %d triangles, %d models"):format(t.frame_ms, 1000 / math.max(t.frame_ms, 0.01), t.triangles, t.models),
      ("%.2f ms on the processor for the scene, R3D started in %.0f ms, models in %.0f ms"):format(t.scene_ms, t.init_ms, t.load_ms),
      t.gpu,
    }
    for i, line in ipairs(lines) do
      local y = (i - 1) * 14 * size + 6 * size
      local w = neko.measure_text(line) * size
      gfx.rect_fill(neko.GAME_W - w - 12 * size, y, w + 8 * size, 14 * size, gfx.COLOR_BLACK, 0.6)
      gfx.text_ex(line, neko.GAME_W - w - 8 * size, y + size, size, 0, gfx.COLOR_WHITE, 1, 0)
    end
    if not s.test2d then
      for i, a in ipairs(ACTIONS) do
        local now = a[4](s)
        if now == true then now = "on" elseif now == false then now = "off" end
        local y = neko.GAME_H - (#ACTIONS - i + 1) * 13 * size - 4 * size
        local line = ("%s  %s: %s"):format(a[1], a[2], now)
        gfx.rect_fill(6 * size, y, 190 * size, 13 * size, gfx.COLOR_BLACK, 0.45)
        gfx.text_ex(line, 10 * size, y, size, 0, gfx.COLOR_WHITE, 1, 0)
      end
    end
  end

  -- PROTO3D_QUIT=n ends the game after n frames: 1 measures the start.
  local quit = tonumber(env("PROTO3D_QUIT") or "")
  if quit then
    Frames = (Frames or 0) + 1
    if Frames >= quit then
      if g3d then
        local t = g3d.stats()
        print(("proto3d %s keys=%s: frame %.2f ms, scene on the processor %.2f ms, R3D start %.0f ms, models %.0f ms, %d triangles, %d models, %s"):format(
          ("%.0fx%.0f"):format(neko.GAME_W, neko.GAME_H), env("PROTO3D_KEYS") or "", t.frame_ms, t.scene_ms, t.init_ms, t.load_ms, t.triangles, t.models, t.gpu))
      end
      neko.quit()
    end
  end
end
