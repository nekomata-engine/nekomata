-- THROWAWAY (#626): 2,000 moving textured triangles, to compare ways of
-- drawing 3D. Every triangle is moved, written and drawn each frame:
-- nothing is left out for facing away or being off screen.

local MATHS = { "tables", "blocks", "GPU mesh" }
local ORDERS = { "depth buffer", "sorted" }
local STARTS = { 0, 10000, 1000000 }
local NEARS = { 1, 0.1 }
local GOAL_STEP = 500
local FOCAL = 160
-- Seconds each variant runs in "measure all": the first part isn't counted.
local SETTLE, MEASURE = 1, 4

local W, H, BUTTONS
local sin, cos, floor = math.sin, math.cos, math.floor

local maths, order, start, near = 1, 1, 1, 1
local goal = 2000
local objects, meshes, count = {}, {}, 0
local view = {}
local flat, floor_flat = {}, {}
local px, py, pd = {}, {}, {}
local block, moved_points
local far_first = {}
local depth_bits = 0
local time, last_frame = 0, nil
-- The running averages, and the ones shown twice a second.
local sum = { frame = 0, work = 0, lua = 0, frames = 0, worst = 0 }
local shown = { frame = 0, work = 0, lua = 0, worst = 0 }
local tapped_at = -1
local buttons_hidden = false
local measuring, results, results_count = nil, nil, 0

function _config()
  return {
    name = "3D prototype",
    game_id = "engine.nekomata.proto3d",
    max_fps = 1000,
    pause_menu = false,
    pause_on_focus_lost = false,
    orientation = "landscape",
  }
end

---------------------------------------------------------------- meshes

-- A mesh: `points` {x, y, z, ...} and `faces` {a, b, c, u, v, u, v, u, v,
-- color, ...} in texture pixels, with the same triangles spelled out for
-- number blocks and the graphics card.
local function finish(points, faces)
  local tris = floor(#faces / 10)
  local out, corners = {}, {}
  for f = 0, #faces - 1, 10 do
    for c = 1, 3 do
      corners[#corners + 1] = faces[f + c] - 1
      local p = (faces[f + c] - 1) * 3
      out[#out + 1] = points[p + 1]
      out[#out + 1] = points[p + 2]
      out[#out + 1] = points[p + 3]
      out[#out + 1] = faces[f + 2 + c * 2]
      out[#out + 1] = faces[f + 3 + c * 2]
    end
    out[#out + 1] = faces[f + 10]
  end
  local b = gfx.p3d_block(tris, 16)
  b:load(out)
  local p = gfx.p3d_block(#points / 3, 3)
  p:load(points)
  local i = gfx.p3d_block(tris, 3)
  i:load(corners)
  return {
    points = points, faces = faces, tris = tris, out = out,
    block = b, point_block = p, corner_block = i, point_count = #points / 3,
  }
end

local function quad(faces, a, b, c, d, cell, color)
  -- Just inside the cell, so an edge never rounds into its neighbour.
  local u, w, t, b2 = cell * 16 + 0.01, cell * 16 + 15.99, 0.01, 15.99
  for _, v in ipairs({ a, b, c, u, b2, w, b2, w, t, color }) do
    faces[#faces + 1] = v
  end
  for _, v in ipairs({ a, c, d, u, b2, w, t, u, t, color }) do
    faces[#faces + 1] = v
  end
end

local function box(s, cell)
  local points, faces = {}, {}
  for i = 0, 7 do
    points[#points + 1] = (i % 2 == 0) and -s or s
    points[#points + 1] = (floor(i / 2) % 2 == 0) and -s or s
    points[#points + 1] = (i < 4) and -s or s
  end
  quad(faces, 1, 2, 4, 3, cell, 0)
  quad(faces, 6, 5, 7, 8, cell, gfx.COLOR_LIGHT_GRAY)
  quad(faces, 5, 1, 3, 7, cell, gfx.COLOR_PEACH)
  quad(faces, 2, 6, 8, 4, cell, gfx.COLOR_PEACH)
  quad(faces, 3, 4, 8, 7, cell, 0)
  quad(faces, 5, 6, 2, 1, cell, gfx.COLOR_INDIGO)
  return finish(points, faces)
end

-- 48 triangles.
local function torus(big, small, cell)
  local points, faces = {}, {}
  local rings, sides = 6, 4
  for r = 0, rings - 1 do
    local a = r / rings * 2 * math.pi
    for s = 0, sides - 1 do
      local b = (s + 0.5) / sides * 2 * math.pi
      local d = big + small * cos(b)
      points[#points + 1] = d * cos(a)
      points[#points + 1] = d * sin(a)
      points[#points + 1] = small * sin(b)
    end
  end
  for r = 0, rings - 1 do
    local r2 = (r + 1) % rings
    for s = 0, sides - 1 do
      local s2 = (s + 1) % sides
      quad(faces, r * sides + s + 1, r2 * sides + s + 1, r2 * sides + s2 + 1,
        r * sides + s2 + 1, cell, (s % 2 == 0) and 0 or gfx.COLOR_LIGHT_GRAY)
    end
  end
  return finish(points, faces)
end

-- A flat panel facing the viewer at `x, y, z`, `w` by `h` from its middle.
local function panel(x, y, z, w, h, cell)
  local faces = {}
  quad(faces, 1, 2, 3, 4, cell, 0)
  return finish({ x - w, y - h, z, x + w, y - h, z, x + w, y + h, z, x - w, y + h, z }, faces)
end

---------------------------------------------------------------- scene

local function add(mesh, x, y, z, spin_x, spin_y)
  objects[#objects + 1] = {
    mesh = mesh,
    x = x, y = y, z = z,
    spin_x = spin_x or 0,
    spin_y = spin_y or 0,
    phase = #objects,
    m = {},
  }
  count = count + mesh.tris
end

local function build()
  objects, count = {}, 1
  -- Three blades that cross each other.
  add(meshes.blade_a, -9, 5.5, 0, 0, 0.5)
  add(meshes.blade_b, -9, 5.5, 0, 0.3, 0.5)
  add(meshes.blade_c, -9, 5.5, 0, 0.3, -0.4)
  -- Blue panels far away, with a red one just behind each.
  for i, gap in ipairs({ 0.02, 0.1, 0.5 }) do
    local x = (i - 2) * 26
    add(meshes.far_blue, x, 24, 70)
    add(meshes.far_red, x, 24, 70 + gap)
  end
  -- A fence with holes.
  add(meshes.fence, 6, 1.5, -5)
  -- Boxes and rings in a disc, as many as it takes.
  local first = #objects
  local pairs_needed = math.max(1, math.ceil((goal - count) / 60))
  for i = 1, pairs_needed * 2 do
    local r = 10 * math.sqrt(i / (pairs_needed * 2))
    local a = i * 2.39996
    local mesh = (i % 2 == 0) and meshes.box or meshes.torus
    add(mesh, r * cos(a), (i % 7) - 3, r * sin(a), 0.6 + (i % 5) * 0.1, 0.9)
  end
  for i = 1, first do
    objects[i].phase = 0
  end
  block = gfx.p3d_block(count, 16)
  local points = 0
  far_first = {}
  for i, o in ipairs(objects) do
    points = points + o.mesh.point_count
    far_first[i] = o
  end
  moved_points = gfx.p3d_block(points, 3)
  flat = {}
end

-- The 3x4 matrix `o.m` takes a point of the mesh to `x * d, y * d, d`:
-- its place on screen times its distance, and the distance.
local function place(o)
  local ax, ay = 0, 0
  if o.spin_x ~= 0 or o.spin_y ~= 0 then
    ax, ay = time * o.spin_x + o.phase, time * o.spin_y + o.phase
  end
  local sx, cx, sy, cy = sin(ax), cos(ax), sin(ay), cos(ay)
  local a1, a2, a3 = cy, sy * sx, sy * cx
  local b2, b3 = cx, -sx
  local c1, c2, c3 = -sy, cy * sx, cy * cx
  local x, y, z = o.x, o.y, o.z
  local v, m = view, o.m
  for r = 0, 8, 4 do
    local v1, v2, v3 = v[r + 1], v[r + 2], v[r + 3]
    m[r + 1] = v1 * a1 + v3 * c1
    m[r + 2] = v1 * a2 + v2 * b2 + v3 * c2
    m[r + 3] = v1 * a3 + v2 * b3 + v3 * c3
    m[r + 4] = v1 * x + v2 * y + v3 * z + v[r + 4]
  end
end

local function place_viewer()
  local x, y, z = sin(time * 0.4) * 6, 3, -17
  local yaw = sin(time * 0.4) * -0.3
  local s, c = sin(yaw), cos(yaw)
  local mx, my = W / 2, H / 2
  -- Rows of the viewer's own turn: right (c, 0, -s), ahead (s, 0, c).
  local v = view
  v[1], v[2], v[3] = FOCAL * c + mx * s, 0, -FOCAL * s + mx * c
  v[5], v[6], v[7] = my * s, -FOCAL, my * c
  v[9], v[10], v[11] = s, 0, c
  for r = 0, 8, 4 do
    v[r + 4] = -(v[r + 1] * x + v[r + 2] * y + v[r + 3] * z)
  end
end

---------------------------------------------------------------- drawing

-- Moves one object's points and writes its triangles to `out` from `n`.
local function write_object(o, out, n)
  local m, points, faces = o.m, o.mesh.points, o.mesh.faces
  local m1, m2, m3, m4 = m[1], m[2], m[3], m[4]
  local m5, m6, m7, m8 = m[5], m[6], m[7], m[8]
  local m9, m10, m11, m12 = m[9], m[10], m[11], m[12]
  local px, py, pd = px, py, pd
  local k = 1
  for i = 1, #points, 3 do
    local x, y, z = points[i], points[i + 1], points[i + 2]
    local d = m9 * x + m10 * y + m11 * z + m12
    local inv = 1 / d
    px[k] = (m1 * x + m2 * y + m3 * z + m4) * inv
    py[k] = (m5 * x + m6 * y + m7 * z + m8) * inv
    pd[k] = d
    k = k + 1
  end
  for f = 1, #faces, 10 do
    local a, b, c = faces[f], faces[f + 1], faces[f + 2]
    out[n + 1], out[n + 2], out[n + 3] = px[a], py[a], pd[a]
    out[n + 4], out[n + 5] = faces[f + 3], faces[f + 4]
    out[n + 6], out[n + 7], out[n + 8] = px[b], py[b], pd[b]
    out[n + 9], out[n + 10] = faces[f + 5], faces[f + 6]
    out[n + 11], out[n + 12], out[n + 13] = px[c], py[c], pd[c]
    out[n + 14], out[n + 15] = faces[f + 7], faces[f + 8]
    out[n + 16] = faces[f + 9]
    n = n + 16
  end
  return n
end

-- One large triangle, cut where it runs under the viewer. Its texture is
-- one cell of the sheet, repeated, from `STARTS[start]` pixels on.
local FLOOR = { -200, -30, 200, -30, 0, 260 }
local function draw_floor()
  local corners = {}
  local s = STARTS[start]
  for i = 1, 5, 2 do
    local x, y, z = FLOOR[i], -4.5, FLOOR[i + 1]
    local v = view
    corners[#corners + 1] = {
      v[1] * x + v[2] * y + v[3] * z + v[4],
      v[5] * x + v[6] * y + v[7] * z + v[8],
      v[9] * x + v[10] * y + v[11] * z + v[12],
      s + (x + 200) * 3,
      s + (260 - z) * 3,
    }
  end
  local cut, limit = {}, NEARS[near]
  for i = 1, 3 do
    local a, b = corners[i], corners[i % 3 + 1]
    if a[3] >= limit then
      cut[#cut + 1] = a
    end
    if (a[3] >= limit) ~= (b[3] >= limit) then
      local t = (limit - a[3]) / (b[3] - a[3])
      local c = {}
      for k = 1, 5 do
        c[k] = a[k] + (b[k] - a[k]) * t
      end
      c[3] = limit
      cut[#cut + 1] = c
    end
  end
  local n, tris = 0, 0
  for i = 2, #cut - 1 do
    for _, c in ipairs({ cut[1], cut[i], cut[i + 1] }) do
      floor_flat[n + 1], floor_flat[n + 2] = c[1] / c[3], c[2] / c[3]
      floor_flat[n + 3], floor_flat[n + 4], floor_flat[n + 5] = c[3], c[4], c[5]
      n = n + 5
    end
    n = n + 1
    floor_flat[n] = 0
    tris = tris + 1
  end
  gfx.p3d_tri_batch(floor_flat, tris, order == 2, 32, 0, 16, 16)
end

local function draw_scene()
  local began = gfx.p3d_now()
  place_viewer()
  for i = 1, #objects do
    place(objects[i])
  end
  local sorted = order == 2
  local moved
  if maths == 1 then
    local n = 0
    for i = 1, #objects do
      n = write_object(objects[i], flat, n)
    end
    moved = gfx.p3d_now()
    draw_floor()
    gfx.p3d_tri_batch(flat, count - 1, sorted, 0, 0, 128, 16)
  elseif maths == 2 then
    -- As the tables do: move each shared point once, then write the
    -- triangles from them.
    local row, tri = 0, 0
    for i = 1, #objects do
      local o = objects[i]
      moved_points:apply(o.mesh.point_block, o.m, row)
      row = row + o.mesh.point_count
    end
    moved_points:div(0, 2)
    moved_points:div(1, 2)
    row = 0
    for i = 1, #objects do
      local mesh = objects[i].mesh
      block:take(mesh.block, mesh.corner_block, moved_points, row, tri)
      row, tri = row + mesh.point_count, tri + mesh.tris
    end
    moved = gfx.p3d_now()
    draw_floor()
    gfx.p3d_tri_batch(block, count - 1, sorted, 0, 0, 128, 16)
  else
    if sorted then
      -- Only whole objects: the triangles are on the graphics card.
      table.sort(far_first, function(a, b)
        return a.m[12] > b.m[12]
      end)
    end
    moved = gfx.p3d_now()
    draw_floor()
    gfx.p3d_meshes(sorted and far_first or objects, #objects, not sorted, 0, 0, 128, 16)
  end
  local done = gfx.p3d_now()
  return moved - began, done - began
end

---------------------------------------------------------------- controls

local function reset_sums()
  sum = { frame = 0, work = 0, lua = 0, frames = 0, worst = 0 }
end

local function order_name()
  return (maths == 3 and order == 2) and "sorted objects" or ORDERS[order]
end

local function next_of(i, list)
  return i % #list + 1
end

local function set_near(i)
  near = i
  gfx.p3d_near(NEARS[near])
end

local function build_meshes()
  meshes = {
    box = box(0.8, 0),
    torus = torus(1, 0.4, 1),
    blade_a = panel(0, 0, 0, 2.5, 2.5, 4),
    blade_b = panel(0, 0, 0, 2.5, 2.5, 5),
    blade_c = panel(0, 0, 0, 2.5, 2.5, 6),
    far_blue = panel(0, 0, 0, 11, 7, 5),
    far_red = panel(0, 0, 0, 11, 7, 4),
    fence = panel(0, 0, 0, 3, 3, 3),
  }
end

local function start_measuring()
  measuring = { step = 1, t = 0, maths = maths, order = order }
  results, results_count = {}, count
  maths, order, time, tapped_at = 1, 1, 0, -1
  reset_sums()
end

local function step_measuring(dt)
  local m = measuring
  local before = m.t
  m.t = m.t + dt
  if before < SETTLE and m.t >= SETTLE then
    reset_sums()
  end
  if m.t < SETTLE + MEASURE then
    return
  end
  results[m.step] = {
    name = MATHS[maths] .. ", " .. order_name(),
    frame = sum.frame / sum.frames,
    work = sum.work / sum.frames,
    lua = sum.lua / sum.frames,
  }
  -- Every variant is measured over the same stretch of the scene.
  time = 0
  m.step, m.t = m.step + 1, 0
  reset_sums()
  if m.step > #MATHS * #ORDERS then
    maths, order, measuring = m.maths, m.order, nil
  else
    maths = (m.step - 1) % #MATHS + 1
    order = floor((m.step - 1) / #MATHS) + 1
  end
end

local ACTIONS = {
  function() maths = next_of(maths, MATHS) end,
  function() order = next_of(order, ORDERS) end,
  function() set_near(next_of(near, NEARS)) end,
  function() goal = math.max(GOAL_STEP, goal - GOAL_STEP) build() end,
  function() goal = goal + GOAL_STEP build() end,
  function() start = next_of(start, STARTS) end,
  start_measuring,
}

local function press(i)
  if measuring then
    return
  end
  if results then
    results = nil
    return
  end
  ACTIONS[i]()
  reset_sums()
end

local function press_at(x, y)
  if results then
    if not measuring then
      results = nil
    end
    return
  end
  -- A tap on the scene hides the buttons, and any tap brings them back.
  if buttons_hidden or y < BUTTONS[1].y then
    buttons_hidden = not buttons_hidden
    return
  end
  for i, b in ipairs(BUTTONS) do
    if x >= b.x and x < b.x + b.w and y >= b.y and y < b.y + b.h then
      press(i)
      return
    end
  end
end

function _init()
  W, H = neko.GAME_W, neko.GAME_H
  BUTTONS = {
    { x = 0, y = H - 42, w = 122, h = 20 },
    { x = 124, y = H - 42, w = 124, h = 20 },
    { x = 250, y = H - 42, w = 70, h = 20 },
    { x = 0, y = H - 20, w = 50, h = 20 },
    { x = 52, y = H - 20, w = 50, h = 20 },
    { x = 104, y = H - 20, w = 124, h = 20 },
    { x = 230, y = H - 20, w = 90, h = 20 },
  }
  build_meshes()
  build()
end

function _update(dt)
  time = time + dt
  local x, y
  for i = 1, input.MAX_TOUCHES do
    if input.touch_pressed(i) then
      x, y = input.touch(i)
    end
  end
  if not x and input.mouse_pressed(input.MOUSE_LEFT) then
    x, y = input.mouse()
  end
  -- A browser can report one tap as a touch and as a mouse press.
  if x and math.abs(time - tapped_at) > 0.2 then
    tapped_at = time
    press_at(x, y)
  end
  for i = 1, #ACTIONS do
    if input.key_pressed(input["KEY_" .. i]) then
      press(i)
    end
  end
  if measuring then
    step_measuring(dt)
  end
end

local function draw_results()
  gfx.rect_fill(0, 24, W, H - 24, gfx.COLOR_BLACK)
  gfx.text(results_count .. " triangles   ms:  frame   CPU  maths", 4, 28, gfx.COLOR_YELLOW)
  for i, r in ipairs(results) do
    local y = 28 + i * 16
    gfx.text(r.name, 4, y, gfx.COLOR_WHITE)
    gfx.text(string.format("%6.2f %6.2f %6.2f", r.frame, r.work, r.lua), 150, y, gfx.COLOR_WHITE)
  end
  local note = measuring and ("measuring " .. measuring.step .. " of 6...") or "tap or press a key to go back"
  gfx.text(note, 4, H - 16, gfx.COLOR_LIGHT_GRAY)
end

local function draw_buttons()
  local labels = {
    "1 " .. MATHS[maths],
    "2 " .. order_name(),
    "3 near " .. NEARS[near],
    "4 -" .. GOAL_STEP,
    "5 +" .. GOAL_STEP,
    "6 texture " .. STARTS[start],
    "7 measure all",
  }
  for i, b in ipairs(BUTTONS) do
    gfx.rect_fill(b.x, b.y, b.w, b.h, gfx.COLOR_DARK_BLUE)
    gfx.rect(b.x, b.y, b.w, b.h, gfx.COLOR_INDIGO)
    gfx.text(labels[i], b.x + 4, b.y + 3, gfx.COLOR_WHITE)
  end
end

function _draw()
  if depth_bits == 0 then
    depth_bits = gfx.p3d_depth_bits()
  end
  -- Meshes for the graphics card can only be made while drawing.
  for _, mesh in pairs(meshes) do
    if not mesh.mesh then
      mesh.mesh = gfx.p3d_mesh(mesh.out, mesh.tris)
    end
  end
  for i = 1, #objects do
    objects[i].gpu = objects[i].mesh.mesh
  end

  gfx.clear(gfx.COLOR_DARK_PURPLE)
  local lua_ms, work_ms = draw_scene()

  local now = gfx.p3d_now()
  local frame = last_frame and (now - last_frame) or 0
  last_frame = now
  if frame > 0 then
    sum.frame, sum.work, sum.lua = sum.frame + frame, sum.work + work_ms, sum.lua + lua_ms
    sum.frames, sum.worst = sum.frames + 1, math.max(sum.worst, frame)
  end
  if not measuring and sum.frame > 1000 then
    shown.frame, shown.work = sum.frame / sum.frames, sum.work / sum.frames
    shown.lua, shown.worst = sum.lua / sum.frames, sum.worst
    reset_sums()
  end

  gfx.rect_fill(0, 0, W, 24, gfx.COLOR_BLACK)
  gfx.text(string.format("%.1f ms a frame (worst %.1f)  %d triangles", shown.frame, shown.worst, count), 3, 0,
    gfx.COLOR_WHITE)
  gfx.text(string.format("CPU %.2f ms, maths %.2f   %s  depth %d", shown.work, shown.lua,
    rawget(_G, "jit") and "LuaJIT" or _VERSION, depth_bits), 3, 11, gfx.COLOR_LIGHT_GRAY)
  if results then
    draw_results()
  elseif not buttons_hidden then
    draw_buttons()
  end
end
