# Coming from Pico-8

You can write a Nekomata game with many of Pico-8's functions. The
[`pico8` example](https://github.com/nekomata-engine/nekomata/tree/main/examples/pico8)
has a file `pico8.lua` with them. Copy it into your project and load it with
`require "pico8"`:

```lua
require "pico8"

function _init()
  State = { p = { x = 50, y = 80, spd = 60 } }
end

function _update(dt)
  -- check for input
  if btn(0) then State.p.x = State.p.x - State.p.spd * dt end
  if btn(1) then State.p.x = State.p.x + State.p.spd * dt end
end

function _draw()
  cls(1)
  -- draw a sprite from sprites.png
  spr(0, State.p.x, State.p.y)
end
```

It is not a full copy of Pico-8. The comment at the top of `pico8.lua` lists the
functions it has and what is missing, such as `map`, `pal`, `sfx` and `music`.

## What is different in Nekomata

The functions of `pico8.lua` take Pico-8's numbers. Nekomata's own functions differ:

| | Pico-8 | Nekomata |
| --- | --- | --- |
| Colors | from `0`: red is `8` | from `1`: red is `9`, or `gfx.COLOR_RED` |
| Sprites | from `0`, 8x8 pixels | from `1`, 16x16 pixels unless [`sprite_size`](game-loop.md#_config) says otherwise |
| Screen | 128x128 | 320x180 unless [`game_width` and `game_height`](game-loop.md#_config) say otherwise |
| Rectangles | two corners | a corner, a width and a height |
| Camera | stays until you change it | starts over [each frame](graphics.md) |
| Angles | turns, and `sin` is upside down | radians, with Lua's `math.sin` and `math.cos` |

- The keys are other ones too: **W**, **A**, **S** and **D** move, and **J** and **K**
  are the two buttons. See [Input](input.md).
- `+=` and the like work, with [the same limits](game-loop.md#compound-assignment-operators).

## Games that count in frames

Most Pico-8 games count in frames. Nekomata's `_update` runs once per frame, and
how many frames there are in a second depends on the player's computer. Run the rules
of such a game in fixed steps with [`util.stepper`](util.md), and it plays at the same speed everywhere.
