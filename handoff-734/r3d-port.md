# What stands between R3D and OpenGL ES 3 / WebGL 2 (for #736)

From step 1 (#735). R3D is in `vendor/r3d` on branch `claude/3d-prototype`, `master` at `bb4a759`, and its files are
unchanged: `git diff 59c4b5c7 -- vendor/r3d` will list all that the port changes. Paths below are in `vendor/r3d`.

What each claim rests on:
- **Shaders: tried.** Every shader the scene uses was compiled by Mesa on an ES 3.2 context, as `#version 300 es`.
  Not by ANGLE, a browser or a phone, and not linked with data or drawn.
- **GL calls: read only.** Nothing of R3D has run on ES yet. The list comes from a search, so expect to find more.

## The shaders the scene needs

Only 11 programs: cubemapProceduralSky, irradianceSh, cubemapPrefilter, depth, geometry, lighting, ambient, compose,
skybox, output, fxaa. The goal scene needs no more. SMAA, SSAO, SSR, SSGI, TAA, bloom, fog, forward and the rest weren't
tried. R3D compiles a program at its first use, so the others can stay out.

All 11 compile on ES 3 after these changes, which `sed` and a few lines of Perl did:

| Change | Where |
|---|---|
| `#version 300 es`, and `precision highp` for float, int and every sampler type used | the header: `src/modules/r3d_shader.c` and `proto3d/build.rs` |
| No `noperspective`, no `#extension` in the middle of a file | all screen shaders |
| Bones: `sampler1D` becomes `sampler2D`, read with `ivec2(i, 0)` | `shaders/scene/scene.vert:84-128` |
| Lights: `samplerBuffer` and `usamplerBuffer` become 2D, read with `ivec2(i % W, i / W)` | `shaders/include/ubo/cluster.glsl` |
| `samplerCubeArray` becomes `samplerCube` (enough for one sky, not for reflection probes) | `shaders/include/lib/ibl.glsl:53`, `ambient.frag` |
| No `gl_ClipDistance` | `shaders/scene/scene.vert:297` |

`scene.vert:297` clips what touches a lamp, such as its bulb, out of that lamp's shadow. Without it a bulb's mesh can
darken the room: leave bulbs out of shadows, or `discard` in the depth fragment shader.

## The GL calls, by file

Must change for this scene:

| File | What ES 3.0 / WebGL 2 lacks | A way |
|---|---|---|
| all `.c` files with `glad.h` | desktop GL's loader | `GLES3/gl3.h`, one header that picks |
| `src/r3d_skeleton.c:94`, `src/r3d_animation_player.c:65,259` | `GL_TEXTURE_1D` (bones, RGBA32F) | a 2D texture one pixel high |
| `src/common/r3d_gl.c:95-134`, `src/modules/r3d_cluster.c:549-553` | buffer textures (lights, RGBA32F, RG32UI, R16UI) | 2D textures filled with `glTexSubImage2D`; or the goal's lamp count in a uniform block |
| `src/modules/r3d_ibl.c:46,92-101,165,280,387`, `r3d_framebuffer.c:85,119` | cube map arrays (sky's reflections) | one cube map |
| `src/modules/r3d_geometry.c:454-455` | `glDrawElements(Instanced)BaseVertex` | add the offset to a mesh's indices when it's uploaded. All meshes share one vertex buffer |
| `src/modules/r3d_framebuffer.c:93` | (ES 3.0 only) `glGetTexLevelParameteriv` | keep the format beside the texture |
| `src/modules/r3d_framebuffer.c:182` | `glDrawBuffer(GL_NONE)` | `glDrawBuffers(1, {GL_NONE})` |
| `src/modules/r3d_pipeline.c:193,311` | `GL_DEPTH_CLAMP` (sun's shadow: casters before the near plane) | clamp `gl_Position.z` in `scene.vert`, or a deeper near plane |
| `src/modules/r3d_pipeline.c:76-84,194,314` | `GL_POLYGON_OFFSET_LINE/POINT`, `GL_CLIP_DISTANCE0` | leave out |
| `src/modules/r3d_pipeline.c:111` | `glColorMaski` | `glColorMask`, if the scene's passes mask all targets alike |
| `src/modules/r3d_pipeline.c` | `glDepthRange` takes doubles | `glDepthRangef` |
| `src/modules/r3d_viewport.c:73-74` | `GL_RG16` normals | RG16F, RG8 or RGB10A2; try the banding |
| `src/r3d_draw.c:303-316` | clears 8 colour targets at once; ES 3.0 promises 4 | clear in two goes |
| `src/common/r3d_image.c:594,973` | texture swizzle (`GL_TEXTURE_SWIZZLE_RGBA`; WebGL 2 has none at all) | expand grey images to RGBA |
| `src/modules/r3d_worker.c` | threads: R3D doesn't start with 0 of them | run the jobs in place on the web |

The biggest question is the **geometry pass**: it writes 6 colour targets (7 with motion): albedo, normal, geometry
normal, ORM, depth, radiance. ES 3.0 and WebGL 2 promise only 4. Ask `GL_MAX_DRAW_BUFFERS` and
`GL_MAX_COLOR_ATTACHMENTS` in the browser and on the S23 first: many have 8, which would put this off but not
answer it for every player. To fit in 4: drop the geometry normal, and read depth from the depth texture.
Six targets are also a lot of memory traffic for a phone's tiled GPU. R3D's forward path is the other way out, and
it wasn't tried on ES.

Needs an extension:
- `EXT_color_buffer_float` (or half float on ES 3.0) to draw into RGBA16F, R16F, RG16F and R11G11B10F: light, depth, sky
  maps. On the web it has to be switched on by a call. Lights are added up by blending in RGBA16F, which it allows.
- Anisotropic filtering (`r3d_image.c:585`) is optional already.

Fine as they are, by reading: uniform blocks, instancing, `glMapBufferRange` (not on WebGL 2, and only used for instance
buffers), 2D array shadow maps in D16 with comparison, RGB10A2, D24S8, RGBA32F read without filtering.

Only for effects the scene doesn't use, so leave them out: `r3d_temporal.c` (1D framebuffers, TAA), `r3d_draw.c:3031`
(debug view), GL timers in `r3d_gl.c`, `textureGather` in SMAA and FSR, BC-compressed images.

## nekomata's side

- The scene is ready to reuse. Every key in `proto3d/game/main.lua` goes through the `ACTIONS` table: lay touch buttons
  over it. `os.getenv` isn't there on the web; the `PROTO3D_*` settings use it.
- All R3D calls are in `proto3d/src/shim.c`. `proto3d/build.rs` builds R3D with the `cc` crate and makes its
  shader headers itself, with no CMake or Python. It picks tinycthread on anything but Linux.
- The sun's shadow page is 2048 on desktop and 1024 elsewhere (`src/proto3d.rs`).
- Vsync can't be switched on the web. Away from desktop, R changes only the render target's size.
- raylib must run on ES 3 first: that's #738, see `toolchains.md`.
- After the scene, put nekomata's blend mode and depth back (`src/session.rs`, `begin_rt_blend` and
  `start_frame`). Without the blend, half-clear 2D shapes go dark.
- 1 MB of the 2.4 MB R3D adds is one lookup table (`BRDF_LUT_512`, RG16F). A 128 pixel one would do for the web.
- The level is 30,319 vertices and 1.8 MB, the fox 24 bones.

## Order to try

1. Print the limits and extensions in Chromium and on the S23. They decide the geometry pass.
2. Header, draw calls, framebuffers, bones: one unlit model on screen.
3. Lights' data, sun, its shadow. Then lamps, sky, FXAA.
