# Shaders

A shader is a small program, written in GLSL, that changes the finished picture on the
graphics card. Use one for a CRT screen, a vignette, or to change all the colors.

This one takes the color out of the picture and brings it back. It needs two files besides
`main.lua`, because [platforms use two versions of GLSL](#shader-files):

```lua
function _init()
  gfx.shader_set("gray")
end

function _draw()
  gfx.shader_uniform("u_amount", 0.5 + 0.5 * math.sin(neko.elapsed))
  gfx.clear(gfx.COLOR_DARK_BLUE)
  gfx.circ_fill(160, 90, 40, gfx.COLOR_ORANGE)
end
```

`shaders/gray.fs`:

```glsl
#version 330

in vec2 fragTexCoord;
uniform sampler2D texture0;
uniform float u_amount;
out vec4 finalColor;

void main() {
  vec3 color = texture(texture0, fragTexCoord).rgb;
  float gray = dot(color, vec3(0.299, 0.587, 0.114));
  finalColor = vec4(mix(color, vec3(gray), u_amount), 1.0);
}
```

`shaders/gray_es.fs`:

```glsl
#version 100

precision mediump float;

varying vec2 fragTexCoord;
uniform sampler2D texture0;
uniform float u_amount;

void main() {
  vec3 color = texture2D(texture0, fragTexCoord).rgb;
  float gray = dot(color, vec3(0.299, 0.587, 0.114));
  gl_FragColor = vec4(mix(color, vec3(gray), u_amount), 1.0);
}
```

Both functions work in every callback:

- `gfx.shader_set(name)`: runs the shader `shaders/<name>.fs` over the picture, with
  `shaders/<name>.vs` too if there is one. `nil` turns it off. Call it once and not every
  frame, because each call loads the files again. When there is no such file, the terminal
  shows an error and no shader runs.
- `gfx.shader_uniform(name, value)`: gives the shader a value, which it reads as a
  `uniform`. A number becomes a `float`, and a table of 2, 3 or 4 numbers a `vec2`, `vec3`
  or `vec4`. Any other value raises an error. A value stays until you set another one, so
  call this every frame only for what changes. A name the shader doesn't have does
  nothing. With no shader on, the value is lost, and a new shader starts without the old
  one's values.

[`examples/shader`](https://github.com/nekomata-engine/nekomata/tree/main/examples/shader) has a
CRT effect and one with the Game Boy's colors, each for all platforms.

## Shader files

| File | Used on | Its GLSL |
| --- | --- | --- |
| `shaders/<name>.fs` | Windows, macOS and Linux | `#version 330`: `in` and `out`, `texture(...)`, and an `out vec4` such as `finalColor` for the result |
| `shaders/<name>_es.fs` | the web, Android and Linux on ARM (Raspberry Pi) | `#version 100`, which WebGL 2 and OpenGL ES 3 still read: `precision mediump float;`, `varying`, `texture2D(...)`, and `gl_FragColor` for the result |

On the web, a `#version 100` shader can't use extensions such as
`GL_OES_standard_derivatives` (`dFdx`, `dFdy`, `fwidth`). Write one that needs them as
`#version 300 es`, which has them built in.

Write both if your game goes to the web, Android or a Raspberry Pi. When a platform's file is
missing, the engine tries the other one, but the graphics card may refuse it because of its
GLSL version. The game then runs without a shader. The same goes for `.vs` files.

Three inputs are there on every platform: `texture0` is the picture, `fragTexCoord` the
place in it, and `fragColor` the color it is drawn with, which is white.

`nekomata export` includes every `.fs` and `.vs` file in `shaders/`.

## Changing a shader while the game runs

In `nekomata dev`, saving the active shader's `.fs` or `.vs` file loads it again and keeps the
uniforms. If it doesn't compile, the terminal shows the error, and the last version that
worked stays on.

## Screenshots don't show the shader

The shader runs on the picture at the window's size, so a CRT's lines are smooth.
Screenshots (F8 or Cmd/Ctrl + F) and GIFs (F9 or Cmd/Ctrl + G) are saved at the game's size,
320×180 by default, from before the shader. To record it, use your system's screenshot or
recording tool on the window.

## Learning more

- [raylib's shader demo](https://www.raylib.com/examples/shaders/loader.html?name=shaders_postprocessing)
- [Its source](https://github.com/raysan5/raylib/blob/master/examples/shaders/shaders_postprocessing.c)
