# Effects

The `effect` table gives hits and explosions more weight: it freezes the game for a
moment, shakes the screen, flashes a color or slows time down. One call starts an effect,
and it ends by itself.

```lua
function _update(dt)
  if input.pressed(input.BTN1) then
    effect.hitstop(0.06)               -- freeze for 60 ms
    effect.screen_shake(0.3, 4)        -- shake for 0.3 s, up to 4 pixels
    effect.flash(0.1, gfx.COLOR_WHITE) -- a white flash that fades in 100 ms
    effect.slow_mo(1.5, 0.3)           -- 1.5 s at 30% speed
  end
end

function _draw()
  gfx.clear(gfx.COLOR_DARK_BLUE)
  gfx.circ_fill(160, 90, 20, gfx.COLOR_ORANGE)
  gfx.text("Press J", 4, 4, gfx.COLOR_WHITE)
end
```

You can call them from `_init`, `_update` and `_draw`. All times are in seconds.

- `effect.hitstop(time)`: doesn't call `_update` for `time` seconds. `_draw` still runs, so
  the picture stays.
- `effect.screen_shake(time, intensity)`: shakes the picture. `intensity` is how far it
  moves at most, in game pixels: try 2 to 6. It gets weaker until it ends. The last color
  you gave `gfx.clear` fills the edges. What Nekomata shows over the game, such as the
  error overlay, doesn't shake.
- `effect.flash(time, color)`: covers everything `_draw` drew with a color, which fades
  from opaque to transparent. Try white for hits and red for damage.
- `effect.slow_mo(time, scale)`: multiplies the `dt` that `_update` gets by `scale`. `0.5` is
  half speed and `2` is double speed. `0` stops time, but `_update` still runs: to freeze
  the game, use `effect.hitstop`. `time` is real time, so the slow motion itself doesn't
  make it last longer.
- `effect.stop()`: ends every effect that is running, for example when you change scenes.
  A [reset](live-reload.md#reset) does this too.

## Calling an effect again

You can call an effect that is still running. The longer time counts, and the last
`intensity`, `color` or `scale`. After `effect.screen_shake(0.1, 2)` and
`effect.screen_shake(0.5, 4)`, the screen shakes for 0.5 s with intensity 4.

## Effects and the pause menu

While the pause menu is open, the effects wait: their time doesn't pass, and the picture
doesn't shake.

[`examples/effect.lua`](https://github.com/nekomata-engine/nekomata/blob/main/examples/effect.lua)
has a key for each effect and one for all of them together.
