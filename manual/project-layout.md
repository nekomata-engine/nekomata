# Project layout

A Nekomata game is a folder with a `main.lua` in it, or a single `.lua` file. The
folder holds your code, your art and sounds, and the files that Nekomata's tools
write. Only `main.lua` is required. A project could look like this:

```
my_game/
  main.lua           -- required: your game's entry point
  enemies.lua        -- optional: require "enemies"
  scenes/
    main_menu.lua    -- optional: require "scenes.main_menu" - source code can be in folders
  sprites.png        -- optional: 16×16 sprite sheet (PNG with alpha)
  sprites/
    edits.lua        -- optional: the sheet editor's cell edits (see Art editors)
  palette.png        -- optional: custom palette (1px tall, one color per pixel)
  palette/
    edits.lua        -- optional: palette edits, recoloring the art (see Palettes)
  images/            -- optional: .png images of any size, file stems become image names
    title.png
  font.png           -- optional: custom font (bake with `nekomata font bake`)
  shaders/           -- optional: post-process GLSL shaders (advanced; see Shaders)
    crt.fs           -- desktop GLSL 330
    crt_es.fs        -- web + Android + Linux ARM GLSL ES 100
  animations/        -- optional: sprite animations (see Animation)
  instruments/       -- optional: the synth's instruments (see Synth)
  songs/             -- optional: the synth's songs (see Songs)
  words/             -- optional: words the synth can say (see Speech and DX7 voices)
  sends.lua          -- optional: the synth's reverb and delay settings (see Reverb, delay and pan)
  sends/
    cave.lua         -- optional: another space for them, synth.space("cave")
  sfx/               -- optional: .wav files, file stems become sample names (see Samples)
    jump.wav
    coin.wav
  music/             -- optional: .ogg/.mp3/.wav/.flac, file stems become track names
    overworld.ogg
    boss.ogg
  data/
    level.json       -- optional: JSON data, loadable with neko.read_json("level.json")
    dialog.txt       -- optional: text data, loadable with neko.read_text("dialog.txt")
  shell.html         -- optional: your own page for the web export (see Export)
  meta/
    nekomata.lua     -- written by init, updated by refresh: API type stubs
  .luarc.json        -- written by init, updated by refresh: Lua LSP settings
  NEKOMATA_MANUAL.md -- written by init, updated by refresh: the contents page of this manual
  manual/            -- written by init, updated by refresh: its chapters
  NEKOMATA_AGENTS.md -- written by init, updated by refresh: guidance for coding agents
  AGENTS.md          -- written by init, then yours: your notes for agents (see Coding agents)
  CLAUDE.md          -- written by init, then yours: points Claude Code at AGENTS.md
  .gitignore         -- written by init, then yours
  .zed/
    tasks.json       -- written by init --editor zed, then yours: nekomata's commands as Zed tasks
  .github/
    workflows/
      check.yml      -- written by init --github, then yours: checks and releases the game on GitHub
  .nekomata-version  -- written by init --github, then yours: the version GitHub checks the game on
```

`init` also creates `sfx/`, `music/`, `data/` and `images/`, empty.

## Several Lua files

Any other `.lua` file in the project is loaded with Lua's own `require`.
`require "name"` loads `name.lua` in the project's folder, or `name/init.lua` when
there is no such file. Dots are folders: `require "world.tiles"` loads
`world/tiles.lua`. This works the same in an exported game, with no setting.

## Commands

Every command works on the current folder unless you give it a path, such as
`nekomata dev path/to/my_game`. `nekomata --help` lists them all, and
`nekomata dev --help` the options of one.

