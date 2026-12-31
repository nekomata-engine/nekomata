# Tools window

`nekomata tools [path]` opens a 1280×720 window with a tab bar for the available
tools. The path is optional; pass a project directory (or a `.lua` file) to load
its assets: `sprites.png`, `palette.png` and `sfx/`, and the instrument, song
and animation files under `instruments/`, `songs/` and `animations/`.
Without a path the tools open the current directory. The window opens on the
Instr tab.

To start on one file, pass it: `nekomata tools my_game/instruments/kick.lua`
opens the project in `my_game` with the kick in the Instr tab. A song file
opens in the Song tab and an animation file in the Anim tab. The file has to be
right in the project's `instruments/`, `songs/` or `animations/` folder; any
other file of a project but `main.lua` is an error. Your code editor can do the
same, see
[Opening a file in the tools window](code-editors.md#opening-a-file-in-the-tools-window).

Switch tools by clicking the tab buttons, left to right:

| Tab     | Section                                 |
| ------- | --------------------------------------- |
| Instr   | [Instrument editor](instrument-editor.md) |
| Song    | [Songs](song-editor.md)                         |
| Palette | [Palette editor](art-editors.md#palette-editor)       |
| Sheet   | [Sheet editor](art-editors.md#sheet-editor)           |
| Anim    | [Animation editor](art-editors.md#animation-editor)   |
| Saves   | [Saves](#saves)                         |
| Sends   | [Sends](#sends)                         |

No key switches tabs: the number keys are left to the tabs, such as the
piano's sharps in Instr and Song.

**Escape** first cancels what is open in the tab: text being typed (a file,
animation or phrase name, a knob's exact value, a hex color, an animation event
name, or a step volume or command) or a picker in Instr. In Song it also goes up
a level away from the song grid, and drops a selection on it. With nothing left
to cancel, Escape asks "Close the tools window?": **Enter** closes it, **Escape**
stays. It doesn't ask while a mouse button is held. Closing the window by its
title bar never asks.

The Instr and Song tabs, which play sound, show a master volume knob in the
header. It scales everything the tools window plays and is never saved.

The tools live-reload their files: drop a new WAV in `sfx/`, save a new
`sprites.png`, `palette.png`, `sends.lua`, `sprites/edits.lua` or `palette/edits.lua`, or add, edit or remove an instrument, song or
animation file, and the tools pick it up within a second.

The editor tabs (Instr, Song, Anim, Sheet, Palette and Sends) save every finished change to its
file at once; there is no save button. A game running in `nekomata dev` reloads
the file like any other module. Each editor writes its files whole, as plain
data with a header comment, so hand edits that aren't plain data are lost on the
next save. A file the editor can't read as plain data opens read-only, with the
reason shown, and is never overwritten.

In the Instr, Song and Anim tabs, a file changed outside the tools window (in
your text editor, say) is re-read, and undo starts over from it. A change that
lands while you're turning a knob waits until you let go; your version is then
saved over it, and a toast says so. If the open file is deleted or moved away,
the file now at its place in the list opens.

## Saves

The save inspector. Reads the project's `_config().game_id` and shows the
current `save.json` contents alongside the resolved file path. Useful for
debugging save formats and inspecting state between runs without leaving the
editor.

- Save JSON is shown raw; the engine already pretty-prints it on write.
- **R** or the **Refresh** button rereads the file from disk; the inspector
  doesn't auto-poll, so hit refresh after the running game has saved.
- **Clear** deletes the save file. The next `neko.load()` returns `nil`.
- **Open in File Manager** reveals the containing directory in the OS default
  file manager (`xdg-open` on Linux, `open` on macOS, `explorer` on Windows).

## Sends

Edits the project's [spaces](reverb-delay-pan.md#spaces): one knob for each setting of the
reverb (**decay**, **tone**, **level**) and of the delay (**time**,
**feedback**, **tone**, **width**, **level**) of the open space, each showing
its value. The tab opens the default space, [`sends.lua`](reverb-delay-pan.md#sends-settings),
with the project's settings, or the defaults when it has no `sends.lua`; a
file is written on the first change. A problem the reader finds in the file (a
value out of range, an unknown key) is listed under the knobs.

The picker above the knobs lists the default space and every space file;
click one to open it. The whole tools window plays through the open space. When
the spaces fill more than three rows, scroll the picker with the wheel or its
**^** and **v** arrows. **New** saves a copy of the open space under a name you
type, **Rename** (or **Ctrl+R**) renames its file, and **Delete**, pressed twice,
deletes it; the default space can't be renamed or deleted, and neither changes
your `synth.space` calls.

The knobs work as the [instrument editor's](instrument-editor.md).
**Ctrl+Z** undoes. Every finished change is saved at once, and a game running in `nekomata dev` and the instrument editor's preview
pick up the new settings as soon as it is.

The tab plays nothing itself: to hear the sends, preview an instrument whose
**reverb** or **delay_send** level is turned up in the instrument editor.

## Bring Your Own Tools

Nekomata's tools window covers synth sound effects and music
([Instruments](instrument-editor.md), [Songs](song-editor.md)) and sprite animation
([Animation editor](art-editors.md#animation-editor)), but it has no sprite editor, `.wav`
sound effect generator or map editor. You can find assets to use on
[opengameart.org](https://opengameart.org/) and [itch.io](https://itch.io) or
make your own. Here are some tools worth checking out that work well with
Nekomata:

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
