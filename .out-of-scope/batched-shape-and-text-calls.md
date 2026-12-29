# Batched shape and text calls

nekomata does not add batched variants of its shape and text drawing
calls. rlyrvra/usagi (`a81c349`) added thirteen of them: `gfx.rects`,
`gfx.rects_fill`, `gfx.rects_ex`, `gfx.circs`, `gfx.circs_fill`,
`gfx.circs_ex`, `gfx.lines`, `gfx.lines_ex`, `gfx.tris`, `gfx.tris_fill`,
`gfx.pxs` and `gfx.texts`. Each one takes a table of entry tables:

```lua
gfx.rects_fill({
  { 10, 10, 8, 8, gfx.COLOR_RED },
  { 30, 10, 8, 8, gfx.COLOR_BLUE, 0.5 },
})
```

## Why this is out of scope

These calls only save the Lua→Rust crossing. The Rust side still draws
each entry with its own raylib call, so the per-shape cost of drawing is
unchanged.

When batch 3 was designed (2026-12-08), a catmark profile showed that
most of the per-call cost was not the crossing. It was the Lua argument
validator every API call goes through. Fixing the validator makes every
plain `gfx.rect` and `gfx.print` cheaper with no new API. What would be
left for a batched shape call to save is the crossing alone, about
0.01 µs per call in that profile.

That gain doesn't justify thirteen more functions to document, type in
`meta/nekomata.lua` and keep in step with their plain forms. Building
each frame's entry tables also costs garbage, which would eat into the
gain.

`gfx.tri_batch` (ADR 0045) is not one of these calls: it isn't a faster
`gfx.tri_fill`. It puts textures on triangles and lets near ones hide far
ones, which no plain call does.

Bring this back only with a profile in which the crossing for shape or
text calls dominates a realistic game's frame.

## Prior requests

- #56: "Batch 3: re-implement rlyrvra batching and performance on the
  flat src/" (the rlyrvra port, ADR 0007)
