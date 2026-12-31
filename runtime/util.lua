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

-- Timers and cooldowns: game-owned tables shaped like `anim.player`
-- (ADR 0015). Each holds only plain fields and is advanced with the
-- caller's `dt`, so one kept in `State` survives live reload and slows
-- with slow-mo. Neither stores a callback, which would keep running its
-- old code after a reload: `update` returns what happened instead.
-- A timer does keep a `fired` flag, which ADR 0015 rejects for the
-- player: a looping animation crosses an event again and again, but a
-- timer runs out once until it is reset, and `fired` tells a 0 s timer
-- that hasn't run out from one that has.

-- Raises at `level` (counted from this helper) unless `v` is a number
-- of seconds, 0 or more.
local function check_seconds(v, name, fn_name, level)
  check_number(v, name, fn_name, false, level + 1)
  check_positive(v, name, fn_name, true, level + 1)
end

-- Below this many seconds left counts as none: steps that add up to
-- the duration leave a float residue (1 - 0.1 * 10 is about 1e-16),
-- which would otherwise fire a frame late.
local CLOCK_EPSILON = 1e-9

-- Counts `self.left` down by `dt`, never below 0, after checking both
-- at the game's line (level 4: the checker, this helper, the method,
-- the game), and returns the seconds left before. Shared by
-- `Timer:update` and `Cooldown:update`.
local function count_down(self, dt, fn_name)
  check_seconds(dt, "dt", fn_name, 4)
  check_number(self.left, "left", fn_name, false, 4)
  local before = self.left
  local left = before - dt
  if left < CLOCK_EPSILON then left = 0 end
  self.left = left
  return before
end

-- The new `duration` for a `reset(duration)`: the argument, or the
-- table's own when nil. Raises at the game's line.
local function reset_duration(self, duration, fn_name)
  if duration == nil then duration = self.duration end
  check_seconds(duration, "duration", fn_name, 4)
  return duration
end

local Timer = {}
Timer.__index = Timer

--- Counts down by `dt` seconds. Returns true on the one call where the
--- timer runs out; false before and after. A `dt` past the end is not
--- carried over.
function Timer:update(dt)
  count_down(self, dt, "timer:update")
  if self.fired or self.left > 0 then return false end
  self.fired = true
  return true
end

--- True once the timer has run out (and until it is reset).
function Timer:done()
  return self.fired == true
end

--- Starts the countdown over from `duration` seconds, or from the
--- timer's own `duration` when nil.
function Timer:reset(duration)
  self.duration = reset_duration(self, duration, "timer:reset")
  self.left = self.duration
  self.fired = false
end

--- Returns a countdown timer of `duration` seconds, already running.
function util.timer(duration)
  check_seconds(duration, "duration", "timer", 3)
  return setmetatable({ duration = duration, left = duration, fired = false }, Timer)
end

local Cooldown = {}
Cooldown.__index = Cooldown

--- Counts down by `dt` seconds. Returns true on the one call where the
--- cooldown expires; false while it cools and while it is ready. A
--- `dt` past the end is not carried over.
function Cooldown:update(dt)
  local before = count_down(self, dt, "cooldown:update")
  return before > 0 and self.left == 0
end

--- True when the cooldown has expired (or was never reset).
function Cooldown:ready()
  check_number(self.left, "left", "cooldown:ready")
  return self.left <= 0
end

--- Starts the cooldown: `duration` seconds, or the cooldown's own
--- `duration` when nil.
function Cooldown:reset(duration)
  self.duration = reset_duration(self, duration, "cooldown:reset")
  self.left = self.duration
end

--- Returns a cooldown of `duration` seconds that starts ready.
function util.cooldown(duration)
  check_seconds(duration, "duration", "cooldown", 3)
  return setmetatable({ duration = duration, left = 0 }, Cooldown)
end

-- Steppers: a game-owned table like a timer, which turns each
-- frame's `dt` into a number of fixed steps, for a game whose rules
-- are counted in frames. Like a timer, it holds only plain fields:
-- `carry` is the time not yet run, in steps.

-- A frame within this many steps of a whole number is taken to last
-- that number: the display keeps pace with the steps, and the
-- difference is its frame times wavering. Small enough to leave out a
-- 75 Hz display at 60 steps a second (0.8 step a frame), where rounding
-- would make `progress` jump.
local STEADY_FRAME = 0.15

