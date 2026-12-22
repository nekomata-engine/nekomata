-- The animation player (ADR 0015), built on the pure core `anim.frame`
-- and `anim.events`. Embedded in the engine: this chunk receives the
-- `anim` table and adds `anim.player`.
--
-- A player keeps only plain fields: its animation set, the current
-- animation name, its clock `t` and `speed`. It looks the animation up
-- by name on every call and never caches one. Live reload merges a
-- re-saved module into the table the game already holds, replacing the
-- animations inside it, so a player kept in `State` survives the reload
-- and plays the re-saved animation file without an F5.

local anim = ...

local Player = {}
Player.__index = Player

-- Raises "no animation named ..." at `level`, listing the names `set`
-- does have.
local function unknown(set, name, level)
  local names = {}
  for k in pairs(set) do names[#names + 1] = tostring(k) end
  table.sort(names)
  error(string.format(
    "anim.player: no animation named %q (have: %s)",
    tostring(name), table.concat(names, ", ")
  ), level + 1)
end

-- The animation playing, or nil before the first `play`. Raises at the
-- caller of the player method when the name has left the set (a
-- re-saved animation file renamed it).
local function current(self)
  if self.name == nil then return nil end
  local a = self.set[self.name]
  if a == nil then unknown(self.set, self.name, 3) end
  return a
end

--- Plays animation `name`. Playing the current one does nothing unless
--- `restart` is true; a new name or a restart starts it from t = 0.
function Player:play(name, restart)
  if name == self.name and not restart then return end
  if self.set[name] == nil then unknown(self.set, name, 2) end
  self.name = name
  self.t = 0
end

--- Advances the clock by `dt * speed` seconds and returns the animation
--- events crossed.
function Player:update(dt)
  local a = current(self)
  if a == nil then return {} end
  local t0 = self.t
  self.t = t0 + dt * self.speed
  return anim.events(a, t0, self.t)
end

--- The sprite index showing now, or nil before the first `play`.
function Player:spr()
  local a = current(self)
  if a == nil then return nil end
  return anim.frame(a, self.t)
end

-- True once the current animation `a`, a `"once"`, has reached its
-- end. A loop never has.
local function ended(self, a)
  if a.mode ~= "once" then return false end
  local total_ms = 0
  for _, f in ipairs(a.frames) do total_ms = total_ms + f.ms end
  return self.t * 1000 >= total_ms
end

-- True when `name` is nil (any animation) or names the current one.
-- Raises at the caller of the player method when `set` has no
-- animation `name`.
local function names_current(self, name)
  if name == nil then return true end
  if self.set[name] == nil then unknown(self.set, name, 3) end
  return name == self.name
end

--- True once a `"once"` animation has reached its end. Given `name`,
--- only when `name` is the current animation.
function Player:done(name)
  if not names_current(self, name) then return false end
  local a = current(self)
  return a ~= nil and ended(self, a)
end

--- True from a `play` until a `"once"` animation reaches its end; a
--- loop plays on. Given `name`, only when `name` is the current
--- animation.
function Player:playing(name)
  if not names_current(self, name) then return false end
  local a = current(self)
  return a ~= nil and not ended(self, a)
end

--- Returns a player for `set`, a table of animations by name (usually an
--- animation file: `anim.player(require("animations.hero"))`).
function anim.player(set)
  if type(set) ~= "table" then
    error("anim.player: set must be a table of animations by name, got " .. type(set), 2)
  end
  return setmetatable({ set = set, t = 0, speed = 1 }, Player)
end
