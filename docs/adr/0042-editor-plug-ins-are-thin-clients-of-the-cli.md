# 42. Editor plug-ins are thin clients of the CLI

Date: 2026-12-26

## Status

Accepted. Not built yet.

## Context

`nekomata init` gives a project API completion and hover docs through
`meta/nekomata.lua` and `.luarc.json`, in any code editor that runs
lua-language-server. Running the CLI, completion snippets and script errors
marked in the code are still missing.

VS Code, Zed and Neovim come first. They don't offer the same things. A VS Code
or Neovim plug-in can add commands and mark errors. Zed takes its error marks
from language servers only, and we found no way for a Zed extension to add
commands.

## Decision

**The logic lives in the `nekomata` CLI.** An editor plug-in calls it and shows
the result. `nekomata check` gets a machine-readable output for this.

**The first version** has commands for `init`, `dev`, `run`, `check`, `tools`,
`export` and `refresh`, about 15 completion snippets, and the error `check`
finds marked on its line. In VS Code and Neovim, `check` runs on each save of a
project's Lua file, and a setting turns that off. In VS Code it doesn't run on
save in an untrusted folder, because a check executes the game's code.

**In Zed, the commands are tasks.** `nekomata init --editor zed` writes
`.zed/tasks.json` when asked, and never overwrites one. A check's error shows in
the terminal.

**The snippets cover nekomata patterns only**, from one source file shared by
the three plug-ins. Their names start with `neko`, because they are offered in
every Lua file, nekomata project or not.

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

- **Logic in each plug-in**, reading the CLI's text output: needs no engine
  change, but every feature is written three times and breaks when a message is
  reworded.
- **A nekomata language server**: would mark errors in Zed too. It is much more
  work, and would run beside lua-language-server. The machine-readable output
  is a first step towards it.
- **One repository per plug-in**: the usual layout, but an API change would
  need several pull requests, and CI couldn't check the snippets against the
  engine they are for.
- **`init` always writing Zed's tasks**: no option to learn, but every project
  gets a folder that only Zed users need.

## Consequences

- Error marks need the engine release that adds the machine-readable output.
- `check` stops at the first error, so one error is marked at a time.
- Zed has no error marks until there is a language server.
- A single-file project gets no check on save.
- The VS Code plug-in brings the Lua language server extension with it, as one
  the developer can remove. The others document how to add it.
- Nothing is published before the three plug-ins have been tried from local
  files.