-- How far below 0 or above 1 such frames may take `carry` before a
-- frame runs one step less or more. The time left over sits wherever
-- the last slow frame put it, often right at 0 or 1, where wavering
-- would otherwise run 0 steps in one frame and 2 in the next. Wider
-- than STEADY_FRAME, so one frame can't use it all up.
local STEADY_CARRY = 0.3

-- The largest `progress`, which stays below 1.
local MAX_PROGRESS = 1 - 1e-9

-- Raises at `level` when the number `v` is infinite: that many steps
-- would hang the loop that runs them.
local function check_finite(v, name, fn_name, level)
  if v < math.huge then return end
  error(string.format("util.%s: %s must be finite, got %s", fn_name, name, v), level)
end

-- Raises at the game's line (level 4: the checker, this helper, the
-- util function, the game) unless `rate` is a finite number above 0.
local function check_rate(rate, fn_name)
  check_number(rate, "rate", fn_name, false, 4)
  check_positive(rate, "rate", fn_name, false, 4)
  check_finite(rate, "rate", fn_name, 4)
end

local Stepper = {}
Stepper.__index = Stepper

--- Adds `dt` seconds. Returns how many whole steps to run now, 0 or
--- more, and carries the rest to the next call.
function Stepper:update(dt)
  check_seconds(dt, "dt", "stepper:update", 3)
  check_finite(dt, "dt", "stepper:update", 3)
  check_rate(self.rate, "stepper:update")
  check_number(self.carry, "carry", "stepper:update")
  check_finite(self.carry, "carry", "stepper:update", 3)
  local frame = dt * self.rate
  local total = self.carry + frame
  local steps = math.floor(frame + 0.5)
  local carry = total - steps
  if steps < 1 or math.abs(frame - steps) >= STEADY_FRAME
    or carry <= -STEADY_CARRY or carry >= 1 + STEADY_CARRY then
    steps = math.max(0, math.floor(total))
    carry = total - steps
  end
  self.carry = carry
  self.progress = util.clamp(carry, 0, MAX_PROGRESS)
  return steps
end

--- Returns a stepper of `rate` steps a second.
function util.stepper(rate)
  check_rate(rate, "stepper")
  return setmetatable({ rate = rate, carry = 0, progress = 0 }, Stepper)
end

-- State machines (ADR 0034). A machine is built once, in module code,
-- from a table of states by name, and keeps no per-object data between
-- calls: each owner keeps only the name of its state, in one string field. Saving
-- the module rebuilds the machine, and an owner kept in `State` still
-- names a state in it, so the edited state runs on the next frame.

local Machine = {}
Machine.__index = Machine

-- Every helper below takes `level`: how many calls up the game is from
-- the helper itself (1 is the helper). The public methods pass 3 to the
-- helper they call (the helper, the method, the game), and each helper
-- passes `level + 1` on, so an error lands on the game's line.

-- Raises "util.state_machine:<fn_name>: <message>", or
-- "util.state_machine: <message>" when `fn_name` is nil, at `level`
-- counted from the caller of this function (1 is that caller).
local function raise(fn_name, level, fmt, ...)
  local prefix = fn_name and ("util.state_machine:" .. fn_name .. ": ") or "util.state_machine: "
  error(prefix .. string.format(fmt, ...), level + 1)
end

-- The most changes one call makes: an enter that returns a name changes
-- again, and a cycle of enters raises here instead of hanging the game.
local MAX_CHAIN = 16

-- Raises at `level` unless the method was called with a colon on a
-- machine, and `owner` is a table.
local function check_call(self, owner, fn_name, level)
  if getmetatable(self) ~= Machine then
    raise(fn_name, level, "call it with a colon, machine:%s(...)", fn_name)
  end
  if type(owner) ~= "table" then
    raise(fn_name, level, "owner must be a table, got %s", type(owner))
  end
end

