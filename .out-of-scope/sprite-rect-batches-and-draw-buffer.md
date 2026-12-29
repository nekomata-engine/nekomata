# Sprite-rect batches and the draw buffer

nekomata's batched drawing is `gfx.spr_batch` and `gfx.spr_batch_ex`:
one sheet sprite at its own size, placed at many positions. It does not
add rlyrvra/usagi's wider batches or its draw buffer:

- `gfx.sspr_batch` and `gfx.img_sspr_batch` (v1.6.0) batch any source
  rectangle, stretched to a destination size, from the sheet or a named
  image.
- `gfx.buffer`, `buf:put`, `buf:pack` and `gfx.sspr_batch_buf` (v2.2.4)
  write positions into an engine-owned float buffer, then draw from it.

## Why this is out of scope

ADR 0007 requires a performance change to earn its place on Lua 5.5: at
least 10% more catmark sprites at p99 on native or web, without
regressing the other.

- **The rect batches** extend a batch API that already covers the common
  case. #57 kept them "only when asked for", and no game has asked.
- **The draw buffer** was excluded in #57 along with LuaJIT's FFI. v2.2.4
  made it work on Lua 5.5, but rlyrvra publishes no Lua 5.5 numbers for
  it. Without a measurement it can't clear the bar, and it adds a new
  kind of object to the API.

`gfx.tri_batch` (ADR 0045) also takes a flat table, but it isn't a faster form
of an existing call: textured triangles with depth can't be drawn without it.
Its prototype measured an engine-owned buffer against plain tables, and tables
were fast enough.

Bring the rect batches back when a game asks for them. Bring the draw
buffer back with a catmark run on Lua 5.5 that clears the 10% bar.

## Prior requests

- #57: "Spec: batch 3 — batching and performance"
- #99: "Batch 6: close the remaining gaps with rlyrvra/usagi"
