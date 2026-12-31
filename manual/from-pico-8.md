# Coming from Pico-8

Check out
[`./examples/pico8`](https://github.com/nekomata-engine/nekomata/tree/main/examples/pico8)
to see how you can drop in a `pico8.lua`, `require "pico8"`, and have a lot of
the same functions as Pico-8.

The Pico-8 shim allows you to write code like in Pico-8:

```lua
-- check for input
if btn(0) then
  State.p.x = State.p.x - State.p.spd * dt
end

-- draw a sprite from sprites.png
spr(0, 20, 30)
```

If your game counts in frames, as most Pico-8 games do, run its rules in
fixed steps with [`util.stepper`](util.md), so it plays at the same speed on any display.