-- The machine's state names, sorted and joined for an error message.
local function state_names(self)
  local names = {}
  for k in pairs(self.states) do names[#names + 1] = tostring(k) end
  table.sort(names)
  return table.concat(names, ", ")
end

-- Raises "no state named ..." at `level`, listing the machine's states.
local function raise_unknown(self, name, fn_name, level)
  raise(fn_name, level, "no state named %q (have: %s)", tostring(name), state_names(self))
end

-- The state table `owner` is in, by the name in its field. Raises when
-- the owner has no state yet, or names one the machine doesn't have.
---@return table
local function current_state(self, owner, fn_name, level)
  local name = owner[self.field]
  if name == nil then
    raise(fn_name, level, "the owner has no state in field %q yet: call change first", self.field)
  end
  local s = self.states[name]
  if s == nil then raise_unknown(self, name, fn_name, level + 1) end
  ---@cast s -nil
  return s
end

-- Raises at `level` unless `value`, which `<state>.<callback>`
-- returned, is nil or the name of a state.
local function check_returned(self, value, state, callback, fn_name, level)
  if value == nil or (type(value) == "string" and self.states[value] ~= nil) then return end
  local shown = type(value) == "string" and string.format("%q", value) or tostring(value)
  raise(fn_name, level, "%s.%s returned %s, not a state name (have: %s)",
    tostring(state), callback, shown, state_names(self))
end

-- One step of a change: the old state's exit, then the field, then the
-- new state's enter with `...`. Returns what enter returned. An old
-- state that has left the machine (a reload renamed it) has no exit to
-- run, so a change still moves the owner on.
local function step(self, owner, name, fn_name, level, ...)
  local new = self.states[name]
  if new == nil then raise_unknown(self, name, fn_name, level + 1) end
  ---@cast new -nil
  local from = owner[self.field]
  if name == from then return nil end
  local old = from ~= nil and self.states[from] or nil
  if old and old.exit then
    -- A change of this owner that the exit starts would run the same
    -- exit again, so `change` refuses it while the owner is in
    -- `exiting`. The guard is per owner: an exit may change another
    -- one. A raised error still clears it, since the game runs on after
    -- a script error; its message already names the game's line.
    self.exiting[owner] = name
    local ok, err = pcall(old.exit, owner, name)
    self.exiting[owner] = nil
    if not ok then error(err, 0) end
  end
  owner[self.field] = name
  if not new.enter then return nil end
  local next_name = new.enter(owner, from, ...)
  check_returned(self, next_name, name, "enter", fn_name, level + 1)
  return next_name
end

-- Changes `owner` to state `name`. An enter that returns a name changes
-- again, without the extra arguments, until a state settles.
local function change(self, owner, name, fn_name, level, ...)
  local exiting_to = self.exiting[owner]
  if exiting_to ~= nil then
    raise(fn_name, level, "can't change state from inside an exit (%s.exit, changing to %s)",
      tostring(owner[self.field]), exiting_to)
  end
  local next_name = step(self, owner, name, fn_name, level + 1, ...)
  local changes = 1
  while next_name ~= nil do
    changes = changes + 1
    if changes > MAX_CHAIN then
      raise(fn_name, level, "more than %d changes in a row from %q (an enter keeps returning another state)",
        MAX_CHAIN, tostring(name))
    end
    next_name = step(self, owner, next_name, fn_name, level + 1)
  end
end

--- Changes `owner` to the state named `name`, passing `...` to its enter.
function Machine:change(owner, name, ...)
  check_call(self, owner, "change", 3)
  change(self, owner, name, "change", 3, ...)
end

--- Runs the current state's update with `owner` and `...`. A state name
--- it returns changes `owner` to that state.
function Machine:update(owner, ...)
  check_call(self, owner, "update", 3)
  local s = current_state(self, owner, "update", 3)
  if not s.update then return end
  local name = owner[self.field]
  local next_name = s.update(owner, ...)
  check_returned(self, next_name, name, "update", "update", 3)
  if next_name ~= nil then change(self, owner, next_name, "update", 3) end
end

--- Runs the current state's draw with `owner` and `...`.
function Machine:draw(owner, ...)
  check_call(self, owner, "draw", 3)
  local s = current_state(self, owner, "draw", 3)
  if s.draw then s.draw(owner, ...) end
end

--- The name of `owner`'s state, or nil before its first change.
function Machine:current(owner)
  check_call(self, owner, "current", 3)
  return owner[self.field]
end

local CALLBACKS = { enter = true, exit = true, update = true, draw = true }

-- Raises at the game's line (level 3: this helper, the constructor, the
-- game) unless `states` is a table of state tables by name, each holding
-- only callbacks.
local function check_states(states)
  if type(states) ~= "table" then
    raise(nil, 3, "states must be a table of states by name, got %s", type(states))
  end
  for name, s in pairs(states) do
    if type(name) ~= "string" then
      raise(nil, 3, "state names must be strings, got %s", type(name))
    end
    if type(s) ~= "table" then
      raise(nil, 3, "state %q must be a table, got %s", name, type(s))
    end
    for key, cb in pairs(s) do
      if not CALLBACKS[key] then
        raise(nil, 3, "%s.%s is not a state callback (enter, exit, update, draw)", name, tostring(key))
      end
      if type(cb) ~= "function" then
        raise(nil, 3, "%s.%s must be a function, got %s", name, key, type(cb))
      end
    end
  end
