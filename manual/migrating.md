# Migrating old projects

## Migrating from patches

Before instruments, a part played one of five **waveforms** (`wave =
synth.SINE`, `SAW`, `SQUARE`, `NOISE` or `TRIANGLE`, shaped by `param`), and
the tools window kept **patch files** under `patches/`. Both are gone (ADR
0021): every part plays a model, and instrument files live in
`instruments/`, linked as `require("instruments.<name>")`. Old sounds fail
loudly rather than play silence: reading `synth.SAW` is an error, as is a
part with `wave` or `param`, a pattern's `opts.patches` (now
`opts.instruments`; a one-track pattern's `opts.patch` is now
`opts.instrument`), or a `require("patches.<name>")` in a pattern file. Each
error says how to migrate.

Run `nekomata migrate` in the project (or `nekomata migrate path/to/game`).
It moves every `patches/*.lua` to `instruments/`, turning each waveform part
into the model below with its envelope aimed at the level and its slide
aimed at the pitch (as [modulators](synth.md#modulators)), and rewrites
`require("patches.<name>")` to `require("instruments.<name>")` in every
`.lua` file, and `patches =` to `instruments =` in pattern files. Running it
again changes nothing. A file it can't read, or whose `instruments/` file
already exists, is left where it is with the reason.

Sounds written in game code (`synth.sfx` and `pattern.compile` tables) are
yours to change, by the same table. `pattern.compile` itself is gone now: once
its tables are changed, turn them into songs as in
[Migrating from patterns](#migrating-from-patterns).

| Waveform           | Model                                                                  | `amp`      |
| ------------------ | ---------------------------------------------------------------------- | ---------- |
| `SINE`             | `synth.FM2`, `timbre = 0`                                              | 1.67       |
| `SAW`              | `synth.VA`, `timbre = 0`, `morph = 0.48`                               | 3.0        |
| `SQUARE`           | `synth.VA`, `morph = 1` (`param` of `d`: `timbre = (min(d, 1-d) + 0.15) / 1.3`) | 4.1 |
| `NOISE`            | `synth.PARTICLE`, `harmonics = 0`, `timbre = 1`, `pin = 20000 × 2^(-2.4 × param)` | about 3 |
| `TRIANGLE`         | `synth.VA`, `timbre = 0`, `morph = 0`, `aux = 1`                       | 1.76       |

Other controls stay at `0.5`. A model plays quieter than the waveform it
replaces, so set the part's `amp` to the last column and keep the `volume`
(`nekomata migrate` does this; `amp` goes up to `8`, unlike `volume`). Noise
never followed the note, so its part is pinned and drops its `slide`.

## Migrating from the step slide

Before step commands, a pattern step glided with `slide = true` (ADR 0016):
on a note a retriggered glide over the instrument's `slide_ms`, set beside
`parts`, and on a tie a legato glide to the next note over one step. The
`PSL` step command does both now (ADR 0025): see [Step commands](step-commands.md). A step with
`slide`, in a song or a pattern file, is an error that
says to run `nekomata migrate`, as is a `slide_ms` beside `parts`.

`nekomata migrate` rewrites the project's pattern files: a sliding note gets
`PSL` with its instrument's step-slide time in ticks at the file's `bpm` and
`steps_per_beat` (rounded, `01` to `FF`; a tick is a sixth of a step), and a
sliding tie becomes `PSL06` on the track's next note, even when that note slid
too: the tie's one-step glide is what played. A note that already has
a step command keeps it and loses the glide, with a message. It then removes
the `slide_ms` beside `parts` from instrument files; a one-part instrument
written flat keeps its `slide_ms`, the window of its own `slide`. Running it
again changes nothing.

Patterns written in game code (`pattern.compile` tables, which then become
songs as in [Migrating from patterns](#migrating-from-patterns)) are yours to
change the same way: replace `{ note = "E4", slide = true }` with `{ note = "E4",
cmd = "PSL03" }` (the ticks your glide took), and move a sliding tie's glide
onto the note after it as `PSL06`. A `PSL` glide is legato while the track's
note still sounds and retriggers once it has ended, so a sliding note after a
note that still sounds now glides without a new attack.

## Migrating from patterns

Songs replace patterns (ADR 0028). `nekomata migrate` writes a song file
`songs/<name>.lua` for each pattern file `patterns/<name>.lua`, which plays
it as the pattern did, sample for sample:

- the song has one row and the pattern's `bpm`, and a looping pattern's
  row has a loop back (`loop_back = true`);
- each track becomes a phrase of the same name, at the pattern's
  `steps_per_beat`, starting on the track's instrument, in a chain of the
  same name holding just that phrase; the row's cells keep the pattern's
  track order, so the rightmost track's `TPO` still wins a tie;
- each instrument file the pattern links is linked once, under its file's
  name;
- in a one-shot pattern, the shorter tracks' phrases get rests up to the
  longest track's length, so they fall silent where the pattern's track ran
  out instead of repeating to fill the row.

A looping pattern starts every track over each time its longest track does,
where a phrase wraps on its own length; and a pattern's `HOP` sent its track
to a step of its own, where a phrase's ends the phrase. So in a looping
pattern a track whose length doesn't fit its longest track's a whole number
of times, or that `HOP`s, becomes a phrase that writes out the steps it
played, and in a one-shot pattern a track that `HOP`s becomes a phrase of
the steps it played until it ran out. No phrase keeps a pattern's `HOP`. A
`HOP` on the last step of a pass that never leads back to the first pass,
or one that keeps a one-shot track playing for ever, has no phrase: that
pattern file is left without a song, with the reason.

Calling any `pattern` function is an error now, naming `song` and
`nekomata migrate`. Migrate deletes nothing: the pattern files stay where
they are, and a song file that already exists is left as it is, so running
it again changes nothing. Migrate can't rewrite game code: it lists the
`.lua` files (and lines) that still call `pattern.*`. Play the song instead:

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

`pattern.stop` and `pattern.stop_all` become `song.stop` and
`song.stop_all`. A pattern written in game code (a `pattern.compile` table)
becomes a song the same way migrate writes one: one row, a phrase and a
one-phrase chain per track. Once nothing calls `pattern.*`, delete
`patterns/`.

## Migrating from the in-phrase HOP

A `HOP` used to jump within its own phrase: `HOP02` sent the track back to
step 2 of the same phrase, and a track that looped that way stayed in it.
Now a `HOP` works as on the M8: it ends the phrase, `HOPxx` plays the next
phrase from its step xx, and `HOPFF` silences the track until its row ends (see
[Step commands](step-commands.md)). A song file written before plays
differently wherever a phrase `HOP`s.

`nekomata migrate` can't rewrite those `HOP`s, since nothing writes a loop
within a phrase now. It lists each song file whose phrases use `HOP`, with
those phrases, and changes nothing in them. Listen to each one. To repeat
part of a phrase, split it at the `HOP`'s target into phrases of its own
and repeat the part in the chain, or let a looping song repeat it.

## Migrating from file sound effects

A `.wav` file under `sfx/` is a [sample](samples.md), played by an instrument
with a sample part (ADR 0033). The `sfx` namespace is gone: every `sfx.*`
call raises an error naming `synth.sfx` and `nekomata migrate`. `nekomata
migrate` writes
`instruments/<name>.lua` for each `sfx/<name>.wav` that has none: one sample
part played once, with `freq = 261.63` (C4) so `synth.sfx` plays it at its
recorded speed. Then, in every `.lua` file:

- `sfx.play("jump")` becomes `synth.sfx(require("instruments.jump"))`.
- `sfx.play_ex("jump", volume, pitch, pan)` becomes the same call with the
  volume, pan and pitch laid over the instrument. The pitch ratio becomes a
  `transpose` in semitones (`12 * math.log(pitch, 2)`, worked out when the
  pitch is a number), and the defaults (1, 1, 0) are dropped:

  ```lua
  synth.sfx(setmetatable({ volume = 0.5, transpose = 12 },
    { __index = require("instruments.jump") }))
  ```

A wav whose name `require` can't find (one with a `.`, a space or a letter
outside ASCII, such as `hit.big.wav`) gets no instrument: migrate lists it,
so rename it to letters, digits, `_` and `-` and run migrate again.

It lists the uses of `sfx` it leaves, with their file and line: `sfx.stop`,
`sfx.stop_all`, `sfx.is_playing`, a `sfx.play` whose name is computed, one
naming a sound with no instrument file, and any other use of the table
(`sfx["play"]`, `local s = sfx`). Move those by hand: keep the id
`synth.sfx` returns, and pass it to `synth.stop(id)` or
`synth.is_playing(id)`. Running migrate again changes nothing.

## Migrating from `loop`

A song used to say whether it looped with one field, `loop`, and each track
moved down its own column at its own pace, starting over on its own. Now
rows line up in time and carry [row markers](songs.md), so the `loop` field is
gone: `song.compile` refuses a song that still has it, naming
`nekomata migrate`, and the song editor opens such a file read-only.

`nekomata migrate` rewrites each song file in `songs/` that has `loop`:
`loop = true` becomes `loop_back = true` on the last row, and `loop = false`
just goes, since a song with no markers stops after its last row. A file
whose `loop` it rewrites into a marker is written as the song editor writes
it. Running it again changes nothing in the files.

A song file with no `loop` at all used to loop, as `loop` defaulted to true,
and now stops after its last row. Migrate can't tell a song written that way
from one meant to stop, so it leaves those files as they are and names each
song file that has no `loop` and no row marker. Give the row to loop back
from `loop_back = true` in each one that should loop.

A row whose chains differ in length plays differently now: its shorter
chains repeat and are cut off where the longest one ends, where before each
track wrapped on its own length. Migrate leaves those notes alone, since
there's no exact translation, and lists each such row of every song file,
with the song, the row (from 0, as the song grid numbers it) and the tracks
playing the shorter chains (`T1` to `T8` as 1 to 8). A song file that
doesn't open or compile is named with the reason, its rows unchecked. These
warnings come every time migrate runs, until you change the rows. Listen to
each one.

A song written in game code (a `song.compile` table) isn't migrated: delete
its `loop = true` and add `loop_back = true` to its last row's table.

```lua
-- Before
rows = { { "bass", "lead" } }, loop = true,

-- After
rows = { { "bass", "lead", loop_back = true } },
```
