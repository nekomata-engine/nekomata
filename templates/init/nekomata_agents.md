# Working on a Nekomata game

This project is a game for Nekomata, a 2D pixel-art engine scripted in Lua 5.5.
`nekomata refresh` rewrites this file for the installed engine version; this
game's own notes live in `AGENTS.md`.

## Working mode

The developer picks how you help, recorded in `AGENTS.md` as a line starting
with `Mode:` (mentions inside comments don't count):

- `Mode: code`: you write and edit the game's code.
- `Mode: coach`: you coach. Lay out the approach in steps, name the engine
  functions with their signatures from `meta/nekomata.lua`, give the manual's
  chapters to read, and end on the developer's next step. Snippets stay at a
  few lines showing one call or pattern. Read files freely; leave the project's
  files for the developer to change. Reviewing their code, point at bugs and
  rule breaks by line.

When `AGENTS.md` has no `Mode:` line, your first reply asks which mode they
want, coach or code, before anything else. Then write their answer into
`AGENTS.md` as that line (in coach mode too: it is the one edit coaching
makes), say you did, and carry on with their request in that mode.

A request for the other mode ("write this one", "just hints for this") holds
for that task only. "From now on…" rewrites the `Mode:` line; confirm the change.

## Looking things up

- **Signatures**: `meta/nekomata.lua` is the typed index of every engine table
  (`gfx`, `input`, `synth`, `song`, `music`, `effect`, `net`, `neko`,
  `util`, `anim`). Search it by name. A `.wav` under `sfx/` plays through an
  instrument with a sample part (`synth.sfx({ sample = "jump", freq = 261.63 })`).
- **Behaviour**: the manual, a folder of chapters. Open its contents page,
  `NEKOMATA_MANUAL.md`: one line says what each chapter is about. Then read the
  one chapter you need, whole. `manual/cheatsheet.md` lists every function,
  constant and option of the API: search it by name.

## Callbacks and live reload

The engine calls globals the game defines: `_config()` once before the window
opens (returns the config table), `_init()` at start and on reset (F5),
`_update(dt)` then `_draw(dt)` every frame. See `manual/game-loop.md`.

`nekomata dev` re-runs every file on save and keeps the game running, so:

- Mutable state lives in `State`, a global set up in `_init`. That covers caches
  and counters inside modules too: a module-level `local` re-binds on every save.
- A file's top level only declares: locals, functions, `require`s, data reads.
  Actions (playing a sound or song, setting a shader) go in `_init` or a callback.
- A field added to `State` mid-session is set up where it's used
  (`State.x = State.x or 0`), since `_init` runs again only on reset.
- `State` holds keys (a scene name), and code looks the function up by key: a
  function stored in `State` keeps its old code across reloads.

The full rules: `manual/live-reload.md`.

## Lua style

Two-space indent, `snake_case` for locals, functions and fields,
`SCREAMING_SNAKE_CASE` for file-scope constants, `Capitalized` for cross-frame
globals (`State`, `Player = require("player")`) and for module and class tables,
local or global (`local Enemy = {}` … `return Enemy`). Everything else is
`local`: lua-language-server's `lowercase-global` lint flags a lowercase global
as a missing `local`.

## Engine constraints

- The game draws at a fixed logical resolution, 320×180 unless `_config` sets
  `game_width` / `game_height`, and the window scales it. Lay out with
  `neko.GAME_W` / `neko.GAME_H`. See `manual/game-loop.md`,
  `## Window sizing and scaling`.
- Sprites are `neko.SPRITE_SIZE` cells of `sprites.png` (16 px unless `_config`
  sets `sprite_size`), drawn by index with `gfx.spr`.
- Colours are palette entries, the `gfx.COLOR_*` constants: the Pico-8 palette,
  or a `palette.png` at the project root. See
  `manual/palettes.md`, ``## Custom palettes (`palette.png`)``.
- Hitstop, screen shake, flash and slow-mo are `effect.*` calls. See
  `manual/effects.md`.
- Pico-8 habits translate through `manual/from-pico-8.md`.
- Feel, pacing and art direction are this game's choices, recorded in `AGENTS.md`.

## Project files

Layout and asset folders: `manual/project-layout.md`. Commands
(`nekomata --help` has them all): `dev` runs with live reload, `run` without,
`check` runs the game without a window and fails on its first error,
`refresh` updates the engine's files after an engine update, `migrate` brings
older project files up to date, `export` packages the game.

Files the tools window writes (`instruments/`, `songs/`, `animations/`,
`sends.lua`) are plain Lua, editable by hand: read their editor's
chapter first (`manual/instrument-editor.md`, `manual/song-editor.md`,
`manual/art-editors.md`; `sends.lua` is in `manual/reverb-delay-pan.md`,
`## Sends settings`), and edit them while the tools window is closed, since it
saves its own copy. `nekomata bounce` renders an instrument to `sfx/<name>.wav`
to check it, and `nekomata bounce --song <name>` a song to `bounces/<name>/`.

## Checking your work

- Run `nekomata check` after each change. It runs `_config`, `_init` and 60
  frames of `_update` and `_draw` without a window, then exits 1 and prints
  the error if any of it fails (`--frames N` runs longer). It presses no
  buttons and draws nothing, so it shows the game runs, not that it plays
  right: code behind a button press or a later level isn't reached.
- To reach code behind input, run `nekomata dev` in the background and send
  keys through the operating system (`xdotool` on X11, `ydotool` on Wayland,
  `osascript` on macOS, `SendKeys` from PowerShell on Windows). The keys are
  the game's bindings: `input.mapping_for(input.BTN1)` names one. Keys reach
  only the focused window, and an unfocused game stops calling `_update`
  unless `_config` sets `pause_on_focus_lost = false`, so focus the game
  window first.
- While the developer plays, run `nekomata dev` in the background and read its
  terminal output: reloads, `print` lines and Lua errors all land there. A save
  that doesn't compile is skipped and its error printed, so a clean reload line
  is the signal the edit took. `print(neko.dump(t))` prints a table.
- With `lua-language-server` installed,
  `lua-language-server --check=. --checklevel=Information` lints the project
  against `meta/nekomata.lua` (`lowercase-global` reports at Information).
- On GitHub, Nekomata has a workflow that runs these checks on each pull
  request: `manual/github.md`, `## Checking a game on GitHub`. Add it with
  `nekomata init --github` rather than writing one; it changes no file that is
  already there.

## Publishing

`nekomata export` makes the builds players download: `manual/export.md`,
and `manual/android.md` for Android.

Nekomata's website has a page of games people play in the browser. It plays one
commit of the game's public repository, on one engine version, until a new one is
asked for.

**Updating a game that follows its releases** (`"follow_releases": true` in its
`item.json`, in the folder of
<https://github.com/nekomata-engine/nekomata/tree/main/site/community/games> named
after it): publish a release in its GitHub repository. An issue asks for it within
about an hour. When the engine version the game is tested on has changed, the
release's notes need a line `Nekomata version: 4.3.0` before it's published.

**Adding a game, or updating one that doesn't follow its releases**:

1. Tag the release in the game's repository and push the tag. Nekomata has a
   workflow that does it when a new version number is merged, which
   `nekomata init --github` adds: `manual/github.md`,
   `## Releasing a game on GitHub`.
2. The developer opens an issue with
   [the form](https://github.com/nekomata-engine/nekomata/issues/new?template=community_game.yml).
   `nekomata share` prints a link to it with the name, repository, folder, tag and
   engine version filled in. Give them the other answers, ready to paste; for an
   update only what changed. The Rights box is theirs to tick, and so is "Later
   versions", which makes the game follow its releases.
3. A comment on the issue says what to fix, or that the check passed. To fix
   something, edit the same issue: it is checked again.
4. Nekomata's maintainer reads the code, plays the game and accepts it. The issue
   closes when the version is on the site.

What a game needs to be accepted (size, `game_id`, cover):
<https://github.com/nekomata-engine/nekomata/blob/main/site/community/README.md#games>.
