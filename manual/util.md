# Helpers (`util`)

Drop-in math and geometry helpers. Pure Lua, no engine state, available as a
global `util` table.

Functions taking shaped tables (vectors `{x, y}`, rects `{x, y, w, h}`, circles
`{x, y, r}`) check their args and raise an error pointing at _your_ call site
when a field is missing, so a typo like `util.rect_overlap({x=0, y=0, w=10})`
fails with `util.rect_overlap: arg 1 table missing or non-numeric field 'h'`
instead of a confusing nil-arithmetic explosion deep inside the helper.

**Scalar math:**

- `util.clamp(v, lo, hi)` — clamps `v` into `[lo, hi]`.
- `util.sign(v)` — returns `-1`, `0`, or `1`. Lua doesn't have this built-in.
- `util.round(v)` — half-up rounding to nearest integer. Pixel-snap world
  positions on draw to keep sprites crisp.
- `util.approach(current, target, max_delta)` — moves `current` toward `target`
  by at most `max_delta`. Pass a delta scaled by `dt` for frame-rate
  independence (`util.approach(p.vx, target, accel * dt)`).
- `util.lerp(a, b, t)` — linear interpolation; `t = 0` → `a`, `t = 1` → `b`,
  values outside `[0, 1]` extrapolate.
- `util.wrap(v, lo, hi)` — wraps `v` into `[lo, hi)`. Cycle-safe for negatives.
- `util.flash(t, hz)` — boolean from time, toggles `hz` times per second.
- `util.remap(v, start_a, end_a, start_b, end_b)` — maps `v` from
  `[start_a, end_a]` to `[start_b, end_b]`.

**Vectors:**

- `util.vec_normalize({x, y})` — returns a new unit-length vector. Zero in →
  zero out (no divide-by-zero).
- `util.vec_dist(a, b)` — distance between two `{x, y}` points.
- `util.vec_dist_sq(a, b)` — squared distance, for "is X closer than Y?" hot
  loops where you don't want the sqrt. Compare against `r * r`.
- `util.vec_from_angle(angle, len?)` — vector at `angle` (radians) with
  magnitude `len` (default 1). Pair with `math.atan(dy, dx)` to convert any
  direction into a velocity.

**Geometry overlap:**

- `util.point_in_rect(p, r)` — point-in-rect hit test. Half-open `[x, x+w)` on
  each axis: top/left edges are inside, bottom/right edges are outside.
- `util.point_in_circ(p, c)` — point-in-circle hit test. Boundary is outside
  (matches `circ_overlap` convention).
- `util.rect_overlap(a, b)` — AABB overlap. Edge-adjacent rects don't overlap.
- `util.circ_overlap(a, b)` — circle-vs-circle. Tangent circles don't overlap.
- `util.circ_rect_overlap(c, r)` — circle-vs-rect via closest-point method.

**Layout:**

Pure arithmetic over rects for menus, panels and HUDs: each helper returns a
list of new `{x, y, w, h}` tables and draws nothing. Hit-test the results with
`util.point_in_rect`; `examples/mouse_ui` lays out its widgets this way.

```lua
local panel = { x = 8, y = 8, w = 120, h = 100 }
local rows = util.vstack(panel, { 16, 60 }, { gap = 6 })      -- button row, swatches
local buttons = util.hstack(rows[1], { 57, 57 }, { gap = 6 }) -- two buttons
local swatches = util.grid(rows[2], 4, 3, { gap = 2 })        -- 12 cells
```

- `util.grid(bounds, cols, rows, opts?)` splits `bounds` into `cols × rows`
  cells, returned row-major: cell `(col, row)` is at index
  `(row - 1) * cols + col`. `opts.gap` spaces both axes; `gap_x` and `gap_y`
  override it per axis. The cells fill `bounds` exactly: space that doesn't
  divide evenly goes one pixel at a time, so cells differ by at most a pixel.
  Gaps that leave the cells no room raise an error.
- `util.vstack(bounds, sizes, opts?)` stacks items top to bottom,
  `opts.gap` apart; `util.hstack` stacks them left to right. Each entry of
  `sizes` is a `{w, h}` table, or a bare number: its length along the stack,
  filling `bounds` across it (a full-width row in a `vstack`, a full-height
  column in an `hstack`). Sizes must be `0` or more.
- `opts.align` places each item across the stack and `opts.justify` places the
  whole stack along `bounds`, each `"start"` (default), `"center"` or `"end"`.
  Centring rounds down, so whole-pixel input gives whole-pixel rects. A stack
  longer than `bounds` overflows it.
- Full flexbox (growing, shrinking, wrapping) is out of scope: nest stacks
  and grids instead.
- A bad argument raises an error at your call site, such as
  `util.grid: cols must be a whole number above 0, got 0`.

**Camera follow:**

