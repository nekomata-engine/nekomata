**Step 1 works: R3D draws inside nekomata, in the same frame as 2D, and links with our raylib fork.** Nothing found so far rules it out. Still open: how fast it is on a real graphics card. I had none, so that needs your laptop.

## Try it, Andrea

Unzip `nekomata-3d-prototype-linux.zip` and run:

- `./goal-1080p.sh`: the goal scene at 1920x1080, vsync off. **The number to report is the frame time at the top right.** 16.7 ms or less is 60 FPS.
- `./goal-720p.sh`: the same at 1280x720.
- `./play.sh`: the scene of this ticket.

Look at the last line of the text first: it must name your graphics card. If it says `llvmpipe`, the processor draws and the time means nothing. On a laptop with two cards, `prime-run ./goal-1080p.sh` or `DRI_PRIME=1 ./goal-1080p.sh` picks the second.

Useful keys: **G** goal scene, **M** 10 more foxes, **L** lamps' shadows, **U** sun's shadows, **A** smooth edges, **R** resolution, **V** vsync. `README.txt` has the rest. It needs OpenGL 3.3 and glibc 2.35 (Ubuntu 22.04 or newer).

## The criteria

**The scene looks right.** Yes: `scene.png` and `goal-1080p.png`. The fox is animated, the sun and the four lamps cast shadows.

**2D and `gfx.tri_batch` before and after the scene.** Both are right (`2d-around-3d-no-sky.png`, `2d-around-3d-sky.png`, `2d-around-goal-scene.png`).
- After the scene: none of the 19,461 opaque 2D pixels I compared with a frame without 3D differ.
- Before the scene: 2D shows through where the scene is empty. With a sky, the sky covers it.
- nekomata has to put its blend mode back after the scene. Without that, half-clear shapes go dark. It also resets its depth buffer; leaving that out changed nothing in this picture.

**A model loads from bytes.** Yes, `.glb` files, from the project folder and from an exported game.

**Models and collisions with no window.** Yes. A capsule falls onto the 50,000-triangle level and stops on the floor, and stops at a wall. One sweep against the whole level takes about 11 ms, because R3D tests every triangle. A game needs us to split the level up first.

**Size and time.**

| | Without R3D | With R3D |
|---|---|---|
| Binary | 19.3 MB | 21.7 MB |
| Binary, stripped and compressed | 6.5 MB | 7.5 MB |
| Start to first frame, 2D only | 145 ms | 122 ms (no real difference: the runs overlap) |
| Start to first frame, this scene | | 506 ms |
| Start to first frame, goal scene | | 794 ms |
| Frame, 2D only | 7.5 ms | 8.0 ms (one run each, within the noise) |

1 MB of the added size is one lookup table, which can be smaller. The start times are medians of 5 runs with the driver's shader cache filled. The first start ever took about 2 s, most of it compiling shaders.

All times here are from a **software driver** (Mesa llvmpipe, on a shared 4-core machine that was busy). They say nothing about a graphics card:

| Software driver | This scene | Goal scene | Goal scene, lamps without shadows |
|---|---|---|---|
| 1280x720 | 135 ms | 306 ms | 294 ms |
| 1920x1080 | 569 ms | 753 ms | 502 ms |

They were taken before I moved the lamps and the camera a little.

**What a contributor needs.** Nothing new: R3D builds with the C compiler alone. Its own build uses CMake and Python, and the prototype's `build.rs` does that work in Rust. raylib still needs CMake and libclang, as it does today. I built it from a fresh clone with an empty cargo cache and Python blocked: it builds and runs, about 6 minutes on 2 cores.

**The 50,000-triangle level.** Press **G**, or start one of the `goal` scripts. It's 50,000 triangles exactly, and the text shows the total drawn.

## What's in it

- R3D `master` at `bb4a7597f20a0d46784b8833241778ccb0f6fe3d`, without Assimp: its glTF reader (cgltf) is enough. Its files are unchanged. That's two commits after the one the spec names.
- The fox is [Fox.glb](https://github.com/KhronosGroup/glTF-Sample-Assets/tree/main/Models/Fox) from Khronos' sample assets: model by PixelMannen (CC0), rigging and animation by tomkranis (CC BY 4.0), conversion by AsoboStudio and scurest (CC BY 4.0). The level is ours, CC0.
- Branch `claude/3d-prototype`, never to be merged. Without `--features proto3d` it builds the engine as it is.

## Not checked

A real graphics card, Windows, macOS, the LuaJIT build, real sound, and starting the scripts with a double click. I skipped the tests and `just ok`, as this is throwaway.

## For step 2

The 11 shaders the scene uses compile on OpenGL ES 3 with small edits, in Mesa only. The biggest open question is R3D's geometry pass: it writes 6 colour targets at once, and ES 3 and WebGL 2 promise only 4.
