# Instrument editor

The Instr tab of the [tools window](tools.md) makes and edits instruments by ear.
Each **instrument file** under `<project>/instruments/` holds one instrument: the
same fields as [`synth.sfx`](synth.md) takes.

![The Instruments tab with the band example's bass open: its one VA part, its level envelope, and the part's sections](https://raw.githubusercontent.com/nekomata-engine/nekomata/main/docs/images/instruments.png)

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
| **Tab** / **Shift+Tab**      | Goes to the next [section](#sections) / the one before, INSTRUMENT included |
| **F1** to **F6**             | Selects an encoder there, from the left                |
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
it applies to both parts. It shows whichever part you work on:

- **freq**, **volume** and [**pan**](reverb-delay-pan.md#pan);
- the sends: how much of the instrument feeds the
  [**reverb**](reverb-delay-pan.md#reverb) and the
  [**delay**](reverb-delay-pan.md#delay), `reverb` and `delay_send` in the file;
- the live output: what the tools window plays now.

Its [encoders](tools.md#encoders) work like those of the part's [sections](#sections).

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

Two buttons at the right end of the part buttons' row change the selected part and play
the result:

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

Each value they change has a padlock beside it. Click it, or press **L** for the
selected encoder's value, to keep that value as it is. The padlocks are:

- in SOURCE: the model, harmonics, timbre and morph (none on a sample part);
- in PITCH: the transpose;
- in MODULATORS, with the level envelope selected: its shape and its times, and for an
  ADSR its sustain;
- in MODULATORS, with the PITCH envelope selected: its amount and the time it takes.

A padlock belongs to its part: locking a value on PART 1 leaves PART 2 free. It stays
locked while the instrument is open, also when you remove the other part or undo. A part
you paste or add, or that a preset brings, starts unlocked.

A part without a PITCH envelope has a **new envelope** padlock in PITCH instead, while a
modulator slot is free. Lock it, and Randomize adds none.

## Parts and models

An instrument has one or two **parts**. The editor shows one at a time, in the
frame under the INSTRUMENT strip. The row on top of the frame picks it:

- **PART 1** / **PART 2** select the part to show.
- **+**, in place of **PART 2** while there is one part, adds a second: a plain `VA`
  part. To start from the first part instead, copy and paste it.
- **Copy**, or **Ctrl+C**, copies the selected part: its source, pitch, filter, gate,
  output and modulators.
- **Paste**, or **Ctrl+V**, replaces the selected part with the copy. In an instrument
  with one part, it adds the copy as part 2 and selects it. One **Ctrl+Z** takes it
  back.
- **Remove** removes the selected part. An
  instrument keeps at least one. The other part's pan is then added to the
  instrument's, so it stays where it was.

The **model button**, beside SOURCE, opens a list of the 23 [models](models.md), with
**SAMPLE ...** last.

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

A `SPEECH` part shows its words beside the model button: the first, and how many more
there are when they don't all fit. Click them for a list:

- one of the part's words: picking it removes it;
- one of the project's word files (`words/*.lua`): picking it adds it, linked as
  `require("words.<name>")`;
- one of the [factory words](speech-and-dx7.md#factory-words): picking it copies it
  into the project's `words/` first.

With no words, the part speaks its vowels, and the button reads **WORDS: vowels**. With
some, harmonics picks the word, and its encoder shows the word's name.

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

SOURCE draws the file's waveform, with a stereo file in two lanes, left over
right. Lines on it mark the slice points, and in each slice the start (green), the
loop start (yellow) and the end of the length (orange). They move as you turn their
encoders. If the file can't be drawn, the reason shows in its place. Adding, saving or
removing a file in `sfx/` updates the list and the waveform, and Play and the piano play
the file as it is now.

## Sections

The selected part shows all its settings at once, in named sections. The choice that
turns a section on, or picks its type, sits beside its name:

| Section           | Beside its name                                | Its encoders                             |
| ----------------- | ---------------------------------------------- | ---------------------------------------- |
| **SOURCE**        | The model, and a DX7 voice or words            | Harmonics, timbre, morph, [aux](models.md) and `degrade` |
| **SOURCE**, of a [sample part](#sample-parts) | The sample and its play mode | `start`, `loop_start`, `length`, `slices` (off at 1) and `degrade` |
| **PITCH**         | **PIN**, for a fixed pitch whatever the note   | Transpose, detune and the pinned pitch   |
| **FILTER**        | The filter's type, or OFF                      | Cutoff and resonance                     |
| **LOW-PASS GATE** | ON or OFF                                      | Its decay and colour                     |
| **OUTPUT**        |                                                | Amp, the part's own [`pan`](reverb-delay-pan.md#pan) when there are two parts, and the start delay (`delay` in the file) |
| **MODULATORS**    | The four slots, and buttons to add and remove  | The selected [modulator](#modulators)'s  |

Every [encoder](tools.md#encoders) has its name and value under it. The one you turn or
hover over also shows them in large text, above the sections. A box with a number
such as **2/5** beside it holds one of several choices: click it for the next one.

The encoders of a filter, gate or pin that is off stay in place, greyed out, and do
nothing until you turn it on.

To turn an encoder from the keyboard, press **Tab** or **Shift+Tab** until a ring shows in
its section, pick it with **F1** to **F6**, and use the arrows. Holding an arrow key is one
undo step.

The file holds a sample part's controls and play mode, the reverb and delay levels
and a part's `pan` and `degrade` only when they aren't at their default.

## Modulators

A part has up to four **modulators**: envelopes and LFOs that move its level, pitch or
another setting. Each slot in MODULATORS is named after what its modulator moves, such as
**2 PITCH**. Click one to select it. Under the slots are its kind (AHD, ADSR, DRUM or LFO),
what it moves, its encoders and its drawing. An LFO also has its shape and its sync: **HZ**
to set its rate with an encoder, or a beat division. **+ENV** and **+LFO** add a modulator,
and **Remove** removes the selected one.

Slot **1** always holds the part's **level envelope**, which shapes its volume. Change its
shape (AHD, ADSR or DRUM), amount and times as you like. It always moves LEVEL, it can't
be an LFO, and it can't be removed. The other three slots are free. An ADSR that only
sustains, such as a struck model's, gets a decay when you make it AHD or DRUM, so that it
still sounds.

A struck model, a sample or a part with a low-pass gate starts with a level envelope that
releases the model after a second ([`model_gate`](synth.md#modulators) in the file), so a
held brass voice ends by itself. Once you change the envelope's shape or times, the model
is held for as long as the note.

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
