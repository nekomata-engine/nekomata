# Nekomata for Neovim

This plug-in connects Neovim to
[Nekomata](https://github.com/nekomata-engine/nekomata), the 2D game engine for
Lua. In a Nekomata project it gives you:

- script errors marked on their line, when you save and while `nekomata dev`
  runs;
- completion of image, music and sample names, in your completion plug-in or with
  Ctrl+X Ctrl+O;
- the project's color beside each `gfx.COLOR_*`, from Neovim 0.12;
- a code action that opens an instrument, song or animation file in the tools
  window, with your key for code actions (often `<leader>ca`);
- [commands](#commands) for `nekomata dev`, `check`, `export` and more;
- [completion snippets](#completion-snippets).

It starts the engine's language server, `nekomata lsp`, for the first four.
[Code editors](https://github.com/nekomata-engine/nekomata/blob/main/manual/code-editors.md)
in the manual describes each one.

## Install

You need:

- Neovim 0.11.0 or newer.
- nekomata v4.1.0 or later, the first with the `nekomata lsp` command. To use one
  that isn't on your `PATH`, [set its path](#settings).

On Linux and macOS, a script sets it all up. It finds your config, shows you the one
file it adds there, connects LuaSnip or blink.cmp to the snippets, and tests the
result:

```bash
bash -c "$(curl -fsSL https://raw.githubusercontent.com/nekomata-engine/nekomata/main/scripts/setup_neovim.sh)"
```

Delete that file to undo it. Or do it by hand, with
[lazy.nvim](https://github.com/folke/lazy.nvim):

```lua
{ "nekomata-engine/nekomata.nvim", lazy = false }
```

With Neovim 0.12's own plug-in manager:

```lua
vim.pack.add({ "https://github.com/nekomata-engine/nekomata.nvim" })
```

To use the plug-in and the debug engine of a local copy of the engine's repository,
run `scripts/setup_neovim.sh` there. Or do it by hand, with lazy.nvim:

```lua
{ dir = "/full/path/to/nekomata/editors/neovim", lazy = false }
```

or without a plug-in manager, in your `init.lua` (lazy.nvim would drop this
line's folder):

```lua
vim.opt.rtp:prepend("/full/path/to/nekomata/editors/neovim")
```

There is no `setup` to call. To see it work, open a project's `main.lua`, write
`local x = nil + 1` in `_update` and save. The line is marked, and the mark goes
away when you delete the line and save again. If nothing happens, run
`:checkhealth nekomata`.

A check runs the game's code on every save, so open only projects whose code
you'd run, or [turn the check off](#settings).

## Add lua-language-server

Completion and docs for Nekomata's API come from
[lua-language-server](https://luals.github.io/#neovim-install), which you
install yourself. If your Neovim doesn't start it yet, add this to your
`init.lua`:

```lua
vim.lsp.config("lua_ls", {
  cmd = { "lua-language-server" },
  filetypes = { "lua" },
  root_markers = { ".luarc.json" },
})
vim.lsp.enable("lua_ls")
```

It reads the `.luarc.json` that `nekomata init` writes, and runs beside this
plug-in.

## Commands

| Command | What it does |
|---|---|
| `:NekomataDev` | runs the game with live reload |
| `:NekomataRun` | runs the game |
| `:NekomataCheck` | runs the game without a window and shows its first script error |
| `:NekomataTools` | opens the tools window |
| `:NekomataExport` | exports the game |
| `:NekomataRefresh` | updates the project's engine files |
| `:NekomataInit [folder]` | makes a project in the folder, or in the current one (`:pwd`) |

They run in a terminal below your code, on the project of the open file. In a
window that shows no file, that is the project of the current directory. The
engine reads the files from disk, so save first.

- **A single-file game**: `:NekomataRun %` and `:NekomataCheck %` take the open
  file.
- **Options** go after the command, as in a terminal:
  `:NekomataExport --target web`.
- The next command closes the terminals that have finished. To stop a game, close
  the game's own window. Closing its terminal's window leaves it running.

## Settings

Set them in your `init.lua`, before the plug-in loads (with lazy.nvim, above
`require("lazy").setup`), and restart Neovim after a change:

```lua
vim.g.nekomata = {
  path = "/full/path/to/nekomata",
  checkOnSave = false,
}
```

- `path`: the engine to use. Without it, the plug-in uses the `nekomata` on your
  `PATH`.
- `checkOnSave`: `false` turns the check on save off. It's on by default.

## Completion snippets

Type `neko` in a Lua file to insert a callback, a timer, a state machine, a song
and more.
[Completion snippets](https://github.com/nekomata-engine/nekomata/blob/main/manual/code-editors.md#completion-snippets)
in the manual lists them.

Neovim doesn't load snippet files by itself. Your snippet plug-in does, with one
of these in its setup:

- [LuaSnip](https://github.com/L3MON4D3/LuaSnip):

  ```lua
  require("luasnip.loaders.from_vscode").lazy_load()
  ```

  With lazy.nvim, also add `"nekomata-engine/nekomata.nvim"` to LuaSnip's
  `dependencies`, or LuaSnip can load first and miss them.

- [mini.snippets](https://github.com/nvim-mini/mini.snippets):

  ```lua
  local snippets = require("mini.snippets")
  snippets.setup({ snippets = { snippets.gen_loader.from_lang() } })
  ```

- [blink.cmp](https://github.com/saghen/blink.cmp), which needs this plug-in's
  folder. This is where lazy.nvim puts it; `vim.pack` uses
  `/site/pack/core/opt/nekomata.nvim` instead:

  ```lua
  require("blink.cmp").setup({
    sources = {
      providers = {
        snippets = {
          opts = {
            search_paths = {
              vim.fn.stdpath("config") .. "/snippets",
              vim.fn.stdpath("data") .. "/lazy/nekomata.nvim",
            },
          },
        },
      },
    },
  })
  ```

## Where the source is

In the engine's repository, in
[`editors/neovim`](https://github.com/nekomata-engine/nekomata/tree/main/editors/neovim).
The `nekomata.nvim` repository is a copy that a workflow fills, so open issues and
pull requests in [the engine's](https://github.com/nekomata-engine/nekomata).
