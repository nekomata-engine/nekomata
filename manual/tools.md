# Tools window

The tools window has editors for a project's instruments, songs, palette, sprite
sheet and animations. It runs on desktop, beside your code editor and the game.

1. Run `nekomata tools path/to/my_game`. Without a path, it opens the current
   directory.
2. Click a tab at the top to pick a tool.
3. Change something. Every finished change is saved to its file at once, and a
   game running in `nekomata dev` reloads that file.

| Tab     | What it does                                                          |
| ------- | --------------------------------------------------------------------- |
| Instr   | [Instrument editor](instrument-editor.md). The window opens on this tab |
| Song    | [Song editor](song-editor.md)                                         |
| Palette | [Palette editor](art-editors.md#palette-editor)                       |
| Sheet   | [Sheet editor](art-editors.md#sheet-editor)                           |
| Anim    | [Animation editor](art-editors.md#animation-editor)                   |
| Saves   | [Shows the game's save data](#saves)                                  |
| Sends   | [Edits the reverb and the delay](#sends)                              |

## Opening a project or a file

`nekomata tools [path]` takes a project directory or a `.lua` file. It loads the
project's `sprites.png`, `palette.png` and `sfx/`, and the files under
`instruments/`, `songs/` and `animations/`. The window is 1280×720 when it opens.

To start on one file, pass it: `nekomata tools my_game/instruments/kick.lua`
opens the project in `my_game` with the kick in the Instr tab. A song file opens
in the Song tab, and an animation file in the Anim tab. The file has to be right
in the project's `instruments/`, `songs/` or `animations/` folder. Any other file
of a project except `main.lua` is an error. Your code editor can open files this
way too: see
[Opening a file in the tools window](code-editors.md#opening-a-file-in-the-tools-window).

## Keys in every tab

| Key        | Does                                                                |
| ---------- | ------------------------------------------------------------------- |
| **Ctrl+Z** | Undoes the last change, in every tab but Saves                      |
| **Escape** | Cancels what is open in the tab. With nothing to cancel, asks "Close the tools window?" |
| **Enter**  | Confirms what you type. In the close question, closes the window    |

- Escape cancels text being typed: a name, the exact value of an
  [encoder](#encoders) (a round dial), a hex color, an animation event name, or a
  step's volume or command. It also closes a list that is open in Instr. In Song
  it goes up a level towards the song grid, and drops a selection on the grid.
- In the close question, a second **Escape** keeps the window open. The question
  doesn't appear while a mouse button is held. Closing the window by its title bar
  never asks.
- No key switches tabs. The number keys belong to the tabs: in Instr and Song they
  are the piano's sharps.

## Encoders

An **encoder** is a round dial that sets one value. Encoders work the same in every
tab:

| Input                | Does                                                        |
| -------------------- | ----------------------------------------------------------- |
| Drag up or down      | Turns the encoder                                           |
| Wheel over it        | Turns the encoder                                           |
| Hold **Ctrl**        | Turns in fine steps                                         |
| Hold **Shift**       | Snaps to round values                                       |
| Double-click         | Opens a box for an exact value: **Enter** sets it, **Escape** cancels |
| Right-click          | Resets to the default value (in Palette, to the source color's) |

While you drag, the cursor hides and stays in place, so a drag never runs out of
screen. It comes back on the encoder when you let go. Nothing else in the window
reacts to the mouse until then: letting go over a button doesn't press it.

The Instr and Song tabs play sound, so they show a master volume encoder in the
header. It scales everything the tools window plays and is never saved. It has no
box for an exact value.

## How changes are saved

The Instr, Song, Palette, Sheet, Anim and Sends tabs have no save button.

- Each editor writes its files whole, as plain data with a header comment. Hand
  edits that aren't plain data are lost on the next save.
- A file the editor can't read as plain data opens read-only, with the reason
  shown. It is never overwritten.
- The tools reload files that change outside the window, within a second: a WAV in
  `sfx/`, `sprites.png`, `palette.png`, `sends.lua`, `sprites/edits.lua`,
  `palette/edits.lua`, and any instrument, song or animation file you add, edit or
  remove.
- In the Instr, Song and Anim tabs, undo starts over from a file that changed
  outside. A change that arrives while you turn an encoder waits until you let go.
  Your version is then saved over it, and a toast says so.
- If the open file is deleted or moved away, the file now at its place in the list
  opens.

## Saves

Shows the game's save data, to check a save format or the state between runs. It
reads the project's `_config().game_id` and shows the path and the contents of the
current `save.json`, as the engine wrote it.

| Key or button              | Does                                                    |
| -------------------------- | ------------------------------------------------------- |
| **R** or **Refresh**       | Reads the file again. The tab doesn't do this by itself, so press it after the running game has saved |
| **F** or **Open Folder**   | Shows the file's folder in the system's file manager (`xdg-open` on Linux, `open` on macOS, `explorer` on Windows) |
| **Clear**                  | Deletes the save file. The next `neko.load()` returns `nil` |

## Sends

Edits the project's [spaces](reverb-delay-pan.md#spaces): the settings of the
reverb and the delay.

1. Click a space in the picker. The tab opens on the default space,
   [`sends.lua`](reverb-delay-pan.md#sends-settings).
2. Turn an [encoder](#encoders). The reverb has **decay**, **tone** and **level**.
   The delay has **time**, **feedback**, **tone**, **width** and **level**. Each
   encoder shows its value.
3. To hear it, play an instrument in the
   [instrument editor](instrument-editor.md) whose **reverb** or **delay_send**
   level is turned up. The Sends tab plays nothing itself.

The whole tools window plays through the open space. A new setting is heard there,
and in a game running in `nekomata dev`, as soon as it is saved.

- Without a `sends.lua`, the tab shows the defaults and writes the file on the
  first change.
- A problem in the file, such as a value out of range or an unknown key, is listed
  under the encoders.
- When the spaces fill more than three rows, scroll the picker with the wheel or
  its **^** and **v** arrows.
- **New** saves a copy of the open space under a name you type.
- **Rename**, or **Ctrl+R**, renames the open space's file.
- **Delete**, pressed twice, deletes the open space's file.
- The default space can't be renamed or deleted. Renaming and deleting don't
  change your `synth.space` calls.

## Bring Your Own Tools

The tools window has no sprite painter, `.wav` sound effect generator or map
editor. You can find assets on [opengameart.org](https://opengameart.org/) and
[itch.io](https://itch.io), or make your own. These tools work well with Nekomata:

- **Sprite Editors**:
  - [Aseprite](https://www.aseprite.org/): an excellent pixel art editor
  - [Piskel](https://www.piskelapp.com/): free, online sprite editor
- **Sound**:
  - [jsfxr](https://sfxr.me/): 8-bit sound effect generator; download WAVs
  - [1BITDRAGON](https://1bitdragon.com/): an easy-to-use music creation tool
  - [pikutracker](https://github.com/adamico/pikutracker): a PICO-8 music
    tracker that also opens `.p8` and `.p8.png` carts and MIDI files (up to 4
    voices). Its Nekomata Export writes them as songs and instruments into your
    project, and lists what it couldn't carry over. The 0.1.0 release doesn't
    have that export yet: build pikutracker from source
- **Map Editors**:
  - [Tiled](https://www.mapeditor.org/): free and open source map editor with
    Lua export