end

-- The field `opts` names, or "state". Raises at the game's line.
local function read_field(opts)
  if opts == nil then return "state" end
  if type(opts) ~= "table" then
    raise(nil, 3, "opts must be a table, got %s", type(opts))
  end
  for key in pairs(opts) do
    if key ~= "field" then
      raise(nil, 3, "opts.%s is not an option (field)", tostring(key))
    end
  end
  if opts.field == nil then return "state" end
  if type(opts.field) ~= "string" then
    raise(nil, 3, "opts.field must be a string, got %s", type(opts.field))
  end
  return opts.field
end

--- Returns a state machine for `states`, a table of states by name.
--- `opts.field` names the owner field that holds its state ("state").
function util.state_machine(states, opts)
  check_states(states)
  local field = read_field(opts)
  -- `exiting` holds an owner only while its state's exit runs.
  return setmetatable({ states = states, field = field, exiting = setmetatable({}, { __mode = "k" }) }, Machine)
end

-- Layout: pure arithmetic over rects. Each helper returns a list of
-- new `{x, y, w, h}` tables and draws nothing. Positions stay whole
-- pixels when the inputs are whole: centring rounds down, and a grid
-- spreads space that doesn't divide evenly one pixel at a time.
--
-- Every check below takes the `level` to raise at, counted from the
-- checker: `grid` passes 3 to raise at the game's line (checker, grid,
-- game) and `stack` passes 4 (checker, stack, vstack, game).

-- Raises at `level` unless `v` is a whole number above 0.
local function check_count(v, name, fn_name, level)
  if type(v) == "number" and v >= 1 and math.floor(v) == v then return end
  error(
    string.format("util.%s: %s must be a whole number above 0, got %s", fn_name, name, tostring(v)),
    level
  )
end

-- Reads the gap `name` from `opts` (falling back to `default`) and
-- checks it is a number, 0 or more. `level` counts from the caller,
-- so the checks inside get one more.
local function read_gap(opts, name, default, fn_name, level)
  local v = opts[name]
  if v == nil then return default end
  check_number(v, name, fn_name, false, level + 1)
  check_positive(v, name, fn_name, true, level + 1)
  return v
end

-- Reads an alignment option, "start" when absent. Raises at `level` on
-- anything else.
local function read_place(opts, name, fn_name, level)
  local v = opts[name]
  if v == nil or v == "start" or v == "center" or v == "end" then return v or "start" end
  error(
    string.format('util.%s: %s must be "start", "center" or "end", got %s', fn_name, name, tostring(v)),
    level
  )
end

-- Checks the optional opts table, argument number `arg_index`, and
-- returns it, or an empty table. Raises at `level` + 1 (`assert_shape`
-- is one frame deeper).
local function read_opts(opts, fn_name, arg_index, level)
  if opts == nil then return {} end
  assert_shape(opts, {}, fn_name, arg_index, level + 1)
  return opts
end

-- Offset that places `size` inside `space` per `where`.
local function place(where, space, size)
  if where == "center" then return math.floor((space - size) / 2) end
  if where == "end" then return space - size end
  return 0
end

-- Start offsets and lengths of `n` cells splitting `len` with `gap`
-- between them. Each edge is rounded down, so the cells fill `len`
-- exactly and differ by at most a pixel. Raises at `level` when the
-- gaps leave a cell no room. `axis` ("width"/"height") and `cells`
-- ("columns"/"rows") name it in the message.
local function split(len, n, gap, fn_name, axis, cells, level)
  if gap * (n - 1) > len then
    error(
      string.format(
        "util.%s: %d %s with gaps of %s don't fit in a %s of %s",
        fn_name, n, cells, tostring(gap), axis, tostring(len)
      ),
      level
    )
  end
  local starts, sizes = {}, {}
  for i = 0, n - 1 do
    local a = math.floor(i * (len + gap) / n)
    local b = math.floor((i + 1) * (len + gap) / n)
    starts[i + 1] = a
    sizes[i + 1] = b - a - gap
  end
  return starts, sizes
end

