# 28. Songs are phrases in chains on free-running tracks

Date: 2026-12-17

## Status

Accepted. Amends ADR 0013 (pikutracker's model), ADR 0014 (pattern
files) and ADR 0026 (what `TPO` sets). Decided in the design Q&A on
#303. Built: `song.*` plays songs whose tracks run free through their
chains and rows, a step can change its phrase's instrument, `TPO` sets
the song's tempo, `nekomata migrate` turns pattern files into songs
(#319, #320, #321, #322, #326), and patterns are gone: `pattern.*`
calls fail naming `song` and `nekomata migrate`, and the Patterns tab
is removed (#327). Amended by ADR 0036: rows line up in time, an empty
song cell is silence for its row, and rows carry loop start, loop back
and stop **row markers** in place of free-running tracks and `loop`.

## Context

A game plays each pattern on its own, and any order between patterns is
game code (`examples/band` switches between `verse` and `chorus` in
Lua). Songs add an arrangement of music, played as one piece and written
in the tools window. The Dirtywave M8 is the reference
(`docs/research/m8-song-structure.md`). The maintainer also wants parts
that step at different rates: a half-time bass under a double-time
hi-hat, or triplets against straight sixteenths. A multi-track pattern
can't do that, because its tracks share one step rate.

## Decision

Music is written in **phrases**, arranged in **chains**, played by a
**song** on 8 free-running **tracks**, as on the M8. The **pattern** goes
away.

- **Phrase**: one track's steps, of any length, with its own
  `steps_per_beat` and a starting instrument. Any step can change the
  instrument, and an empty instrument cell keeps the one before it, so a
  phrase sounds the same on its own as it does in a song. A step keeps
  one step command (ADR 0023).
- **Chain**: an ordered list of phrases, each entry with an optional
  transpose. Chains exist for reuse: a run of phrases is placed, and
  transposed, as one.
- **Song**: rows by 8 tracks, each cell a chain or empty. **Each track
  moves down its own column**, to its next row when its chain ends, and
  loops back to its first row at an empty one. Rows are not a barrier the
  tracks meet at. With `loop = false` a track falls silent at its empty
  row instead, and the song ends when every track has.
- **One tempo per song.** The song holds `bpm`. A `TPO` in any phrase
  sets the song's tempo from that step on, and the rightmost track wins a
  tie on the same tick. Tracks differ in step rate, never in tempo, so
  they always meet on the beat. This is how the M8 does it: one song
  tempo, and a groove per track.
- **The song advances in the audio callback**, sample-accurately, as the
  pattern clock does (ADR 0017).
- **A song file holds its own chains and phrases**, under names you can
  change (new ones get `01`, `02`, ...), in `songs/<name>.lua`. Only the
  instruments are links, through the restricted
  `require("instruments.*")` of ADR 0014. Chains and phrases are reused
  within a song, rarely across songs.
- **A `song` namespace replaces `pattern`**: `song.compile(data)` checks
  everything at compile time; `song.play`, `song.stop`, `song.stop_all`;
  `song.position(s, track)` gives one track's row, chain entry and step,
  since a song has no single position. Up to 8 songs play at once, and
  live reload recompiles them.
- **The editor has two screens** on the tools window's 1280×720 canvas:
  an arrangement screen (song grid, the chain under the cursor and an
  overview of the song in time order), and a full-width phrase screen.
  A chain or phrase can be opened by name without placing it, and plays
  on its own there. During song playback the song cursor and the overview
  follow the playhead; a Follow toggle decides whether the phrase screen
  does too.

## Considered options

- **A song as a list of multi-track patterns.** It keeps today's model,
  but it can't give tracks different step rates. With them, the next
  entry needs a rule for tracks that end at different times: wait for the
  slowest, or cut at the fastest.
- **A clock per track (polytempo).** ADR 0026 deferred it as a separate
  design. Step rates per phrase cover half-time, double-time and triplet
  parts while keeping the beat shared. Tracks at unrelated tempos stay
  possible later, as their own design.
- **Chain rows in lockstep across tracks**, as pikutracker does (its ADR
  0005). It's simpler, but pikutracker chose it because PICO-8 export
  needs it, and nekomata has no such constraint. Loop and stop marks on
  song rows went with it; they mean nothing when tracks sit on different
  rows.
- **Keeping the word pattern for the single-track unit.** Fewer renames,
  but `pattern.compile` and every pattern file would quietly change
  meaning. A new word makes old code fail with a message instead.
- **The M8's empty instrument cell (change the note without
  retriggering).** Ties and `PSL` already hold and glide notes (ADRs 0018,
  0025), and a phrase's first note would depend on what came before it.
- **An instrument pool numbered 00–7F**, as on the M8. Names, linked as
  ADR 0014 does, keep renames safe and screens readable.
- **One file per chain and per phrase.** A three-minute song would be
  dozens of files for reuse that rarely crosses songs.
- **Song, chain and phrase on one screen**, as pikutracker does. With 8
  tracks and wide step columns the phrase needs the full width; the song
  and chain together fill less than half of it.

## Consequences

- **ADR 0013** turned pikutracker's Song → Chain → Phrase down partly to
  avoid following PICO-8's model. Songs take the M8's structure for
  nekomata's own reasons (step rates per track, reuse through chains),
  without PICO-8's lockstep rows or its four fixed channels.
- **ADR 0014**: phrases live inside song files, so the restricted
  `require` links instruments from song files. Pattern files go away.
- **ADR 0026**: read "the whole pattern" as "the song". The tempo still
  holds until the next `TPO` or until `song.play` starts the song fresh.
- `nekomata migrate` turns each pattern file into a one-row song: a phrase
  per track, a one-phrase chain per track, the pattern's `bpm` and `loop`
  on the song and its `steps_per_beat` on each phrase. Tracks of different
  lengths already wrap on their own, and a one-row song does the same.
  `pattern.*` calls fail with a message that names `song` and `migrate`.
- `pattern.step` becomes `song.position(s, track)`; the editor shows one
  playhead per track.
- 8 tracks are 8 voices of the 16 the synth shares with sound effects
  (`MAX_VOICES`), so two full songs at once steal voices. A larger pool
  would be its own decision.
- The phrase screen (#323) writes a song file whole, as plain data, as
  the pattern editor wrote a pattern file. Changing a phrase's steps per
  beat keeps its steps, so the phrase plays them at the new rate; a step's
  instrument is picked from the song's links, and an instrument file the
  song doesn't link yet is linked under its file name.
- The arrangement screen (#324) never leaves a song `song.compile`
  refuses: every edit is checked, and a song file changed outside the
  tool that doesn't compile opens read-only. It lets a song be unfinished
  in one way only: no rows (it writes one empty row). A new phrase always
  starts on an instrument, so with none to start on it is refused. It plays a song from any row: each track
  with a chain on that row starts there, the others stay silent. Lua has
  no such seek.
- Out of scope, each its own ticket: per-song sends (ADR 0027 keeps one
  set per project), three command columns per phrase step with `PVX` and
  `ARC`, and a tools window that uses the whole monitor.
