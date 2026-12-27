# Nekomata for Zed

This plug-in helps you write [Nekomata](https://github.com/nekomata-engine/nekomata)
games in Zed:

- **Script errors** are marked in the code when you save, and while
  `nekomata dev` runs.
- **Names** of images, music and samples complete as you type them.
- **Images** show beside the completion list, and when you hover over their name.
- **Colors** show beside each `gfx.COLOR_*`, from your project's palette.
- **Instrument, song and animation files** open in the tools window, with a
  code action.
- **Completion snippets**: type `neko` in a Lua file to insert a callback, a
  timer, a state machine, a song and more.

It starts the engine's language server, `nekomata lsp`, beside
lua-language-server, which keeps giving you completion and docs for Nekomata's
API. [Nekomata in your code editor](../../NEKOMATA_MANUAL.md#nekomata-in-your-code-editor)
in the manual says how each of these works.

[Completion snippets](../../NEKOMATA_MANUAL.md#completion-snippets) in the manual
lists them. Tab goes to a snippet's next blank. When a completion list is open,
the first Tab picks from the list and the next one moves on.

## Install

You need:

- nekomata v4.1.0 or later, the first with the `nekomata lsp` command. To use one
  that isn't on your `PATH`, [set its path](#settings).
- Zed's **Lua** extension, which brings the Lua language and
  lua-language-server. Without it this plug-in never starts.

Then, in Zed:

1. Open the Extensions page (**zed: extensions** in the command palette) and
   install **Lua**.
2. On the same page, search for **Nekomata** and install it. If it isn't in the
   list, [install it from a folder](#install-from-a-folder).
3. Open your project's folder. If Zed asks whether you trust it, say yes: Zed
   starts no language server in a folder you haven't trusted. A check runs the
   game's code, so trust only projects whose code you'd run.

To see it work, write `local x = nil + 1` in `_update` and save. The line is
marked, and the mark goes away when you delete the line and save again.

### Install from a folder

For a version that isn't in Zed's list, such as one you're changing, you need a
checkout of [the repository](https://github.com/nekomata-engine/nekomata) and
Rust, installed with [rustup](https://rustup.rs), which Zed builds the plug-in
with. On the Extensions page, click **Install Dev Extension** and pick the
folder `editors/zed`. The first build takes a minute or more.

After you update that folder, click **Rebuild** beside Nekomata on the
Extensions page, then run **editor: restart language server** in a Lua file: Zed
stops the server for the rebuild and doesn't start it again.

## Commands

`nekomata dev`, `run`, `check`, `tools`, `export` and `refresh` run in Zed as
tasks. Add them to your project once, in its folder:

```sh
nekomata init --editor zed
```

Then pick one with **task: spawn** in the command palette. See
[Zed tasks](../../NEKOMATA_MANUAL.md#zed-tasks) in the manual.

Two things to know:

- They run in the folder that is open in Zed, not in the project of the open
  file. In a folder with several projects, open one project's own folder to use
  them.
- They use the `nekomata` on your `PATH`, not the plug-in's
  [`path`](#settings). If you set that, write the same path as each task's
  `command` in `.zed/tasks.json`, or the marks and the tasks come from two
  engines.

## Settings

In Zed's settings file (**zed: open settings file**), or a project's
`.zed/settings.json`:

```json
{
  "lsp": {
    "nekomata": {
      "settings": {
        "path": "/full/path/to/nekomata",
        "checkOnSave": false
      }
    }
  }
}
```

- `path`: the engine to use, as a full path (`~` doesn't work). Without it, the
  plug-in uses the `nekomata` on your `PATH`. The [tasks](#commands) don't read
  it. After you change it, run **editor: restart language server**.
- `checkOnSave`: `false` turns the check on save off. It's on by default, and a
  change works right away.

## When it doesn't work

- **"Failed to run nekomata" in the status bar**: click it to see why. The
  engine is missing, or too old to have `nekomata lsp`. Zed shows this in every
  Lua project, Nekomata or not, until you install the engine or remove the
  plug-in. After you install it, restart Zed.
- **No marks at all**: if your settings list `language_servers` for Lua, add
  `"nekomata"` or `"..."` to the list.
- **No marks in one project**: the check on save needs a project made with
  `nekomata init`. Single-file games and LÖVE projects are left alone.
