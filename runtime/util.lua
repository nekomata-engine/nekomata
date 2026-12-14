-- Small drop-in math/geometry helpers. Embedded in the engine and
-- available globally as `util` (no `require` needed). Pure Lua, no
-- engine state, easy to fork or override: assign `util.clamp = ...`
-- in your own code if you want different semantics.
--
-- Functions that take tables with required fields (vectors, rects,
-- circles) shape-check their args and raise an error pointing at the
-- caller's line, so a typo like `util.rect_overlap({x=0, y=0, w=10})`
-- (missing `h`) fails fast with a useful message instead of a silent
-- nil-arithmetic explosion deep inside the helper.
--
-- Does not implement functions that Lua provides, like in `math`.

local util = {}

-- Helpers that take tables call this with the expected field list.
-- `arg` is the argument's index, or a name such as "bounds" for a
-- table held in a field. Errors at `level` (default 3) so the reported
-- source line is the user's call site (level 1 = inside this helper,
-- level 2 = inside the util function that called it, level 3 = the
-- user).
local function assert_shape(value, fields, fn_name, arg, level)
  level = level or 3
  local what = type(arg) == "number" and ("arg " .. arg) or arg
  if type(value) ~= "table" then
    error(
      string.format(
        "util.%s: %s must be a table, got %s",
        fn_name, what, type(value)
      ),
      level
    )
  end
  for _, f in ipairs(fields) do
    if type(value[f]) ~= "number" then
      error(
        string.format(
          "util.%s: %s table missing or non-numeric field '%s'",
          fn_name, what, f
        ),
        level
      )
    end
  end
end

-- Clamps `v` into [lo, hi]. No assertion when `lo > hi` -- that's a
-- caller bug.
function util.clamp(v, lo, hi)
  if v < lo then return lo end
  if v > hi then return hi end
  return v
end

-- Returns -1, 0, or 1 according to the sign of `v`. Lua doesn't have
-- a built-in for this; reach for it for facing direction, AI "which
-- side of me," collision response, etc.
function util.sign(v)
  if v > 0 then return 1 end
  if v < 0 then return -1 end
  return 0
end

-- Half-up rounding to the nearest integer. Pixel snapping is the
-- driving use case in 2D pixel-art games -- pass world-space floats
-- through this on draw to keep sprites crisp instead of drifting to
-- subpixel positions.
function util.round(v)
  return math.floor(v + 0.5)
end

-- Moves `current` toward `target` by at most `max_delta`, never
-- overshooting. Per-frame smoothing primitive used in nearly every
-- 2D game (deceleration, AI chase, easing speed up to a max). Pass
-- a delta scaled by dt for frame-rate independence:
--   p.vx = util.approach(p.vx, target_vx, accel * dt)
function util.approach(current, target, max_delta)
  if current < target then
    return math.min(current + max_delta, target)
  elseif current > target then
    return math.max(current - max_delta, target)
  end
  return current
end

-- Boolean from time. Toggles `hz` times per second -- the on/off
-- interval is `1/hz` seconds. For invincibility flicker, UI blinks,
-- low-health warnings.
function util.flash(t, hz)
  return math.floor(t * hz) % 2 == 0
end

-- Linear interpolation. `t = 0` returns `a`, `t = 1` returns `b`. `t`
-- outside [0, 1] extrapolates (no clamping).
function util.lerp(a, b, t)
  return a + (b - a) * t
end

-- Wraps `v` into [lo, hi). Useful for cyclic values like angles or
-- looped indexing. Lua's modulo follows the divisor sign so this
-- works for negatives too: util.wrap(-1, 0, 4) == 3.
function util.wrap(v, lo, hi)
  local span = hi - lo
  return ((v - lo) % span) + lo
end

-- Remaps the value `v` from the range [start_a, end_a] into the
-- range [start_b, end_b]
-- Useful for converting between different value ranges, like
-- from [-1; 1] to [0; 1] or from [0; 1] to [0; 255]
-- Example: `util.remap(128, 0,256, 0,100)` will return 50,
-- because 128 is exactly at half of the range 0 - 256 and the
-- half of the second range (0 - 100) is 50
function util.remap(v, start_a, end_a, start_b, end_b)
  return (v - start_a) / (end_a - start_a) * (end_b - start_b) + start_b
end

-- Normalizes the {x, y} vector to unit length. Returns a *new* table;
-- input is unchanged. A zero vector returns {x = 0, y = 0} rather
-- than dividing by zero.
function util.vec_normalize(v)
  assert_shape(v, { "x", "y" }, "vec_normalize", 1)
  local len = math.sqrt(v.x * v.x + v.y * v.y)
  if len == 0 then return { x = 0, y = 0 } end
  return { x = v.x / len, y = v.y / len }