| Command | What it does |
| --- | --- |
| `nekomata init` | Creates a project. See [below](#creating-a-project). |
| `nekomata dev` | Runs the game with [live reload](live-reload.md). |
| `nekomata run` | Runs the game without live reload. |
| `nekomata check` | Runs the game without a window, to find errors. See [below](#checking-for-script-errors). |
| `nekomata tools` | Opens the [tools window](tools.md): the editors for instruments, songs, palette, sprites and animations, and the save inspector. An instrument, song or animation file opens right away, as in `nekomata tools path/to/my_game/songs/boss.lua`. |
| `nekomata bounce` | Turns instruments into WAV files: `instruments/<name>.lua` becomes `sfx/<name>.wav`. See [Bouncing instruments](instrument-editor.md#bouncing-instruments). With `--song <name>` it turns a song into WAV files in `bounces/<name>/`. See [Bouncing songs](song-editor.md#bouncing-songs). |
| `nekomata export` | Packages the game for players: a zip for each desktop platform and the web, an Android APK, and a portable `.neko` bundle. See [Export](export.md). |
| `nekomata share` | Prints a link to the form that puts a game on nekomata's website. See [Nekomata's website](export.md#nekomatas-website). |
| `nekomata update` | Fetches the latest Nekomata. See [Updating Nekomata](getting-started.md#updating-nekomata). |
| `nekomata refresh` | Updates the engine's files in a project, such as this manual. See [Updating Nekomata](getting-started.md#updating-nekomata). |
| `nekomata migrate` | Brings the files of an old project up to date. See [Migrating old projects](migrating.md). |
| `nekomata templates` | Lists or clears the files `export` downloaded, or adds a web build of your own. See [Cross-platform templates](export.md#cross-platform-templates). |
| `nekomata font bake` | Turns a TTF or OTF font into a `font.png`. See [Fonts](fonts.md). |
| `nekomata dx7`, `nekomata word` | Turn a DX7 voice or a recorded word into Lua for the synth. See [Speech and DX7 voices](speech-and-dx7.md). |
| `nekomata lsp` | For your code editor to run, not you. See [Code editors](code-editors.md). |

`nekomata` with no command, as when you double-click it or start it from a
`.desktop` file, opens a small window. Drop a project folder or a `.lua` file onto
it to run that game, as `nekomata run` does.

`--fullscreen` starts `nekomata dev`, `nekomata run` or an exported game
(`./my_game --fullscreen`) in fullscreen. It counts for that run only: the player's
saved setting stays as it was. This is useful for launchers.

## Creating a project

`nekomata init path/to/new_game` creates the folder and writes the files marked
"written by init" above. `main.lua` has `_init`, `_update` and `_draw` functions to
fill in.

Run it again in an existing project to add the files it lacks. It never overwrites
a file.

- `--editor zed` also adds nekomata's commands to the Zed code editor. See
  [Zed tasks](code-editors.md#zed-tasks).
- `--github` adds the workflow that checks and releases your game on GitHub. See
  [Checking a game on GitHub](github.md#checking-a-game-on-github).

## Checking for script errors

`nekomata check` runs the game without a window. It calls `_config` and `_init`, then
`_update` and `_draw` for 60 frames of 1/60 s each (`--frames N` for another number).
On the first script error it prints the error as `nekomata dev` does, with the frame
it happened in, and exits with a non-zero code. It takes a `.neko` bundle too.

A clean check means that the game runs, not that it plays right:

- No button is pressed.
- Nothing is drawn, and `gfx.get_px` and `gfx.get_spr_px` return nil.

It runs the game as `nekomata dev` does (`neko.IS_DEV` is true), but on a save of its
own that starts empty, so it never touches your saved game. All checks share that
save, so a check waits for one that already runs.

A check fails as a hang when one step takes over 10 seconds: loading the game,
`_config`, `_init`, or any one `_update` or `_draw`. That includes being stuck inside
one call, such as `os.execute`.

### The report

`--report FILE` also writes the result to `FILE` as JSON, for a program that marks
errors in your code.

- `status` is `"ok"`, `"script_error"` or `"not_run"` (there was no game to check).
- A script error has a `phase`: `"load"`, `"_config"`, `"_init"`, `"_update"` or
  `"_draw"`.
- It has a `message`, and the full path of the `file` and the `line` it happened on.
  `file` and `line` are `null` when it has none, as for a hang.

A check that is killed writes no file.
