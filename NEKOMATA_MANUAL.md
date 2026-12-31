<img alt="Nekomata Engine logo - Rapid 2D Prototyping" src="https://raw.githubusercontent.com/nekomata-engine/nekomata/main/docs/images/card-logo.png" />

# Nekomata - Simple 2D Game Engine for Rapid Prototyping

Nekomata is a 2D game engine for making pixel art games in **Lua** 5.5. It features
live reload, single-command cross-platform export, and a pause menu with input
remapping built in.

**Links:** [GitHub](https://github.com/nekomata-engine/nekomata)

## Install

**Linux, macOS:**

```sh
curl -fsSL https://github.com/nekomata-engine/nekomata/raw/main/scripts/install.sh | sh
```

**Windows (PowerShell):**

```powershell
irm https://github.com/nekomata-engine/nekomata/raw/main/scripts/install.ps1 | iex
```

The installer fetches the latest release from GitHub, verifies its SHA-256
checksum, and installs `nekomata` to `~/.local/bin/` (`%USERPROFILE%\.local\bin\`
on Windows). On Windows it adds that folder to your user `PATH`. On Linux and
macOS it leaves your shell profile alone: if the folder isn't on `PATH` yet, it
prints the `export PATH=...` line to add yourself.

Earlier versions of the installer used `~/.neko/bin/`. If the installer finds
a copy there, it tells you how to remove it, so only one `nekomata` is on `PATH`.

Manual download:
[GitHub Releases](https://github.com/nekomata-engine/nekomata/releases/latest)

Latest release: **v4.4.0**.

[View the changelog.](https://github.com/nekomata-engine/nekomata/blob/main/CHANGELOG.md)

![The title NEKOMATA in big colored letters over a spinning cube with nekomata's cat on every side, ginger with a blue flame on each of its two tails, with small colored boxes flying around it and stars behind](https://raw.githubusercontent.com/nekomata-engine/nekomata/main/docs/images/demo.gif)

## Features

- **Live reload.** `nekomata dev` watches your code and assets; saves apply without
  losing game state. Tweak a sprite in your editor and see it update instantly.
- **One-command export.** `nekomata export` packages your game for Linux, macOS,
  Windows, the web, and Android.
- **Pause menu, free.** Built-in pause menu with sfx and music volume,
  fullscreen toggle, and per-game keyboard + gamepad remapping.
- **Easy save data.** One function to save and load your game state as a Lua
  table.
- **Small, fixed API.** You can't do everything, but you've got what you need to
  make a great 2D game.
- **Constraints to inspire creativity.** 320x180 default resolution, 16x16
  default sprite grid, a single `sprites.png` for textures.
- **Works with coding agents.** Every project carries guidance for coding
  agents, and you choose whether they coach you or write the code. See
  [Working with Coding Agents](#working-with-coding-agents).

Synth sound effects, songs and sprite animations are authored in the
built-in [tools window](#tools); bring your own sprite editor, map editor and
`.wav` sound tools.

![Menu preview showing Continue, Settings, Clear Save Data, Reset Game, and Quit options](https://raw.githubusercontent.com/nekomata-engine/nekomata/main/docs/images/menu.png)

## Hello, Nekomata

Bootstrap a project and start it in dev mode:

```sh
nekomata init my_game
cd my_game
nekomata dev
```

`init` writes a starter project: `main.lua` with `_init` / `_update` /
`_draw` stubs, Lua LSP support, a copy of these docs and guidance for coding
agents (see [Working with Coding Agents](#working-with-coding-agents)).
[Project Layout](#project-layout) lists every file.

Edit `main.lua`, save, and the running game picks up the change without
restarting or losing state. Drawing "Hello, Nekomata!" looks like:

```lua
function _draw(_dt)
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("Hello, Nekomata!", 10, 10, gfx.COLOR_WHITE)
end
```

## Updating Nekomata

Replace the `nekomata` binary with a newer release, or run `nekomata update` to fetch
the latest. Then run `nekomata refresh` inside a project to refresh the LSP type
stubs and embedded docs (`meta/nekomata.lua`, `.luarc.json`, `NEKOMATA_MANUAL.md`,
`NEKOMATA_AGENTS.md`). It creates `AGENTS.md` and `CLAUDE.md` when they're
missing but never overwrites them, and it won't touch `main.lua` or `.gitignore`.
See [Working with Coding Agents](#working-with-coding-agents) for those files.

When a workflow of your project [checks it on GitHub](#checking-a-game-on-github)
and none releases it, `refresh` also prints the job that
[releases its new versions](#releasing-a-game-on-github), for you to add. It
changes no workflow. A workflow of your own that runs `gh release create` counts
as releasing the game, so it turns the hint off.

`nekomata update` keeps the binary it replaced next to the new one, in the same
folder, named after its version: `nekomata.v2.0.0.bak`
(`nekomata.exe.v2.0.0.bak` on Windows). Only the most recent backup is kept. To
go back, move it over the current binary. With the default install folder:

```sh
mv ~/.local/bin/nekomata.v2.0.0.bak ~/.local/bin/nekomata
```

```powershell
Move-Item -Force "$env:USERPROFILE\.local\bin\nekomata.exe.v2.0.0.bak" "$env:USERPROFILE\.local\bin\nekomata.exe"
```

## Feedback and Issues

Open a [GitHub issue](https://github.com/nekomata-engine/nekomata/issues/new/choose)
for feedback, requests, and bugs. Search first to avoid duplicates.

## Goals and non-goals

Nekomata is for rapid 2D pixel-art prototyping in Lua. It's a great fit if you want
to quickly try out an idea, if you're new to game programming, if you've hit
Pico-8's token limit, or if you want something simpler than Love2D.

A 2D game can also draw simple 3D, with a
[triangle batch](#3d-with-a-triangle-batch). There are no lights, model files or
3D physics.

It is **not** a fantasy console or a Love2D replacement. Games export to
Android, but it isn't built for touch-first mobile games or VR, nor for
medium-to-large polished games.

**Why Lua:** small, widely used in game tooling, and powerful enough to stay out
of your way.

## Project Layout

An Nekomata game is either a single `.lua` file or a directory with a `main.lua` in
it. Additional `.lua` files anywhere under the project root can be loaded with
stock Lua's `require`. Optional assets live alongside the source code. Here's
what a folder structure could look like for a multi-file project:

```
my_game/
  main.lua           -- required: your game's entry point
  .luarc.json        -- written by init, updated by refresh: Lua LSP settings
  .gitignore         -- written by init
  .zed/
    tasks.json       -- written by init --editor zed, then yours: nekomata's commands as Zed tasks
  .github/
    workflows/
      check.yml      -- written by init --github, then yours: checks and releases the game on GitHub
  .nekomata-version  -- written by init --github, then yours: the version GitHub checks the game on
  meta/
    nekomata.lua     -- written by init, updated by refresh: API type stubs
  NEKOMATA_MANUAL.md -- written by init, updated by refresh: this manual
  NEKOMATA_AGENTS.md -- written by init, updated by refresh: guidance for coding agents
  AGENTS.md          -- written by init, then yours: your notes for agents (see Working with Coding Agents)
  CLAUDE.md          -- written by init, then yours: points Claude Code at AGENTS.md
  sprites.png        -- optional: 16×16 sprite sheet (PNG with alpha)
  sprites/
    edits.lua        -- optional: the sheet editor's cell edits (see Sheet editor)
  palette.png        -- optional: custom palette (1px tall, one color per pixel)
  palette/
    edits.lua        -- optional: palette edits, recoloring the art (see Palette edits)
  font.png           -- optional: custom font (bake with `nekomata font bake`)
  sends.lua          -- optional: the synth's reverb and delay settings (see Sends settings)
  sends/
    cave.lua         -- optional: another space for them, synth.space("cave") (see Spaces)
  enemies.lua        -- optional: require "enemies"
  data/
    level.json       -- optional: JSON data, loadable with `neko.read_json("level.json")
    dialog.txt       -- optional: text data, loadable with `neko.read_text("dialog.txt")
  scenes/
    main_menu.lua    -- optional: require "scenes.main_menu" - source code can be in folders
  images/            -- optional: .png images of any size, file stems become image names
    title.png
  sfx/               -- optional: .wav files, file stems become sample names (see Samples)
    jump.wav
    coin.wav
  music/             -- optional: .ogg/.mp3/.wav/.flac, file stems become track names
    overworld.ogg
    boss.ogg
  shaders/           -- optional: post-process GLSL shaders (advanced; see Shaders)
    crt.fs           -- desktop GLSL 330
    crt_es.fs        -- web + Android + Linux ARM GLSL ES 100
```

`require "name"` resolves to `name.lua` in the project root, falling back to
`name/init.lua` if that misses. Dotted names (`require "world.tiles"`) become
slash-separated paths. The same lookup works inside a fused / exported build, so
multi-file projects ship as a single binary or `.neko` with no extra config.

Run with:

- `nekomata init path/to/new_game` bootstraps a project: `main.lua` (with
  `_init` / `_update` / `_draw` stubs), `.luarc.json` and `meta/nekomata.lua`
  (the API type stubs) for Lua LSP support, `.gitignore`, `NEKOMATA_MANUAL.md`
  (a copy of these docs), guidance for coding agents (see
  [Working with Coding Agents](#working-with-coding-agents)), and empty `sfx/`,
  `music/`, `data/`, `images/` folders.
  Run it again in an existing project to add the files it lacks; it never
  overwrites one. `--editor zed` also adds nekomata's commands to the Zed code
  editor (see [Zed tasks](#zed-tasks)), and `--github` adds the workflow that
  checks and releases your game on GitHub (see
  [Checking a game on GitHub](#checking-a-game-on-github)).
- `nekomata dev path/to/my_game` for live-reload development (script, sprites,
  images and sfx reload on save; [Reset](#reset) re-runs `_init`).
- `nekomata run path/to/my_game` to run without live-reload.
- `nekomata check path/to/my_game` runs the game without a window and exits
  non-zero on its first script error: `_config`, `_init`, then 60 frames
  (`--frames N` for more) of `_update` and `_draw` at a fixed 1/60 s. The
  error prints as in `nekomata dev`, followed by the frame it happened in.
  Nothing is drawn (`gfx.get_px` and `gfx.get_spr_px` read nil) and no
  button is pressed, so a clean check means the game runs, not that it plays
  right. The game runs as under `nekomata dev` (`neko.IS_DEV` is true), on a
  save of its own that starts empty, so your saved game is never touched.
  Loading the game, `_config`, `_init`, or any one `_update` or `_draw`,
  running over 10 seconds fails as a hang, also when it's stuck inside one call
  such as `os.execute`. All checks share that save, so a check waits for one
  that already runs. Takes a `.neko` bundle too.
  `--report FILE` also writes the result to `FILE` as JSON, for a program
  that marks errors in your code. `status` is `"ok"`, `"script_error"` or
  `"not_run"` (no game there to check). A script error has a `phase`
  (`"load"`, `"_config"`, `"_init"`, `"_update"` or `"_draw"`), a `message`,
  and the full path of the `file` and the `line` it happened on, both `null`
  when it has none, as for a hang. A check that is killed writes no file.
- Pass `--fullscreen` to `nekomata dev` or `nekomata run` (or to an exported
  game, `./my_game --fullscreen`) to launch fullscreen, overriding the player's
  saved preference for that run only; the saved setting is left unchanged.
  Useful for launchers.
- `nekomata tools [path]` opens the Nekomata tools window (instrument and
  song editors, palette, sheet editor, animation editor, save inspector).
  Pass an instrument, song or animation file to open it right away, as in
  `nekomata tools path/to/my_game/songs/boss.lua`.
  See the **Tools** section below.
- `nekomata lsp` is for your code editor to run, not you: it marks script
  errors, completes asset names, shows your images and your palette's colors and
  opens files in the tools window. See
  [Nekomata in your code editor](#nekomata-in-your-code-editor).
- `nekomata migrate [path]` brings a project's files up to date: it moves its
  patch files from before instruments into `instruments/` as instrument files,
  turns its patterns' step slides into `PSL` glides, writes a song file
  for each pattern file, lists the song files whose phrases use the
  `HOP` that used to jump within a phrase, and turns a song file's `loop`
  into a loop back marker. See
  [Migrating from patches](#migrating-from-patches),
  [Migrating from the step slide](#migrating-from-the-step-slide),
  [Migrating from patterns](#migrating-from-patterns),
  [Migrating from the in-phrase HOP](#migrating-from-the-in-phrase-hop) and
  [Migrating from `loop`](#migrating-from-loop).
- `nekomata bounce [path] [instrument]` bounces instruments to WAV files: each
  `instruments/<name>.lua` becomes `sfx/<name>.wav`. See
  [Bouncing instruments](#bouncing-instruments). With `--song <name>` it
  bounces a song instead, to `bounces/<name>/`. See
  [Bouncing songs](#bouncing-songs).
- `nekomata export path/to/my_game` packages a game for distribution: a zip
  for each desktop platform and the web, an Android APK, and a portable `.neko`
  bundle. See [Export](#export).
- `nekomata share path/to/my_game` prints a link to the form that puts a game on
  nekomata's website. See [Nekomata's website](#nekomatas-website).

Running the binary with no arguments at all (double-clicking it, or launching a
`.desktop` file) opens a small drop window. Drop a project folder or a `.lua`
file onto it and Nekomata runs it like `nekomata run`.

You can also run Nekomata commands without a path to have them run in the current
directory, like `nekomata dev` or `nekomata export`.

### Checking a game on GitHub

If your game is in a GitHub repository, GitHub can check it on every pull
request, and release its new versions. Run this in the project's folder, whether
the project is new or not:

```sh
nekomata init --github
```

It writes `.github/workflows/check.yml`, with the job below and the one of
[Releasing a game on GitHub](#releasing-a-game-on-github), and
`.nekomata-version`, with the version of Nekomata you run (not from a development
build). Both are yours to edit: nothing overwrites them, and a file that is
already there is skipped. A game that another workflow of yours checks gets no
second one, and a game that releases itself with `gh release create` gets the
check job alone. If the version in `main.lua` is missing, isn't three numbers, or
is a finished one that the first push would release, it says so.

GitHub only reads workflows at the root of a repository. In a subfolder of one,
`init --github` writes neither file: add the workflow at the root by hand, with
the `folder` setting below.

To write it by hand, add `.github/workflows/check.yml`:

```yaml
name: check
on:
  pull_request:
  push:
    branches: [main]
permissions:
  contents: read
jobs:
  check:
    uses: nekomata-engine/nekomata/.github/workflows/game-check.yml@main
```

It installs Nekomata, runs `./run_tests.sh` if your repository has one, then
`nekomata check` on the game. The version it installs is the one in a file named
`.nekomata-version`, such as `4.2.0`, or the latest release without that file.
Change that version when you update Nekomata.

Two settings go under `with:`, below `uses:`, when you need them:

```yaml
    with:
      folder: game
      more: |
        nekomata check --frames 1500 play_through.lua
        nekomata check sounds
```

- `folder` is where `main.lua`, `run_tests.sh` and `.nekomata-version` are, if
  they aren't at the root of the repository.
- `more` is more commands to run, one per line, from that folder.

### Releasing a game on GitHub

GitHub can also release your game: when you merge a new version number, it tags
that commit and publishes a release. Write the version in your code, on a line
such as `VERSION = "1.2.3"`. A new project starts with `0.1.0-dev` in `main.lua`,
which isn't released: drop `-dev` when the version is finished.

`nekomata init --github` writes the job that does it. If you have a
`.github/workflows/check.yml` without it, add it there. `needs` is the name of
the job that checks the game:

```yaml
  release:
    needs: check
    permissions:
      contents: write
    uses: nekomata-engine/nekomata/.github/workflows/game-release.yml@main
    with:
      version_file: main.lua
```

It runs after the `check` job, so a version that fails its checks isn't released.
On a pull request it releases nothing and says in its summary what a merge would
release. On the main branch it releases the version if `v1.2.3` isn't a tag yet,
so the first merge after you add the job releases the version you have now, unless
you have tagged it.

- `version_file` is the file with the version. The first `version = "1.2.3"` in it
  counts, in capitals or not. Without this setting, it is `main.lua`.
  A version such as `1.3.0-dev` is never released.
- `name` goes before the version in the release's title. Without it, that is the
  repository's name.
- `notes` is the folder of your release notes, `docs/releases` unless you set it.
  For version 1.2.3 it reads `1.2.3.md` there. Without that file, the notes are
  GitHub's list of the pull requests merged since the last release.

The release has your code but no builds: `nekomata export` makes those.

### Zed tasks

`nekomata init --editor zed` also writes `.zed/tasks.json`, so you can start
nekomata's commands from the [Zed](https://zed.dev) code editor. In a project
you already have, run it in the project's folder: it adds the tasks file (and
anything else `init` writes that is missing) and changes no existing file.

In Zed, run **task: spawn** from the command palette and pick one:

- `nekomata dev`, `nekomata run`, `nekomata check`, `nekomata tools`,
  `nekomata export` and `nekomata refresh` work on the project. They run in the
  folder that is open in Zed, not in the project of the file you are editing.
  So open the project's own folder: from a folder above it, they find no game.
- `nekomata run (open file)` and `nekomata check (open file)` take the file you
  are editing as a single-file game. Zed lists them only while a file is open,
  and they read the file from disk, so save it first.

The tasks use the `nekomata` on your `PATH`, even when the [plug-in](#zed)'s
`path` setting names another one. To use that one here too, write its full path
as each task's `command`. The file is yours to edit:
`nekomata refresh` never adds or changes it. If the project already has a
`.zed/tasks.json`, `init` leaves it alone and says it skipped it; delete it and
run the command again to get nekomata's.

### Nekomata in your code editor

`nekomata lsp` is a language server: a program your code editor starts and
talks to while you work. It gives your code editor:

- the script errors [a check finds when you save](#script-errors-when-you-save)
  and those [of a running game](#errors-of-a-running-game), marked in the code;
- [completion of asset names](#asset-names);
- [the image itself](#pictures-of-images) beside its name;
- [the project's color](#colors-beside-gfxcolor_) beside each `gfx.COLOR_*`;
- [a way to open](#opening-a-file-in-the-tools-window) instrument, song and
  animation files in the tools window.

It runs beside lua-language-server, which gives completion and docs for
Nekomata's API, and doesn't replace it.

It works in projects made with `nekomata init`: a file belongs to the nearest
folder above it that has both `main.lua` and `meta/nekomata.lua`. Other files,
such as a LÖVE project's or a single-file game, are left alone.

To set it up, see [Zed](#zed), [VS Code](#vs-code), [Neovim](#neovim) or
[Connecting another code editor](#connecting-another-code-editor).

#### Script errors when you save

When you save one of a project's Lua files, `nekomata lsp` runs `nekomata check`
on the project and marks the script error on its line, in the file it comes
from. The mark says in which phase the error happened, such as
`_update: attempt to index a nil value`, and goes away once a check passes. A
game that hangs is marked at the top of `main.lua`.

- A check runs your game's code on every save. It stops at the first error, so
  one error is marked at a time.
- Saving again replaces a check that is still running.
- The setting `checkOnSave` turns the check on save off. It's on by default.

#### Errors of a running game

A check never presses a button, so it misses errors that need one. While
`nekomata dev` runs on the project, the script error of the running game is
marked too, as soon as it happens and without saving a file. It doesn't matter
where you started the game: a terminal of its own works.

- The mark goes away when live reload or a reset (F5) fixes the error, and when
  the game closes or crashes.
- Several games on the same project each have their error marked. An error a
  check finds too is marked once.
- Like the error the game shows on its screen, the mark stays while the code is
  unchanged, even if the error happened only once.
- It works with `checkOnSave` off too. Games started with `nekomata run` and
  exported games are never marked.

#### Asset names

`nekomata lsp` completes the names of a project's files while you type
them. The list opens when you type the quote, or when you ask your code editor
for completion inside the string:

| Where | What is offered |
|---|---|
| the image name in `gfx.img`, `gfx.img_ex`, `gfx.img_sspr`, `gfx.img_sspr_ex`, `gfx.img_size` and `gfx.has_img` | the images in `images/` |
| the `image` field in the options of `gfx.tri_batch` | the images in `images/` |
| the track in `music.play`, `music.loop` and `music.play_ex` | the tracks in `music/` |
| a `sample` field, as in `{ sample = "jump" }` | the sounds in `sfx/` |

A file you add is in the list the next time it opens, without restarting
anything. Only a name written right there is completed, not one inside a longer
expression such as `gfx.img(hurt and "hero_hurt" or "hero")`.

The name of an instrument file in `require "instruments.jump"` comes from
lua-language-server, which completes every module of the project. Without it,
nothing completes there.

Each name is listed with its file, such as `images/title.png`. If words from
your code are listed among the names, the project's `.luarc.json` is from an
older engine: `nekomata refresh` updates it, and lua-language-server then stops
offering them.

#### Pictures of images

In VS Code and Zed, an image name shows the image itself:

- **while you pick it**, beside the completion list. In VS Code, press
  **Ctrl+Space** once while the list is open: it keeps that panel closed until
  you do, and then remembers it.
- **when you hover** over a name already written in one of the image calls above,
  as in `gfx.img("title", 0, 0)`.

It is the image as your game draws it, with your
[palette edits](#palette-edits-paletteeditslua). Small images are drawn larger,
with whole pixels, and large ones smaller, to fit in 320x180. A photo or a noisy
image can be smaller still. After you change the image or the palette, the next
picture is the new one.

An image that can't be read, or with a side over 4096 pixels, has no picture. Its
name still completes.

Neovim shows no pictures: its completion and hover windows hold only text.

#### Colors beside `gfx.COLOR_*`

`nekomata lsp` gives your code editor the color of each `gfx.COLOR_*` in
the code, to show as a swatch beside it. It is the color your game draws: the
constant's slot in your [`palette.png`](#custom-palettes-palettepng) with its
[palette edits](#palette-edits-paletteeditslua), or in Pico-8's palette without
one.

- A constant whose slot your palette doesn't have gets no swatch.
  `gfx.COLOR_TRUE_WHITE` is always white.
- Swatches only show a color. Picking another one in your code editor doesn't
  change the code or the palette.
- After you change the palette, the new colors come the next time your code
  editor asks for them, usually at your next edit.
- Neovim shows them from version 0.12.

#### Opening a file in the tools window

In a file right in `instruments/`, `songs/` or `animations/`, `nekomata lsp`
offers the code action **Open in the tools window**. It opens the file in its
tab, in a new window even when one is already open. It opens the file as it's
saved, so save your changes first. Code editors list code actions in their
"quick fix" or "code actions" menu: **Ctrl+.** (**Cmd+.** on macOS) in VS Code
and Zed, and your own key for code actions in Neovim, often `<leader>ca`.

#### Zed

Nekomata's plug-in for Zed starts `nekomata lsp` for you and adds the
[completion snippets](#completion-snippets).
[Its README](https://github.com/nekomata-engine/nekomata/blob/main/editors/zed/README.md)
says how to install it.

#### VS Code

Nekomata's plug-in for VS Code starts `nekomata lsp` for you and adds the
[completion snippets](#completion-snippets) and commands: type `Nekomata` in the
command palette to start `dev`, `run`, `check`, `tools`, `export`, `refresh` or
`init` in VS Code's terminal. In a folder you haven't trusted, nothing is checked
when you save.

Install it from the
[VS Code Marketplace](https://marketplace.visualstudio.com/items?itemName=nekomata-engine.nekomata),
or from [Open VSX](https://open-vsx.org/extension/nekomata-engine/nekomata)
for VSCodium and other code editors built on VS Code.
[Its README](https://github.com/nekomata-engine/nekomata/blob/main/editors/vscode/README.md)
has the steps and the settings.

#### Neovim

Nekomata's plug-in for Neovim 0.11 or newer starts `nekomata lsp` for you, adds
the [completion snippets](#completion-snippets), and has a command for each of
`dev`, `run`, `check`, `tools`, `export`, `refresh` and `init`, such as
`:NekomataDev`. They run in a terminal inside Neovim, on the project of the open
file. For a single-file game, use `:NekomataRun %` and `:NekomataCheck %`.
Its repository, [nekomata.nvim](https://github.com/nekomata-engine/nekomata.nvim),
says how to install it.

#### Connecting another code editor

Any code editor that can run a language server works. Give it:

- the command `nekomata lsp`, for Lua files, with the project's folder as the
  root. It talks over standard input and output.
- to turn the check on save off, `{ "checkOnSave": false }` as the
  initialization options. A code editor that sends changed settings to a
  running server (`workspace/didChangeConfiguration`) can also set
  `nekomata.checkOnSave` there, without a restart.
- to get [pictures of images](#pictures-of-images), `"pictures": true` in the
  initialization options. Ask only if your code editor draws images in Markdown
  whose address is a `data:` URL: another one shows the data as text.

In Neovim 0.11 or newer, without the [plug-in](#neovim), that is this in your
`init.lua`:

```lua
vim.lsp.config("nekomata", {
  cmd = { "nekomata", "lsp" },
  filetypes = { "lua" },
  root_markers = { "meta/nekomata.lua" },
  -- init_options = { checkOnSave = false },
})
vim.lsp.enable("nekomata")
```

### Completion snippets

Nekomata's editor plug-ins offer short pieces of Lua as you type. Type `neko`
in a Lua file, pick one, and press Tab to go through its blanks. Each one runs
as it is inserted, and keeps working through
[live reload](#writing-reload-friendly-scripts).

| Type | To insert | Where |
|---|---|---|
| `nekoconfig`, `nekoinit`, `nekoupdate`, `nekodraw` | a [callback](#callbacks) | the top level of `main.lua` |
| `nekomodule` | a module for one kind of object, with `new` and `update` | a new file |
| `nekotimer` | something that happens every 2 seconds ([timer](#util)) | `_update` |
| `nekocooldown` | an action on a held button, with a [cooldown](#util) | `_update` |
| `nekomachine` | a [state machine](#util) with one state | the top level of a file |
| `nekostate` | one more state | the table of a state machine |
| `nekomenu` | a [pause menu item](#neko) | the top level of a file |
| `nekosave` | `neko.save` with one value from `State` | where there is something new to keep |
| `nekoload` | the saved value, or a default on the first run | `_init`, after `State` is set |
| `nekosfx` | a [synth](#synth) sound effect | where it happens |
| `nekomusic` | a [music](#music) file on a loop | `_init` |
| `nekosong` | a synth [song](#song) on a loop | `_update` |

Your code editor offers them in every Lua file, in a Nekomata project or not,
which is why their names all start with `neko`. They come with the plug-in, not
with `nekomata lsp`: a code editor you
[connect by hand](#connecting-another-code-editor) doesn't have them. The plug-in
for [Zed](#zed) does, and so do the ones for [VS Code](#vs-code) and
[Neovim](#neovim), in Neovim through your snippet plug-in.

## Working with Coding Agents

Every project carries guidance for coding agents, so an agent that opens the
folder already knows the engine's API, the live reload rules and the project
files, and where in this manual to read more. Any agent that reads `AGENTS.md`
picks it up.

### The agent files

`nekomata init` writes three files, and `nekomata refresh` creates any that are
missing:

- `NEKOMATA_AGENTS.md` is the engine's guidance for your engine version.
  `refresh` rewrites it, so don't edit it.
- `AGENTS.md` is yours: notes on your game (what it is, its scenes and
  modules, its art direction, the conventions it keeps) and its `Mode:` line.
  Nekomata never rewrites it. It sends agents to `NEKOMATA_AGENTS.md` first.
- `CLAUDE.md` holds one line, `@AGENTS.md`, so Claude Code reads the same
  notes.

If the project already had an `AGENTS.md` or `CLAUDE.md`, `init` and `refresh`
leave it alone and print the line to add when it doesn't lead to
`NEKOMATA_AGENTS.md`: `Read NEKOMATA_AGENTS.md first.` in `AGENTS.md`, or
`@AGENTS.md` in `CLAUDE.md`.

### Working mode

A `Mode:` line in `AGENTS.md` sets how agents help:

- `Mode: coach`: the agent lays out the approach in steps, names the engine
  functions to use and the manual sections to read, and leaves your files for
  you to change. Its snippets stay at a few lines. Asked to review your code, it
  points at bugs by line. Coach mode suits learning: you write every line of
  the game yourself, with someone to ask.
- `Mode: code`: the agent writes and edits the game's code.

A new project has no `Mode:` line, so the first agent session asks which you
want and writes your answer into `AGENTS.md`. Ask for the other mode for one
task ("just hints for this one") and it holds for that task; say "from now
on…" and the agent rewrites the line. You can also edit the line yourself.

### How agents check their work

- `nekomata check` after each change runs `_config`, `_init` and 60 frames
  without a window, and fails on the first script error. It holds no buttons
  and draws nothing, so it shows the game runs, not that it plays right.
- To reach code behind a button press, the agent runs `nekomata dev` and sends
  keys through the operating system: `xdotool` on X11, `ydotool` on Wayland,
  `osascript` on macOS, `SendKeys` from PowerShell on Windows. The keys go to
  the focused window, and an unfocused game pauses (`pause_on_focus_lost` in
  `_config`), so the game window needs focus.
- While you play, the agent reads `nekomata dev`'s terminal output: reloads,
  `print` lines and Lua errors all land there.
- With `lua-language-server` installed, it lints the project against
  `meta/nekomata.lua`.

## Lua API

**Philosophy:** keep it simple, name things clearly, and prefer fixed function
signatures.

**Style**: for Lua, 2 spaces indent with `snake_case` for locals, function
names, and table fields. `SCREAMING_SNAKE_CASE` for file-scope constants
(`local TICK = 0.12`, `gfx.COLOR_*`). Cross-frame globals are **`Capitalized`**.
The canonical game-state container is `State`, set inside `_init`. Module
imports kept as globals are `Player = require("player")`. Engine API (`gfx`,
`input`, `music`, `synth`, `song`, `effect`, `net`, `neko`, `util`, `anim`) stays
lowercase. A lint flags lowercase globals as a missing `local`: see
[Catching stray globals](#catching-stray-globals).

[View the Lua 5.5 docs for full language reference.](https://www.lua.org/manual/5.5/)

### Cheatsheet

```lua
-- Engine info / config

neko.GAME_W
neko.GAME_H
neko.SPRITE_SIZE
neko.PLATFORM -- "web" | "android" | "macos" | "linux" | "windows" | "unknown"
neko.IS_DEV
neko.IS_RELEASE
neko.VERSION -- the engine's version as text, such as "4.4.0"
neko.elapsed
neko.measure_text(text, scale?, spacing?)
neko.save(t)
neko.load()
neko.read_json(path) -- read data/<path> as a Lua table
neko.read_text(path) -- read data/<path> as a string
neko.to_json(t) -- serialize a Lua table to a JSON string (same shape rules as neko.save)
neko.menu_item(label, callback) -- up to 3; an existing label is replaced in place; callback `return true` keeps menu open
neko.clear_menu_items()
neko.toggle_fullscreen() -- flips fullscreen, returns the new state as bool
neko.is_fullscreen()
neko.quit() -- terminate the main loop (no-op visually on web)
neko.debug.set(key, value) -- show a row on the debug overlay (dev mode only)
neko.debug.get(key) -- the row's text, or nil

-- Lifecycle callbacks

_config()
_init()
_update(dt)
_draw(dt)

-- Graphics

gfx.clear(color)
gfx.camera(x?, y?) -- shift drawing by a world position for this _draw; no args = origin
gfx.text(text, x, y, color, alpha?)
gfx.text_ex(text, x, y, scale, rotation, color, alpha, spacing)
gfx.rect(x, y, w, h, color, alpha?)
gfx.rect_fill(x, y, w, h, color, alpha?)
gfx.rect_ex(x, y, w, h, thickness, color, alpha?)
gfx.circ(x, y, r, color, alpha?)
gfx.circ_fill(x, y, r, color, alpha?)
gfx.circ_ex(x, y, r, thickness, color, alpha?)
gfx.line(x1, y1, x2, y2, color, alpha?)
gfx.line_ex(x1, y1, x2, y2, thickness, color, alpha?)
gfx.tri(x1, y1, x2, y2, x3, y3, color, alpha?)
gfx.tri_fill(x1, y1, x2, y2, x3, y3, color, alpha?)
gfx.px(x, y, color, alpha?)
gfx.get_px(x, y) -- read screen pixel: r, g, b, palette_index; expensive on web
gfx.spr(index, x, y, alpha?)
gfx.spr_batch(index, positions) -- one sprite at many {x1, y1, x2, y2, ...}
gfx.spr_ex(index, x, y, flip_x, flip_y, rotation, tint, alpha)
gfx.spr_batch_ex(index, positions, flip_x, flip_y, rotation, tint, alpha)
gfx.tri_batch(triangles, options?) -- 3D triangles, {x, y, distance, u, v, (three times) color, ...}
gfx.get_spr_px(index, x, y) -- read sprite-sheet pixel: r, g, b, palette_index
gfx.sspr(sx, sy, sw, sh, dx, dy, alpha?)
gfx.sspr_ex(sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha)
gfx.img(name, x, y, alpha?) -- draw images/<name>.png
gfx.img_ex(name, x, y, flip_x, flip_y, rotation, tint, alpha)
gfx.img_sspr(name, sx, sy, sw, sh, dx, dy, alpha?)
gfx.img_sspr_ex(name, sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha)
gfx.img_size(name) -- w, h, or nil, nil
gfx.has_img(name)
gfx.shader_set(name)
gfx.shader_uniform(name, value)

-- Palette (PICO-8, 16 colors)

gfx.COLOR_BLACK, gfx.COLOR_DARK_BLUE, gfx.COLOR_DARK_PURPLE, gfx.COLOR_DARK_GREEN
gfx.COLOR_BROWN, gfx.COLOR_DARK_GRAY, gfx.COLOR_LIGHT_GRAY, gfx.COLOR_WHITE
gfx.COLOR_RED,   gfx.COLOR_ORANGE,    gfx.COLOR_YELLOW,     gfx.COLOR_GREEN
gfx.COLOR_BLUE,  gfx.COLOR_INDIGO,    gfx.COLOR_PINK,       gfx.COLOR_PEACH

-- Off-palette pure (255,255,255). Identity tint for spr_ex / sspr_ex.
gfx.COLOR_TRUE_WHITE

-- Sound

music.play(name)
music.loop(name)
music.stop()
music.play_ex(name, volume, pitch, pan, loop)
music.mutate(volume, pitch, pan)

-- Synth (generated tones, and .wav files as samples)

synth.sfx(opts)   -- start a voice on the SFX bus, returns id
synth.music(opts) -- start a voice on the Music bus, returns id
synth.stop(id)
synth.stop_all()
synth.is_playing(id) -- true while the voice still sounds
synth.set_freq(id, hz)
synth.set_volume(id, vol)
synth.set_pan(id, pan) -- move a voice left (-1) or right (1) of its instrument's pan
synth.space(name) -- switch the sends to the space sends/<name>.lua
synth.space()     -- back to the default space, sends.lua

-- opts: freq, volume, reverb, delay_send, pan, and one part's fields or parts = { part, part }
-- part: model, harmonics, timbre, morph, dx7, words, filter, cutoff,
--       resonance, amp, aux, low_pass_gate, gate_decay, gate_color,
--       shape, attack, hold, decay, sustain, release, slide, slide_ms,
--       transpose, detune, pin, delay, pan (all optional)
synth.VA, synth.WAVESHAPING, synth.FM2, synth.FORMANT,           -- model
synth.ADDITIVE, synth.WAVETABLE, synth.CHORDS, synth.SPEECH       -- model
synth.SWARM, synth.FILTERED_NOISE, synth.PARTICLE                -- model
synth.STRING, synth.MODAL                                        -- model
synth.BASS_DRUM, synth.SNARE, synth.HI_HAT, synth.RIDE           -- model
synth.SIX_OP                                                     -- model
synth.VA_VCF, synth.PHASE_DISTORTION, synth.WAVE_TERRAIN         -- model
synth.STRING_MACHINE, synth.CHIPTUNE                             -- model
synth.LOWPASS, synth.HIGHPASS, synth.BANDPASS, synth.NOTCH       -- filter
synth.AHD, synth.ADSR, synth.DRUM                                -- shape

-- Song (rows of chains of phrases, up to 8 tracks, Music bus)

song.compile(data)            -- returns handle; data: bpm, instruments, phrases, chains, rows (+ loop_start, loop_back, stop)
song.play(handle, row?)       -- from 0-based row (default 0), at once
song.jump(handle, row)        -- to 0-based row at the playing row's end
song.stop(handle)
song.stop_all()
song.row(handle)              -- 0-based row; nothing unless playing
song.position(handle, track)  -- track 0-7: 0-based row, entry, step; row, nil, nil when silent; nothing unless playing

-- Input -- actions

input.pressed(action, player?)     -- player 1-4: only their device; none = anyone's
input.held(action, player?)
input.released(action, player?)
input.mapping_for(action, player?)
input.last_source(player?)
input.joined(player)               -- true while that player has a device
input.clear_players()              -- free every number, e.g. as a join screen opens

input.LEFT, input.RIGHT, input.UP, input.DOWN
input.BTN1, input.BTN2, input.BTN3, input.BTN4
input.L1, input.L2, input.R1, input.R2
input.SELECT
input.SOURCE_KEYBOARD, input.SOURCE_GAMEPAD

-- Input -- analog sticks and triggers

input.stick(n, player?)       -- x, y in -1..1; n = 1 (left) or 2 (right; arrows on keyboard)
input.trigger(n, player?)     -- 0..1; n = 1 (L2) or 2 (R2)

-- Input -- mouse

input.mouse()
input.mouse_delta()
input.mouse_over(x, y, w, h)
input.mouse_held(button)
input.mouse_pressed(button)
input.mouse_released(button)
input.mouse_scroll()
input.set_mouse_visible(visible)
input.mouse_visible()
input.set_mouse_grabbed(grabbed)
input.mouse_grabbed()
input.touch_overlay_visible()

input.MOUSE_LEFT, input.MOUSE_RIGHT, input.MOUSE_MIDDLE

-- Input -- keyboard (bypasses the action keymap; prefer actions for game input)

input.key_held(key)
input.key_pressed(key)
input.key_released(key)

input.KEY_A   .. input.KEY_Z
input.KEY_0   .. input.KEY_9
input.KEY_F1  .. input.KEY_F12
input.KEY_SPACE, KEY_ENTER, KEY_ESCAPE, KEY_TAB, KEY_BACKSPACE, KEY_DELETE
input.KEY_LEFT, KEY_RIGHT, KEY_UP, KEY_DOWN
input.KEY_LSHIFT, KEY_RSHIFT, KEY_LCTRL, KEY_RCTRL, KEY_LALT, KEY_RALT
input.KEY_BACKTICK, KEY_MINUS, KEY_EQUAL
input.KEY_LBRACKET, KEY_RBRACKET, KEY_BACKSLASH
input.KEY_SEMICOLON, KEY_APOSTROPHE, KEY_COMMA, KEY_PERIOD, KEY_SLASH

-- Effects (juice)

effect.hitstop(time)
effect.screen_shake(time, intensity)
effect.flash(time, color)
effect.slow_mo(time, scale)
effect.stop() -- stop all running effects

-- Connections (WebSocket; needs network = true in _config)

net.connect(url, opts?) -- opts: { protocols = { "name", ... } }; returns a connection
conn:events() -- iterate over new events: open, message, close, error
conn:send(s) -- text; true if queued, false if the connection isn't open
conn:send_binary(s)
conn:close(code?, reason?)
conn.status -- "connecting" | "open" | "closing" | "closed"

-- Util -- math

util.clamp(v, lo, hi)
util.sign(v)
util.round(v)
util.approach(current, target, max_delta)
util.lerp(a, b, t)
util.wrap(v, lo, hi)
util.flash(t, hz)
util.remap(v, start_a, end_a, start_b, end_b)

-- Util -- vectors

util.vec_normalize(v)
util.vec_dist(a, b)
util.vec_dist_sq(a, b)
util.vec_from_angle(angle, len)

-- Util -- geometry

util.point_in_rect(p, r)
util.point_in_circ(p, c)
util.rect_overlap(a, b)
util.circ_overlap(a, b)
util.circ_rect_overlap(c, r)

-- Util -- layout (returns new rects, draws nothing)

util.grid(bounds, cols, rows, {gap=, gap_x=, gap_y=})   -- row-major cells
util.vstack(bounds, sizes, {gap=, align=, justify=})    -- top to bottom
util.hstack(bounds, sizes, {gap=, align=, justify=})    -- left to right

-- Util -- camera follow

cf = util.camera_follow{deadzone_w=, deadzone_h=, half_life=, bounds=, w=, h=}
cf:update(tx, ty, dt)   -- follow the target; advance in _update
cf:snap(tx, ty)         -- centre on the target at once, still clamped
gfx.camera(cf.x, cf.y)  -- in _draw

-- Util -- timers and cooldowns (advance in _update with its dt)

t = util.timer(duration)        -- countdown, already running
t:update(dt)                    -- true on the one call it runs out
t:done()                        -- true once it has run out
t:reset(duration?)              -- start over
cd = util.cooldown(duration)    -- starts ready
cd:update(dt)                   -- true on the one call it expires
cd:ready()                      -- true when expired (or never reset)
cd:reset(duration?)             -- start cooling down

-- Util -- stepper (fixed steps on any display; advance in _update)

s = util.stepper(rate)          -- rate in steps a second
s:update(dt)                    -- how many steps to run now, 0 or more
s.progress                      -- 0 up to 1: how far into the next step

-- Util -- state machines (build in module code, never in State)

m = util.state_machine(states, {field=}?) -- states: { name = { enter=, exit=, update=, draw= } }
m:change(owner, name, ...)      -- exit old, set owner.state, enter new (with ...)
m:update(owner, ...)            -- state's update; a returned name changes state
m:draw(owner, ...)              -- state's draw
m:current(owner)                -- the state's name, or nil

-- Animation

anim.frame(a, t)        -- sprite index showing at t seconds
anim.events(a, t0, t1)  -- animation events whose frames start in [t0, t1)
p = anim.player(set)    -- animation player over a table of animations by name
p:play(name, restart?)  -- no-op if already playing, unless restart
p:update(dt)            -- advance by dt * p.speed; returns events crossed
p:spr()                 -- sprite index showing now
p:done(name?)           -- true once a "once" animation (named: that one) has ended
p:playing(name?)        -- true from a play until a "once" animation ends
```

### Compound assignment operators

Nekomata runs each `.lua` source through a tiny preprocessor before handing it to
the Lua VM, adding compound assignment sugar:

| operator | rewrite     |
| -------- | ----------- |
| `+=`     | `x = x + y` |
| `-=`     | `x = x - y` |
| `*=`     | `x = x * y` |
| `/=`     | `x = x / y` |
| `%=`     | `x = x % y` |

```lua
State.score += 1
State.timer += dt
```

Limitations: the rewrite is line-anchored, so `if cond then x += 1 end` is left
as-is (use longhand). The LHS is duplicated verbatim, so `t[f()] += 1` calls
`f()` twice.

The included `.luarc.json` from `nekomata init` declares these as nonstandard
symbols so the lua-language-server does not underline them as syntax errors.

### Callbacks

Define any of these as globals for Nekomata to call them:

- `_init()` — once at start, and on [Reset](#reset). Initialize `State` (and any
  other cross-frame globals) here.
- `_update(dt)` — each frame, before draw. `dt` is seconds since last frame.
- `_draw(dt)` — each frame, after update. `dt` same as above.
- `_config()` — optional. Called **once at startup, before the window opens**;
  must return a config table.

#### `_config`

Supported fields:

- `name`: display name. Drives the window title bar, the macOS `.app` bundle
  directory (`Sprite Example.app`), the Info.plist `CFBundleName` /
  `CFBundleDisplayName`, and (after slugging to ASCII kebab-case) the archive
  filenames + Linux/Windows binary names produced by `nekomata export`. Defaults to
  the project directory name (`examples/spr/main.lua` → "spr"); falls back to
  "Nekomata" if no path is available.
- `pixel_perfect` (default `false`): when `true`, the game renders at integer
  scale multiples only (1×, 2×, 3×, ...) with black letterbox bars filling any
  leftover window space. When `false`, the game scales at any factor that fits
  the window while preserving the game's aspect ratio, so bars only appear on
  the axis with extra room, never distorting the image. The default is `false`
  because at common fullscreen resolutions (720p, 1080p, 4K) the game's 320×180
  native size lands on an integer multiple anyway, and it still looks good in
  windowed mode.
- `game_id`: reverse-DNS string like `com.example.snake`, namespaces
  save data and the macOS bundle identifier, and is the Android package name
  (see [Android](#android)). Required for `neko.save` / `neko.load`; optional
  for a game that never persists anything.
- `icon`: 1-based tile index into `sprites.png`, same indexing as `gfx.spr`.
  The tile is the game window's icon on Linux and Windows. `nekomata export
  --target macos` scales it up into `Resources/AppIcon.icns` inside the `.app`,
  which the Dock and Finder show, and `nekomata export --target android` makes
  it the launcher icon. Optional, defaults to the built-in Nekomata icon.
- `sprite_size` (default `16`): side length, in pixels, of one cell in
  `sprites.png`. Drives `gfx.spr` indexing, the sheet editor's grid, and the
  window-icon slicer. Your `sprites.png` must use a multiple of this value on
  both axes; the window icon falls back to the default when the layout doesn't
  fit. The value also flows into `neko.SPRITE_SIZE` so Lua code can read the
  active cell size. Optional.

  Keep `sprites.png` within **8192px on each axis**. GPUs cap texture dimensions
  (usually 16384 on desktop, but often 8192 or less on web and older hardware);
  a sheet past the limit uploads clamped, so any sprite sourced beyond it
  renders as a black square with no error. If you have hundreds of frames, lay
  them out as a grid of rows rather than one very wide row. Nekomata logs a
  warning at load when a sheet is too large.
- `game_width` (default `320`) and `game_height` (default `180`): override the
  game's render resolution. The internal render target is sized to these
  dimensions; the window upscales to fit, preserving aspect ratio. Tested range
  is roughly 320x180 to 640x360. Outside that, the pause-menu and tools UI are
  pixel-fixed and may overflow at very small sizes or look sparse at very large
  ones. Sprite size (`neko.SPRITE_SIZE`, 16) and the bundled font (5x7) don't
  scale with the resolution, so a 1280x720 game has tiny sprites and tiny text
  relative to the screen. On the web the canvas covers the page and the engine
  letterboxes the game inside it, as in a native window, so non-16:9 /
  non-default games ship correctly with the default shell (no `--web-shell`
  needed) and embed cleanly in itch at any iframe size. A custom shell's canvas
  gets a backing store that follows whatever box its CSS gives the canvas.
  Optional.
- `pause_menu` (default `true`): when `true`, the engine intercepts the
  [pause keys](#shortcuts) (Esc / P / Enter / gamepad Start / Android's Back)
  to open the
  built-in pause overlay. Set to `false` and
  those keys flow through to user code so the game can roll its own menu with
  `neko.menu_item`, `neko.toggle_fullscreen`, `neko.quit`, and the
  `input.key_*` APIs. Disabling also turns off the keyboard remap UI, the Input
  Tester, and gamepad-driven menu nav (sub-views of the same overlay), and
  `neko.menu_item` registrations no longer render. Suitable for keyboard-driven
  prototypes. Optional.
- `initial_fullscreen` (default `false`): when `true`, the game launches
  fullscreen on a player's first run. Only the default: once the player toggles
  fullscreen, their saved choice wins on later launches. Optional.
- `pause_on_focus_lost` (default `true`): when `true`, the game pauses while
  its window is unfocused and resumes when focus returns. The pause is silent
  (no pause menu): `_update` stops, `_draw` keeps running so the last frame
  stays on screen, and desktop audio keeps playing. The gamepad is ignored
  while the window is unfocused whatever this field says.
  Set to `false` for games that should keep running in the background, such as
  idle games. Must be a boolean; any other type is reported as an error and the
  default is kept. On the web, audio is also suspended while the browser tab is
  hidden and resumes when the player returns, whatever this field says.
  Optional.
- `network` (default `false`): network access. Set it to `true` to open
  [connections](#net) with `net.connect`, which raises an error without it. An
  Android export asks for the internet permission only when it's `true`.
  Must be a boolean; any other type is reported as an error and the default is
  kept. Optional.
- `max_fps` (default `60`): the frame cap, the most frames per second the game
  runs. A positive whole number, e.g. `30` or `120`; there is no uncapped value.
  It replaces the old fixed 60 on desktop, and on Android a 120 Hz phone now
  runs at 60 unless the game asks for more. `dt` stays the real frame time, so
  game speed doesn't depend on the cap. Any other value is reported as an error
  and the default is kept. On the web, the game runs a frame on some of the
  browser's display refreshes and skips the rest, keeping the average at the
  cap. Where the refresh rate isn't a multiple of the cap (a 144 Hz monitor at
  60), frames stay on screen for an uneven number of refreshes, which is a
  slight judder; a 60 Hz or 120 Hz display at 60 is smooth. A display or
  browser slower than the cap runs at its own rate. Optional.
- `default_keys` and `default_pad` (default none): the keys and gamepad buttons
  your players start with, before they remap anything. See
  [Default bindings](#default-bindings). Optional.
- `action_names` (default none): what your game calls its actions in the pause
  menu's input screens, which then show only the ones you name. See
  [Action names](#action-names). Optional.
- `touch_buttons` (default none): a list of input actions, e.g.
  `{ input.LEFT, input.RIGHT, input.BTN1 }`, to show as on-screen buttons for
  touch players. Any of the 13 input actions: the d-pad sits bottom-left, the
  `BTN1`–`BTN4` face diamond bottom-right (`BTN1` south, `BTN2` east, `BTN3`
  north, `BTN4` west), `L1`/`R1` in the top corners with `L2`/`R2` just inside
  them, and `SELECT` left of the pause button, all sized from the window's
  short side. On Android, and in a browser whose main pointer is a finger (a
  phone or tablet), the overlay shows from the first frame. In any other
  browser, a laptop with a touch screen included, it stays hidden until the
  first touch, then stays for the run. Native desktop never shows it.
  `input.touch_overlay_visible()` tells the game whether it shows. A button
  press reads through `input.held` / `pressed` / `released` like a gamepad
  press. A finger that lands on a button belongs to the overlay until it lifts:
  it's absent from `input.touch` and doesn't press the mouse, and as it slides it
  presses whichever button it's over. An image named `touch_<ACTION>` (e.g.
  `images/touch_BTN1.png`) replaces that button's default look, stretched to its
  rectangle. A bad entry is reported and skipped; duplicates are ignored. For a
  stick in place of the d-pad, see `touch_stick` below. Optional.
- `touch_stick` (default `false`): adds analog sticks to the touch overlay.
  `"left"` is a stick for moving, `"right"` one for aiming, and `"both"` gives
  both, for a twin-stick game. `true` means `"right"`. Optional.
  - The left stick feeds `input.stick(1)`, for a gentle turn or a slow walk. It
    also holds `input.LEFT`, `RIGHT`, `UP` and `DOWN`, as a gamepad's left stick
    does, so it works in a game that only reads those. It takes the place of the
    d-pad: directions listed in `touch_buttons` get no button.
  - The right stick feeds `input.stick(2)`.
  - A finger that lands in a stick's half of the screen, off every button,
    becomes that stick's centre. Dragging it reads as `x, y` in `-1..1`, through
    the same radial deadzone as a pad, at full tilt about an eighth of the
    window's short side away. Past that, the centre stays where it is.
  - A ring and knob show under the finger, skinnable with images named
    `touch_STICK` and `touch_KNOB`. The left stick also shows faintly where the
    d-pad would be while no finger holds it.
  - One finger holds a stick at a time. It's absent from `input.touch` and the
    mouse, presses no button as it slides, and lets the stick rest at `0, 0`
    when it lifts. The buttons in `touch_buttons` keep their places and win
    where they sit in a stick's half.
  - While a finger holds a stick, it wins over a pad's or the keyboard's,
    whatever `input.last_source()` says, and the source doesn't change.
  - While the pause menu is open the sticks don't start and rest, and a finger
    that held one when the menu opened stays out of `input.touch` until it
    lifts. The player taps the menu's rows.
  - With a stick, the overlay (and its pause button) appears even with no
    `touch_buttons`.
- `android_version_code` (default `1`) and `android_version_name` (default
  `"1.0"`): the version an Android export carries. The code is a whole number
  from 1 to 2100000000 that must go up with every release, so Android installs
  the new APK as an update; the name is the version players see. A bad value is
  reported and the game runs with the default, but an Android export stops
  until it's fixed. Optional.
- `orientation` (default `"landscape"`): which way the screen faces on Android.
  `"landscape"` follows the sensor between both landscape directions,
  `"portrait"` stays upright, and `"sensor"` turns whichever way the phone is
  held. Any other value is reported and the game runs landscape, but an Android
  export stops until it's fixed. Optional.
- `lua_vm` (default `"lua55"`): the Lua VM the game runs on. `"luajit"` opts
  into LuaJIT on Linux x64 and Windows x64: `nekomata run` and `nekomata dev`
  hand the game to `nekomata-jit` (same arguments; live reload works as
  usual). The first time, `nekomata` downloads and verifies the `nekomata-jit`
  that matches its version, as `nekomata export` does with its templates, and
  stops with an error if it can't. On every other platform (macOS, Linux
  ARM64, web, Android) a `luajit` game runs on Lua 5.5, so it has to run
  unchanged on both VMs. Any other value is
  reported and the game runs on `"lua55"`. Optional. `_config()` is read
  once before the game starts to find `lua_vm`. If that read fails (a file
  doesn't load, or `_config()` raises an error), the game runs on `"lua55"`
  and shows the error with its file and line, and `nekomata export` stops
  until it's fixed. A changed `lua_vm` applies when you restart the game, not
  on live reload or reset (the console says so). The Lua a `luajit` game
  can use, and what `nekomata dev` and `nekomata export` check, is in
  [Writing a `luajit` game](#writing-a-luajit-game).
- `export_exclude` (default none): a list of files and folders that
  `nekomata export` leaves out of the game, such as
  `{ "tests", "tests.lua" }`. See
  [Leaving Files Out](#leaving-files-out). Optional.

```lua
function _config()
  return {
    name = "Snake",
    pixel_perfect = true,
    game_id = "com.example.snake",
    icon = 1,
    -- game_width = 480,   -- optional; default 320
    -- game_height = 270,  -- optional; default 180
    -- sprite_size = 32,   -- optional; default 16
    -- pause_menu = false, -- optional; default true
    -- initial_fullscreen = true, -- optional; default false
    -- pause_on_focus_lost = false, -- optional; default true
    -- network = true,     -- optional; default false
    -- max_fps = 30,       -- optional; default 60
    -- default_keys = { BTN1 = "K", BTN2 = "L", BTN3 = "J" },    -- optional
    -- default_pad = { L2 = "R2", R2 = "L2" },                  -- optional
    -- action_names = { BTN1 = "Jump", BTN2 = "Dash" },          -- optional
    -- touch_buttons = { input.LEFT, input.RIGHT, input.BTN1 }, -- optional
    -- touch_stick = "left",           -- optional; default false
    -- android_version_code = 2,       -- optional; default 1
    -- android_version_name = "1.1",   -- optional; default "1.0"
    -- orientation = "portrait",       -- optional; default "landscape"
    -- lua_vm = "luajit",              -- optional; default "lua55"
    -- export_exclude = { "tests" },   -- optional; default none
  }
end
```

`_config()` runs before the runtime is fully alive (the window doesn't exist
yet), so its return value is **read once at startup and cached**. Editing
`_config()` while the game is running changes no setting, on save or on
[Reset](#reset): restart the session to pick up changes. A reset that finds a
changed field says so in the console, naming it.

#### Writing a `luajit` game

A `luajit` game runs on LuaJIT where the platform has it and on Lua 5.5
everywhere else, so it gets one standard library that's the same on both. Code
that works on your desktop then also works on every platform except Linux x64
and Windows x64:

- `bit` is LuaJIT's [BitOp](https://bitop.luajit.org/api.html) library on both
  VMs: `bit.tobit`, `tohex`, `bnot`, `band`, `bor`, `bxor`, `lshift`,
  `rshift`, `arshift`, `rol`, `ror` and `bswap`. Every operation works on 32-bit
  integers and returns a signed 32-bit result, so
  `bit.lshift(1, 31) == -2147483648` on both. `require("bit")` returns it too.
- `table.unpack` is available. Use it instead of `unpack`.
- `unpack`, `setfenv`, `jit` and `ffi` are gone, and `require("ffi")` fails.
  They exist on only one of the two VMs. There's no FFI. LuaJIT's extension
  modules `table.new`, `table.clear` and `string.buffer` can't be required
  either.

Stick to the language both VMs share: Lua 5.1 syntax plus `goto`. Lua 5.5 has
integer division (`//`), the bitwise operators (`&`, `|`, `~`, `<<`, `>>`) and
`<const>`, and LuaJIT has number suffixes (`LL`, `ULL`, `i`), `0b` literals and
non-ASCII names. Each of those works on only one VM. Use `bit.*` for bitwise
maths and `math.floor(a / b)` for integer division. In a `luajit` game,
`nekomata dev` reports any of them outside strings and comments as an error
naming the file and line, on every platform, and `nekomata export` refuses the
game until it's fixed.

Two differences `nekomata dev` can't see. LuaJIT lets you assign to a `for`
loop variable (`for i = 1, n do i = i + 1 end`), which Lua 5.5 rejects at load
time (`attempt to assign to const variable 'i'`): copy the value into a local
instead, `local j = i`. LuaJIT also allows a label repeated in a nested block
(`::skip::` inside a block that already sees a `::skip::`), which 5.5 rejects.
Either would run on your machine and fail on web, so `nekomata export` compiles
every `.lua` file a `luajit` game ships on Lua 5.5 first and refuses to export
if one fails, naming the file and line. Export with `nekomata`, not
`nekomata-jit`, which can't run that check. For each target where the game runs
on Lua 5.5 (web, macOS, Linux ARM64, Android), export prints a one-line note
saying so.

A `lua55` game (the default) sees plain Lua 5.5 and has no `bit`.

#### Window sizing and scaling

You don't have to think about window size. The game is scaled to the window.
Games launch windowed at about two-thirds of the display, at the largest integer
scale that fits (so a 320x180 game opens at 4x, 1280x720, on a 1080p display).
A game larger than the display opens maximized. Players can resize the window
and toggle fullscreen with Alt+Enter or the pause menu; fullscreen is saved for
the next launch.

With [`pixel_perfect`](#_config) on, the game keeps an integer scale at every
window size. On Windows and Linux Nekomata turns off the OS high-DPI mode and scales in
real pixels, so integer scales land on whole pixels at fractional display
scaling (125%, 150%) too.

Set `initial_fullscreen = true` to launch fullscreen by default. Fullscreen at
launch follows, in order: the `--fullscreen` flag, the player's saved setting,
then `initial_fullscreen`.

### `gfx`

Draws to the screen. Positions are in game-space pixels (320×180). Colors are
palette slot indices `1..16`; use the named constants.

Every `gfx` drawing call below, except `spr_batch` and `tri_batch`, takes an
optional trailing `alpha` (opacity in `0..1`); omit it or pass `1.0` for a fully
opaque draw. This includes `text`, `spr`, and `sspr` as well as the shape
primitives. `tri_batch` takes its `alpha` in its options.

- `gfx.clear(color)` — fill the screen, whatever the Camera. It also empties the
  depth of the [triangle batches](#3d-with-a-triangle-batch).
- `gfx.camera(x?, y?)` — set the Camera for the rest of this `_draw`; see
  "Scrolling with the Camera" below.
- `gfx.rect(x, y, w, h, color, alpha?)` — 1-pixel rectangle outline.
- `gfx.rect_fill(x, y, w, h, color, alpha?)` — filled rectangle.
- `gfx.rect_ex(x, y, w, h, thickness, color, alpha?)` — rectangle outline with a
  custom stroke thickness in pixels.
- `gfx.circ(x, y, r, color, alpha?)` — 1-pixel circle outline centered at
  `(x, y)`.
- `gfx.circ_fill(x, y, r, color, alpha?)` — filled circle centered at `(x, y)`.
- `gfx.circ_ex(x, y, r, thickness, color, alpha?)` — circle outline with a
  custom stroke thickness. Stroke is centered on the nominal radius, so stacking
  three `circ_ex(x, y, r, 1, c)` / `circ_ex(x, y, r-1, 1, c)` /
  `circ_ex(x, y, r-2, 1, c)` calls produces flush concentric rings with no gaps
  — fixes the rounding-gap issue you get layering plain `gfx.circ` calls at
  adjacent radii.
- `gfx.line(x1, y1, x2, y2, color, alpha?)` — 1-pixel line from `(x1, y1)` to
  `(x2, y2)`.
- `gfx.line_ex(x1, y1, x2, y2, thickness, color, alpha?)` — line with a custom
  thickness in pixels.
- `gfx.tri(x1, y1, x2, y2, x3, y3, color, alpha?)` — 1-pixel triangle outline
  from three points. For a thicker outline, draw three `gfx.line_ex` calls.
- `gfx.tri_fill(x1, y1, x2, y2, x3, y3, color, alpha?)` — filled triangle from
  three points. Vertex order doesn't matter; the winding is corrected for you so
  arrows, spaceship nosecones, and the like just draw regardless of how you laid
  out the points.
- `gfx.px(x, y, color, alpha?)` — set a single pixel.
- `gfx.get_px(x, y)` returns `(r, g, b, palette_index)` for the pixel at
  `(x, y)` on the most recently rendered frame. `palette_index` is the 1-based
  slot for an exact RGB match or `nil` for off-palette colors. All four returns
  are `nil` for off-screen coordinates, on the very first frame (before
  anything has been drawn), and for a game's first-ever call when it comes from
  `_draw` (capture starts on first use; calls from `_update` always see the
  previous frame). Reads reflect the previous frame's finished image,
  so they don't see in-progress draws inside the current `_draw`. The classic
  use is collision-by-color: paint walls into the framebuffer with a known
  color, then consult `gfx.get_px` on the proposed destination in `_update`.
  `x, y` are unshifted screen pixels, like the mouse: the Camera doesn't move
  them.
  **Performance**: this is expensive, especially on web. Once a game calls it,
  the engine copies every frame back from the GPU (games that never call it
  skip that copy). Use it with care.
- `gfx.text(text, x, y, color, alpha?)` — bundled monogram font (5×7 pixel font,
  12 px line height; its glyph coverage is under [Credits](#credits)), or your
  custom font if a `font.png` is present at the project root (see
  [Custom fonts](#custom-fonts-fontpng)). To measure text, use
  `neko.measure_text`, which can run in any callback, including `_init`.
- `gfx.text_ex(text, x, y, scale, rotation, color, alpha, spacing)` — extended
  `text`:
  - `scale` (number) — font-size multiplier. **Use integers** (`1`, `2`, `3`)
    for crisp text since atlas-baked fonts use POINT filtering and integer
    scales preserve the pixel-art look. Fractional values blur.
  - `rotation` (number) — radians. `0` is no rotation. Use `math.rad(45)` for
    literal-degree values. Rotation pivots around the **center** of the
    unrotated, spaced bounding box; `(x, y)` stays the top-left when
    `rotation = 0`.
    Useful for juice: wiggling subtitles, tilted labels, score popups.
  - `alpha` (number) — opacity in `0..1`. `1.0` is opaque, `0.0` is invisible.
    Use for fade-in/out, dimmed UI, ghosted previews.
  - `spacing` (number) — **letter spacing**: extra pixels after each glyph, in
    font pixels, so it's multiplied by `scale`. `0` for none; negative values
    tighten (`-1` at scale 2 pulls glyphs 2 screen pixels closer). Integers stay
    crisp at integer scales; fractional values blur. Required: code written for
    the 7-argument form fails with an "argument #8" error; add a trailing `0`.
- `gfx.spr(index, x, y, alpha?)` — draw the 16×16 sprite at `index` (1 =
  top-left) from `sprites.png`. Native size, no flips, no rotation, no tint;
  opaque unless you pass `alpha`.
- `gfx.spr_batch(index, positions)` — a **sprite batch**: draws the sprite at
  `index` once per point in `positions`, a flat table `{x1, y1, x2, y2, ...}`
  of top-left corners. Each copy lands on exactly the pixel `gfx.spr` would put
  it on (positions round the same way). One call pays the per-call cost once,
  so thousands of identical sprites (particles, bullets, crowds) are cheaper
  than a `gfx.spr` each; reuse one table across frames rather than building a
  new one. An empty table draws nothing, as does an out-of-range `index`. An
  odd number of values, or a value that isn't a number, raises an error.
  ```lua
  local pos = State.pos -- reused: {x1, y1, x2, y2, ...}
  for i, b in ipairs(State.bullets) do
    pos[2 * i - 1], pos[2 * i] = b.x, b.y
  end
  for i = #pos, 2 * #State.bullets + 1, -1 do pos[i] = nil end -- drop stale
  gfx.spr_batch(BULLET, pos)
  ```
- `gfx.spr_ex(index, x, y, flip_x, flip_y, rotation, tint, alpha)` — extended
  `spr`. All eight args required:
  - `flip_x` / `flip_y` (boolean) — mirror left/right or top/bottom.
  - `rotation` (number) — radians. `0` is no rotation. Use `math.rad(45)` for
    literal-degree values. Rotation pivots around the **center** of the sprite;
    `(x, y)` stays the top-left of the unrotated bounding box.
  - `tint` (palette color) — multiplied over the sprite. `gfx.COLOR_TRUE_WHITE`
    is the identity (no recolor). Other colors recolor the sprite (e.g.
    `gfx.COLOR_RED` for a hit flash). `gfx.COLOR_WHITE` is not the identity: it
    is slightly warm (see [`gfx.COLOR_TRUE_WHITE`](#gfx)). Multiplicative semantics, so this can't produce a
    full-white silhouette: for that, use a shader or draw a colored rect on top.
  - `alpha` (number) — opacity in `0..1`. `1.0` is opaque, `0.0` is invisible.
- `gfx.spr_batch_ex(index, positions, flip_x, flip_y, rotation, tint, alpha)` —
  extended sprite batch: `gfx.spr_batch`'s `positions` with `gfx.spr_ex`'s
  flip, rotation, tint and alpha, shared by every copy in the call. Each copy
  looks exactly like `gfx.spr_ex` with the same values at that point: it
  rotates around its own centre, and its point is the top-left of the unrotated
  bounding box. All seven args required. `positions` follows the
  `gfx.spr_batch` rules (rounding, empty table, odd-count error).
  ```lua
  gfx.spr_batch_ex(SPARK, State.spark_pos, false, false, neko.elapsed, gfx.COLOR_YELLOW, 0.6)
  ```
- `gfx.tri_batch(triangles, options?)` — a **triangle batch**: draws many
  triangles in one call, flat or textured, each hiding what is farther away. It
  is how a game draws 3D; see
  [3D with a triangle batch](#3d-with-a-triangle-batch).
- `gfx.get_spr_px(index, x, y)` returns `(r, g, b, palette_index)` for a pixel
  inside the `index` sprite cell on `sprites.png`. `index` is 1-based (same
  shape as `gfx.spr`); `(x, y)` is the offset inside the cell, with `(0, 0)` as
  that cell's top-left. All four returns are `nil` for an out-of-range index,
  out-of-cell coordinates, a project with no `sprites.png`, or a fully
  transparent source pixel (`gfx.spr` draws alpha-keyed, so a transparent pixel
  reads as "nothing here" rather than as its backing RGB). Unlike `gfx.get_px`,
  sprite reads are deterministic and unaffected by draw order: useful for
  pixel-perfect sprite collision and for levels where you paint the layout into
  the sheet and scan it at startup to spawn entities.
- `gfx.sspr(sx, sy, sw, sh, dx, dy, alpha?)` — draw an arbitrary
  `(sx, sy, sw, sh)` rectangle from `sprites.png` at `(dx, dy)` at original
  size; opaque unless you pass `alpha`.
- `gfx.sspr_ex(sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha)`
  — extended `sspr`: stretches to `(dw, dh)`, flips per the booleans, then
  rotates / tints / sets alpha. Same semantics as `spr_ex`. All thirteen args
  required.
- **Images**: PNGs of any size in an `images/` folder, drawn by name with no
  grid and no sprite index. The name is the file name without `.png`, so
  `images/title.png` is `"title"`. Use them for backgrounds, title cards,
  portraits and anything not cut to the sprite grid. The draw calls mirror the
  sprite ones and share their filtering, tint, alpha, flip and rotation around
  the centre. Drawing a missing image does nothing. Names are case-sensitive;
  in dev mode a name that only matches with different casing logs a warning.
  - `gfx.img(name, x, y, alpha?)` — draw the whole image at its native size.
  - `gfx.img_ex(name, x, y, flip_x, flip_y, rotation, tint, alpha)` — like
    `spr_ex`, for an image.
  - `gfx.img_sspr(name, sx, sy, sw, sh, dx, dy, alpha?)` — like `sspr`: a
    source rect of the image at 1:1.
  - `gfx.img_sspr_ex(name, sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha)`
    — like `sspr_ex`, for an image.
  - `gfx.img_size(name)` — the image's width and height, or `nil, nil` when
    there's no such image.
  - `gfx.has_img(name)` — `true` when `images/<name>.png` exists.

  Images are exported with the game. In `nekomata dev`, saving, adding or
  deleting a PNG reloads only that image. See
  [`examples/images`](https://github.com/nekomata-engine/nekomata/tree/main/examples/images).
- `gfx.COLOR_BLACK`, `COLOR_DARK_BLUE`, `COLOR_DARK_PURPLE`, `COLOR_DARK_GREEN`,
  `COLOR_BROWN`, `COLOR_DARK_GRAY`, `COLOR_LIGHT_GRAY`, `COLOR_WHITE`,
  `COLOR_RED`, `COLOR_ORANGE`, `COLOR_YELLOW`, `COLOR_GREEN`, `COLOR_BLUE`,
  `COLOR_INDIGO`, `COLOR_PINK`, `COLOR_PEACH` — palette slot indices `1..16`,
  matching `gfx.spr` and Lua's array convention. The RGB at each slot is the
  default Pico-8 palette unless a `palette.png` overrides it (see below). The
  constants are slot indices, not RGB promises: if you swap palettes,
  `gfx.COLOR_RED` still resolves through slot 9, but its actual color depends on
  the active palette.
- `gfx.COLOR_TRUE_WHITE` — slot `0`, pure `(255, 255, 255)`. Off-palette: stays
  pure white even when a `palette.png` is loaded. Use as the identity tint for
  `gfx.spr_ex` / `gfx.sspr_ex` when you want sprites to draw with their source
  colors untouched. The Pico-8 `gfx.COLOR_WHITE` is slightly warm
  (`255, 241, 232`) and will tint sprites a touch peachy if you pass it as the
  tint: use it on purpose for a paper-aged look, but `gfx.COLOR_TRUE_WHITE` is
  the no-op.
  (Indices below `0` or above the active palette's length render as magenta as
  an obvious "unknown color" sentinel.)

The `_ex` variants pack every power-arg into one fixed signature instead of
trailing optionals. With a single `_ex` per primitive there's exactly one
decision per draw ("simple or extended?"). If you want shorter call sites, write
a thin wrapper.

#### Scrolling with the Camera

A world bigger than the screen is drawn through the **Camera**: the world
position drawn at the screen's top-left. Call `gfx.camera(x, y)` at the top of
`_draw` and every drawing call after it is shifted by `-x, -y`, so the world is
drawn in world coordinates. `gfx.camera()` with no arguments puts it back at
the origin for the HUD:

```lua
function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.camera(State.cam.x, State.cam.y)
  draw_world()
  gfx.camera() -- HUD from here on
  gfx.text("score " .. State.score, 2, 2, gfx.COLOR_WHITE)
end
```

- The Camera starts every `_draw` at the origin (and after Reset or a live
  reload), so call it every frame. A forgotten reset never leaks into the next
  frame's HUD.
- Positions are rounded to whole pixels, so sprites don't shimmer while
  scrolling. Keep fractional camera positions in your own state if you smooth
  them; negative positions work.
- Set `pixel_perfect = true` in `_config` for a scrolling game. At a
  fractional window scale some game pixels are a screen pixel taller or wider
  than others, and scrolling makes those rows shimmer.
- It returns the previous whole-pixel `x, y`, so drawing code can restore it:
  `local px, py = gfx.camera(); draw_hud(); gfx.camera(px, py)`.
- Pass both `x` and `y`, or neither; anything else is an error.
- Only drawing moves. `gfx.clear` fills the whole screen, `gfx.get_px` reads
  unshifted screen pixels, and `input.mouse` and touch points stay in screen
  pixels. Add the Camera position to the mouse to find the world point under
  the cursor. `effect.screen_shake` still shakes on top.
- Position only: no zoom or rotation.

To follow a player, keep a `util.camera_follow` in `State` (see
"Camera follow" under `util`), advance it in `_update`, and pass its `x, y` to
`gfx.camera`.

[`examples/scrolling`](https://github.com/nekomata-engine/nekomata/tree/main/examples/scrolling)
follows a player across a level wider than the screen with a camera follow,
draws a HUD, and picks world objects with the mouse.

#### Custom palettes (`palette.png`)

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

#### Palette edits (`palette/edits.lua`)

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
- The tools window's [palette editor](#palette-editor) writes it for you.

#### Custom fonts (`font.png`)

Put a `font.png` at your project root to override the bundled monogram font used
by `gfx.text` / `gfx.text_ex` / `neko.measure_text`. The PNG is a baked glyph
atlas with metadata embedded as a zTXt chunk (see "Baking" below).

Scope of the override is intentionally narrow:

- **Lua-drawn text uses the custom font.** Anything you draw with `gfx.text` or
  `gfx.text_ex`.
- **Engine UI uses the bundled font.** Pause menu, FPS overlay, error overlay,
  tools window. So a wildly-sized custom font can't break engine layout.

The font's natural line height drives `neko.measure_text` and the per-glyph
positioning, so a smaller custom font (e.g., Misaki Gothic 8×8) renders at 8 px
and a larger one (Silver 5×9) renders at 21 px, both crisp at integer scales.

**Baking a font:**

```bash
nekomata font bake <font.ttf> <size>
```

Examples:

```bash
# Drop into the current project (writes font.png in current working directory by default)
nekomata font bake my_font.ttf 12

# Skip the kanji block for a font that covers it
nekomata font bake misaki_gothic.ttf 8 --scripts all,-cjk

# Korean-only atlas (smaller output for a game that doesn't need other scripts)
nekomata font bake silver.ttf 18 --scripts latin,latin-ext,punct,korean

# Write to a specific path
nekomata font bake silver.ttf 18 --out my_proj/font.png
```

Behavior:

- Pass the font's **natural design size** as the size arg. Pixel fonts only
  rasterize crisply at the size their designer drew them at; rendering at other
  sizes goes through FreeType's outline scaler and looks slightly fuzzy. Common
  sizes: monogram at `15`, Silver at `18`, Misaki Gothic at `8`, Geist Pixel at
  `16`.
- By default every supported script is included (Latin, Latin-ext, Greek,
  Cyrillic, punctuation, arrows, math operators, box drawing, geometric shapes,
  miscellaneous symbols, CJK punctuation, Hiragana, Katakana, Hangul,
  Halfwidth/Fullwidth Forms, and CJK Unified Ideographs). Codepoints the font
  doesn't cover are skipped via the font's cmap, so unused scripts cost nothing.
- Use `--scripts` to narrow or expand the set. Pass a comma-separated list of
  names; `all` (default) and `none` are special values, and a `-` prefix
  subtracts. Known names: `latin`, `latin-ext`, `greek`, `cyrillic`, `punct`,
  `arrows`, `math` (alias: `math-ops`), `box-drawing` (alias: `box`),
  `geometric` (alias: `shapes`), `symbols` (alias: `misc-symbols`), `cjk-punct`,
  `hiragana`, `katakana`, `hangul` (alias: `korean`), `cjk` (alias: `han`),
  `halfwidth`. Examples: `--scripts all,-cjk` to drop the Han ideographs (~21k
  codepoints), or `--scripts latin,korean` for a focused atlas. The
  arrows/math/box-drawing/geometric/symbols blocks add only a few KB when the
  font covers them; subtract any you don't need (e.g. `--scripts all,-symbols`).
- `--no-cjk` is a deprecated alias for `--scripts all,-cjk`. It still works but
  prints a warning and will be removed in a future major release.
- Output is a single `font.png` with metadata in a zTXt chunk. Drop it next to
  your `main.lua` and the engine picks it up automatically.
- Bakes are reproducible: the same TTF + scripts + size yields byte-identical
  output.

Behavior of the project drop-in:

- Missing `font.png` → engine uses the bundled monogram font (current default).
- Bundled into `nekomata export` automatically when present.

**Asian-language support:** the bundled monogram font covers Latin and part
of Greek and Cyrillic ([Credits](#credits)) but no CJK. For Japanese, Chinese, or Korean text, grab a pixel
font that covers the scripts you need and bake it:

```bash
# Silver: 5x9-ish with broad European + ~8k CJK ideographs + ~2k Hangul.
# Download from https://poppyworks.itch.io/silver (CC-BY-4.0).
nekomata font bake Silver.ttf 18
# Drop the resulting font.png next to your project's main.lua.
```

See
[`examples/custom_font`](https://github.com/nekomata-engine/nekomata/tree/main/examples/custom_font)
for a working Silver-based demo that renders English, Cyrillic, Greek, Japanese,
and Korean on the same screen.

#### Scaling sprites

There's no scale param on `spr` / `spr_ex` as those are fixed at the native
sprite size. To draw a sprite scaled, use `sspr_ex` with a destination size that
differs from the source size:

```lua
-- Draw sprite index 1 (16×16) at 2x scale at (x, y).
local sz = neko.SPRITE_SIZE
gfx.sspr_ex(0, 0, sz, sz, x, y, sz * 2, sz * 2, false, false, 0, gfx.COLOR_TRUE_WHITE, 1.0)
```

If you find yourself reaching for variants often, wrap them. These three helpers
cover most games:

```lua
-- Scaled draw of a source rect on the sheet. Doesn't go through `spr`
-- indexing — pick the source rect yourself with the sheet editor.
function sspr_scaled(sx, sy, sw, sh, dx, dy, scale)
  gfx.sspr_ex(
    sx, sy, sw, sh,
    dx, dy, sw * scale, sh * scale,
    false, false, 0, gfx.COLOR_TRUE_WHITE, 1.0
  )
end

-- Sprite by 1-based index with rotation around its center, native size.
function spr_rot(index, x, y, rotation)
  gfx.spr_ex(index, x, y, false, false, rotation, gfx.COLOR_TRUE_WHITE, 1.0)
end

-- Sprite by 1-based index with a tint applied, native size.
function spr_tinted(index, x, y, tint)
  gfx.spr_ex(index, x, y, false, false, 0, tint, 1.0)
end
```

The engine intentionally doesn't ship these as every game has slightly different
conventions (whether scale should be integer-only, whether rotation centers
somewhere other than the middle, whether tinted draws also need alpha), and
forcing one shape on everyone hurts more than it helps. Copy and adapt.

#### 3D with a triangle batch

`gfx.tri_batch(triangles, options?)` draws many triangles in one call, with or
without a texture on them. The engine decides, pixel by pixel, which one is in
front. Your Lua code does the 3D maths: it moves the points and works out where
each one lands on screen.

If you don't want to write that code, copy the
[poly3d library](https://nekomata-engine.github.io/community/libraries/poly3d.html)
into your game: one Lua file with a 3D camera, meshes, textured floors and walls,
and sprites that stand in the scene.

`triangles` is one flat table, with 16 numbers for each triangle:

| Numbers | What they are |
|---|---|
| 1 to 5 | the first corner: `x, y, distance, u, v` |
| 6 to 10 | the second corner |
| 11 to 15 | the third corner |
| 16 | a palette color |

- `x, y` is where the corner lands on screen, in game-space pixels. It isn't
  rounded, so slow movement stays smooth.
- `distance` is how far the corner is from the viewer, in any unit you like. It
  must be above 0. **Whatever is nearer than 1 is cut away**, so choose a unit
  that keeps your scene farther than that.
- `u, v` is the corner's place in the texture, in pixels from its top-left. Past
  the edge the texture repeats, in every direction and as far as you like. A
  flat triangle needs the two numbers too, but doesn't use them.
- The color fills a flat triangle. On a textured one it is the tint:
  `gfx.COLOR_TRUE_WHITE` leaves the texture as it is, and a darker color puts a
  side in the shade.

The corners can go in any order, and both sides of a triangle are drawn.

`options` holds what the whole batch shares. Every field can be left out:

| Field | What it does |
|---|---|
| `sheet = true` | takes the texture from `sprites.png` |
| `image = "road"` | takes it from the image `images/road.png`. A missing image draws nothing |
| `rect = { x = 16, y = 0, w = 16, h = 16 }` | uses only this rectangle of the picture as the texture, in whole pixels. See [Tiled floors](#tiled-floors) |
| `alpha = 0.5` | makes the batch see-through, from `0` to `1`. See [Water and glass](#water-and-glass) |
| `fog = { color = gfx.COLOR_BLUE, from = 10, to = 40 }` | fades into a color with distance. See [Fog](#fog) |

One batch has one texture: `sheet` or `image`, not both. With neither, the
triangles are flat.

A road that runs into the distance is two triangles:

```lua
local FOCAL = 160 -- how much the view zooms in
local triangles = {}

-- Writes the point (x, y, z) as corner number `corner` of the batch.
-- x goes right, y goes down, z goes away from the viewer.
local function put(corner, x, y, z, u, v)
  local at = (corner - 1) * 5 + math.floor((corner - 1) / 3)
  triangles[at + 1] = neko.GAME_W / 2 + x * FOCAL / z -- twice as far, half as big
  triangles[at + 2] = neko.GAME_H / 2 + y * FOCAL / z
  triangles[at + 3] = z
  triangles[at + 4], triangles[at + 5] = u, v
end

function _draw()
  gfx.clear(gfx.COLOR_BLUE)
  put(1, -2, 1, 1.5, 0, 0)
  put(2, 2, 1, 1.5, 32, 0)
  put(3, 2, 1, 40, 32, 300)
  triangles[16] = gfx.COLOR_TRUE_WHITE
  put(4, -2, 1, 1.5, 0, 0)
  put(5, 2, 1, 40, 32, 300)
  put(6, -2, 1, 40, 0, 300)
  triangles[32] = gfx.COLOR_TRUE_WHITE
  gfx.tri_batch(triangles, { image = "road" })
end
```

[`examples/cube`](https://github.com/nekomata-engine/nekomata/tree/main/examples/cube)
turns a textured cube.

##### Tiled floors

A texture repeats, so a floor of a thousand tiles is still two triangles. `rect`
picks the tile, here the second cell of the sheet. `u, v` then count from the
rectangle's top-left corner, and nothing outside it ever shows. With the `put` from
above:

```lua
local TILE = { sheet = true, rect = { x = 16, y = 0, w = 16, h = 16 } }

-- Every unit of the floor is one tile of 16 pixels.
local function put_floor(corner, x, z)
  put(corner, x, 1, z, x * 16, z * 16)
end

function _draw()
  gfx.clear(gfx.COLOR_BLUE)
  put_floor(1, -30, 1)
  put_floor(2, 30, 1)
  put_floor(3, 30, 60)
  triangles[16] = gfx.COLOR_TRUE_WHITE
  put_floor(4, -30, 1)
  put_floor(5, 30, 60)
  put_floor(6, -30, 60)
  triangles[32] = gfx.COLOR_TRUE_WHITE
  gfx.tri_batch(triangles, TILE)
end
```

To move over the floor, add the viewer's position to `u, v`. It looks the same
1,000,000 pixels from where the texture starts. A `rect` that reaches outside the
picture draws nothing, like a sprite index past the end of the sheet.

##### Water and glass

With an `alpha` below 1, a batch is hidden by what is in front of it, but hides
nothing itself. So draw the solid batches first and the see-through ones last. A
solid triangle drawn after the water covers it, even from behind. See-through
triangles don't sort themselves either: draw the far ones first.

##### Fog

`from` is the distance where the fog starts, and `to` is where only its color is
left. Clear the screen with the same color, and far things fade in instead of
popping up. The fog covers the texture and its tint, and leaves the alpha alone:
transparent pixels stay transparent. Give every batch of the scene the same fog.

##### Good to know

**What hides what.** All the batches of one `_draw` hide each other, so a scene
can use several textures, and triangles may cross. Every `_draw` starts with
nothing in front of anything, and `gfx.clear` does the same. The other drawing
calls don't take part: they cover what was drawn before them, and what comes
later covers them. So draw the sky first, then the triangles, then the score.

**Transparent pixels.** A fully transparent pixel of the texture draws nothing
and hides nothing, so a fence or a tree works in any order. A half-transparent
one mixes with what is already there, and hides what is drawn later behind it.

**The Camera** moves the triangles like everything else.

**Errors.** An empty table draws nothing. These raise an error: a number of values
that isn't a multiple of 16, a value that isn't a number, a `distance` that isn't
above 0, both `sheet` and `image`, a `rect` without either, an option that doesn't
exist, a `rect` or `fog` with a field missing, a `rect` smaller than one pixel or
not in whole pixels, and a fog whose `to` isn't more than its `from`. When a frame
has fewer triangles than the one before, remove the rest from the table you
reuse, as in the `gfx.spr_batch` example above.

**How many triangles.** About 2,000 textured triangles, all moved in Lua every
frame, are fine at 60 frames per second, on a phone too. A frame then lasts
16.7 ms. A prototype of this call took this much CPU time of it, for moving the
points and drawing them:

| Machine | Triangles | CPU time per frame |
|---|---|---|
| A Linux desktop | 2,001 | 1.2 ms |
| The same desktop, with LuaJIT | 2,001 | 0.8 ms |
| A web build, in Claude desktop's built-in browser | 3,501 | 1.9 ms |
| A Galaxy S23 phone | 2,001 | 3.8 ms |

They are measurements of the prototype, not of a finished game, and an older phone
is slower. Reuse the table from frame to frame, and leave out triangles nobody can
see.

**Surfaces close together.** Far away, two surfaces that almost touch can show
through each other. It happens soonest on the web, where the depth buffer has only
16 bits instead of 24: there, 0.1 units apart was too close at a distance of 87. Keep
far surfaces apart, or leave out the one behind.

### `input`

Abstract input actions. Each action is a union over keyboard, gamepad buttons,
and the left analog stick; any connected gamepad fires every action, so the
Steam Deck's built-in pad and an external pad both work, and hot-swapping is
transparent. For a game two or more people play on one machine, see
[Several players](#several-players).

- `input.pressed(action)` — true only the frame the action first went down. Use
  for one-shot actions (fire, jump, menu select).
- `input.held(action)` — true while the action is held. Use for movement,
  charging meters, "hold to skip" prompts.
- `input.released(action)` — true only the frame the action first went up. Use
  for charge-and-release mechanics (jump-on-release, slingshot pull-back).

| Action   | Keyboard | Gamepad                                    |
| -------- | -------- | ------------------------------------------ |
| `LEFT`   | A        | dpad left / left stick left                |
| `RIGHT`  | D        | dpad right / left stick right              |
| `UP`     | W        | dpad up / left stick up                    |
| `DOWN`   | S        | dpad down / left stick down                |
| `BTN1`   | J        | south face (Xbox A, PS Cross)              |
| `BTN2`   | K        | east face (Xbox B, PS Circle)              |
| `BTN3`   | L        | north face (Xbox Y, PS Triangle, Switch X) |
| `BTN4`   | ;        | west face (Xbox X, PS Square, Switch Y)    |
| `L1`     | U        | left bumper (Xbox LB, PS L1, Switch L)     |
| `L2`     | 7        | left trigger (Xbox LT, PS L2, Switch ZL)   |
| `R1`     | O        | right bumper (Xbox RB, PS R1, Switch R)    |
| `R2`     | 9        | right trigger (Xbox RT, PS R2, Switch ZR)  |
| `SELECT` | Tab      | Select (Xbox View, PS Share, Switch -)     |

`BTN1`–`BTN4` are abstract action buttons: `BTN1` confirms and `BTN2` cancels on
every controller family. Each key and each gamepad button fires exactly one
action, and each action has one default key. Start opens the pause menu and is
never an action; Guide and the stick clicks fire nothing. The arrow keys fire no
action either: on keyboard they are stick 2 (see `input.stick` below), and they
also move through the pause menu.

**When a gamepad does nothing.** On desktop, nekomata needs a button mapping for
each gamepad model. When a connected one has none, the terminal shows
`gamepad 0 ('…') has no button mapping`, with a GUID: open an issue with that line
to get the gamepad added.

**Steam Controller (2026) on Linux without Steam.** It starts as a keyboard and
mouse. Hold its menu button (≡) for about half a second to switch it to gamepad
mode, before you launch the game: the hold also sends Escape and Start, which open
the pause menu. L2 and R2 are on or off, with no half pull.

**Steam Deck in Desktop Mode.** The Deck's controls act as a mouse and keyboard.
Hold its menu button (≡) for about a second to switch them to gamepad mode, before
you start the game: ≡ is also Start, which opens the pause menu. Hold it again to
switch back. A custom desktop layout in Steam can stop the switch from working.

For a web game in a browser, press any button once the page is open: browsers hide
a gamepad until it is used. If the game still gets no input and the browser is a
Flatpak, the browser may not be allowed to look for gamepads. For Chromium, run
this, then quit it and open it again:

```sh
flatpak --user override --filesystem=/run/udev:ro org.chromium.Chromium
```

**Nintendo Switch face-button swap.** When a Switch pad is connected, BTN1 fires
from the A button (east face) and BTN2 from the B button (south face), matching
Nintendo's "A confirms, B cancels" convention. BTN3, BTN4 and the shoulder
buttons are unchanged, and so are actions bound in
[`default_pad`](#default-bindings) or remapped by the player. The swap is automatic
via `GetGamepadName`; from your game's
perspective `input.pressed(input.BTN1)` still means "primary action."

`input.pressed` and `input.released` are edge-detected across keyboard, gamepad
buttons, and analog sticks. Tilting the stick past the deadzone fires a single
press the frame it crosses; releasing fires the frame it falls back inside.
`L2` and `R2` work the same way on an analog trigger: they go down once it is
pulled halfway (0.5) and up when it falls back under, except on a platform
without an analog trigger axis (see `input.trigger` below).

#### Default bindings

The table above is what every game starts with. If another layout suits your game
better, set it in `_config()`: a twin-stick shooter might move with WASD and fire
with I, J, K and L.

```lua
function _config()
  return {
    default_keys = { BTN1 = "K", BTN2 = "L", BTN3 = "I", BTN4 = "J" },
    default_pad = { L2 = "R2", R2 = "L2" },
  }
end
```

Each field is a table from an action's name (`LEFT` … `SELECT`, as in the table
above) to the name of a key or a gamepad button:

- **Keys:** `"A"` to `"Z"`, `"0"` to `"9"`, `"Left"`, `"Right"`, `"Up"`,
  `"Down"`, `"Space"`, `"Tab"`, `"Period"`, `"Comma"`, `"Slash"`,
  `"Apostrophe"`, `"Semicolon"`, `"Minus"`, `"Equal"`, `"LeftBracket"`,
  `"RightBracket"`, `"Backslash"`, `"Backtick"`, `"Insert"`, `"Home"`, `"End"`,
  `"PageUp"`, `"PageDown"`.
- **Buttons:** `"FaceDown"`, `"FaceRight"`, `"FaceUp"`, `"FaceLeft"`,
  `"DpadLeft"`, `"DpadRight"`, `"DpadUp"`, `"DpadDown"`, `"L1"`, `"L2"`,
  `"R1"`, `"R2"`, `"Select"`.

How they combine with the rest:

- **The player has the last word.** For each action, the player's remap comes
  first, then your default, then the engine's. Resetting the remaps in the pause
  menu returns to your defaults. Your defaults are never saved with the player's
  remaps, so a new version of the game can change them.
- **One key fires one action.** With `BTN1 = "K"`, K no longer fires `BTN2`. An
  action that loses its key this way has none until you give it another. Gamepad
  buttons work the same way.
- **Buttons are places on the gamepad**, so an action in `default_pad` fires from
  the same place on every gamepad. `BTN1` and `BTN2` keep their Nintendo swap
  only if you leave them out.
- **An arrow key in `default_keys`** fires its action, and stops feeding stick 2
  and moving through the pause menu.
- **P also opens the pause menu**, so an action on P opens the menu too, unless
  you set `pause_menu = false`.
- **`input.trigger(n)` reads the physical trigger** on a gamepad: with `L2` and
  `R2` swapped as above, `input.trigger(1)` still reads the left one.

A mistake is reported and skipped: a name that doesn't exist, a key or button
players can't bind (F-keys, Enter, Start, stick clicks), or one key given to two
actions, where the first action in the table above keeps it. A layout that leaves
`BTN1` or `BTN2` without a key or a button is reported too, because the pause menu
confirms and goes back with them. [`nekomata check`](#nekomata-check) fails on
all of these.

#### Action names

Configure Keys, Configure Gamepad and Test Input in the pause menu call the
actions `LEFT`, `BTN1` or `L1`, and list all 13. Tell players what the actions do
in your game with `action_names` in `_config()`, a table from an action's name to
yours:

```lua
function _config()
  return {
    default_keys = { L1 = "D", L2 = "F", R2 = "J", R1 = "K", BTN1 = "Space", BTN2 = "X" },
    action_names = {
      L1 = "Left arm",
      L2 = "Left leg",
      R1 = "Right arm",
      R2 = "Right leg",
      BTN1 = "Start",
    },
  }
end
```

Configure Keys now asks "Press key for: Left arm", and is done after the actions
you named.

- **An action you leave out is hidden** from the three screens. To keep one under
  its own name, list it: `SELECT = "SELECT"`. `BTN1` and `BTN2` always show,
  because the pause menu confirms and goes back with them.
- **Only the screens change.** A hidden action still works, and your code still
  reads `input.L1`. The player's remaps are saved under the actions' own names, so
  you can rename or hide an action in a new version without losing them. A hidden
  action's remap gives up its key or button when the player binds it to an action
  they can see.
- **Keep names short.** At the default 320x180, names of up to about 12 characters
  fit when all 13 actions show. A name too long for the screen ends in "…".

A mistake is reported and skipped: an action that doesn't exist, or a name that
isn't a line of text, in which case the action shows under its own name.
[`nekomata check`](#nekomata-check) fails on both.

#### Control glyphs (source-aware)

For UI prompts that adapt to the device the player is using:

- `input.mapping_for(action)`: string label of the active source's primary
  binding for `action` (e.g. `"J"` on keyboard, `"A"` on Xbox, `"Cross"` on
  PlayStation, `"A"` on Switch since Nintendo swaps BTN1 to its A button).
  Gamepad family is auto-detected via `GetGamepadName`. Follows the game's
  [default bindings](#default-bindings) and any remap the player has set in the
  pause menu. Returns `nil` if `action` is unknown or the active source has no
  binding for it (rare; only when another action has taken its key).
- `input.last_source()`: string `"keyboard"` or `"gamepad"`, the source that
  most recently fired any bound action. Switches only when a _bound_ input
  fires, so menu keys (Esc/Enter) and idle activity don't flip it. Holding an
  arrow key (stick 2 on keyboard) counts as keyboard input.
- `input.SOURCE_KEYBOARD`, `input.SOURCE_GAMEPAD`: the corresponding string
  constants for comparing against `last_source()`.

```lua
local btn = input.mapping_for(input.BTN1) or "?"
gfx.text("Press " .. btn .. " to jump", 10, 10, gfx.COLOR_WHITE)
```

#### Analog sticks and triggers

- `input.stick(n)` — returns `x, y` in `-1..1` for stick `n` (1 = left, 2 =
  right; y grows down). A radial deadzone makes a resting stick read exactly
  `0, 0`, and the range past it is rescaled so small tilts start from zero. It
  reads the most recently active pad, the one that drives the glyphs. When the
  last source isn't a pad, stick 1 reads the held direction actions (WASD or the
  touch d-pad) and stick 2 the held arrow keys, each as ±1 per axis with
  diagonals normalised to length 1. On touch, `touch_stick` in `_config()` adds
  a touch stick for either one: a finger on the left one drives stick 1, and one
  on the right one stick 2, whatever the last source. Without the right one,
  stick 2 reads `0, 0` on touch. An arrow key bound to an action, by the player in the pause menu or
  by the game's `default_keys`, stops feeding stick 2. Check `input.last_source() == input.SOURCE_GAMEPAD` to tell a
  real pad apart.
  Any `n` other than 1 or 2 is an argument error.
- `input.trigger(n)` — returns trigger `n` (1 = left/L2, 2 = right/R2) as a
  number in `0..1`, from released to fully pulled. A game that only wants
  buttons never needs it: `input.held(input.L2)` fires from half pulled. Pads
  that report their triggers as buttons read `0` or `1`, and so does every pad
  where the platform reports no analog trigger axis (web browsers, Android
  before the pad's first motion event); there `L2`/`R2` fire at the platform's
  own press point rather than at half pull. It reads the physical trigger of the
  most recently active pad, whatever `L2` and `R2` are bound to; when the last source isn't a pad, it reads `1` while the `L2`/`R2` action
  is held (keyboard or touch) and `0` otherwise. Any `n` other than 1 or 2 is an
  argument error.

#### Several players

`pressed`, `held`, `released`, `mapping_for`, `last_source`, `stick` and
`trigger` take an optional **player** as their last argument, 1 to 4. With it
they read only that player's device; without it, or with `nil`, they read
anyone's.

```lua
function _update(dt)
  for player = 1, 2 do
    local fighter = State.fighters[player]
    if input.held(input.LEFT, player) then fighter:walk(-1, dt) end
    if input.pressed(input.BTN1, player) then fighter:punch() end
  end
end
```

The keyboard, the touch overlay and each gamepad are one device each. A device
that belongs to nobody **joins** the first time it presses an action: it becomes
the lowest free player number, and that press already counts as the player's. A
gamepad nobody touches never takes a number.

- `input.joined(player)` — true while that player has a device.
- `input.clear_players()` — frees every number. Call it as a join screen opens,
  or whoever worked your title screen keeps a number the match needs. Each device
  joins again on its next press; a button already held doesn't count.

A player who hasn't joined holds nothing: buttons read `false`, sticks and
triggers `0`, `mapping_for` and `last_source` `nil`. A player number that isn't a
whole number from 1 to 4 is an argument error.

- **Leave the player out in single-player code.** Someone who starts on the
  keyboard and picks up a gamepad becomes player 2. A character that keeps its
  number in a field can serve both: `input.held(input.LEFT, self.player)` reads
  anyone while `self.player` is `nil`.
- **A gamepad that disconnects frees its number**, and the next device to join
  takes the lowest free one, so a player who reconnects gets their number back on
  their first press. If several drop at once, they get numbers in the order they
  press. The game keeps running: check `input.joined` to pause it.
- Presses in the pause menu join nobody, a reset frees every number, and live
  reload keeps them.
- Key and gamepad remaps are shared by all players.
- The arrow keys, the right stick and the right touch stick fire no action, so a device
  can't join with them.
- A player on the touch overlay reads as `input.SOURCE_KEYBOARD`.
- Two people on one keyboard need [raw keys](#direct-keyboard-if-you-really-need-it).

[`examples/versus.lua`](https://github.com/nekomata-engine/nekomata/blob/main/examples/versus.lua)
is a two-player game with a join screen.

#### Mouse

- `input.mouse()` — returns `x, y` for the cursor in game-space pixels (so the
  values line up with `gfx.*` coords regardless of window size or pixel-perfect
  scaling). When the cursor sits over the letterbox bars the values fall outside
  `0..neko.GAME_W` / `0..neko.GAME_H`, so a bounds check is the idiomatic way
  to detect "cursor is off the play area." See
  [`examples/mouse`](https://github.com/nekomata-engine/nekomata/blob/main/examples/mouse/main.lua).
- `input.mouse_delta()` — returns `dx, dy`, how far the mouse moved this frame, in
  game-space pixels: positive to the right and down, with fractions, so slow
  movement on a big window isn't lost. Use it to **steer by movement** (a paddle,
  a dial, a turning view), and `input.mouse()` to point at something. Hold the
  mouse for it with `input.set_mouse_grabbed(true)`: `input.mouse()` then stops at
  the sides of the view, but `input.mouse_delta()` goes on:

  ```lua
  local _, dy = input.mouse_delta()
  State.paddle_y = util.clamp(State.paddle_y + dy, 0, neko.GAME_H)
  ```

  A free mouse has a delta too, until it leaves the window. Like
  `input.mouse_scroll()`, it's per frame: don't multiply it by `dt`, and movement
  during a hitstop isn't kept for later. It returns `0, 0` for what isn't the
  player's hand moving the mouse:
  - the frame the mouse is taken or let go;
  - the pause menu, a script error or another window in front, and the first
    frame after them;
  - a finger on the web, the window changing size, and the first move after
    either;
  - always on Android and in `nekomata check`.
- `input.mouse_over(x, y, w, h)` — true when the cursor is inside the window and
  over the rectangle at `x, y` sized `w` x `h`, in game-space pixels. The
  left/top edges are inside and the right/bottom edges (`x + w`, `y + h`) are
  outside. `input.mouse_over(0, 0, neko.GAME_W, neko.GAME_H)` is true only when
  the cursor is over the play area (not the letterbox bars or outside the
  window). Handy for hover checks on buttons.
- `input.mouse_held(button)` — true while `button` is held.
- `input.mouse_pressed(button)` — true the frame `button` first went down.
- `input.mouse_released(button)` — true the frame `button` first went up.
- `input.mouse_scroll()` — per-frame vertical scroll delta. Returns a number:
  positive when scrolled up this frame, negative when down, `0` when no scroll.
  Works the same on a mouse wheel and on a trackpad two-finger swipe. Match on
  `> 0` / `< 0` rather than `== 1` since trackpads emit fractional values:

  ```lua
  local s = input.mouse_scroll()
  if s > 0 then slot = math.max(1, slot - 1) end
  if s < 0 then slot = math.min(N, slot + 1) end
  ```

- `input.MOUSE_LEFT`, `input.MOUSE_RIGHT`, `input.MOUSE_MIDDLE` — the supported
  buttons.
- `input.touch_overlay_visible()` — true while the player sees the touch
  overlay, the on-screen buttons and sticks from `_config().touch_buttons` and
  `touch_stick`. Use it to name them in a hint, where `input.mapping_for` would
  name a key:

  ```lua
  local function jump_hint()
    local is_on_gamepad = input.last_source() == input.SOURCE_GAMEPAD
    if input.touch_overlay_visible() and not is_on_gamepad then return "Tap 1 to jump" end
    return "Press " .. (input.mapping_for(input.BTN1) or "?") .. " to jump"
  end
  ```

  Check it each frame: in a browser the overlay can appear while the game runs,
  and in `_init` it's always false. It's also false on native desktop, in
  `nekomata check`, and for the buttons the website adds to a game that asks for
  no overlay.
- `input.set_mouse_visible(visible)` — show or hide the OS cursor over the game
  window. Callable from `_init` to hide the cursor before the first frame draws
  (handy for games that render their own cursor sprite).
- `input.mouse_visible()` — true when the OS cursor is currently shown. Reflects
  the latest `set_mouse_visible` call synchronously, so toggling reads
  consistently: `input.set_mouse_visible(not input.mouse_visible())`.
- `input.set_mouse_grabbed(grabbed)` — keep the mouse inside the game view, or
  let it go. For games that aim with the mouse, where a click outside the window
  would switch to another program. While the mouse is held:
  - the OS cursor is hidden, whatever `set_mouse_visible` says, so draw your own;
  - `input.mouse()` follows the movement and stops at the sides of the view, so
    it never reports the letterbox bars.

  The engine lets go in the pause menu, on a script error and while another
  window is in front, and takes the mouse again afterwards, where it was. A reset
  lets go for good. There is nothing to hold on Android.
- `input.mouse_grabbed()` — true while the mouse is held.

  **On the web, the browser decides.** It gives the mouse only on a click or a
  key press, so a call made in `_init` takes effect at the player's next one. Esc
  takes the mouse back and opens the pause menu. Some pages that embed a game
  don't allow it at all. Show a hint while the mouse is free:

  ```lua
  if not input.mouse_grabbed() then
    gfx.text("Click to play", 8, 8, gfx.COLOR_WHITE)
  end
  ```

#### Direct keyboard (if you really need it)

For dev hotkeys (toggling debug overlays, screenshotting, F-key shortcuts) and
for keyboard-and-mouse-only games, you can read raw keyboard state by key:

- `input.key_pressed(key)` — true the frame `key` first went down.
- `input.key_held(key)` — true while `key` is held.
- `input.key_released(key)` — true the frame `key` first went up.

```lua
if neko.IS_DEV and input.key_pressed(input.KEY_F1) then
  State.show_debug = not State.show_debug
end
```

**Use sparingly for gameplay.** These bypass the action/keymap system on
purpose, meaning they don't honor the player's pause-menu key remaps and they
don't fire from a gamepad. Anything a player should be able to remap, or that a
controller player needs to reach, belongs on `input.held` / `input.pressed` /
`input.released` with an abstract action.

Available constants (all `input.KEY_*`): letters `A`–`Z`, digits `0`–`9`,
function keys `F1`–`F12`, `SPACE`, `ENTER`, `ESCAPE`, `TAB`, `BACKSPACE`,
`DELETE`, arrows (`LEFT`, `RIGHT`, `UP`, `DOWN`), modifiers (`LSHIFT`, `RSHIFT`,
`LCTRL`, `RCTRL`, `LALT`, `RALT`), and punctuation (`BACKTICK`, `MINUS`,
`EQUAL`, `LBRACKET`, `RBRACKET`, `BACKSLASH`, `SEMICOLON`, `APOSTROPHE`,
`COMMA`, `PERIOD`, `SLASH`). Numpad and the navigation cluster
(Insert/Home/End/PgUp/PgDn) aren't exposed.
[Open an issue](https://github.com/nekomata-engine/nekomata/issues/new) or submit a PR
if you need them.

Raw gamepad reads (individual face buttons by index) are intentionally not
exposed; the sticks and triggers come through `input.stick` and
`input.trigger`. The abstract `input.held(input.BTN1)` family
covers gamepad input; if you need finer-grained control than that, you've likely
outgrown Nekomata. Fork the engine or use Love2D!

### `synth`

Sound generated and mixed on the audio thread: tones from the models, and
`.wav` files under `sfx/` played as [samples](#samples). A voice can sustain
like music as readily as it fires a one-shot effect; `examples/jumper.lua` uses
it for both a bass riff and a sustained pad chord progression, and
`examples/sound` plays `.wav` sound effects. See also `examples/presets`, which plays every
factory preset, every [factory word](#factory-words) and a short demo song per genre. The tools window's [instrument editor](#instrument-editor) shapes
a voice's opts by ear and saves them as an instrument file you `require`.

A voice is started on one of two volume buses, matching the two pause-menu
sliders, so the player's sliders attenuate the sounds they expect:

- `synth.sfx(opts)` starts a voice on the **SFX** bus (the pause-menu SFX
  slider). Use it for sound effects (jumps, coins, lasers).
- `synth.music(opts)` starts a voice on the **Music** bus (the pause-menu Music
  slider). Use it for synthesized music (bass lines, pads, arps).

Both take the same `opts` and return a voice `id`. The choice of bus is the only
difference; pick the one that matches how a player thinks of the sound, so the
right slider controls it. All `opts` fields are optional:

- `model` (integer): the model constant the voice plays (default `synth.VA`;
  see [Models](#models) below). Any other number is an error.
- `harmonics`, `timbre`, `morph` (number): the model's three controls, `0..1`
  each (default `0.5`).
- `dx7` (string): the DX7 voice `synth.SIX_OP` plays (see [Models](#models)).
- `words` (list of strings): words `synth.SPEECH` speaks, from
  `nekomata word` (see [Models](#models)).
- `filter`, `cutoff`, `resonance`, `amp`, `aux`, `low_pass_gate`,
  `gate_decay`, `gate_color`: the model's tone (see [Tone](#tone) below).
- `freq` (number): frequency in Hz (default `440`).
- `volume` (number): `0..1` on top of the voice's bus volume (default `1`).

- `shape` (integer): envelope constant, one of `synth.AHD` (default),
  `synth.ADSR`, `synth.DRUM`. `AHD` and `DRUM` self-terminate (fire-and-forget
  one-shots); `ADSR` sustains until `synth.stop(id)`. A struck model, or a
  part behind the low-pass gate, can go without an envelope and shape its own
  decay (see the struck models in [Models](#models), and `low_pass_gate` in
  [Tone](#tone)).
- `attack`, `hold`, `decay`, `release` (number): envelope times in ms.
- `sustain` (number): `0..1` ADSR sustain level (default `1`).
- `slide` (number): pitch bend in semitones (`+` up, `-` down) reached over
  `slide_ms` then held (default `0`). The arcade jump/coin/laser knob. A
  song's glide between notes is a different thing: the `PSL` step command
  (see "Step commands").
- `slide_ms` (number): slide window in ms (defaults to `decay`).
- `mods` (list): up to four modulators, in place of the envelope and slide
  above (see [Modulators](#modulators) below).

The id-based controls are bus-agnostic (they act on a voice by `id` regardless
of which bus it plays on):

- `synth.stop(id)` releases the voice with this `id` into its envelope release.
  A no-op if no live voice matches; self-terminating one-shots do not need it.
- `synth.stop_all()` releases every active synth voice (both buses).
- `synth.is_playing(id)` is `true` while the voice with this `id` still
  sounds: from the `synth.sfx` or `synth.music` call that started it until it
  runs out, is stolen by a newer note, or a `synth.stop` has released it to
  silence (its release tail still counts). `false` for an unknown id. There is
  no check by instrument: keep the ids you need.
- `synth.set_freq(id, hz)` moves a sounding voice to a new pitch at once,
  click-free (continuous oscillator phase). Call it every frame for portamento,
  vibrato, or sirens.
- `synth.set_volume(id, vol)` swells or fades a sounding voice's volume
  (`0..1`), on top of its bus volume. The change ramps in over about 5 ms, so
  it doesn't click.
- `synth.set_pan(id, pan)` moves a voice left or right of its instrument's
  [pan](#pan) (`-1` hard left, `1` hard right, `0` the instrument's own place).
  It moves every part together: they add up with each part's own `pan`,
  clamped to `-1..1`. The change glides over about 5 ms, and
  lands at once on a voice that hasn't sounded yet (right after `synth.sfx`).
  Call it every frame to make a sound follow something across the screen.
- `synth.space(name)` switches the reverb and the delay to another
  [space](#spaces); `synth.space()` goes back to the default.

Up to 128 voices play at once across both buses; one more note-on steals the
quietest, always a whole instrument. A device that can't mix them all in time
plays fewer: when the mixer is about to fall behind, the quietest voices fade
out, and new notes take the place of the quietest until it has time to spare
again. It never goes under 16 voices, which every target plays whatever their
instruments. So count on 16, and keep the voices past them for sounds that a
slow phone can do without. Light voices, of one part without reverb or delay,
cost a fraction of heavy ones. `synth.is_playing(id)` tells whether a voice is
still there. The synth is paused and resumed alongside music by the pause menu, and
`synth.stop_all` runs on game reset so a held tone never survives the wipe.

#### Instruments

The `opts` above describe one sound, a **part**. An **instrument** layers up to
two parts that sound together from one note-on, as one voice with one id: list
them under `parts`, and keep `freq` and `volume` at the top, where they belong
to the whole instrument. A table without `parts` is an instrument of one part.

```lua
-- A land thud: a falling square and a short noise burst, one id.
synth.sfx({ freq = 110, parts = {
  { model = synth.VA, morph = 1, decay = 120, slide = -12 },
  { model = synth.PARTICLE, harmonics = 0, timbre = 1, decay = 60, pin = 3000 },
} })
-- A coin: two blips, the second a fourth up and 60 ms later.
synth.sfx({ freq = 988, parts = {
  { model = synth.VA, morph = 1, decay = 60 },
  { model = synth.VA, morph = 1, decay = 200, transpose = 5, delay = 60 },
} })
```

`synth.VA` at `morph = 1`, with `harmonics` and `timbre` at their default
`0.5`, is a plain square; `synth.PARTICLE` at `harmonics = 0`, `timbre = 1`,
pinned high, is a hiss.

Each part takes every field above but `freq` and `volume`, plus where it sits
against the note:

- `transpose` (number): semitones from the note (default `0`).
- `detune` (number): cents from the note, on top of `transpose` (default `0`).
  Two parts detuned a few cents apart beat against each other.
- `pin` (number): a fixed pitch in Hz the part plays on every note, ignoring
  the note, `synth.set_freq` and a song's glide (its own `slide` still
  bends it). For a noise or click layer that shouldn't follow the melody.
- `delay` (number): ms after the note-on before the part starts (default `0`).
- `pan` (number): how far left or right of the instrument's [pan](#pan) the
  part sits (default `0`).

`synth.stop` releases every part, and cancels a part still waiting out its
delay: it never starts. A song step's note ending (the next note, a rest)
doesn't cancel it: the late part starts on time and plays the note for as
long as it was held, then releases. `synth.set_freq` moves every unpinned part and keeps
each one's `transpose` and `detune`; `synth.set_volume` scales both parts. More
than two parts is an error.

A song plays instruments too (`instruments` in `song.compile`).
Its step volume scales both parts, a rest releases both, and a `PSL` glide
moves every unpinned part, keeping its `transpose` and `detune`. A `slide_ms`
beside `parts` timed the retired step slide, and is an error now (see
[Migrating from the step slide](#migrating-from-the-step-slide)); a part's own
`slide_ms` is its slide's window.

#### Samples

A part can play a recording, a **sample**, in place of a model: `sample =
"kick"` plays `sfx/kick.wav`. It plays in the synth's mixer like any part, so
it starts on its song step to the sample, and feeds the reverb and delay by
its instrument's `reverb` and `delay_send`.

```lua
-- A kick, played as a sound effect at its recorded speed.
synth.sfx({ sample = "kick", freq = 261.63 })
-- A sample layered with a model: a snare under a burst of noise.
synth.sfx({ freq = 261.63, parts = {
  { sample = "snare", filter = synth.HIGHPASS, cutoff = 0.4 },
  { model = synth.PARTICLE, harmonics = 0, timbre = 1, decay = 40, amp = 0.3 },
} })
```

- A sample is a mono or stereo `.wav` file under `sfx/`: 8, 16, 24 or 32-bit
  PCM, or 32 or 64-bit float. A stereo file stays stereo: `pan` balances it,
  and the part's filter runs on each side.
- C4 (261.63 Hz) plays it at the speed it was recorded. Other notes, and the
  part's `transpose`, `detune` and `pin`, play it faster or slower, which
  moves its pitch with its length. `synth.sfx`'s `freq` defaults to 440 Hz
  (A4), nine semitones up, so a sound effect names its `freq`.
- It plays a stretch of the sample in its **play mode**. `start` is where the
  stretch starts and `length` how long it is, each a fraction `0..1` of the
  whole sample (defaults 0 and 1); a stretch running past the sample's end
  stops there. `play_mode` is one of:
  - `synth.FORWARD` (the default): from the start to the end, once.
  - `synth.REVERSE`: from the end back to the start, once.
  - `synth.FORWARD_LOOP`: from the start to the end, then from `loop_start`
    to the end over and over.
  - `synth.REVERSE_LOOP`: from the end back to `loop_start`, over and over.
  - `synth.PING_PONG`: from the start to the end, then back and forth
    between the end and `loop_start`.
  - `synth.REVERSE_PING_PONG`: from the end back to `loop_start`, then back
    and forth.

  `loop_start` is a fraction of the whole sample too (default 0); one before
  `start` loops from `start`. A `start`, `loop_start` or `length` outside
  `0..1`, or an unknown `play_mode`, is an error where the instrument plays or
  compiles.
- A mode that plays once ends the part at the stretch's end, even while its
  envelope holds. A looping mode loops until the level modulator releases the
  part: hold it with an ADSR and `synth.stop` the voice, or let an AHD run
  out. Without an envelope of its own the part plays at full level while the
  note is held and fades over a second after a note-off.
  The filter, `amp`, modulators, `delay`, `pan` and send levels work as on a
  model part; `harmonics`, `timbre`, `morph`, `aux` and the low-pass gate do
  nothing.
- Modulators can aim at `synth.START`, `synth.LOOP_START` and
  `synth.LENGTH`, moving each by up to the whole sample (`amount` `-1..1`);
  the sum stays within `0..1`. An LFO on `LOOP_START` sweeps the loop
  through the sample while it plays.

  ```lua
  -- A held pad from a vocal: one pass, then the last third looping.
  local id = synth.music({ sample = "aah", freq = 261.63, shape = synth.ADSR,
    release = 300, play_mode = synth.FORWARD_LOOP, loop_start = 0.66 })
  ```
- `slices` (a whole number, `1..128`, default `1`, off) cuts the sample
  into that many equal **slices**, and the note picks one: C0 the first, C#0
  the second, and so on up. A slice plays from its own start to its own end
  at the sample's recorded speed, whatever the note; `transpose`, `detune`
  and `pin` still move its pitch. A note above the last slice, or below C0,
  plays nothing. On a sliced part, `start`, `loop_start` and `length` are
  fractions of the slice, and it plays in the part's `play_mode`.

  ```lua
  -- A drum loop of four hits: C0 to D#0 play them in turn.
  synth.sfx({ sample = "break", slices = 4, freq = 16.35 })
  ```
- [`degrade`](#tone) works on a sample part as on a model part, for a lo-fi
  crunch. On a sample, any `degrade` above `0` also stops interpolating
  between the file's frames. It keeps the sample's speed and pitch: only the
  rate it is read at drops.

  ```lua
  synth.sfx({ sample = "voice", freq = 261.63, degrade = 0.6 })
  ```
- In a song, the [step commands](#step-commands) `STA`, `LOP`, `LEN`,
  `DEG`, `SLI` and `PLY` set these controls from a step.
- A part names a `model` or a `sample`, not both. One naming a file the
  project lacks, or one that isn't a sample, is an error where the
  instrument plays (`synth.sfx`, `synth.music`) or compiles (`song.compile`),
  naming the file.
- Saving a sample in dev mode reloads it: notes played after the save play
  the new file, while those already playing finish on the old one.

#### Reverb

Every synth voice can play in one shared room: the synth's **reverb**, Mutable
Instruments' reverb from Rings and Elements. An instrument's `reverb` (number,
`0..1`, default `0`) is how much of it feeds the room, shared by both its
parts; set it beside `parts`, or among a one-part table's fields:

```lua
synth.sfx({ model = synth.STRING, reverb = 0.4 })
synth.music({ reverb = 0.6, parts = { { model = synth.VA }, { model = synth.FM2 } } })
```

The voice feeds the room after its `volume` and its bus slider, so the
pause menu's SFX or Music slider at zero leaves no tail either. The dry mix
stays mono; the room returns different tails on the left and the right, so
a wet voice sounds wide. The tail rings on after the note ends, and a reset
(F5) silences it. Only synth voices reach the reverb: sampled sound effects
and streamed music play dry. An instrument without `reverb` plays as it did.
The room's decay, tone and level are the project's
[sends settings](#sends-settings). A song's `SRV` step command sets the
level for one step (see [Step commands](#step-commands)).

#### Delay

Beside the room, every synth voice can echo through one shared **delay**.
An instrument's `delay_send` (number, `0..1`, default `0`) is how much of it
feeds the delay, shared by both its parts, set where `reverb` is:

```lua
synth.sfx({ model = synth.MODAL, delay_send = 0.5 })
synth.music({ reverb = 0.3, delay_send = 0.4, parts = { { model = synth.VA } } })
```

It is `delay_send`, not `delay`: a part's `delay` is how many ms after the
note-on it starts. The echoes come back every 300 ms by default, each quieter and
darker than the one before, and bounce from left to right. Like the reverb,
the delay is fed after the voice's `volume` and bus slider, rings on after
the note ends, is silenced by a reset (F5), and only hears synth voices. The
two are side by side: the echoes don't go through the room. The echo time,
feedback, tone, width and level are the project's
[sends settings](#sends-settings). A song's `SDL` step command sets the
level for one step (see [Step commands](#step-commands)).

#### Pan

An instrument's `pan` (number, `-1..1`, default `0`) is where it sits between
left and right: `-1` hard left, `1` hard right. It is set where `reverb` is:

```lua
synth.sfx({ model = synth.BASS_DRUM, pan = -0.5 })
synth.music({ pan = 0.3, parts = { { model = synth.VA }, { model = synth.FM2 } } })
```

Each entry of `parts` can have a `pan` of its own (`-1..1`, default `0`): how
far that part sits from the instrument's pan. It spreads a sound wide, while
the instrument's pan still places the whole:

```lua
-- Two detuned saws, one to each side.
synth.music({
  parts = {
    { model = synth.VA, detune = -6, pan = -0.6 },
    { model = synth.VA, detune = 6, pan = 0.6 },
  },
})
```

A part sits at the instrument's pan plus its own plus the voice's
(`synth.set_pan` or `PAN`), plus whatever its [modulators](#modulators) aimed
at `synth.PAN` add, and the sum is clamped to `-1..1`: under a `pan` of `0.5`,
a part's `0.75` is hard right. In a one-part table without `parts`, `pan` is
the instrument's. A sine LFO on `PAN` auto-pans the part:

```lua
synth.music({
  model = synth.VA,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, release = 200 },
    { lfo = synth.LFO_SINE, rate = 0.5, dest = synth.PAN, amount = 0.8 },
  },
})
```

A centred voice plays exactly as loud as before; a voice keeps the same
loudness as it moves, so a hard-panned one is a little louder on its side
(√2, about +3 dB). The delay hears every voice where it sits: at a delay
`width` of `0` a panned voice echoes from its own side, and at `1` the
ping-pong starts on the left whatever the pan. The reverb's room comes back
from both sides, a little quieter (3 dB) for a hard-panned voice. A game moves a
playing voice with `synth.set_pan`, and a song with the `PAN` step command;
both move every part together. A dry bounce stays centred (the game pans the sound effect when it plays it);
a wet one keeps the instrument's pan, its parts' and their pan modulators. A sample part pans like
any other part.

#### Sends settings

The reverb and the delay are set once for the whole project, in an optional
`sends.lua` at its root. It returns a table of plain values; every key is
optional, and a missing one keeps its default:

```lua
return {
  reverb = {
    decay = 0.5, -- 0..1: a short room to a long hall
    tone = 0.5,  -- 0..1: dark to bright
    level = 0.5, -- 0..1: how loud the room returns
  },
  delay = {
    time = 300,     -- 1..2000 ms between echoes
    feedback = 0.4, -- 0..1: one echo to a long trail
    tone = 0.5,     -- 0..1: how bright the echoes stay
    width = 1,      -- 0..1: echoes from each voice's side to full ping-pong
    level = 0.5,    -- 0..1: how loud the echoes return
  },
}
```

The values above are the defaults, which apply when the project has no
`sends.lua`. The file runs with no standard library and must return a table.
If it doesn't (a syntax error, say), a warning names the problem and every
setting keeps its default; a value out of its range or no number, and a key
the file doesn't know, each get a warning too, and the default stands for that
value.

`sends.lua` ships in an export like any other project file. In `nekomata dev`, saving it applies the new settings at once
without re-running your script or stopping songs, and tails already ringing
carry on; a delay time change glides the echoes to the new time, bending
their pitch on the way, rather than clicking. The tools window reads the same
file, so the instrument editor's preview sounds as the game does (it plays
through the [space](#spaces) open in the [Sends tab](#sends)).

#### Spaces

A game can switch the sends between **spaces**: a cave level that echoes, a
hall, a dry title screen. A space is a set of the sends settings; there is
still one reverb and one delay. `sends.lua` is the **default space**, and every
file in a `sends/` folder at the project root is another, named by its file:

```
my_game/
  sends.lua      -- the default space
  sends/
    cave.lua     -- the space "cave"
    hall.lua     -- the space "hall"
```

Each space file has the same format as `sends.lua`, with the same defaults and
warnings. `default` names the default space, so a `sends/default.lua` is
skipped with a warning. Switch with `synth.space`:

```lua
synth.space("cave") -- the sends play the settings of sends/cave.lua
synth.space()       -- back to the default space
```

A switch applies at once, and tails already ringing ring on under the new
settings. Every space is read and checked when the game starts, so a broken
space file warns before a scene needs it, and a switch reads no file. A name
with no file raises an error naming the file looked for and the spaces there
are. Lua can't set the values themselves: they live in the files.

A game starts in the default space, and a reset (F5) goes back to it and
silences the tails. A song never changes the space. A project with no
`sends/` folder has only the default space and sounds as it does without one.
The `sends/` files ship in an export with the rest of the project, and live
reload never re-runs your script for them.

#### Migrating from patches

Before instruments, a part played one of five **waveforms** (`wave =
synth.SINE`, `SAW`, `SQUARE`, `NOISE` or `TRIANGLE`, shaped by `param`), and
the tools window kept **patch files** under `patches/`. Both are gone (ADR
0021): every part plays a model, and instrument files live in
`instruments/`, linked as `require("instruments.<name>")`. Old sounds fail
loudly rather than play silence: reading `synth.SAW` is an error, as is a
part with `wave` or `param`, a pattern's `opts.patches` (now
`opts.instruments`; a one-track pattern's `opts.patch` is now
`opts.instrument`), or a `require("patches.<name>")` in a pattern file. Each
error says how to migrate.

Run `nekomata migrate` in the project (or `nekomata migrate path/to/game`).
It moves every `patches/*.lua` to `instruments/`, turning each waveform part
into the model below with its envelope aimed at the level and its slide
aimed at the pitch (as [modulators](#modulators)), and rewrites
`require("patches.<name>")` to `require("instruments.<name>")` in every
`.lua` file, and `patches =` to `instruments =` in pattern files. Running it
again changes nothing. A file it can't read, or whose `instruments/` file
already exists, is left where it is with the reason.

Sounds written in game code (`synth.sfx` and `pattern.compile` tables) are
yours to change, by the same table. `pattern.compile` itself is gone now: once
its tables are changed, turn them into songs as in
[Migrating from patterns](#migrating-from-patterns).

| Waveform           | Model                                                                  | `amp`      |
| ------------------ | ---------------------------------------------------------------------- | ---------- |
| `SINE`             | `synth.FM2`, `timbre = 0`                                              | 1.67       |
| `SAW`              | `synth.VA`, `timbre = 0`, `morph = 0.48`                               | 3.0        |
| `SQUARE`           | `synth.VA`, `morph = 1` (`param` of `d`: `timbre = (min(d, 1-d) + 0.15) / 1.3`) | 4.1 |
| `NOISE`            | `synth.PARTICLE`, `harmonics = 0`, `timbre = 1`, `pin = 20000 × 2^(-2.4 × param)` | about 3 |
| `TRIANGLE`         | `synth.VA`, `timbre = 0`, `morph = 0`, `aux = 1`                       | 1.76       |

Other controls stay at `0.5`. A model plays quieter than the waveform it
replaces, so set the part's `amp` to the last column and keep the `volume`
(`nekomata migrate` does this; `amp` goes up to `8`, unlike `volume`). Noise
never followed the note, so its part is pinned and drops its `slide`.

#### Migrating from the step slide

Before step commands, a pattern step glided with `slide = true` (ADR 0016):
on a note a retriggered glide over the instrument's `slide_ms`, set beside
`parts`, and on a tie a legato glide to the next note over one step. The
`PSL` step command does both now (ADR 0025): see "Step commands". A step with
`slide`, in a song or a pattern file, is an error that
says to run `nekomata migrate`, as is a `slide_ms` beside `parts`.

`nekomata migrate` rewrites the project's pattern files: a sliding note gets
`PSL` with its instrument's step-slide time in ticks at the file's `bpm` and
`steps_per_beat` (rounded, `01` to `FF`; a tick is a sixth of a step), and a
sliding tie becomes `PSL06` on the track's next note, even when that note slid
too: the tie's one-step glide is what played. A note that already has
a step command keeps it and loses the glide, with a message. It then removes
the `slide_ms` beside `parts` from instrument files; a one-part instrument
written flat keeps its `slide_ms`, the window of its own `slide`. Running it
again changes nothing.

Patterns written in game code (`pattern.compile` tables, which then become
songs as in [Migrating from patterns](#migrating-from-patterns)) are yours to
change the same way: replace `{ note = "E4", slide = true }` with `{ note = "E4",
cmd = "PSL03" }` (the ticks your glide took), and move a sliding tie's glide
onto the note after it as `PSL06`. A `PSL` glide is legato while the track's
note still sounds and retriggers once it has ended, so a sliding note after a
note that still sounds now glides without a new attack.

#### Migrating from patterns

Songs replace patterns (ADR 0028). `nekomata migrate` writes a song file
`songs/<name>.lua` for each pattern file `patterns/<name>.lua`, which plays
it as the pattern did, sample for sample:

- the song has one row and the pattern's `bpm`, and a looping pattern's
  row has a loop back (`loop_back = true`);
- each track becomes a phrase of the same name, at the pattern's
  `steps_per_beat`, starting on the track's instrument, in a chain of the
  same name holding just that phrase; the row's cells keep the pattern's
  track order, so the rightmost track's `TPO` still wins a tie;
- each instrument file the pattern links is linked once, under its file's
  name;
- in a one-shot pattern, the shorter tracks' phrases get rests up to the
  longest track's length, so they fall silent where the pattern's track ran
  out instead of repeating to fill the row.

A looping pattern starts every track over each time its longest track does,
where a phrase wraps on its own length; and a pattern's `HOP` sent its track
to a step of its own, where a phrase's ends the phrase. So in a looping
pattern a track whose length doesn't fit its longest track's a whole number
of times, or that `HOP`s, becomes a phrase that writes out the steps it
played, and in a one-shot pattern a track that `HOP`s becomes a phrase of
the steps it played until it ran out. No phrase keeps a pattern's `HOP`. A
`HOP` on the last step of a pass that never leads back to the first pass,
or one that keeps a one-shot track playing for ever, has no phrase: that
pattern file is left without a song, with the reason.

Calling any `pattern` function is an error now, naming `song` and
`nekomata migrate`. Migrate deletes nothing: the pattern files stay where
they are, and a song file that already exists is left as it is, so running
it again changes nothing. Migrate can't rewrite game code: it lists the
`.lua` files (and lines) that still call `pattern.*`. Play the song instead:

```lua
-- Before
local verse = require("patterns.verse")
Tune = pattern.compile(verse.tracks, verse.opts)
pattern.play(Tune)
local step = pattern.step(Tune)

-- After
Tune = song.compile(require("songs.verse"))
song.play(Tune)
local _, _, step = song.position(Tune, 0) -- the first track's step
```

`pattern.stop` and `pattern.stop_all` become `song.stop` and
`song.stop_all`. A pattern written in game code (a `pattern.compile` table)
becomes a song the same way migrate writes one: one row, a phrase and a
one-phrase chain per track. Once nothing calls `pattern.*`, delete
`patterns/`.

#### Migrating from the in-phrase HOP

A `HOP` used to jump within its own phrase: `HOP02` sent the track back to
step 2 of the same phrase, and a track that looped that way stayed in it.
Now a `HOP` works as on the M8: it ends the phrase, `HOPxx` plays the next
phrase from its step xx, and `HOPFF` silences the track until its row ends (see
[Step commands](#step-commands)). A song file written before plays
differently wherever a phrase `HOP`s.

`nekomata migrate` can't rewrite those `HOP`s, since nothing writes a loop
within a phrase now. It lists each song file whose phrases use `HOP`, with
those phrases, and changes nothing in them. Listen to each one. To repeat
part of a phrase, split it at the `HOP`'s target into phrases of its own
and repeat the part in the chain, or let a looping song repeat it.

#### Migrating from file sound effects

A `.wav` file under `sfx/` is a [sample](#samples), played by an instrument
with a sample part (ADR 0033). The `sfx` namespace is gone: every `sfx.*`
call raises an error naming `synth.sfx` and `nekomata migrate`. `nekomata
migrate` writes
`instruments/<name>.lua` for each `sfx/<name>.wav` that has none: one sample
part played once, with `freq = 261.63` (C4) so `synth.sfx` plays it at its
recorded speed. Then, in every `.lua` file:

- `sfx.play("jump")` becomes `synth.sfx(require("instruments.jump"))`.
- `sfx.play_ex("jump", volume, pitch, pan)` becomes the same call with the
  volume, pan and pitch laid over the instrument. The pitch ratio becomes a
  `transpose` in semitones (`12 * math.log(pitch, 2)`, worked out when the
  pitch is a number), and the defaults (1, 1, 0) are dropped:

  ```lua
  synth.sfx(setmetatable({ volume = 0.5, transpose = 12 },
    { __index = require("instruments.jump") }))
  ```

A wav whose name `require` can't find (one with a `.`, a space or a letter
outside ASCII, such as `hit.big.wav`) gets no instrument: migrate lists it,
so rename it to letters, digits, `_` and `-` and run migrate again.

It lists the uses of `sfx` it leaves, with their file and line: `sfx.stop`,
`sfx.stop_all`, `sfx.is_playing`, a `sfx.play` whose name is computed, one
naming a sound with no instrument file, and any other use of the table
(`sfx["play"]`, `local s = sfx`). Move those by hand: keep the id
`synth.sfx` returns, and pass it to `synth.stop(id)` or
`synth.is_playing(id)`. Running migrate again changes nothing.

#### Migrating from `loop`

A song used to say whether it looped with one field, `loop`, and each track
moved down its own column at its own pace, starting over on its own. Now
rows line up in time and carry [row markers](#song), so the `loop` field is
gone: `song.compile` refuses a song that still has it, naming
`nekomata migrate`, and the song editor opens such a file read-only.

`nekomata migrate` rewrites each song file in `songs/` that has `loop`:
`loop = true` becomes `loop_back = true` on the last row, and `loop = false`
just goes, since a song with no markers stops after its last row. A file
whose `loop` it rewrites into a marker is written as the song editor writes
it. Running it again changes nothing in the files.

A song file with no `loop` at all used to loop, as `loop` defaulted to true,
and now stops after its last row. Migrate can't tell a song written that way
from one meant to stop, so it leaves those files as they are and names each
song file that has no `loop` and no row marker. Give the row to loop back
from `loop_back = true` in each one that should loop.

A row whose chains differ in length plays differently now: its shorter
chains repeat and are cut off where the longest one ends, where before each
track wrapped on its own length. Migrate leaves those notes alone, since
there's no exact translation, and lists each such row of every song file,
with the song, the row (from 0, as the song grid numbers it) and the tracks
playing the shorter chains (`T1` to `T8` as 1 to 8). A song file that
doesn't open or compile is named with the reason, its rows unchecked. These
warnings come every time migrate runs, until you change the rows. Listen to
each one.

A song written in game code (a `song.compile` table) isn't migrated: delete
its `loop = true` and add `loop_back = true` to its last row's table.

```lua
-- Before
rows = { { "bass", "lead" } }, loop = true,

-- After
rows = { { "bass", "lead", loop_back = true } },
```

#### Modulators

Each part has four **modulator** slots. Each aims an envelope at one parameter
and moves it by up to an `amount` as the envelope rises and falls. The flat
`shape`/`attack`/.../`slide` fields above are shorthand for two of them: the
envelope aimed at the level, and the slide aimed at the pitch. To use the slots
yourself, give `mods`, a list of up to four tables (mixing it with the flat
envelope or slide fields is an error):

```lua
synth.sfx({
  model = synth.VA,
  freq = 220,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, attack = 3, decay = 200, sustain = 0.6, release = 80 },
    { shape = synth.DRUM, dest = synth.PITCH, amount = 12, decay = 40 },
    { shape = synth.AHD, dest = synth.TIMBRE, amount = 0.4, attack = 100, decay = 300 },
  },
})
```

Each entry's fields are optional:

- `shape`: `synth.AHD` (default), `synth.ADSR` or `synth.DRUM`.
- `dest`: what it moves, one of `synth.LEVEL` (default), `synth.PITCH`,
  `synth.HARMONICS`, `synth.TIMBRE`, `synth.MORPH`, or a [tone](#tone)
  control: `synth.CUTOFF`, `synth.RESONANCE`, `synth.AUX`, or a
  [sample](#samples) part's `synth.DEGRADE`, `synth.START`,
  `synth.LOOP_START` or `synth.LENGTH` (which move nothing on a model
  part), or `synth.PAN`, the part's [pan](#pan).
- `amount` (number, default `1`): for `LEVEL`, `0..1`: the level is scaled by
  `1 - amount + amount * envelope`, so `1` follows the envelope all the way
  and `0.5` dips to half; several level modulators multiply. For `PITCH`, in
  semitones (`+` up, `-` down). For the model, tone and sample controls,
  `-1..1`, added to the control and kept within `0..1`. For `PAN`, `-1..1`,
  added to where the instrument, the part and `synth.set_pan` place it and
  kept within `-1..1`; pan modulators on one part add up and move only that
  part. The filter follows its
  modulators every 12 samples (a quarter of a millisecond); `AUX` follows them
  every sample.
- `attack`, `hold`, `decay`, `sustain`, `release`: the envelope, in ms, with
  the same defaults as the flat fields. A `hold` of `synth.FOREVER` (the same
  as `math.huge`) holds forever, and an instrument file keeps it: the editor
  writes a slide turned into a modulator that way, so it never snaps back.

An `ADSR` modulator holds its sustain while the note is held and releases on
`synth.stop`; so does any modulator aimed at the level. An `AHD` or `DRUM`
modulator aimed elsewhere runs its course whatever the note does: a pitch drop
finishes after the stop. A part ends once a `LEVEL` envelope at amount `1`
runs out. A part whose level never runs out is a held note, like an `ADSR`
one: a `LEVEL` envelope at an amount below `1` (its level settles at `1 -
amount`), a level LFO, or no level modulator at all. It plays until
`synth.stop` (or its song's note-off), then fades out over 5 ms.
An attack of a few ms starts a sound without a click.

An entry with an `lfo` field is an **LFO** instead of an envelope: it repeats
a contour for as long as the part sounds, starting its cycle at the note-on.
It takes `dest` and `amount` as above, and swings the destination by up to
`amount` either way (`PITCH` with `amount = 0.3` is a gentle vibrato). Aimed
at `LEVEL`, it dips the level from full by up to `amount` (a tremolo). An LFO
never ends a part.

- `lfo`: the shape, one of `synth.LFO_TRIANGLE`, `synth.LFO_SINE`,
  `synth.LFO_RAMP_UP`, `synth.LFO_RAMP_DOWN`, `synth.LFO_SQUARE` (up for half
  the cycle, down for the other half).
- `rate` (number, default `1`): cycles a second.
- `sync`: instead of `rate`, a beat division the cycle lasts, locked to the
  tempo: `synth.SYNC_4_1`, `SYNC_2_1`, `SYNC_1_1` (four bars, two, one),
  `SYNC_1_2`, `SYNC_1_4` (one beat), `SYNC_1_8`, `SYNC_1_16`, `SYNC_1_32`, and
  the triplets `SYNC_1_4T`, `SYNC_1_8T`, `SYNC_1_16T`. In a song the tempo
  is the song's (its `bpm`, or the last `TPO`); played with `synth.sfx` or
  `synth.music`, which have no song clock, it is 120 bpm.

```lua
-- A bass whose filter opens and closes once a beat.
{ dest = synth.CUTOFF, amount = 0.4, lfo = synth.LFO_TRIANGLE, sync = synth.SYNC_1_4 }
```

#### Models

A **model** is the sound source every part plays: a synthesis method ported
from Mutable Instruments Plaits, shaped by three controls that each mean
something different per model. A part without `model` plays `synth.VA`.

```lua
synth.sfx({ model = synth.VA, freq = 220, harmonics = 0.5, timbre = 0.3,
            morph = 0.6, shape = synth.AHD, decay = 300 })
```

- `synth.VA`, virtual analog: two classic oscillators mixed. `timbre` brings in
  a square, from a thin pulse to an even square and then hard-synced for a
  tearing, vocal edge. `morph` shapes the other oscillator from a triangle
  (`0`) through notched saws, then fades it out toward `1`, leaving the square.
  `harmonics` detunes it against the first: in unison at `0.5`, sliding up (or
  down) through a fifth, an octave and an octave and a fifth to two octaves.
  In tune everywhere. Keep `timbre` below `0.5` for clean pulses (around
  `0.3` is hollow and reedy) and push it past `0.6` for sync leads; a slow
  LFO on `timbre` is pulse-width modulation. One of the loudest models.
- `synth.WAVESHAPING`: a triangle wave bent through a waveshaper and then
  folded back on itself, for hollow to metallic tones. `harmonics` picks the
  waveshaper's curve (a straight line at `0.5`, rounder or bumpier either
  side), `timbre` folds harder for more overtones, `morph` skews the triangle
  toward a ramp. Gentle below `timbre = 0.3`, growling between
  `0.4` and `0.6`, glassy and metallic above; an envelope on `timbre` makes a
  fold that opens on the attack and settles. In tune, about as loud as
  `synth.VA`.
- `synth.FM2`, two-operator FM: one sine bends the phase of another, for
  bells, electric pianos and basses. `harmonics` sets the frequency ratio
  between them, lingering on musical ratios; `timbre` how deep the bending
  goes; `morph` adds feedback, grittier below `0.5` and noisier above.
  The ratio sits still on whole ratios only: `harmonics` around `0.23`
  plays 1:1 (saw-like), around `0.47` plays 2:1 (hollow, clarinet-like), and
  just above each (`0.25`, `0.5`) a slightly detuned ratio beats against the
  note and reads a few cents sharp. `timbre` between `0.2` and `0.5` suits
  keys and basses, above `0.6` bells and clangs; an envelope on `timbre`
  falling from the attack is the classic FM pluck. One of the loudest models.
- `synth.FORMANT`: short bursts of a sine restarted on every cycle of the
  note, which sound like a vowel or a resonant filter. `timbre` sets the
  burst's frequency (the formant), `harmonics` the ratio of a second formant
  (below `0.5` the plain note bleeds in), `morph` the shape of each burst.
  A slow LFO on `timbre` makes it talk. Low notes play slightly sharp (about
  ten cents at C2), so tune bass parts by ear. A little quieter than
  `synth.VA`.
- `synth.ADDITIVE`: 24 sine harmonics whose levels form a peak. `timbre`
  moves the peak up the harmonic series, `morph` narrows it from a broad
  spread to a single harmonic, `harmonics` ripples it. Keep `timbre`
  low (below `0.4`) for a sound whose pitch is the note: a narrow peak high
  up is heard as that harmonic, an octave or more above. Its aux output is
  an organ, eight drawbar-like harmonics. Some 4 dB quieter than `synth.VA`.
- `synth.WAVETABLE`: a grid of single-cycle waves, read smoothly between
  neighbours. `timbre` and `morph` pick a column and a row of an 8 by 8
  bank, `harmonics` the bank; past the middle it goes back down the banks
  and steps between waves instead of blending them. The first bank
  (`harmonics` below `0.25`) is soft and quiet, 6 dB or more under
  `synth.VA`; the banks from `0.3` up are brighter and louder. A slow LFO on
  `morph` sweeps through the waves. The aux output is the same sound at 5-bit
  resolution, a lo-fi edge.
- `synth.CHORDS`: a four-note chord on one note. `harmonics` picks the chord
  (octaves, fifth, sus4, minor, minor 7th, 9th and 11th, 6/9, major 9th,
  major 7th, major), `timbre` its inversion, `morph` its sound, from organ
  through string machine to wavetables. A chord has no single pitch:
  use it for pads and stabs over a bass, and play the root as `freq`. A
  slower attack (tens of ms) makes it a pad. About as loud as `synth.VA`.
- `synth.SPEECH`: sung vowels. `morph` picks the vowel, `timbre` shifts the
  formants (a smaller or larger throat), `harmonics` moves from a filtered
  pulse (`0`) through 8-bit SAM-style sines (`0.5`) to LPC (`1`), the
  speaking-toy technique, which starts each note on a short consonant. Given
  `words`, it speaks them instead (see below). A slow LFO or an
  envelope on `morph` moves through the vowels over a note, which is what
  makes it sound like singing. The SAM range is the quietest (about 9 dB
  under `synth.VA` at full level, and `timbre` and `morph` don't change that);
  LPC, from `harmonics = 0.7` up, is some 12 dB louder. Raise a SAM part with
  `amp` rather than the controls.
- `synth.VA_VCF`, virtual analog with a filter: one oscillator, plus a
  sub-oscillator an octave down, through a resonant low-pass filter that
  saturates when pushed. `timbre` opens the filter. `harmonics` sets the
  resonance, none at `0.5` and rising toward either end; below `0.5` the
  filter is steeper (four poles), above it gentler but peakier. `morph` goes
  from a saw (`0`) to a square (`0.5`), narrows it to a thin pulse (`0.75`)
  and widens it back, bringing in the sub-oscillator near either end. The aux
  output is the filter's high-pass instead. The cutoff tracks the
  note: `timbre = 0.2` sits on the fundamental and each `0.1` above opens it
  an octave, so `0.3` to `0.5` is a usual bass or lead range. An AHD
  envelope on `timbre` is the classic filter sweep. In tune, about as loud as
  `synth.VA`.
- `synth.PHASE_DISTORTION`, phase distortion in the style of Casio's CZ
  synths: a sine read with a bent phase. A second oscillator does the
  bending; `harmonics` sets its pitch against the note (snapping to musical
  ratios), `timbre` how hard it bends, from a pure sine at `0` to a bright,
  resonant buzz, and `morph` skews its shape. On the main output the bending
  oscillator restarts with every cycle of the note, which sounds like a
  resonant filter sweeping; on the aux output it runs free, which gives
  clangorous, bell-like tones. The loudest model at its defaults, a
  couple of dB over `synth.VA`; an envelope on `timbre` is the CZ's filter
  sweep. In tune.
- `synth.WAVE_TERRAIN`, wave terrain synthesis: a point travels in a circle
  over a landscape of hills and valleys, and the height under it is the
  sound. `harmonics` picks the landscape, five smooth ones made of sines and
  then three built from stacks of wavetables, blending between neighbours.
  `timbre` sets the circle's size, from a small one (a soft, near-sine tone)
  to one that crosses the whole landscape (rich and bright), and `morph`
  slides it across the landscape, centred near `0.5`. The aux output reads the
  heights through a sine, a brighter, folded tone. The sine landscapes
  (`harmonics` below about `0.6`) are smooth and vocal; a slow LFO on `morph`
  makes them shimmer. In tune, about as loud as `synth.VA`.
- `synth.STRING_MACHINE`, a 1970s string ensemble: a four-note chord of
  organ-style voices, each a mix of saws and squares an octave apart, through
  a low-pass filter and a lush three-voice chorus. `harmonics` picks the
  chord (octaves, fifths, sus4, minor and major chords up to elevenths),
  `morph` the mix of stops, from bright saws (string-like) to squares
  (organ-like), and `timbre` the filter's brightness; the chorus is strongest
  at either end of `timbre` and off at `0.5`. The chord's notes alternate
  between the main and aux outputs, so the two are different blends of the
  same ensemble, like a stereo pair. Its lowest chord note sits an
  octave over `freq`, so play it an octave down (`transpose = -12`) to land
  on the note. Quiet: about 9 dB under `synth.VA` at full level. A slow attack
  (100 ms and more) and long release make the classic string pad.
- `synth.CHIPTUNE`, a game console's sound chip: a chord of square waves,
  each hard-synced to its note, over a 32-step triangle bass. `harmonics`
  picks the chord as for `synth.STRING_MACHINE`, `timbre` its voicing (each
  step lifts the lowest note an octave), and `morph` the squares' sync, from
  thin pulses (`0`) through plain squares (`0.5`) to buzzing, vocal ones
  (`1`). The aux output is the bass alone, an octave below the note.
  Like the string machine its chord sits an octave over `freq`. Some 4 dB
  quieter than `synth.VA`.
- `synth.SIX_OP`, 6-op FM: plays a DX7 voice, six sine waves bending each
  other's phase in one of the DX7's 32 arrangements, each with its own
  envelope. The voice is the `dx7` option. `harmonics` is how hard the note is
  struck: a voice designed to respond to velocity gets louder and brighter
  toward `1`, one that isn't sounds the same at any setting. `timbre` brightens
  the voice above `0.5` and darkens it below; `morph` lengthens its envelopes
  below `0.5` and shortens them above. The voice shapes its own decay, so
  left without an envelope it plays as designed (see the struck models below).
  Loudness follows `harmonics` for a voice that responds to velocity: the
  shipped `"e_piano"` plays about 9 dB louder at `0.9` than at `0.1`. In
  tune, since every shipped voice uses whole ratios for its carriers; see
  [Writing a DX7 voice](#writing-a-dx7-voice) to make your own.

`dx7` (string) picks the voice `synth.SIX_OP` plays. nekomata ships four of its
own: `"e_piano"` (the default), `"bell"`, `"bass"` and `"brass"`. To play a
voice of yours, convert it from a DX7 `.syx` file, either a single-voice dump or
a 32-voice bank:

```sh
nekomata dx7 bank.syx            # lists the bank's 32 voices
nekomata dx7 bank.syx --voice 5  # prints voice 5 as a dx7 field
```

The printed line, `dx7 = "…", -- NAME`, goes straight into the options table,
or into one of its `parts`: each part plays its own voice. Its 310 hex digits
are the voice. A file that isn't a DX7 voice dump, or whose
checksum doesn't match, is refused with the reason.

```lua
synth.sfx({ model = synth.SIX_OP, dx7 = "bell", freq = 523, harmonics = 0.8 })
```

`words` (list of strings) gives `synth.SPEECH` words to speak, recorded by you
and encoded the way 1980s speaking toys stored theirs (LPC-10: 25 ms frames of
loudness, pitch and ten filter coefficients, about 200 bytes a second). Record
each word as a WAV file (mono is best; any common sample rate, 8-, 16-, 24- or
32-bit), then turn it into a **word file**:

```sh
nekomata word hello.wav -o words/hello.lua
```

A word file is a Lua module returning the word as hex digits. List up to 32
of them in a speech part with `require`:

```lua
local greet = {
  model = synth.SPEECH, freq = 100,
  words = { require("words.hello"), require("words.goodbye") },
}
synth.sfx(greet)                                       -- "hello"
synth.sfx({ model = synth.SPEECH, freq = 100, harmonics = 1,
            words = greet.words })                     -- "goodbye"
```

With `words`, `harmonics` picks the word: the words share its range equally,
so with two words `0..0.5` is the first and `0.5..1` the second. Each note
speaks the word once from its start. `morph` is how much of your recording's
own intonation plays: at `0` the word is spoken on the note's pitch alone, at
`1` it rises and falls as you said it, `freq = 100` playing it at the pitch you
recorded. `timbre` shifts the formants as for the vowels, and speeds the word
up or slows it down toward either end. A word shapes its own loudness, so left
without an envelope it plays out in full and the voice ends after it (see the
struck models below). A string that isn't an encoded word is an error.

No recording at hand? Nekomata ships [factory words](#factory-words).

Noise models: textures and effects, pitched loosely by `freq`.

- `synth.SWARM`, eight sawtooth voices scattered around the note in short
  grains. `harmonics` spreads their pitches apart, from a unison chorus at `0`
  to a wide cluster. `timbre` sets how often new grains start, from a lazy
  drift to a busy flutter. `morph` shapes the grains, from short separate blips
  at `0` to long glides that overlap into one moving tone at `1`. Each note-on
  starts the grains together, in a burst that slows down. The aux output plays
  the same grains as sines. Its pitch is a cloud around the note,
  never a clear one. A slow attack lets the burst bloom into a pad. A little
  quieter than `synth.VA`.
- `synth.FILTERED_NOISE`, noise through a resonant filter whose cutoff is the
  note. `timbre` is the noise itself: slow random steps at `0`, a gritty
  sample-and-hold buzz in between, smooth hiss toward `1`. `harmonics` turns
  the filter from low-pass (`0`) through band-pass (`0.5`) to high-pass (`1`).
  `morph` adds resonance until the filter whistles at the note: wind, surf,
  engines, steam. The aux output runs the noise through two band-passes
  instead, the second up to two octaves from the note as `harmonics` sets.
  From `morph = 0.6` up the whistle has a pitch you can play; a slow LFO on
  `harmonics` makes it gust. About as loud as `synth.VA`.
- `synth.PARTICLE`, random clicks, each ringing a filter tuned near the note.
  `timbre` sets how many: a sparse crackle at `0`, rain toward `1`. `harmonics`
  scatters each click's pitch around the note, up to four octaves. `morph` is
  two controls in one: below `0.5` it smears the clicks into a reverb-like wash
  (most at `0`); above `0.5` it makes the filters ring longer, until each click
  is a tiny bell. The aux output is the bare clicks. Very quiet when
  sparse: about 20 dB under `synth.VA` at its defaults. Turn `timbre` up
  (`0.8` and over) for a level that sits with the other models.

Struck models: each note-on strikes them and they fade out by themselves, like
the instruments they imitate. Give one no envelope (no `shape`, envelope times
or `mods`) and it plays at full level, so what you hear is its own decay: a
`synth.sfx` hit is fire-and-forget, its voice ending once the sound has died
away, and `synth.stop` fades it out over a second. The model holds its note
for a second, then releases it as a note-off would (or sooner, on
`synth.stop`): a struck model doesn't notice, but a sustaining `synth.SIX_OP`
voice goes into its release, so `synth.sfx({ model = synth.SIX_OP, dx7 =
"brass" })` ends by itself. To hold such a part longer, give it an `ADSR`. A
part that never gets loud enough to hear (at `amp = 0`, say) ends after that
second too. `synth.SIX_OP` works the same way, and the [low-pass gate](#tone)
leaves all of them alone. An envelope you do give still applies, so a short
`decay` cuts the tail off on purpose.

- `synth.STRING`, a plucked string. `harmonics` changes what it is made of: a
  buzzing, sitar-like bridge below `0.25`, a plain string around it, then
  stiffer and more bell-like toward `1`, with a little roughness at the top.
  `timbre` brightens the pluck and the string's tone. `morph` sets how long it
  rings; near `1` it rings on. Three strings take turns, so a new note lets the
  last one keep ringing. The aux output is the burst of noise that plucks it.
  It plays in tune with `harmonics` below about `0.3`; from `0.35` the
  stiffer string goes flat (about 70 cents at `0.4`, more above) and from
  `0.7` the pitch is lost. Quiet at its defaults (some 18 dB under
  `synth.VA`): a bright, long pluck (`timbre` and `morph` around `0.8`) is
  where it is loud and in tune.
- `synth.MODAL`, a struck object, its partials tuned like a bar, a plate or a
  bell. `harmonics` stretches the partials, from squeezed and wooden at `0`
  through harmonic (around `0.3`) to wide and bell-like toward `1`. `timbre`
  brightens the strike. `morph` sets how long it rings, from a dull knock to a
  long chime. The aux output is the strike alone. Its strike peaks hard:
  from `timbre` of about `0.2` up a single note goes past full scale (its
  defaults peak 5 dB over it, softened by the mix's soft clip), so keep
  `timbre` low or turn `amp` down. Around `harmonics = 0.3` it is in tune;
  from about `0.6` the partials are too stretched to hear a pitch.
- `synth.BASS_DRUM`, a kick in the style of the 808. `harmonics` adds a pitch
  punch to the attack, then past `0.5` drives it into distortion. `timbre`
  brightens it, from a soft thump to a clicky kick. `morph` sets its decay,
  from a tight knock to a long boom. Its pitch (`freq`) sits low: try 40 to
  80 Hz. The aux output is a 909-style kick: a swept sine with a click.
  `harmonics` also bends the pitch: above `0.3` the punch lifts the note by
  20 to 100 cents. Loudness grows with `harmonics` too, from about 9 dB under
  `synth.VA` at `0.2` to its level at `0.9`, where the drive takes over.
- `synth.SNARE`, a snare in the style of the 808: a drum body under a burst of
  noise. `harmonics` mixes from all body at `0` to all noise at `1`. `timbre`
  tunes the body, from one deep mode to a brighter, ringing set of them.
  `morph` sets its decay. The aux output is a 909-style snare. More
  noise is louder: `harmonics` from `0.5` to `0.7` sits with the other models,
  and above `0.7` with a long `morph` it peaks past full scale. No clear
  pitch; tune the body by `freq` and `timbre` together.
- `synth.HI_HAT`, a hi-hat in the style of the 808: a metallic cluster of
  square waves. `harmonics` blends in plain noise for a softer hat. `timbre`
  brightens it. `morph` opens it, from a closed tick at `0` to a long open
  hat. The aux output is a harsher hat of ring-modulated oscillators, cut
  short once it falls to half level. The quietest drum: `harmonics`
  near `1` with `timbre` low is its loudest, still a dB or two under the
  other drums, and `morph` changes its length far more than its level.
- `synth.RIDE`, a ride cymbal, and nekomata's own model rather than one of
  Plaits': a stick's clear ping over a wash in three bands that fade apart,
  the high ones first, so it darkens as it rings. `harmonics` takes the wash
  from pure metal at `0` to noise at `1`. `timbre` goes from dark to bright.
  `morph` sets its decay, from a short choke at `0` to a ring of about four
  seconds at `1`. The aux output is the wash alone, so a little `aux` makes a
  washier ride. `freq` tunes the ping and the metal: middle C is a ride's tip,
  a few notes lower its bell. For a crash, play a recording with a
  [sample part](#samples).

How loud each model plays, measured headless at middle C with `amp = 1` (the
way the engine's tests and its `just measure-instrument` task measure): a held model at its
defaults with an `ADSR` envelope at full sustain, a struck model at its
defaults over its own decay. RMS is in dB below full scale; the last column is
what picking the model in the [instrument editor](#instrument-editor) sets
(its **model init**, below).

| Model                    | Own decay | RMS at defaults | Model init: harmonics, timbre, morph; level; modulators |
| ------------------------ | --------- | --------------- | ------------------------------------------------------- |
| `synth.VA`               | no        | -11.5           | 0.5, 0.3, 0.3; ADSR 5/150/0.08/300; LFO on timbre        |
| `synth.WAVESHAPING`      | no        | -12.7           | 0.3, 0.4, 0.3; ADSR 5/200/0.08/300; AHD on timbre        |
| `synth.FM2`              | no        | -11.2           | 0.47, 0.4, 0.5; ADSR 2/200/0.04/400; AHD on timbre       |
| `synth.FORMANT`          | no        | -13.9           | 0.5, 0.5, 0.5; ADSR 20/200/0.2/300; LFO on timbre        |
| `synth.ADDITIVE`         | no        | -15.7           | 0.1, 0.35, 0.4; ADSR 10/300/0.2/400; LFO on timbre       |
| `synth.WAVETABLE`        | no        | -18.0           | 0.3, 0.5, 0.6; ADSR 5/300/0.25/300; LFO on morph         |
| `synth.CHORDS`           | no        | -12.5           | 0.5, 0.4, 0.3; ADSR 15/400/0.4/500                       |
| `synth.SPEECH`           | no        | -20.8           | 0.5, 0.5, 0.3; ADSR 10/200/1/200; LFO on morph           |
| `synth.SWARM`            | no        | -14.8           | 0.4, 0.7, 0.6; ADSR 200/300/0.2/600                      |
| `synth.FILTERED_NOISE`   | no        | -13.4           | 0.5, 0.9, 0.6; ADSR 5/200/0.25/300; LFO on harmonics     |
| `synth.PARTICLE`         | no        | -31.8           | 0.3, 0.9, 0.7; ADSR 5/300/0.25/400                       |
| `synth.STRING`           | yes       | -29.6           | 0.2, 0.8, 0.8; its own decay                             |
| `synth.MODAL`            | yes       | -23.4           | 0.3, 0.1, 0.6; its own decay                             |
| `synth.BASS_DRUM`        | yes       | -24.2           | 0.2, 0.5, 0.7; its own decay                             |
| `synth.SNARE`            | yes       | -21.1           | 0.6, 0.5, 0.5; its own decay                             |
| `synth.HI_HAT`           | yes       | -23.7           | 0.9, 0.1, 0.8; its own decay                             |
| `synth.VA_VCF`           | no        | -12.2           | 0.7, 0.35, 0.3; ADSR 2/200/0.07/300; AHD on timbre       |
| `synth.PHASE_DISTORTION` | no        | -9.5            | 0.3, 0.5, 0.5; ADSR 2/150/0.04/300; AHD on timbre        |
| `synth.SIX_OP`           | yes       | -12.6           | 0.1, 0.5, 0.5; its own decay; the `"e_piano"` voice      |
| `synth.WAVE_TERRAIN`     | no        | -11.9           | 0.2, 0.5, 0.5; ADSR 10/200/0.07/400; LFO on morph        |
| `synth.STRING_MACHINE`   | no        | -20.3           | 0.0, 0.6, 0.3; ADSR 150/300/0.8/700                      |
| `synth.CHIPTUNE`         | no        | -15.5           | 0.0, 0.5, 0.3; ADSR 2/200/0.8/150                        |
| `synth.RIDE`             | yes       | -22.1           | 0.4, 0.5, 0.7; its own decay                             |

A struck model's number is over a short, loud decay and a held one's over a
second that includes the release, so compare within each group. The
spread is wide: a sustained `synth.PHASE_DISTORTION` at full level is some 20
dB louder than a sparse `synth.PARTICLE`. `amp` (up to `8`) and `volume`
balance them in a mix.

Each **model init** sits within 3 dB of the `synth.VA` init's loudness, about
-21 dB RMS by the measure above, so switching models in the editor compares
sounds rather than levels. Held models reach that with a low sustain, which
makes most of them start as plucks that still hold while the key is down:
raise the sustain (and lower `amp` or `volume`) for a pad or an organ.

#### Factory words

Nekomata ships 48 words, so a game can talk before you record anything. Each
comes in a male and a female voice, `ready_m` and `ready_f`:

- `zero` to `nine`
- `ready`, `set`, `go`, `start`, `pause`, `continue`, `game_over`, `time_up`
- `you_win`, `you_lose`, `level`, `score`, `bonus`, `high_score`, `perfect`
- `warning`, `danger`, `fire`, `jump`, `extra_life`, `player`
- `power`, `up`, `down`, `speed`, `damage`, `hurry`, `laser`, `shotgun`,
  `missile`, `save`
- `all`, `your`, `base`, `are`, `belong`, `to`, `us`

Pick one from the **WORDS** list of the [instrument editor](#instrument-editor),
or copy its file from `examples/presets/words/` into your project's `words/`.
Either way it's a word file of your own from then on: a newer nekomata never
changes how it sounds. The editor never writes over a word file you already
have.

To say several words in a row, list them in one part and play a note per
word, `harmonics` picking each:

```lua
local talk = {
  model = synth.SPEECH, freq = 100, morph = 1,
  words = { require("words.game_over_m"), require("words.you_win_m") },
}

local function say(i)
  talk.harmonics = (i - 0.5) / #talk.words
  return synth.sfx(talk)
end
```

Start each word once `synth.is_playing` says the one before it is over.
`examples/presets` plays every factory word and does this for a whole sentence.

#### Writing a DX7 voice

`synth.SIX_OP` plays a DX7 voice: six **operators**, each a sine wave with its
own envelope and level, wired together by an **algorithm**. An operator that
is heard is a **carrier**; one that bends another's phase is a
**modulator**, and its level is how bright the carrier it feeds becomes. A
voice is written by choosing, for each operator, a frequency ratio and an
envelope, then which algorithm connects them.

- **Algorithm** (1 to 32): which operators feed which. A few go a long way:
  `1` (two stacks: operator 2 into 1, and 6 into 5 into 4 into 3, with
  feedback on 6) for basses and leads; `5` (three pairs, 2 into 1, 4 into 3, 6
  into 5) for electric pianos, one pair per layer of the sound; `22` (2 into
  1, and 6 into each of 3, 4 and 5) for brass and strings; `32` (all six
  carriers, no modulation) for organs, each operator a drawbar.
- **Feedback** (0 to 7): one operator per algorithm modulates itself, from a
  sine at `0` toward a saw, then noise, at `7`.
- **Ratio**: coarse `0` is half the note, `1` to `31` that multiple of it;
  fine (0 to 99) adds a percentage. Carriers on whole ratios play in tune.
  Modulators on whole ratios give harmonic tones (`1` saw-like, `2` hollow,
  `14` a glassy tine); ratios like `3.5` or `1.41` give bells and metal.
  Detune (0 to 14, `7` none) spreads two similar operators a few cents apart
  for chorus.
- **Output level** (0 to 99): about 0.75 dB a step. On a carrier it is
  loudness; on a modulator it is brightness, and above about `80` it gets
  harsh.
- **Envelope**: four rates and four levels (0 to 99, a rate of `99` the
  fastest). The level moves at rate 1 to level 1 on the note-on, then at
  rate 2 to level 2, then at rate 3 to level 3, where it holds while the note
  does; on the note-off it moves at rate 4 to level 4 (usually `0`). A
  struck sound has level 3 at `0`; a held one keeps it high. A modulator
  that decays faster than its carrier gives a bright attack that mellows, the
  heart of most FM keys and plucks; one that rises slowly gives a brass swell.
- **Velocity sensitivity** (0 to 7) and **rate scaling** (0 to 7): how much
  `harmonics` (nekomata's velocity) raises the operator's level, and how much
  faster its envelope runs up the keyboard, as a real piano's high notes die
  sooner.

The four shipped voices are written this way, each a starting point to
change, and a `.syx` file imports as described under [Models](#models) (or
dropped on the [instrument editor](#instrument-editor)). You can also write
the `dx7` field's 310 hex digits directly: they are the voice's 155 bytes, two digits each, in the DX7's
single-voice layout. Operator 6 comes first, 21 bytes each:

| Byte  | Operator field                                   |
| ----- | ------------------------------------------------ |
| 0-3   | envelope rates 1-4                               |
| 4-7   | envelope levels 1-4                              |
| 8     | keyboard level scaling break point (`39` is C3)  |
| 9-10  | level scaling left and right depth               |
| 11-12 | level scaling left and right curve               |
| 13    | rate scaling (0-7)                               |
| 14    | amplitude modulation sensitivity (0-3)           |
| 15    | velocity sensitivity (0-7)                       |
| 16    | output level (0-99)                              |
| 17    | oscillator mode (`0` ratio, `1` fixed frequency) |
| 18    | coarse (0-31)                                    |
| 19    | fine (0-99)                                      |
| 20    | detune (0-14)                                    |

The voice's own fields follow the six operators:

| Byte    | Voice field                                            |
| ------- | ------------------------------------------------------ |
| 126-129 | pitch envelope rates 1-4                               |
| 130-133 | pitch envelope levels 1-4 (`50` is no bend)            |
| 134     | algorithm, minus one (0-31)                            |
| 135     | feedback (0-7)                                         |
| 136     | oscillator key sync (`1` restarts every note in phase) |
| 137-140 | LFO speed, delay, pitch depth, amplitude depth         |
| 141-142 | LFO key sync, LFO wave                                 |
| 143     | pitch modulation sensitivity (0-7)                     |
| 144     | transpose (`24` is none)                               |
| 145-154 | the name, ten ASCII characters                         |

#### Tone

A model's sound then passes through its tone controls, in this order: the
degrade, the aux crossfade, the low-pass gate, the filter, the amp. Every
control is `0..1`. Each part of an instrument has its own tone, set among its
part fields, and runs it on its own sound before the parts are summed: two
parts can carry two different filters.

- `aux`: every model has a second, **aux output** with a variant of its sound.
  `aux` crossfades from the main output (`0`, the default) to the aux one
  (`1`).
- `degrade`: lowers the part's sample rate for a lo-fi crunch, as the M8's
  DEGRADE does, whether the part plays a model or a [sample](#samples). Above
  `0` (the default, off) the part holds each frame of its sound for longer.
  Each step of `1/6` doubles the hold, from one mixer sample at `0` to 64 at
  `1` (750 Hz), so `1/6` plays at 24 kHz, like an early sampling drum machine,
  and `0.5` holds each frame for 8. The pitch and the length stay.
- `low_pass_gate` (boolean): `true` turns on the **low-pass gate**, ported
  from Plaits: each note-on strikes it, and it closes a low-pass filter and the
  level together, like a plucked string. `gate_decay` sets how long it takes to
  close (a few ms at `0`, seconds at `1`; default `0.5`), and `gate_color` how
  much of the top it lets through as it closes (dark at `0`, bright at `1`;
  default `0.5`). Off (the default), the level comes only from the envelope
  (or the `LEVEL` modulators). On, the gate shapes the level: give the part no
  envelope (no `shape`, envelope times or `mods`) and its level is full, so
  the gate alone shapes the pluck and the voice ends once the gate has closed.
  An envelope you do give shapes the level on top of the gate. The struck
  models (`synth.STRING` to `synth.HI_HAT`, `synth.SIX_OP` and
  `synth.RIDE`) shape their own decay, so the gate leaves them alone, as
  Plaits does.
- `filter`: a filter type, one of `synth.LOWPASS` (keeps what is below the
  cutoff), `synth.HIGHPASS` (above it), `synth.BANDPASS` (a band around it),
  `synth.NOTCH` (drops a band around it). Default none: no filter. Any other
  number is an error.
- `cutoff`: where the filter acts, from 16 Hz at `0` to 16 kHz at `1` (the
  default), an octave per `0.1`.
- `resonance`: how sharply the filter rings at its cutoff, flat at `0` (the
  default). It narrows the band of `BANDPASS` and `NOTCH`.
- `amp`: the part's level (default `1`), to balance two parts, or the part
  against other sounds. Below `1` it turns the part down; up to `8` it makes
  up a quiet model's level (the mix soft-clips what goes past full scale).

[Modulators](#modulators) can sweep `cutoff`, `resonance`, `aux` and `degrade`
(`dest = synth.CUTOFF`, `synth.RESONANCE`, `synth.AUX`, `synth.DEGRADE`); a
`LEVEL` modulator moves the level `amp` sets. A part's modulators move only its own tone.

```lua
-- A plucked, darkened bass.
synth.sfx({ model = synth.VA, freq = 110,
            low_pass_gate = true, gate_decay = 0.4, gate_color = 0.2,
            filter = synth.LOWPASS, cutoff = 0.6, resonance = 0.3 })

-- Two parts, two filters: a dark body and a thin, ringing top an octave up.
synth.sfx({ freq = 220, parts = {
  { model = synth.VA, filter = synth.LOWPASS, cutoff = 0.5 },
  { model = synth.VA, transpose = 12, filter = synth.HIGHPASS, cutoff = 0.8,
    resonance = 0.6, amp = 0.4 },
} })
```

### `song`

Synth music arranged as a **song** (ADR 0028): rows by up to 8 **tracks**,
where each cell names a **chain** or is empty, a chain is a list of
**phrases**, and a phrase is one track's steps with its own step rate and
instrument. A song is written as data, the same shape a song file under
`songs/` holds. Songs play on the **Music** bus (the pause-menu Music
slider), keep time with the audio rather than the frame rate, and pause with
the pause menu. The tools window's [Song tab](#songs) writes song files you
`require`.

Rows line up in time (ADR 0036): every track plays the same row at the
same time. A track plays its chain's entries in turn, each phrase
transposed by its entry's `transpose`. A row lasts as long as its longest
chain, in beats; a shorter chain starts again to fill the row and is cut
off where the row ends. An empty song cell is silence for its row, so a
track can come in late or drop out for a few rows, and a row of empty song
cells takes no time.

Each row can carry **row markers**, keys on its table beside its song cells,
acting at the row's end: `loop_start = true` marks where a loop goes back
to, `loop_back = true` sends play to the nearest loop start at or above
it (or to row 0 without one), and `stop = true` ends the song. Without a
marker play goes on to the next row, and after the last row the song
stops. Several loop start and loop back pairs divide a song into
sections: an intro, a loop, an ending.
[`examples/sections`](https://github.com/nekomata-engine/nekomata/tree/main/examples/sections)
plays a level song in sections and switches between them with `song.jump`.

```lua
rows = {
  { "intro", "pad" },                       -- plays once
  { "verse", "drums", loop_start = true },
  { "chorus", "drums", loop_back = true },  -- back to the verse
},
```

A song that still has the older `loop` field is an error; see
[Migrating from `loop`](#migrating-from-loop).

```lua
local TUNE = {
  bpm = 100,
  instruments = {
    bass = { model = synth.VA, morph = 1, decay = 120 },
    lead = { model = synth.VA, shape = synth.ADSR, volume = 0.35 },
  },
  phrases = {
    -- Half-time bass under a lead in triplets.
    ["01"] = { steps = "A2, -, E2, -", steps_per_beat = 2, instrument = "bass" },
    ["02"] = {
      -- The last step plays the bass, and so would any after it.
      steps = { "A4", "C5", { note = "E5", cmd = "ARP37" }, "&", "-", { note = "G4", instrument = "bass" } },
      steps_per_beat = 3,
      instrument = "lead",
    },
  },
  chains = {
    -- The bass, then the bass a fourth up: four beats on track 1.
    ["01"] = { "01", { phrase = "01", transpose = 5 } },
    ["02"] = { "02" },
  },
  rows = {
    -- Row 1 lasts track 1's four beats, track 2's two-beat chain playing
    -- twice under it; on row 2 track 1 rests for two beats, then the
    -- song loops back to row 1.
    { "01", "02" },
    { false, "02", loop_back = true },
  },
}

TuneStale = true -- a live reload or reset re-runs this file

function _update(dt)
  if TuneStale then
    Tune = song.compile(TUNE)
    song.play(Tune)
    TuneStale = false
  end
end

function _draw()
  local _, _, step = song.position(Tune, 1)
  if step then gfx.text("lead step " .. step, 4, 4) end
end
```

- `song.compile(data)` — checks a song and returns an integer handle.
  Everything is checked here, so a mistake shows up while you develop: an
  unknown phrase, chain or instrument name, a bad step, or a row of more
  than 8 tracks is an error that names what is wrong and where (`phrase
  '02': step 3: ...`, `chain '01': entry 2: unknown phrase '03'`, `row 1,
  track 2: unknown chain '04'`).
  - `bpm` beats per minute (default `120`).
  - `instruments` maps a name to an instrument: the same fields as
    `synth.sfx` opts, often `require("instruments.<name>")` of an
    instrument file.
  - `phrases` maps a name to a phrase: `steps` (see "Steps" below);
    `steps_per_beat` (default `4`); and `instrument`, the name of the
    instrument it starts on. A step table can name one too
    (`{ note = "C4", instrument = "bass" }`): see "An instrument per step"
    below.
  - `chains` maps a name to a list of entries, each a phrase's name or
    `{ phrase = name, transpose = semitones }`; `transpose` (default `0`)
    shifts every note of the phrase, up or down.
  - `rows` is a list of rows, each a list of up to 8 song cells, left to right
    (`song.play`, `song.jump`, `song.row` and `song.position` count them
    from 0):
    a chain's name, or `false` (or `""`) for an empty one, and the row
    markers `loop_start`, `loop_back` and `stop`, each `true` or `false`.
    Another key on a row, a marker that isn't a boolean, or a loop whose
    rows hold no chain is an error naming the row.
  - A song that still has the retired `loop` field is an error naming
    `nekomata migrate` (see [Migrating from `loop`](#migrating-from-loop)).
- `song.play(handle, row)` — starts the song at once from row `row`,
  0-based, or from its first row without one; a playing song plays on.
  At most 8 songs play at once: playing another while 8 play does nothing
  and logs a warning.
- `song.jump(handle, row)` — moves a playing song to row `row`, 0-based,
  when the row it's on ends, so a game changes section on the beat. The
  jump wins over that row's `loop_back` and `stop`, and after it the
  target row's own markers apply. A second jump before the row ends
  replaces the first. On a song that isn't playing it does nothing.
  Both `song.play` and `song.jump` raise an error on a row the song
  doesn't have (`song.jump: row 4 is past the song's 3 rows (0 to 2)`).
- `song.stop(handle)` — stops one song and releases its voices.
- `song.stop_all()` — stops every song. Live reload and reset already call
  it, and every handle is dead afterwards, so recompile (as above).
- `song.row(handle)` — the row the song is on, 0-based, the same for
  every track: nothing before it plays and once it has ended. Poll it to
  sync to a section.
- `song.position(handle, track)` — where track `track` (0 to 7, a row's
  song cells from the left) is: the song's row, the entry of that row's chain,
  and the step of that entry's phrase, all 0-based: the step that last
  started, even when a `DEL` holds back what it plays or a `HOP` started
  the phrase part-way in. Every track reports the same row. A track silent
  on its row (an empty song cell, or after a `HOPFF`) gives `row, nil, nil`;
  a song not yet played, one that has ended, or a dead handle gives
  nothing. Safe to poll
  each frame to sync visuals.

Each track plays its phrase at the phrase's `steps_per_beat` against the
song's `bpm`: a phrase at 2 steps a beat plays half-time against one at 4,
and one at 3 plays triplets. Every track starts on the same sample and
keeps time on its own, so the tracks meet exactly on every beat, and every
track starts the next row on the same sample. Once a song has ended, at a
`stop` or after its last row, its handle goes.
A chain whose phrases step at different rates stays on the beat too: each
phrase starts exactly where the one before it ended. A `TPO` step command
in any phrase sets the whole song's tempo, on every track, from its step on
(see `TPO` under step commands).

**An instrument per step.** A step table can name one of the song's
instruments: `{ note = "G4", instrument = "bass" }`. The step plays it, and
so does every step after it that names none, until a step names another.
Before the first step that names one, the phrase plays its starting
`instrument`; a phrase whose first step names one needs no starting one.
Each time a phrase starts, it starts on its own instrument again,
whichever its last pass, or the phrase before it, ended on, so a phrase
sounds the same on its own as in a song. Every note retriggers on its
instrument as usual: a tie (`"&"`) holds the note before it, on that
note's instrument, and a `PSL` glides into its note, legato on the same
instrument and from a fresh voice into another. A rest or tie can name an
instrument too, for the notes after it. An unknown name is an error naming
the step (`phrase '02': step 6: unknown instrument 'bas'`).

**Steps.** A phrase's `steps` is a **step string**: comma-separated tokens,
one per step. A token is a note in scientific pitch (`"A3"`, `"C#4"`,
`"Db4"`), a rest `"-"` (releases the voice), or a tie `"&"` (holds the
previous note). It may instead be an array of tokens, where any element can be
a step table such as `{ note = "A3", volume = 0.2, cmd = "PSL03" }`.

- A glide between notes is the `PSL` step command on the note it glides into
  (see "Step commands"); `examples/glide.lua` plays a legato and a
  retriggered line. The step slide (`slide = true`) is retired: a step with
  `slide` is an error that says to run `nekomata migrate` (see
  [Migrating from the step slide](#migrating-from-the-step-slide)).
- `volume` in a step table is the step's volume, a number from 0 to 1 that
  scales the step's instrument volume: the step plays at instrument volume ×
  step volume, so `1` (or no `volume`) plays at the instrument's level and
  turning the instrument down turns every step down with it. A step can't be
  louder than its instrument: for accents, set the instrument to the loudest
  level and the other steps below it. On a note it holds for that note. On a
  tie (`{ note = "&", volume = 0.2 }`) it changes the held note's volume from
  that step on, ramping over about 5 ms; the pitch stays put, so a run of
  ties can fade a long note. A tie with no note to hold (the first step, or
  after a rest) does nothing. A `volume` that isn't a number from 0 to 1 is
  an error naming the phrase and step.
- `cmd`, `cmd2` and `cmd3` in a step table are the step's **step
  commands**, one per **command column**, such as
  `{ note = "C4", cmd = "DEL02" }` or `{ note = "-", cmd = "KIL03" }`: see
  "Step commands" below.
- Use `shape = synth.ADSR` on an instrument to let tied notes ring out.

`util.note(name)` and `util.midi_to_freq(midi)` expose the same pitch math
for hand-rolled `synth` scheduling.

#### Step commands

A step can carry up to three **step commands**, as on the Dirtywave M8: three
upper-case letters for its type and two upper-case hex digits for its value,
written `cmd = "ARP37"` in a note, tie or rest table. A step has three
**command columns**, `cmd`, `cmd2` and `cmd3`, each holding one command or
none: `{ note = "C4", cmd = "ARP37", cmd3 = "ARC12" }` leaves the second
empty. Step strings can't carry one; use a token array. The Song tab's phrase
screen shows a step's three columns after its volume.

- **Any command goes in any column.** Which kinds of step allow a type (the
  table below) holds for each column on its own.
- **Of two commands of the same type in one step, the rightmost plays**; the
  phrase screen dims the other. `PVB` and `PVX` count as one type here.
- **Commands of different types all apply.** The step's note plays first,
  with its `PIT` and `PSL`, and the rest act on it: `ARP` with `PSL` glides
  into the note and arpeggiates from it.
- **`CHA` and `DEL` act on the whole step**, in whichever column. When `CHA`
  skips the step, none of its commands apply. `DEL` delays the whole step,
  and the other commands count their ticks from the delayed start:
  `DEL02` with `RET02` plays on tick 2 and again on tick 4.

```lua
local beat = song.compile({
  bpm = 100,
  instruments = { lead = require("instruments.lead") },
  phrases = {
    lead = {
      instrument = "lead",
      steps = {
        { note = "C4", cmd = "OFF03" }, -- released halfway through its step
        { note = "E4", cmd = "DEL02" }, -- starts two ticks late
        "&",
        { note = "-", cmd = "KIL01" }, -- cuts the release tail a tick in
      },
    },
  },
  chains = { lead = { "lead" } },
  rows = { { "lead" } },
})
```

A step has six **ticks**. Commands that count time count in ticks, and each
tick starts on its exact sample, as steps do. Ticks stop at the next step, so a
value that reaches it does nothing there (`KIL06` never kills), except that a
`DEL` of a step or more plays on the last tick, as `DEL05`.

| Cmd | Value | Meaning | Note | Tie | Rest |
|---|---|---|---|---|---|
| `ARP` | `xy` | Arpeggio: the note, +x, +y semitones, one per tick | ✓ | ✓ | ✗ |
| `ARC` | `xy` | How the `ARP` plays: x the direction and octaves, y the ticks per note | ✓ | ✓ | ✗ |
| `RET` | `xy` | Retrigger every y ticks; x 0–7 lowers, 8–F raises the volume each time. y = 0: one retrigger after x ticks | ✓ | ✗ | ✗ |
| `DEL` | `xx` | Delay the step by xx ticks, at most 05 | ✓ | ✓ | ✓ |
| `KIL` | `xx` | Stop the voice dead after xx ticks | ✓ | ✓ | ✓ |
| `OFF` | `xx` | Release the voice after xx ticks | ✓ | ✓ | ✗ |
| `CHA` | `xx` | The step plays with chance xx/FF; otherwise the track holds | ✓ | ✗ | ✗ |
| `HOP` | `xx` | After this step, end the phrase: the next phrase starts at step xx. `FF` silences the track until its row ends | ✓ | ✓ | ✓ |
| `TPO` | `xx` | Song tempo in bpm | ✓ | ✓ | ✓ |
| `PIT` | `xx` | Transpose this note by xx semitones, signed | ✓ | ✗ | ✗ |
| `PSL` | `xx` | Glide into this note over xx ticks | ✓ | ✗ | ✗ |
| `PBN` | `xx` | Continuous bend, 00–7F up, 80–FF down, until the next note | ✓ | ✓ | ✗ |
| `PVB` | `xy` | Vibrato, x speed, y depth | ✓ | ✓ | ✗ |
| `PVX` | `xy` | `PVB` at 4× the speed and 4× the depth | ✓ | ✓ | ✗ |
| `HAR` `TBR` `MOR` | `xx` | Set the model's harmonics, timbre, morph | ✓ | ✓ | ✓ |
| `STA` `LOP` `LEN` `DEG` | `xx` | Set a sample's start, loop start, length; any part's degrade | ✓ | ✓ | ✓ |
| `SLI` | `xx` | Cue slice xx of a sliced sample, from its start | ✓ | ✓ | ✓ |
| `PLY` | `xx` | Set a sample's play mode, 00 to 05 | ✓ | ✓ | ✓ |
| `CUT` `RES` `AUX` | `xx` | Set the cutoff, resonance, aux mix | ✓ | ✓ | ✓ |
| `PAN` | `xx` | Move the voice from its instrument's pan: 00 hard left, 80 none, FF hard right | ✓ | ✓ | ✓ |
| `SRV` `SDL` | `xx` | Set how much of the voice feeds the reverb, the delay | ✓ | ✓ | ✓ |

The rules for every command:

- **The kind of step decides what's allowed.** ✓ marks where each type may
  go. An unknown type, anything but two upper-case hex digits, a type the
  kind of step doesn't allow, or a `PLY` past `05` is an error naming the
  phrase and step, so it shows up while you develop.
- **A value that does nothing does nothing.** `DEL00`, `PSL00`, `TPO00`,
  `ARP00`, `RET00` and `PIT00` play as if the command weren't there; they're
  never an error.
- **What a command sets lasts until the track's next note**: through the ties
  after its note, and from its step on when it's on a tie. The next note starts
  from the instrument's own values again, so a phrase sounds the same every
  time it plays, and a step without a command plays exactly as its instrument says.

Each command:

- **`ARP xy`** — arpeggio: the note, then x semitones up, then y up, one a
  tick, round and round. A step has six ticks, so every step plays the three
  pitches twice (`ARP37` on a C plays C, E♭, G, C, E♭, G: a minor chord). On
  a note it goes on through the ties after the note, until the next note or
  rest; on a tie it arpeggiates the held note from that tie on. `ARP00` on a
  note plays a plain note, and on a tie it stops an arpeggio and goes back to
  the note's pitch. An `ARC` in another column shapes it.
- **`ARC xy`** — how the `ARP` plays. x is the direction and range: `0` up,
  `1` down, `2` up and down; `3`–`5` the same three over one more octave,
  `6`–`8` over two, `9`–`B` over three, `C`–`E` over four; `F` up over five.
  Over more octaves the arpeggio plays its three notes, then the same three
  an octave higher, up to the top octave, then starts over or turns (`ARP37`
  with `ARC30` on a C plays C, E♭, G, C', E♭', G'). Up and down doesn't play
  the top or bottom note twice. y is the ticks each arpeggio note holds (`0`
  is one, as `ARP`). The arpeggio runs on through the ties after its note
  without starting over. Without an `ARP`, `ARC` does nothing; like every
  command it lasts until the track's next note, so an `ARC` on a note shapes
  an `ARP` on a tie after it, and an `ARC` on a tie reshapes the arpeggio
  already running, from its first note. `ARC00` is the plain `ARP`.
- **`RET xy`** — retrigger: plays the note again every y ticks, within its
  step (`RET02` plays it on ticks 0, 2 and 4: a roll). Each time, x moves the
  step volume: 0–7 lower it by x sixteenths (0 keeps it), 8–F raise it by 1
  to 8 sixteenths (8 by one, F by eight), stopping at silence and full. A
  note without a `volume` is already full, so 8–F only raise a note given a
  lower `volume` (`{ note = "C4", volume = 0.25, cmd = "RETF2" }`). With
  y = 0 the note plays once more, x ticks in, at its own volume (`RET30`: a
  flam). A rate of 6 or more, or `RET00`, plays a plain note.
- **`DEL xx`** — waits xx ticks before playing the step. On a note it delays
  the note and the release of the note before it, so the note before rings
  on until then; on a tie it delays the tie's volume change; on a rest it
  delays the release, so the note before plays longer by part of a step.
  Delaying a few steps by a tick or two adds swing or flams. The step
  always plays: past `DEL05` it waits five ticks, as the tick rule says.
- **`KIL xx`** — stops the track's voice dead xx ticks into the step: no
  release, just a fade of about 5 ms so it doesn't click. On a note or tie it
  stops the note (`KIL00` on a note stops it as it starts); on a rest, which
  releases the note before, it cuts that note's release tail short. What the
  voice already fed the [reverb](#reverb) and [delay](#delay) rings on.
- **`OFF xx`** — releases the track's voice xx ticks into the step, as a rest
  would: the instrument plays its release. Use it to play a sustained
  instrument shorter than a step without a click.
- **`CHA xx`** — the note plays with chance xx/FF: `CHAFF` always plays, `CHA80`
  about half the time, `CHA00` never. When it doesn't, the track holds as if the
  step weren't there: the note before rings on, with no release, and its
  arpeggio, sound and bend go on as through a tie. The draw is random on every
  playback, so a looping hi-hat line with a few `CHA` steps varies by itself,
  and a game's music doesn't repeat exactly. There is no seed.
- **`HOP xx`** — as on the M8: after this step, the phrase ends, and the
  track plays its next phrase (the chain's next entry, or in the chain's
  last entry the chain again, as it repeats to fill its row) from step xx
  (0-based) instead of from step 0. The other tracks play on where they
  are. Use it to cut a phrase short (an odd-length bar, a fill) or to start
  the next phrase part-way in. Where the next phrase has no step xx, it
  starts from step 0. **`HOPFF`** silences the track until its row ends:
  its note is released, and on the next row it plays whatever chain is
  there, so a chain can play once and rest for the rest of its row. A
  row's length counts `HOP`s: a chain lasts one pass from step 0,
  following its `HOP`s and ending at a `HOPFF`. A `CHA` step the dice
  skip doesn't `HOP`.
- **`TPO xx`** — sets the song's tempo to xx bpm (hex: `TPO78` is 120 bpm,
  `TPOFF` 255), on every track, from the start of its step: a track
  part-way through a step plays the rest of it at the new tempo, and each
  track keeps its own `steps_per_beat`, so the tracks still meet on the
  beat. When two tracks set a tempo on the same tick, the rightmost wins.
  The tempo holds into the phrases that follow, until the next `TPO` or
  until `song.play` starts the song fresh from its `bpm`. Instruments the
  song starts from then on sync their LFOs to the new tempo. For a tempo
  that isn't a whole bpm, or above 255, use the song's `bpm`.
- **`PIT xx`** — transposes the note by xx semitones: 00–7F up, 80–FF down,
  counting back from FF (`PIT07` up a fifth, `PITFF` down a semitone,
  `PITF4` down an octave). The ties after the note hold the transposed
  pitch. `PIT00` plays the note as written.
- **`PSL xx`** — glides into the note over xx ticks, from the pitch the
  track last played: across rests and ties, and on a loop wrap from the end
  of the previous pass. A playback's first note has nothing to glide from and
  plays plain. While the track's voice
  still sounds (a held or sustaining note, or a tie), the same voice moves to
  the new pitch with no new attack: the legato line of a 303. Once that
  voice has ended (a pluck that has died away, or a rest or `OFF` before the
  note), a new voice starts at the old pitch and glides, so short plucks
  glide too. The glide can run past its step: `PSL0C` takes two steps, at
  the tempo a `TPO` last set. The note's own `volume` still applies, and a
  legato note starts from the instrument's sound again, undoing a sound
  command (`HAR` … `SDL`) earlier on that voice, and stops a `PBN` bend or
  `PVB` vibrato, gliding from the bent pitch.
- **`PBN xx`** — bend. The pitch moves steadily from the step on: `00`–`7F`
  up, `80`–`FF` down, by xx sixteenths of a semitone a tick (`PBN10` rises a
  semitone a tick, six a step; `PBNF0` falls as fast; `PBNFF` is the slowest
  fall). It goes on through the ties after it, up to four octaves away, and
  the next note starts on its own pitch. On a tie it bends the held note from
  where it is; a new `PBN` on a later tie changes the rate from there. Bends
  are counted in ticks, so they follow the tempo. Use it for dives and risers.
- **`PVB xy`** — vibrato. The pitch swings y eighths of a semitone either
  side of the note (`PVB_4` half a semitone), a cycle every 64/x ticks
  (`PVB8_` a cycle every 8 ticks, three every four steps; `PVBF_` is the
  fastest). It lasts through the ties after it, on top of any bend, until the
  next note. On a tie it starts on the held note; a later `PVB` changes the
  speed and depth without restarting the swing. With x or y `0` it does nothing.
- **`PVX xy`** — `PVB` four times as fast and four times as deep (`PVX84`
  a cycle every 2 ticks, two semitones either side): a trill or a warble.

  `PBN00` and `PVB00` do nothing: a tie with one leaves the bend or vibrato
  before it running.
- **`HAR` `TBR` `MOR` `xx`** — set the model's harmonics, timbre and morph
  to xx/FF (`00` is 0, `80` about 0.5, `FF` 1), on every part of the
  instrument. On the chord model `HAR` picks the chord; on the speech model
  speaking words it picks the word, when the word starts (so on a note, not
  mid-word on a tie).
- **`CUT` `RES` `AUX` `xx`** — set the filter's cutoff and resonance and the
  aux mix the same way. A part without a filter has no cutoff or resonance
  to move.
- **`STA` `LOP` `LEN` `DEG` `xx`** — set a [sample](#samples) part's
  `start`, `loop_start` and `length`, and any part's [`degrade`](#tone), to
  xx/FF the same way, as the M8's sampler commands do. `STA80` on a note starts the sample half way in;
  on a tie it moves the stretch the held note plays.
- **`SLI xx`** — cue slice xx of a sliced sample part (`SLI00` is the first,
  the one C0 picks): it plays that slice from the start of its stretch, in
  place of the one the note picked, or on a tie in place of the slice the
  held note plays, even one that has run out. A slice past the part's last,
  or a part without `slices`, plays on as it was.
- **`PLY xx`** — set a sample part's play mode, numbered as the
  `play_mode` constants: `00` forward, `01` reverse, `02` forward loop, `03`
  reverse loop, `04` ping-pong, `05` reverse ping-pong. On a tie the held
  note plays on from where it is, in the new mode's direction.

  `HAR`, `TBR`, `MOR` and `AUX` do nothing on a sample part, and the five
  sample commands nothing on a model part; on an instrument layering both,
  each moves the parts it applies to.

- **`PAN xx`** — move the voice left or right of its instrument's
  [pan](#pan): `00` hard left, `80` no move, `FF` hard right, as on the M8.
  Unlike the others it *adds* to the instrument's value and each part's own
  `pan` (clamped), so an
  instrument set a little right stays a little right of where `PAN` puts it.

  The part sound commands *set* the control, they don't add to it, and
  the part's modulators still move it from the new value. On a note the value
  holds for the note and the ties after it; on a tie it changes the held
  note from that step on, gliding there over about 5 ms so it doesn't
  click; on a rest it shapes the release tail of the note the rest
  released. The
  model, the filter type and the low-pass gate stay as the instrument says.
- **`SRV` `SDL` `xx`** — set how much of the voice feeds the
  [reverb](#reverb) and the [delay](#delay), xx/FF, in place of the
  instrument's `reverb` and `delay_send`, as the M8's send commands do.
  `SRV00` plays the note dry; `SDLFF` sends all of it to the delay. Like
  the sound commands, on a note the level holds through its ties, on a tie
  it changes the held note's level from that step, gliding over about
  5 ms. On a
  rest they change what the released note's tail still sends, so
  `{ note = "-", cmd = "SRVFF" }` lets a note's release bloom into the
  room. Echoes and tails already in the sends keep going.

### `music`

Background music streamed from disk (or the fused bundle). Only one track plays
at a time; calling `play`, `loop`, or `play_ex` while another is playing stops
the old one first.

- `music.play(name)` — play `music/<name>.<ext>` once and stop at the end.
- `music.loop(name)` — play and loop forever.
- `music.stop()` — stop whatever's playing. No-op if nothing is.
- `music.play_ex(name, volume, pitch, pan, loop)` — play with explicit initial
  params. `loop` is a boolean (`true` to loop forever, `false` to play once).
  `volume` is a `0..1` multiplier on the pause-menu music volume, `pitch` a
  speed multiplier (`1.0` as recorded, `2.0` an octave up) and `pan` `-1..1`
  (left to right). The chosen volume / pitch / pan become
  the initial values that subsequent `music.mutate` calls modulate from.
- `music.mutate(volume, pitch, pan)` — modulate the **currently playing**
  track's params in place. Replace semantics: each call sets the absolute
  values, no stacking. No-op when nothing is playing. Use this for ducking music
  under dialogue, pitch-warping during hitstun, and fade-outs on death. Volume /
  pitch / pan ranges match `music.play_ex`. The engine doesn't expose getters by
  design. Track values in your own game state if you want to tween (see
  `examples/music`).

All four play / loop / stop / play_ex calls are callable from `_init`, so a
title track can start the moment the window opens (no one-frame gap waiting for
`_update`).

Recognized extensions: `.ogg`, `.mp3`, `.wav`, `.flac`. **OGG is recommended for
music as they're small and cross-platform.**

The file stem is the name; `music/intro.ogg` is `music.play("intro")`. Music
lives in a separate directory from `sfx/` because the formats and lifetimes
differ: a sample is loaded fully into memory and played by the synth's mixer,
music is decoded incrementally on the audio thread.

### `util`

Drop-in math and geometry helpers. Pure Lua, no engine state, available as a
global `util` table.

Functions taking shaped tables (vectors `{x, y}`, rects `{x, y, w, h}`, circles
`{x, y, r}`) check their args and raise an error pointing at _your_ call site
when a field is missing, so a typo like `util.rect_overlap({x=0, y=0, w=10})`
fails with `util.rect_overlap: arg 1 table missing or non-numeric field 'h'`
instead of a confusing nil-arithmetic explosion deep inside the helper.

**Scalar math:**

- `util.clamp(v, lo, hi)` — clamps `v` into `[lo, hi]`.
- `util.sign(v)` — returns `-1`, `0`, or `1`. Lua doesn't have this built-in.
- `util.round(v)` — half-up rounding to nearest integer. Pixel-snap world
  positions on draw to keep sprites crisp.
- `util.approach(current, target, max_delta)` — moves `current` toward `target`
  by at most `max_delta`. Pass a delta scaled by `dt` for frame-rate
  independence (`util.approach(p.vx, target, accel * dt)`).
- `util.lerp(a, b, t)` — linear interpolation; `t = 0` → `a`, `t = 1` → `b`,
  values outside `[0, 1]` extrapolate.
- `util.wrap(v, lo, hi)` — wraps `v` into `[lo, hi)`. Cycle-safe for negatives.
- `util.flash(t, hz)` — boolean from time, toggles `hz` times per second.
- `util.remap(v, start_a, end_a, start_b, end_b)` — maps `v` from
  `[start_a, end_a]` to `[start_b, end_b]`.

**Vectors:**

- `util.vec_normalize({x, y})` — returns a new unit-length vector. Zero in →
  zero out (no divide-by-zero).
- `util.vec_dist(a, b)` — distance between two `{x, y}` points.
- `util.vec_dist_sq(a, b)` — squared distance, for "is X closer than Y?" hot
  loops where you don't want the sqrt. Compare against `r * r`.
- `util.vec_from_angle(angle, len?)` — vector at `angle` (radians) with
  magnitude `len` (default 1). Pair with `math.atan(dy, dx)` to convert any
  direction into a velocity.

**Geometry overlap:**

- `util.point_in_rect(p, r)` — point-in-rect hit test. Half-open `[x, x+w)` on
  each axis: top/left edges are inside, bottom/right edges are outside.
- `util.point_in_circ(p, c)` — point-in-circle hit test. Boundary is outside
  (matches `circ_overlap` convention).
- `util.rect_overlap(a, b)` — AABB overlap. Edge-adjacent rects don't overlap.
- `util.circ_overlap(a, b)` — circle-vs-circle. Tangent circles don't overlap.
- `util.circ_rect_overlap(c, r)` — circle-vs-rect via closest-point method.

**Layout:**

Pure arithmetic over rects for menus, panels and HUDs: each helper returns a
list of new `{x, y, w, h}` tables and draws nothing. Hit-test the results with
`util.point_in_rect`; `examples/mouse_ui` lays out its widgets this way.

```lua
local panel = { x = 8, y = 8, w = 120, h = 100 }
local rows = util.vstack(panel, { 16, 60 }, { gap = 6 })      -- button row, swatches
local buttons = util.hstack(rows[1], { 57, 57 }, { gap = 6 }) -- two buttons
local swatches = util.grid(rows[2], 4, 3, { gap = 2 })        -- 12 cells
```

- `util.grid(bounds, cols, rows, opts?)` splits `bounds` into `cols × rows`
  cells, returned row-major: cell `(col, row)` is at index
  `(row - 1) * cols + col`. `opts.gap` spaces both axes; `gap_x` and `gap_y`
  override it per axis. The cells fill `bounds` exactly: space that doesn't
  divide evenly goes one pixel at a time, so cells differ by at most a pixel.
  Gaps that leave the cells no room raise an error.
- `util.vstack(bounds, sizes, opts?)` stacks items top to bottom,
  `opts.gap` apart; `util.hstack` stacks them left to right. Each entry of
  `sizes` is a `{w, h}` table, or a bare number: its length along the stack,
  filling `bounds` across it (a full-width row in a `vstack`, a full-height
  column in an `hstack`). Sizes must be `0` or more.
- `opts.align` places each item across the stack and `opts.justify` places the
  whole stack along `bounds`, each `"start"` (default), `"center"` or `"end"`.
  Centring rounds down, so whole-pixel input gives whole-pixel rects. A stack
  longer than `bounds` overflows it.
- Full flexbox (growing, shrinking, wrapping) is out of scope: nest stacks
  and grids instead.
- A bad argument raises an error at your call site, such as
  `util.grid: cols must be a whole number above 0, got 0`.

**Camera follow:**

`util.camera_follow{...}` returns a **Camera follow**: a plain table that moves
a camera position toward a target, for passing to `gfx.camera`. Keep it in
`State`, so it survives live reload, and advance it in `_update`, whose `dt`
slows with `effect.slow_mo` and stops during hitstop and the pause menu:

```lua
function _init()
  State = { player = { x = 40, y = 40 } }
  State.cam = util.camera_follow{
    deadzone_w = 48, deadzone_h = 32, -- pixels the player moves freely in
    half_life = 0.15,                 -- seconds to close half the gap
    bounds = { x = 0, y = 0, w = LEVEL_W, h = LEVEL_H },
  }
  State.cam:snap(State.player.x, State.player.y) -- start on the player
end

function _update(dt)
  -- ... move the player ...
  State.cam:update(State.player.x, State.player.y, dt)
end

function _draw()
  gfx.camera(State.cam.x, State.cam.y)
  -- ... world, then gfx.camera() and the HUD ...
end
```

- Every option is optional. `deadzone_w, deadzone_h` default to `0` (always
  centre on the target); `half_life` of `0` or `nil` means no smoothing;
  without `bounds` the view goes anywhere; `w, h` default to `neko.GAME_W,
  neko.GAME_H`.
- `cf:update(tx, ty, dt)` holds still while the target is inside a
  `deadzone_w × deadzone_h` deadzone centred on the screen, otherwise heads for the nearest position
  that puts it back inside. With `half_life`, it closes half the gap every
  `half_life` seconds, the same at any frame rate. The result is clamped to
  `bounds`.
- `cf:snap(tx, ty)` centres on the target at once, ignoring the deadzone and
  smoothing but not the bounds. Use it on spawn and teleport.
- On an axis where the level is smaller than the screen, the level is centred
  on screen and the view doesn't move on that axis.
- `cf.x, cf.y` stay floats; `gfx.camera` rounds them to whole pixels. The
  options are plain fields too: assign `cf.bounds` on a room change and the
  next `update` or `snap` uses it.
- With smoothing, the camera trails its target by a fraction of a pixel that
  changes every frame, so rounding the target and the camera separately makes
  the target flicker by a pixel on screen. Draw the followed object at its
  whole-pixel distance from the camera instead:
  ```lua
  local cx, cy = util.round(cf.x), util.round(cf.y)
  gfx.camera(cx, cy)
  -- ...the world...
  gfx.spr(PLAYER, cx + util.round(p.x - cf.x), cy + util.round(p.y - cf.y))
  ```
- `half_life` and `dt` must be `0` or more, and `w, h` above `0`.
- A bad option or argument raises an error at your call site, such as
  `util.camera_follow: half_life must be a number, got string` or
  `util.camera_follow:update: dt must be 0 or more, got -0.1`.

**Timers and cooldowns:**

`util.timer(duration)` returns a **Timer**: a countdown of `duration` seconds,
already running, whose `update` returns `true` on the one call where it runs
out. `util.cooldown(duration)` returns a **Cooldown**: ready until you `reset`
it, then ready again `duration` seconds later. Both are plain tables: keep them
in `State`, so they survive live reload, and advance them in `_update` with its
`dt`, so they slow with `effect.slow_mo` and stop during hitstop and the pause
menu.

```lua
function _init()
  State = {
    spawn = util.timer(2),      -- next wave in 2 s
    gun = util.cooldown(0.25),  -- at most 4 shots a second
  }
end

function _update(dt)
  if State.spawn:update(dt) then
    spawn_wave()
    State.spawn:reset()         -- and again 2 s later
  end

  State.gun:update(dt)
  if input.held(input.BTN1) and State.gun:ready() then
    shoot()
    State.gun:reset()
  end
end
```

- Neither stores a callback: a function kept in `State` would keep running
  its old code after a live reload. `update` reports what happened and your
  code acts on it, as an animation player's `update` returns its events.
- A `dt` past the end isn't carried over: a timer fires once and a cooldown's
  next `reset` is a full one. Steps that add up to the duration (ten steps of
  `0.1` for `1`) fire on the last one despite float rounding.
- `t:reset(duration)` and `cd:reset(duration)` set a new duration before
  starting over; with no argument they reuse the last one.
- `t.left` and `cd.left` are the seconds left, for drawing a bar or a flash
  (`util.flash(cd.left, 8)`); `duration` is the full length.
- `duration` and `dt` must be `0` or more. A bad argument raises an error at
  your call site, such as `util.timer: duration must be 0 or more, got -1`.

**Fixed steps:**

`_update` runs once per rendered frame, so a game that runs one frame of its
rules in each `_update` plays faster or slower with the display.
`util.stepper(rate)` returns a **Stepper**, which tells such a game how many
steps to run in each `_update` to keep `rate` steps a second. Use one when your
rules are counted in frames ("2.5 pixels a frame", "a charge takes 60 frames"),
as in most Pico-8 games, or when you want exact, repeatable steps. A game that
multiplies its speeds by `dt` doesn't need one.

```lua
function _init()
  State = { clock = util.stepper(60), x = 0, y = 100, vy = 0, jump = false }
end

-- One frame of the rules.
local function step()
  if input.held(input.RIGHT) then State.x = State.x + 2.5 end
  if State.jump then
    State.vy = -4
    State.jump = false
  end
  State.vy = State.vy + 0.25
  State.y = math.min(State.y + State.vy, 100)  -- the ground is at 100
end

function _update(dt)
  if input.pressed(input.BTN1) then State.jump = true end
  for _ = 1, State.clock:update(dt) do step() end
end
```

Keep each press until a step has used it, as `State.jump` does above. Input
is read once per rendered frame, but that frame can run no step, or several. A
step that reads `input.pressed` itself misses a press when its frame runs no
step, and sees it twice when its frame runs two. The same goes for
`input.released`. `input.held` is safe to read in a step.

- `s:update(dt)` returns `0` or more whole steps and carries the time left over
  to the next call, so the game runs at the same speed on any display. On a
  60 Hz display at 60 steps a second, frames run one step each even though their
  times vary slightly. A display that isn't exactly 60 Hz, such as 59.94 Hz,
  runs one step more or less now and then to stay on time.
- There is no limit on the steps in one call. The engine caps `dt` at 0.1 s, so
  after a stall a game at 60 steps a second runs at most 6 or 7 at once.
- Like a timer, a stepper is a plain table: keep it in `State`, so it survives
  live reload. It slows with `effect.slow_mo` and stops during hitstop and the
  pause menu.
- `rate` must be a finite number above `0`, and `dt` a number of `0` or more. A
  bad argument raises an error at your call site, such as
  `util.stepper: rate must be above 0, got 0`.

Drawing between two steps is optional. Where a display shows more frames
than the game runs steps, things move only on some of them. To smooth that out,
keep where a thing was before the last step and draw it part of the way to where
it is now. `s.progress` says how far the time is into the next step, from `0` up
to but not including `1`:

```lua
-- at the start of step():
State.last_x = State.x

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  local x = util.lerp(State.last_x, State.x, State.clock.progress)
  gfx.spr(1, util.round(x), util.round(State.y))
end
```

This shows the game up to one step late. Set `last_x` in `_init` too, and
whenever something jumps to a new place, or it is drawn sliding there. `max_fps`
is `60` unless you raise it in [`_config`](#_config), so a game that wants
smoother drawing on a faster display must do that too.

**State machines:**

`util.state_machine(states)` returns a **state machine** (ADR 0034): a table of
**states** by name that every object running it shares. Each object, its
*owner*, keeps only the name of the state it's in, in `owner.state`. A state is
a table of optional callbacks, each given the owner first:

```lua
-- player.lua
local Player = {}
Player.__index = Player

local machine = util.state_machine({
  grounded = {
    update = function(p, dt)
      if input.pressed(input.BTN1) then p.vy = -250 end
      if p.vy < 0 then return "airborne" end -- a returned name changes state
    end,
  },
  airborne = {
    enter = function(p, from) p.jumps = p.jumps + 1 end,
    update = function(p, dt)
      p.vy = p.vy + 600 * dt
      p.y = p.y + p.vy * dt
      if p.y >= 100 then return "grounded" end
    end,
    exit = function(p, to) p.y, p.vy = 100, 0 end,
  },
})

function Player.new()
  local p = setmetatable({ y = 100, vy = 0, jumps = 0 }, Player)
  machine:change(p, "grounded")
  return p
end

function Player:update(dt) machine:update(self, dt) end
function Player:bounce() -- a change from outside, too
  self.vy = -150
  machine:change(self, "airborne")
end

return Player
```

- **Build the machine in module code**, as above, never in `_init` or `State`.
  A save rebuilds it with the edited states; the player in `State` still
  names its state, so the edited `update` runs on the next frame (see
  [Closures stored in `State` go stale](#closures-stored-in-state-go-stale)).
- `machine:change(owner, name, ...)` runs the old state's `exit(owner, to)`,
  sets the owner's field, then runs the new state's `enter(owner, from, ...)`
  with the extra arguments. `from` is `nil` on the owner's first change.
  Changing to the state the owner is in does nothing, so a change on every
  frame is safe.
- `machine:update(owner, ...)` and `machine:draw(owner, ...)` run the state's
  `update` and `draw` with the owner and every extra argument, usually `dt`.
  A state name `update` returns changes state; so does one `enter` returns,
  which lets a state pick another on entry (`return p.vx == 0 and "idle" or
  "walk"`). More than 16 changes in a row raise, so a cycle of `enter`s shows
  an error instead of hanging.
- `machine:current(owner)` is the owner's state name, or `nil` before its first
  change. Read it instead of spelling the field.
- `util.state_machine(states, { field = "move" })` keeps the state in
  `owner.move`. Give two machines on one owner different fields, and each gets
  the owner itself: a `move` machine (idle, run, airborne) and a `life` machine
  (alive, hurt, dying) on the same player.
- A state holds behaviour only: a key other than `enter`, `exit`, `update` or
  `draw` raises, so a misspelled `udpate` is caught at once. Put data per state
  in a table of your own keyed by name (`ANIM_FOR[machine:current(p)]`).
- Mistakes raise at your call site, naming the state: an unknown name (`no
  state named "jump" (have: airborne, grounded)`), a returned value that isn't
  one, `update` or `draw` before the owner's first `change`, and a `change` of
  the same owner from inside an `exit`. A save that renames the state an owner
  is in raises on the next frame; press F5 to start over.
- [`examples/state_machine/`](https://github.com/nekomata-engine/nekomata/tree/main/examples/state_machine)
  runs a player on two machines;
  [`examples/scene_switching/`](https://github.com/nekomata-engine/nekomata/tree/main/examples/scene_switching)
  switches scenes with one.

### `anim`

Plays **animations**: named lists of **animation frames**, each a sprite index
held for a number of milliseconds, with an optional **animation event** name
(ADR 0015). Animations index the sprite sheet only: to animate an **image**
strip, step its source rect yourself with `gfx.img_sspr_ex`, as
`examples/images` does. An animation is a plain table:

```lua
local WALK = {
  mode = "loop", -- "loop" wraps forever; "once" holds its last frame
  frames = {
    { spr = 249, ms = 125, event = "step" },
    { spr = 250, ms = 125 },
  },
}
```

- `anim.frame(a, t)` — the sprite index showing at `t` seconds. A `loop`
  animation wraps, negative `t` included; a `once` animation holds its last
  frame from its end onward. An animation with no frames gives `nil`.
- `anim.events(a, t0, t1)` — the list of animation events whose frames start in
  the half-open range `[t0, t1)`, in time order. A `loop` animation reports
  every cycle the range spans; a `once` animation only its first pass. Passing
  the previous game frame's `t` as `t0` and this one's as `t1` reports each event
  once, even for frames shorter than a game frame. An animation with no events
  returns `{}` over any range. A range spanning more than 10 000 cycles of a
  `loop` animation with events raises an error instead of building a list that
  long: even a 1 ms cycle allows a 10 s range, far beyond any frame's `dt`.

Both functions keep no state, so a crowd of props can share one animation, each
offset by its own phase:

```lua
gfx.spr(anim.frame(TORCH, State.t + torch.phase), torch.x, torch.y)
```

Drive `t` with your own clock summed from `dt` (`State.t += dt`), not
`neko.elapsed`: `neko.elapsed` is wall-clock time, so animations driven by it
keep running through slow-mo, hitstop and the pause menu. A game module named
`anim` (`local anim = require("anim")`) shadows the engine table in that file.

#### Animation files and the animation player

An **animation file** is a module under the project's `animations/` folder
holding one character's or object's animations by name. It is plain data
(the [animation editor](#animation-editor) writes it), and `nekomata export`
bundles it like any other module:

```lua
-- animations/hero.lua
return {
  idle = { mode = "loop", frames = { { spr = 1, ms = 500 }, { spr = 2, ms = 500 } } },
  walk = {
    mode = "loop",
    frames = {
      { spr = 3, ms = 125, event = "step" },
      { spr = 4, ms = 125 },
    },
  },
}
```

A character plays it through an **animation player**, which keeps its own
clock:

```lua
local Anims = require("animations.hero")
local STEP = require("instruments.step") -- plays sfx/step.wav

function _init()
  State = { anim = anim.player(Anims), x = 60 }
end

function _update(dt)
  State.anim:play(moving and "walk" or "idle") -- no-op if already playing
  for _, e in ipairs(State.anim:update(dt)) do
    if e == "step" then synth.sfx(STEP) end
  end
end

function _draw()
  gfx.spr(State.anim:spr(), State.x, 60)
end
```

- `anim.player(set)` — a player over `set`, a table of animations by name.
  Nothing plays until the first `play`; until then `spr()` is `nil`.
- `p:play(name, restart?)` — plays `name`. Playing the animation already
  playing does nothing unless `restart` is true, so calling it every frame is
  fine. A new name or a restart starts from the first frame, and the next
  `update` reports that frame's event. An unknown name raises an error listing
  the names `set` has.
- `p:update(dt)` — advances the clock by `dt * p.speed` and returns the list of
  animation events crossed. Each event is reported once per pass, even when its
  frame is shorter than a game frame, and switching animations never reports
  events from the one you left. It raises the `anim.events` error if one update
  spans more than 10 000 cycles of a `loop` with events.
- `p:spr()` — the sprite index showing now.
- `p:done(name?)` — true once a `once` animation has reached its end (it holds
  its last frame). Always false for a `loop`. Given `name`, true only when
  `name` is the current animation (`p.name`): `p:done("attack")` is
  `p.name == "attack" and p:done()`.
- `p:playing(name?)` — true from a `play` until a `once` animation reaches its
  end, and false before the first `play`; a `loop` plays on, and `speed = 0`
  does not end it. Given `name`, true only when `name` is the current
  animation, so `not p:playing("bonk")` lets a bonk finish before anything else
  plays. Both raise the `play` error for a name `set` doesn't have.
- `p.speed` — clock multiplier, default 1. Set it from the character's velocity
  to speed a walk cycle up, or to 0 to freeze it.

Pass the game's `dt`, not `neko.elapsed`, for the reason [above](#anim). Keep
the player in `State`: it
stores only its set, the animation name, `t` and `speed`, and looks the
animation up by name on every call, so it survives live reload, and a re-saved
animation file changes what it shows without F5.

### `neko`

Engine-level info.

- `neko.GAME_W`, `neko.GAME_H` — game render dimensions (320, 180).
- `neko.SPRITE_SIZE` — side length, in pixels, of one cell in `sprites.png`
  (default 16, set via `_config().sprite_size`). Use it for tile-grid math
  instead of hardcoding 16:
  `gfx.spr(idx, col * neko.SPRITE_SIZE, row * neko.SPRITE_SIZE)`.
- `neko.IS_DEV` — `true` when running under `nekomata dev`; `false` under
  `nekomata run` and inside exported binaries. Useful for gating debug overlays,
  dev menus, verbose logging:

  ```lua
  if neko.IS_DEV then
    gfx.text("debug", 0, 0, gfx.COLOR_GREEN)
  end
  ```

- `neko.IS_RELEASE` — the inverse of `neko.IS_DEV`. Reads nicer than
  `not neko.IS_DEV` when gating release-only code.
- `neko.VERSION` — the version of the engine that runs the game, as text:
  `"4.4.0"`, or `"4.4.0-dev"` for a build between releases. Show it in credits
  or a bug report:

  ```lua
  gfx.text("nekomata " .. neko.VERSION, 4, 4, gfx.COLOR_WHITE)
  ```

- `neko.elapsed` — wall-clock seconds since the session started, updated once
  per frame before `_update`. Frame-stable (every read in one frame returns the
  same value). Survives [Reset](#reset).
- `neko.measure_text(text, scale?, spacing?)` — returns two values,
  `width, height` in pixels, for `text` rendered in the game's font, exactly as
  `gfx.text_ex` draws it at `scale` (default `1`) and `spacing` (default `0`).
  It lives on `neko` rather than `gfx` because it draws nothing: call it from
  `_init` to pre-compute layouts, or from `_update` / `_draw` for dynamic
  strings.

  ```lua
  local w, h = neko.measure_text("Game Over")
  gfx.text("Game Over", (neko.GAME_W - w) / 2, (neko.GAME_H - h) / 2,
           gfx.COLOR_WHITE)
  ```

- `neko.debug.set(key, value)` — show `key: value` as a row on the **debug
  overlay** (press **~**), under the frame rate. `value` is turned into text the
  way `gfx.text` does, so numbers, booleans and `nil` need no `tostring`. Rows
  keep the order each key was first set; setting a key again updates its row in
  place. Rows draw only in dev mode, so a shipped game never shows them, but
  `set` and `get` work in every build. [Reset](#reset) clears them; live reload
  keeps them.
- `neko.debug.get(key)` — the text last set for `key`, or `nil`.

  ```lua
  function _update(dt)
    neko.debug.set("x", math.floor(State.x))
    neko.debug.set("on ground", State.on_ground)
  end
  ```

  See
  [`examples/debug.lua`](https://github.com/nekomata-engine/nekomata/blob/main/examples/debug.lua).
- `neko.save(t)` — serialize a Lua table as JSON and persist it. Saves are
  per-game (namespaced by `game_id` in `_config()`) so games made with nekomata
  don't clobber each other.
- `neko.load()` — return the previously saved table, or `nil` on first run.

  ```lua
  function _config()
    return { name = "My Game", game_id = "com.you.mygame" }
  end

  function _init()
    State = neko.load() or { score = 0, best = 0 }
  end

  function _update(dt)
    -- ... gameplay updates State.score, State.best ...
    neko.save(State)  -- call whenever you want to persist
  end
  ```

  Save data is one JSON file. Nest your own structure inside it (settings,
  unlocks, run state). There are no slots at the engine level.

  When the player picks **Clear Save Data** in the pause menu, the save is
  deleted and the game [resets](#reset): `_init` runs again and `neko.load()`
  returns `nil`, as on the first run.

  For achievements, copy the
  [achievements library](https://nekomata-engine.github.io/community/libraries/achievements.html)
  into your game: one Lua file that unlocks each one once, counts towards goals
  and gives you a table to save.

  Where saves live:
  - Linux: `~/.local/share/<game_id>/save.json`
  - macOS: `~/Library/Application Support/<game_id>/save.json`
  - Windows: `%APPDATA%\<game_id>\save.json`
  - Web: `localStorage`, key `neko.save.<game_id>`

  `neko.save` and `neko.load` need a [`game_id`](#_config).

  Native writes are atomic (`save.json.tmp` + rename), so a crash mid-write
  leaves the previous save intact. JSON values must be representable: tables,
  strings, numbers, booleans, nil. Functions, userdata, NaN, and circular tables
  raise an error.

  **Table keys must be either all strings (a map) or a dense `1..n` integer
  array.** JSON has no integer-keyed map type, so sparse integer keys like
  `{[6]=1, [7]=2}` and gaps like `{[1]="x", [3]="z"}` raise a clear error
  instead of silently truncating. If you want a map indexed by integers,
  stringify the keys (`{[tostring(level)] = time}`); if you want a list, fill
  `1..n`.

### Loading game data: JSON and text

Drop arbitrary game data (levels, dialog, tunable configs) under a `data/`
directory at your project root. `nekomata export` bundles the whole tree, so the
same paths resolve identically in dev and in exported builds.

- `neko.read_json(path)` — reads `data/<path>` as JSON and returns a Lua table.
  JSON arrays come back as 1-indexed Lua arrays; JSON objects come back as
  tables with string keys. Errors loudly on malformed JSON, missing file, or
  non-UTF-8 bytes.
- `neko.read_text(path)` — reads `data/<path>` as a UTF-8 string. Use for
  hand-rolled formats: CSV grids, dialog scripts, anything you want to parse
  yourself in Lua.

Paths are forward-slash relative to `data/`. Nested subdirs are fine
(`data/levels/01.json` → `neko.read_json("levels/01.json")`). Backslashes,
absolute paths, and `..` segments are rejected at the vfs boundary so a
malicious or buggy path can't escape `data/`.

```lua
function _config()
  return { name = "Tile Demo" }
end

-- Read at the top of the chunk so live reload picks up edits to the JSON
-- without needing F5.
local levels = neko.read_json("levels.json")
local intro  = neko.read_text("dialog/intro.txt")

function _draw(_dt)
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text(intro, 4, 4, gfx.COLOR_WHITE)
  -- ... iterate `levels` ...
end
```

A save to a file under `data/` triggers the same
[live reload](#writing-reload-friendly-scripts) a `.lua` save does. Exported
games have no live reload and read each file once from the bundle.

For CSV, use `read_text` + Lua splitting. A 3-line `string.gmatch` covers the
simple-grid case (see `examples/level_from_csv/`).

### Encoding a Lua table as JSON

`neko.to_json(t)` returns a pretty-printed JSON string for any Lua table. It
shares the validator with `neko.save`, so the same shape rules apply: keys are
all strings or a dense `1..n` integer array; functions, userdata, NaN, and
cycles raise an error with a clear message.

Useful when you want JSON without going through the save file: in-game devtools
overlays, structured stdout logs, ad-hoc state inspection, or feeding data into
another tool. Pair with `neko.read_json` if you ever want to round-trip; reach
for `neko.dump` instead when you want a Lua table you could `require` or
forgiving pretty-print that tolerates cycles and mixed-key tables.

```lua
local payload = { score = 200, run = { seed = 42, deaths = 1 } }
print(neko.to_json(payload))
-- {
--   "score": 200,
--   "run": { "seed": 42, "deaths": 1 }
-- }
```

See `examples/to_json.lua` for a runnable demo.

### Effects: hitstop, screen shake, flash, slow-mo

The `effect.*` module gives you four engine-level juice primitives. Each is a
single call from anywhere in `_init` / `_update` / `_draw`; the engine decays
them once per frame and threads them into the right point in the update / render
loop, so you don't have to plumb shake offsets through your draws or gate
`_update` on a freeze flag.

```lua
effect.hitstop(0.06)                     -- freeze _update for 60 ms
effect.screen_shake(0.3, 4)              -- shake 0.3 s, up to 4 game pixels
effect.flash(0.1, gfx.COLOR_WHITE)       -- white flash, fades over 100 ms
effect.slow_mo(1.5, 0.3)                 -- 1.5 s at 30% speed
```

- **`effect.hitstop(time)`** skips the call to `_update` for `time` seconds.
  `_draw` still runs so the world stays on screen.
- **`effect.screen_shake(time, intensity)`** offsets the RT-to-window blit.
  `intensity` is a max offset in _game pixels_ (try 2-6); the magnitude decays
  linearly to zero. Overlays drawn outside the world (the engine error overlay,
  the REC indicator) stay anchored.
- **`effect.flash(time, color)`** draws a full-screen overlay of palette `color`
  on top of `_draw`'s output. Alpha decays from opaque to transparent. White on
  hits, red on damage.
- **`effect.slow_mo(time, scale)`** multiplies the `dt` passed to `_update` by
  `scale`. `scale=0.5` is half-speed, `scale=2.0` is double-speed, `scale=0`
  freezes (use `effect.hitstop` for that intent). The slow_mo timer itself
  counts down at real wall-clock, so the cinematic always ends on schedule.
- **`effect.stop()`** ends all currently running effects; useful when
  transitioning between scenes or states in your game.

**Stacking.** Across all four, longer duration wins; for the magnitude
parameter, the latest call wins. `effect.screen_shake(0.1, 2)` followed by
`effect.screen_shake(0.5, 4)` gives 0.5 s at intensity 4. Spam-calling is safe.

**Pause.** When the engine pause overlay is open, effect timers don't tick and
shake is suppressed under the "PAUSED" view, so nothing decays or rattles while
the game is held.

See
[`examples/effect.lua`](https://github.com/nekomata-engine/nekomata/blob/main/examples/effect.lua)
for a runnable demo (one key per primitive plus a combo button).

### `net`

A connection is an outgoing WebSocket link from your game to a server, carrying
text and binary messages both ways. The same code works on every platform. A
game only connects out: it can't accept connections, so two copies of a game
talk through a server you run.

The game declares network access, connects, and reads the connection's events
when it likes, usually in `_update`:

```lua
function _config()
  return { network = true }
end

function _init()
  State = { conn = net.connect("ws://localhost:8080"), reply = "" }
end

function _update(dt)
  for e in State.conn:events() do
    if e.type == "open" then
      State.conn:send("hello")
    elseif e.type == "message" then
      State.reply = e.data
    elseif e.type == "error" then
      print("connection failed: " .. e.message)
    elseif e.type == "close" then
      State.offline = true -- show it, and offer to connect again
    end
  end
end
```

See
[`examples/echo`](https://github.com/nekomata-engine/nekomata/tree/main/examples/echo)
for a runnable demo with its own small server: it shows the status, sends
messages, and offers to try again when the server can't be reached.

#### Network access

`network = true` in [`_config`](#_config) declares that the game talks to the
network. Without it, `net.connect` raises an error. A change to it applies when
you restart the game, not on a reset.

It also decides what an Android export asks for: the APK has the internet
permission only when the game sets `network = true`. Android grants that
permission at install, without asking the player.

It isn't a safety barrier on a computer. A game there has Lua's full standard
library, `os.execute` and `io` included, so it can run programs, read files and
reach the network whatever `_config` says. Run, check or export someone else's
project only when you trust it.

Games on the nekomata website can connect to one server only, the project's own
[leaderboard server](https://github.com/nekomata-engine/leaderboard), which keeps
scores for the games it lists. For any other address, `net.connect` gives
`error`, then `close` there.

To give your game an online top 10 on that server, copy the
[leaderboard library](https://nekomata-engine.github.io/community/libraries/leaderboard.html)
into it: one Lua file that connects, posts the scores and reads the answers.

#### Connections

- **`net.connect(url, opts)`** returns a connection at once and connects in the
  background. The URL starts with `ws://` or `wss://` (encrypted).
  `opts.protocols` is a list of subprotocols to offer the server, for a server
  that wants one.
- **`conn:events()`** iterates over the events that arrived since the last
  time, oldest first.
- **`conn:send(s)`** and **`conn:send_binary(s)`** queue a text or a binary
  message without waiting. They return `true` when the message was queued, which
  doesn't mean it arrived, and `false` when the connection isn't open: the
  message is dropped, so wait for the `open` event before you send.
- **`conn:close(code, reason)`** sends what is queued, then closes the
  connection. Both arguments are optional. The code is `1000` (a normal close,
  the default with a reason) or `3000` to `4999`, and the reason at most 123
  bytes of UTF-8. The `close` event comes once the server answers, and messages
  that arrive until then are dropped. A connection that is still connecting
  closes at once.
- **`conn.status`** is `"connecting"`, `"open"`, `"closing"` or `"closed"`. It is
  the status right now, so it can say `"closed"` while the last events still
  wait to be read.

A connection that closed never opens again, and the engine doesn't reconnect for
you: call `net.connect` for a new one. Do that on a button press or after a
delay, not every frame.

Messages are plain Lua strings. [`neko.to_json`](#encoding-a-lua-table-as-json)
turns a table into one, but the engine has no function that reads JSON from a
string: use a JSON library in Lua, or a simpler text format your game splits
itself. For compact binary messages, Lua 5.5 has `string.pack` and
`string.unpack`; LuaJIT doesn't.

#### Events

Each event is a table with a `type`:

- `{ type = "open" }`: the connection is ready to send.
- `{ type = "message", data = "...", binary = false }`: a message from the
  server. `binary` is `true` for a binary message and `false` for text.
- `{ type = "error", message = "..." }`: the connection failed, and `message`
  says why. A `close` always follows. In a browser the message is vague about a
  failed connection, because browsers hide the cause from the page. The
  browser's console often says more.
- `{ type = "close", code = 1000, reason = "...", clean = true }`: the connection
  ended, and this is its last event. `code` and `reason` are what the server
  sent; without them, `code` is `nil` and `reason` is `""`. `clean` is `true` when
  both sides closed it, and `false` when it failed, was lost or never opened.
  On desktop and Android, a code that the WebSocket protocol doesn't allow, such
  as `2000`, arrives as `1002` with the reason `"Protocol violation"`: have your
  server use `1000` or `3000` to `4999`.

So you can handle every ending in `close`, and use `error` for logging.

#### Lua errors and network failures

A mistake in the code raises a Lua error. A problem with the network never does:
it arrives as an `error` event, then `close`. These raise:

- `net.connect` with an invalid URL (anything but `ws://` or `wss://`, or one with
  spaces, a `#` fragment or a user name), or with a malformed or repeated
  subprotocol.
- `net.connect` with a URL and subprotocols over 8192 bytes together.
- `net.connect` in a game without network access.
- `net.connect` with 8 connections open already, or 64 running in the background.
- `conn:send` with text that isn't valid UTF-8. `send_binary` takes any bytes.
- `conn:close` with another code, or a reason that is too long or isn't UTF-8.

#### Limits

The limits are the same on every platform, and fixed:

- **8 connections at once**, counting those still connecting or closing. A closed
  one frees its place. Close a connection you're done with: one you only stop
  referencing keeps its place until Lua collects it.
- **64 connections running in the background.** On desktop and Android, one you
  close while it still looks up its server's name goes on until the lookup is
  over, which can take most of a minute without a working network. Only a game
  that keeps connecting and closing many times a second gets there.
- **30 seconds to connect.** A connection that hasn't opened by then fails.
- **2 seconds to answer `conn:close()`.** They start over as long as the server
  still takes what you sent before the close, so a slow network doesn't cut it
  off. A server that hasn't answered by then gives an unclean `close`.
- **1024 events, or 16 MiB of messages, waiting to be read.** One more and the
  connection fails, so read `conn:events()` every frame. What was waiting is
  still there to read, before the `error` and the `close`. 16 MiB is also the
  largest message a game can receive.
- **16 MiB of sent messages waiting for the network**, counting 64 bytes more for
  each. A send that goes over returns `false`, and the connection fails.
- **1 MiB of answers to the server's pings.** The engine answers pings by itself.
  On desktop and Android, the connection fails when a server keeps sending them
  and doesn't read the answers.

#### What closes a connection

- `conn:close()`, the server, or a failure.
- A [reset](#reset), which closes every connection before `_init` runs again.
  Quitting does too.
- Lua collecting a connection your game no longer refers to. That can take a
  while, so call `conn:close()` when you want it closed right away.

These leave it open:

- A [live reload](#writing-reload-friendly-scripts). A connection kept in `State`
  carries on where it was.
- Any pause: the pause menu, the window losing focus, an Android app in the
  background, or a web build in a hidden browser tab. `_update` doesn't run
  then, so events wait until the game resumes, and a server that sends a lot
  can go over the limit meanwhile. Android may also drop the connection of an app
  in the background: the game reads its `close` when it resumes, and can connect
  again.

#### `ws://` or `wss://`

Use `wss://` for a server on the internet. A web build on an HTTPS page, such as
on itch.io, needs it: browsers block `ws://` from there, and the connection gives
`error`, then `close`.

Use `ws://` for a server on your own machine or network. On desktop and Android,
`wss://` trusts a fixed list of public certificate authorities that ships with
the engine, not the operating system's, so a self-signed certificate fails. In a
web build the browser decides which certificates it trusts.

To try a web build with a server on your computer, open the page from
`localhost` too, as `just serve-web` serves it. A browser can block a page from
anywhere else, such as itch.io or your computer's network address, from
connecting to `localhost`, and Chromium does: the game gets `error`, then
`close`, and the browser's console says it was blocked.

On a phone, `localhost` is the phone itself. To reach a server on your computer
over a USB cable, run `adb reverse tcp:8080 tcp:8080` first.

#### Passing an auth token

Custom headers aren't supported, because browsers don't let a page set them. Send
a token as the first message instead, and have the server ignore everything else
until it gets one it accepts:

```lua
if e.type == "open" then
  State.conn:send(neko.to_json({ type = "auth", token = State.token }))
end
```

Or put it in the URL, if the server must know who connects before it accepts.
Servers often log URLs, so prefer a token that expires soon:

```lua
-- Percent-encodes what a URL can't hold as it is.
local function url_encode(s)
  return (s:gsub("[^%w%-_.~]", function(c)
    return string.format("%%%02X", c:byte())
  end))
end

State.conn = net.connect("wss://example.com/play?token=" .. url_encode(State.token))
```

Either way, use `wss://`, so nobody on the way can read the token.

#### `nekomata check`

[`nekomata check`](#how-agents-check-their-work) never connects: every connection
there gives `error`, then `close`. So a check passes with no server running, and
it runs your game's offline path.

### Shaders (advanced)

Post-process GLSL fragment shaders run as the final pass when the game's render
target is blitted to the window. Use them for CRT effects, palette swaps,
vignettes, color grading, and so on.

Captures have a known limitation (see below).

API:

- `gfx.shader_set("name")`: activate `shaders/<name>.fs` (and an optional
  `shaders/<name>.vs`).
- `gfx.shader_set(nil)`: clear the active shader.
- `gfx.shader_uniform("u_name", v)`: queue a uniform write. `v` may be a number
  (float) or a 2/3/4-length numeric table (vec2/vec3/vec4). Call this every
  frame inside `_update` or `_draw` for animated values.

```lua
function _init() gfx.shader_set("crt") end

function _draw(_dt)
  gfx.shader_uniform("u_time", neko.elapsed)
  gfx.shader_uniform("u_resolution", { neko.GAME_W, neko.GAME_H })
  -- ... your normal gfx.* calls ...
end
```

**Cross-platform shader files.** Desktop GL targets compile GLSL `#version 330`.
GLES targets, the web, Android and Linux ARM (Raspberry Pi) builds, use GLSL ES
`#version 100` (WebGL 1 / GLES 2). Include two files alongside each other to
support both:

- `shaders/<name>.fs`: desktop, `#version 330`, `in`/`out`, `texture(...)`,
  custom `out vec4 finalColor`.
- `shaders/<name>_es.fs`: GLES, `#version 100`, `precision mediump float;`,
  `varying`, `texture2D(...)`, `gl_FragColor` output.

GLES targets prefer `_es.fs` and fall back to `.fs`; desktop GL is the reverse.
If only one is included, every platform that loads it runs that one, so ship the
`_es.fs` variant if you want Raspberry Pi, web and Android support. The `fragTexCoord`,
`fragColor`, and `texture0` inputs are provided by raylib on both targets. See
`examples/shader/` for a runnable CRT effect plus a Game Boy palette swap with
both variants of each.

**Live reload.** Saving the active shader's `.fs` or `.vs` file rebuilds it
in-place. Cached uniforms are replayed onto the new shader. Compile errors print
to the terminal and keep the previous shader live.

**Bundling.** `nekomata export` walks `shaders/` and includes every `.fs` / `.vs`
in the bundle, so shaders work the same in `nekomata dev`, `nekomata run`, `.neko`
files, and fused exes on every platform.

**Captures don't include the shader.** F8 / Cmd+F screenshots and F9 / Cmd+G GIF
recording read the unshaded game render target, so post-process effects show up
on screen but not in the saved file. Tradeoff: the shader runs at window
resolution (CRT scanlines look smooth, not blocky) and captures stay at the
game's 320x180 grid for clean shareable artifacts. If you need the shader baked
into a capture, use your OS's screen recorder or screenshot tool against the
game window.

Shaders resources:

- [Raylib shaders demo](https://www.raylib.com/examples/shaders/loader.html?name=shaders_postprocessing)
- [Raylib shaders source](https://github.com/raysan5/raylib/blob/master/examples/shaders/shaders_postprocessing.c)

### Indexing

Sequence-style APIs (`gfx.spr`) are _1-based_ to match Lua conventions
(`ipairs`, `t[1]`, `string.sub`). `gfx.spr(1, ...)` draws the top-left sprite.

Palette constants are 1-based too: `gfx.COLOR_BLACK` is `1`, `gfx.COLOR_RED` is
`9`. Pico-8's familiar `0..15` numbering is shifted up by one across the board
so slot indices double as Lua array indices. Slot `0` is
`gfx.COLOR_TRUE_WHITE`; an index below `0` or above the active palette's length
renders as a magenta sentinel.

### Randomness

Lua's `math.random` is available as-is. Lua auto-seeds its PRNG at startup, so
each run of `nekomata dev` / `nekomata run` (and each launch of an exported binary)
produces a fresh sequence. No engine call is needed before calling
`math.random()`.

```lua
local n = math.random(1, 100)   -- integer in [1, 100]
local f = math.random()         -- float in [0, 1)
```

If you want a deterministic sequence (replays, tests, repeatable level
generation) call stock Lua's `math.randomseed(n)` from `_init`. See
[`examples/rng.lua`](https://github.com/nekomata-engine/nekomata/blob/main/examples/rng.lua)
for a small demo.

### Coming from Pico-8?

Check out
[`./examples/pico8`](https://github.com/nekomata-engine/nekomata/tree/main/examples/pico8)
to see how you can drop in a `pico8.lua`, `require "pico8"`, and have a lot of
the same functions as Pico-8.

The Pico-8 shim allows you to write code like in Pico-8:

```lua
-- check for input
if btn(0) then
  State.p.x = State.p.x - State.p.spd * dt
end

-- draw a sprite from sprites.png
spr(0, 20, 30)
```

If your game counts in frames, as most Pico-8 games do, run its rules in
fixed steps with [`util.stepper`](#util), so it plays at the same speed on any display.

## Shortcuts

- Press **~** (grave/tilde) to toggle the debug overlay: the frame rate plus,
  in dev mode, the rows set with `neko.debug.set`. Hidden by default in `dev`.
- Press **Alt+Enter** to toggle borderless fullscreen. Persists in
  `settings.json` and applies before the first frame on the next launch. How
  that saved choice ranks against `--fullscreen` and `initial_fullscreen` is in
  [Window sizing and scaling](#window-sizing-and-scaling).
- Press **Esc**, **P**, **Enter**, or gamepad **Start** to pause. **Esc**, **P**,
  **Start** and **BTN2** close the menu; inside it, **Enter** picks the
  selected item. On Android, the system's **Back** button or gesture opens the
  menu, goes back one page and closes it. The system bars are hidden, so with
  gestures the first swipe shows them and the second one is Back. On a touch
  screen, tap a row to choose
  it: a tap on a volume makes it one step louder, and silent comes after 100%.
  While paused, `_update` is skipped but `_draw` still
  runs each frame, with the pause overlay rendered on top. Music pauses on menu
  open and resumes on close.
- Press **Shift+Esc** in dev mode to quit the game.
- In dev mode (`nekomata dev`), the engine keeps the last ~5 seconds of gameplay
  in memory at all times. Press
  **F9** or **Cmd/Ctrl + G** to write that buffer out as a GIF in your user
  Downloads dir, named `<game>-YYYYMMDD-HHMMSS.gif` (where `<game>` is the short
  form of your `_config().game_id`, e.g.
  `~/Downloads/snake-20260101-120000.gif`). Upscaled 2x (640×360) so they read
  well when embedded online. Rolling buffer: trigger the save after the cool
  moment, not before. Per-frame timing reflects real frame dt clamped to a 30fps
  floor, so a game that stutters produces a GIF that plays at the same pace as
  the game ran.
  `nekomata run` and exported games don't run the recorder, so players never
  pay its per-frame cost; there F9 / Cmd+G do nothing.
- Press **F8** or **Cmd/Ctrl + F** to save a PNG screenshot to the same
  Downloads bucket. Same 2x upscale as the gif recorder, lossless,
  palette-exact.
- Press **Shift+M** to toggle audio mute. Volumes flip between `0.0` and the
  values stored in `settings.json` (both music and sfx default to `1.0` on first
  boot, then track whatever the player set via the pause menu). Settings live in
  the same per-game OS data dir as `save.json`; on web they're routed through
  `localStorage` under `neko.settings.<game_id>`.

### Writing Reload-Friendly Scripts

In dev mode, saving a `.lua` file (or anything under `data/`) triggers a live
reload: the engine clears your modules, re-runs the main script and every
`require`, and swaps in the new `_update` and `_draw`. `State` is kept and
`_init` does not run again, so you can tweak code mid-play without losing your
progress. A save that doesn't compile is ignored until you fix it: the game
keeps running the previous code and the error shows on screen. Because every
file re-runs from the top on each save, a few rules decide whether an edit
lands cleanly.

#### Mutable state goes in `State`

Everything that changes while the game runs lives in a single capitalized
global, conventionally `State`, assigned only inside `_init`. `_init` runs once
at startup and on [Reset](#reset), so the table outlives live reloads. A file's
`local` bindings are re-bound on every save, so a `local State` at the top of a
file would be replaced by a fresh table and wipe the running game.

That includes caches and counters inside **modules** (files you `require`). A
module holds no mutable state: keep its functions and constants there, and its
data in `State`.

```lua
-- enemy.lua
local Enemy = {}

-- Don't: `local next_id = 1` here resets to 1 on every save.
function Enemy.spawn(x, y)
  State.next_enemy_id = (State.next_enemy_id or 0) + 1
  return { id = State.next_enemy_id, x = x, y = y }
end

return Enemy
```

Constants stay as file-scope `local`s: re-binding to the same value each reload
is harmless, and tuning one shows up on the next save. Required modules can be a
file-scope `local Foo = require("foo")`, or a capitalized global
`Foo = require("foo")` if you want `Foo` reachable from every file.

#### Classes live in their own module

When a module returns a table, a live reload keeps that same table and
updates it in place: edited fields are copied in, removed ones are cleared, and
its metatable is replaced. Objects already in `State` that were made with
`setmetatable(obj, Enemy)` call the edited methods on the next frame, including
objects spawned after an earlier reload.

```lua
-- enemy.lua
local Enemy = {}
Enemy.__index = Enemy

function Enemy.new(x, y)
  return setmetatable({ x = x, y = y }, Enemy)
end

function Enemy:update(dt)
  self.x = self.x - 20 * dt -- edit the speed, save: existing enemies follow
end

return Enemy
```

Only the table a module returns keeps its identity, and only its top-level
fields are merged: a nested table such as `Enemy.stats = { hp = 3 }` is
replaced. A class defined in the main script, or in a table the module doesn't
return, is a new table after each save, and objects already in `State` keep the
old methods until you [reset](#reset). So put each class in its own file and
`return` it.

#### The top level of a file only declares things

The top level of a file is for locals, functions, `require`s and data reads
(`neko.read_json`, `neko.read_text`). Those are safe to repeat on every save.
Actions belong in `_init` or the callbacks: starting a sound or a song,
setting a shader, spawning things. At the top level they run again on each
save: a jingle plays again, or a second copy of a song starts under the first.

```lua
local LEVELS = neko.read_json("levels.json") -- a read: fine at the top
local START = require("instruments.start") -- a read too

-- Don't: `synth.sfx(START)` here would play on every save.

function _init()
  State = { level = 1 }
  synth.sfx(START) -- an action: runs once, and again on reset
  gfx.shader_set("crt")
end
```

#### Adding a field to `State` mid-session

`_init` doesn't run on a live reload, so a field you add to it mid-session
doesn't exist yet in the running game. Initialise it where it's used instead:

```lua
function _update(dt)
  State.combo = State.combo or 0 -- new field: appears on the next save
  if input.pressed(input.BTN1) then
    State.combo = State.combo + 1
  end
end
```

There is no reload hook. Press F5 to [reset](#reset) when you'd rather start
over with the new `_init`.

#### Closures stored in `State` go stale

A function stored in `State` is the version from before the save: live reload
replaces the code in your files, not the values in `State`. Store a key and look
the behaviour up by it each frame, so the lookup always finds the current code.
A [state machine](#util) does this for you: the owner keeps its state's name,
and the machine looks the state up on every call. By hand, keep the current
scene's name in `State`, not the scene table:

```lua
local SCENES = {
  menu = require("scenes.menu"),
  gameplay = require("scenes.gameplay"),
}

function _init()
  State = { scene = "menu" } -- not `scene = SCENES.menu.update`
end

function _update(dt)
  SCENES[State.scene].update(dt)
end
```

#### Catching stray globals

lua-language-server's `lowercase-global` lint catches the most common footgun:
forgetting `local` and accidentally creating a global named `score`, `timer`,
etc. It is on by default at Information severity, so the editor shows it as a
hint, and a command-line `lua-language-server --check` needs
`--checklevel=Information` to report it. Capitalize anything you actually mean
to make global; lowercase top-level assignments get flagged. The engine API
tables are lowercase but exempt, through the `meta/nekomata.lua` that
`nekomata init` writes.

See
[`examples/hello_nekomata.lua`](https://github.com/nekomata-engine/nekomata/blob/main/examples/hello_nekomata.lua)
and
[`examples/input.lua`](https://github.com/nekomata-engine/nekomata/blob/main/examples/input.lua)
for some examples.

### Reset

Press **F5** (or **Ctrl+R** / **Cmd+R**) to reset the game; the pause menu's
**Reset Game** item does the same, and **Clear Save Data** does it once the save
is deleted. Where a live reload keeps your game state, a
reset throws it all away without restarting the session: the engine builds a
fresh Lua state, runs your main script and its `require`s from scratch, calls
`_config`, and then calls `_init`.

What a reset clears:

- All Lua state: `State`, every other global, loaded modules and file-scope
  locals. Nothing from the previous run survives, including the tables
  [live reload keeps](#classes-live-in-their-own-module).
- `neko.menu_item` registrations. Registrations at the top level of a file or in
  `_init` run again and put them back.
- In-flight engine effects (`effect.flash`, `effect.screen_shake`,
  `effect.hitstop`, `effect.slow_mo`) and `neko.debug` rows.
- Playing songs and held synth voices.
- [Connections](#net), which all close.
- The pause menu, which closes so the fresh run isn't paused behind it.

What a reset leaves alone:

- `neko.elapsed` keeps counting from session start. Track your own counter in
  `State`, set in `_init`, for a per-run timer.
- Music and sound effects already playing. Stop them in `_init` if you want silence on
  reset.
- On-disk state: save data (unless **Clear Save Data** did the reset, which
  deletes it first), pause-menu volumes, the fullscreen setting, and
  keyboard / gamepad remaps.
- Loaded assets (`sprites.png`, images, samples, music).
- The window, and every other [`_config`](#_config) setting: changes apply on
  the next restart.

Use `neko.IS_DEV` in `_init` to set up `State` in the scene or situation you are
refining, so each reset drops you straight back into it.

## Examples

[View the examples on GitHub.](https://github.com/nekomata-engine/nekomata/tree/main/examples)

There are a variety of examples exercising the full Nekomata API that you can
browse and adapt.


## Tools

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
[Opening a file in the tools window](#opening-a-file-in-the-tools-window).

Switch tools by clicking the tab buttons, left to right:

| Tab     | Section                                 |
| ------- | --------------------------------------- |
| Instr   | [Instrument editor](#instrument-editor) |
| Song    | [Songs](#songs)                         |
| Palette | [Palette editor](#palette-editor)       |
| Sheet   | [Sheet editor](#sheet-editor)           |
| Anim    | [Animation editor](#animation-editor)   |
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

### Instrument editor

![The Instruments tab with the band example's bass open: its one VA part, the amplitude envelope its first modulator draws, and the part's knobs](https://raw.githubusercontent.com/nekomata-engine/nekomata/main/docs/images/instruments.png)

The Instruments tab (ADR 0013). An **instrument file** under
`<project>/instruments/` holds one instrument: the same fields as
[`synth.sfx`](#synth) opts. The tab lists the `*.lua` files there and opens
the first; pick another (click it, or **PgUp** / **PgDn**) to open it. A game
plays one with `synth.sfx(require("instruments.jump"))`, and song files
link instruments the same way (see [Songs](#songs)). Patch files from
before instruments are refused: see
[Migrating from patches](#migrating-from-patches).

An instrument file holds a whole **instrument** (ADR 0021): any table
`synth.sfx` plays, up to two `parts` with their models, placement, tone, low-pass gate,
`mods` and DX7 voice, and a speech part's `words` linked as
`require("words.<name>")`. The editor opens and saves such a file without
losing a field, writing each field in a fixed order and only when it applies.

The editor shows one part at a time. The row under the file name picks it:

- **PART 1** / **PART 2** select the part the rest of the editor shows; **+**
  adds a second part, a copy of the first, and **-** removes the selected
  part (an instrument keeps at least one).
- The model button opens a list over the screen of the 23 models. Picking
  one gives the part that model's **model init**: settings that show the
  model at its best from the first note (see the table in
  [Models](#models)). It sets the part's harmonics, timbre and morph, its
  aux mix (the main output), its low-pass gate (off) and its modulators: an
  `ADSR` on the level for a held model, none for a struck one so its own
  decay plays, and an LFO or envelope that shows what the model does; for
  `SIX_OP` also the `"e_piano"` voice. It drops the part's words, whatever
  the model (a `SPEECH` part sings vowels), and its flat slide. The part's transpose, detune, pin, delay, filter, amp and pan
  stay, and so does the other part; one **Ctrl+Z** puts the part back as it
  was. Only the editor does this: a file that names a model and leaves the
  other fields out plays the plain defaults above. A
  `SIX_OP` part shows its DX7 voice beside it; its button opens a list of the
  voices nekomata ships. Drop a `.syx` file on the window to import a DX7
  voice into the selected `SIX_OP` part: a single-voice file sets it at once,
  a 32-voice bank adds its voices to the list to pick from. A file that isn't
  a DX7 voice dump, or a part that doesn't play `SIX_OP`, says why in a toast.
- **SAMPLE ...**, last in the model list, opens a second list: the project's
  `sfx/*.wav` files by name, starting on the part's own sample if it has one.
  Browse it by ear: **Up** / **Down** (around the ends of the list), or a click
  on a name, highlight a sample and play it as recorded, without the part's
  settings, cutting off the one before. The part doesn't change while you
  browse. **Space**, or another click on it, plays the highlighted sample again;
  **Assign**, beside the list, or **Enter** gives it to the part and closes the
  list; **Escape** closes it and leaves the part as it was. Assigning makes the
  part play that [sample](#samples) in place of a model, writing `sample =
  "<name>"` to the file.
  From a model, the part starts with no envelope, modulators or gate,
  so the first note plays the file as recorded; its transpose, detune, pin,
  delay, filter, amp and pan stay, as they do for a model. From another sample,
  only the file changes. The model button then reads **SAMPLE** and the
  file's name, and the screen draws the file's waveform (a stereo file in two
  lanes, left over right) where a model's controls go. A sample part has no
  harmonics, timbre, morph or aux: its **SAMPLE** bank takes the OSC bank's
  place, and Randomize leaves its sample. Beside the model button, the play mode box picks its [play mode](#samples)
  (FORWARD, REVERSE, FORWARD LOOP, REVERSE LOOP, PING PONG or REVERSE PING
  PONG). Lines on the waveform mark the slice points, and in each slice the
  start (green), loop start (yellow) and the end of the length (orange),
  moving as their knobs turn. Picking a model from the list makes it a model
  part again; one **Ctrl+Z** undoes either change. Adding, saving or removing
  a file in `sfx/` updates the list and the waveform while the window is
  open, and Play and the piano play the file as it is now.
- A `SPEECH` part lists its words beside its **WORDS** button, which opens a
  list over the screen: pick one of the part's words to remove it, or one of
  the project's word files (`words/*.lua`) to add it, linked as
  `require("words.<name>")`. Under them are the
  [factory words](#factory-words): picking one copies it into the project's
  `words/` first. With no words left, the part speaks its vowels.

The screen shows the part: its model's name and controls (or its sample's
name and waveform);
its envelope, or the selected modulator's envelope or LFO; its pitch curve
and placement; and the live output. Four knobs under it turn the fields of the
selected bank. The banks a part has depend on what it plays:

- **INST**: the instrument's freq, volume and [`pan`](#pan);
- **SEND**: the instrument's [`reverb`](#reverb) and
  [`delay_send`](#delay) levels, shared by both parts. At `0` the file
  writes neither field, so a dry instrument's file doesn't change.
  Randomize and Mutate leave them;
- **OSC**: the model's harmonics, timbre and morph;
- **SAMPLE**, on a sample part in place of OSC: its `start`, `loop_start`,
  `length` and `slices` (off at 1). The file writes each only when it isn't
  its default, as it does the play mode;
- **PLACE**: transpose, detune, delay and, for a pinned part, its pitch;
- **TONE**: the filter's cutoff and resonance when it has one, amp, aux
  (not on a sample part) and `degrade`. In an instrument of two parts, the
  part's own [`pan`](#pan) sits right after its amp. What doesn't fit the four
  knobs with a filter on (`degrade`, and aux beside a part's pan) moves to
  **TONE 2**. The file writes the part's `pan` and `degrade` only when they
  aren't `0`. Removing one of the two parts adds the other's pan to the instrument's, so it stays where it sat;
  **GATE** (with the gate on): its decay and colour;
- **ENV**, **ENV 2** and **PITCH** for a flat envelope:
  attack, hold, decay, volume (an ADSR's attack, decay, sustain, release, with
  hold and volume on ENV 2), and the slide and its time;
- **MOD** (and **MOD 2** for an ADSR modulator's hold and release) for the
  selected modulator: its amount, then an envelope's times or an LFO's rate in
  Hz.

The rows under the knobs pick the bank; **FLAT** or **MODS** for the part's
level and pitch, with the envelope shape (**AHD**, **ADSR** or **DRUM**), or
the modulator slots **1**–**4**, **+ENV** and **+LFO** to add one, **-** to
remove the selected one, and its kind (AHD, ADSR, DRUM or LFO). Switching to
MODS starts the list with the modulators the flat envelope and slide play as.
The last row holds the part's filter type (OFF or a filter), **GATE** for the
low-pass gate and **PIN** for a fixed pitch, then the selected modulator's
destination, LFO shape and rate (**HZ** or a beat division). A sample part's
destinations are its sample controls (START, LOOP_START, LENGTH) in
place of a model's HARMONICS, TIMBRE, MORPH and AUX, and a new envelope on it
aims at START.

- **Tab** cycles the banks; **F1**–**F4** select a knob.
- **Up** / **Down** turn the selected knob, **Left** / **Right** turn it by fine
  steps; **Shift** snaps. Holding the arrows is one undo step. While the
  samples list is open, Up and Down browse it instead.
- With the mouse, drag a knob vertically or use the wheel over it; **Ctrl**
  gives fine steps, **Shift** snaps. Double-click a knob to type an exact value
  (**Enter** sets it, **Escape** cancels); right-click resets it to its default.
  Hover a knob to see the field it sets and its value on the screen's top
  line.
- While you drag a knob, the cursor hides and stays put, so a drag never runs
  out of screen, and comes back on the knob when you let go. Nothing else in
  the window reacts to the mouse until then: letting go over a button doesn't
  press it. This holds for every knob in the tools window.
- **Play**, left of **Dup**, or **Space** plays the instrument at its
  `freq`, as `synth.sfx` plays it: every part, through the same reader as the
  game (an ADSR instrument sustains while Play or Space is held). It plays
  through the reverb and the delay at the instrument's SEND levels, set as the
  project's [`sends.lua`](#sends-settings) sets them, so their tails ring on
  after the note. While the samples list is open, Space plays the highlighted
  sample instead.
- The piano plays the instrument at its keys' notes, not at its `freq`, and
  leaves `freq` unchanged: **Z**–**M**
  are one octave and **Q**–**U** the next, with the sharps on the row above
  (**S**, **D**, **G**, **H**, **J** and **2**, **3**, **5**, **6**, **7**).
  `[` and `]` shift the octave. An ADSR note sustains while its key is held.
  Opening another tab lets go of every held note, as if its key came up.
- **Ctrl+Z** or **Undo** takes back one change; **Revert to saved** puts back
  the instrument as it was when you opened it.
- **Presets**, left of the knobs, opens the **factory presets**: instrument
  files that ship with nekomata, listed under their categories (drums, bass,
  lead, keys, pad/strings, pluck, orchestral, FX, voice), with the picked one
  marked. Picking one replaces the open instrument with it, locks or not. **New** copies the picked preset's
  file into your `instruments/` folder under the next free name (`fx_coin_1`),
  opens it and starts renaming it: type its real name and press **Enter**, or
  press **Escape** to keep `fx_coin_1`. The copy is yours: a later nekomata that retunes the preset
  leaves it alone. The pad, orchestral and other spacious presets carry
  `reverb` and `delay_send` levels, so a copy sounds through your project's
  [sends](#sends); the rest are dry. To hear them all, run `examples/presets`, whose
  `instruments/` folder holds the factory presets.
- The `fx_` presets cover menus (`fx_select`, `fx_confirm`, `fx_error`),
  pickups and progress (`fx_gem`, `fx_heal`, `fx_level_up`), movement
  (`fx_dash`, `fx_footstep`, `fx_splash`), combat (`fx_shoot`, `fx_swing`,
  `fx_hurt`), magic (`fx_spell`, `fx_freeze`) and the world (`fx_switch`,
  `fx_glass_break`, `fx_thunder`). Four of them, `fx_charge`, `fx_alarm`,
  `fx_engine` and `fx_fire`, sound until your game stops them: keep the voice
  `synth.sfx` returns and pass it to `synth.stop`.
- The `drums_sampled_` presets (a crash, a closed and an open hi-hat) are for
  your own recordings. Picking one, or **New** from it, also adds a
  **stand-in** to your `sfx/` folder: a sound made with nekomata's synth, so
  the preset plays at once. Save your recording over it (`sfx/crash.wav`, or
  `sfx/hat.wav` for both hats: use an open one, the closed preset cuts it
  short), or press **SAMPLE** and **Assign** another file, which keeps the
  preset's envelope and `degrade`. A file already there is never overwritten,
  so a `crash.wav` of yours plays right away. Check that a recording's license
  lets you ship it: the export packs `sfx/` into your game.
- **Randomize**, right of the knobs, rolls new values for the instrument's freq
  and volume and the selected part's model, controls, flat envelope, slide and
  shape; **Mutate** nudges those fields a little and keeps the model and shape.
  Both play the result. Each field has a padlock; click it, or press **L** for
  the selected knob's field, to keep that field out of the roll.
- **Ctrl+R** renames the instrument file (**Enter** renames, **Escape**
  cancels). The instrument stays open, and **Ctrl+Z** still undoes what you did
  before the rename. Every song file that links the instrument is rewritten
  to the new name; `require("instruments.<old>")` calls in your game code are
  not, and the toast
  reminds you to fix them by hand.
- **Dup**, left of **Delete**, or **Ctrl+D** copies the open instrument, as
  you hear it, into a new instrument file named `<name>_copy` (then
  `<name>_copy_2`, `_3`, ...; a copy of `kick_copy` is `kick_copy_2`), opens
  it and starts renaming it, as New does. Use it for a second flavor of a
  sound: the two files share nothing afterwards, so editing one never changes
  the other, and a song keeps playing the instrument it links. The copy starts
  with an empty undo history. Dup has no undo: delete the copy instead. A
  read-only instrument can't be duplicated.
- **Delete**, left of **Undo**, deletes the instrument file after a second
  click. While a song file links the instrument, it refuses and names those
  songs: point them at another instrument first.
- **Bounce**, under the file list, bounces the open instrument to
  `sfx/<name>.wav`; **Bounce all** bounces every instrument file. Both play
  each instrument at its base pitch (its `freq`). With **WET** on they bounce
  the reverb and delay too. The toast says what was written and what was
  skipped. See [Bouncing instruments](#bouncing-instruments).

Changes save as the [Tools](#tools) intro describes. Edits are silent, except
that Randomize and Mutate play what they rolled. An edit to a read-only
instrument says why in a toast.

#### Bouncing instruments

A **bounce** prints an instrument, played at one note, to a WAV file:
`instruments/<name>.lua` becomes `sfx/<name>.wav`. From there it's an ordinary
[sample](#samples): a part with `sample = "<name>"` plays it. Bounce a
sound to freeze it (later edits to the instrument don't change the file), to
play it as a sample instead of synthesizing it, or to take it into another
program.

```sh
nekomata bounce                        # every instrument of the project in .
nekomata bounce path/to/game laser     # just instruments/laser.lua
nekomata bounce --note 48 --wet        # all at C3, with the reverb and delay
```

- Each instrument plays at its base pitch (its `freq`), or at `--note` (a MIDI
  note number, 60 is middle C).
- A one-shot (a struck model, a low-pass gate, an envelope that ends by
  itself) rings out unreleased, as `synth.sfx` plays it. An instrument with a
  part that holds while its note does is held for `--hold` ms (500 unless
  set), then released.
- The file ends once the sound has died away below -60 dBFS, or at 10 seconds
  for one that never does.
- A bounce is dry and mono: the instrument alone, so the bounced sound picks
  up the game's reverb like any other. `--wet` bounces the
  [sends](#sends) too, as the project's `sends.lua` sets them: a stereo file
  that runs until their tails die.
- Files are 16-bit PCM at 48 kHz, as loud as the synth plays the instrument
  (never normalized).
- Each bounced file is marked as a bounce of its instrument file, so bouncing
  again overwrites it. A sound in `sfx/` of the same name that a bounce didn't
  write is skipped and left as it is; `--force` overwrites it.
- A sample part plays its file from `sfx/`. An instrument playing the very
  file its bounce would write (`instruments/jump.lua` playing
  `sfx/jump.wav`, as [`nekomata migrate`](#migrating-from-file-sound-effects)
  writes them) is never
  bounced, even with `--force`, so the recording is never overwritten.
- An instrument file that can't be read, that plays a sample that can't be,
  or that makes no sound, is skipped
  with the reason, and the others are still bounced. `nekomata bounce` exits
  with an error when any instrument was skipped.

Bouncing only happens when you ask: live reload and `nekomata export` never
bounce.

#### Bouncing songs

`nekomata bounce --song <name>` plays `songs/<name>.lua` once through and
writes it to `bounces/<name>/mix.wav`, to hear it outside the engine, finish
it in another program or hand it to someone:

```sh
nekomata bounce --song theme                 # the project in .
nekomata bounce path/to/game --song theme --wet
nekomata bounce --song theme --row 4         # from row 4 on
nekomata bounce --song theme --loop          # just its loop, in loop.wav
nekomata bounce --song theme --tracks        # and a file for each track
```

- The song plays from its first row as its [row markers](#song) say, and ends
  at the first loop back or stop it reaches, or after its last row. Its notes
  are released there, and the file ends once the sound has died away, or 10
  seconds later. `--row <n>` starts at row `n`, counted from 0 as
  `song.play(handle, row)` counts it: that is how to bounce a section only
  `song.jump` reaches.
- The file is stereo, with every pan kept, 16-bit PCM at 48 kHz, as loud as
  the game plays the song. It is dry unless `--wet` adds the
  [sends](#sends), as the project's `sends.lua` sets them.
- `--loop` writes the song's loop on its own, to `loop.wav` in place of
  `mix.wav`: the rows from the loop start to the loop back, without what comes
  before them. It is the loop's second time round, cut at its exact length, so
  what was still ringing at the end of the first is heard at the start, and a
  player that loops the file repeats it without a gap. With `--row <n>` it is
  the first loop reached from row `n`. A song that reaches no loop back has no
  loop to write.
- `--tracks` also writes `track_1.wav` to `track_8.wav`, one for each track
  that sounds, numbered as the Song tab's T1 to T8, to finish the mix in a
  DAW. Each is the whole song with the other tracks left out, so the files
  line up at their start; with `--loop`, each is that track's part of the loop.
  They are always dry, also when `--wet` gives the mix its sends. A track that
  makes no sound gets no file, and one an earlier bounce wrote for it is
  removed. Played together, the tracks don't add up exactly to the mix: the
  engine softly rounds off the peaks of everything it plays at once, so a loud
  mix is rounder than its tracks.
- `CHA` steps play the same way in every bounce of a song. `--seed <n>` draws
  other dice (the seed is 1 unless set). In the game they stay random.
- Bouncing again overwrites the file. One of the same name that a bounce didn't
  write is skipped and left as it is; `--force` overwrites it.
- A song that doesn't compile, makes no sound, plays for more than an hour, or
  has an instrument or sample that can't be read isn't bounced, and the command
  says why.
- `--song` doesn't go with an instrument's name, `--note` or `--hold`.

The [Song tab](#arrangement-screen)'s Bounce button makes the same `mix.wav`,
without options.

The game never loads anything in `bounces/`, and `nekomata export` leaves the
folder out. To stream a bounced song in the game, copy it to `music/`. The
`.gitignore` of `nekomata init` leaves the folder out of git too, since the
files can be made again.

### Songs

The Song tab edits the song files under `songs/` (see [`song`](#song)) on two
screens: the **arrangement screen**, where the song grid and its chains are
laid out, and the **phrase screen**, one phrase of the song at full width.
`Enter` goes one level down, from a song cell to the chain pane to the phrase
screen, and `Esc` one level up. `Esc` on the song grid does what it does on
the other tabs.

Both screens' headers end with **SPACE**: the [space](#spaces) open in the
[Sends tab](#sends), which the song is heard through here. A song carries no
sends of its own: in the game it plays through whichever space the game has
switched to. Click SPACE to open the Sends tab.

`Ctrl+Shift+N` saves a new song file, `song_<n>`, opens it and starts renaming
it: type a name and press `Enter`, or press `Esc` to keep `song_<n>`. To rename
the open song file, press `Ctrl+Shift+R` or click its name under SONG (`Enter`
renames, `Esc` cancels). A name takes letters, digits, `_` and `-`; one another
song file has is refused, and the toast says so and leaves the name to fix.
`Ctrl+Z` still undoes what you did before the rename. `require("songs.<old>")`
calls in your game code are not changed, and the toast reminds you to fix them
by hand.

To delete the open song file, click `Del` after `<` and `>` under SONG, or press
`Ctrl+Shift+Delete`, on either screen. The first press only asks; press again
within 3 seconds to delete it, and the next song file opens (after the last
one, the tab says there are no song files). A delete can't be undone.
`require("songs.<name>")` calls in your game code are not changed, and the
toast reminds you to fix them by hand.

#### Arrangement screen

![Nekomata tools window on the Song tab, arranging the band example's chorus: five tracks each starting a chain, the bass chain on the right and the song overview below](https://raw.githubusercontent.com/nekomata-engine/nekomata/main/docs/images/tools.png)

- **Header:** the song file, the song's bpm (an encoder, as on the phrase
  screen), what is playing (for the song, its play time and the tempo it
  is playing at), Bounce and CLEAR UNUSED.
  **Bounce** writes the open song to `bounces/<song>/mix.wav`, dry, as
  `nekomata bounce --song <song>` does; the toast says what was written, or why
  nothing was. The song's loop, its tracks and the rest are options of the
  command: see [Bouncing songs](#bouncing-songs).
  CLEAR UNUSED counts the chains no song cell names and the phrases no
  placed chain plays (`2 ch 5 ph`, or a dimmed `none`). Click it to remove
  them all; one `Ctrl+Z` puts them back. The song plays the same after.
  If the phrase on screen goes, the phrase screen shows the song's first.
  Click `<` or `>` beside SONG, or press `Ctrl+PageUp` / `Ctrl+PageDown`, to
  open the song file before or after.
- **Song grid** (left): the song's rows, one **song cell** per track (8),
  each naming a chain or empty, and above each track the row it is playing.
  There is no row limit: the grid scrolls past the last filled row, and the
  empty rows after it aren't written. Beside each row's number are its
  [row markers](#song): `[` loop start, `]` loop back, `■` stop, each in
  a slot of its own. Click a slot to turn its marker on or off on that row,
  or use `Ctrl+L`, `Ctrl+B` and `Ctrl+E` on the cursor's row. A song with
  no markers stops after its last row; for a song that loops, put a loop
  back on its last row.
- **Chain pane** (right): the chain under the cursor, one line per **chain
  entry** (its phrase and transpose), up to 16, then an empty line for
  adding one.
- **Song overview** (bottom): the song in time order, one lane per track,
  its rows lined up across the lanes as they play: each row as long as its
  longest chain, a line marking where it starts. Each chain entry's phrase is
  a block in its chain's colour, as long as its steps last at its own steps
  per beat, with its notes marked when there is room; the cursor's song cell
  is outlined. A shorter chain repeats to fill its row and is cut off at the
  row's end, an empty song cell leaves its lane blank for the row, and an
  all-empty row takes no time. A `HOP` is followed: a chain whose last entry
  hops starts over at that step, and after a `HOPFF` the lane is blank until
  the row ends. The overview follows the row markers: it ends at a stop or
  after the last row, and follows a loop back to its loop start once, so
  the loop's first repeat shows, bracketing each pass along the foot of the
  ruler. The ruler gives the play
  time at each bar, counting every `TPO` the song plays on the way. While the
  song plays, a line marks the playhead and the overview turns a page to keep
  it in sight, following a loop back and a `song.jump`; played from the
  cursor's row, the overview starts at that row. Click a place to move the song grid's cursor, the chain pane
  and the phrase screen to the step playing there; the mouse wheel scrolls a
  song too long to fit.

| Key                         | On the song grid                                                  | On the chain pane                                       |
| --------------------------- | ----------------------------------------------------------------- | ------------------------------------------------------- |
| Arrows                      | move the cursor                                                   | move the cursor; Left/Right pick phrase or transpose    |
| `Enter`                     | open the chain in the chain pane; on an empty song cell, make a new chain holding a new phrase | open the phrase on the phrase screen; on the empty line, add a chain entry with a new phrase |
| `Esc`                       | drop the selection                                                | drop the selection, else back to the song grid         |
| `Ctrl+Left/Right`, `Ctrl+Up/Down` | pick the chain by name, by 1 / by 5                          | pick the phrase by 1 / by 5, or move the transpose by 1 / 12 semitones |
| letters, digits, `_`        | search the chains by name                                         | search the phrases by name (phrase column)              |
| `Delete`                    | clear the song cells in place; nothing shifts                     | remove the chain entries, closing the gap               |
| `Insert`                    | add an empty row at the cursor, pushing the rows below down       | copy the chain entry, transpose included, pushing the rest down |
| `Ctrl+Delete`               | delete the selection's rows, moving the rows below up             |                                                         |
| `Ctrl+L` / `Ctrl+B` / `Ctrl+E` | turn loop start / loop back / stop on or off on the cursor's row |                                                      |
| `Shift+arrows`              | select a rectangle of song cells                                  | select chain entries (Up/Down)                          |
| `Ctrl+C` / `Ctrl+X` / `Ctrl+V` | copy, cut (clearing in place), paste (overwriting down and right, cut short at track 8) | copy, cut (closing the gap), paste (overwriting down, cut short at line 16) |
| `Alt+Up` / `Alt+Down`       | move the song cells a row, swapping with what they pass (across all 8 tracks, the rows' markers move too) | move the chain entries a place, swapping likewise       |
| `Ctrl+D`                    | clone each distinct chain the song cells name                     | clone the chain entries' phrases                        |
| `Ctrl+Shift+D`              | deep clone: the chains and each distinct phrase they play         | as `Ctrl+D`                                             |
| `Ctrl+R`                    | rename the chain everywhere                                       | rename the phrase everywhere                            |
| `Space` / `Shift+Space`     | play the song from the top / from the cursor's row, and stop      | play the chain alone, and stop                          |
| `Ctrl+Z` / `Ctrl+Shift+Z`   | undo / redo                                                       | undo / redo                                             |

New chains and phrases take the next free name, `01`, `02`, ..., with no
prompt. A new phrase is 16 rests long and starts on the instrument the chain's
last phrase starts on, else the song's first instrument, else the first
instrument file in `instruments/`; a phrase always starts on an instrument, so
with no instrument file at all, making one is refused. To put a new chain in a filled song cell,
`Delete` it, then `Enter`. A chain holds 1 to 16 chain entries, none of them
empty; removing a chain entry keeps its phrase in the song.

Typing on a song cell, or on a chain entry's phrase, searches by name in the
cell itself: the typed letters bright, the rest of the first match dim. With
several matches a list opens below, sorted by name, four at a time; `Up` /
`Down` choose, `Enter` picks, `Backspace` takes a letter back and `Esc`
cancels, leaving the cell as it was. Nothing changes until `Enter`, and a
letter that matches no name is ignored. While the cursor is on a song cell or
a phrase, the number keys type into the search.

There is one clipboard for song cells and one for chain entries; `Ctrl+V`
pastes the one for where the cursor is.

A row's markers stay with it: rows added or deleted above it move it and its
markers together. Each marker change is one `Ctrl+Z`. An empty row takes no
time, so adding one changes nothing you hear. The editor writes the markers as
keys on the row, `{ "verse", false, "drums", loop_back = true }`. A song file
that still has the retired `loop` opens read-only until `nekomata migrate`
rewrites it (see [Migrating from `loop`](#migrating-from-loop)).

A clone is named after the original: its first characters, `_` and the lowest
free number, 8 characters in all, so `abcdefgh` clones to `abcde_01` (then
`abcde_02`, ..., `abcd_100`, up to `a_999999`), `lead` to `lead_01`, and a
clone of `abcde_01` is `abcde_02`. The clone replaces the original only in the
song cells or chain entries cloned; elsewhere the original plays on. A deep
clone copies each phrase once, so phrases the chains shared stay shared
between the copies. A rename (`Ctrl+R`: 1 to 8 of `a-z`, `0-9` and `_`;
`Enter` renames, `Esc` cancels) changes every song cell or chain entry that
names the chain or phrase. Chains and phrases nothing names stay in the song
file.

The editor never leaves a song that `song.compile` refuses. An action it
refuses changes nothing, shows nothing, and writes one line to the log: a
clone or rename on an empty song cell, a clone on the phrase screen, removing
or cutting a chain's last chain entry, a 17th chain entry, a clone with no
free name left, a chain or phrase rename to a name in use or one outside the rules, a move
past either end, and a marker that would leave a loop with no chain in it. The phrase screen's refusals are logged the same way. A
paste cut short logs how many song cells or chain entries
it dropped.

`Space` plays the whole song, as `song.play` would, from the top, or with
`Shift+Space` from the cursor's row: each track with a chain on that row starts
there, and the others stay silent, as `song.play(handle, row)` plays it. Each
track's row is lit as it plays, and the song grid's cursor follows the row
the song is on, back to a loop start at a loop back. Opening a chain or a
phrase doesn't place it in the song, and `Space` on the chain pane or the
phrase screen plays just that chain or phrase, looping, so a song can be
written from the bottom up.

#### Phrase screen

![The Song tab's phrase screen with the band example's bass phrase open: its chain on the left, the step grid of notes, step volumes, step commands and instruments, and the step under the cursor described below](https://raw.githubusercontent.com/nekomata-engine/nekomata/main/docs/images/songs-phrase.png)

- **Header:** the song file, the phrase on screen, encoders for the phrase's
  steps per beat and length and the song's bpm (they work like the
  [instrument editor's](#instrument-editor) knobs), the
  piano's octave, and the phrase's starting INSTRUMENT: click it for the next
  instrument, right-click for the one before. Click `<` or `>` beside SONG, or
  press `Ctrl+PageUp` / `Ctrl+PageDown`, to open the song file before or after.
- **Chain** (left): the chain the phrase was opened from, with its track and
  row, and the chain entry on screen lit. Click a chain entry, or press
  `PageUp` / `PageDown`, to put its phrase on screen. `F` turns **Follow** on
  or off: with Follow on, while the song plays, the screen tracks the chain
  and chain entry its track is playing. `Ctrl+N` makes a new phrase, named
  `01`, `02`, ... in turn, 16 rests long, on the instrument the phrase on
  screen starts on, and adds a chain entry playing it after the one on
  screen, which it lights (a 17th chain entry is refused). `Ctrl+R`
  renames the phrase on screen (1 to 8 of `a-z`, `0-9` and `_`), and every
  chain entry that plays it follows.
- **Step list** (middle): one row per step, each a step cell (note, step
  volume, and the three command columns `CMD`, `CMD2`, `CMD3`), then the
  instrument the step plays. A command that loses to one of its type to its
  right is dimmed: it doesn't play. An
  instrument the step names itself is bright; one it keeps from a step before,
  or from the phrase, is dimmed. Beat lines follow the phrase's steps per beat.
- **Step panel** (bottom): the step under the cursor, its beat, where its
  instrument comes from, and the command in the column under the cursor
  (else the first) with a line of help.

Writing is always on; there is no edit mode. The keys:

| Key                           | Does                                                              |
| ----------------------------- | ----------------------------------------------------------------- |
| Arrows                        | move the cursor; Left/Right step through note, volume, each command column's type and value, left to right, and instrument |
| Piano keys                    | write a note and play it on the step's instrument; the cursor moves down |
| `[` / `]`                     | piano octave down / up                                            |
| `Backspace`                   | write a rest                                                      |
| `` ` ``                       | write a tie                                                       |
| digits (volume)               | type the step volume, three digits (`050` is 0.5)                 |
| letters (command type)        | narrow the step commands the step allows; the last one left is written |
| hex digits (command value)    | type the command's value, two digits                              |
| `Enter`                       | insert a step (the last wraps to the cursor); writes what's typed |
| `Delete`                      | delete the step; on a command column or the instrument, clear that |
| `Ctrl+arrows`                 | transpose the note, move the volume, cycle the command type, move its value, or pick the step's instrument |
| `Ctrl+I`                      | interpolate the column under the cursor (volume or a command column) between the steps around the cursor |
| `Ctrl+Z` / `Ctrl+Shift+Z`     | undo / redo                                                       |
| `Space`                       | play the phrase alone, and stop it                                |
| `F`                           | Follow on / off                                                   |
| `Esc`                         | back to the chain pane                                            |

A step's instrument is picked from the instruments the song links, then the
instrument files in `instruments/` it doesn't link yet; picking one of those
links it in the song's `instruments` under its file name. A step with no
instrument keeps the one before it.

Changing a phrase's steps per beat keeps its steps: the phrase plays them
faster or slower. Shortening a phrase drops the steps past its new end (undo
brings them back, and so does lengthening it again in the same drag).

`Ctrl+I` ramps the column under the cursor. It takes two anchors: the nearest
step at or above the cursor holding a value in that column, and the next step
below holding one. On a command column both must hold a command of one type
(`TBR10` and `TBR40`): the steps between get that type, values in a straight
line from one to the other (`TBR1C`, `TBR28`, `TBR34`), except those whose
kind doesn't take it (a `PSL` skips ties and rests). On the volume part a note
or a tie with a step volume is an anchor, and the bare ties between get
volumes, so a note fades out over its ties. One `Ctrl+I` is one undo. Without
two anchors, with two command types, or with no step between to fill, it
changes nothing and says why.

`Space` plays the phrase on its own, as `song.play` plays it inside a song: at
the song's bpm, on its instruments, looping. Undo covers every edit, one
history for the whole song file, both screens. `Ctrl+D` (clone) is refused on
this screen.

The tab [saves](#tools) the whole file on every change, with the
header comment `-- Song file written by the nekomata song editor.`: phrases as
token arrays, a step that names an instrument as
`{ note = "C4", instrument = "lead" }`. A song file that isn't plain data, or
that `song.compile` refuses (changed outside the tool), opens read-only: one red
line, `read-only: <reason>`, with the song still drawn and every edit refused.
It opens again for editing when the file changes on disk.

### Palette editor

![The Palette tab on a copy of the spr example with slot 2 recolored from 1d2b53 to f0a050: the sixteen swatches with slot 2 selected, its source color in a band at its right, the cell preview showing the cat dark blue before and ginger after, and slot 2's hex field and H, S, V and light encoders](https://raw.githubusercontent.com/nekomata-engine/nekomata/main/docs/images/palette-tab.png)

The **Palette** tab (ADR 0035). Shows a swatch for every slot of the palette
the game draws with, and changes it without touching `palette.png`: every
change goes to [`palette/edits.lua`](#palette-edits-paletteeditslua), and the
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

### Sheet editor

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

### Animation editor

![The Anim tab with the animation example's cat: idle, walk and bonk timelines, the preview and the file text](https://raw.githubusercontent.com/nekomata-engine/nekomata/main/docs/images/anim.png)

The **Anim** tab (ADR 0015). It edits the
[animation files](#animation-files-and-the-animation-player) under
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

Changes save as the [Tools](#tools) intro describes. Saving a new `sprites.png`
updates the drawer without losing its zoom or pan.

### Saves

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

### Sends

Edits the project's [spaces](#spaces): one knob for each setting of the
reverb (**decay**, **tone**, **level**) and of the delay (**time**,
**feedback**, **tone**, **width**, **level**) of the open space, each showing
its value. The tab opens the default space, [`sends.lua`](#sends-settings),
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

The knobs work as the [instrument editor's](#instrument-editor).
**Ctrl+Z** undoes. Every finished change is saved at once, and a game running in `nekomata dev` and the instrument editor's preview
pick up the new settings as soon as it is.

The tab plays nothing itself: to hear the sends, preview an instrument whose
**reverb** or **delay_send** level is turned up in the instrument editor.

### Bring Your Own Tools

Nekomata's tools window covers synth sound effects and music
([Instruments](#instrument-editor), [Songs](#songs)) and sprite animation
([Animation editor](#animation-editor)), but it has no sprite editor, `.wav`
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

## Export

`nekomata export <path>` packages a game for distribution. Default output is every
platform, an Android APK, and a portable bundle:

```
$ nekomata export examples/snake
$ tree export
export
├── snake-linux.zip          # Linux x86_64 fused exe
├── snake-linux-aarch64.zip  # Linux arm64 fused exe (Pi, ARM SBCs, ARM handhelds)
├── snake-macos.zip          # macOS universal (arm64 + x86_64) fused exe
├── snake-windows.zip        # Windows x86_64 fused exe
├── snake-web.zip            # web export: index.html + nekomata.{js,wasm} + game.neko
├── snake-android.apk        # Android APK (see Android below)
└── snake.neko              # portable bundle (nekomata run snake.neko)
```

Or pick one with `--target`:

```
$ nekomata export examples/snake --target web
$ nekomata export examples/snake --target windows
$ nekomata export examples/snake --target android
$ nekomata export examples/snake --target bundle
```

If a platform's template can't be fetched (offline on first use, or a
development build whose version isn't published), the default export warns,
skips that platform and still writes the others.

### Nekomata's Website

People can play games on [nekomata's website](https://nekomata-engine.github.io/).
To offer yours, put it in a public repository, tag the version, and run
`nekomata share` in the game's folder. It prints a link to the form that asks for
the game, with its name, repository, folder, tag and nekomata version filled in. It
sends nothing itself.
[What a game needs](https://github.com/nekomata-engine/nekomata/blob/main/site/community/README.md#games)
also says how later versions get there.

### Leaving Files Out

An export takes every `.lua` file in the project's folder and all of its
assets, so your tests and development scripts would ship too. List them in
[`_config`](#_config) to leave them out, on every platform:

```lua
function _config()
  return {
    name = "Snake",
    export_exclude = { "tests", "tests.lua", "sfx/draft.wav" },
  }
end
```

- Each entry is a path from the project's folder, with `/` between folders on
  every platform. It names one file, or a folder with everything under it:
  `"tests"` leaves out `tests/`, but not `tests.lua` or `tests_old/`. There are
  no wildcards.
- Anything an export takes can be left out, except the main script: Lua files,
  images, sounds, music, shaders and `data/`.
- `nekomata dev`, `run` on the project's folder, `check` and the tools window
  still see every file.
- An export warns about an entry that matches nothing, and about a file it ships
  that has a `require("tests.helpers")` of a module left out, since that call
  would fail in the exported game. It can't see a name built at runtime, and
  says nothing of `pcall(require, "tests.helpers")`, which copes with a missing
  module. An entry that isn't such a path (absolute, or with `..`) is reported
  and skipped.

### Cross-Platform Templates

Non-host platforms come from "runtime templates" published alongside each Nekomata
release. The CLI fetches them on first use, caches them per-OS, and verifies
each archive against its `sha256` sidecar before extracting.

- **Cache**: Linux `~/.cache/nekomata/templates/`, macOS
  `~/Library/Caches/com.nekomata.nekomata/templates/`, Windows
  `%LOCALAPPDATA%\nekomata\nekomata\cache\templates\`.
- **Inspect / wipe**: `nekomata templates list`, `nekomata templates clear`.
- **Force re-download**: `--no-cache`.
- **Mirror or fork**: set `NEKOMATA_TEMPLATE_BASE` to override the default GitHub
  Releases base URL.

The host platform always works offline. Linux x86_64 running
`nekomata export --target linux` (or the linux slice of `--target all`) fuses
against the running binary directly: no cache lookup, no network. First-time
cross-platform export needs network; subsequent runs are offline.

Override the template source explicitly:

- `--template-path PATH/TO/nekomata-<ver>-<os>.{tar.gz|zip}` to point at a local
  archive. Skips verification and the cache.
- `--template-url https://example.com/nekomata-...` to fetch from an arbitrary URL.
  Verification still runs (the URL must have a sibling `.sha256`).

### Android

`nekomata export --target android` writes `<name>-android.apk`, ready to
install on Android 9 (API 28) or newer. It runs on phones and tablets
(arm64) and on the x86_64 emulator. You don't need the Android SDK or
Java: the runtime comes from the `android` template, fetched and verified
like the others.

- **Package name.** The APK's package name is your game id (see
  [`_config`](#_config) `game_id`). Android wants a reverse-DNS name such as
  `com.yourname.snake`; an id that isn't one is adjusted, and the export
  prints the name it used: characters other than letters, digits and `_`
  become `_`, a part starting with a digit gets an `x` in front, and a part
  that is a Java keyword (`new`, `class`, …) gets a `_` after it. So
  `com.yourname.my-game` and `com.yourname.my_game` end up as the same
  package, and one game installs over the other; give each game its own id.
  Keep it stable: Android treats a new package name as a different app, with
  its own save data.
- **Signing.** The APK is signed with a debug key, which is fine for
  sideloading and itch.io. An update installs over an earlier export only
  when both were signed with the same key; to sign with your own, see
  [Signing Android Exports](#signing-android-exports).
- **Version, orientation and icon.** [`_config`](#_config) sets
  `android_version_code` (raise it for every release you publish),
  `android_version_name` and `orientation` (landscape by default). The
  launcher icon is your `icon` sprite tile, or the nekomata cat. The game
  runs full-screen, with the status and navigation bars hidden.
- **Network access.** The APK asks for Android's `INTERNET` permission only
  when [`_config`](#_config) sets `network = true`, so an offline game asks for
  nothing. Android grants it on install, without a prompt. Your
  [connections](#net) stay open while the app is in the background, but the
  game doesn't run there, and Android or the server may drop one meanwhile.
  The game then reads its `close` event when the player returns, and can
  connect again.

**Try it on a device (sideloading).** Either:

- With a USB cable: enable *Developer options* and *USB debugging* on the
  device, then `adb install -r snake-android.apk` (`adb` comes with Android's
  [platform tools](https://developer.android.com/tools/releases/platform-tools)).
  `adb logcat -s nekomata` shows the engine's log and your game's `print` output.
- Without one: copy the APK to the device (download link, cloud drive, USB
  storage), open it from a file manager and allow that app to *install
  unknown apps* when Android asks.

**Publish on itch.io.** Upload the `.apk` as a file of your project and tick
the *Android* platform for it. Players download it in a mobile browser or the
itch app and install it like any sideloaded APK. `butler push` works too:
`butler push snake-android.apk you/snake:android`.

Google Play isn't supported yet: it needs a newer target API and an App
Bundle (`.aab`) instead of an APK.

### Signing Android Exports

Android only installs signed APKs. `nekomata export --target
android` signs with a built-in **debug key** unless you give it your own. The
debug key is fine for sideloading (`adb install`, a download from itch.io) but
it's public, so anyone can sign an APK that installs over yours, and app stores
reject it.

To release-sign, make a PKCS#12 keystore with an RSA key once:

```sh
keytool -genkeypair -keyalg RSA -keysize 4096 -validity 10000 \
  -storetype PKCS12 -alias release -keystore release.p12
```

Then pass it with `--android-keystore`. The password comes from the
`NEKOMATA_ANDROID_KEYSTORE_PASSWORD` environment variable, never a command-line
argument:

```sh
export NEKOMATA_ANDROID_KEYSTORE_PASSWORD='...'
nekomata export --target android --android-keystore release.p12
```

**Keep the same keystore for every update of the game, for as long as it is
published.** Players can't install an update signed with a different key: they
would have to uninstall the game first, and that deletes their save data. If you
lose the keystore or its password, no future version can update the installed
game. Back it up somewhere safe, outside the game's repository, and don't commit
it. Switching from the debug key to a release key also counts as a different
key, so pick your release key before you share the first build you want players
to update.

A keystore made with `openssl pkcs12 -export` works too, as long as the key is
RSA.

### Building for Unsupported Platforms

Nekomata publishes binaries for Linux x86_64, Linux aarch64, macOS (universal:
Apple Silicon + Intel), Windows x86_64, and web (wasm). If you're on a platform
outside that set (FreeBSD, etc.) the official downloads won't work, but you can build the engine
from source and export games for yourself:

1. Grab the source for the release you want. Either clone the repo and
   `git checkout v<version>` or download the source archive from the
   [release page](https://github.com/nekomata-engine/nekomata/releases).
2. Build with `cargo build --release`. See
   [DEVELOPING.md](https://github.com/nekomata-engine/nekomata/blob/main/DEVELOPING.md#dependencies) for platform prerequisites
   (Windows in particular needs vcpkg + zlib).
3. Use the resulting binary at `target/release/nekomata` to develop and export:

   ```sh
   target/release/nekomata export path/to/game
   ```

On a host outside the published set, `nekomata export` (default `--target all`)
also produces a host-fuse zip named `<slug>-<os>-<arch>.zip` alongside the
published-platform zips. Use `--target host` if you want only that zip without
fetching the cross-platform templates.

The host zip only runs on the same OS/arch you built on; to ship to multiple
unsupported platforms, build the engine on each one.

### Web Shell

The web export ships a default HTML page that hosts the canvas. To use a custom
page, drop a `shell.html` next to your `main.lua` and `nekomata export` picks it up
automatically. Override per-build with `--web-shell PATH`.

At export, `<title>Nekomata</title>` in the shell is replaced with the game's
name, so the browser tab shows it. A custom shell that uses a different title
keeps its own.

Some browsers turn off their JavaScript optimizer for sites a player rarely
visits: Microsoft Edge's enhanced security mode does, and so does Safari's
Lockdown Mode. The game then runs many times slower, stutters, and its sound
breaks up. The default page checks for this before the player clicks to play
and, if so, tells them to add the site as an exception in Edge's
**Enhance your security on the web** setting.

### Notes

- Native zips contain a single fused executable named after the project (the
  windows zip names it `<name>.exe`). The web zip is unzip-and-serve.
- `<name>` is the project directory name (or the script's stem for flat `.lua`
  files). `-o <path>` overrides the output location.
- Live-reload is disabled in exported artifacts; [Reset](#reset) still re-runs
  `_init()`.
- The fuse format is simple and additive: a magic footer at the end of the exe
  points back to an appended bundle. A `.neko` file is the same bundle bytes
  without the footer; it runs on any platform via `nekomata run`.

## Debugging

With live reload, the fastest debugging loop is usually `print`. Drop a `print`
into `_update` or `_draw` with the value you care about, save, and watch it tick
in the terminal while the game keeps running.

For tables, stock `print(my_table)` shows something like `table: 0x55a...` which
isn't useful. Use `neko.dump(t)` to get a recursive pretty-print of any value:

```lua
print(neko.dump(state))
```

Tables are recursed with sorted keys; arrays render in order; cycles show as
`<cycle>`; functions / userdata / threads show as placeholders. The result is a
string, so you can also draw it on screen during dev with `gfx.text`.

Other Lua tools worth knowing:

- `print(debug.traceback())` writes the current call stack to stdout. Useful for
  "how did we get here?" questions.
- `assert(cond, msg)` raises an error when `cond` is falsy. A cheap way to guard
  invariants: `assert(player, "player is nil in _update")`.
- `error(msg)` raises an error directly. In `nekomata dev` it propagates to the
  in-game error overlay (the red screen with the traceback), so you can stop the
  world when state is clearly wrong rather than chase a quiet corruption several
  frames later.
- `pcall(fn, ...)` calls `fn` and returns `false, msg` instead of unwinding when
  it errors. Use it around code that might fail (parsing optional data, loading
  from a fragile source) when the rest of the game should keep running.

A small amount of defensive programming pays off well in Lua. The language is
dynamic and silent: a typo turns a real value into `nil`, and you find out
several frames downstream when something unrelated tries to index that nil.
Asserting your assumptions, especially in `_init` and at function boundaries,
collapses that distance: the failure points at the real bug instead of at the
chain reaction it caused.

### How much fits in a frame

About this much fits in a frame at 60 frames per second, when a game does
nothing else:

| In one frame | Galaxy S23 | Laptop, in Chrome | Laptop, Linux build | Laptop, `luajit` |
| --- | ---: | ---: | ---: | ---: |
| Sprites of 16x16, one `gfx.spr` each | 49,000 | 56,000 | 71,000 | 58,000 |
| Shapes of 16x16, such as `gfx.rect_fill` | 11,000 | 22,000 | 28,000 | 35,000 |
| Labels of 16 characters that change | 2,900 | 4,200 | 4,500 | 4,700 |
| Points, each moved by 20 additions and multiplications and a square root | 140,000 | 160,000 | 210,000 | 2,200,000 |
| New tables with a string and a small table in them, soon thrown away | 31,000 | 45,000 | 51,000 | 9,300 |
| Triangles moved in Lua, drawn by one [`gfx.tri_batch`](#3d-with-a-triangle-batch) | 14,000 | 23,000 | 27,000 | 56,000 |
| **Everything at once: enemies** | **4,500** | **7,100** | **8,600** | **11,000** |

**The last row matters most**, because a real game does everything at once. Each of
its enemies moves, keeps away from its neighbours, and is drawn with a health bar.
Some have a label or make a table, and a song and a shader run all the time.

LuaJIT is about ten times as fast at arithmetic, but slower at making tables: a
`luajit` game gains most when it reuses its tables.

The numbers are a guide, not a promise. They are rounded down, and come from a
Samsung Galaxy S23 and a laptop with an AMD Ryzen AI 9 HX 370 and its built-in
graphics at 1920x1080, in December 2026. Your players may have slower machines, so
leave room.

To measure your own machine, get the engine's source and run `just stress-test`, or
`just stress-test luajit`.
[docs/stress-test.md](https://github.com/nekomata-engine/nekomata/blob/main/docs/stress-test.md)
says how to run it in a browser and on a phone, what each number counts, and has the
full results.

### Verbose mode (`NEKOMATA_VERBOSE=1`)

Set `NEKOMATA_VERBOSE=1` in your shell to turn on two extra streams:

- **Startup snapshot.** A one-shot summary printed right after `_init`: build
  profile (debug / release), platform, Lua GC params, resolution, sprite size,
  whether the pause menu / a custom palette / a custom font are in use, the
  script path, and Lua heap size after `_init`. Useful to paste into bug
  reports.
- **Per-second frame summary.** A rolling line emitted once per second with
  frame time stats (`avg / p50 / p99 / max` ms), the count of frames over the
  16.7 ms budget, and the current Lua heap in KB. Designed to catch the class of
  regression where everything still _runs_ but slower (e.g. a GC tuning slip-up
  that turned 16 ms frames into 43 ms frames silently).

Raylib's own boot chatter (GL info, audio device, gamepad detection) and its
per-frame TEXTURE log are gated separately on `NEKOMATA_RAYLIB_VERBOSE=1`. Kept
distinct so the diagnostics stream doesn't get buried under raylib's per-frame
output. Set both when you need everything:

```
NEKOMATA_VERBOSE=1 NEKOMATA_RAYLIB_VERBOSE=1 nekomata dev path/to/game
```

Example output for a healthy 60 FPS game:

```
[nekomata] -- startup snapshot --
[nekomata] build release on linux
[nekomata] gc inc pause=250 stepmul=200 stepsize=11200
[nekomata] resolution 320x180 pixel-perfect=off sprite-size=16
[nekomata] pause-menu=on palette=pico-8 font=bundled
[nekomata] script=examples/hello_nekomata.lua lua-heap-after-init=80 KB
[nekomata] -- end startup snapshot --
[nekomata] frame avg 16.67ms (p50 16.67 / p99 16.67 / max 16.67); over-budget 0/61; lua heap 164 KB
```

A regression of the "still runs but slower" shape would show:

```
[nekomata] frame avg 43.21ms (p50 43.00 / p99 48.10 / max 51.20); over-budget 61/61; lua heap 12 KB
```

`avg` jumped 2-3×, `over-budget` is at the cap, and `lua heap` is pinned near
zero (the GC is sweeping every allocation, so nothing survives the frame).

`examples/diagnostics` is purpose-built for this: short-lived table allocs in
`_update` with controls to scale the rate, plus a burst button. Run it as
`NEKOMATA_VERBOSE=1 just example diagnostics` and watch the terminal.

On web exports, add `?verbose` to the page URL (e.g.
`http://localhost:3535/?verbose`) to get the same streams in the browser
console.

Output is zero overhead when the env var is not set: the formatting macros
short-circuit before touching the format args.

Set `NO_COLOR=1` (any value, presence is what's checked) to suppress the ANSI
color escapes on `nekomata`'s own log lines. Useful when piping output to a file or
a CI log viewer that doesn't render ANSI cleanly. Nekomata follows the
[no-color.org](https://no-color.org) convention and also auto-disables color
when stdout/stderr isn't a terminal, so most pipe / redirect cases are already
covered without setting anything. PowerShell honors the same env var; set it for
the current session with `$env:NO_COLOR = "1"`, or persistently via
`[Environment]::SetEnvironmentVariable("NO_COLOR", "1",
"User")`. cmd uses
`set NO_COLOR=1`.

## Developing

- `just run` - run hello_nekomata example
- `just ok` - run all checks
- `just fmt` - format Rust code
- `just build-web` - build the wasm runtime into `target/web/` (requires `emcc`
  on PATH; see [DEVELOPING.md](https://github.com/nekomata-engine/nekomata/blob/main/DEVELOPING.md))
- `just serve-web` - serve the web build at <http://localhost:3535>

## Reference and Inspiration

- Pico-8
- Pyxel
- Love2D
- Playdate SDK
- DragonRuby Game Toolkit (DRGTK)

## Credits

Nekomata is built with [Rust](https://rust-lang.org/).

- **Raylib and the sola-raylib Rust bindings** — Nekomata is powered by
  [Raylib](https://raylib.com), which does so much of the heavy lifting, from
  handling input to rendering to sound.

- **mlua** — the Rust bindings for Lua are essential for Nekomata to work.

- **monogram-extended** — the bundled font (`assets/monogram.png`, a single PNG
  with glyph metadata in a zTXt chunk) used by `gfx.text` (when no custom font
  is dropped in) and by all engine UI overlays (FPS, error overlay, pause menu,
  tools window). 5×7 pixel font, ~500 glyphs covering Basic Latin, Latin-1,
  Latin Extended-A, partial Greek, and partial Cyrillic. By
  [datagoblin](https://datagoblin.itch.io/monogram), released under Creative
  Commons Zero (CC0). Source TTF lives at `assets/monogram-extended.ttf`; to
  rebake, run
  `cargo run -- font bake assets/monogram-extended.ttf 15 --out assets/monogram.png`.

- **Two-tailed cat art** — the default window/app icon (`assets/icon.png`), the
  README card logos (`docs/images/card-logo*.png`) and the cat tiles in the
  examples' `sprites.png` files are generated by `scripts/gen_cat_art.py`
  (Pillow) from the points and colors in `scripts/cat_design.py`. Edit them
  there and rerun `python3 scripts/gen_cat_art.py`. The cat's drawing rules,
  and its vector and 3D files, are in
  [docs/cat](https://github.com/nekomata-engine/nekomata/tree/main/docs/cat).

- **Silver** — used by the `examples/custom_font` demo to showcase the custom
  font drop-in (`font.png` at the project root). A 5×9-ish pixel font with broad
  European + partial CJK coverage by Poppy Works
  ([poppyworks.itch.io/silver](https://poppyworks.itch.io/silver)), licensed
  under
  [Creative Commons Attribution 4.0](https://creativecommons.org/licenses/by/4.0/).

- **FreeType** — used by `nekomata font bake` to rasterize TTF/OTF outlines into
  monochrome bitmaps with TrueType bytecode hinting (so `ttfautohint`-hinted
  pixel fonts render correctly at their design size). Vendored and statically
  linked via the `freetype-rs` crate's `bundled` feature; no system install
  required at user-side. Licensed under the FreeType License (BSD-style).

The full list of every transitive Rust crate Nekomata depends on, with each
license's text, lives at
[GitHub third-parties](https://github.com/nekomata-engine/nekomata/blob/main/THIRD_PARTY_LICENSES.md) (also
bundled in every engine release archive as `THIRD_PARTY_LICENSES.md` next to
the binary, and in every exported game zip under `LICENSES/`). It is regenerated with `just licenses` as part of release prep; CI does
not check it.

## License

Nekomata is dual-licensed under either of

- [MIT license](https://github.com/nekomata-engine/nekomata/blob/main/LICENSE-MIT)
- [Apache License, Version 2.0](https://github.com/nekomata-engine/nekomata/blob/main/LICENSE-APACHE)

at your option. Unless you explicitly state otherwise, any contribution you
submit for inclusion in Nekomata is dual-licensed as above, without any
additional terms or conditions.

### Shipping games

Your game is yours: its code and assets can be closed-source and sold under any
terms you like. But an exported game is the Nekomata binary with your bundle
appended, so it contains the engine and its third-party dependencies. When you
distribute it, their notices have to ship with it: the Nekomata copyright and
license text (`LICENSE-MIT` and `LICENSE-APACHE`) and `THIRD_PARTY_LICENSES.md`.
`nekomata export` puts all three in a `LICENSES/` folder at the root of every
game zip it writes, for every target. The macOS `.app` also carries a copy in
`Contents/Resources/LICENSES/`, so it stays covered when shipped on its own (a
dmg, a store upload). If you repackage another target (an installer, a store
depot), carry the zip-root folder over.
