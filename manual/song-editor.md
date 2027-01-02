# Song editor

The song editor is a tracker, à la Dirtywave M8. It is the Song tab of the
[tools window](tools.md), and it writes the song files under `songs/`, which a game
plays with [`song`](songs.md). It has two screens. The **arrangement
screen** lays out the song: which chain each track plays, and which phrases each
chain holds. The **phrase screen** shows one phrase, step by step.

A new song needs an instrument, so make one in the
[instrument editor](instrument-editor.md) first.

1. Run `nekomata tools path/to/my_game` and click the **Song** tab.
2. Press **Ctrl+Shift+N**, type a name and press **Enter**. This makes
   `songs/<name>.lua`.
3. Press **Enter** three times. The first makes a chain with a phrase in the song
   cell under the cursor, the second goes to the chain, and the third opens the
   phrase on the phrase screen.
4. Write notes with the piano keys: **Z** to **M** is one octave. **Space** plays the
   phrase in a loop, and stops it.
5. Press **Escape** twice to go back to the song grid. **Space** there plays the
   song.

**Enter** always goes one level down, from a song cell to the chain pane to the
phrase screen, and **Escape** one level up. Every change is
[saved at once](tools.md#how-changes-are-saved).

## Song files

These work on both screens:

| Key                             | Does                                                 |
| ------------------------------- | ---------------------------------------------------- |
| **Ctrl+Shift+N**                | Saves a new song file, `song_<n>`, and starts renaming it |
| **Ctrl+Shift+R**                | Renames the open song file. So does a click on its name under SONG |
| **Ctrl+Shift+Delete**           | Deletes the open song file. So does **Del** under SONG |
| **Ctrl+PgUp** / **Ctrl+PgDn**   | Opens the song file before / after. So do **<** and **>** beside SONG |
| **Ctrl+Z** / **Ctrl+Shift+Z**   | Undoes / redoes. There is one history for the whole file |

- **Rename:** **Enter** renames, and **Escape** keeps the name. A name takes letters,
  digits, `_` and `-`. A name another song file has is refused: a toast says so, and
  the name stays open to fix. **Ctrl+Z** still undoes what you did before the rename.
- **Delete:** the first press only asks. Press again within 3 seconds to delete the
  file. The next song file opens. After the last one, the tab says there are no song
  files. A delete can't be undone.
- Neither changes `require("songs.<name>")` calls in your game code. A toast reminds
  you to fix them.

A song file that isn't plain data, or that `song.compile` refuses, opens read-only.
A red line, `read-only: <reason>`, says why. The song is still drawn, and every edit
is refused until the file changes on disk. A file with the retired `loop` stays
read-only until `nekomata migrate` rewrites it: see
[Migrating from `loop`](migrating.md#migrating-from-loop).

Both headers end with **SPACE**, the [space](reverb-delay-pan.md#spaces) open in the
[Sends tab](tools.md#sends). The song is heard through it here, and a click on it
opens that tab. A song has no sends of its own: in the game it plays through the
space the game has switched to.

## Arrangement screen

![Nekomata tools window on the Song tab, arranging the band example's chorus: five tracks each starting a chain, the bass chain on the right and the song overview below](https://raw.githubusercontent.com/nekomata-engine/nekomata/main/docs/images/tools.png)

- **Header:** the song file, the song's bpm (an [encoder](tools.md#encoders), a round
  dial), what is playing, **Bounce** and **CLEAR UNUSED**. While the song plays, it
  shows the play time and the current tempo.
- **Song grid** (left): one line per row, and one **song cell** for each of the 8
  tracks, which names a chain or is empty. Above each track is the row it is playing.
  There is no row limit: the grid scrolls past the last filled row, and the empty
  rows after it aren't written.
- **Chain pane** (right): the chain under the cursor, one line per **chain entry**
  (its phrase and transpose), then an empty line for adding one. A chain holds 1 to
  16 chain entries, none of them empty.
- **Song overview** (bottom): the song in time order. See
  [Song overview](#song-overview).

| Key                               | On the song grid                          | On the chain pane                    |
| --------------------------------- | ----------------------------------------- | ------------------------------------ |
| Arrows                            | Move the cursor                           | Move the cursor; **Left** / **Right** pick phrase or transpose |
| **Enter**                         | Opens the chain in the chain pane. On an empty song cell, makes a chain with a new phrase | Opens the phrase on the phrase screen. On the empty line, adds a chain entry with a new phrase |
| **Escape**                        | Drops the selection                       | Drops the selection, else goes back to the song grid |
| **Ctrl+Left** / **Ctrl+Right**    | Pick the chain by name, one at a time     | Pick the phrase one at a time, or transpose by 1 semitone |
| **Ctrl+Up** / **Ctrl+Down**       | Pick the chain by name, 5 at a time       | Pick the phrase 5 at a time, or transpose by 12 semitones |
| Letters, digits, `_`              | [Search](#searching-by-name) the chains   | Search the phrases, on the phrase column |
| **Delete**                        | Clears the song cells; nothing shifts     | Removes the chain entries and closes the gap |
| **Insert**                        | Adds an empty row at the cursor and pushes the rows below down | Copies the chain entry with its transpose and pushes the rest down |
| **Ctrl+Delete**                   | Deletes the selection's rows and moves the rows below up | |
| **Ctrl+L** / **Ctrl+B** / **Ctrl+E** | Turn loop start / loop back / stop on or off on the cursor's row | |
| **Shift** + arrows                | Select a rectangle of song cells          | Select chain entries (**Up** / **Down**) |
| **Ctrl+C**                        | Copies                                    | Copies                               |
| **Ctrl+X**                        | Cuts; nothing shifts                      | Cuts and closes the gap              |
| **Ctrl+V**                        | Pastes over what is there, down and right, up to track 8 | Pastes over what is there, down, up to line 16 |
| **Alt+Up** / **Alt+Down**         | Move the song cells a row, swapping with what they pass | Move the chain entries a place, swapping likewise |
| **Ctrl+D**                        | Clones each distinct chain the song cells name | Clones the chain entries' phrases |
| **Ctrl+Shift+D**                  | Deep clone: the chains and each distinct phrase they play | As **Ctrl+D**        |
| **Ctrl+R**                        | Renames the chain everywhere              | Renames the phrase everywhere        |
| **Space**                         | Plays the song from the top, and stops    | Plays the chain alone in a loop, and stops |
| **Shift+Space**                   | Plays the song from the cursor's row, and stops | As **Space**                   |

Song cells and chain entries have a clipboard each. **Ctrl+V** pastes the one for
where the cursor is.

**Playing.** From the cursor's row, each track with a chain on that row starts there
and the others stay silent, as with `song.play(handle, row)`. Each track's row is lit
as it plays. The song grid's cursor follows the song, also back to a loop start. A
chain or a phrase plays alone even when nothing in the song uses it, so you can write
a song from the bottom up.

### Row markers

Beside each row's number are its [row markers](songs.md#row-markers): `[` loop start, `]` loop
back, `■` stop. Click a marker's place to turn it on or off on that row, or use its
key. A song with no markers stops after its last row. For a song that loops, put a
loop back on its last row.

A marker stays with its row when you add or delete rows above it. It also moves with
**Alt+Up** / **Alt+Down** when the selection covers all 8 tracks. Each marker change
is one undo step. The file holds markers as keys on the row:
`{ "verse", false, "drums", loop_back = true }`. An empty row takes no time, so
adding one changes nothing you hear.

### Chains and phrases

New chains and phrases take the next free name: `01`, `02` and so on. A new phrase is
16 rests long. It starts on the instrument the chain's last phrase starts on, else
the song's first instrument, else the first file in `instruments/`. Without any
instrument file, no phrase can be made. To put a new chain in a filled song cell,
press **Delete**, then **Enter**.

- **Clone:** the clone replaces the original only in the song cells or chain entries
  you cloned. A deep clone copies each phrase once, so the copies share the phrases
  the originals shared.
- **A clone's name** is the start of the original's name, `_` and the lowest free
  number, 8 characters at most. `lead` clones to `lead_01`, and `lead_01` to
  `lead_02`. `abcdefgh` clones to `abcde_01`, then `abcde_02`, later `abcd_100`, up
  to `a_999999`.
- **Rename:** a name has 1 to 8 of `a-z`, `0-9` and `_`. **Enter** renames, and
  **Escape** cancels. Every song cell or chain entry with the old name changes.
- **CLEAR UNUSED** removes the chains no song cell names and the phrases no placed
  chain plays. It shows how many there are (`2 ch 5 ph`, or a dimmed `none`). Until
  then they stay in the file, also a phrase whose chain entry you remove. The song
  plays the same after, and one **Ctrl+Z** puts them back. If the phrase on the
  phrase screen goes, that screen shows the song's first.

### Searching by name

Type on a song cell, or on a chain entry's phrase, to search by name. The cell shows
the typed letters bright and the rest of the first match dim. With several matches, a
list opens below, sorted by name, four at a time.

| Key               | While searching                                        |
| ----------------- | ------------------------------------------------------ |
| **Up** / **Down** | Choose a match                                         |
| **Enter**         | Picks it. Nothing changes until then                   |
| **Backspace**     | Takes a letter back                                    |
| **Escape**        | Cancels, and leaves the cell as it was                 |

A letter that matches no name is ignored.

### Song overview

The overview has one lane per track, with the rows lined up across the lanes. A row
is as long as its longest chain, and a line marks where it starts. The cursor's song
cell is outlined.

- Click a place to move the song grid's cursor, the chain pane and the phrase screen
  to the step playing there. The mouse wheel scrolls a song too long to fit.
- Each chain entry's phrase is a block in its chain's color, as long as its steps
  last at its own steps per beat. Its notes are marked when there is room.
- A shorter chain repeats to fill its row and is cut off at the row's end. An empty
  song cell leaves its lane blank for the row. An all-empty row takes no time.
- `HOP` is followed: a chain whose last entry hops starts over at that step. After a
  `HOPFF`, the lane is blank until the row ends.
- Row markers are followed: the overview ends at a stop or after the last row. It
  follows a loop back to its loop start once, and brackets each pass along the foot
  of the ruler.
- The ruler gives the play time at each bar, and counts every `TPO` on the way.
- While the song plays, a line marks the playhead. The overview turns a page to keep
  it in sight, also after a loop back and a `song.jump`. Played from the cursor's
  row, the overview starts at that row.

### Refused edits

The editor never leaves a song that `song.compile` refuses. An edit it refuses
changes nothing, shows nothing, and writes one line to the log:

- a clone or a rename on an empty song cell, or a clone on the phrase screen;
- removing or cutting a chain's last chain entry, or adding a 17th;
- a clone with no free name left, or a chain or phrase name that is in use or breaks
  the rules;
- a move past either end;
- a marker that would leave a loop with no chain in it.

Refusals on the phrase screen are logged the same way. A paste that is cut short logs
how many song cells or chain entries it dropped.

## Phrase screen

![The Song tab's phrase screen with the band example's bass phrase open: its chain on the left, the step grid of notes, step volumes, step commands and instruments, and the step under the cursor described below](https://raw.githubusercontent.com/nekomata-engine/nekomata/main/docs/images/songs-phrase.png)

- **Header:** the song file, the phrase, [encoders](tools.md#encoders) for the phrase's
  steps per beat and length and the song's bpm, the piano's octave, and the phrase's
  starting INSTRUMENT. Click INSTRUMENT for the next one, right-click for the one
  before.
- **Chain** (left): the chain the phrase was opened from, with its track and row. The
  chain entry on screen is lit. Click another to put its phrase on screen.
- **Step list** (middle): one line per step, with its note, step volume, three command
  columns (`CMD`, `CMD2`, `CMD3`) and the instrument it plays. A command that loses to
  one of its type to its right is dimmed: it doesn't play. An instrument the step
  names itself is bright. One it keeps from a step before, or from the phrase, is
  dimmed. Beat lines follow the phrase's steps per beat.
- **Step panel** (bottom): the step under the cursor, its beat, where its instrument
  comes from, and the command in the column under the cursor (else the first) with a
  line of help.

You can always write: there is no edit mode.

| Key                           | Does                                                      |
| ----------------------------- | --------------------------------------------------------- |
| Arrows                        | Move the cursor. **Left** / **Right** go through note, volume, each command column's type and value, and instrument |
| **Z** to **M**, **Q** to **U** | On the note: write a note, play it on the step's instrument and move down. The keys are the [instrument editor's piano](instrument-editor.md#keys) |
| `[` / `]`                     | Piano octave down / up                                    |
| **Backspace**                 | Writes a rest. While you type a volume or a command, takes a character back |
| `` ` ``                       | Writes a tie                                              |
| Digits                        | On the volume: type it, three digits (`050` is 0.5)       |
| Letters                       | On a command type: narrow the [step commands](step-commands.md) the step allows. The last one left is written |
| Hex digits                    | On a command value: type it, two digits                   |
| **Enter**                     | Inserts a step (the last step moves to the cursor). While you type a value, writes it |
| **Delete**                    | Deletes the step. On a command column or the instrument, clears that |
| **Ctrl** + arrows             | Transpose the note, move the volume, change the command's type or value, or pick the step's instrument |
| **Ctrl+I**                    | [Interpolates](#interpolating) the volume or command column under the cursor |
| **Space**                     | Plays the phrase alone in a loop, and stops it            |
| **PgUp** / **PgDn**           | Shows the chain entry before / after. With no chain open, the song's phrase before / after |
| **F**                         | Turns **Follow** on or off, except on a command column, where letters type a command |
| **Ctrl+N**                    | Makes a new phrase and adds a chain entry playing it after the one on screen |
| **Ctrl+R**                    | Renames the phrase, also in every chain entry that plays it |
| **Escape**                    | Drops what you are typing, else goes back to the chain pane |

- With **Follow** on, while the song plays, the screen shows the chain and the chain
  entry its track is playing.
- A phrase made with **Ctrl+N** is 16 rests long, and starts on the instrument the
  phrase on screen starts on.
- A step's instrument is picked from those the song links, then from the files in
  `instruments/` it doesn't link yet. Picking one of those links it in the song's
  `instruments` under its file name. A step with no instrument keeps the one before
  it.
- Changing the steps per beat keeps a phrase's steps, and plays them faster or slower.
- Shortening a phrase drops the steps past its new end. Undo brings them back, and so
  does lengthening it again in the same drag.
- The phrase plays as `song.play` plays it inside the song: at the song's bpm, on its
  instruments.
- The file starts with the comment `-- Song file written by the nekomata song editor.`
  and holds phrases as token arrays. A step that names an instrument is
  `{ note = "C4", instrument = "lead" }`.

### Interpolating

**Ctrl+I** fills the steps between two others in the column under the cursor. It
starts from the nearest step at or above the cursor with a value there, and ends at
the next step below with one.

- **On a command column,** both must hold a command of one type, such as `TBR10` and
  `TBR40`. The steps between get that type, with values in a straight line: `TBR1C`,
  `TBR28`, `TBR34`. Steps whose kind doesn't take the command are left out: a
  [`PSL`](step-commands.md#psl-glide) skips ties and rests.
- **On the volume,** it goes between two notes, or ties with a step volume. A note
  without a volume counts as 1. The ties between that have no volume get one, so a
  note fades out over its ties.

One **Ctrl+I** is one undo step. Without two such steps, with two command types, or
with no step between to fill, it changes nothing and says why.

## Bouncing songs

A bounce writes a song to a WAV file, to hear it outside the engine, finish it in
another program or hand it to someone. In the editor, press **Bounce** on the
arrangement screen: it writes `bounces/<song>/mix.wav`, dry, and a toast says what was
written, or why nothing was. On the command line, `nekomata bounce --song <name>` does
the same, with options:

```sh
nekomata bounce --song theme                 # the project in .
nekomata bounce path/to/game --song theme --wet
nekomata bounce --song theme --row 4         # from row 4 on
nekomata bounce --song theme --loop          # just its loop, in loop.wav
nekomata bounce --song theme --tracks        # and a file for each track
```

- The song plays once, from its first row, as its [row markers](songs.md#row-markers)
  say. It ends at the first loop back or stop, or after its last row. Its notes are
  released there, and the file ends once the sound has died away, or 10 seconds later.
- The file is stereo, with every pan kept, 16-bit PCM at 48 kHz, as loud as the game
  plays the song.
- `--wet` adds the [sends](tools.md#sends), as the project's `sends.lua` sets them.
- `--row <n>` starts at row `n`, counted from 0 as in `song.play(handle, row)`. Use it
  for a section only `song.jump` reaches.
- `--loop` writes only the song's loop, to `loop.wav` in place of `mix.wav`: the rows
  from the loop start to the loop back. It is the loop's second time round, cut at its
  exact length. What still rings at the end of the first is heard at the start, so a
  player that loops the file repeats it without a gap. With `--row <n>`, it is the
  first loop reached from row `n`. A song that reaches no loop back has no loop to
  write.
- `--tracks` also writes `track_1.wav` to `track_8.wav`, to finish the mix in a DAW.
  The numbers are the Song tab's T1 to T8.
  - Each file is the whole song with the other tracks left out, so the files line up
    at their start. With `--loop`, each is that track's part of the loop.
  - They are always dry, also with `--wet`.
  - A track that makes no sound gets no file, and one an earlier bounce wrote for it
    is removed.
  - Played together, they don't add up exactly to the mix. The engine softly rounds
    off the peaks of everything it plays at once, so a loud mix is rounder.
- `--seed <n>` changes what the `CHA` steps do. They play the same way in every bounce
  with the same seed, which is 1 unless set. In the game they stay random.
- `--force` overwrites a file of the same name that a bounce didn't write. Without it,
  that file is skipped. A bounce always overwrites its own.
- A song that doesn't compile, makes no sound, plays for more than an hour, or has an
  instrument or sample that can't be read isn't bounced. The command says why.
- `--song` doesn't go with an instrument's name, `--note` or `--hold`.

The game never loads anything in `bounces/`, and `nekomata export` leaves the folder
out. To stream a bounced song in the game, copy it to `music/`. The `.gitignore` of
`nekomata init` leaves the folder out of git too, since you can make the files again.