`util.camera_follow{...}` returns a **Camera follow**: a plain table that moves
a camera position toward a target, for passing to `gfx.camera`. Keep it in
`State`, so it survives live reload, and advance it in `_update`, whose `dt`
slows with `effect.slow_mo` and stops during hitstop and the pause menu:

```lua
function _init()
  State = { player = { x = 40, y = 40 } }
  State.cam = util.camera_follow{
    deadzone_w = 48, deadzone_h = 32, -- pixels the player moves freely in
    half_life = 0.15,                 -- seconds to close half the gap
    bounds = { x = 0, y = 0, w = LEVEL_W, h = LEVEL_H },
  }
  State.cam:snap(State.player.x, State.player.y) -- start on the player
end

function _update(dt)
  -- ... move the player ...
  State.cam:update(State.player.x, State.player.y, dt)
end

function _draw()
  gfx.camera(State.cam.x, State.cam.y)
  -- ... world, then gfx.camera() and the HUD ...
end
```

- Every option is optional. `deadzone_w, deadzone_h` default to `0` (always
  centre on the target); `half_life` of `0` or `nil` means no smoothing;
  without `bounds` the view goes anywhere; `w, h` default to `neko.GAME_W,
  neko.GAME_H`.
- `cf:update(tx, ty, dt)` holds still while the target is inside a
  `deadzone_w × deadzone_h` deadzone centred on the screen, otherwise heads for the nearest position
  that puts it back inside. With `half_life`, it closes half the gap every
  `half_life` seconds, the same at any frame rate. The result is clamped to
  `bounds`.
- `cf:snap(tx, ty)` centres on the target at once, ignoring the deadzone and
  smoothing but not the bounds. Use it on spawn and teleport.
- On an axis where the level is smaller than the screen, the level is centred
  on screen and the view doesn't move on that axis.
- `cf.x, cf.y` stay floats; `gfx.camera` rounds them to whole pixels. The
  options are plain fields too: assign `cf.bounds` on a room change and the
  next `update` or `snap` uses it.
- With smoothing, the camera trails its target by a fraction of a pixel that
  changes every frame, so rounding the target and the camera separately makes
  the target flicker by a pixel on screen. Draw the followed object at its
  whole-pixel distance from the camera instead:
  ```lua
  local cx, cy = util.round(cf.x), util.round(cf.y)
  gfx.camera(cx, cy)
  -- ...the world...
  gfx.spr(PLAYER, cx + util.round(p.x - cf.x), cy + util.round(p.y - cf.y))
  ```
- `half_life` and `dt` must be `0` or more, and `w, h` above `0`.
- A bad option or argument raises an error at your call site, such as
  `util.camera_follow: half_life must be a number, got string` or
  `util.camera_follow:update: dt must be 0 or more, got -0.1`.

**Timers and cooldowns:**

`util.timer(duration)` returns a **Timer**: a countdown of `duration` seconds,
already running, whose `update` returns `true` on the one call where it runs
out. `util.cooldown(duration)` returns a **Cooldown**: ready until you `reset`
it, then ready again `duration` seconds later. Both are plain tables: keep them
in `State`, so they survive live reload, and advance them in `_update` with its
`dt`, so they slow with `effect.slow_mo` and stop during hitstop and the pause
menu.

```lua
function _init()
  State = {
    spawn = util.timer(2),      -- next wave in 2 s
    gun = util.cooldown(0.25),  -- at most 4 shots a second
  }
end

function _update(dt)
  if State.spawn:update(dt) then
    spawn_wave()
    State.spawn:reset()         -- and again 2 s later
  end

  State.gun:update(dt)
  if input.held(input.BTN1) and State.gun:ready() then
    shoot()
    State.gun:reset()
  end
end
```

- Neither stores a callback: a function kept in `State` would keep running
  its old code after a live reload. `update` reports what happened and your
  code acts on it, as an animation player's `update` returns its events.
- A `dt` past the end isn't carried over: a timer fires once and a cooldown's
  next `reset` is a full one. Steps that add up to the duration (ten steps of
  `0.1` for `1`) fire on the last one despite float rounding.
- `t:reset(duration)` and `cd:reset(duration)` set a new duration before
  starting over; with no argument they reuse the last one.
- `t.left` and `cd.left` are the seconds left, for drawing a bar or a flash
  (`util.flash(cd.left, 8)`); `duration` is the full length.
- `duration` and `dt` must be `0` or more. A bad argument raises an error at
  your call site, such as `util.timer: duration must be 0 or more, got -1`.

**Fixed steps:**

`_update` runs once per rendered frame, so a game that runs one frame of its
rules in each `_update` plays faster or slower with the display.
`util.stepper(rate)` returns a **Stepper**, which tells such a game how many
steps to run in each `_update` to keep `rate` steps a second. Use one when your
rules are counted in frames ("2.5 pixels a frame", "a charge takes 60 frames"),
as in most Pico-8 games, or when you want exact, repeatable steps. A game that
multiplies its speeds by `dt` doesn't need one.

