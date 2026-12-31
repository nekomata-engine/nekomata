# 7. Join the rlyrvra/usagi fork by porting features into nekomata

Date: 2026-12-07

## Status

Accepted.

## Context

zeafy (GitHub `rlyrvra`) maintains a separate usagi fork,
[rlyrvra/usagi](https://github.com/rlyrvra/usagi), which branches from the
same upstream commit as nekomata (`FORK_POINT`, usagi #314). The two
maintainers decided to combine their work in nekomata. By then the forks had
diverged a long way. rlyrvra/usagi had merged upstream usagi up to about
v1.4.0-dev and added multiple images, sprite and primitive batching, touch
input, an Android export target, performance work, and an optional LuaJIT
build. It had also restructured `src/` into `core/`, `features/`, `session/`
and `cli/` behind a `lib.rs`, and it is licensed under the Unlicense.

## Decision

- **nekomata is the base.** We neither merge the two git histories nor
  adopt the rlyrvra tree. Features are ported one per PR through the normal
  `just ok` gate, in this order: upstream usagi changes, then batching and
  performance, images, touch, and finally Android.
- **Upstream usagi is a source to pick from, not a branch to track.** The
  first batch covers every upstream commit that rlyrvra/usagi contains,
  up to `44c0d3e` (2026-11-19), so zeafy's features port onto the same
  upstream base they were written against. Ported commits carry a
  `Ported-from: usagi <sha>` trailer and credit Brett Chalupa as
  co-author. `usagi` identifiers are renamed with no compatibility
  aliases, and `FORK_POINT` stays where it is.
- **Lua 5.5 only.** The optional LuaJIT build and the vendored LuaJIT
  source are not ported. Bringing them back would need its own ADR, backed
  by performance numbers.
- **The repo moves to the `nekomata-engine` GitHub organization**
  (`nekomata` is already taken by a user account), and zeafy joins as a
  collaborator. zeafy isn't expected to contribute steadily, so `main`
  requires a PR that passes CI (`ci ok`) but no approving review. Review is
  welcome but never blocks a merge.
- **zeafy agrees in writing**, on a GitHub issue, to license their ported
  contributions under `MIT OR Apache-2.0` (see ADR 0006). Upstream usagi
  is Unlicense, so it can be relicensed without asking.
- **The source layout is decided separately.** Features are ported into
  the current flat `src/` layout. Android needs a `lib.rs`/`cdylib`, so its
  port is when we decide the layout, with its own ADR.
- After the port, `rlyrvra/usagi` is archived with a pointer to nekomata.

## Considered Options

- **A git merge of the two histories**: rejected. Two independent large
  restructures (nekomata's rename, audio, pause and tools work; rlyrvra's
  `src/` overhaul) would have to be resolved in one unreviewable merge.
- **rlyrvra/usagi as the base**: rejected. nekomata already has the name,
  the licence decision, the release and changelog pipeline, and the audio
  work.

## Consequences

- **Already-shipped nekomata binaries keep working through GitHub's
  redirect.** They have `adamico/nekomata` built in, both as the template
  download address and as the `nekomata update` address. The redirect
  holds only as long as no new `adamico/nekomata` repository is ever
  created.
- **Ported APIs follow nekomata's conventions, not rlyrvra's.** Touch
  points are addressed from 1, not 0, and pausing on focus loss (`feat!`)
  defaults to on.

## Amendment, 2026-12-08 (before batch 2)

- **Correction.** `44c0d3e` is rlyrvra's rewritten copy of upstream
  usagi **`18e5237`** (2026-11-19), not an upstream sha. Batch 1 covered
  upstream up to `18e5237`.
- **Where upstream lives.** Upstream usagi develops on the **`next`**
  branch on Codeberg (codeberg.org/brettchalupa/usagi); GitHub is a
  mirror. Later upstream batches pick from Codeberg `next`.
- **Port order.** Images come before batching and performance. Images
  (`ac06e2a`) and the wasm performance commit (`e3ff1a5`) predate
  rlyrvra's `src/` restructure and port almost directly. Batching and the
  later performance work sit on the restructured tree, so they are
  re-implemented on the flat layout under their own spec, not ported.
  New order: upstream usagi changes, images, batching and performance,
  touch, Android.
- **No licence agreement needed.** rlyrvra/usagi is Unlicense, like
  upstream, so zeafy's code can be relicensed under `MIT OR Apache-2.0`
  without asking. The written-agreement step is dropped. zeafy's commits
  carry a `Ported-from: rlyrvra/usagi <sha>` trailer and credit zeafy as
  co-author.
- **loveify is removed, following upstream (`14219b0`).** nekomata no
  longer ships the `loveify` command, the Love shim, or its examples.

## Amendment, 2026-12-08 (LuaJIT measured)

_Replaced by ADR 0012: LuaJIT comes back as an opt-in Lua VM._

- **Measured.** On one machine (Ryzen AI 9 HX 370 / Radeon 890M, release
  builds, 60 Hz), the highest sprite count whose average frame time stays
  within budget is: nekomata with one `gfx.spr` per sprite (catmark) about
  35k; rlyrvra/usagi v2.2.6 on Lua 5.5 with batched drawing about 141k;
  the same with LuaJIT and FFI writes into the draw buffer about 570k.
  Batching is worth about 4x, and LuaJIT adds about another 4x, almost all
  of it from running the game's own Lua faster. Details are on #46.
- **Lua 5.5 stays the only Lua; slow loops move into Rust.** A JIT speeds
  up all Lua code by a constant factor, and every game pays the full cost:
  Lua 5.1 semantics (no integers, no `string.pack`), a second build
  flavor and a vendored JIT to maintain, and no gain on the web build.
  A game that runs short on logic almost always has one hot loop
  (particles, bullets, crowd movement, tile collision). A focused engine
  feature that runs that loop in Rust removes its Lua cost entirely,
  works on every target, and leaves the language alone. Batching applies
  the same idea to drawing, and 141k sprites on a 320×180 canvas is
  already beyond what a pixel-art game draws.
- **When to reconsider.** A benchmark ratio is not the trigger, because
  the remaining gap is the speed of Lua code, which only a JIT closes.
  When a real game misses its frame budget after batching and
  performance work (batch 3) has landed, the first answer is an engine
  feature that moves its hot loop into Rust. LuaJIT comes back only if
  such features demonstrably can't keep up.

## Amendment, 2026-12-08 (before batch 3)

- **Batch 3 starts from a profile, not from rlyrvra's commits.** At
  30,000 plain `gfx.spr` calls a frame, about 65% of the CPU time went to
  the Lua argument validator every API call passes through, against about
  5% for raylib and the GL driver. So batch 3 fixes the validator first:
  each binding gets a generated fixed-arity validator with the same error
  messages. A sprite batch API comes after it, and only if a profile taken
  after the fix still shows the Lua→Rust crossing as the cost and a
  prototype clears the bar below.
- **A performance change has to earn its place on Lua 5.5.** It ships
  only if it adds at least 10% more catmark sprites at p99 on native or
  web without regressing the other, measured twice by the method in
  `examples/catmark.lua`. Web counts as much as native.
- **Batched shape and text calls are rejected** (`gfx.rects`, `gfx.texts`
  and the rest). See `.out-of-scope/batched-shape-and-text-calls.md`.
- **rlyrvra's engine-owned vertex buffer and direct rlgl quad runs are
  deferred, not rejected.** Raylib's share of the frame is too small to
  justify them today. Look at them again when a profile shows raylib on
  top.
- **Re-implemented work credits its design source.** A commit that
  re-implements a rlyrvra design without copying its code carries a
  `Based-on: rlyrvra/usagi <sha>` trailer and credits zeafy as co-author.
  `Ported-from:` stays reserved for code that came across, so
  `git log --grep "Ported-from"` keeps meaning that.

## Amendment, 2026-12-08 (before batch 4)

Batch 4 re-implements touch input from rlyrvra `72271a1` and `2eba315`
(tracked on #66) with `Based-on:` trailers. Some of rlyrvra's behaviour
is wrong or can't exist in nekomata, and some was changed on purpose:

- **A touch point keeps its index until it lifts.** On the web, raylib
  shifts the remaining fingers down a slot when one lifts, so rlyrvra's
  held, pressed and released edges land on the wrong finger. The engine
  follows each finger by raylib's id and gives it the lowest free 1-based
  index. Because indices can have gaps, there is no `touch_count()`:
  games loop `for i = 1, input.MAX_TOUCHES`. `MAX_TOUCHES` is 8, raylib's
  limit in our build, not rlyrvra's 10.
- **A lifted finger still reports where it lifted** on the frame
  `input.touch_released(i)` is true. rlyrvra returns `nil` there.
- **No `START` action.** nekomata has seven actions, so rlyrvra's
  BTN4–6 have nothing to map to, and pausing belongs to the engine. The
  touch overlay gets a built-in pause button that games can't read.
- **The touch overlay** is a `_config()` list of actions
  (`touch_buttons`, per ADR 0008). It stays hidden until the first real
  touch, which is rlyrvra's later `"detect"` policy. Later, Android and
  browsers whose main pointer is a finger show it from the first frame:
  hidden, it kept the controls from the players who need them. The engine draws default buttons in a fixed layout in
  window pixels, and an image named `touch_<ACTION>` replaces one. A
  finger that lands on a button belongs to the overlay: it isn't a raw
  touch point or a mouse press. Overlay buttons drive the pause menu and
  aren't remappable. `touch_scale`, `touch_opacity` and custom positions
  are left out until a game needs them.
- **Kept as in rlyrvra:** a web tap still counts as a mouse press,
  `touch-action: none` in the web shell, and the pause-exit input
  swallow covers touch. Native desktop reports no touch points, and
  there is no mouse-as-touch emulation. Taps shorter than one frame are
  missed.

## Amendment, 2026-12-10 (after the port)

- **The port is complete.** Upstream usagi, images, batching and
  performance, touch and Android have all landed in nekomata.
- **rlyrvra/usagi is not archived.** zeafy keeps developing it as an
  experimental fork, starting with the GPU compute surface and GPU batch
  draw image binding in v2.3.0. It is a lab beside nekomata, not a fork
  waiting to be retired. This replaces the "archived with a pointer to
  nekomata" line above.
- **nekomata stays small.** Small means the Lua API surface and the
  feature scope, not the size of the code. Internal fixes and refactors
  are unaffected.
- **Experiments in rlyrvra/usagi are out of scope by default.** nekomata
  doesn't port them or design rival versions of them. One comes in only
  through the bar in the LuaJIT amendment: a real game misses its frame
  budget, a focused engine feature fixes its hot loop, and the feature
  works on desktop, web and Android alike. GPU compute fails that last
  test today, because the web build runs on WebGL2, which has no compute
  shaders.
- **Anything that does come across** keeps the `Ported-from:` and
  `Based-on:` trailers and credits zeafy as co-author.

## Amendment, 2026-12-11 (batch 6)

Batch 6 (#99) settles what was still missing after batches 1–5,
comparing nekomata against rlyrvra/usagi `09dd428` (v2.3.0) and
upstream usagi Codeberg `next` `c8ac32a`. Each item falls into one of
three groups:

1. Upstream usagi items that batch 1 missed. The port plan covered
   them, so the experiments default doesn't apply, but nekomata staying
   small still does.
2. Gaps that nekomata has itself, which rlyrvra happens to fix. These
   are judged as nekomata changes, not as ports.
3. Everything else from rlyrvra. It is out of scope by default (see
   the amendment above) unless it fixes a problem nekomata has today.

**Comes in:**

- **`util.ease.*`** (upstream v1.3.1): sine, circ and expo, each in, out
  and in_out. Ported as is.
- **Letter spacing** (upstream v1.3.3), with a different signature from
  upstream. `spacing` becomes a required last argument of `gfx.text_ex`
  (`feat!`). `gfx.text` doesn't take it. Spacing is in font pixels and
  grows with `scale`, and negative values tighten. `neko.measure_text`
  gains optional `scale` and `spacing` arguments so it matches what is
  drawn. A per-font spacing was rejected, because a title and the HUD
  need different spacing in the same font.
- **Frame cap.** `max_fps` is a `_config()` field: a positive integer,
  defaulting to 60, honoured on every platform. It replaces the
  desktop-only 60, so Android no longer runs at the panel's rate. The
  web build reaches the cap by skipping `requestAnimationFrame`
  callbacks, which judders a little where the refresh rate isn't a
  multiple of the cap. There is no uncapped value, because it would
  bring back the phone battery cost.
- **`pc=` and `fault=` on Android crash lines** (rlyrvra v2.2.3). A
  player without adb still gets an `error.txt` that locates the crash.
- **Dropping ASYNCIFY on web.** This comes in only if our miniaudio
  build turns out not to compile the AudioWorklet sleep that
  `.cargo/config.toml` cites. It is a nekomata change, separate from
  rlyrvra's threaded image decode. *Checked:* the sleep sits behind
  `MA_USE_AUDIO_WORKLETS`, which needs `MA_ENABLE_AUDIO_WORKLETS`, and
  neither raylib nor sola-raylib defines it. The linked wasm imports no
  `emscripten_sleep`, so the flag is dropped. That supersedes the
  ASYNCIFY constraint in ADR 0002.
- **The classic controller layout** (rlyrvra's BTN4–BTN6, widened). It
  has its own ADR, 0011.

**Stays out**, each with an `.out-of-scope/` entry:

- **GPU compute.** It fails the "works on desktop, web and Android"
  test, because WebGL2 has no compute shaders.
- **Per-draw palette remap** (`spr_swapped` and the other `_swapped`
  draws).
- **Presentation modes** (`screen_fit`, `pixel_perfect = auto`).
- **Sprite-rect batches and the draw buffer** (`sspr_batch`,
  `img_sspr_batch`, `gfx.buffer`). This revisits #57's exclusion of the
  draw buffer: v2.2.4 made it work on Lua 5.5, but there are no
  Lua 5.5 numbers to clear the 10% bar.
- **Decoding web images on pthreads.** It needs SharedArrayBuffer
  hosting headers.
