# Getting started

Nekomata is one program, `nekomata`. It creates a game's folder, runs the game
while you write it, and packages it for players. You write the game in Lua, in any
code editor.

## Install

**Linux, macOS:** in a terminal, run

```sh
curl -fsSL https://github.com/nekomata-engine/nekomata/raw/main/scripts/install.sh | sh
```

**Windows:** in PowerShell, run

```powershell
irm https://github.com/nekomata-engine/nekomata/raw/main/scripts/install.ps1 | iex
```

The installer fetches the latest release from GitHub, verifies its SHA-256
checksum, and installs `nekomata` to `~/.local/bin/` (`%USERPROFILE%\.local\bin\`
on Windows).

- On Windows it adds that folder to your user `PATH`.
- On Linux and macOS it doesn't change your shell profile. If the folder isn't on
  `PATH` yet, the installer prints an `export PATH=...` line. Add that line to your
  shell profile, then open a new terminal.

To see that it works, run:

```sh
nekomata --version
```

You can also download it by hand from
[GitHub Releases](https://github.com/nekomata-engine/nekomata/releases/latest). On
Linux on ARM64 that is the only way: there, the installer stops with an error.

Latest release: **v4.5.0**.

[View the changelog.](https://github.com/nekomata-engine/nekomata/blob/main/CHANGELOG.md)

## Hello, Nekomata

Create a project and start it in dev mode:

```sh
nekomata init my_game
cd my_game
nekomata dev
```

A window opens and shows "Hello, Nekomata!". Leave it open.

`init` wrote the game's code, `main.lua`, and some files that help you, such as a
copy of this manual. [Project layout](project-layout.md) lists every file.

Now open `main.lua` in your code editor. Replace its `_init`, `_update` and `_draw`
functions with these, and save:

```lua
function _init()
  State = { x = 150, y = 80 }
end

function _update(dt)
  local speed = 80 -- pixels per second
  if input.held(input.LEFT) then State.x = State.x - speed * dt end
  if input.held(input.RIGHT) then State.x = State.x + speed * dt end
  if input.held(input.UP) then State.y = State.y - speed * dt end
  if input.held(input.DOWN) then State.y = State.y + speed * dt end
end

function _draw(dt)
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("Hello, Nekomata!", 10, 10, gfx.COLOR_WHITE)
  gfx.rect_fill(State.x, State.y, 16, 16, gfx.COLOR_ORANGE)
end
```

The game shows an error, because `State.x` doesn't exist yet: a save doesn't run
`_init` again. Click the game's window and press **F5** to reset the game, which
does. Then move the square with **W**, **A**, **S** and **D**, or with a gamepad.

Change `gfx.COLOR_ORANGE` to `gfx.COLOR_GREEN` and save. The square changes color
and stays where it is. This is [live reload](live-reload.md): a save replaces the
code and keeps the game's state.

**Esc** opens the pause menu, where you can quit. To start the game again, run
`nekomata dev` in its folder.

Where to go from here:

- [The game loop and `_config`](game-loop.md): the functions Nekomata calls, and the
  game's name and other settings.
- [Graphics](graphics.md) and [Input](input.md): drawing, and reading the player's
  buttons.
- [Live reload](live-reload.md): a few rules that keep it working as the game grows.
- [Code editors](code-editors.md): errors marked in your code, and other help while
  you type.
- [Cheatsheet](cheatsheet.md): every function in one list.

![The title NEKOMATA in big colored letters over a spinning cube with nekomata's cat on every side, ginger with a blue flame on each of its two tails, with small colored boxes flying around it and stars behind](https://raw.githubusercontent.com/nekomata-engine/nekomata/main/docs/images/demo.gif)

## Features

- **Live reload.** `nekomata dev` watches your code and assets. A save applies
  without losing the game's state.
- **One-command export.** `nekomata export` packages your game for Linux, macOS,
  Windows, the web and Android. See [Export](export.md).
- **Pause menu.** Every game has one, with sfx and music volume, a fullscreen
  toggle, and keyboard and gamepad remapping for that game.
- **Save data.** One function saves the game's state as a Lua table, and one loads
  it. See [Saves and menu](saves-and-menu.md).
- **Synth and tracker.** You can make the sound effects and the music of your game
  without using another program. See [Synth](synth.md) and
  [Song editor](song-editor.md).
- **Low-poly 3D.** You can draw 3D scenes together with your sprites. See
  [3D](3d.md).
- **An API that fits in one page.** You can look up every function in the
  [cheatsheet](cheatsheet.md).
- **Limits on purpose.** The default resolution is 320x180, the default sprite grid
  is 16x16, and sprites come from a single `sprites.png`.
- **Works with coding agents.** Every project carries guidance for them, and you
  choose whether they coach you or write the code. See
  [Coding agents](coding-agents.md).

You make synth sound effects, songs and sprite animations in the built-in
[tools window](tools.md). Use your own programs to draw sprites, make maps and
record `.wav` files.

![Menu preview showing Continue, Settings, Clear Save Data, Reset Game, and Quit options](https://raw.githubusercontent.com/nekomata-engine/nekomata/main/docs/images/menu.png)

## Goals and non-goals

You can use Nekomata to try an idea quickly, then keep working on the same code
until the game is finished. It's a good fit if you're new to game programming, if
you've hit Pico-8's token limit, or if you want something simpler than Love2D.

It's not a fantasy console and it doesn't replace Love2D. It's not the right
engine for big games, 3D games (there are no lights or physics), VR, or mobile
games made only for touch.

**Why Lua:** it is small, widely used in game tools, and powerful enough for a whole
game.

## Updating Nekomata

1. Run `nekomata update` to fetch the latest release. You can also replace the
   `nekomata` binary with a newer one by hand.
2. In each project, run `nekomata refresh`. It updates the files that belong to the
   engine: `NEKOMATA_MANUAL.md`, `manual/`, `meta/nekomata.lua`, `.luarc.json` and
   `NEKOMATA_AGENTS.md`.
3. After an update to a new major version, such as from 3 to 4, read the changelog's
   "Breaking changes", and see [Migrating old projects](migrating.md).

Earlier versions of the installer used `~/.neko/bin/`. If the installer finds
a copy there, it tells you how to remove it, so that only one `nekomata` is on
`PATH`.

### What `refresh` changes

`refresh` asks before it changes a file. Pass `--yes` to skip the questions, or
`--dry-run` to see what would change without writing anything. The manual is one
question, however many files it has.

- It creates `AGENTS.md` and `CLAUDE.md` when they're missing, but never overwrites
  them. See [Coding agents](coding-agents.md#the-agent-files).
- It never touches `main.lua` or `.gitignore`.
- In `manual/`, it also removes files that an older Nekomata wrote and this version
  no longer has. It knows them by their first line, "Generated by nekomata". Files
  without that line are yours: `refresh` keeps them, and tells you when one has the
  name of a chapter of the manual.
- It changes no workflow. When a workflow of your project
  [checks it on GitHub](github.md#checking-a-game-on-github) and none releases it,
  `refresh` prints the job that
  [releases its new versions](github.md#releasing-a-game-on-github), for you to add.
  A workflow of your own that runs `gh release create` counts as releasing the game,
  so `refresh` then prints nothing.

### Going back to the version before

`nekomata update` keeps the binary it replaced in the same folder, named after its
version: `nekomata.v2.0.0.bak` (`nekomata.exe.v2.0.0.bak` on Windows). It keeps only
the most recent one. To go back, move it over the current binary. With the default
install folder, on Linux and macOS:

```sh
mv ~/.local/bin/nekomata.v2.0.0.bak ~/.local/bin/nekomata
```

On Windows:

```powershell
Move-Item -Force "$env:USERPROFILE\.local\bin\nekomata.exe.v2.0.0.bak" "$env:USERPROFILE\.local\bin\nekomata.exe"
```

## Feedback and Issues

Open a [GitHub issue](https://github.com/nekomata-engine/nekomata/issues/new/choose)
for feedback, requests and bugs. Search first, so that nobody reports the same thing
twice.
