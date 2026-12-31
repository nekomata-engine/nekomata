# Songs

`song` plays music made of notes, on the instruments of the [synth](synth.md). A
song is a Lua table. You can write it by hand, or in the tools window's
[song editor](song-editor.md), which saves it as a file in `songs/` that you
`require`. For music from audio files, see [Music files](sound-files.md).

The parts of a song, from small to large:

- A **step** is a note, a rest or a tie.
- A **phrase** is a list of steps for one track, with its own speed and
  instrument.
- A **chain** is a list of phrases, played one after the other.
- A **row** has a place for a chain on each **track**, up to 8. This place is a
  **song cell**. The tracks of a row play at the same time.
- A **song** is a list of rows, played from top to bottom.

```lua
local TUNE = {
  bpm = 100,
  instruments = {
    bass = { model = synth.VA, morph = 1, decay = 120 },
    lead = { model = synth.VA, shape = synth.ADSR, volume = 0.35 },
  },
  phrases = {
    -- Two steps a beat for the bass, three for the lead.
    ["01"] = { steps = "A2, -, E2, -", steps_per_beat = 2, instrument = "bass" },
    ["02"] = {
      -- The last step plays the bass, and so would any after it.
      steps = {
        "A4", "C5", { note = "E5", cmd = "ARP37" },
        "&", "-", { note = "G4", instrument = "bass" },
      },
      steps_per_beat = 3,
      instrument = "lead",
    },
  },
  chains = {
    -- The bass, then the same five semitones up: four beats.
    ["01"] = { "01", { phrase = "01", transpose = 5 } },
    -- Two beats.
    ["02"] = { "02" },
  },
  rows = {
    -- Four beats, as long as chain 01. Chain 02 plays twice.
    { "01", "02" },
    -- Track 1 rests for two beats. Then the song goes back to the first row.
    { false, "02", loop_back = true },
  },
}

TuneStale = true -- a live reload or a reset runs this line again

function _update()
  if TuneStale then
    Tune = song.compile(TUNE)
    song.play(Tune)
    TuneStale = false
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  local _, _, step = song.position(Tune, 1)
  if step then gfx.text("lead step " .. step, 4, 4, gfx.COLOR_WHITE) end
end
```

