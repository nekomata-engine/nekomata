# Animation

Plays **animations**: named lists of **animation frames**, each a sprite index
held for a number of milliseconds, with an optional **animation event** name
(ADR 0015). Animations index the sprite sheet only: to animate an **image**
strip, step its source rect yourself with `gfx.img_sspr_ex`, as
`examples/images` does. An animation is a plain table:

```lua
local WALK = {
  mode = "loop", -- "loop" wraps forever; "once" holds its last frame
  frames = {
    { spr = 249, ms = 125, event = "step" },
    { spr = 250, ms = 125 },
  },
}
```

- `anim.frame(a, t)` — the sprite index showing at `t` seconds. A `loop`
  animation wraps, negative `t` included; a `once` animation holds its last
  frame from its end onward. An animation with no frames gives `nil`.
- `anim.events(a, t0, t1)` — the list of animation events whose frames start in
  the half-open range `[t0, t1)`, in time order. A `loop` animation reports
  every cycle the range spans; a `once` animation only its first pass. Passing
  the previous game frame's `t` as `t0` and this one's as `t1` reports each event
  once, even for frames shorter than a game frame. An animation with no events
  returns `{}` over any range. A range spanning more than 10 000 cycles of a
  `loop` animation with events raises an error instead of building a list that
  long: even a 1 ms cycle allows a 10 s range, far beyond any frame's `dt`.

Both functions keep no state, so a crowd of props can share one animation, each
offset by its own phase:

```lua
gfx.spr(anim.frame(TORCH, State.t + torch.phase), torch.x, torch.y)
```

Drive `t` with your own clock summed from `dt` (`State.t += dt`), not
`neko.elapsed`: `neko.elapsed` is wall-clock time, so animations driven by it
keep running through slow-mo, hitstop and the pause menu. A game module named
`anim` (`local anim = require("anim")`) shadows the engine table in that file.

## Animation files and the animation player

An **animation file** is a module under the project's `animations/` folder
holding one character's or object's animations by name. It is plain data
(the [animation editor](art-editors.md#animation-editor) writes it), and `nekomata export`
bundles it like any other module:

```lua
-- animations/hero.lua
return {
  idle = { mode = "loop", frames = { { spr = 1, ms = 500 }, { spr = 2, ms = 500 } } },
  walk = {
    mode = "loop",
    frames = {
      { spr = 3, ms = 125, event = "step" },
      { spr = 4, ms = 125 },
    },
  },
}
```

A character plays it through an **animation player**, which keeps its own
clock:

```lua
local Anims = require("animations.hero")
local STEP = require("instruments.step") -- plays sfx/step.wav

function _init()
  State = { anim = anim.player(Anims), x = 60 }
end

function _update(dt)
  State.anim:play(moving and "walk" or "idle") -- no-op if already playing
  for _, e in ipairs(State.anim:update(dt)) do
    if e == "step" then synth.sfx(STEP) end
  end
end

function _draw()
  gfx.spr(State.anim:spr(), State.x, 60)
end
```

- `anim.player(set)` — a player over `set`, a table of animations by name.
  Nothing plays until the first `play`; until then `spr()` is `nil`.
- `p:play(name, restart?)` — plays `name`. Playing the animation already
  playing does nothing unless `restart` is true, so calling it every frame is
  fine. A new name or a restart starts from the first frame, and the next
  `update` reports that frame's event. An unknown name raises an error listing
  the names `set` has.
- `p:update(dt)` — advances the clock by `dt * p.speed` and returns the list of
  animation events crossed. Each event is reported once per pass, even when its
  frame is shorter than a game frame, and switching animations never reports
  events from the one you left. It raises the `anim.events` error if one update
  spans more than 10 000 cycles of a `loop` with events.
- `p:spr()` — the sprite index showing now.
- `p:done(name?)` — true once a `once` animation has reached its end (it holds
  its last frame). Always false for a `loop`. Given `name`, true only when
  `name` is the current animation (`p.name`): `p:done("attack")` is
  `p.name == "attack" and p:done()`.
- `p:playing(name?)` — true from a `play` until a `once` animation reaches its
  end, and false before the first `play`; a `loop` plays on, and `speed = 0`
  does not end it. Given `name`, true only when `name` is the current
  animation, so `not p:playing("bonk")` lets a bonk finish before anything else
  plays. Both raise the `play` error for a name `set` doesn't have.
- `p.speed` — clock multiplier, default 1. Set it from the character's velocity
  to speed a walk cycle up, or to 0 to freeze it.

Pass the game's `dt`, not `neko.elapsed`, for the reason [above](#animation). Keep
the player in `State`: it
stores only its set, the animation name, `t` and `speed`, and looks the
animation up by name on every call, so it survives live reload, and a re-saved
animation file changes what it shows without F5.
