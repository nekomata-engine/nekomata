# Shaders for one area of the screen

nekomata has one shader slot. `gfx.shader_set` runs a shader over the
finished picture as it is drawn to the window. There is no call that
shades one rectangle, or only some draws, the way a `ShaderMaterial` on
a plane does in three.js:

```lua
-- A shaded rectangle, in draw order
gfx.shader_rect("backdrop", x, y, w, h, { u_time = t, u_pattern = 2 })

-- A shader around any draws
gfx.shader_begin("backdrop", { u_time = t })
gfx.rect_fill(x, y, w, h, gfx.COLOR_WHITE)
gfx.shader_end()
```

## Why this is out of scope

No game needs it. The one that asked, Mypong, wanted a plane of flowing
lines and dots under its Court. It shipped with an image of repeating
tiles, 8 frames per pattern, drawn with `gfx.img_sspr_ex` and a tint and
alpha that change as it plays. That also keeps the pattern in captures,
which leave the screen shader out.

The feature would cost more than one drawing call:

- Every shader is written twice, as `<name>.fs` for desktop and
  `<name>_es.fs` for the web and Android.
- The engine would keep several shaders loaded and live reload each one,
  where today it tracks only the active one.
- A shader outputs RGB, so it needs a way to read the **palette**, or its
  colors stop following the **palette edits**.
- Shading any draw also needs rules for nesting, for a missing
  `shader_end`, and for what the texture coordinates mean on a shape and
  on a sprite.

Bring this back when a game needs an effect that tiles, animation frames,
tints and the screen shader can't do. Start from the shaded rectangle: it
is the smaller addition, and shading any draw can still follow. #558
lists the questions to settle first.

## Prior requests

- #558: "Envision a shader for one area of the screen, like a three.js ShaderMaterial"
