# Helpers (`util`)

Small functions for the math that most 2D games need: movement, easing, distances,
overlaps, menus, a camera that follows, timers and state machines. They are plain Lua,
and `util` is there in every file without a `require`.

```lua
local ENEMY = { x = 240, y = 90, r = 10 }

function _init()
  State = { x = 60, y = 90, r = 6 }
end

function _update(dt)
  local target = State.x
  if input.held(input.LEFT) then target = 0 end
  if input.held(input.RIGHT) then target = neko.GAME_W end
  State.x = util.approach(State.x, target, 80 * dt)
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  local color = util.circ_overlap(State, ENEMY) and gfx.COLOR_RED or gfx.COLOR_GREEN
  gfx.circ_fill(util.round(State.x), State.y, State.r, color)
  gfx.circ(ENEMY.x, ENEMY.y, ENEMY.r, gfx.COLOR_WHITE)
end
```

A wrong argument raises an error at _your_ line, naming what is wrong. For example,
`util.rect_overlap({ x = 0, y = 0, w = 10 }, wall)` fails with
`util.rect_overlap: arg 1 table missing or non-numeric field 'h'`. This goes for every
function that takes a vector `{x, y}`, a rectangle `{x, y, w, h}` or a circle
`{x, y, r}`, and for those that lay out, follow or count time.

## Math

- `util.clamp(v, lo, hi)`: keeps `v` between `lo` and `hi`.
- `util.sign(v)`: `-1`, `0` or `1`.
- `util.round(v)`: the nearest whole number, with halves rounded up. Round positions when
  you draw, so sprites stay crisp.
- `util.approach(current, target, max_delta)`: moves `current` toward `target` by at most
  `max_delta`, and never past it. Multiply the step by `dt` for the same speed at any
  frame rate: `util.approach(p.vx, target, accel * dt)`.
- `util.lerp(a, b, t)`: the value between `a` and `b` at `t`: `a` at 0, `b` at 1. A `t`
  outside `[0, 1]` goes on past them.
- `util.remap(v, start_a, end_a, start_b, end_b)`: moves `v` from the range `start_a` to
  `end_a` into the range `start_b` to `end_b`. `util.remap(128, 0, 256, 0, 100)` is 50.
- `util.wrap(v, lo, hi)`: wraps `v` around, from `lo` up to but not including `hi`.
  It works below `lo` too: `util.wrap(-1, 0, 4)` is 3.
- `util.flash(t, hz)`: true and false in turn, changing `hz` times a second at the time
  `t`. Use it for blinking.

## Easing

An easing curve makes a movement speed up or slow down in place of going at one speed.
Give it the progress `t`, from 0 to 1, and it returns the eased progress. Use that with
`util.lerp`:

```lua
local SLIDE_TIME = 0.5

function _init()
  State = { t = 0 }
end

function _update(dt)
  State.t = math.min(State.t + dt, SLIDE_TIME)
  if input.pressed(input.BTN1) then State.t = 0 end -- slide in again
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  local y = util.lerp(-20, 80, util.ease.sine_out(State.t / SLIDE_TIME))
  gfx.text("Game over", 130, util.round(y), gfx.COLOR_WHITE)
end
```

| Starts slow          | Ends slow             | Slow at both ends        | Shape                                 |
| -------------------- | --------------------- | ------------------------ | ------------------------------------- |
| `util.ease.sine_in`  | `util.ease.sine_out`  | `util.ease.sine_in_out`  | gentle                                |
| `util.ease.circ_in`  | `util.ease.circ_out`  | `util.ease.circ_in_out`  | sharper: very slow at the slow end    |
| `util.ease.expo_in`  | `util.ease.expo_out`  | `util.ease.expo_in_out`  | sharpest: hardly moves, then rushes   |

Every curve gives exactly 0 at 0 and 1 at 1, so a movement lands on both ends. The
`_in_out` ones give 0.5 halfway. Keep `t` between 0 and 1, as `math.min` does above:
outside it, the `circ` curves give no number.

`util.ease` is a plain table, so you can add a curve of your own:
`util.ease.quad_in = function(t) return t * t end`.

## Vectors

- `util.vec_from_angle(angle, len?)`: the vector `{x, y}` at an angle in radians, `len`
  long (default 1). With `math.atan(dy, dx)` it turns any direction into a velocity.
- `util.vec_normalize(v)`: a new vector in the direction of `v`, 1 long. A zero vector
  gives a zero vector.
- `util.vec_dist(a, b)`: the distance between two points.
- `util.vec_dist_sq(a, b)`: the squared distance, which is faster. To test if something is
  nearer than `r`, compare it with `r * r`.

## Overlaps

