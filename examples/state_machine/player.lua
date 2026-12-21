-- A player run by two state machines on the same table. `move` (idle, run,
-- airborne) handles walking and jumping; `life` (alive, hurt, dying,
-- respawning) handles damage. Each keeps its state's name in its own field,
-- `player.move` and `player.life`, and both are built here, in module code:
-- a save rebuilds them, the player in `State` still names its states, and
-- the edited callbacks run on the next frame.

local Player = {}
Player.__index = Player

local SIZE = 8
local RUN_SPEED = 60 -- px/s
local JUMP_VEL = -210 -- px/s (negative = up)
local GRAVITY = 520 -- px/s^2
local KNOCKBACK = 90 -- px/s, away from the spikes
local HURT_FRICTION = 160 -- px/s^2 while knocked back on the ground
local MAX_HP = 3
local HURT_TIME = 0.5 -- seconds without control after a hit
local INVULN_TIME = 1.5 -- seconds a hit can't land again
local DYING_TIME = 1
local RESPAWN_TIME = 0.6

-- The y of the floor the player stands on, its top edge.
local function floor_y()
  return neko.GAME_H - 16 - SIZE
end

-- "airborne" when a grounded state should leave the ground: jumping, or
-- walking off an edge. Shared by idle and run.
local function jump_or_fall(p, jump)
  if jump then
    p.vy = JUMP_VEL
    return "airborne"
  end
  if not p.on_ground then return "airborne" end
end

local move = util.state_machine({
  idle = {
    enter = function(p) p.vx = 0 end,
    update = function(p, _dt, dir, jump)
      local next_state = jump_or_fall(p, jump)
      if next_state then return next_state end
      if dir ~= 0 then return "run" end
    end,
  },
  run = {
    update = function(p, _dt, dir, jump)
      local next_state = jump_or_fall(p, jump)
      if next_state then return next_state end
      if dir == 0 then return "idle" end
      p.vx = dir * RUN_SPEED
    end,
  },
  airborne = {
    update = function(p, _dt, dir)
      p.vx = dir * RUN_SPEED
      if p.on_ground then
        return dir == 0 and "idle" or "run"
      end
    end,
  },
}, { field = "move" })

local life = util.state_machine({
  alive = {
    update = function(p, _dt, spikes)
      if not p.invuln:ready() then return end
      for _, s in ipairs(spikes) do
        if util.rect_overlap(p:rect(), s) then
          -- Knocked away from the spike's centre, read by hurt's enter.
          p.knock_dir = p.x + SIZE / 2 < s.x + s.w / 2 and -1 or 1
          return "hurt"
        end
      end
    end,
    draw = function(p)
      -- Blinks while a hit can't land.
      if p.invuln:ready() or util.flash(p.invuln.left, 10) then
        gfx.rect_fill(p.x, p.y, SIZE, SIZE, gfx.COLOR_GREEN)
      end
    end,
  },
  hurt = {
    enter = function(p)
      p.hp = p.hp - 1
      p.vx, p.vy = p.knock_dir * KNOCKBACK, -120
      p.clock:reset(HURT_TIME)
      p.invuln:reset(INVULN_TIME)
      -- A name `enter` returns changes again: the last hit goes on to dying.
      if p.hp <= 0 then return "dying" end
    end,
    update = function(p, dt)
      if p.on_ground then p.vx = util.approach(p.vx, 0, HURT_FRICTION * dt) end
      if p.clock:update(dt) then return "alive" end
    end,
    draw = function(p)
      gfx.rect_fill(p.x, p.y, SIZE, SIZE, gfx.COLOR_RED)
    end,
  },
  dying = {
    enter = function(p)
      p.vx = 0
      p.clock:reset(DYING_TIME)
    end,
    update = function(p, dt)
      if p.clock:update(dt) then return "respawning" end
    end,
    draw = function(p)
      -- Shrinks to nothing over DYING_TIME.
      local s = math.ceil(SIZE * p.clock.left / DYING_TIME)
      gfx.rect_fill(p.x + (SIZE - s) / 2, p.y + SIZE - s, s, s, gfx.COLOR_DARK_GRAY)
    end,
  },
  respawning = {
    enter = function(p)
      p.x, p.y, p.vx, p.vy = p.spawn_x, floor_y() - 40, 0, 0
      p.hp = MAX_HP
      p.clock:reset(RESPAWN_TIME)
      -- One machine's state can change the other's.
      move:change(p, "airborne")
    end,
    update = function(p, dt)
      if p.clock:update(dt) then return "alive" end
    end,
    exit = function(p)
      p.invuln:reset(INVULN_TIME) -- a moment of grace after coming back
    end,
    draw = function(p)
      gfx.rect(p.x, p.y, SIZE, SIZE, gfx.COLOR_WHITE)
    end,
  },
}, { field = "life" })

---@param spawn_x number
function Player.new(spawn_x)
  local p = setmetatable({
    x = spawn_x,
    y = floor_y(),
    vx = 0,
    vy = 0,
    on_ground = true,
    spawn_x = spawn_x,
    hp = MAX_HP,
    knock_dir = 1,
    clock = util.timer(0), -- the current life state's countdown
    invuln = util.cooldown(INVULN_TIME), -- ready: a hit can land
  }, Player)
  move:change(p, "idle")
  life:change(p, "alive")
  return p
end

function Player:rect()
  return { x = self.x, y = self.y, w = SIZE, h = SIZE }
end

-- The names of the player's two states, for the debug overlay.
function Player:state_names()
  return move:current(self), life:current(self)
end

-- Falls, moves and lands on the floor, keeping inside the screen.
function Player:move_body(dt)
  self.vy = self.vy + GRAVITY * dt
  self.x = util.clamp(self.x + self.vx * dt, 0, neko.GAME_W - SIZE)
  self.y = self.y + self.vy * dt
  self.on_ground = self.y >= floor_y()
  if self.on_ground then
    self.y, self.vy = floor_y(), 0
  end
end

---@param dt number
---@param spikes Nekomata.Rect[]
function Player:update(dt, spikes)
  self.invuln:update(dt)
  life:update(self, dt, spikes)
  -- Only an alive player takes input; hurt, dying and respawning leave
  -- the move machine where it was until control comes back.
  if life:current(self) == "alive" then
    local dir = (input.held(input.RIGHT) and 1 or 0) - (input.held(input.LEFT) and 1 or 0)
    move:update(self, dt, dir, input.pressed(input.BTN1))
  end
  self:move_body(dt)
end

function Player:draw()
  life:draw(self)
  for i = 1, MAX_HP do
    local c = i <= self.hp and gfx.COLOR_RED or gfx.COLOR_DARK_GRAY
    gfx.rect_fill(4 + (i - 1) * 6, 4, 4, 4, c)
  end
end

return Player