end

-- Distance between two `{x, y}` points. Used everywhere: AI awareness
-- ranges, projectile homing, pickup pull radius, tooltips.
function util.vec_dist(a, b)
  assert_shape(a, { "x", "y" }, "vec_dist", 1)
  assert_shape(b, { "x", "y" }, "vec_dist", 2)
  local dx = a.x - b.x
  local dy = a.y - b.y
  return math.sqrt(dx * dx + dy * dy)
end

-- Squared distance between two `{x, y}` points. Cheaper than
-- `vec_dist` because it skips the sqrt; use it when you only need
-- to compare distances ("is X closer than Y?") -- compare against
-- the squared threshold (`r * r`).
function util.vec_dist_sq(a, b)
  assert_shape(a, { "x", "y" }, "vec_dist_sq", 1)
  assert_shape(b, { "x", "y" }, "vec_dist_sq", 2)
  local dx = a.x - b.x
  local dy = a.y - b.y
  return dx * dx + dy * dy
end

-- Builds a vector at `angle` (radians) with magnitude `len`. `len`
-- defaults to 1 for a unit vector. Pair with `math.atan(dy, dx)` to
-- spawn projectiles in a direction, emit particles in a cone, or
-- convert any angle into a velocity.
function util.vec_from_angle(angle, len)
  len = len or 1
  return { x = math.cos(angle) * len, y = math.sin(angle) * len }
end

-- True when the {x, y} point is inside the rect {x, y, w, h}. Half-
-- open: the rect's left/top edges are inside, the right/bottom edges
-- are outside. Matches typical sprite-rect hit testing where a 16x16
-- sprite covers pixels x..x+15.
function util.point_in_rect(p, r)
  assert_shape(p, { "x", "y" }, "point_in_rect", 1)
  assert_shape(r, { "x", "y", "w", "h" }, "point_in_rect", 2)
  return p.x >= r.x and p.x < r.x + r.w
    and p.y >= r.y and p.y < r.y + r.h
end

-- True when the {x, y} point is strictly inside the circle {x, y, r}.
-- Points on the boundary are considered outside, matching the
-- non-overlap convention used by `circ_overlap`.
function util.point_in_circ(p, c)
  assert_shape(p, { "x", "y" }, "point_in_circ", 1)
  assert_shape(c, { "x", "y", "r" }, "point_in_circ", 2)
  local dx = p.x - c.x
  local dy = p.y - c.y
  return dx * dx + dy * dy < c.r * c.r
end

-- AABB overlap. True when the two rects share interior area;
-- rects sharing only an edge or corner are considered non-overlapping.
function util.rect_overlap(a, b)
  assert_shape(a, { "x", "y", "w", "h" }, "rect_overlap", 1)
  assert_shape(b, { "x", "y", "w", "h" }, "rect_overlap", 2)
  return a.x < b.x + b.w
      and b.x < a.x + a.w
      and a.y < b.y + b.h
      and b.y < a.y + a.h
end

-- Circle-vs-circle overlap. Tangent circles are non-overlapping.
function util.circ_overlap(a, b)
  assert_shape(a, { "x", "y", "r" }, "circ_overlap", 1)
  assert_shape(b, { "x", "y", "r" }, "circ_overlap", 2)
  local dx = a.x - b.x
  local dy = a.y - b.y
  local rsum = a.r + b.r
  return dx * dx + dy * dy < rsum * rsum
end

-- Circle-vs-rect overlap via closest-point method: clamp the circle
-- center to the rect, then test the distance against the radius.
function util.circ_rect_overlap(c, r)
  assert_shape(c, { "x", "y", "r" }, "circ_rect_overlap", 1)
  assert_shape(r, { "x", "y", "w", "h" }, "circ_rect_overlap", 2)
  local cx = util.clamp(c.x, r.x, r.x + r.w)
  local cy = util.clamp(c.y, r.y, r.y + r.h)
  local dx = c.x - cx
  local dy = c.y - cy
  return dx * dx + dy * dy < c.r * c.r
end

-- Easing curves. Each takes progress `t` in [0, 1] and returns the
-- eased progress, mapping 0 to 0 and 1 to 1 exactly, so a tween
-- lands on both ends:
--   x = util.lerp(start_x, end_x, util.ease.sine_in_out(t))
-- `_in` starts slow, `_out` ends slow, `_in_out` does both and passes
-- 0.5 at the halfway point. A plain table: add or override curves
-- with `util.ease.my_curve = function(t) ... end`.
util.ease = {}

function util.ease.sine_in(t)
  if t == 1 then return 1 end
  return 1 - math.cos(t * math.pi * 0.5)
end

function util.ease.sine_out(t)
  return math.sin(t * math.pi * 0.5)
