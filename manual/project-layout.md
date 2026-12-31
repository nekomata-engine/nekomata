# Project layout

An Nekomata game is either a single `.lua` file or a directory with a `main.lua` in
it. Additional `.lua` files anywhere under the project root can be loaded with
stock Lua's `require`. Optional assets live alongside the source code. Here's
what a folder structure could look like for a multi-file project:

```
my_game/
  main.lua           -- required: your game's entry point
  .luarc.json        -- written by init, updated by refresh: Lua LSP settings
  .gitignore         -- written by init
  .zed/
    tasks.json       -- written by init --editor zed, then yours: nekomata's commands as Zed tasks
  .github/
    workflows/
      check.yml      -- written by init --github, then yours: checks and releases the game on GitHub
  .nekomata-version  -- written by init --github, then yours: the version GitHub checks the game on
  meta/
    nekomata.lua     -- written by init, updated by refresh: API type stubs
  NEKOMATA_MANUAL.md -- written by init, updated by refresh: the contents page of this manual
  manual/            -- written by init, updated by refresh: its chapters
  NEKOMATA_AGENTS.md -- written by init, updated by refresh: guidance for coding agents
  AGENTS.md          -- written by init, then yours: your notes for agents (see Working with Coding Agents)
  CLAUDE.md          -- written by init, then yours: points Claude Code at AGENTS.md
  sprites.png        -- optional: 16×16 sprite sheet (PNG with alpha)
  sprites/
    edits.lua        -- optional: the sheet editor's cell edits (see Sheet editor)
  palette.png        -- optional: custom palette (1px tall, one color per pixel)
  palette/
    edits.lua        -- optional: palette edits, recoloring the art (see Palette edits)
  font.png           -- optional: custom font (bake with `nekomata font bake`)
  sends.lua          -- optional: the synth's reverb and delay settings (see Sends settings)
  sends/
    cave.lua         -- optional: another space for them, synth.space("cave") (see Spaces)
  enemies.lua        -- optional: require "enemies"
  data/
    level.json       -- optional: JSON data, loadable with `neko.read_json("level.json")
    dialog.txt       -- optional: text data, loadable with `neko.read_text("dialog.txt")
  scenes/
    main_menu.lua    -- optional: require "scenes.main_menu" - source code can be in folders
  images/            -- optional: .png images of any size, file stems become image names
    title.png
  sfx/               -- optional: .wav files, file stems become sample names (see Samples)
    jump.wav
    coin.wav
  music/             -- optional: .ogg/.mp3/.wav/.flac, file stems become track names
    overworld.ogg
    boss.ogg
  shaders/           -- optional: post-process GLSL shaders (advanced; see Shaders)
    crt.fs           -- desktop GLSL 330
    crt_es.fs        -- web + Android + Linux ARM GLSL ES 100
```

`require "name"` resolves to `name.lua` in the project root, falling back to
`name/init.lua` if that misses. Dotted names (`require "world.tiles"`) become
slash-separated paths. The same lookup works inside a fused / exported build, so
multi-file projects ship as a single binary or `.neko` with no extra config.

Run with:

