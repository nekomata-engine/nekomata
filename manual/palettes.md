# Palettes

A palette is the list of colors that `gfx` draws with. The default one is Pico-8's 16
colors. A `palette.png` replaces it, and `palette/edits.lua` changes single colors and
recolors your art with them.

With your own palette, give its slots names of your own. This is
[sweetie16](https://lospec.com/palette-list/sweetie-16):

```lua
local COLOR = {
  NIGHT = 1, PURPLE = 2, RED = 3, ORANGE = 4,
  YELLOW = 5, LIME = 6, GREEN = 7, TEAL = 8,
  NAVY = 9, BLUE = 10, SKY = 11, CYAN = 12,
  WHITE = 13, SILVER = 14, GRAY = 15, SHADOW = 16,
}

function _draw()
  gfx.clear(COLOR.NIGHT)
  gfx.rect_fill(20, 20, 40, 40, COLOR.RED)
end
```

The `gfx.COLOR_*` constants still work, but they are numbers of slots, named after
Pico-8's colors. In sweetie16, `gfx.COLOR_RED` is slot 9, a navy blue.

[`examples/palette_swap`](https://github.com/nekomata-engine/nekomata/tree/main/examples/palette_swap)
is a game with this palette.

## Custom palettes (`palette.png`)

Put a `palette.png` at the root of your project. Each pixel is one slot. They count from
left to right, then down, and the top-left pixel is slot 1.

- **It can be any rectangle.** 16×1 and 4×4 pixels both make 16 colors, and 16×2 makes 32.
- **One pixel for each color.** On lospec.com, download the "1px cells" version. In the
  others, each color is a block of many pixels.
- **At most 256 slots.** Colors after the 256th are in no slot, with a warning, and their
  pixels in your art are [off-palette](#palette-edits-paletteeditslua).
- **Slots are opaque.** A transparent pixel makes a slot of its color, without the
  transparency, and gives a warning. To draw something see-through, pass an `alpha`:
  `gfx.rect_fill(x, y, w, h, gfx.COLOR_RED, 0.5)`.
- A slot that the palette doesn't have draws in magenta, `(255, 0, 255)`. With 8 colors,
  that is `gfx.COLOR_RED` (slot 9) and all after it.
- The pause menu keeps its own colors.
- Saving a new `palette.png` changes the colors of the running game at once.
- `nekomata export` includes it.

Aseprite can load `palette.png` as its palette too, so you paint with the colors your
game draws.

## Palette edits (`palette/edits.lua`)

This file changes the palette, and your art follows, as when you recolor a slot in
Pico-8. The [palette editor](art-editors.md#palette-editor) writes it for you.

Your art is painted in the colors of the **source palette**: `palette.png`, or Pico-8's
colors without one. When a slot gets a new color, every pixel painted in its source color
draws in the new one. The files `sprites.png`, `palette.png` and your images don't change.

The file lists the whole palette, in order:

```lua
return {
  { from = 1 },                     -- source slot 1, unchanged, now slot 1
  { from = 9, color = "29adff" },   -- source slot 9, recolored, now slot 2
  { color = "ffffff" },             -- a slot with no source pixels
  -- source slots not listed are deleted
}
```

- **Recolor:** `{ from = n, color = "rrggbb" }` draws every pixel of source slot `n` in
  the new color, in the sprite sheet and in every image.
- **Reorder:** listing the source slots in another order changes their numbers, so
  `gfx.clear(2)` or a tint draws another color. The art looks the same.
- **Delete:** a source slot that isn't in the list is deleted. Its pixels become
  off-palette.
- **Add:** `{ color = "rrggbb" }` adds a slot with no source pixels, for a color that you
  only draw from code.

The list has at most 256 slots, and each source slot at most once.

**Off-palette pixels** have a color that is in no source slot, or in a deleted one. They
draw as painted, and no recolor changes them. Each sheet or image that has some gives one
warning when it loads. This is so without the file too.

**Two source slots with the same color:** the pixels belong to the lower slot, with a
warning. This is so without the file too.

**What follows the edited palette:** `gfx.clear`, shapes, text, tints and flashes, and the
slot that `gfx.get_px` and `gfx.get_spr_px` return. `font.png` isn't recolored.

**With the sheet editor's cell edits:** they come after the palette edits. Their `remap`
and `transparent` name slots of the edited palette, and never change an off-palette pixel.

**Mistakes in the file** give a warning, never an error. A bad entry is skipped. If the
whole file can't be read, the palette is the source palette.

Saving the file changes the running game at once, without restarting your script.
`nekomata export` includes it on every platform.