end

function util.ease.sine_in_out(t)
  return -(math.cos(math.pi * t) - 1) * 0.5
end

function util.ease.circ_in(t)
  return 1 - math.sqrt(1 - t ^ 2)
end

function util.ease.circ_out(t)
  return math.sqrt(1 - (t - 1) ^ 2)
end

function util.ease.circ_in_out(t)
  if t < 0.5 then
    return 0.5 * (1 - math.sqrt(1 - (2 * t) ^ 2))
  end
  return 0.5 * (math.sqrt(1 - (2 * t - 2) ^ 2) + 1)
end

-- The raw exponential never reaches 0 (or 1), so the ends are pinned.
function util.ease.expo_in(t)
  if t == 0 then return 0 end
  return 2 ^ (10 * t - 10)
end

function util.ease.expo_out(t)
  if t == 1 then return 1 end
  return 1 - 2 ^ (-10 * t)
end

function util.ease.expo_in_out(t)
  if t == 0 then return 0 end
  if t == 1 then return 1 end
  if t < 0.5 then
    return 0.5 * 2 ^ (20 * t - 10)
  end
  return 1 - 0.5 * 2 ^ (-20 * t + 10)
end

-- Camera follow: a game-owned table that moves a camera position
-- toward a target. Shaped like `anim.player` (ADR 0015): a metatable
-- class holding only plain fields, kept in `State` and advanced in
-- `_update` with the game's `dt`, so it survives live reload and slows
-- with slow-mo. `x, y` is the world position at the screen's top-left,
-- a float handed straight to `gfx.camera`, which snaps it to whole
-- pixels.
local Follow = {}
Follow.__index = Follow

-- The position on one axis that keeps `t` inside a deadzone of size
-- `dz` centred on a screen of size `size` at `pos`.
local function deadzone_goal(pos, t, dz, size)
  local centre = pos + size / 2
  local half = dz / 2
  if t < centre - half then return t + half - size / 2 end
  if t > centre + half then return t - half - size / 2 end
  return pos
end

-- Clamps `pos` on one axis so a screen of size `size` stays inside the
-- level span [lo, lo + len). A level smaller than the screen is centred.
local function clamp_axis(pos, size, lo, len)
  if len < size then return lo - (size - len) / 2 end
  return util.clamp(pos, lo, lo + len - size)
end

-- `x, y` clamped to `self.bounds`, if it has any.
local function clamp_to_bounds(self, x, y)
  local b = self.bounds
  if b == nil then return x, y end
  return clamp_axis(x, self.w, b.x, b.w), clamp_axis(y, self.h, b.y, b.h)
end

-- Raises at `level` (default 3: this helper, the util function, the
-- game) unless `v` is a number, or nil when `optional`.
local function check_number(v, name, fn_name, optional, level)
  if type(v) == "number" or (optional and v == nil) then return end
  error(string.format("util.%s: %s must be a number, got %s", fn_name, name, type(v)), level or 3)
end

-- Raises at `level` unless `v` (already a number) is above 0, or at
-- least 0 when `zero_ok`.
local function check_positive(v, name, fn_name, zero_ok, level)
  if v > 0 or (zero_ok and v >= 0) then return end
  local want = zero_ok and "0 or more" or "above 0"
  error(string.format("util.%s: %s must be %s, got %s", fn_name, name, want, v), level)
end

-- Checks the reassignable config fields, which the game may have
-- changed since the last call. Raises at the game's calling line
-- (level 4: the checker, this function, the util function, the game).
local function check_config(self, fn_name)
  check_number(self.deadzone_w, "deadzone_w", fn_name, false, 4)
  check_number(self.deadzone_h, "deadzone_h", fn_name, false, 4)
  check_number(self.half_life, "half_life", fn_name, true, 4)
  if self.half_life ~= nil then
    check_positive(self.half_life, "half_life", fn_name, true, 4)
  end
  check_number(self.w, "w", fn_name, false, 4)
  check_number(self.h, "h", fn_name, false, 4)
  check_positive(self.w, "w", fn_name, false, 4)
  check_positive(self.h, "h", fn_name, false, 4)
  if self.bounds ~= nil then
    assert_shape(self.bounds, { "x", "y", "w", "h" }, fn_name, "bounds", 4)
  end
end

