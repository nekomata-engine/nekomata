# 42. Editor plug-ins are thin clients of the CLI

Date: 2026-12-26

## Status

Accepted. Built so far: all of the language server's features below, the
completion snippets, and the plug-ins for Zed, VS Code and Neovim.

## Context

`nekomata init` gives a project API completion and hover docs through
`meta/nekomata.lua` and `.luarc.json`, in any code editor that runs
lua-language-server. Running the CLI, completion snippets and script errors
marked in the code are still missing. So are the features that need to know the
project: its palette's colors, its asset names, and which file belongs to which
tools window tab.

VS Code, Zed and Neovim come first. They don't offer the same things. A VS Code
or Neovim plug-in can add commands and mark errors itself. Zed takes its error
marks from language servers only, and we found no way for a Zed extension to add
commands.

## Decision

**The logic lives in the `nekomata` CLI**, and an editor plug-in only connects a
code editor to it. What the code editor shows while the developer works comes
from **a language server, `nekomata lsp`**, that runs beside
lua-language-server and never repeats what that one does.

**The language server** gives:

- the error `check` finds, marked on its line. It checks on each save of a
  project's Lua file, and a setting turns that off;
- the errors of any `nekomata dev` running on the project, however it was
  started;
- completion of the project's image, music and sample names. A `require` of an
  instrument file is left to lua-language-server, which already completes it;
- the picture of an image beside its listed name, and on hover over a written
  one (#542);
- a swatch of the project's own color beside each `gfx.COLOR_*`;
- opening an instrument, song or animation file in its tools window tab. This
  starts a new tools window, even when one is open.

**The plug-ins** add commands for `init`, `dev`, `run`, `check`, `tools`,
`export` and `refresh`, and about 15 completion snippets. In VS Code nothing
runs on save in an untrusted folder, because a check executes the game's code.

**In Zed, the commands are tasks.** `nekomata init --editor zed` writes
`.zed/tasks.json` when asked, and never overwrites one.

**The snippets cover nekomata patterns only**, from one source file shared by
the three plug-ins. Their names start with `neko`, because they are offered in
every Lua file, nekomata project or not. The source is
`editors/snippets/lua.json`. A plug-in that is installed straight from its
folder, as Zed's is, has its copy committed, and a test fails when it differs.
The VS Code one gets its copy when it's packaged.

**A project is the nearest folder above the open file with both `main.lua` and
`meta/nekomata.lua`.** LÖVE projects have a `main.lua` too. A single-file game
can be run and checked by command, never on save.

**A plug-in uses the `nekomata` on the PATH, or the one its setting names.** It
never downloads the engine. When the engine is missing or too old, it says so
and links to the install instructions.

**The source is in this repository, under `editors/`.** A workflow copies the
Neovim plug-in to a `nekomata.nvim` repository, because Neovim's plug-in
managers install whole repositories. Each plug-in has its own version number.

## Considered options

- **Machine-readable output from `check`, shown by each plug-in**: the first
  plan, and enough for error marks alone. Colors, completion and `dev`'s errors
  would each be written once per code editor, and Zed would get none of them.
- **Logic in each plug-in**, reading the CLI's text output: needs no engine
  change, but every feature is written three times and breaks when a message is
  reworded.
- **One repository per plug-in**: the usual layout, but an API change would
  need several pull requests, and CI couldn't check the snippets against the
  engine they are for.
- **`init` always writing Zed's tasks**: no option to learn, but every project
  gets a folder that only Zed users need.

## Consequences

- The plug-ins need the engine release that adds `nekomata lsp`. Later features
  of the language server reach them through an engine update.
- `check` stops at the first error, so it marks one error at a time.
- A single-file project gets no check on save.
- Checks take turns, whichever process starts them: they share one save, and
  Neovim starts a server per project. A file lock beside that save does it, so
  a `nekomata check` in a terminal waits too. So a check has to end by itself,
  also after its server was killed: a Lua error stops a phase that runs past
  10 s, and a thread ends the process when the game is stuck where no error
  reaches it, inside one call of a C function.
- The server reads `palette/edits.lua` for the swatches and the pictures, also in
  a folder the developer hasn't trusted. That is Lua code, so it runs with no
  function to call, and with a limit on its work and memory.
- A `nekomata dev` leaves its script error in a file in the user's cache
  folder, and holds a lock on another one beside it while it runs. The language
  server reads these files a few times a second. A game that was killed leaves
  its file, but the system frees the lock. The two are apart because Windows
  lets nobody read a locked file. The server and the game can be different
  engine versions (`nekomata-jit`, a server started before an update), so the
  format can grow but not change.
- A Zed extension can't stay out of a folder: with no engine installed, Zed shows
  the plug-in's error in LÖVE projects too.
- In Zed the engine's path is a setting of ours, `lsp.nekomata.settings.path`.
  Zed starts its own `binary.path` without asking the plug-in, so nothing would
  say that the engine is too old.
- Zed's tasks know neither the open file's project nor that setting. They run
  in the folder that is open in Zed, so with several projects in one folder the
  developer opens the project's own, and they use the `nekomata` on the PATH.
  `.zed/tasks.json` can be edited to name another one.
- In Neovim the settings are one table, `vim.g.nekomata`, with the same names as
  in Zed (`path`, `checkOnSave`). The commands need the path too, and Neovim
  skips a server whose command is missing without a word, so the plug-in looks
  for the engine itself.
- The `nekomata.nvim` repository keeps its history, unlike the website's:
  plug-in managers update the copy they have. The plug-in's version is in its
  `package.json`, and the workflow tags it.
- Without lua-language-server, nothing completes a `require` of an instrument
  file.
- The VS Code and Neovim plug-ins find the open file's project themselves, by
  the same rule as the server: their commands need the folder. In VS Code the
  plug-in also starts no server and shows no message before a project's file is
  open.
- A plug-in asks for pictures with an initialization option, `pictures`. A code
  editor that can't draw one shows its data as text, and nothing it tells the
  server about itself says which kind it is. The VS Code and Zed plug-ins ask,
  Neovim's doesn't, and then the server offers no hover at all.
- VS Code cuts long Markdown, so a picture is made smaller until it fits.
- The server decodes a project's PNG files, also in a folder the developer
  hasn't trusted. It reads their size first and leaves out the largest.
- Color swatches need a code editor that shows colors from a language server,
  which Neovim does from 0.12.
- The VS Code plug-in brings the Lua language server extension with it, as one
  the developer can remove. The others document how to add it.
- Nothing is published before the three plug-ins have been tried from local
  files.
