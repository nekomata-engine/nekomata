# Palettes

## Custom palettes (`palette.png`)

Put a `palette.png` at your project root to override the engine's default Pico-8
palette. Pixels are read in **row-major** order (left-to-right, top-to-bottom):

- **Any rectangular shape.** A 16x1 strip, 16x2 grid (32 colors), or 4x4 (16
  colors) all work. Color count = `width × height`. Multi-row is fine for
  organizing larger palettes.
- **Each pixel = one slot.** Use lospec.com's "1px cells" export rather than the
  larger cell-block versions (where each color is a 16x16 block of duplicates).
- **Slot indices are 1-based.** The top-left pixel is slot 1. The `gfx.COLOR_*`
  constants are `1..16` slot indices into the active palette.

Behavior:

- Missing `palette.png` → engine uses the Pico-8 default (16 colors).
- At most 256 slots: colors past the 256th are in no slot, with a warning, and
  their pixels are off-palette.
- Slots are always opaque. A translucent or fully transparent pixel in
  `palette.png` still makes a slot of its RGB, but its alpha is ignored, with a
  warning. To draw translucent, pass an alpha to the draw call:
  `gfx.rect_fill(x, y, w, h, gfx.COLOR_RED, 0.5)`.
- Live-reloads like `sprites.png`. Save a new `palette.png` over the old one and
  the running game flips colors immediately.
- Slot indices outside the palette range render as magenta (`255,0,255,255`) —
  the existing "unknown color" sentinel. If your palette has 8 colors,
  `gfx.COLOR_RED` (slot 9) and higher will be magenta. Define your own constants
  in Lua for non-default palettes.
- Bundled into `nekomata export` automatically when present.
- Custom color palettes do not apply to the Pause menu colors.

**Recommended pattern: name your own slots when using a custom color palette.**
The built-in `gfx.COLOR_*` constants are named after Pico-8's slot ordering
(slot 9 = `COLOR_RED`). With a custom palette, slot 9 might be a navy blue or a
teal. The names don't match the colors anymore. Define your own constants once
at the top of your project and use them everywhere:

```lua
-- e.g. for sweetie16
local COLOR = {
  NIGHT = 1, PURPLE = 2, RED = 3,    ORANGE = 4,
  YELLOW = 5, LIME = 6,  GREEN = 7,  TEAL = 8,
  NAVY = 9,  BLUE = 10,  SKY = 11,   CYAN = 12,
  WHITE = 13, SILVER = 14, GRAY = 15, SHADOW = 16,
}

gfx.clear(COLOR.NIGHT)
gfx.rect_fill(x, y, w, h, COLOR.RED)
```

Workflow tip: `palette.png` loads directly into Aseprite's palette panel with
one click ("Edit → Preferences → Palette → Load"), so the same file drives both
your engine colors and the swatches you paint with.

See
[`examples/palette_swap`](https://github.com/nekomata-engine/nekomata/tree/main/examples/palette_swap)
for a runnable demo (ships sweetie16, uses a `COLOR` table for its named slots).

## Palette edits (`palette/edits.lua`)

`palette.png` (or Pico-8's 16 colors without one) is the **source palette**: the
colors your sprites and images are painted in. `palette/edits.lua` changes the
palette the game draws with on top of it, and the art follows, the way
recoloring a slot works in Pico-8: every pixel painted in a slot's source color
draws in the slot's new color. Neither `sprites.png`, your images nor
`palette.png` is touched.

The file lists the whole palette, in order:

```lua
return {
  { from = 1 },                     -- source slot 1, unchanged, now slot 1
  { from = 9, color = "29adff" },   -- source slot 9, recolored, now slot 2
  { color = "ffffff" },             -- a slot with no source pixels
  -- source slots not listed are deleted
}
```

- **Recolor:** `{ from = n, color = "rrggbb" }` draws every pixel of source
  slot `n` in the new color, in the sprite sheet and in every image.
- **Reorder:** listing source slots in another order changes their slot numbers
  (what `gfx.clear(2)` or a tint by slot draws) but not how the art looks.
- **Delete:** a source slot left out of the list is deleted. Its pixels draw as
  painted, as off-palette pixels.
- **Add:** `{ color = "rrggbb" }` adds a slot with no source pixels, for colors
  you only draw from code.
- At most 256 slots, and each source slot is listed at most once.

Without the file nothing is recolored. With it or without it:

- **Off-palette pixels** (a color in no kept source slot) draw as painted and
  follow no recolor. Each sheet or image with any gives one warning when it
  loads.
- If two source slots share a color, its pixels belong to the lower slot, with
  a warning.

With it:

- Slot lookups follow the edited palette: `gfx.clear`, shapes, text, tints and
  flashes by slot, and `gfx.get_px` / `gfx.get_spr_px`, which return a pixel's
  current slot. The pause menu keeps its own colors.
- The sheet editor's cell edits apply after the palette edits: their `remap`
  and `transparent` slots name slots of the edited palette, and they never
  catch an off-palette pixel.
- A file that doesn't read, or a bad entry in it, gives a warning, never an
  error: a bad entry is skipped, and a file that doesn't read leaves the
  palette as the source palette.
- It live-reloads like `palette.png` (without restarting your script), and
  `nekomata export` bundles it on every platform.
- `font.png` is not recolored.
- The tools window's [palette editor](art-editors.md#palette-editor) writes it for you.