- `nekomata init path/to/new_game` bootstraps a project: `main.lua` (with
  `_init` / `_update` / `_draw` stubs), `.luarc.json` and `meta/nekomata.lua`
  (the API type stubs) for Lua LSP support, `.gitignore`, `NEKOMATA_MANUAL.md`
  and `manual/` (a copy of these docs), guidance for coding agents (see
  [Working with Coding Agents](coding-agents.md)), and empty `sfx/`,
  `music/`, `data/`, `images/` folders.
  Run it again in an existing project to add the files it lacks; it never
  overwrites one. `--editor zed` also adds nekomata's commands to the Zed code
  editor (see [Zed tasks](code-editors.md#zed-tasks)), and `--github` adds the workflow that
  checks and releases your game on GitHub (see
  [Checking a game on GitHub](github.md#checking-a-game-on-github)).
- `nekomata dev path/to/my_game` for live-reload development (script, sprites,
  images and sfx reload on save; [Reset](live-reload.md#reset) re-runs `_init`).
- `nekomata run path/to/my_game` to run without live-reload.
- `nekomata check path/to/my_game` runs the game without a window and exits
  non-zero on its first script error: `_config`, `_init`, then 60 frames
  (`--frames N` for more) of `_update` and `_draw` at a fixed 1/60 s. The
  error prints as in `nekomata dev`, followed by the frame it happened in.
  Nothing is drawn (`gfx.get_px` and `gfx.get_spr_px` read nil) and no
  button is pressed, so a clean check means the game runs, not that it plays
  right. The game runs as under `nekomata dev` (`neko.IS_DEV` is true), on a
  save of its own that starts empty, so your saved game is never touched.
  Loading the game, `_config`, `_init`, or any one `_update` or `_draw`,
  running over 10 seconds fails as a hang, also when it's stuck inside one call
  such as `os.execute`. All checks share that save, so a check waits for one
  that already runs. Takes a `.neko` bundle too.
  `--report FILE` also writes the result to `FILE` as JSON, for a program
  that marks errors in your code. `status` is `"ok"`, `"script_error"` or
  `"not_run"` (no game there to check). A script error has a `phase`
  (`"load"`, `"_config"`, `"_init"`, `"_update"` or `"_draw"`), a `message`,
  and the full path of the `file` and the `line` it happened on, both `null`
  when it has none, as for a hang. A check that is killed writes no file.
- Pass `--fullscreen` to `nekomata dev` or `nekomata run` (or to an exported
  game, `./my_game --fullscreen`) to launch fullscreen, overriding the player's
  saved preference for that run only; the saved setting is left unchanged.
  Useful for launchers.
- `nekomata tools [path]` opens the Nekomata tools window (instrument and
  song editors, palette, sheet editor, animation editor, save inspector).
  Pass an instrument, song or animation file to open it right away, as in
  `nekomata tools path/to/my_game/songs/boss.lua`.
  See [Tools window](tools.md).
- `nekomata lsp` is for your code editor to run, not you: it marks script
  errors, completes asset names, shows your images and your palette's colors and
  opens files in the tools window. See
  [Nekomata in your code editor](code-editors.md).
- `nekomata migrate [path]` brings a project's files up to date: it moves its
  patch files from before instruments into `instruments/` as instrument files,
  turns its patterns' step slides into `PSL` glides, writes a song file
  for each pattern file, lists the song files whose phrases use the
  `HOP` that used to jump within a phrase, and turns a song file's `loop`
  into a loop back marker. See
  [Migrating from patches](migrating.md#migrating-from-patches),
  [Migrating from the step slide](migrating.md#migrating-from-the-step-slide),
  [Migrating from patterns](migrating.md#migrating-from-patterns),
  [Migrating from the in-phrase HOP](migrating.md#migrating-from-the-in-phrase-hop) and
  [Migrating from `loop`](migrating.md#migrating-from-loop).
- `nekomata bounce [path] [instrument]` bounces instruments to WAV files: each
  `instruments/<name>.lua` becomes `sfx/<name>.wav`. See
  [Bouncing instruments](instrument-editor.md#bouncing-instruments). With `--song <name>` it
  bounces a song instead, to `bounces/<name>/`. See
  [Bouncing songs](song-editor.md#bouncing-songs).
- `nekomata export path/to/my_game` packages a game for distribution: a zip
  for each desktop platform and the web, an Android APK, and a portable `.neko`
  bundle. See [Export](export.md).
- `nekomata share path/to/my_game` prints a link to the form that puts a game on
  nekomata's website. See [Nekomata's website](export.md#nekomatas-website).

Running the binary with no arguments at all (double-clicking it, or launching a
`.desktop` file) opens a small drop window. Drop a project folder or a `.lua`
file onto it and Nekomata runs it like `nekomata run`.

You can also run Nekomata commands without a path to have them run in the current
directory, like `nekomata dev` or `nekomata export`.
