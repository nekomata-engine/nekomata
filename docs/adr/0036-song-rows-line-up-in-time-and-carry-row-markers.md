# 36. Song rows line up in time and carry row markers

Date: 2026-12-21

## Status

Accepted. Amends ADR 0028: its free-running **tracks** give way to rows
that every track plays together, and the loop and stop marks on rows it
turned down come back as **row markers**. Its phrases, chains, single
song tempo, song files and two-screen editor stand. Amends ADR 0035
too: where play goes after a `HOP` at a chain's end, and how far
`HOPFF` stops a track. Built: rows line up in time and carry loop
start, loop back and stop markers (#421); `song.play` takes a row,
`song.jump` changes section at the row's end and `song.row` reports the
row (#422); the song editor sets the markers on a row and its LOOP field
goes (#423); `nekomata migrate` turns a song's `loop` into a loop back
and `song.compile` refuses `loop` (#424); the song overview lines its
rows up in time and brackets loops, and the editor's cursor follows
loop backs and jumps (#425).

## Context

A game wants a song in sections: an intro that plays once, a loop body,
a second loop for another game state, an ending. PICO-8 and Picotron
give each pattern loop start, loop back and stop flags, and composers
for small-engine games think in those terms.

Under ADR 0028 a song can't say any of that. Each track moves down its
own column at its own pace, so a row has no length and no moment in the
song. That rules out three things:

- Silence of a set length. "This track is silent until row 16" means
  nothing when row 16 starts at a different time on every track, and an
  empty song cell can't be a rest because there's no duration for it to
  be silent for.
- A loop start. A track loops back to row 0 at its first empty row, and
  nothing else.
- Chains below a gap. A track loops at its *first* empty row, so a chain
  below a gap in its column can never be reached, and nothing warns about
  it.

## Decision

**Rows line up in time, as PICO-8's patterns do.** Every track starts a
row together and moves on to the next row together.

- **A row lasts as long as its longest chain**, measured in beats of the
  song's tempo. Tracks differ in step rate, never in tempo (ADR 0028), so
  beats are a measure every track shares. Nothing is cut off at the end
  of its own row.
- **A shorter chain repeats to fill its row** and is cut off at the
  row's end, like a looping sfx under a longer one in PICO-8. A one-bar
  hi-hat chain sits under a four-bar lead chain on one row.
- **An empty song cell is silence for its row.** A track can be silent
  until row 16, or drop out for a few rows, by leaving its cells empty.
- **An all-empty row lasts zero beats** and is skipped, but its row
  markers still apply. Inserting a row in the editor stays a safe edit,
  and a new song's one empty row compiles and plays nothing.
  `song.compile` refuses a loop whose rows are all empty, since it would
  spin forever in the audio callback.

**A row carries any combination of three row markers**, each acting at
the row's end:

- **Loop start** marks where a loop goes back to.
- **Loop back** sends play to the nearest loop start at or above its
  row, or to row 0 if there isn't one.
- **Stop** ends the song.

With no marker, play goes on to the next row, and after the last row the
song stops. Several loop start and loop back pairs divide a song into
sections. In a song file the markers are keys on the row's table, next to
its cells: `{ "bass", false, "kick", loop_start = true }`. The song's
`loop` field is gone.

**`HOP` keeps ADR 0035's meaning within a chain** (the phrase ends, and
the next one starts at step xx), but works inside the row:

- **A `HOP` in a chain's last entry restarts the chain** from its first
  entry, at step xx, as the chain repeats to fill its row. The track
  moves to the next row only when the row ends.
- **`HOPFF` silences its track until the row ends.** On the next row the
  track plays whatever chain is there. A track stopping never ends the
  song: only row markers and the last row do. `HOPFF` is how a chain
  plays once and then rests for the rest of its row.
- **A row's length counts `HOP`s.** A chain's length is the beats of one
  pass through it from step 0, following its `HOP`s and ending at a
  `HOPFF`. It's known at compile time. Later passes that start at step
  xx are cut off at the row's end like any repeat.

**A game moves between sections on the beat:**

- `song.play(handle, row)` takes an optional row, default 0, and starts
  there at once.
- `song.jump(handle, row)` moves play to `row` at the current row's end.
  A second `jump` before then replaces the first. The jump wins over that
  row's loop back and stop markers, and after it the target row's own
  markers apply. A row the song doesn't have is an error; on a song that
  isn't playing, `jump` does nothing.
- `song.position(handle, track)` keeps its `row, entry, step` result.
  Every track reports the song's row, and a track on an empty song cell
  returns `row, nil, nil` instead of nothing. `song.row(handle)` gives the
  row alone, for syncing to a section without picking a track.

## Considered options

- **Free-running tracks** (ADR 0028, built). Kept a track's pace its own
  and needed no rule for chains of unequal length. Dropped because it
  can't express silence of a set length, a loop start or a section, and
  because chains below a gap were dead data.
- **One loop row for the whole song** (`loop_row`), with free-running
  tracks kept. Each track would go back to that row instead of row 0 at
  its first empty row. It answers the intro-then-loop case but not
  silence, sections or the dead data below a gap.
- **Refusing gaps in a column.** `song.compile` would refuse a chain
  below an empty cell. It removes the dead data, but leaves no way to
  write a track that comes in late or drops out.
- **A rest cell with a length** (`{ rest = 16 }` beats in a song cell),
  or silent chains of all-rest phrases, with free-running tracks kept.
  These give silence a length, but "row 16" still means a different
  moment on every track, so sections and a shared loop start still don't
  work.
- **A row's length from its leftmost track**, as PICO-8 takes a
  pattern's from its leftmost non-looping channel. That would cut off
  longer chains on other tracks, and which track sets the length depends
  on where it sits in the grid, not on its content.
- **An explicit length on each row.** It's one more number to keep in
  step with the chains, and it's wrong as soon as a phrase changes.
- **A shorter chain playing once, then silence until the row ends.**
  It's simpler, but each short drum or bass loop would have to be copied
  out to fill the row.
- **`song.play(handle, row)` alone.** The game could switch sections by
  stopping and restarting, but the switch would cut the music mid-row.

## Consequences

- **ADR 0028**: rows are a barrier the tracks meet at, which it said they
  were not. Its rejected "chain rows in lockstep" option is now the
  model, for a game engine's reasons (sections, silence, loop points)
  rather than PICO-8 export's. The `loop` field and "loops back to its
  first row at an empty one" are gone.
- **Migration.** `nekomata migrate` turns `loop = true` into
  `loop_back = true` on the last row and drops `loop`. With
  `loop = false` the song already stops after its last row. A row whose
  chains differ in length plays differently now: the shorter ones repeat
  and are cut off at the longest one's end, where before each wrapped on
  its own length. Migrate reports the song, row and tracks affected and
  leaves the notes alone, since there's no exact translation. A song
  file with no `loop` used to loop and now stops: migrate can't tell
  whether that was meant, so it names such files and leaves them be.
  A one-shot pattern's song pads its shorter tracks with rests to the
  longest track's length, so they fall silent as they did instead of
  repeating. Every song in `examples/` is one row of chains of equal
  length, so none of them changes. `song.compile` refuses a song that still has `loop` and names
  `nekomata migrate`, as `pattern.*` does.
- **The editor.** The row-number column shows the markers (`[` loop
  start, `]` loop back, `■` stop), and each marker toggle is one undoable
  edit. Inserting or deleting a row is one undoable edit too. The song
  overview draws rows aligned in time across lanes, marks section
  boundaries and brackets the loop span. Play-from-row is
  `song.play(handle, row)`. On the song grid `Ctrl+L` toggles loop
  start on the cursor's row, `Ctrl+B` loop back and `Ctrl+E` stop, and a
  click on a marker's slot in the row-number column toggles it too. A
  plain letter is taken: on a song cell it starts a name search. `Ctrl+S`
  was passed over because the editor saves on its own, so a habitual
  press would add a stop marker without anyone noticing, and `Ctrl+[` /
  `Ctrl+]` because many keyboard layouts type brackets with AltGr.
- **The PICO-8 behaviour this follows was taken from memory**, not checked
  against the PICO-8 or Picotron manuals, since `www.lexaloffle.com` was
  out of reach when this was decided. Where nekomata differs (row length
  from the longest chain rather than the leftmost channel), it's on
  purpose.
