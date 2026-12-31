# Songs

Synth music arranged as a **song** (ADR 0028): rows by up to 8 **tracks**,
where each cell names a **chain** or is empty, a chain is a list of
**phrases**, and a phrase is one track's steps with its own step rate and
instrument. A song is written as data, the same shape a song file under
`songs/` holds. Songs play on the **Music** bus (the pause-menu Music
slider), keep time with the audio rather than the frame rate, and pause with
the pause menu. The tools window's [Song tab](song-editor.md) writes song files you
`require`.

Rows line up in time (ADR 0036): every track plays the same row at the
same time. A track plays its chain's entries in turn, each phrase
transposed by its entry's `transpose`. A row lasts as long as its longest
chain, in beats; a shorter chain starts again to fill the row and is cut
off where the row ends. An empty song cell is silence for its row, so a
track can come in late or drop out for a few rows, and a row of empty song
cells takes no time.

Each row can carry **row markers**, keys on its table beside its song cells,
acting at the row's end: `loop_start = true` marks where a loop goes back
to, `loop_back = true` sends play to the nearest loop start at or above
it (or to row 0 without one), and `stop = true` ends the song. Without a
marker play goes on to the next row, and after the last row the song
stops. Several loop start and loop back pairs divide a song into
sections: an intro, a loop, an ending.
[`examples/sections`](https://github.com/nekomata-engine/nekomata/tree/main/examples/sections)
plays a level song in sections and switches between them with `song.jump`.

```lua
rows = {
  { "intro", "pad" },                       -- plays once
  { "verse", "drums", loop_start = true },
  { "chorus", "drums", loop_back = true },  -- back to the verse
},
```

A song that still has the older `loop` field is an error; see
[Migrating from `loop`](migrating.md#migrating-from-loop).

```lua
local TUNE = {
  bpm = 100,
  instruments = {
    bass = { model = synth.VA, morph = 1, decay = 120 },
    lead = { model = synth.VA, shape = synth.ADSR, volume = 0.35 },
  },
  phrases = {
    -- Half-time bass under a lead in triplets.
    ["01"] = { steps = "A2, -, E2, -", steps_per_beat = 2, instrument = "bass" },
    ["02"] = {
      -- The last step plays the bass, and so would any after it.
      steps = { "A4", "C5", { note = "E5", cmd = "ARP37" }, "&", "-", { note = "G4", instrument = "bass" } },
      steps_per_beat = 3,
      instrument = "lead",
    },
  },
  chains = {
    -- The bass, then the bass a fourth up: four beats on track 1.
    ["01"] = { "01", { phrase = "01", transpose = 5 } },
    ["02"] = { "02" },
  },
  rows = {
    -- Row 1 lasts track 1's four beats, track 2's two-beat chain playing
    -- twice under it; on row 2 track 1 rests for two beats, then the
    -- song loops back to row 1.
    { "01", "02" },
    { false, "02", loop_back = true },
  },
}

TuneStale = true -- a live reload or reset re-runs this file

function _update(dt)
  if TuneStale then
    Tune = song.compile(TUNE)
    song.play(Tune)
    TuneStale = false
  end
end

function _draw()
  local _, _, step = song.position(Tune, 1)
  if step then gfx.text("lead step " .. step, 4, 4) end
end
```

- `song.compile(data)` — checks a song and returns an integer handle.
  Everything is checked here, so a mistake shows up while you develop: an
  unknown phrase, chain or instrument name, a bad step, or a row of more
  than 8 tracks is an error that names what is wrong and where (`phrase
  '02': step 3: ...`, `chain '01': entry 2: unknown phrase '03'`, `row 1,
  track 2: unknown chain '04'`).
  - `bpm` beats per minute (default `120`).
  - `instruments` maps a name to an instrument: the same fields as
    `synth.sfx` opts, often `require("instruments.<name>")` of an
    instrument file.
  - `phrases` maps a name to a phrase: `steps` (see "Steps" below);
    `steps_per_beat` (default `4`); and `instrument`, the name of the
    instrument it starts on. A step table can name one too
    (`{ note = "C4", instrument = "bass" }`): see "An instrument per step"
    below.
  - `chains` maps a name to a list of entries, each a phrase's name or
    `{ phrase = name, transpose = semitones }`; `transpose` (default `0`)
    shifts every note of the phrase, up or down.
  - `rows` is a list of rows, each a list of up to 8 song cells, left to right
    (`song.play`, `song.jump`, `song.row` and `song.position` count them
    from 0):
    a chain's name, or `false` (or `""`) for an empty one, and the row
    markers `loop_start`, `loop_back` and `stop`, each `true` or `false`.
    Another key on a row, a marker that isn't a boolean, or a loop whose
    rows hold no chain is an error naming the row.
  - A song that still has the retired `loop` field is an error naming
    `nekomata migrate` (see [Migrating from `loop`](migrating.md#migrating-from-loop)).
- `song.play(handle, row)` — starts the song at once from row `row`,
  0-based, or from its first row without one; a playing song plays on.
  At most 8 songs play at once: playing another while 8 play does nothing
  and logs a warning.
- `song.jump(handle, row)` — moves a playing song to row `row`, 0-based,
  when the row it's on ends, so a game changes section on the beat. The
  jump wins over that row's `loop_back` and `stop`, and after it the
  target row's own markers apply. A second jump before the row ends
  replaces the first. On a song that isn't playing it does nothing.
  Both `song.play` and `song.jump` raise an error on a row the song
  doesn't have (`song.jump: row 4 is past the song's 3 rows (0 to 2)`).
- `song.stop(handle)` — stops one song and releases its voices.
- `song.stop_all()` — stops every song. Live reload and reset already call
  it, and every handle is dead afterwards, so recompile (as above).
- `song.row(handle)` — the row the song is on, 0-based, the same for
  every track: nothing before it plays and once it has ended. Poll it to
  sync to a section.
- `song.position(handle, track)` — where track `track` (0 to 7, a row's
  song cells from the left) is: the song's row, the entry of that row's chain,
  and the step of that entry's phrase, all 0-based: the step that last
  started, even when a `DEL` holds back what it plays or a `HOP` started
  the phrase part-way in. Every track reports the same row. A track silent
  on its row (an empty song cell, or after a `HOPFF`) gives `row, nil, nil`;
  a song not yet played, one that has ended, or a dead handle gives
  nothing. Safe to poll
  each frame to sync visuals.

Each track plays its phrase at the phrase's `steps_per_beat` against the
song's `bpm`: a phrase at 2 steps a beat plays half-time against one at 4,
and one at 3 plays triplets. Every track starts on the same sample and
keeps time on its own, so the tracks meet exactly on every beat, and every
track starts the next row on the same sample. Once a song has ended, at a
`stop` or after its last row, its handle goes.
A chain whose phrases step at different rates stays on the beat too: each
phrase starts exactly where the one before it ended. A `TPO` step command
in any phrase sets the whole song's tempo, on every track, from its step on
(see `TPO` under step commands).

**An instrument per step.** A step table can name one of the song's
instruments: `{ note = "G4", instrument = "bass" }`. The step plays it, and
so does every step after it that names none, until a step names another.
Before the first step that names one, the phrase plays its starting
`instrument`; a phrase whose first step names one needs no starting one.
Each time a phrase starts, it starts on its own instrument again,
whichever its last pass, or the phrase before it, ended on, so a phrase
sounds the same on its own as in a song. Every note retriggers on its
instrument as usual: a tie (`"&"`) holds the note before it, on that
note's instrument, and a `PSL` glides into its note, legato on the same
instrument and from a fresh voice into another. A rest or tie can name an
instrument too, for the notes after it. An unknown name is an error naming
the step (`phrase '02': step 6: unknown instrument 'bas'`).

**Steps.** A phrase's `steps` is a **step string**: comma-separated tokens,
one per step. A token is a note in scientific pitch (`"A3"`, `"C#4"`,
`"Db4"`), a rest `"-"` (releases the voice), or a tie `"&"` (holds the
previous note). It may instead be an array of tokens, where any element can be
a step table such as `{ note = "A3", volume = 0.2, cmd = "PSL03" }`.

- A glide between notes is the `PSL` step command on the note it glides into
  (see [Step commands](step-commands.md)); `examples/glide.lua` plays a legato and a
  retriggered line. The step slide (`slide = true`) is retired: a step with
  `slide` is an error that says to run `nekomata migrate` (see
  [Migrating from the step slide](migrating.md#migrating-from-the-step-slide)).
- `volume` in a step table is the step's volume, a number from 0 to 1 that
  scales the step's instrument volume: the step plays at instrument volume ×
  step volume, so `1` (or no `volume`) plays at the instrument's level and
  turning the instrument down turns every step down with it. A step can't be
  louder than its instrument: for accents, set the instrument to the loudest
  level and the other steps below it. On a note it holds for that note. On a
  tie (`{ note = "&", volume = 0.2 }`) it changes the held note's volume from
  that step on, ramping over about 5 ms; the pitch stays put, so a run of
  ties can fade a long note. A tie with no note to hold (the first step, or
  after a rest) does nothing. A `volume` that isn't a number from 0 to 1 is
  an error naming the phrase and step.
- `cmd`, `cmd2` and `cmd3` in a step table are the step's **step
  commands**, one per **command column**, such as
  `{ note = "C4", cmd = "DEL02" }` or `{ note = "-", cmd = "KIL03" }`: see
  [Step commands](step-commands.md).
- Use `shape = synth.ADSR` on an instrument to let tied notes ring out.

`util.note(name)` and `util.midi_to_freq(midi)` expose the same pitch math
for hand-rolled `synth` scheduling.
