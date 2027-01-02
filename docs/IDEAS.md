# Ideas

Features relevant for a basic 2D game engine (arcade, action, simple RPG, raycaster, racing).
It can also draw low-poly 3D: the engine draws a **Triangle batch**, and Lua does the maths (ADR 0045).
Terms follow `GLOSSARY.md`.

## Rust engine features

Performance-critical or engine-level systems implemented in Rust:

**Rendering:**
- **Camera**: `gfx.camera(x, y)` offsets every `gfx` draw (except `gfx.clear`) by a whole-pixel world position; reset at the start of each `_draw`, `gfx.camera()` resets mid-frame for the HUD. No zoom or rotation. Add a scrolling example and `camera` in the Pico-8 shim (low-hanging) (#145)
- render-target snapshot of the previous frame (enables crossfade/slide transitions; a plain fade needs nothing new)

**Particles:**
- particle system (emitters defined in Lua, simulated in Rust, drawn through the **Sprite batch**)

**Tool authoring:**
- optional schema check for **Data files** read via `neko.read_json` (fails in **Dev mode**, like song parse errors)

**Audio:**
- **MML** notation for a phrase's steps in `song.compile`

---

## Lua API/helpers

Organizational helpers and game-logic utilities implemented in Lua (`runtime/util.lua`, mirrored in `meta/nekomata.lua`):

**Low-hanging fruit:**
- countdown timers with callbacks (dt accumulation + fire once) (#140)
- reusable cooldown timers (reset + check expired) (#140)
- frame sequencer (frame list + fps + loop + state tracking); refit the `images` example to use it (#141)
- grid / vstack / hstack layout (fixed columns/rows with spacing and alignment, returns rects) (#143)
- camera follow (target + deadzone + smoothing + clamp to level bounds; float position, feeds `gfx.camera`) (#145)
- fade transition in the `scene_switching` example (`gfx.rect_ex` alpha + `util.ease`) (#144)

**UI:**
- immediate-mode widgets (button, slider, checkbox) built on `input.mouse_*`, laid out by the layout helpers

**Collision:**
- spatial hash (grid buckets + query by rect) for broad-phase

**Entity management:**
- parent/child hierarchy helpers (arbitrary depth)
  - transform propagation (position + rotation + scale inheritance)
  - auto-destroy children with parent
  - calls optional `on_spawn` / `on_destroy` on the entity table
  - z-index for global sort, tree order within hierarchy

**Tool authoring:**
- Lua-scripted tools (game devs build custom editors using engine API)
- export helpers (validate + write to schema-compliant JSON)

---

## Already covered

Ideas from earlier drafts that the engine already provides:

- Multiple sprite sheets → **Images** (`gfx.img`, `gfx.img_sspr`, `gfx.img_sspr_ex`)
- Pause/resume → **Pause menu**, **Focus pause**, **Background pause**, `effect.hitstop` / `effect.slow_mo`
- Asset loading → **VFS** (`vfs.rs`, `assets.rs`)
- Sequencer → **Song** (`song.compile`, **Phrases**, **Step strings**)
- JSON parsing → `neko.read_json` / `neko.to_json`
- High-volume sprite rendering → **Sprite batch** (`gfx.spr_batch`, `examples/catmark.lua`)
- Textured 3D triangles with correct perspective, near ones hiding far ones → **Triangle batch** (`gfx.tri_batch`, `examples/cube`)
- Scene switching → `examples/scene_switching` (a Lua pattern, not an engine concept)

---

## Out of scope for "basic"

Not needed for shipping complete games in target genres:

- Full flexbox layout (grid/stack covers most cases)
- Built-in rigid body physics, or a native physics dependency like Box2D (must build for web and Android; `examples/mouse_physics` shows the Lua approach)
- ECS/archetypes for Lua entities (performance not needed at target scale)
- Entity pooling (Lua GC is fine at target scale)
- Animation state machines (hand-coded logic is clearer)
- Per-frame sprite metadata (hitboxes, anchors)
- Runtime texture packing (use build-time tools)
- Runtime asset unloading (games load everything up front)
- Native Rust plugins for the **Tools window** (Lua-scripted tools cover it)
- More 3D than triangles: lights, shadows, skeletons, model files (OBJ, glTF), smoothed textures, a scene tree, 3D physics, a 3D view in the **Tools window**
- Pub/sub event system (direct calls clearer for small games)
