# Code editors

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

## Script errors when you save

When you save one of a project's Lua files, `nekomata lsp` runs `nekomata check`
on the project and marks the script error on its line, in the file it comes
from. The mark says in which phase the error happened, such as
`_update: attempt to index a nil value`, and goes away once a check passes. A
game that hangs is marked at the top of `main.lua`.

- A check runs your game's code on every save. It stops at the first error, so
  one error is marked at a time.
- Saving again replaces a check that is still running.
- The setting `checkOnSave` turns the check on save off. It's on by default.

## Errors of a running game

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

## Asset names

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

## Pictures of images

In VS Code and Zed, an image name shows the image itself:

- **while you pick it**, beside the completion list. In VS Code, press
  **Ctrl+Space** once while the list is open: it keeps that panel closed until
  you do, and then remembers it.
- **when you hover** over a name already written in one of the image calls above,
  as in `gfx.img("title", 0, 0)`.

It is the image as your game draws it, with your
[palette edits](palettes.md#palette-edits-paletteeditslua). Small images are drawn larger,
with whole pixels, and large ones smaller, to fit in 320x180. A photo or a noisy
image can be smaller still. After you change the image or the palette, the next
picture is the new one.

An image that can't be read, or with a side over 4096 pixels, has no picture. Its
name still completes.

Neovim shows no pictures: its completion and hover windows hold only text.

## Colors beside `gfx.COLOR_*`

`nekomata lsp` gives your code editor the color of each `gfx.COLOR_*` in
the code, to show as a swatch beside it. It is the color your game draws: the
constant's slot in your [`palette.png`](palettes.md#custom-palettes-palettepng) with its
[palette edits](palettes.md#palette-edits-paletteeditslua), or in Pico-8's palette without
one.

- A constant whose slot your palette doesn't have gets no swatch.
  `gfx.COLOR_TRUE_WHITE` is always white.
- Swatches only show a color. Picking another one in your code editor doesn't
  change the code or the palette.
- After you change the palette, the new colors come the next time your code
  editor asks for them, usually at your next edit.
- Neovim shows them from version 0.12.

## Opening a file in the tools window

In a file right in `instruments/`, `songs/` or `animations/`, `nekomata lsp`
offers the code action **Open in the tools window**. It opens the file in its
tab, in a new window even when one is already open. It opens the file as it's
saved, so save your changes first. Code editors list code actions in their
"quick fix" or "code actions" menu: **Ctrl+.** (**Cmd+.** on macOS) in VS Code
and Zed, and your own key for code actions in Neovim, often `<leader>ca`.

## Zed

Nekomata's plug-in for Zed starts `nekomata lsp` for you and adds the
[completion snippets](#completion-snippets).
[Its README](https://github.com/nekomata-engine/nekomata/blob/main/editors/zed/README.md)
says how to install it.

## VS Code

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

## Neovim

Nekomata's plug-in for Neovim 0.11 or newer starts `nekomata lsp` for you, adds
the [completion snippets](#completion-snippets), and has a command for each of
`dev`, `run`, `check`, `tools`, `export`, `refresh` and `init`, such as
`:NekomataDev`. They run in a terminal inside Neovim, on the project of the open
file. For a single-file game, use `:NekomataRun %` and `:NekomataCheck %`.
Its repository, [nekomata.nvim](https://github.com/nekomata-engine/nekomata.nvim),
says how to install it.

## Connecting another code editor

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

## Completion snippets

Nekomata's editor plug-ins offer short pieces of Lua as you type. Type `neko`
in a Lua file, pick one, and press Tab to go through its blanks. Each one runs
as it is inserted, and keeps working through
[live reload](live-reload.md).

| Type | To insert | Where |
|---|---|---|
| `nekoconfig`, `nekoinit`, `nekoupdate`, `nekodraw` | a [callback](game-loop.md) | the top level of `main.lua` |
| `nekomodule` | a module for one kind of object, with `new` and `update` | a new file |
| `nekotimer` | something that happens every 2 seconds ([timer](util.md)) | `_update` |
| `nekocooldown` | an action on a held button, with a [cooldown](util.md) | `_update` |
| `nekomachine` | a [state machine](util.md) with one state | the top level of a file |
| `nekostate` | one more state | the table of a state machine |
| `nekomenu` | a [pause menu item](saves-and-menu.md) | the top level of a file |
| `nekosave` | `neko.save` with one value from `State` | where there is something new to keep |
| `nekoload` | the saved value, or a default on the first run | `_init`, after `State` is set |
| `nekosfx` | a [synth](synth.md) sound effect | where it happens |
| `nekomusic` | a [music](sound-files.md) file on a loop | `_init` |
| `nekosong` | a synth [song](songs.md) on a loop | `_update` |

Your code editor offers them in every Lua file, in a Nekomata project or not,
which is why their names all start with `neko`. They come with the plug-in, not
with `nekomata lsp`: a code editor you
[connect by hand](#connecting-another-code-editor) doesn't have them. The plug-in
for [Zed](#zed) does, and so do the ones for [VS Code](#vs-code) and
[Neovim](#neovim), in Neovim through your snippet plug-in.

## Zed tasks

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
