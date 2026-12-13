# 15. Animations are data files with layered playback

Date: 2026-12-13

## Status

Accepted.

## Context

Games animate sprites by hand today. A typical game keeps
`{ fps = 8, 249, 250 }` constants in its code and picks a frame with
`math.floor(neko.elapsed * fps)`. We want an **animation editor** in the
**tools window** that writes animations for the game, following
ADR 0013: the editor writes plain-data modules the game `require`s, the
engine owns the concept first, and the preview must play exactly as the
game does.

Two things had to be decided: what an animation is as data, and how a
game plays one.

## Decision

**Animation files.** Each file under `animations/` holds one character's
or object's named **animations**. It is plain data, owned by the editor
and rewritten whole on save:

```lua
return {
  walk = {
    mode = "loop",                                -- "loop" | "once"
    frames = {
      { spr = 249, ms = 125, event = "step" },
      { spr = 250, ms = 125 },
    },
  },
}
```

- **Duration in ms per animation frame**, as Aseprite exports it. A
  held frame costs one entry rather than duplicates, and timing doesn't
  depend on the **frame cap**.
- **Two modes, `loop` and `once`.** Reversing is an editor button that
  flips the frame list, and ping-pong is the frames duplicated in
  reverse, so neither is a mode yet.
- **Lua, not JSON.** Read through the existing restricted loader
  (ADR 0014), like patch and pattern files. A game `require`s it, so the
  LSP flags `Anims.wlak` and completes animation names.
- **One sprite index per animation frame**, with an optional
  **animation event** name. No per-frame offset, flip, or multi-cell
  frames yet; the table shape lets those be added without breaking
  files.

**Playback in two layers**, on a new `anim` engine table available on
every platform:

```lua
anim.frame(a, t)                  --> sprite index
anim.events(a, t0, t1)            --> { "step", ... }

local p = anim.player(Anims)      -- Anims = require("animations.player")
p:play("walk")                    -- no-op if already playing
p:play("attack", true)            -- restart
for _, e in ipairs(p:update(dt)) do  -- events crossed by this update
  if e == "step" then ... end
end
gfx.spr(p:spr(), x, y)
if p:done() then ... end
p.speed = 1.5
```

1. A **pure core**: the frame at time `t`, and the animation events
   crossed between `t0` and `t1`. These functions keep no state. The editor's preview and scrubbing run on them, so the
   preview and the game can't disagree.
2. A thin **animation player** in runtime Lua, built on the core. It keeps its own
   clock, advanced by the `dt` it is given. It stores only plain fields
   (the animation's name, `t`, speed) and looks animations up by name on
   every call, so it survives live reload and picks up a re-saved
   animation file without an F5. Playing the animation already running
   does nothing unless a restart is asked for. Its update returns the
   list of animation events crossed, the same list `anim.events` gives
   for the range the update advanced over, so an event crossed twice in
   one update appears twice and the game sees every crossing. A list and
   not callbacks: closures held in `State` would keep stale code across
   live reload. A list and not a stored "fired" flag: a flag would need
   the player to remember the last update's events, and would fold an
   event crossed twice into one.

Neither layer defaults `t` to `neko.elapsed`. That is wall-clock time,
so animations driven by it ignore slow-mo, hitstop, and the pause menu.

## Considered options

- **Keep the `{ fps = N, idx, ... }` shape.** Terse, and games already
  write it. Rejected because an editor removes the cost of a richer
  format, and a fixed frame rate can't hold one frame longer than
  another.
- **Stateless only.** Pure and cheap, and best for crowds (one shared
  cycle, offset by a phase per instance). But every game rebuilds the
  same clock: a start time for one-shots, a previous `t` for events
  (missed or doubled when a switch forgets to reset it), and its own
  `dt` sum to respect slow-mo. With `neko.elapsed` as the easy default,
  most would get slow-mo wrong without noticing.
- **Stateful only.** Covers the common game cases, but gives the editor
  nothing pure to scrub or preview with, makes tests drive call
  sequences, and forces an object per instance even when hundreds of
  sprites share one cycle.
- **JSON files under `data/`, read with `neko.read_json`.** Anything
  valid round-trips, so no read-only fallback for hand edits. Rejected:
  it loses LSP checking of animation names, splits editor-owned files
  across two conventions, and serves outside writers nobody needs yet.
- **Import Aseprite's JSON export.** Rejected as the primary path: it
  ties authoring to one external tool and its export settings, and it
  still needs this format and playback to land in.

## Consequences

- Crowds and background loops use the core directly with a per-instance
  phase; characters use the player.
- No public duration function: the player's `done()` answers "has the
  one-shot finished?", the only use found.
- New modes (ping-pong, reverse, repeat counts) and new animation-frame
  fields, such as offset or flip, go into the engine
  first, each with its own ADR, and the editor follows (ADR 0013).
- Live reload safety depends on the player never caching an animation
  table. Tests should cover re-saving an animation file while it plays.
