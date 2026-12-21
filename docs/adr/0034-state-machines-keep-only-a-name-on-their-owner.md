# 34. State machines keep only a name on their owner

Date: 2026-12-21

## Status

Accepted.

## Context

Games keep hand-writing the same **state machine**: a table of states by
name, a field holding the current one, and a `change_state` that calls
`enter`. `examples/scene_switching` does it for scenes, and a player's
grounded/airborne/dying states do it for movement. Each copy re-solves the
same details (changing to the current state, a missing callback, an
unknown name), and each gets some of them wrong.

The Lua libraries LÖVE games use take one of three shapes: a scene stack
(hump.gamestate, roomy), a self-contained machine object (batteries'
`state_machine`), or a declared event table with guards (kyleconroy's
`lua-state-machine`). The self-contained object is the closest fit, but it
breaks **live reload**: its states are tables of closures built per object,
the object lives in `State`, and closures stored in `State` keep their old
code after a save (ADR 0012). Editing a state would need an F5.

## Decision

`util.state_machine(states, opts)`, pure Lua in `runtime/util.lua`, splits
the machine in two:

- **The definition** is built once, in module code, from a table of states
  by name. Saving the file rebuilds it, and the methods that call it are
  merged into the surviving module table, so the edited states run on the
  next frame.
- **The instance** is one string on the owner: the name of the state it is
  in, in `owner.state`, or in another field named by `opts.field`. An owner
  that runs two machines (movement, health) names a field for each. Game
  code reads the name with `machine:current(owner)`, never by spelling the
  field.

`machine:change(owner, name, ...)`, `machine:update(owner, ...)` and
`machine:draw(owner, ...)` pass the owner first to the state's optional
`enter(owner, from, ...)`, `exit(owner, to)`, `update(owner, ...)` and
`draw(owner, ...)`. A change runs `exit`, then sets the name, then runs
`enter`. Changing to the current state does nothing.

`update` and `enter` may return a state name to change to. A returned
`enter` name changes again, up to 16 times in a row, so a cycle of enters
raises instead of hanging.

Every mistake raises at the game's line, naming the state:

- an unknown name, including one a reload renamed;
- a returned value that isn't a state name;
- `update` or `draw` on an owner that has no state yet;
- `change` called from inside an `exit`;
- a state-table key that isn't one of the four callbacks.

### Rejected alternatives

- **A self-contained machine object** (batteries). It goes stale on live
  reload, as above, and builds a states table of closures for each object.
- **Passing the states on every call**, `m:update(STATES, dt)`. It is just
  as reload-proof but noisier at every call site, and it does nothing a
  module-level definition doesn't already do.
- **A fixed `state` field.** A second machine on the same owner would have
  to run on a sub-table, and then its callbacks get the sub-table instead
  of the owner, or need a back-reference cycle in `State`.
- **Passing an unknown returned value back to the caller**, so a state can
  report "done". A typo in a state name would then read as "done".
- **A scene stack, or an event table with guards and async changes.** Both
  are heavier than what the games in `examples/` need. A stack can be added
  later if one does.

## Consequences

- A machine must be built in module code. One built in `_init` or stored in
  `State` goes stale like any closure there, and the manual says so.
- Renaming a state, or the field, while the game runs raises on the next
  frame. Pressing F5 starts over.
- An owner's state is a plain string, so `neko.dump` shows it and a save
  can store it.
- States hold behaviour only. Data per state (the animation to play) goes
  in a separate table keyed by state name.