A live reload and a [reset](live-reload.md#reset) stop every song, and the
handles from before stop working. That's why the example compiles its song in
`_update` when `TuneStale` is set.

## Writing a song

`song.compile(data)` checks a song and returns its handle, an integer. A mistake
in the song raises an error here, not while it plays: see [Errors](#errors).

The fields of `data`:

- `bpm`: beats per minute (default `120`).
- `instruments`: the instruments by name. Each has the fields that `synth.sfx`
  takes, and is often `require("instruments.<name>")`, an instrument file.
- `phrases`: the phrases by name. The fields of a phrase:
  - `steps`: see [Steps](#steps).
  - `steps_per_beat`: how many steps a beat has (default `4`).
  - `instrument`: the name of the instrument it starts on. You can leave it out
    when the first step [names one](#an-instrument-per-step).
- `chains`: the chains by name. A chain is a list of 1 to 16 entries. An entry is
  a phrase's name, or `{ phrase = "01", transpose = 5 }`. `transpose` moves each
  note of the phrase up or down by whole semitones (default `0`).
- `rows`: the rows. A row is a list of up to 8 song cells, one for each track from
  the left. A cell is a chain's name, or `false` (or `""`) when it's empty. A row
  can also have [row markers](#row-markers).

The name of a phrase or a chain has 1 to 8 characters: `a-z`, `0-9` and `_`.

## Playing a song

Rows, tracks, chain entries and steps count from 0 in these functions.

- `song.play(handle, row)` starts a song at once, from row `row` or from the first
  one. A song that already plays goes on as it was. At most 8 songs play at the
  same time: one more doesn't start, and logs a warning.
- `song.jump(handle, row)` moves a playing song to row `row` when the current row
  ends, so that the music changes on the beat. It wins over the current row's
  `loop_back` and `stop`. The markers of the new row work as usual. A second jump
  before the row ends replaces the first one. It does nothing when the song isn't
  playing.
- `song.stop(handle)` stops a song and releases its voices.
- `song.stop_all()` stops every song.
- `song.row(handle)` returns the row the song is on, which is the same for every
  track. Use it to follow the song's sections. It returns nothing before the song
  plays and after it has ended.
- `song.position(handle, track)` returns where a track is: the row, the entry of
  that row's chain, and the step of that entry's phrase. `track` is 0 to 7. Use it
  to move something in time with the music.
  - The step is the one that started last, also when a
    [`DEL`](step-commands.md#del-delay) delays what it plays or a
    [`HOP`](step-commands.md#hop-go-to-the-next-phrase) started the phrase in its
    middle.
  - A silent track returns `row, nil, nil`. A track is silent when its song cell
    is empty, or after a `HOPFF`.
  - It returns nothing before the song plays, after it has ended, and for a
    handle that no longer works.

You can call `song.row` and `song.position` in every frame.

`song.play` and `song.jump` raise an error for a row that the song doesn't have
(`song.jump: row 4 is past the song's 3 rows (0 to 2)`).

A handle works until the song is stopped or has ended. To play the song again,
compile it again.

## Row markers

Without markers, a song plays its rows once and stops after the last one. A
**row marker** changes what happens at the end of its row. It is a key in the
row's table, next to the song cells:

- `loop_back = true`: go back to the nearest `loop_start` in this row or above it,
  or to the first row when there is none.
- `loop_start = true`: the row that a `loop_back` goes to.
- `stop = true`: end the song.

```lua
rows = {
  { "intro", "pad" },                       -- plays once
  { "verse", "drums", loop_start = true },
  { "chorus", "drums", loop_back = true },  -- back to the verse
},
```

A song can have several loops, for example one for each part of a level. The
[`sections` example](https://github.com/nekomata-engine/nekomata/tree/main/examples/sections)
has an intro, two loops and an ending, and switches between them with
`song.jump`.

## How long a row lasts

A row lasts as long as its longest chain, counted in beats. A shorter chain starts again until the
row ends, and is cut off there. An empty song cell is silent for the whole row,
so a track can start later or pause for a few rows. A row with only empty song
cells takes no time.

A [`HOP`](step-commands.md#hop-go-to-the-next-phrase) step command can shorten a
chain, and with it the row.

## Steps

A phrase's `steps` is a **step string**, with commas between the steps:

```lua
steps = "A3, C#4, &, -"
```

- A note: its letter, `#` or `b` if it has one, and its octave, as in `"A3"`,
  `"C#4"` or `"Db4"`. It starts the instrument again.
- `"&"` is a **tie**: the note before it goes on.
- `"-"` is a **rest**: the note before it is released.

Or `steps` is a list, in which a step can also be a table:

```lua
steps = { "A3", { note = "C4", volume = 0.5, cmd = "PSL03" }, "&", "-" }
```

The fields of a step table:

- `note`: a note, `"&"` or `"-"`, as above.
- `volume`: a number from `0` to `1`, multiplied with the instrument's volume. A
  step can't be louder than its instrument. For accents, give the instrument the
  loudest level and the other steps a lower `volume`.
  - On a note, it holds for that note.
  - On a tie, it changes the volume of the note that goes on, over about 5 ms. A
    row of ties can fade a long note this way. It does nothing when there is no
    note to hold: on a first step, or after a rest.
- `cmd`, `cmd2` and `cmd3`: up to three [step commands](step-commands.md), for
  slides, arpeggios, delays and more.
- `instrument`: see [below](#an-instrument-per-step).

A tie holds a note only as long as its instrument sounds. For long notes, use an
instrument with `shape = synth.ADSR`.

To glide from one note to the next, use the
[`PSL`](step-commands.md#psl-glide) step command on the second one. The
[`glide` example](https://github.com/nekomata-engine/nekomata/blob/main/examples/glide.lua)
plays two lines with it.

## An instrument per step

A step table can name one of the song's instruments:

```lua
{ note = "G4", instrument = "bass" }
```

This step and the ones after it play the instrument, until a step names another.
When a phrase starts again, or another phrase starts, it starts on its own
`instrument`. So a phrase always sounds the same, whatever played before it.

- A tie goes on with the note before it, on that note's instrument. A rest or a
  tie can name an instrument too, for the notes after it.
- A `PSL` into a note on another instrument glides with a new voice.

## Timing and volume

- Each track plays its phrase at the phrase's own `steps_per_beat`. In one song, a
  phrase with 2 is half as fast as one with 4, and one with 3 plays triplets.
- All tracks start each row at exactly the same time, and meet on every beat. In a
  chain, each phrase starts exactly where the one before it ended, also when
  their speeds differ.
- A [`TPO`](step-commands.md#tpo-tempo) step command changes the tempo of the
  whole song.
- Songs follow the audio, not the frame rate, so a slow frame doesn't disturb
  them.
- The pause menu's Music slider sets their volume, and the pause menu pauses them.

To play notes with `synth.sfx` or `synth.music` yourself, `util.note(name)` gives
the frequency of a note's name, and `util.midi_to_freq(midi)` that of a MIDI note
number.

## Errors

The error of `song.compile` says what is wrong and where, for example
`phrase '02': step 3: ...`, `chain '01': entry 2: unknown phrase '03'` or
`row 1, track 2: unknown chain '04'`. Rows, tracks, entries and steps count from 1
in these. Only in an error about a row's marker or another of its keys does the
row count from 0, as in `song.play`.

These are errors:

- A phrase, chain or instrument that the song doesn't have
  (`phrase '02': step 6: unknown instrument 'bas'`), or a sample without a file.
- A name of a phrase or chain that isn't allowed.
- A `bpm` or `steps_per_beat` that isn't above 0.
- A phrase without steps, or without an instrument for its first step.
- A note, `volume` or step command that isn't allowed.
- A chain without entries or with more than 16, or a `transpose` that isn't a
  whole number.
- A song without rows, or a row of more than 8 tracks.
- An unknown key in a row, or a marker that isn't `true` or `false`.
- A `loop_back` when no row of its loop has a chain.
- The older fields `loop` in a song and `slide` in a step. `nekomata migrate`
  replaces them: see [Migrating from `loop`](migrating.md#migrating-from-loop) and
  [Migrating from the step slide](migrating.md#migrating-from-the-step-slide).
