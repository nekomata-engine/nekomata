# Animation

The `anim` table plays sprite animations. An **animation** is a list of **animation
frames**, each a sprite shown for some milliseconds. A frame can also have an **animation
event**, a name your game gets when the frame starts, for example to play a footstep.

```lua
local WALK = {
  mode = "loop", -- "loop" starts over; "once" stays on its last frame
  frames = {
    { spr = 1, ms = 125, event = "step" },
    { spr = 2, ms = 125 },
  },
}

function _init()
  State = { t = 0 }
end

function _update(dt)
  State.t = State.t + dt
end

function _draw()
  gfx.clear(gfx.COLOR_DARK_BLUE)
  gfx.spr(anim.frame(WALK, State.t), 60, 60)
end
```

There are two ways to play one. `anim.frame` and `anim.events` keep nothing: you give them
the time. An [animation player](#animation-files-and-the-animation-player) keeps its own
time, and is the easier way for a character with several animations.

An animation's `spr` is an index as in `gfx.spr`, and `ms` is a whole number, 1 or more. A
mistake in the table raises an error that says where it is. Animations are only for
`sprites.png`. To animate an **image**, draw one part of it after another with
`gfx.img_sspr_ex`, as
[`examples/images`](https://github.com/nekomata-engine/nekomata/tree/main/examples/images)
does.

## Frames and events

- `anim.frame(a, t)`: the sprite index to show after `t` seconds. A `loop` animation starts
  over, and works for a negative `t` too. A `once` animation stays on its last frame. An
  animation with no frames gives `nil`.
- `anim.events(a, t0, t1)`: the list of events of the frames that start from `t0` up to, but
  not including, `t1`, in order. Pass the last frame's time as `t0` and this one's as `t1`
  to get each event once, even when a frame is shorter than a game frame. A `loop`
  animation gives the events of every round in that time, and a `once` animation only those
  of its one round. With no events, the list is empty.

Many sprites can share one animation. Give each its own offset, so that they don't move all
at once:

```lua
gfx.spr(anim.frame(TORCH, State.t + torch.phase), torch.x, torch.y)
```

**Add up `dt` for the time**, and don't use `neko.elapsed`. That is real time, so the
animation would go on during slow motion, hitstop and the pause menu.

If a file of your game is called `anim` and you write `local anim = require("anim")`, that
file can't use the engine's `anim` table.

## Animation files and the animation player

An **animation file** is a Lua file in the `animations/` folder with the animations of one
character or object, by name. The [animation editor](art-editors.md#animation-editor)
writes it, and `nekomata export` includes it:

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

A character plays it with an **animation player**:

```lua
local Anims = require("animations.hero")
local STEP = require("instruments.step") -- an instrument that plays sfx/step.wav

function _init()
  State = { anim = anim.player(Anims), x = 60 }
end

function _update(dt)
  local moving = input.held(input.RIGHT)
  if moving then State.x = State.x + 40 * dt end

  State.anim:play(moving and "walk" or "idle")
  for _, e in ipairs(State.anim:update(dt)) do
    if e == "step" then synth.sfx(STEP) end
  end
end

function _draw()
  gfx.clear(gfx.COLOR_DARK_BLUE)
  gfx.spr(State.anim:spr(), State.x, 60)
end
```

- `anim.player(set)`: makes a player for `set`, a table of animations by name. Nothing plays
  until you call `play`.
- `p:play(name, restart?)`: plays an animation from its first frame. If it is playing
  already, nothing happens, so you can call this every frame. Pass `true` as `restart` to
  start it over. The next `update` gives the first frame's event. A name that isn't in `set`
  raises an error that lists the names.
- `p:update(dt)`: moves the time on by `dt * p.speed`, and returns the list of events since
  the last call, each once per round. After a change of animation you don't get events of
  the old one. Pass the `dt` of `_update`.
- `p:spr()`: the sprite index to show now, or `nil` before the first `play`.
- `p:done(name?)`: `true` once a `once` animation has ended. It is never `true` for a `loop`.
- `p:playing(name?)`: `true` from `play` until a `once` animation ends. A `loop` never ends,
  and neither does an animation with a `speed` of 0. It is `false` before the first `play`.

  With a `name`, `done` and `playing` are `true` only if that is the current animation. So
  `not p:playing("bonk")` lets a bonk finish before anything else plays. A name that isn't
  in `set` raises the same error as in `play`.
- `p.speed`: how fast the time passes, `1` by default. Change it with the character's speed
  to make a walk faster, or set it to 0 to stop on a frame.
- `p.name`: the name of the current animation, `nil` before the first `play`.
- `p.t`: the seconds since it started.

Keep the player in `State`. It survives live reload, and when you save the animation file,
the running game shows the change without a reset.

## Limits

`anim.events` and `p:update` raise an error when one call covers more than 10,000 rounds of a
`loop` animation with events. Even a round of 1 ms allows 10 seconds, so a game doesn't
reach this with its `dt`.
