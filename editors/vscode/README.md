# Nekomata for VS Code

This plug-in helps you write [Nekomata](https://github.com/nekomata-engine/nekomata)
games in VS Code:

- **Script errors** are marked in the code when you save, and while
  `nekomata dev` runs.
- **Names** of images, music and samples complete as you type them.
- **Images** show when you hover over their name, and beside the completion list:
  press **Ctrl+Space** once while the list is open, and VS Code keeps showing
  them there.
- **Colors** show beside each `gfx.COLOR_*`, from your project's palette.
- **Instrument, song and animation files** open in the tools window: press
  **Ctrl+.** (**Cmd+.** on macOS) in one.
- **Commands** start `nekomata dev`, `check`, `export` and the others.
- **Completion snippets**: type `neko` in a Lua file to insert a callback, a
  timer, a state machine, a song and more.

It starts the engine's language server, `nekomata lsp`.
[Nekomata in your code editor](https://github.com/nekomata-engine/nekomata/blob/main/NEKOMATA_MANUAL.md#nekomata-in-your-code-editor)
in the manual says how each of these works.

Completion and docs for Nekomata's API come from the **Lua** extension
(`sumneko.lua`), which VS Code installs along with this one. You can remove it,
and the rest keeps working.

## Install

You need nekomata v4.1.0 or later, the first with the `nekomata lsp` command. To use
one that isn't on your `PATH`, [set its path](#settings).

1. In VS Code, open the Extensions panel (**Ctrl+Shift+X**, **Cmd+Shift+X** on
   macOS), search for **Nekomata** and install it. It's in the
   [VS Code Marketplace](https://marketplace.visualstudio.com/items?itemName=nekomata-engine.nekomata),
   and on [Open VSX](https://open-vsx.org/extension/nekomata-engine/nekomata)
   for VSCodium and other code editors built on VS Code.
2. Open your project's folder. If VS Code asks whether you trust it, say yes if
   it's a project whose code you'd run.

To see it work, write `local x = nil + 1` in `_update` and save. The line is
marked, and the mark goes away when you delete the line and save again.

### Install from a file

For a version that isn't in the Marketplace, such as one you're changing, get
its `.vsix` file. In a checkout of
[the repository](https://github.com/nekomata-engine/nekomata), with
[Node.js](https://nodejs.org) 22 or newer:

```sh
cd editors/vscode
npm ci
npm run package
```

That writes `nekomata-<version>.vsix` in the same folder. GitHub also keeps the
file each CI run builds: open a run of the **CI** workflow and download
`nekomata-vscode` under **Artifacts**.

Then run **Extensions: Install from VSIX...** in VS Code's command palette and
pick the file.

## Commands

Open the command palette (**Ctrl+Shift+P**, **Cmd+Shift+P** on macOS) and type
`Nekomata`:

| Command | What it does |
|---|---|
| **Dev** | runs the game with live reload |
| **Run** | runs the game |
| **Check** | runs the game for a moment without a window, and reports the first script error |
| **Tools** | opens the tools window |
| **Export** | packages the game in the project's `export/` |
| **Refresh** | updates the files `init` wrote to your engine's version; it asks in the terminal before it overwrites one |
| **Init** | asks for a folder and creates a project there |
| **Run Open File**, **Check Open File** | take the Lua file you are editing as a single-file game |

They run in VS Code's terminal, on the open file's project: the nearest folder
above it with `main.lua` and `meta/nekomata.lua`. When the open file isn't in
one, they use the project you opened as a folder. They also work with only a file
open, and no folder; the game then runs in your home folder, which matters only
if it opens files with Lua's own `io` functions. VS Code saves your files
first, unless you changed its `task.saveBeforeRun` setting.

With several projects in one folder, the commands and marks work, but the Lua
extension reads only the settings (`.luarc.json`) of the folder you opened. It
then marks Nekomata's names as undefined. Open the project's own folder to avoid
that.

## Folders you don't trust

A check runs the game's code. In a folder you haven't
[trusted](https://code.visualstudio.com/docs/editing/workspaces/workspace-trust),
saving a file doesn't start one, a command asks for your trust first, and the
folder's own `nekomata.path` is ignored. Trusting the folder turns all of it on.

## Settings

- `nekomata.path`: the engine to use, as a full path (`~` doesn't work). When
  it's empty, the plug-in uses the `nekomata` on your `PATH`. In a window
  connected to WSL or another computer, set it in the **Remote** tab.
- `nekomata.checkOnSave`: turn it off to stop the check on save. It's on by
  default.

A change to either works right away.

## When it doesn't work

- **"The nekomata engine isn't on your PATH"** or **"is too old"**: install the
  engine from the
  [install instructions](https://github.com/nekomata-engine/nekomata#install).
  Then restart VS Code, or it won't see the new `PATH`.
- **No marks in one project**: the check on save needs a project made with
  `nekomata init`. Single-file games and LÖVE projects are left alone.