- `util.point_in_rect(p, r)`: true when a point is inside a rectangle. The left and top
  edges are inside, the right and bottom ones outside.
- `util.point_in_circ(p, c)`: true when a point is inside a circle. Its edge is outside.
- `util.rect_overlap(a, b)`: true when two rectangles overlap. Two that only touch don't.
- `util.circ_overlap(a, b)`: the same for two circles.
- `util.circ_rect_overlap(c, r)`: the same for a circle and a rectangle.

## Layout

These divide a rectangle into smaller ones, for menus, panels and the like. Each returns a
list of new `{x, y, w, h}` tables and draws nothing. To see which one the mouse is over,
use `util.point_in_rect`.

```lua
local panel = { x = 8, y = 8, w = 120, h = 100 }
local rows = util.vstack(panel, { 16, 60 }, { gap = 6 })      -- button row, swatches
local buttons = util.hstack(rows[1], { 57, 57 }, { gap = 6 }) -- two buttons
local swatches = util.grid(rows[2], 4, 3, { gap = 2 })        -- 12 cells
for _, r in ipairs(buttons) do gfx.rect(r.x, r.y, r.w, r.h, gfx.COLOR_WHITE) end
for _, r in ipairs(swatches) do gfx.rect_fill(r.x, r.y, r.w, r.h, gfx.COLOR_PINK) end
```

- `util.grid(bounds, cols, rows, opts?)`: splits `bounds` into `cols` by `rows` cells, row
  by row: cell `(col, row)` is at index `(row - 1) * cols + col`. `opts.gap` is the space
  between cells, and `gap_x` and `gap_y` set it for one direction. The cells fill
  `bounds` exactly. Space that doesn't divide evenly goes one pixel at a time, so cells
  differ by at most a pixel. Gaps that leave the cells no room raise an error.
- `util.vstack(bounds, sizes, opts?)`: stacks items top to bottom, `opts.gap` apart.
- `util.hstack(bounds, sizes, opts?)`: stacks them left to right.

For both stacks:

- Each entry of `sizes` is a `{w, h}` table, or a number: its length along the stack.
  With a number the item fills `bounds` the other way: a full-width row in a `vstack`,
  a full-height column in an `hstack`. Sizes are `0` or more.
- `opts.align` places each item across the stack, and `opts.justify` the whole stack along
  `bounds`: `"start"` (the default), `"center"` or `"end"`. Centring rounds down, so
  whole numbers in give whole numbers out.
- A stack longer than `bounds` goes past its end.

