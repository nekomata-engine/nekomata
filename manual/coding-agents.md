# Coding agents

A coding agent can explain the engine to you, review your code, or write it. Every
project carries guidance for them. An agent that opens the folder already knows the
engine's API, the live reload rules and the project files, and where in this manual to
read more.

1. Make the project with `nekomata init`. In a project from before, run
   `nekomata refresh`.
2. Open the project's folder with your agent. Any agent that reads `AGENTS.md` finds
   the guidance.
3. In the first session it asks how it should help: [coach or code](#working-mode).
4. Write what your game is in `AGENTS.md`, so that the agent knows it in every session.

## Working mode

A `Mode:` line in `AGENTS.md` sets how agents help:

- `Mode: coach`: the agent lays out the approach in steps, names the engine functions
  to use and the parts of the manual to read, and leaves your files for you to change.
  Its snippets stay at a few lines. When you ask for a review of your code, it points
  at bugs by line. This mode suits learning: you write every line of the game yourself,
  with someone to ask.
- `Mode: code`: the agent writes and edits the game's code.

A new project has no `Mode:` line, so the first session asks which you want and writes
your answer into `AGENTS.md`. You can ask for the other mode for one task, as in "just
hints for this one". Say "from now on…" and the agent changes the line. You can also
edit it yourself.

## The agent files

`nekomata init` writes three files, and `nekomata refresh` creates any that are missing:

- `NEKOMATA_AGENTS.md` is the engine's guidance for your engine version. `refresh`
  rewrites it, so don't edit it.
- `AGENTS.md` is yours. It holds notes on your game (what it is, its scenes and
  modules, its art direction, the conventions it keeps) and its `Mode:` line. It sends
  agents to `NEKOMATA_AGENTS.md` first. Nekomata never rewrites it.
- `CLAUDE.md` holds one line, `@AGENTS.md`, so that Claude Code reads the same notes.

If the project already had an `AGENTS.md` or a `CLAUDE.md`, `init` and `refresh` leave
it alone. When it doesn't lead to `NEKOMATA_AGENTS.md`, they print the line to add:
`Read NEKOMATA_AGENTS.md first.` in `AGENTS.md`, or `@AGENTS.md` in `CLAUDE.md`.

## How agents check their work

- After each change, the agent runs
  [`nekomata check`](project-layout.md#checking-for-script-errors). It shows that the
  game runs, not that it plays right.
- To reach code behind a button press, the agent runs `nekomata dev` and sends keys
  through the operating system: `xdotool` on X11, `ydotool` on Wayland, `osascript` on
  macOS, `SendKeys` from PowerShell on Windows. The keys go to the window in front, and
  a game that isn't in front pauses (`pause_on_focus_lost` in
  [`_config`](game-loop.md#_config)). So the game's window has to be in front.
- While you play, the agent reads what `nekomata dev` prints in the terminal: reloads,
  `print` lines and Lua errors.
- With `lua-language-server` installed, it checks the project against
  `meta/nekomata.lua`.
