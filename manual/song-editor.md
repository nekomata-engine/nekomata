# Song editor

The Song tab edits the song files under `songs/` (see [`song`](songs.md)) on two
screens: the **arrangement screen**, where the song grid and its chains are
laid out, and the **phrase screen**, one phrase of the song at full width.
`Enter` goes one level down, from a song cell to the chain pane to the phrase
screen, and `Esc` one level up. `Esc` on the song grid does what it does on
the other tabs.

Both screens' headers end with **SPACE**: the [space](reverb-delay-pan.md#spaces) open in the
[Sends tab](tools.md#sends), which the song is heard through here. A song carries no
sends of its own: in the game it plays through whichever space the game has
switched to. Click SPACE to open the Sends tab.

`Ctrl+Shift+N` saves a new song file, `song_<n>`, opens it and starts renaming
it: type a name and press `Enter`, or press `Esc` to keep `song_<n>`. To rename
the open song file, press `Ctrl+Shift+R` or click its name under SONG (`Enter`
renames, `Esc` cancels). A name takes letters, digits, `_` and `-`; one another
song file has is refused, and the toast says so and leaves the name to fix.
`Ctrl+Z` still undoes what you did before the rename. `require("songs.<old>")`
calls in your game code are not changed, and the toast reminds you to fix them
by hand.

To delete the open song file, click `Del` after `<` and `>` under SONG, or press
`Ctrl+Shift+Delete`, on either screen. The first press only asks; press again
within 3 seconds to delete it, and the next song file opens (after the last
one, the tab says there are no song files). A delete can't be undone.
`require("songs.<name>")` calls in your game code are not changed, and the
toast reminds you to fix them by hand.

## Arrangement screen

![Nekomata tools window on the Song tab, arranging the band example's chorus: five tracks each starting a chain, the bass chain on the right and the song overview below](https://raw.githubusercontent.com/nekomata-engine/nekomata/main/docs/images/tools.png)

- **Header:** the song file, the song's bpm (an encoder, as on the phrase
  screen), what is playing (for the song, its play time and the tempo it
  is playing at), Bounce and CLEAR UNUSED.
  **Bounce** writes the open song to `bounces/<song>/mix.wav`, dry, as
  `nekomata bounce --song <song>` does; the toast says what was written, or why
  nothing was. The song's loop, its tracks and the rest are options of the
  command: see [Bouncing songs](#bouncing-songs).
  CLEAR UNUSED counts the chains no song cell names and the phrases no
  placed chain plays (`2 ch 5 ph`, or a dimmed `none`). Click it to remove
  them all; one `Ctrl+Z` puts them back. The song plays the same after.
  If the phrase on screen goes, the phrase screen shows the song's first.
  Click `<` or `>` beside SONG, or press `Ctrl+PageUp` / `Ctrl+PageDown`, to
  open the song file before or after.
- **Song grid** (left): the song's rows, one **song cell** per track (8),
  each naming a chain or empty, and above each track the row it is playing.
  There is no row limit: the grid scrolls past the last filled row, and the
  empty rows after it aren't written. Beside each row's number are its
  [row markers](songs.md): `[` loop start, `]` loop back, `■` stop, each in
  a slot of its own. Click a slot to turn its marker on or off on that row,
  or use `Ctrl+L`, `Ctrl+B` and `Ctrl+E` on the cursor's row. A song with
  no markers stops after its last row; for a song that loops, put a loop
  back on its last row.
- **Chain pane** (right): the chain under the cursor, one line per **chain
  entry** (its phrase and transpose), up to 16, then an empty line for
  adding one.
- **Song overview** (bottom): the song in time order, one lane per track,
  its rows lined up across the lanes as they play: each row as long as its
  longest chain, a line marking where it starts. Each chain entry's phrase is
  a block in its chain's colour, as long as its steps last at its own steps
  per beat, with its notes marked when there is room; the cursor's song cell
  is outlined. A shorter chain repeats to fill its row and is cut off at the
  row's end, an empty song cell leaves its lane blank for the row, and an
  all-empty row takes no time. A `HOP` is followed: a chain whose last entry
  hops starts over at that step, and after a `HOPFF` the lane is blank until
  the row ends. The overview follows the row markers: it ends at a stop or
  after the last row, and follows a loop back to its loop start once, so
  the loop's first repeat shows, bracketing each pass along the foot of the
  ruler. The ruler gives the play
  time at each bar, counting every `TPO` the song plays on the way. While the
  song plays, a line marks the playhead and the overview turns a page to keep
  it in sight, following a loop back and a `song.jump`; played from the
  cursor's row, the overview starts at that row. Click a place to move the song grid's cursor, the chain pane
  and the phrase screen to the step playing there; the mouse wheel scrolls a
  song too long to fit.

| Key                         | On the song grid                                                  | On the chain pane                                       |
| --------------------------- | ----------------------------------------------------------------- | ------------------------------------------------------- |
| Arrows                      | move the cursor                                                   | move the cursor; Left/Right pick phrase or transpose    |
| `Enter`                     | open the chain in the chain pane; on an empty song cell, make a new chain holding a new phrase | open the phrase on the phrase screen; on the empty line, add a chain entry with a new phrase |
| `Esc`                       | drop the selection                                                | drop the selection, else back to the song grid         |
| `Ctrl+Left/Right`, `Ctrl+Up/Down` | pick the chain by name, by 1 / by 5                          | pick the phrase by 1 / by 5, or move the transpose by 1 / 12 semitones |
| letters, digits, `_`        | search the chains by name                                         | search the phrases by name (phrase column)              |
| `Delete`                    | clear the song cells in place; nothing shifts                     | remove the chain entries, closing the gap               |
| `Insert`                    | add an empty row at the cursor, pushing the rows below down       | copy the chain entry, transpose included, pushing the rest down |
| `Ctrl+Delete`               | delete the selection's rows, moving the rows below up             |                                                         |
| `Ctrl+L` / `Ctrl+B` / `Ctrl+E` | turn loop start / loop back / stop on or off on the cursor's row |                                                      |
| `Shift+arrows`              | select a rectangle of song cells                                  | select chain entries (Up/Down)                          |
| `Ctrl+C` / `Ctrl+X` / `Ctrl+V` | copy, cut (clearing in place), paste (overwriting down and right, cut short at track 8) | copy, cut (closing the gap), paste (overwriting down, cut short at line 16) |
| `Alt+Up` / `Alt+Down`       | move the song cells a row, swapping with what they pass (across all 8 tracks, the rows' markers move too) | move the chain entries a place, swapping likewise       |
| `Ctrl+D`                    | clone each distinct chain the song cells name                     | clone the chain entries' phrases                        |
| `Ctrl+Shift+D`              | deep clone: the chains and each distinct phrase they play         | as `Ctrl+D`                                             |
| `Ctrl+R`                    | rename the chain everywhere                                       | rename the phrase everywhere                            |
| `Space` / `Shift+Space`     | play the song from the top / from the cursor's row, and stop      | play the chain alone, and stop                          |
| `Ctrl+Z` / `Ctrl+Shift+Z`   | undo / redo                                                       | undo / redo                                             |

New chains and phrases take the next free name, `01`, `02`, ..., with no
prompt. A new phrase is 16 rests long and starts on the instrument the chain's
last phrase starts on, else the song's first instrument, else the first
instrument file in `instruments/`; a phrase always starts on an instrument, so
with no instrument file at all, making one is refused. To put a new chain in a filled song cell,
`Delete` it, then `Enter`. A chain holds 1 to 16 chain entries, none of them
empty; removing a chain entry keeps its phrase in the song.

Typing on a song cell, or on a chain entry's phrase, searches by name in the
cell itself: the typed letters bright, the rest of the first match dim. With
several matches a list opens below, sorted by name, four at a time; `Up` /
`Down` choose, `Enter` picks, `Backspace` takes a letter back and `Esc`
cancels, leaving the cell as it was. Nothing changes until `Enter`, and a
letter that matches no name is ignored. While the cursor is on a song cell or
a phrase, the number keys type into the search.

There is one clipboard for song cells and one for chain entries; `Ctrl+V`
pastes the one for where the cursor is.

A row's markers stay with it: rows added or deleted above it move it and its
markers together. Each marker change is one `Ctrl+Z`. An empty row takes no
time, so adding one changes nothing you hear. The editor writes the markers as
keys on the row, `{ "verse", false, "drums", loop_back = true }`. A song file
that still has the retired `loop` opens read-only until `nekomata migrate`
rewrites it (see [Migrating from `loop`](migrating.md#migrating-from-loop)).

A clone is named after the original: its first characters, `_` and the lowest
free number, 8 characters in all, so `abcdefgh` clones to `abcde_01` (then
`abcde_02`, ..., `abcd_100`, up to `a_999999`), `lead` to `lead_01`, and a
clone of `abcde_01` is `abcde_02`. The clone replaces the original only in the
song cells or chain entries cloned; elsewhere the original plays on. A deep
clone copies each phrase once, so phrases the chains shared stay shared
between the copies. A rename (`Ctrl+R`: 1 to 8 of `a-z`, `0-9` and `_`;
`Enter` renames, `Esc` cancels) changes every song cell or chain entry that
names the chain or phrase. Chains and phrases nothing names stay in the song
file.

The editor never leaves a song that `song.compile` refuses. An action it
refuses changes nothing, shows nothing, and writes one line to the log: a
clone or rename on an empty song cell, a clone on the phrase screen, removing
or cutting a chain's last chain entry, a 17th chain entry, a clone with no
free name left, a chain or phrase rename to a name in use or one outside the rules, a move
past either end, and a marker that would leave a loop with no chain in it. The phrase screen's refusals are logged the same way. A
paste cut short logs how many song cells or chain entries
it dropped.

`Space` plays the whole song, as `song.play` would, from the top, or with
`Shift+Space` from the cursor's row: each track with a chain on that row starts
there, and the others stay silent, as `song.play(handle, row)` plays it. Each
track's row is lit as it plays, and the song grid's cursor follows the row
the song is on, back to a loop start at a loop back. Opening a chain or a
phrase doesn't place it in the song, and `Space` on the chain pane or the
phrase screen plays just that chain or phrase, looping, so a song can be
written from the bottom up.

## Phrase screen

![The Song tab's phrase screen with the band example's bass phrase open: its chain on the left, the step grid of notes, step volumes, step commands and instruments, and the step under the cursor described below](https://raw.githubusercontent.com/nekomata-engine/nekomata/main/docs/images/songs-phrase.png)

- **Header:** the song file, the phrase on screen, encoders for the phrase's
  steps per beat and length and the song's bpm (they work like the
  [instrument editor's](instrument-editor.md) knobs), the
  piano's octave, and the phrase's starting INSTRUMENT: click it for the next
  instrument, right-click for the one before. Click `<` or `>` beside SONG, or
  press `Ctrl+PageUp` / `Ctrl+PageDown`, to open the song file before or after.
- **Chain** (left): the chain the phrase was opened from, with its track and
  row, and the chain entry on screen lit. Click a chain entry, or press
  `PageUp` / `PageDown`, to put its phrase on screen. `F` turns **Follow** on
  or off: with Follow on, while the song plays, the screen tracks the chain
  and chain entry its track is playing. `Ctrl+N` makes a new phrase, named
  `01`, `02`, ... in turn, 16 rests long, on the instrument the phrase on
  screen starts on, and adds a chain entry playing it after the one on
  screen, which it lights (a 17th chain entry is refused). `Ctrl+R`
  renames the phrase on screen (1 to 8 of `a-z`, `0-9` and `_`), and every
  chain entry that plays it follows.
- **Step list** (middle): one row per step, each a step cell (note, step
  volume, and the three command columns `CMD`, `CMD2`, `CMD3`), then the
  instrument the step plays. A command that loses to one of its type to its
  right is dimmed: it doesn't play. An
  instrument the step names itself is bright; one it keeps from a step before,
  or from the phrase, is dimmed. Beat lines follow the phrase's steps per beat.
- **Step panel** (bottom): the step under the cursor, its beat, where its
  instrument comes from, and the command in the column under the cursor
  (else the first) with a line of help.

Writing is always on; there is no edit mode. The keys:

| Key                           | Does                                                              |
| ----------------------------- | ----------------------------------------------------------------- |
| Arrows                        | move the cursor; Left/Right step through note, volume, each command column's type and value, left to right, and instrument |
| Piano keys                    | write a note and play it on the step's instrument; the cursor moves down |
| `[` / `]`                     | piano octave down / up                                            |
| `Backspace`                   | write a rest                                                      |
| `` ` ``                       | write a tie                                                       |
| digits (volume)               | type the step volume, three digits (`050` is 0.5)                 |
| letters (command type)        | narrow the step commands the step allows; the last one left is written |
| hex digits (command value)    | type the command's value, two digits                              |
| `Enter`                       | insert a step (the last wraps to the cursor); writes what's typed |
| `Delete`                      | delete the step; on a command column or the instrument, clear that |
| `Ctrl+arrows`                 | transpose the note, move the volume, cycle the command type, move its value, or pick the step's instrument |
| `Ctrl+I`                      | interpolate the column under the cursor (volume or a command column) between the steps around the cursor |
| `Ctrl+Z` / `Ctrl+Shift+Z`     | undo / redo                                                       |
| `Space`                       | play the phrase alone, and stop it                                |
| `F`                           | Follow on / off                                                   |
| `Esc`                         | back to the chain pane                                            |

A step's instrument is picked from the instruments the song links, then the
instrument files in `instruments/` it doesn't link yet; picking one of those
links it in the song's `instruments` under its file name. A step with no
instrument keeps the one before it.

Changing a phrase's steps per beat keeps its steps: the phrase plays them
faster or slower. Shortening a phrase drops the steps past its new end (undo
brings them back, and so does lengthening it again in the same drag).

`Ctrl+I` ramps the column under the cursor. It takes two anchors: the nearest
step at or above the cursor holding a value in that column, and the next step
below holding one. On a command column both must hold a command of one type
(`TBR10` and `TBR40`): the steps between get that type, values in a straight
line from one to the other (`TBR1C`, `TBR28`, `TBR34`), except those whose
kind doesn't take it (a `PSL` skips ties and rests). On the volume part a note
or a tie with a step volume is an anchor, and the bare ties between get
volumes, so a note fades out over its ties. One `Ctrl+I` is one undo. Without
two anchors, with two command types, or with no step between to fill, it
changes nothing and says why.

`Space` plays the phrase on its own, as `song.play` plays it inside a song: at
the song's bpm, on its instruments, looping. Undo covers every edit, one
history for the whole song file, both screens. `Ctrl+D` (clone) is refused on
this screen.

The tab [saves](tools.md) the whole file on every change, with the
header comment `-- Song file written by the nekomata song editor.`: phrases as
token arrays, a step that names an instrument as
`{ note = "C4", instrument = "lead" }`. A song file that isn't plain data, or
that `song.compile` refuses (changed outside the tool), opens read-only: one red
line, `read-only: <reason>`, with the song still drawn and every edit refused.
It opens again for editing when the file changes on disk.

## Bouncing songs

`nekomata bounce --song <name>` plays `songs/<name>.lua` once through and
writes it to `bounces/<name>/mix.wav`, to hear it outside the engine, finish
it in another program or hand it to someone:

```sh
nekomata bounce --song theme                 # the project in .
nekomata bounce path/to/game --song theme --wet
nekomata bounce --song theme --row 4         # from row 4 on
nekomata bounce --song theme --loop          # just its loop, in loop.wav
nekomata bounce --song theme --tracks        # and a file for each track
```

- The song plays from its first row as its [row markers](songs.md) say, and ends
  at the first loop back or stop it reaches, or after its last row. Its notes
  are released there, and the file ends once the sound has died away, or 10
  seconds later. `--row <n>` starts at row `n`, counted from 0 as
  `song.play(handle, row)` counts it: that is how to bounce a section only
  `song.jump` reaches.
- The file is stereo, with every pan kept, 16-bit PCM at 48 kHz, as loud as
  the game plays the song. It is dry unless `--wet` adds the
  [sends](tools.md#sends), as the project's `sends.lua` sets them.
- `--loop` writes the song's loop on its own, to `loop.wav` in place of
  `mix.wav`: the rows from the loop start to the loop back, without what comes
  before them. It is the loop's second time round, cut at its exact length, so
  what was still ringing at the end of the first is heard at the start, and a
  player that loops the file repeats it without a gap. With `--row <n>` it is
  the first loop reached from row `n`. A song that reaches no loop back has no
  loop to write.
- `--tracks` also writes `track_1.wav` to `track_8.wav`, one for each track
  that sounds, numbered as the Song tab's T1 to T8, to finish the mix in a
  DAW. Each is the whole song with the other tracks left out, so the files
  line up at their start; with `--loop`, each is that track's part of the loop.
  They are always dry, also when `--wet` gives the mix its sends. A track that
  makes no sound gets no file, and one an earlier bounce wrote for it is
  removed. Played together, the tracks don't add up exactly to the mix: the
  engine softly rounds off the peaks of everything it plays at once, so a loud
  mix is rounder than its tracks.
- `CHA` steps play the same way in every bounce of a song. `--seed <n>` draws
  other dice (the seed is 1 unless set). In the game they stay random.
- Bouncing again overwrites the file. One of the same name that a bounce didn't
  write is skipped and left as it is; `--force` overwrites it.
- A song that doesn't compile, makes no sound, plays for more than an hour, or
  has an instrument or sample that can't be read isn't bounced, and the command
  says why.
- `--song` doesn't go with an instrument's name, `--note` or `--hold`.

The [Song tab](#arrangement-screen)'s Bounce button makes the same `mix.wav`,
without options.

The game never loads anything in `bounces/`, and `nekomata export` leaves the
folder out. To stream a bounced song in the game, copy it to `music/`. The
`.gitignore` of `nekomata init` leaves the folder out of git too, since the
files can be made again.
