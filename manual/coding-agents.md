# Coding agents

Every project carries guidance for coding agents, so an agent that opens the
folder already knows the engine's API, the live reload rules and the project
files, and where in this manual to read more. Any agent that reads `AGENTS.md`
picks it up.

## The agent files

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

## Working mode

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

## How agents check their work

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
