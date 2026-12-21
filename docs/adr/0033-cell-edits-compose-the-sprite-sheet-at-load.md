# 33. Cell edits compose the sprite sheet at load

Date: 2026-12-21

## Status

Accepted. Amended by ADR 0035: the palette editor also rewrites
`sprites/edits.lua`, renumbering its slots when slots move, and the
palette edits apply before the cell edits.

## Context

The tilepicker only shows `sprites.png` and copies a `spr` index or an
`sspr` rect. We want it to flip, rotate, recolor and clear single cells
without leaving the engine, following ADR 0013: the tools window writes
plain data the engine owns.

## Decision

**`sprites.png` is the source image, and no tool writes it.** Edits go
in an **editor file**, `sprites/edits.lua`. This file holds the **cell
edits** and is owned by the tab, now the **sheet editor**; the
**palette editor** (ADR 0035) also rewrites it, when slots move, so its
slot numbers follow their colors. It is plain
data, rewritten whole when a gesture ends, with one undo history:

```lua
return {
  -- keyed by cell position "col,row", 0-based, not by sprite index
  ["3,0"] = { flip_x = true, turns = 1, remap = { [9] = 3 } },
  ["0,1"] = { flip_y = true, transparent = { 1 } },
  ["5,2"] = { empty = true },
}
```

- **Sparse.** Only edited cells are listed. A project with no file, or
  a cell missing from it, shows the source pixels.
- **Keyed by cell position, not sprite index.** An edit belongs to the
  art. If the source image is widened, the edit stays on its art, and
  its sprite index changes the same way `spr(n)` in game code does.
- **A cell edit only changes its own cell.** It holds: flip H and V,
  quarter turns (cells are square), **palette slot** remaps (`remap`:
  pixels that are slot A become slot B) and transparent slots
  (`transparent`), or `empty`. The order is fixed: recolor, then flip,
  then turn clockwise. Pixels
  that match no palette color are left alone. There is no color math
  (invert, hue): it leaves the palette.
- **Applied once, at load.** The art compose (`art.rs`) makes the
  **sprite sheet** texture from the source image, the **palette edits**
  (ADR 0035) and then the cell edits, on every platform, through the
  VFS. `spr`, `spr_batch`, `sspr`, `gfx.get_spr_px`, the
  window and exported icons, the animation editor and the sheet editor
  all read the composed sheet. Only the sheet editor and the palette
  editor (which renumbers them and previews a cell with them) know that
  cell edits exist; the sheet editor can also show the source image, to
  compare. A change to `sprites.png`, the edits file, `palette.png` or
  `palette/edits.lua` re-composes the sheet on live reload.
- **The sheet editor never drops what it can't read.** A file that
  isn't plain data, or has an entry the reader skips, opens read-only.
- **A cell edit outside the source image draws nothing** and gives one
  warning per load. Shrinking the art never fails a load.
- **Clear and reset are different.** Clear stores `empty`. Reset
  removes the cell edit, so the source pixels come back.

## Considered options

- **Write the edits into `sprites.png`.** No new file and no compose
  step. Rejected: the tool would fight the external editor that owns
  the PNG, every edit would destroy pixels, and a live reload of a
  half-written PNG is already a case `sheet_reload.rs` has to retry.
- **Apply the edits at draw time.** `spr(n)` would look up the edit and
  flip or recolor as it draws. Rejected: every drawing path would need
  the lookup, and `sspr` would read different pixels from `spr`.
- **Swap cells and add cells past the source image.** With an edit
  file, a sprite index could point at any source cell, and adding cells
  would grow the sheet. Dropped for now: swapping silently changes
  what every `spr(n)` and **animation frame** shows. The key shape
  leaves room for a `from` field if these are wanted later.
- **Key by sprite index.** It matches `spr(n)`. Rejected: widening the
  source image would move every edit onto other art.
- **`sprites.lua` at the project root.** Rejected to keep the root
  uncluttered; `sprites/` leaves room for more sheet data.