--- Moves toward target `tx, ty` (the world point to centre on) by `dt`
--- seconds: holds while it's inside the deadzone, eases toward it
--- with `half_life`, then clamps to `bounds`.
function Follow:update(tx, ty, dt)
  check_number(tx, "tx", "camera_follow:update")
  check_number(ty, "ty", "camera_follow:update")
  check_number(dt, "dt", "camera_follow:update")
  check_positive(dt, "dt", "camera_follow:update", true, 3)
  check_config(self, "camera_follow:update")
  local gx = deadzone_goal(self.x, tx, self.deadzone_w, self.w)
  local gy = deadzone_goal(self.y, ty, self.deadzone_h, self.h)
  -- Clamping the goal (not only the result) keeps smoothing near an
  -- edge as `dt`-independent as anywhere else.
  gx, gy = clamp_to_bounds(self, gx, gy)
  local hl = self.half_life
  if hl ~= nil and hl > 0 then
    -- Exponential decay: the gap halves every `half_life` seconds,
    -- so the result doesn't depend on how `dt` is sliced.
    local k = 1 - 2 ^ (-dt / hl)
    gx = self.x + (gx - self.x) * k
    gy = self.y + (gy - self.y) * k
  end
  self.x, self.y = clamp_to_bounds(self, gx, gy)
end

--- Centres on target `tx, ty` at once, ignoring the deadzone and
--- smoothing, still clamped to `bounds`. For spawns and teleports.
function Follow:snap(tx, ty)
  check_number(tx, "tx", "camera_follow:snap")
  check_number(ty, "ty", "camera_follow:snap")
  check_config(self, "camera_follow:snap")
  self.x, self.y = clamp_to_bounds(self, tx - self.w / 2, ty - self.h / 2)
end

--- Returns a camera follow. Every field of `opts` is optional:
--- `deadzone_w, deadzone_h` (default 0: always centre on the target),
--- `half_life` in seconds (0 or nil: no smoothing), `bounds` as a
--- `{x, y, w, h}` level rect in world pixels (nil: unbounded), and the
--- screen size `w, h` (default `neko.GAME_W, neko.GAME_H`).
function util.camera_follow(opts)
  if opts == nil then opts = {} end
  if type(opts) ~= "table" then
    error("util.camera_follow: arg 1 must be a table, got " .. type(opts), 2)
  end
  local cf = setmetatable({
    x = 0,
    y = 0,
    deadzone_w = opts.deadzone_w or 0,
    deadzone_h = opts.deadzone_h or 0,
    half_life = opts.half_life,
    bounds = opts.bounds,
    w = opts.w or neko.GAME_W,
    h = opts.h or neko.GAME_H,
  }, Follow)
  check_config(cf, "camera_follow")
  return cf
end

-- MIDI note to frequency (Hz). A4 = 440 Hz, 12-tone equal temperament.
-- Pass -1 or nil for MIDI 69 to get 440. Negative MIDI clamps to 0.
function util.midi_to_freq(midi)
  midi = midi or 69
  local a4_midi = 69
  local a4_freq = 440.0
  local semitone_offset = midi - a4_midi
  return a4_freq * (2.0 ^ (semitone_offset / 12.0))
end

-- Parse a scientific-pitch note name to frequency (Hz). Supports:
-- note letters A-G (upper or lower), optional accidental (#/b), octave digit.
-- Rest token "-" or nil returns 0. A4 = 440 Hz.
-- Errors on invalid names: bad letter, missing octave, double accidental.
function util.note(name)
  if name == "-" or name == nil then
    return 0
  end

  if type(name) ~= "string" then
    error(
      string.format("util.note: arg must be a string or '-', got %s", type(name)),
      2
    )
  end

  if name == "" then
    error("util.note: empty note name", 2)
  end

  local letter = name:sub(1, 1):upper()
  if not string.match(letter, "[A-G]") then
    error(
      string.format("util.note: invalid note '%s' - must start with A-G", name),
      2
    )
  end

  local note_offsets = {
    A = 9,
    B = 11,
    C = 0,
    D = 2,
    E = 4,
    F = 5,
    G = 7,
  }
  local note_offset = note_offsets[letter]

  local rest = name:sub(2)
  local accidental = 0
  local octave_str = rest

  -- Parse accidentals
  while octave_str ~= "" do
    local first = octave_str:sub(1, 1)
    if first == "#" then
      accidental = accidental + 1
      octave_str = octave_str:sub(2)
    elseif first == "b" then
      accidental = accidental - 1
      octave_str = octave_str:sub(2)
    else
      break
    end
  end

  if math.abs(accidental) > 1 then
    error(
      string.format("util.note: invalid note '%s' - double accidentals not allowed", name),
      2
    )
  end

  if octave_str == "" then
    error(
      string.format("util.note: invalid note '%s' - missing octave", name),
      2
    )
  end

  local octave = tonumber(octave_str)
  if not octave then
    error(
      string.format("util.note: invalid octave in '%s' - must be a number", name),
      2
    )
  end

  local midi = 12 * (octave + 1) + note_offset + accidental
  return util.midi_to_freq(midi)
end

return util
