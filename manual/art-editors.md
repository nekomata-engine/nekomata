# Art editors

## Palette editor

![The Palette tab on a copy of the spr example with slot 2 recolored from 1d2b53 to f0a050: the sixteen swatches with slot 2 selected, its source color in a band at its right, the cell preview showing the cat dark blue before and ginger after, and slot 2's hex field and H, S, V and light encoders](https://raw.githubusercontent.com/nekomata-engine/nekomata/main/docs/images/palette-tab.png)

The **Palette** tab (ADR 0035). Shows a swatch for every slot of the palette
the game draws with, and changes it without touching `palette.png`: every
change goes to [`palette/edits.lua`](palettes.md#palette-edits-paletteeditslua), and the
running game recolors as you work.

- Click a swatch to select its slot. **C** copies the slot's number, or its
  `gfx.COLOR_*` name while the palette is Pico-8's with no edits.
- Each swatch shows its current color with its source color (the one in
  `palette.png`, the color to paint new pixels with) in a band at its right.
  Two slots of the same current color are both marked as duplicates.
- The selected slot has a hex field (click it and type `rrggbb`) and four
  encoders: drag or scroll to turn, Ctrl for fine, Shift to snap, double-click
  to type a value, right-click to take that one value back to the source
  color's.
  - **RGB | HSV** beside the hex field picks what the first three set. H is 0
    to 359 degrees (Shift snaps to 15), S and V are 0 to 100 (Shift snaps to
    5), and R, G and B are 0 to 255 (Shift snaps to `00`, `11` … `ff`).
  - **light** is the color's lightness: how bright it looks to the eye, 0
    (black) to 100 (white). V doesn't tell you that: pure yellow and pure blue
    both have V 100, but lightness 97 and 45. Turning it keeps the hue, and
    fades the color where RGB has none that strong at that lightness.
  - While the slot stays selected, turning S, V or light to an end and back
    brings the hue back. Undo, or setting the color any other way, forgets it.
- **L**, or the **Greyscale** button, draws each swatch as the grey of its
  lightness, to check that a ramp's steps are even. It's only a view: the
  palette doesn't change, and the source color bands stay in color.
- **Shift+click** another swatch to make a color ramp: the slots between the
  selected slot and the clicked one take evenly spaced colors from one to the
  other, and those two keep theirs. The colors go straight from end to end, so
  two far-apart hues pass through duller ones. For a ramp that shifts hue, set
  a color in the middle and ramp each half. With no slot between the two, a
  toast says so; **Insert** makes room.
- **Reset to source color** shows the slot's source color again.
- **Add** puts a new slot at the end of the palette, **Insert** puts one right
  after the selected slot. A new slot has no source pixels and starts in the
  color of the slot before it. The palette holds at most 256 slots.
- **Delete** removes the selected slot. Its pixels in the art become
  off-palette: they keep drawing as painted, but no recolor reaches them.
- Drag a swatch onto another to move the slot there, or move the selected slot
  one place with **Alt+←/→**. The art looks the same after a move or a delete:
  each pixel follows its color to its new slot number, and so do the cell
  edits' `remap` and `transparent` slots in `sprites/edits.lua` (an entry
  naming a deleted slot goes). Slot numbers in your Lua code (`cls(9)`) can't
  follow, so a toast warns that they now name different colors. While
  `sprites/edits.lua` is read-only, slots don't move.
- Drop a palette file from another program onto the window to import it, as
  loading a palette does in Pico-8: its color *i* becomes slot *i*'s color,
  and the art recolors slot by slot. A longer palette adds slots; a shorter
  one deletes the slots past its end (their cell edits entries go, as with
  **Delete**). The tab reads `.hex` (one `rrggbb` per line, as Lospec
  exports), GIMP `.gpl`, JASC `.pal`, Paint.NET `.txt` and `.png` (its
  distinct opaque colors, in reading order). A file it can't read, or one of
  more than 256 colors, is refused and nothing changes; so is a drop that
  would delete slots while `sprites/edits.lua` is read-only. The whole import
  is one undo step.
- The cell preview shows one cell of the sprite sheet twice, side by side:
  **before** in the source palette and **after** with your palette changes,
  both with the cell's [cell edits](#sheet-editor). After follows every change
  as you make it. Off-palette pixels (a color in no slot, or a deleted slot's)
  are crossed out in red: they draw as painted and follow no recolor. The
  arrows step to the previous or next cell that draws something, wrapping at
  the ends, with the cell's sprite index between them. Click a pixel in
  either image to select the slot it draws in now; an off-palette pixel
  selects nothing. Without a `sprites.png` that draws something, the preview
  says so.
- Each drag, typed value, button press, move or ramp is one undo step (**Ctrl+Z**)
  and saves the file whole when it ends, with `sprites/edits.lua` when slots
  moved; one undo restores both. Without the file the tab opens on the
  source palette, and the first change creates it.
- A file that isn't plain data, or has an entry the editor can't read, opens
  read-only and is never overwritten. A change made outside the tab, to it or
  to `palette.png`, reopens it.

## Sheet editor

![The Sheet tab with the spr example's sprite sheet: eight numbered cells, cell 3 selected and named in the header, and the palette strip below](https://raw.githubusercontent.com/nekomata-engine/nekomata/main/docs/images/sheet.png)

The **Sheet** tab (ADR 0033). Shows your sprite sheet with a 1-based grid
overlay matching `gfx.spr`. Click a cell to copy its index, or right-drag to
grab a rectangle for `sspr`. The current selection is shown in the header and
highlighted on the sheet.

It also edits single cells without touching `sprites.png`: a flip, a turn, a
recolor or a clear is a **cell edit**, saved to `sprites/edits.lua`. The engine
applies the cell edits whenever it loads the sheet, on every platform, so
`gfx.spr`, `gfx.sspr`, `gfx.get_spr_px`, the window icon, the exported icons
and the Anim tab all see the edited cells. `sprites.png` stays your paint
program's file: reset a cell and its original pixels are back.

- **WASD**, hold **middle mouse** and drag, or hold **space** and drag with the
  left mouse to pan. **Q** / **E** or the **scroll wheel** to zoom out / in
  (0.5×–20×). Wheel zoom is anchored on the cursor, so the pixel under the mouse
  stays put. **0** resets the view.
- **R** toggles the grid and index overlay.
- **B** cycles the viewport background color (gray / black / white) so cells
  stay visible regardless of palette.
- **Left click** a cell to copy its 1-based `spr` index. That cell is the one
  the edits below act on.
- **Right click + drag** to select a cell-aligned rectangle and copy
  `sx,sy,sw,sh` ready to paste into `gfx.sspr(...)`. Drag direction doesn't
  matter; the rect is normalized and clamped to the sheet.
- **F** flips the picked cell left to right, **Shift+F** top to bottom. **T**
  turns it a quarter turn clockwise, **Shift+T** counter-clockwise. Flips and
  turns act on the cell as it shows, so any mix reaches all eight orientations.
- The **palette strip** below the sheet recolors the picked cell: click a slot,
  then the slot it should draw as, or the checkered swatch to make it
  transparent. Click a slot, then the same slot, to undo its recolor. Pixels
  that match no palette color are left alone.
- **Delete** or **Backspace** clears the picked cell, so it draws nothing.
  **Shift** with either resets it: its cell edit goes and its source pixels
  are back.
- **Ctrl+Z** undoes the last edit.
- **G** switches the view between the sheet and `sprites.png` as painted.
- Edited cells are outlined. The header shows the sheet pixel coords under the
  cursor and the picked cell's edit.

Cell edits are keyed by cell position, `"col,row"` counted from 0, so
widening `sprites.png` keeps each edit on its art. An edit for a cell that is no
longer on the sheet is skipped with a warning. A file with an entry the engine
can't read opens read-only, so a save never drops that entry: fix it by hand.

```lua
-- sprites/edits.lua, as the sheet editor writes it
return {
  ["3,0"] = { flip_x = true, turns = 1, remap = { [9] = 3 } },
  ["0,1"] = { flip_y = true, transparent = { 1 } },
  ["5,2"] = { empty = true },
}
```

## Animation editor

![The Anim tab with the animation example's cat: idle, walk and bonk timelines, the preview and the file text](https://raw.githubusercontent.com/nekomata-engine/nekomata/main/docs/images/anim.png)

The **Anim** tab (ADR 0015). It edits the
[animation files](animation.md#animation-files-and-the-animation-player) under
`<project>/animations/`, each holding one character's or object's named
animations, built from cells of `sprites.png`. The list on the left shows the
files and opens the first; pick another (click it, or **PgUp** / **PgDn**) to
open it. **New file** under the list creates the next free `anim_<n>`, opens it
and starts renaming it: type a name and press **Enter**, or press **Escape** to
keep `anim_<n>`. **Rename** under it renames the open file (**Enter** renames,
**Escape** cancels), and **Ctrl+Z** still undoes what you did before;
`require("animations.<old>")` calls in your game code are not changed, and the
toast reminds you to fix them by hand. **Delete** deletes the open file after a
second click.

The tab has three parts:

- **The top band** plays every animation in the file side by side from one
  preview clock, flashing each animation event as it fires. Beside it are the
  transport (play / pause, **Restart** and the preview speed, 0.25× to 2×) and
  the whole-animation actions: **Undo**, **Reverse** (flips the order of the
  selected animation's animation frames) and **Even out**, which gives each of
  its animation frames the same duration at the picked rate (6, 8, 12 or 24
  animation frames a second; 8 is 125 ms each).
- **The rows**, one per animation: its name and mode on the left, its animation
  frames as blocks on a shared millisecond ruler on the right, animation events
  as flags above their blocks, and a playhead. **+ Add** under the last row
  adds an animation.
- **The drawer** at the bottom: the sprite sheet, with the selected animation's
  cells numbered in play order, and the file's text.

The preview calls the same `anim` functions as a game, so it plays exactly as
the game does.

- **Up** / **Down** select a row, scrolling the rows when it is out of view;
  **Down** on the last row brings **+ Add** into view. **P** plays or pauses
  the preview, **Home** restarts it.
- Click a sheet cell to add it as an animation frame to the selected row,
  after the selected block (or at the end). Drag across cells to add the run in
  drag order. A new block takes the duration of the row's last one (100 ms in
  an empty row). The sheet pans and zooms as in the [Sheet editor](#sheet-editor).
- Drag a block's right edge to retime it (in 10 ms steps; hold **Shift** for
  1 ms). Drag a block onto another to move it. **Delete** or **Backspace**
  removes the selected block.
- Double-click a block or its flag to type its animation event name.
- Click a row's **loop** / **once** to switch its mode. Its **ren**, **dup** and
  **del** rename, duplicate and delete the animation. A duplicate of `walk` is
  `walk_copy`, then `walk_copy_2`; a duplicate of `walk_copy` is `walk_copy_2`
  too. The duplicate's rename opens at once: type a name and press **Enter**, or
  press **Escape** to keep the one it has.
- The wheel over the rows zooms the time axis; **Shift+wheel** scrolls it.
- **Ctrl+Z** undoes one change.

Changes save as the [Tools](tools.md) intro describes. Saving a new `sprites.png`
updates the drawer without losing its zoom or pan.