-- Returns the `cols * rows` cell rects of a grid filling `bounds`, in
-- row-major order: left to right, then top to bottom, so cell
-- (col, row) is at index `(row - 1) * cols + col`. `opts.gap` spaces
-- both axes; `gap_x`, `gap_y` override it per axis.
function util.grid(bounds, cols, rows, opts)
  assert_shape(bounds, { "x", "y", "w", "h" }, "grid", 1)
  check_count(cols, "cols", "grid", 3)
  check_count(rows, "rows", "grid", 3)
  opts = read_opts(opts, "grid", 4, 3)
  local gap = read_gap(opts, "gap", 0, "grid", 3)
  local gap_x = read_gap(opts, "gap_x", gap, "grid", 3)
  local gap_y = read_gap(opts, "gap_y", gap, "grid", 3)
  local xs, ws = split(bounds.w, cols, gap_x, "grid", "width", "columns", 3)
  local ys, hs = split(bounds.h, rows, gap_y, "grid", "height", "rows", 3)
  local cells = {}
  for row = 1, rows do
    for col = 1, cols do
      cells[#cells + 1] = {
        x = bounds.x + xs[col],
        y = bounds.y + ys[row],
        w = ws[col],
        h = hs[row],
      }
    end
  end
  return cells
end

-- The rect fields along (`pos`, `len`) and across (`cross_pos`,
-- `cross_len`) each stack direction.
local DOWN = { pos = "y", len = "h", cross_pos = "x", cross_len = "w" }
local ACROSS = { pos = "x", len = "w", cross_pos = "y", cross_len = "h" }

-- Shared by `vstack` and `hstack`, which call it as a plain (not tail)
-- call, so the game is at level 4 from a check made here.
local function stack(fn_name, axis, bounds, sizes, opts)
  assert_shape(bounds, { "x", "y", "w", "h" }, fn_name, 1, 4)
  assert_shape(sizes, {}, fn_name, 2, 4)
  opts = read_opts(opts, fn_name, 3, 4)
  local gap = read_gap(opts, "gap", 0, fn_name, 4)
  local align = read_place(opts, "align", fn_name, 4)
  local justify = read_place(opts, "justify", fn_name, 4)
  -- Each item's length along the stack and across it; a bare number
  -- fills the bounds across.
  local items = {}
  local total = 0
  for i, item in ipairs(sizes) do
    local what = "sizes[" .. i .. "]"
    local along, across
    if type(item) == "number" then
      along, across = item, bounds[axis.cross_len]
    else
      assert_shape(item, { "w", "h" }, fn_name, what, 4)
      along, across = item[axis.len], item[axis.cross_len]
      check_positive(across, what .. "." .. axis.cross_len, fn_name, true, 4)
    end
    local along_name = type(item) == "number" and what or (what .. "." .. axis.len)
    check_positive(along, along_name, fn_name, true, 4)
    items[i] = { along = along, across = across }
    total = total + along
  end
  if #items > 1 then total = total + gap * (#items - 1) end
  local pos = bounds[axis.pos] + place(justify, bounds[axis.len], total)
  local rects = {}
  for i, item in ipairs(items) do
    rects[i] = {
      [axis.pos] = pos,
      [axis.len] = item.along,
      [axis.cross_pos] = bounds[axis.cross_pos] + place(align, bounds[axis.cross_len], item.across),
      [axis.cross_len] = item.across,
    }
    pos = pos + item.along + gap
  end
  return rects
end

-- Stacks items top to bottom inside `bounds`, `opts.gap` apart. Each
-- entry of `sizes` is a `{w, h}` table, or a bare height that fills
-- the bounds' width. `opts.align` places items across ("start" = left,
-- "center", "end" = right); `opts.justify` places the whole stack
-- down the bounds ("start" = top, "center", "end" = bottom).
function util.vstack(bounds, sizes, opts)
  -- Kept out of tail position: `stack`'s error levels count this frame.
  local rects = stack("vstack", DOWN, bounds, sizes, opts)
  return rects
end

-- Stacks items left to right inside `bounds`: `vstack` turned on its
-- side. A bare number in `sizes` is a width that fills the bounds'
-- height; `align` places items down, `justify` places the stack across.
function util.hstack(bounds, sizes, opts)
  -- Kept out of tail position, as in `vstack`.
  local rects = stack("hstack", ACROSS, bounds, sizes, opts)
  return rects
end

-- MIDI note to frequency (Hz). A4 = 440 Hz, 12-tone equal temperament.
-- nil means MIDI 69, so 440 Hz. A negative number is a lower note still:
-- -1 is about 7.7 Hz.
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
