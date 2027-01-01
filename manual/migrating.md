# Migrating old projects

Some versions of Nekomata changed what a project's files look like. `nekomata migrate`
brings the files of an older project up to date, from any version, in one run.

1. Commit your project, or copy it. Migrate changes files in place.
2. [Update Nekomata](getting-started.md#updating-nekomata), and run `nekomata refresh` in
   the project.
3. Run `nekomata migrate` there, or `nekomata migrate path/to/game`. It prints each file
   it changed.
4. Read the rest of what it prints. Those are the files it couldn't change, with the
   reason, and the places you have to look at yourself.
5. Change by hand the sounds, patterns and songs that are written in your game's code.
   Migrate only rewrites files, `require`s and calls, not such tables.
6. Run `nekomata check`, then play the game and listen.

You can run migrate as often as you like: it changes nothing twice. It repeats its
warnings until you change what they are about.

The sections below are in the order of the versions. Read those for versions newer than
the one your project was made with:

| Your project is from before | Read |
| --- | --- |
| 3.0.0 | all of them |
| 4.0.0 | from [the in-phrase HOP](#migrating-from-the-in-phrase-hop) on |
| 4.5.0 | [the short form in instrument files](#migrating-from-the-short-form-in-instrument-files) |

They are only about files that migrate knows. Each major version's "Breaking changes" in
the [changelog](https://github.com/nekomata-engine/nekomata/blob/main/CHANGELOG.md) list
what else changed.

A `gfx.text_ex` call from before 2.0.0 fails with an "argument #8" error, which doesn't say
what to do: put a `0` at the end, for the letter spacing.

## Migrating from patches

*Changed in 3.0.0.*

Before instruments, a part played one of five **waveforms** (`wave = synth.SINE`, `SAW`,
`SQUARE`, `NOISE` or `TRIANGLE`, shaped by `param`), and the tools window kept **patch
files** in `patches/`. Both are gone. Every part plays a [model](models.md), and
instrument files are in `instruments/`, loaded with `require("instruments.<name>")`.

Old sounds give an error that says how to migrate, so that they don't just stay silent.
These are errors now:

- Reading `synth.SAW` or another waveform.
- A part with `wave` or `param`.
- A pattern's `opts.patches`, which became `opts.instruments`, or a one-track pattern's
  `opts.patch`, which became `opts.instrument`.
- `require("patches.<name>")` in a pattern file.

**What migrate does.** It moves every `patches/*.lua` to `instruments/`. Each waveform part
becomes the model below, with [modulators](synth.md#modulators) for its envelope, aimed at
the level, and its slide, aimed at the pitch. In every `.lua` file it rewrites
`require("patches.<name>")` to `require("instruments.<name>")`, and in pattern files
`patches =` to `instruments =`. A file it can't read, or whose `instruments/` file already
exists, stays where it is.

**What you do.** Change the sounds in your game's code (`synth.sfx` and `pattern.compile`
tables) by the same table:

| Waveform           | Model                                                                  | `amp`      |
| ------------------ | ---------------------------------------------------------------------- | ---------- |
| `SINE`             | `synth.FM2`, `timbre = 0`                                              | 1.67       |
| `SAW`              | `synth.VA`, `timbre = 0`, `morph = 0.48`                               | 3.0        |
| `SQUARE`           | `synth.VA`, `morph = 1` (`param` of `d`: `timbre = (min(d, 1-d) + 0.15) / 1.3`) | 4.1 |
| `NOISE`            | `synth.PARTICLE`, `harmonics = 0`, `timbre = 1`, `pin = 20000 × 2^(-2.4 × param)` | about 3 |
| `TRIANGLE`         | `synth.VA`, `timbre = 0`, `morph = 0`, `aux = 1`                       | 1.76       |

- Other controls stay at `0.5`.
- A model is quieter than the waveform it replaces. So set the part's `amp` to the last
  column and keep the `volume`, as migrate does. `amp` goes up to `8`, unlike `volume`.
- Noise never followed the note, so its part has a `pin` and loses its `slide`.

`pattern.compile` itself is gone too. Once its tables are changed, turn them into songs, as
in [Migrating from patterns](#migrating-from-patterns).

## Migrating from the step slide

*Changed in 3.0.0.*

A pattern's step used to glide with `slide = true`. On a note, that was a glide with a new
attack, over the instrument's `slide_ms`, set beside `parts`. On a tie, it was a glide
without a new attack to the next note, over one step. The
[`PSL` step command](step-commands.md#psl-glide) does both now.

A step with `slide`, in a song or a pattern file, is an error that says to run
`nekomata migrate`. So is a `slide_ms` beside `parts`.

**What migrate does**, in pattern files:

- A note with `slide` gets `PSL` with its instrument's slide time, in ticks at the file's
  `bpm` and `steps_per_beat`. It is rounded, from `01` to `FF`. A tick is a sixth of a
  step.
- A tie with `slide` becomes `PSL06` on the track's next note, even when that note had a
  `slide` too: the tie's glide over one step is what played.
- A note that already has a step command keeps it and loses the glide, with a message.

Then it removes the `slide_ms` beside `parts` from instrument files. An instrument with one
part and no `parts` keeps its `slide_ms`, which is the time of its own `slide`.

**What you do.** Change the patterns in your game's code (`pattern.compile` tables) the same
way, before they become songs as in [Migrating from patterns](#migrating-from-patterns):

- Replace `{ note = "E4", slide = true }` with `{ note = "E4", cmd = "PSL03" }`, with the
  ticks your glide took.
- Move the glide of a tie to the note after it, as `PSL06`.

One thing sounds different. `PSL` glides without a new attack while the track's note still
sounds, and with one once it has ended. So a sliding note after a note that still sounds now
has no new attack.

## Migrating from patterns

*Changed in 3.0.0.*

[Songs](songs.md) replace patterns. Calling any `pattern` function is an error, which names
`song` and `nekomata migrate`.

**What migrate does.** For each pattern file `patterns/<name>.lua` it writes a song file
`songs/<name>.lua`, which plays exactly as the pattern did:

- The song has one row and the pattern's `bpm`. If the pattern looped, the row has a loop
  back (`loop_back = true`).
- Each track becomes a phrase with the same name, at the pattern's `steps_per_beat`, which
  starts on the track's instrument. A chain with the same name holds just that phrase. The
  row keeps the order of the tracks, so when several set the tempo with `TPO` on the same
  step, the rightmost still wins.
- Each instrument file the pattern uses is linked once, under its file's name.
- In a pattern that plays once, the phrases of shorter tracks get rests up to the longest
  track's length. So they are silent where the track had ended, and don't repeat.

Some tracks can't stay as short as they were. In a looping pattern, every track started over
when the longest one did, but a phrase starts over at its own end. And a pattern's `HOP`
jumped to a step of its own track, but a phrase's `HOP` ends the phrase. No phrase keeps a
pattern's `HOP`:

- In a looping pattern, a track that has a `HOP`, or that doesn't fit into the longest track
  a whole number of times, becomes a phrase with all the steps it played written out.
- In a pattern that plays once, a track with a `HOP` becomes a phrase of the steps it played
  until it ended.
- A `HOP` on the last step of a pass that never leads back to the first pass, or one that
  keeps a track of a play-once pattern going for ever, can't be written as a phrase. That
  pattern file gets no song, and migrate says why.

Migrate deletes nothing. The pattern files stay, and a song file that already exists stays as
it is. It can't rewrite your game's code, so it lists the `.lua` files, with their lines, that
still call `pattern.*`.

**What you do.** Play the song instead:

```lua
-- Before
local verse = require("patterns.verse")
Tune = pattern.compile(verse.tracks, verse.opts)
pattern.play(Tune)
local step = pattern.step(Tune)

-- After
Tune = song.compile(require("songs.verse"))
song.play(Tune)
local _, _, step = song.position(Tune, 0) -- the first track's step
```

- `pattern.stop` and `pattern.stop_all` become `song.stop` and `song.stop_all`.
- A pattern in your game's code (a `pattern.compile` table) becomes a song the way migrate
  writes one: one row, and for each track a phrase and a chain with that one phrase.
- Once nothing calls `pattern.*`, delete `patterns/`.

## Migrating from the in-phrase HOP

*Changed in 4.0.0.*

A `HOP` used to jump within its own phrase: `HOP02` sent the track back to step 2 of the same
phrase, and a track that looped that way stayed in it. Now it ends the phrase. `HOPxx` plays
the next phrase from its step xx, and `HOPFF` silences the track until its row ends. See
[Step commands](step-commands.md). An older song file plays differently wherever a phrase has
a `HOP`.

**What migrate does.** It lists each song file whose phrases use `HOP`, with those phrases,
and changes nothing in them. It can't rewrite them, because nothing writes a loop within a
phrase now.

**What you do.** Listen to each one. To repeat part of a phrase, split the phrase at the step
the `HOP` jumped to, and repeat that part in the chain. Or let a looping song repeat it.

## Migrating from `loop`

*Changed in 4.0.0.*

A song used to say whether it looped with one field, `loop`. Each track moved down its own
column at its own speed, and started over on its own. Now rows line up in time, and carry
[row markers](songs.md#row-markers). The `loop` field is gone: `song.compile` refuses a song
that has it, naming `nekomata migrate`, and the song editor opens such a file read-only.

**What migrate does.** In each song file in `songs/` that has `loop`:

- `loop = true` becomes `loop_back = true` on the last row. The file is then written as the
  song editor writes it.
- `loop = false` just goes, since a song with no markers stops after its last row.

**What you do.** Migrate lists three kinds of song files for you to look at, and leaves them
as they are:

- **Files with no `loop` and no row marker.** They used to loop, because `loop` was true
  unless you set it. Now they stop after their last row. Migrate can't tell whether you want
  that. In each one that should loop, put `loop_back = true` in the row to loop back from.
- **Rows whose chains differ in length.** The shorter chains now repeat, and are cut off
  where the longest one ends. Before, each track started over at its own end. Migrate lists
  the song, the row (from 0, as in the song grid) and the tracks with the shorter chains (`T1`
  to `T8` as 1 to 8). Listen to each one.
- **Files that don't open or compile**, with the reason. Their rows weren't checked.

A song in your game's code (a `song.compile` table) isn't migrated. Delete its `loop = true`
and add `loop_back = true` to its last row:

```lua
-- Before
rows = { { "bass", "lead" } }, loop = true,

-- After
rows = { { "bass", "lead", loop_back = true } },
```

## Migrating from file sound effects

*Changed in 4.0.0.*

The `sfx` table is gone. A `.wav` file in `sfx/` is a [sample](samples.md), which an
instrument plays. Every `sfx.*` call raises an error that names `synth.sfx` and
`nekomata migrate`.

**What migrate does.** For each `sfx/<name>.wav` without one, it writes
`instruments/<name>.lua`: one part that plays the sample once, with `freq = 261.63` (C4), so
that `synth.sfx` plays it at its recorded speed. Then, in every `.lua` file:

- `sfx.play("jump")` becomes `synth.sfx(require("instruments.jump"))`.
- `sfx.play_ex("jump", volume, pitch, pan)` becomes the same call with the volume, pan and
  pitch laid over the instrument. The pitch becomes a `transpose` in semitones
  (`12 * math.log(pitch, 2)`, worked out when the pitch is a number). The defaults (1, 1, 0)
  are left out:

  ```lua
  synth.sfx(setmetatable({ volume = 0.5, transpose = 12 },
    { __index = require("instruments.jump") }))
  ```

**What you do.**

- Rename the `.wav` files that migrate lists, and run it again. They got no instrument because
  `require` can't find their name: it has a `.`, a space or a letter outside ASCII, as in
  `hit.big.wav`. Use letters, digits, `_` and `-`.
- Change by hand the uses of `sfx` that migrate lists with their file and line: `sfx.stop`,
  `sfx.stop_all`, `sfx.is_playing`, a `sfx.play` whose name is computed or has no instrument
  file, and any other use of the table (`sfx["play"]`, `local s = sfx`). Keep the id that
  `synth.sfx` returns, and pass it to `synth.stop(id)` or `synth.is_playing(id)`.

## Migrating from the short form in instrument files

*Changed in 4.5.0.*

An instrument file could set a part's envelope and slide in the short form, as plain fields
(`shape`, `attack`, `decay`, `slide` and so on), or list [modulators](synth.md#modulators) in
`mods`. Now every part of an instrument file has a `mods` list, and its first modulator is the
part's **level envelope**: the envelope on `synth.LEVEL` that opens and closes its sound.

The engine still reads the short form, so a game you don't migrate plays as it did, and
`synth.sfx({ freq = 440, decay = 80 })` in your game's code is still right. The
[instrument editor](instrument-editor.md#modulators) opens an older file converted as migrate
would, and saves it that way once you edit it.

**What migrate does.** In each file in `instruments/`, for each part:

- The short form becomes an envelope on `LEVEL` and, if the part slides, one on `PITCH`.
- A part with no envelope, because its [struck model](models.md#struck-models), its low-pass
  gate or its sample shapes the sound, gets the envelope it played by default written out:
  `ADSR`, with an `attack` and `decay` of `0`, a `sustain` of `1`, a `release` of `1000` and a
  `model_gate` of `1000`, which releases the model after a second, as before.
- A level envelope further down the list moves to the first place.
- A list with no level envelope gets one that is open while the note is held, with the 5 ms
  `release` such a part always had. An LFO on `LEVEL` doesn't count as an envelope.

Nothing sounds different. The file is then written as the instrument editor writes it, so
comments in it are lost. A file whose parts all start with a level envelope stays as it is.

**What you do.**

- A part with four modulators and no level envelope has no room for one. Migrate leaves that
  file alone and names it. Remove a modulator, or aim an envelope at `synth.LEVEL`, and run
  migrate again.
- Migrate also names the files in `instruments/` that it can't read as plain data, and leaves
  them alone. They play as before.
- Look for code that changes an instrument it loads from a file. A table with both `mods` and a
  short-form field is an error, so `decay = 50` laid over a migrated instrument fails. Change
  the modulator instead:

  ```lua
  local Blip = require("instruments.blip")

  -- Before
  Blip.decay = 50

  -- After
  Blip.mods[1].decay = 50
  ```