Items don't grow, shrink or wrap to fit: nest stacks and grids instead.
[`examples/mouse_ui`](https://github.com/nekomata-engine/nekomata/tree/main/examples/mouse_ui)
lays out its buttons and sliders this way.

## Camera follow

`util.camera_follow(opts?)` returns a **camera follow**: a table with a camera position
that moves toward a target, for `gfx.camera`.

```lua
local LEVEL = { x = 0, y = 0, w = 640, h = 360 }

function _init()
  State = { player = { x = 40, y = 40 } }
  State.cam = util.camera_follow({
    deadzone_w = 48, deadzone_h = 32, -- pixels the player moves freely in
    half_life = 0.15,                 -- seconds to close half the gap
    bounds = LEVEL,
  })
  State.cam:snap(State.player.x, State.player.y) -- start on the player
end

function _update(dt)
  if input.held(input.RIGHT) then State.player.x = State.player.x + 80 * dt end
  State.cam:update(State.player.x, State.player.y, dt)
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.camera(State.cam.x, State.cam.y)
  gfx.rect(LEVEL.x, LEVEL.y, LEVEL.w, LEVEL.h, gfx.COLOR_GREEN)
  gfx.circ_fill(State.player.x, State.player.y, 4, gfx.COLOR_WHITE)
  gfx.camera() -- back to the screen, for the score and menus
end
```

Every option can be left out:

- `deadzone_w`, `deadzone_h` (default `0`): the size of the **deadzone**, a rectangle in
  the middle of the screen where the target moves without moving the camera. At `0` the
  camera always centres on the target.
- `half_life` (default none): how many seconds it takes to close half the gap to the
  target, the same at any frame rate. With `0` or none, the camera is there at once.
- `bounds` (default none): the level's rectangle, which the view stays inside. Where the
  level is smaller than the screen, it's centred, and the view doesn't move in that
  direction.
- `w`, `h` (default `neko.GAME_W`, `neko.GAME_H`): the size of the view.

The functions and fields:

- `cf.x`, `cf.y`: the position for `gfx.camera`, with fractions. `gfx.camera` rounds it
  to whole pixels.
- `cf:update(tx, ty, dt)`: moves toward the target `tx, ty`, just far enough to put it
  back inside the deadzone.
- `cf:snap(tx, ty)`: centres on the target at once, without the deadzone and
  `half_life`, but inside `bounds`. Use it when the player starts or teleports.

The options are fields too. Assign `cf.bounds` when the player enters another room, and
the next `update` or `snap` uses it. `half_life` and `dt` must be `0` or more, and `w` and
`h` above `0`.

**If the player flickers by a pixel** with `half_life` set, it's because the camera and
the player are rounded apart from each other. Draw the player at a whole-pixel distance
from the camera instead:

```lua
local cf = util.camera_follow({ half_life = 0.15 })
local player = { x = 100.4, y = 80.2 }

local cx, cy = util.round(cf.x), util.round(cf.y)
gfx.camera(cx, cy)
gfx.spr(1, cx + util.round(player.x - cf.x), cy + util.round(player.y - cf.y))
```

## Timers and cooldowns

`util.timer(duration)` returns a **timer**: it counts down from `duration` seconds, starting
now, and tells you once when it runs out. `util.cooldown(duration)` returns a **cooldown**:
it's ready until you `reset` it, and again `duration` seconds later.

```lua
function _init()
  State = {
    waves = 0,
    shots = 0,
    spawn = util.timer(2),     -- next wave in 2 s
    gun = util.cooldown(0.25), -- at most 4 shots a second
  }
end

function _update(dt)
  if State.spawn:update(dt) then
    State.waves = State.waves + 1
    State.spawn:reset() -- and again 2 s later
  end

  State.gun:update(dt)
  if input.held(input.BTN1) and State.gun:ready() then
    State.shots = State.shots + 1
    State.gun:reset()
  end
end
```

A timer:

- `t:update(dt)`: counts down. True on the one call where the timer runs out.
- `t:done()`: true from then until you reset it.
- `t:reset(duration?)`: starts over, with a new duration if you give one.
- `t.left`, `t.duration`: the seconds left, and the full length.

A cooldown:

- `cd:update(dt)`: counts down. True on the one call where the cooldown gets ready.
- `cd:ready()`: true when it's ready.
- `cd:reset(duration?)`: starts the wait, with a new duration if you give one.
- `cd.left`, `cd.duration`: as for a timer. Use `left` to draw a bar or a flash:
  `util.flash(cd.left, 8)`.

Good to know:

- Neither takes a function to call at the end. One kept in `State` would run its old code
  after a live reload. Act on what `update` returns instead.
- A `dt` that goes past the end isn't carried over: a timer fires once, and the next
  `reset` counts the full time. Steps that add up to the duration, such as ten of `0.1`
  for `1`, fire on the last one despite rounding.
- `duration` and `dt` must be `0` or more.

## Fixed steps

`_update` runs once per drawn frame, so a game that moves everything by a fixed amount in
each `_update` runs faster on a faster display. `util.stepper(rate)` returns a **stepper**,
which tells you how many steps to run in each `_update` to keep `rate` steps a second.

Use one when your rules are counted in frames ("2.5 pixels a frame", "a charge takes 60
frames"), as in most Pico-8 games, or when you want exact, repeatable steps. A game that
multiplies its speeds by `dt` doesn't need one.

```lua
function _init()
  State = { clock = util.stepper(60), x = 0, last_x = 0, y = 100, vy = 0, jump = false }
end

-- One frame of the rules.
local function step()
  State.last_x = State.x
  if input.held(input.RIGHT) then State.x = State.x + 2.5 end
  if State.jump then
    State.vy = -4
    State.jump = false
  end
  State.vy = State.vy + 0.25
  State.y = math.min(State.y + State.vy, 100) -- the ground is at 100
end

function _update(dt)
  if input.pressed(input.BTN1) then State.jump = true end
  for _ = 1, State.clock:update(dt) do step() end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  local x = util.lerp(State.last_x, State.x, State.clock.progress)
  gfx.circ_fill(util.round(x), util.round(State.y), 4, gfx.COLOR_WHITE)
end
```

- `s:update(dt)`: how many whole steps to run now, `0` or more. The time left over counts
  for the next call, so the game runs at the same speed on any display.
- `s.progress`: how far the time is into the next step, from `0` up to but not including
  `1`.

**Keep each press until a step has used it**, as `State.jump` does. Input is read once per
drawn frame, and that frame can run no step, or several. A step that reads
`input.pressed` itself misses a press when its frame runs no step, and sees it twice when
its frame runs two. The same goes for `input.released`. `input.held` is safe in a step.

**Smooth drawing is optional.** Where a display shows more frames than the game runs
steps, things move only on some of them. To smooth that out, keep where a thing was before
the last step, and draw it part of the way to where it is now, as `_draw` does with
`last_x`. This shows the game up to one step late. Set `last_x` too whenever something
jumps to a new place, or it's drawn sliding there. `max_fps` is `60` unless you raise it
in [`_config`](game-loop.md#_config), so smoother drawing on a faster display needs that
too.

Good to know:

- On a 60 Hz display at 60 steps a second, frames run one step each, even though their
  times vary slightly. A display that isn't exactly 60 Hz, such as one at 59.94 Hz, runs
  one step more or less now and then to stay on time.
- There is no limit on the steps in one call. The engine caps `dt` at 0.1 s, so after a
  stall a game at 60 steps a second runs at most 6 or 7 at once.
- `rate` must be a finite number above `0`, and `dt` a finite one of `0` or more.

## Keeping them in `State`

A camera follow, a timer, a cooldown and a stepper are plain tables. Keep them in `State`,
so they survive [live reload](live-reload.md). Call their `update` in `_update` with its
`dt`, so they slow with `effect.slow_mo` and stop during hitstop and the pause menu.

## State machines

`util.state_machine(states, opts?)` returns a **state machine**: a table of **states** by
name, for things that behave differently from one moment to the next, such as a player
on the ground and in the air, or the scenes of a game. All objects of a kind share one
machine. Each object, its _owner_, keeps only the name of the state it's in, in
`owner.state`.

A state is a table of up to four functions, each given the owner first:

```lua
-- player.lua
local Player = {}
Player.__index = Player

local machine = util.state_machine({
  grounded = {
    update = function(p, dt)
      if input.pressed(input.BTN1) then p.vy = -250 end
      if p.vy < 0 then return "airborne" end -- a returned name changes state
    end,
  },
  airborne = {
    enter = function(p, from) p.jumps = p.jumps + 1 end,
    update = function(p, dt)
      p.vy = p.vy + 600 * dt
      p.y = p.y + p.vy * dt
      if p.y >= 100 then return "grounded" end
    end,
    exit = function(p, to) p.y, p.vy = 100, 0 end,
  },
})

function Player.new()
  local p = setmetatable({ y = 100, vy = 0, jumps = 0 }, Player)
  machine:change(p, "grounded")
  return p
end

function Player:update(dt) machine:update(self, dt) end
function Player:bounce() -- a change from outside, too
  self.vy = -150
  machine:change(self, "airborne")
end

return Player
```

**Build the machine at the top level of a file**, as here, never in `_init` or `State`.
A save then rebuilds it with your edited states. The player in `State` still names its
state, so the edited `update` runs on the next frame. See
[Closures stored in `State` go stale](live-reload.md#closures-stored-in-state-go-stale).

- `machine:change(owner, name, ...)`: runs the old state's `exit(owner, to)`, stores the
  new name, then runs the new state's `enter(owner, from, ...)` with the extra arguments.
  `from` is `nil` the first time. Changing to the state the owner is in does nothing, so
  you can call it every frame.
- `machine:update(owner, ...)`: runs the state's `update` with the owner and the extra
  arguments, usually `dt`. If it returns a state's name, the owner changes to that state.
- `machine:draw(owner, ...)`: runs the state's `draw` in the same way, but ignores what it
  returns.
- `machine:current(owner)`: the name of the owner's state, or `nil` before its first
  change. Read it in place of the field.

`enter` can return a name too, so a state can pass on to another:
`return p.vx == 0 and "idle" or "walk"`. More than 16 changes in a row raise an error, so
states that keep passing on to each other don't hang the game.

**Two machines on one owner** need a field each. With `{ field = "move" }` as `opts`, the
state is in `owner.move`. So a player can have a `move` machine (idle, run, airborne) and a
`life` machine (alive, hurt, dying), and both get the player itself.

**Data for each state** goes in a table of your own, by name:
`ANIM_FOR[machine:current(p)]`. A state holds only `enter`, `exit`, `update` and `draw`, and
any other key raises an error, so a misspelled `udpate` is caught at once.

These raise an error at your line, naming the state:

- a name that doesn't exist, such as
  `no state named "jump" (have: airborne, grounded)`, also when a function returns it;
- `update` or `draw` before the owner's first `change`;
- a `change` of the same owner from inside an `exit`.

A save that renames the state an owner is in raises an error on the next frame: press F5
to start over.

[`examples/state_machine`](https://github.com/nekomata-engine/nekomata/tree/main/examples/state_machine)
runs a player on two machines, and
[`examples/scene_switching`](https://github.com/nekomata-engine/nekomata/tree/main/examples/scene_switching)
switches scenes with one.
