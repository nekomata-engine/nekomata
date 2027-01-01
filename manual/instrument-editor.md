# Instrument editor

The Instr tab of the [tools window](tools.md) makes and edits instruments by ear.
Each **instrument file** under `<project>/instruments/` holds one instrument: the
same fields as [`synth.sfx`](synth.md) takes.

![The Instruments tab with the band example's bass open: its one VA part, the amplitude envelope its first modulator draws, and the part's encoders](https://raw.githubusercontent.com/nekomata-engine/nekomata/main/docs/images/instruments.png)

1. Run `nekomata tools path/to/my_game`. It opens on the Instr tab.
2. Press **New ...** and pick a [preset](#presets) to start from, such as `fx_coin`.
3. Type a name such as `coin` and press **Enter**. This makes
   `instruments/coin.lua`.
4. Hold **Space** to hear it. Drag an **encoder**, one of the round dials, up or
   down, and press **Space** again.
5. Play it in your game: `synth.sfx(require("instruments.coin"))`.

Every change is [saved at once](tools.md#how-changes-are-saved). Song files link
instruments by the same `require`: see [Song editor](song-editor.md).

## Keys

| Key                          | Does                                                   |
| ---------------------------- | ------------------------------------------------------ |
| **Space**                    | Plays the instrument, as **Play** does                 |
| **Z** to **M**               | Piano, one octave, with the sharps on **S**, **D**, **G**, **H**, **J** |
| **Q** to **U**               | Piano, the next octave, with the sharps on **2**, **3**, **5**, **6**, **7** |
| `[` / `]`                    | Moves the piano an octave down / up                    |
| **PgUp** / **PgDn**          | Opens the file before / after                          |
| **Tab** / **Shift+Tab**      | Goes to the next bank of encoders / the one before, with the [INSTRUMENT strip](#the-instrument-strip) before the first |
| **F1** to **F5**             | Selects an encoder there, from the left                |
| **Up** / **Down**            | Turns the selected encoder                             |
| **Left** / **Right**         | Turns the selected encoder in fine steps               |
| **Shift** + arrows           | Turns the selected encoder and snaps                   |
| **L**                        | Locks or unlocks the selected encoder's value for Randomize and Mutate |
| **Ctrl+Z**                   | Undoes one change                                      |
| **Ctrl+C** / **Ctrl+V**      | Copies the selected part / pastes the copied one       |
| **Ctrl+D**                   | Duplicates the instrument                              |
| **Ctrl+R**                   | Renames the instrument file                            |
| **Enter** / **Escape**       | Accepts / cancels a name, or an encoder's exact value  |
| **Escape**                   | Closes an open list                                    |

While the list of samples is open, four keys do something else: see
[Sample parts](#sample-parts).

## Playing the instrument

- **Play**, beside the instrument's name, or **Space** plays the instrument at its
  `freq`, as `synth.sfx` plays it in the game, with every part. An ADSR instrument
  sustains while you hold either.
- The piano plays it at the keys' notes instead, and leaves `freq` unchanged. An
  ADSR note sustains while its key is held. Opening another tab lets go of every
  held note.
- Both play through the reverb and the delay, at the instrument's reverb and delay
  levels and with the settings of the space open in the [Sends tab](tools.md#sends).
  The tails ring on after the note.

Turning an encoder plays nothing. Only Randomize and Mutate play their result.

## The INSTRUMENT strip

The strip under the instrument's name holds what belongs to the whole instrument, so
it applies to both parts. It shows whichever part or bank you work on:

- **freq**, **volume** and [**pan**](reverb-delay-pan.md#pan);
- the sends: how much of the instrument feeds the
  [**reverb**](reverb-delay-pan.md#reverb) and the
  [**delay**](reverb-delay-pan.md#delay), `reverb` and `delay_send` in the file;
- the live output: what the tools window plays now.

Each of its [encoders](tools.md#encoders) has its name and value under it. The encoder
you turn or hover over, here or in a [bank](#encoders-and-banks), also shows its name
and value in large text, right of the part buttons.

To turn them from the keyboard, press **Tab** or **Shift+Tab** until a ring shows
around one of them, pick one with **F1** to **F5**, and use the arrows.

## Instrument files

The tab lists the `*.lua` files under `instruments/` and opens the first. Click
another to open it. The buttons under the list work on whole files:

- **New ...** lists the [presets](#presets). Picking one copies it under the next
  free name, such as `fx_coin_1`, opens the copy and starts renaming it. **Enter**
  takes the name you type, and **Escape** keeps `fx_coin_1`. The instrument that was
  open doesn't change. **Escape** in the list creates nothing.
- **Dup**, or **Ctrl+D**, copies the open instrument, as you hear it, to
  `<name>_copy`, opens the copy and starts renaming it. The next copies are
  `<name>_copy_2`, `_3` and so on, and a copy of `kick_copy` is `kick_copy_2`. Use
  it for a variant of a sound: the two files share nothing afterwards, and a song
  keeps playing the instrument it links. The copy has an empty undo history. Dup
  can't be undone: delete the copy instead. A read-only instrument can't be
  duplicated.
- **Delete** deletes the file after a second click. While a song file links the
  instrument, it refuses and names the songs: point them at another instrument
  first.
- **Bounce**, **Bounce all** and **WET** write instruments to WAV files: see
  [Bouncing instruments](#bouncing-instruments).

On the open instrument, with the buttons beside its name:

- **Ctrl+R** renames the file. The instrument stays open, and **Ctrl+Z** still
  undoes what you did before. Every song file that links the instrument gets the
  new name. `require("instruments.<old>")` calls in your game code don't, and a
  toast reminds you to change them.
- **Preset ...** replaces the open instrument with a [preset](#presets).
- **Undo**, or **Ctrl+Z**, takes back one change. **Revert to saved** puts back the
  instrument as it was when you opened it.

The editor opens and saves every field `synth.sfx` plays. It writes them in a fixed
order, and leaves out those that don't apply. It always writes a part's envelopes and
slide as [modulators](#modulators). An older file that has them as plain fields, such as
`decay = 80`, opens with the modulators that sound the same. The file itself changes only
once you edit it: [`nekomata migrate`](migrating.md#migrating-from-the-short-form-in-instrument-files)
rewrites them all in one go.

A file the editor can't change opens read-only, with the reason. One reason is a part
whose four modulators leave no slot for its level envelope. An edit to a read-only
instrument says why it is refused in a toast. Patch files, from before instruments, are
refused: see [Migrating from patches](migrating.md#migrating-from-patches).

## Presets

The **factory presets** are instrument files that ship with Nekomata, by category
(drums, bass, lead, keys, pad/strings, pluck, orchestral, FX, voice). Two buttons
list them, with the one you picked last marked:

- **New ...**, under the file list, creates a new instrument from the one you pick.
- **Preset ...**, beside the instrument's name, replaces the open instrument with it,
  including locked values. One **Ctrl+Z** puts the instrument back. With no instrument
  open, or a read-only one, it only says why it can't.

To hear them all, run
[`examples/presets`](https://github.com/nekomata-engine/nekomata/tree/main/examples/presets),
whose `instruments/` folder holds them.

A copy in your project is yours: a later version of Nekomata that changes the
preset leaves it alone. The pad, orchestral and other spacious presets have
`reverb` and `delay_send` levels, so they sound through your project's
[sends](tools.md#sends). The rest are dry.

- The `fx_` presets cover menus (`fx_select`, `fx_confirm`, `fx_error`), pickups
  and progress (`fx_gem`, `fx_heal`, `fx_level_up`), movement (`fx_dash`,
  `fx_footstep`, `fx_splash`), combat (`fx_shoot`, `fx_swing`, `fx_hurt`), magic
  (`fx_spell`, `fx_freeze`) and the world (`fx_switch`, `fx_glass_break`,
  `fx_thunder`).
- Four of them sound until your game stops them: `fx_charge`, `fx_alarm`,
  `fx_engine` and `fx_fire`. Keep the voice `synth.sfx` returns and pass it to
  `synth.stop`.
- The `drums_sampled_` presets, a crash and a closed and an open hi-hat, are for
  your own recordings. Picking one from either list also adds a **stand-in** to
  `sfx/`: a sound made with Nekomata's synth, so the preset plays at once. A file
  already there is never overwritten, so your own `crash.wav` plays right away.
  - To use your recording, save it over the stand-in: `sfx/crash.wav`, or
    `sfx/hat.wav` for both hats. Use an open hi-hat, since the closed preset cuts
    it short.
  - Or press **SAMPLE** and **Assign** another file. This keeps the preset's
    envelope and `degrade`.
  - Check that the recording's license lets you ship it: the export packs `sfx/`
    into your game.

## Randomize and Mutate

Two buttons right of the encoders change the selected part and play the result:

- **Randomize** rolls a new sound: the part's model, its harmonics, timbre and morph,
  its transpose (up to an octave either way), and the shape and times of its
  [level envelope](#modulators). Half of the time it also bends the pitch with an envelope aimed at PITCH, for coins, jumps and lasers. It uses the
  part's own PITCH envelope, or adds one if a modulator slot is free. The other half,
  it sets the amount of the one the part has to 0.
- **Mutate** changes the same values a little. It keeps the model and the envelope's
  shape, and adds no PITCH envelope.

Everything in the INSTRUMENT strip stays as it was, and so do the other part, the
part's other modulators and a sample part's sample. One **Ctrl+Z** takes a roll
back.

Each value they change has a padlock on the screen. Click it, or press **L** for the
selected encoder's value, to keep that value as it is. The padlocks are:

- on the source: the model, harmonics, timbre and morph (none on a sample part);
- on the envelope: the level envelope's shape, attack, hold, decay, sustain and
  release, whichever modulator is shown;
- on the transpose line: the PITCH envelope's time (only when the part has one) and
  amount, and the transpose. With the amount locked, a part without a PITCH envelope
  is given none.

## Parts and models

An instrument has one or two **parts**. The editor shows one at a time, and the rows
under the INSTRUMENT strip pick it and its source:

- **PART 1** / **PART 2** select the part to show.
- **+**, in place of **PART 2** while there is one part, adds a second: a plain `VA`
  part. To start from the first part instead, copy and paste it.
- **Copy**, or **Ctrl+C**, copies the selected part: its source, pitch, filter, gate,
  output and modulators.
- **Paste**, or **Ctrl+V**, replaces the selected part with the copy. In an instrument
  with one part, it adds the copy as part 2 and selects it. One **Ctrl+Z** takes it
  back.
- **-** removes the selected part. An
  instrument keeps at least one. The other part's pan is then added to the
  instrument's, so it stays where it was.
- The **model button** opens a list of the 23 [models](models.md), with **SAMPLE
  ...** last.

The copy stays while you open other instruments, so you can build one from parts of
others. Editing the pasted part doesn't change the copy. The copy isn't on the system
clipboard, and it leaves the instrument's own freq, volume, pan and sends behind. A
read-only instrument takes no paste, and says why. **Ctrl+C** still copies its first
part, if the editor can read its settings. A part with no slot for a level envelope can't
be pasted.

Picking a model gives the part that model's **model init**: settings that show the
model at its best from the first note. The table in [Models](models.md) lists them.
A model init sets:

- harmonics, timbre and morph, and the aux mix (to the main output);
- the low-pass gate (to off);
- the modulators: a level envelope, and an LFO or envelope that shows what the model
  does. The level envelope is an `ADSR` for a held model. For a struck one it stays open,
  so you hear the model's own decay;
- for `SIX_OP`, the `"e_piano"` voice.

It removes the part's words, also for a `SPEECH` part, which then sings vowels. The part
keeps its transpose, detune, pin, delay, filter, amp and
pan, and the other part doesn't change. One **Ctrl+Z** puts the part back as it was.
Only the editor applies a model init. A file that names a model and leaves the other
fields out plays the plain defaults of `synth.sfx`.

### DX7 voices

A `SIX_OP` part shows its DX7 voice beside the model button. Click it to pick one of
the voices Nekomata ships. To import a voice, drop a `.syx` file on the window while
a `SIX_OP` part is selected. A file with one voice sets it at once. A bank of 32
adds its voices to the list to pick from. A toast says why when the file isn't a DX7
voice dump, or the part doesn't play `SIX_OP`.

### Words

A `SPEECH` part shows its words on the screen. Its **WORDS** button opens a list:

- one of the part's words: picking it removes it;
- one of the project's word files (`words/*.lua`): picking it adds it, linked as
  `require("words.<name>")`;
- one of the [factory words](speech-and-dx7.md#factory-words): picking it copies it
  into the project's `words/` first.

With no words left, the part speaks its vowels.

## Sample parts

A part can play a [sample](samples.md) in place of a model. **SAMPLE ...**, last in
the model list, opens the project's `sfx/*.wav` files by name, on the part's own
sample if it has one. The part doesn't change while you browse.

| Key                | In the list of samples                                            |
| ------------------ | ----------------------------------------------------------------- |
| **Up** / **Down**  | Highlights the sample before / after, around the ends, and plays it |
| **Space**          | Plays the highlighted sample again                                |
| **Enter**          | Gives the highlighted sample to the part, as **Assign** does      |
| **Escape**         | Closes the list and leaves the part as it was                     |

A click highlights and plays a sample too, and another click plays it again.
Samples play as recorded, without the part's settings, and each cuts off the one
before.

**Assign** writes `sample = "<name>"` to the file:

- From a model, the part starts with an open level envelope, no other modulators and no
  gate, so the first note plays the file as recorded. Its transpose, detune, pin, delay, filter, amp
  and pan stay.
- From another sample, only the file changes.
- Picking a model from the list makes it a model part again. One **Ctrl+Z** undoes
  either change.

The model button of a sample part reads **SAMPLE** and the file's name. The box
beside it picks the [play mode](samples.md): FORWARD, REVERSE, FORWARD LOOP, REVERSE
LOOP, PING PONG or REVERSE PING PONG. A sample part has no harmonics, timbre, morph
or aux.

The screen draws the file's waveform, with a stereo file in two lanes, left over
right. Lines on it mark the slice points, and in each slice the start (green), the
loop start (yellow) and the end of the length (orange). They move as you turn their
encoders. Adding, saving or removing a file in `sfx/` updates the list and the
waveform, and Play and the piano play the file as it is now.

## Encoders and banks

The screen shows the selected part: its model's name and controls, or its sample's
waveform. It also shows the selected modulator's envelope or LFO, the transpose and
the placement.

Four [encoders](tools.md#encoders) under it turn the fields of one **bank** of the
part. Hover over an encoder to see its field and its value in large text above the
screen. Holding an arrow key is one undo step. The rows under the encoders pick the
bank, and which banks there are depends on the part:

| Bank       | Turns                                                                  |
| ---------- | ---------------------------------------------------------------------- |
| **OSC**    | A model's harmonics, timbre and morph                                  |
| **SAMPLE** | In place of OSC on a sample part: `start`, `loop_start`, `length` and `slices` (off at 1) |
| **PLACE**  | Transpose, detune, delay and, for a pinned part, its pitch             |
| **TONE**   | The filter's cutoff and resonance when it has one, amp, the part's own [`pan`](reverb-delay-pan.md#pan) when there are two parts, aux (not on a sample part) and `degrade` |
| **TONE 2** | What doesn't fit on TONE with a filter on: `degrade`, and aux beside a part's pan |
| **GATE**   | With the gate on: its decay and colour                                 |
| **MOD**    | The selected modulator's amount, then an envelope's times or an LFO's rate in Hz |
| **MOD 2**  | An ADSR modulator's hold and release                                   |

The file holds a sample part's controls and play mode, the reverb and delay levels
and a part's `pan` and `degrade` only when they aren't at their default.

The buttons under the banks set what the part has:

- The modulator slots **1** to **4**, **+ENV** and **+LFO** to add one, **-** to remove
  the selected one, and its kind: AHD, ADSR, DRUM or LFO.
- The last row has the filter type (OFF or a filter), **GATE** for the low-pass gate
  and **PIN** for a fixed pitch. Then come the selected modulator's destination, and
  an LFO's shape and rate (**HZ** or a beat division).

## Modulators

A part has up to four **modulators**: envelopes and LFOs that move its level, pitch or
another setting. Click a slot to select one. The screen draws it, and the MOD bank turns
its amount and times.

Slot **1** always holds the part's **level envelope**, which shapes its volume. Change its
shape (AHD, ADSR or DRUM), amount and times as you like. It always moves LEVEL, it can't
be an LFO, and it can't be removed. The other three slots are free.

An older file's slide shows as an envelope on PITCH. Its amount is how far the pitch goes,
in semitones, its attack is how long that takes, and its hold is `forever`.

A sample part's destinations are START, LOOP_START and LENGTH in place of HARMONICS,
TIMBRE, MORPH and AUX. A new envelope on it aims at START.

## Bouncing instruments

A **bounce** writes an instrument, played at one note, to a WAV file:
`instruments/<name>.lua` becomes `sfx/<name>.wav`. That file is an ordinary
[sample](samples.md), which a part with `sample = "<name>"` plays. Bounce a sound to
freeze it, since later edits to the instrument don't change the file, to play it
without synthesizing it, or to take it into another program.

In the editor, **Bounce**, under the file list, bounces the open instrument, and
**Bounce all** every instrument file. Both play each instrument at its `freq`. With
**WET** on, they include the reverb and the delay. A toast says what was written and
what was skipped.

On the command line:

```sh
nekomata bounce                        # every instrument of the project in .
nekomata bounce path/to/game laser     # just instruments/laser.lua
nekomata bounce --note 48 --wet        # all at C3, with the reverb and delay
```

- `--note` sets the note, as a MIDI number: 60 is middle C. Without it, each
  instrument plays at its `freq`.
- `--hold` sets how long a held instrument plays before its release, in ms (500
  unless set). It applies to an instrument with a part that holds while its note
  does. A one-shot (a struck model, a low-pass gate, an envelope that ends by itself)
  rings out unreleased, as `synth.sfx` plays it.
- `--wet` adds the [sends](tools.md#sends), as the project's `sends.lua` sets them.
  The file is then stereo, and runs until their tails end. Without it, a bounce is
  dry and mono, so the sound picks up the game's reverb like any other.
- `--force` overwrites a file that no bounce wrote. Each bounced file is marked, so
  bouncing again overwrites it. Without `--force`, a sound of the same name that a
  bounce didn't write is skipped.
- The file ends once the sound is below -60 dBFS, or at 10 seconds.
- Files are 16-bit PCM at 48 kHz, as loud as the synth plays the instrument. They are
  never normalized.
- An instrument that plays the very file its bounce would write is never bounced,
  even with `--force`, so the recording is never overwritten. An example is
  `instruments/jump.lua` playing `sfx/jump.wav`, as
  [`nekomata migrate`](migrating.md#migrating-from-file-sound-effects) writes them.
- An instrument that can't be read, plays a sample that can't be read, or makes no
  sound is skipped with the reason. The others are still bounced. `nekomata bounce`
  exits with an error when any was skipped.

Live reload and `nekomata export` never bounce.
