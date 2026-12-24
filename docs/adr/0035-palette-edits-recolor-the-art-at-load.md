# 35. Palette edits recolor the art at load

Date: 2026-12-21

## Status

Accepted. Amended for #467: palette slots are always opaque.

## Context

The palette tab only showed `palette.png` and copied a slot index. We
want to recolor slots, reorder them, add and delete them, and import a
palette from another program, all without leaving the engine.

Art is truecolor: a pixel of `sprites.png` belongs to a **palette slot**
only because its RGB matches that slot's color. Rewriting `palette.png`
alone would leave every sprite in its old colors and quietly break the
**cell edits**' remaps. A pixel-art engine should work the way Pico-8
and Picotron do instead: change a slot's color, and every pixel of that
slot changes with it. ADR 0033 already settled that no tool writes the
**source image**, so this has to happen without touching the pixels.

## Decision

**`palette.png` is the source palette, and no tool writes it.** It is
the set of colors the source image and **images** are painted in
(Pico-8's 16 without the file). Changes go in an **editor file**,
`palette/edits.lua`, holding the **palette edits**. It is owned by the
**palette editor**, is plain data, is rewritten whole when a gesture
ends, and has one undo history:

```lua
return {
  { from = 1 },                     -- source slot 1, unchanged, now slot 1
  { from = 9, color = "29adff" },   -- source slot 9, recolored, now slot 2
  { color = "ffffff" },             -- a slot with no source pixels
  -- source slots not listed are deleted
}
```

- **The whole palette, in order.** The file lists every slot of the
  **palette**, so reordering, inserting and deleting just edit the list.
  A project with no file uses the source palette as it is.
- **Applied once, at load.** When the **sprite sheet** and every image
  are composed, each source pixel is matched to its **source slot**,
  then drawn in the color that source slot has in the palette now. This
  happens before the cell edits, whose remaps name palette slots. It
  runs on every platform, through the VFS. `font.png` is a mask that is
  tinted when drawn, so it is left alone.
- **Off-palette pixels draw as painted.** A pixel that matches no source
  slot, or matches a deleted one, keeps its RGB and follows no recolor.
  It gives one warning per load, with palette edits or without them,
  and the palette editor marks it.
- **Moving slots rewrites the cell edits, not Lua.** Reordering or
  deleting slots renumbers the `remap` and `transparent` slots in
  `sprites/edits.lua` so they follow their colors. Slot numbers in game
  code are left alone, and the editor warns that they now name
  different colors. A move is refused while the cell edits file is open
  read-only.
- **An import maps by position.** Imported color *i* becomes the color
  of slot *i*. Extra colors add slots; a shorter palette deletes the
  slots past its end. Supported: `.hex`, GIMP `.gpl`, JASC `.pal`,
  Paint.NET `.txt`, and `.png` (its distinct colors, in reading order).
- **External art tools paint with the source palette.** The palette
  editor shows each slot's source color next to its current color. Art
  tools load `palette.png` as their palette directly (or use their
  built-in Pico-8 one when there's no file).
- **At most 256 slots.** A `palette.png` of more colors gives its first
  256 as the source palette, with a warning; the rest are in no slot.
  Two slots may share a color. A duplicate in the source palette warns
  at load, with palette edits or without them, and its pixels belong to
  the lower source slot.
- **Slots are always opaque** (#467). A `palette.png` pixel gives its
  slot an RGB; its alpha is ignored, with one warning naming the slots.
  A fully transparent pixel still takes up its slot, so the slots after
  it keep their numbers. **Alpha** belongs to a draw call.

## Considered options

- **Only rewrite `palette.png`.** It needs no compose step. Rejected:
  sprites keep their old colors and fall off the palette, so a recolor
  never reaches the art.
- **Rewrite `sprites.png` as well.** It is the true Pico-8 behavior
  with no new file. Rejected for the reasons in ADR 0033: it destroys
  pixels and fights the external editor that owns the PNG.
- **Indexed `sprites.png`, with pixel index = slot.** Recoloring is
  free. Rejected: every existing project paints in truecolor, and
  reordering would still need a renumbering layer.
- **Sparse edits (`{ [9] = "29adff" }` plus reorder and delete
  fields).** It matches the cell edits file's shape. Rejected: slot
  moves would turn into a second, harder-to-read language.
- **Draw off-palette pixels magenta, or snap them to the nearest
  slot.** Magenta is stricter and may follow once the tools make such
  pixels easy to fix. Snapping changes the art without saying so.
- **Translucent slots** (#467), applied when drawing by slot number, or
  to the art's pixels too. Rejected: it needs an alpha in the palette
  edits file and the palette editor, and rules for how a slot's alpha
  combines with a draw call's, a flash, `gfx.clear` and the art's own
  pixels. A draw call's alpha already draws a slot translucent.
- **Keep the source slot's alpha on a recolor** (#467). The smallest fix
  for a recolored slot turning opaque. Rejected: drawing calls, flashes
  and the art would still each treat a slot's alpha differently.
- **Export the source palette (`.gpl`, `.hex`) for art tools.**
  Dropped: `palette.png` already is that file, and art tools load
  palettes from PNGs.
