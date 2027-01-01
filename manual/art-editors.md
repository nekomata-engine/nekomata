# Art editors

Three tabs of the [tools window](tools.md) work on a project's art: **Palette**
changes its colors, **Sheet** changes and picks single sprites, and **Anim** makes
animations. None of them writes to `palette.png` or `sprites.png`, which stay your
paint program's files. Open them with `nekomata tools path/to/my_game`. Every change is
[saved at once](tools.md#how-changes-are-saved).

## Palette editor

![The Palette tab on a copy of the spr example with slot 2 recolored from 1d2b53 to f0a050: the sixteen swatches with slot 2 selected, its source color in a band at its right, the cell preview showing the cat dark blue before and ginger after, and slot 2's hex field and H, S, V and light encoders](https://raw.githubusercontent.com/nekomata-engine/nekomata/main/docs/images/palette-tab.png)

1. Click the **Palette** tab. It shows a swatch for every slot of the palette the game
   draws with.
2. Click a swatch to select its slot.
3. Drag the slot's **H** encoder, a round dial, up or down to change its hue. The
   running game recolors as you finish each change.

The changes are saved to
[`palette/edits.lua`](palettes.md#palette-edits-paletteeditslua). Without that file, the
tab shows the source palette, and the first change creates it.

| Key or mouse                | Does                                                         |
| --------------------------- | ------------------------------------------------------------ |
| Click a swatch              | Selects its slot                                             |
| **C**                       | Copies the slot's number, or its `gfx.COLOR_*` name while the palette is Pico-8's with no edits |
| **L**                       | Turns the **Greyscale** view on or off                       |
| **Shift+click** a swatch    | Makes a color ramp from the selected slot to it              |
| Drag a swatch onto another  | Moves the slot there                                         |
| **Alt+Left** / **Alt+Right** | Moves the selected slot one place                           |
| **Ctrl+Z**                  | Undoes one drag, typed value, button press, move, ramp or import |

### Changing a color

Each swatch shows its current color, with its source color in a band at its right. The
source color is the one in `palette.png`, to paint new pixels with. Two slots with the
same current color are both marked as duplicates.

The selected slot has a hex field (click it and type `rrggbb`) and four
[encoders](tools.md#encoders). A right-click on an encoder takes that one value back to
the source color's. **Reset to source color** does so for the whole color.

- **RGB | HSV** beside the hex field picks what the first three encoders set. H is 0 to 359
  degrees (**Shift** snaps to 15). S and V are 0 to 100 (**Shift** snaps to 5). R, G and
  B are 0 to 255 (**Shift** snaps to `00`, `11` and so on up to `ff`).
- **light** is the color's lightness, how bright it looks to the eye: 0 is black and 100
  is white. V doesn't tell you that: pure yellow and pure blue both have V 100, but
  lightness 97 and 45. Turning it keeps the hue, and fades the color where RGB has none
  that strong at that lightness.
- While the slot stays selected, turning S, V or light to an end and back brings the hue
  back. Undo, or setting the color any other way, forgets it.

**Greyscale** draws each swatch as the grey of its lightness, to check that the steps of
a ramp are even. It is only a view: the palette doesn't change, and the source color
bands stay in color.

A color ramp gives the slots between two others evenly spaced colors from one to the
other. The two at the ends keep theirs. The colors go straight from end to end, so two
hues far apart pass through duller ones. For a ramp that shifts hue, set a color in the
middle and ramp each half. With no slot between the two, a toast says so: **Insert**
makes room.

### Adding, moving and deleting slots

- **Add** puts a new slot at the end of the palette, and **Insert** one right after the
  selected slot. A new slot has no source pixels, and starts in the color of the slot
  before it. The palette holds at most 256 slots.
- **Delete** removes the selected slot. Its pixels in the art become off-palette: they
  keep drawing as painted, but no recolor reaches them.
- The art looks the same after a move or a delete. Each pixel follows its color to its
  new slot number, and so do the `remap` and `transparent` slots in `sprites/edits.lua`.
  An entry there that names a deleted slot is removed.
- Slot numbers in your Lua code, such as `cls(9)`, can't follow. A toast warns that they
  now name different colors.
- While `sprites/edits.lua` is read-only, slots don't move.

When slots move, `sprites/edits.lua` is saved too, and one undo restores both files. A
change made outside the tab to `palette/edits.lua` or `palette.png` reopens it. An
entry the editor can't read makes the file read-only.

### Importing a palette

Drop a palette file from another program onto the window. As when Pico-8 loads a
palette, its color *i* becomes slot *i*'s color, and the art recolors slot by slot. A
longer palette adds slots. A shorter one deletes the slots past its end, as with
**Delete**. The whole import is one undo step.

The tab reads `.hex` (one `rrggbb` per line, as Lospec exports), GIMP `.gpl`, JASC
`.pal`, Paint.NET `.txt` and `.png` (its distinct opaque colors, in reading order). It
refuses a file it can't read or one of more than 256 colors, and a file that would
delete slots while `sprites/edits.lua` is read-only. Then nothing changes.

### Cell preview

The preview shows one cell of the sprite sheet twice: **before** in the source palette
and **after** with your palette changes. Both have the cell's
[cell edits](#sheet-editor), and **after** follows every change as you make it.

- The arrows step to the previous or next cell that draws something, and wrap at the
  ends. The cell's sprite index is between them.
- Click a pixel in either image to select the slot it draws in now.
- Off-palette pixels are crossed out in red: their color is in no slot, or was a deleted
  slot's. They follow no recolor, and a click on one selects nothing.
- Without a `sprites.png` that draws something, the preview says so.

## Sheet editor

![The Sheet tab with the spr example's sprite sheet: eight numbered cells, cell 3 selected and named in the header, and the palette strip below](https://raw.githubusercontent.com/nekomata-engine/nekomata/main/docs/images/sheet.png)

1. Click the **Sheet** tab. It shows your sprite sheet with a numbered grid. The numbers
   count from 1, as in `gfx.spr`.
2. Click a cell. This picks it and copies its number, ready to paste into `gfx.spr`.
3. Press **F** to flip it left to right. The running game shows the flipped sprite.

A flip, a turn, a recolor or a clear is a **cell edit**, saved to `sprites/edits.lua`.
Reset a cell and its original pixels are back. The engine applies the cell edits
whenever it loads the sheet, on every platform. `gfx.spr`, `gfx.sspr`,
`gfx.get_spr_px`, the window icon, the exported icons and the Anim tab all see the
edited cells.

| Key or mouse                      | Does                                                   |
| --------------------------------- | ------------------------------------------------------ |
| Click a cell                      | Picks the cell to edit and copies its number           |
| Right-drag                        | Selects a rectangle of whole cells and copies its `sx,sy,sw,sh`, ready to paste into `gfx.sspr(...)`. Any direction works, and it stays within the sheet |
| **F** / **Shift+F**               | Flips the picked cell left to right / top to bottom    |
| **T** / **Shift+T**               | Turns it a quarter turn clockwise / counter-clockwise  |
| **Delete** or **Backspace**       | Clears it, so it draws nothing                         |
| **Shift+Delete** or **Shift+Backspace** | Resets it: removes its cell edit                 |
| **Ctrl+Z**                        | Undoes the last edit                                   |
| **G**                             | Switches between the sheet and `sprites.png` as painted |
| **R**                             | Shows or hides the grid and the numbers                |
| **B**                             | Changes the background: gray, black or white           |
| **W** **A** **S** **D**           | Pans                                                   |
| Middle-drag, or **Space** + drag  | Pans                                                   |
| **Q** / **E**                     | Zooms out / in, from 0.5× to 20×                       |
| Wheel                             | Zooms, and keeps the pixel under the mouse in place    |
| **0**                             | Resets the view                                        |

- Flips and turns act on the cell as it shows, so any mix reaches all eight
  orientations.
- To recolor the picked cell, use the **palette strip** below the sheet. Click a slot,
  then the slot it should draw as, or the checkered swatch to make it transparent. Click
  a slot and then the same slot to undo its recolor. Pixels that match no palette color
  don't change.
- Edited cells are outlined. The header shows the selection, the sheet's pixel
  coordinates under the cursor and the picked cell's edit.

The file names each cell by its position, `"col,row"` counted from 0, so widening
`sprites.png` keeps each edit on its art. An edit for a cell that is no longer on the
sheet is skipped with a warning. A file with an entry the engine can't read opens
read-only, so a save never drops that entry: fix it by hand.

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

1. Click the **Anim** tab.
2. Press **New file**, type a name and press **Enter**. The file has one empty
   animation, which is selected.
3. Click cells of the sprite sheet at the bottom. Each adds an animation frame.
4. The band at the top plays the animation. **P** pauses it.

The tab edits the
[animation files](animation.md#animation-files-and-the-animation-player) under
`<project>/animations/`. Each holds the named animations of one character or object,
made of cells of `sprites.png`.

| Key or mouse                | Does                                                         |
| --------------------------- | ------------------------------------------------------------ |
| **PgUp** / **PgDn**         | Opens the file before / after                                |
| **Up** / **Down**           | Selects a row and scrolls it into view. **Down** on the last row brings **+ Add** into view |
| **P**                       | Plays or pauses the preview                                  |
| **Home**                    | Restarts the preview, as **Restart** does                    |
| **Delete** or **Backspace** | Removes the selected block                                   |
| **Ctrl+Z**                  | Undoes one change, as **Undo** does                          |
| Click a sheet cell          | Adds it as an animation frame after the selected block, or at the end |
| Drag across sheet cells     | Adds them all, in drag order                                 |
| Drag a block's right edge   | Changes its duration in 10 ms steps, with **Shift** in 1 ms steps |
| Drag a block onto another   | Moves it there                                               |
| Double-click a block or its flag | Types its animation event name                          |
| Wheel over the rows         | Zooms the time axis                                          |
| **Shift** + wheel           | Scrolls the time axis                                        |

The sprite sheet pans and zooms with the keys and the mouse of the
[Sheet editor](#sheet-editor).

The tab has three parts:

- **The band at the top** plays every animation in the file side by side, and flashes
  each animation event as it happens. It calls the same `anim` functions as a game, so
  it plays exactly as the game does. Beside it are play / pause, **Restart**, the preview
  speed (0.25× to 2×) and the actions on a whole animation.
- **The rows**, one per animation: its name and mode on the left, and its animation
  frames as blocks on a ruler in milliseconds. Animation events are flags above their
  blocks. A line marks the playhead.
- **The drawer** at the bottom: the sprite sheet, with the selected animation's cells
  numbered in play order, and the file's text. Saving a new `sprites.png` updates it and
  keeps its zoom and pan.

### Working with animations

- **+ Add**, under the last row, adds an animation.
- A row's **loop** / **once** switches its mode when you click it.
- **ren**, **dup** and **del** on a row rename, duplicate and delete the animation. A
  duplicate of `walk` is `walk_copy`, then `walk_copy_2`. A duplicate of `walk_copy` is
  `walk_copy_2` too. Its rename opens at once: type a name and press **Enter**, or press
  **Escape** to keep the one it has.
- A new block lasts as long as the row's last one, or 100 ms in an empty row.
- **Reverse** flips the order of the selected animation's animation frames.
- **Even out** gives each of them the same duration at the picked rate: 6, 8, 12 or 24
  animation frames a second. 8 is 125 ms each.

### Animation files

The list on the left shows the files. The tab opens the first: click another to open
it.

- **New file** creates the next free `anim_<n>`, opens it and starts renaming it.
  **Enter** takes the name you type, and **Escape** keeps `anim_<n>`.
- **Rename** renames the open file: **Enter** renames, and **Escape** cancels.
  **Ctrl+Z** still undoes what you did before. `require("animations.<old>")` calls in
  your game code don't change, and a toast reminds you to fix them.
- **Delete** deletes the open file after a second click.