```lua
function _init()
  State = { clock = util.stepper(60), x = 0, y = 100, vy = 0, jump = false }
end

-- One frame of the rules.
local function step()
  if input.held(input.RIGHT) then State.x = State.x + 2.5 end
  if State.jump then
    State.vy = -4
    State.jump = false
  end
  State.vy = State.vy + 0.25
  State.y = math.min(State.y + State.vy, 100)  -- the ground is at 100
end

function _update(dt)
  if input.pressed(input.BTN1) then State.jump = true end
  for _ = 1, State.clock:update(dt) do step() end
end
```

Keep each press until a step has used it, as `State.jump` does above. Input
is read once per rendered frame, but that frame can run no step, or several. A
step that reads `input.pressed` itself misses a press when its frame runs no
step, and sees it twice when its frame runs two. The same goes for
`input.released`. `input.held` is safe to read in a step.

- `s:update(dt)` returns `0` or more whole steps and carries the time left over
  to the next call, so the game runs at the same speed on any display. On a
  60 Hz display at 60 steps a second, frames run one step each even though their
  times vary slightly. A display that isn't exactly 60 Hz, such as 59.94 Hz,
  runs one step more or less now and then to stay on time.
- There is no limit on the steps in one call. The engine caps `dt` at 0.1 s, so
  after a stall a game at 60 steps a second runs at most 6 or 7 at once.
- Like a timer, a stepper is a plain table: keep it in `State`, so it survives
  live reload. It slows with `effect.slow_mo` and stops during hitstop and the
  pause menu.
- `rate` must be a finite number above `0`, and `dt` a number of `0` or more. A
  bad argument raises an error at your call site, such as
  `util.stepper: rate must be above 0, got 0`.

Drawing between two steps is optional. Where a display shows more frames
than the game runs steps, things move only on some of them. To smooth that out,
keep where a thing was before the last step and draw it part of the way to where
it is now. `s.progress` says how far the time is into the next step, from `0` up
to but not including `1`:

```lua
-- at the start of step():
State.last_x = State.x

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  local x = util.lerp(State.last_x, State.x, State.clock.progress)
  gfx.spr(1, util.round(x), util.round(State.y))
end
```

This shows the game up to one step late. Set `last_x` in `_init` too, and
whenever something jumps to a new place, or it is drawn sliding there. `max_fps`
is `60` unless you raise it in [`_config`](game-loop.md#_config), so a game that wants
smoother drawing on a faster display must do that too.

**State machines:**

`util.state_machine(states)` returns a **state machine** (ADR 0034): a table of
**states** by name that every object running it shares. Each object, its
*owner*, keeps only the name of the state it's in, in `owner.state`. A state is
a table of optional callbacks, each given the owner first:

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

- **Build the machine in module code**, as above, never in `_init` or `State`.
  A save rebuilds it with the edited states; the player in `State` still
  names its state, so the edited `update` runs on the next frame (see
  [Closures stored in `State` go stale](live-reload.md#closures-stored-in-state-go-stale)).
- `machine:change(owner, name, ...)` runs the old state's `exit(owner, to)`,
  sets the owner's field, then runs the new state's `enter(owner, from, ...)`
  with the extra arguments. `from` is `nil` on the owner's first change.
  Changing to the state the owner is in does nothing, so a change on every
  frame is safe.
- `machine:update(owner, ...)` and `machine:draw(owner, ...)` run the state's
  `update` and `draw` with the owner and every extra argument, usually `dt`.
  A state name `update` returns changes state; so does one `enter` returns,
  which lets a state pick another on entry (`return p.vx == 0 and "idle" or
  "walk"`). More than 16 changes in a row raise, so a cycle of `enter`s shows
  an error instead of hanging.
- `machine:current(owner)` is the owner's state name, or `nil` before its first
  change. Read it instead of spelling the field.
- `util.state_machine(states, { field = "move" })` keeps the state in
  `owner.move`. Give two machines on one owner different fields, and each gets
  the owner itself: a `move` machine (idle, run, airborne) and a `life` machine
  (alive, hurt, dying) on the same player.
- A state holds behaviour only: a key other than `enter`, `exit`, `update` or
  `draw` raises, so a misspelled `udpate` is caught at once. Put data per state
  in a table of your own keyed by name (`ANIM_FOR[machine:current(p)]`).
- Mistakes raise at your call site, naming the state: an unknown name (`no
  state named "jump" (have: airborne, grounded)`), a returned value that isn't
  one, `update` or `draw` before the owner's first `change`, and a `change` of
  the same owner from inside an `exit`. A save that renames the state an owner
  is in raises on the next frame; press F5 to start over.
- [`examples/state_machine/`](https://github.com/nekomata-engine/nekomata/tree/main/examples/state_machine)
  runs a player on two machines;
  [`examples/scene_switching/`](https://github.com/nekomata-engine/nekomata/tree/main/examples/scene_switching)
  switches scenes with one.
