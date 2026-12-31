# Instrument editor

![The Instruments tab with the band example's bass open: its one VA part, the amplitude envelope its first modulator draws, and the part's knobs](https://raw.githubusercontent.com/nekomata-engine/nekomata/main/docs/images/instruments.png)

The Instruments tab (ADR 0013). An **instrument file** under
`<project>/instruments/` holds one instrument: the same fields as
[`synth.sfx`](synth.md) opts. The tab lists the `*.lua` files there and opens
the first; pick another (click it, or **PgUp** / **PgDn**) to open it. A game
plays one with `synth.sfx(require("instruments.jump"))`, and song files
link instruments the same way (see [Songs](song-editor.md)). Patch files from
before instruments are refused: see
[Migrating from patches](migrating.md#migrating-from-patches).

An instrument file holds a whole **instrument** (ADR 0021): any table
`synth.sfx` plays, up to two `parts` with their models, placement, tone, low-pass gate,
`mods` and DX7 voice, and a speech part's `words` linked as
`require("words.<name>")`. The editor opens and saves such a file without
losing a field, writing each field in a fixed order and only when it applies.

The editor shows one part at a time. The row under the file name picks it:

- **PART 1** / **PART 2** select the part the rest of the editor shows; **+**
  adds a second part, a copy of the first, and **-** removes the selected
  part (an instrument keeps at least one).
- The model button opens a list over the screen of the 23 models. Picking
  one gives the part that model's **model init**: settings that show the
  model at its best from the first note (see the table in
  [Models](models.md)). It sets the part's harmonics, timbre and morph, its
  aux mix (the main output), its low-pass gate (off) and its modulators: an
  `ADSR` on the level for a held model, none for a struck one so its own
  decay plays, and an LFO or envelope that shows what the model does; for
  `SIX_OP` also the `"e_piano"` voice. It drops the part's words, whatever
  the model (a `SPEECH` part sings vowels), and its flat slide. The part's transpose, detune, pin, delay, filter, amp and pan
  stay, and so does the other part; one **Ctrl+Z** puts the part back as it
  was. Only the editor does this: a file that names a model and leaves the
  other fields out plays the plain defaults above. A
  `SIX_OP` part shows its DX7 voice beside it; its button opens a list of the
  voices nekomata ships. Drop a `.syx` file on the window to import a DX7
  voice into the selected `SIX_OP` part: a single-voice file sets it at once,
  a 32-voice bank adds its voices to the list to pick from. A file that isn't
  a DX7 voice dump, or a part that doesn't play `SIX_OP`, says why in a toast.
- **SAMPLE ...**, last in the model list, opens a second list: the project's
  `sfx/*.wav` files by name, starting on the part's own sample if it has one.
  Browse it by ear: **Up** / **Down** (around the ends of the list), or a click
  on a name, highlight a sample and play it as recorded, without the part's
  settings, cutting off the one before. The part doesn't change while you
  browse. **Space**, or another click on it, plays the highlighted sample again;
  **Assign**, beside the list, or **Enter** gives it to the part and closes the
  list; **Escape** closes it and leaves the part as it was. Assigning makes the
  part play that [sample](samples.md) in place of a model, writing `sample =
  "<name>"` to the file.
  From a model, the part starts with no envelope, modulators or gate,
  so the first note plays the file as recorded; its transpose, detune, pin,
  delay, filter, amp and pan stay, as they do for a model. From another sample,
  only the file changes. The model button then reads **SAMPLE** and the
  file's name, and the screen draws the file's waveform (a stereo file in two
  lanes, left over right) where a model's controls go. A sample part has no
  harmonics, timbre, morph or aux: its **SAMPLE** bank takes the OSC bank's
  place, and Randomize leaves its sample. Beside the model button, the play mode box picks its [play mode](samples.md)
  (FORWARD, REVERSE, FORWARD LOOP, REVERSE LOOP, PING PONG or REVERSE PING
  PONG). Lines on the waveform mark the slice points, and in each slice the
  start (green), loop start (yellow) and the end of the length (orange),
  moving as their knobs turn. Picking a model from the list makes it a model
  part again; one **Ctrl+Z** undoes either change. Adding, saving or removing
  a file in `sfx/` updates the list and the waveform while the window is
  open, and Play and the piano play the file as it is now.
- A `SPEECH` part lists its words beside its **WORDS** button, which opens a
  list over the screen: pick one of the part's words to remove it, or one of
  the project's word files (`words/*.lua`) to add it, linked as
  `require("words.<name>")`. Under them are the
  [factory words](speech-and-dx7.md#factory-words): picking one copies it into the project's
  `words/` first. With no words left, the part speaks its vowels.

The screen shows the part: its model's name and controls (or its sample's
name and waveform);
its envelope, or the selected modulator's envelope or LFO; its pitch curve
and placement; and the live output. Four knobs under it turn the fields of the
selected bank. The banks a part has depend on what it plays:

- **INST**: the instrument's freq, volume and [`pan`](reverb-delay-pan.md#pan);
- **SEND**: the instrument's [`reverb`](reverb-delay-pan.md#reverb) and
  [`delay_send`](reverb-delay-pan.md#delay) levels, shared by both parts. At `0` the file
  writes neither field, so a dry instrument's file doesn't change.
  Randomize and Mutate leave them;
- **OSC**: the model's harmonics, timbre and morph;
- **SAMPLE**, on a sample part in place of OSC: its `start`, `loop_start`,
  `length` and `slices` (off at 1). The file writes each only when it isn't
  its default, as it does the play mode;
- **PLACE**: transpose, detune, delay and, for a pinned part, its pitch;
- **TONE**: the filter's cutoff and resonance when it has one, amp, aux
  (not on a sample part) and `degrade`. In an instrument of two parts, the
  part's own [`pan`](reverb-delay-pan.md#pan) sits right after its amp. What doesn't fit the four
  knobs with a filter on (`degrade`, and aux beside a part's pan) moves to
  **TONE 2**. The file writes the part's `pan` and `degrade` only when they
  aren't `0`. Removing one of the two parts adds the other's pan to the instrument's, so it stays where it sat;
  **GATE** (with the gate on): its decay and colour;
- **ENV**, **ENV 2** and **PITCH** for a flat envelope:
  attack, hold, decay, volume (an ADSR's attack, decay, sustain, release, with
  hold and volume on ENV 2), and the slide and its time;
- **MOD** (and **MOD 2** for an ADSR modulator's hold and release) for the
  selected modulator: its amount, then an envelope's times or an LFO's rate in
  Hz.

The rows under the knobs pick the bank; **FLAT** or **MODS** for the part's
level and pitch, with the envelope shape (**AHD**, **ADSR** or **DRUM**), or
the modulator slots **1**–**4**, **+ENV** and **+LFO** to add one, **-** to
remove the selected one, and its kind (AHD, ADSR, DRUM or LFO). Switching to
MODS starts the list with the modulators the flat envelope and slide play as.
The last row holds the part's filter type (OFF or a filter), **GATE** for the
low-pass gate and **PIN** for a fixed pitch, then the selected modulator's
destination, LFO shape and rate (**HZ** or a beat division). A sample part's
destinations are its sample controls (START, LOOP_START, LENGTH) in
place of a model's HARMONICS, TIMBRE, MORPH and AUX, and a new envelope on it
aims at START.

- **Tab** cycles the banks; **F1**–**F4** select a knob.
- **Up** / **Down** turn the selected knob, **Left** / **Right** turn it by fine
  steps; **Shift** snaps. Holding the arrows is one undo step. While the
  samples list is open, Up and Down browse it instead.
- With the mouse, drag a knob vertically or use the wheel over it; **Ctrl**
  gives fine steps, **Shift** snaps. Double-click a knob to type an exact value
  (**Enter** sets it, **Escape** cancels); right-click resets it to its default.
  Hover a knob to see the field it sets and its value on the screen's top
  line.
- While you drag a knob, the cursor hides and stays put, so a drag never runs
  out of screen, and comes back on the knob when you let go. Nothing else in
  the window reacts to the mouse until then: letting go over a button doesn't
  press it. This holds for every knob in the tools window.
- **Play**, left of **Dup**, or **Space** plays the instrument at its
  `freq`, as `synth.sfx` plays it: every part, through the same reader as the
  game (an ADSR instrument sustains while Play or Space is held). It plays
  through the reverb and the delay at the instrument's SEND levels, set as the
  project's [`sends.lua`](reverb-delay-pan.md#sends-settings) sets them, so their tails ring on
  after the note. While the samples list is open, Space plays the highlighted
  sample instead.
- The piano plays the instrument at its keys' notes, not at its `freq`, and
  leaves `freq` unchanged: **Z**–**M**
  are one octave and **Q**–**U** the next, with the sharps on the row above
  (**S**, **D**, **G**, **H**, **J** and **2**, **3**, **5**, **6**, **7**).
  `[` and `]` shift the octave. An ADSR note sustains while its key is held.
  Opening another tab lets go of every held note, as if its key came up.
- **Ctrl+Z** or **Undo** takes back one change; **Revert to saved** puts back
  the instrument as it was when you opened it.
- **Presets**, left of the knobs, opens the **factory presets**: instrument
  files that ship with nekomata, listed under their categories (drums, bass,
  lead, keys, pad/strings, pluck, orchestral, FX, voice), with the picked one
  marked. Picking one replaces the open instrument with it, locks or not. **New** copies the picked preset's
  file into your `instruments/` folder under the next free name (`fx_coin_1`),
  opens it and starts renaming it: type its real name and press **Enter**, or
  press **Escape** to keep `fx_coin_1`. The copy is yours: a later nekomata that retunes the preset
  leaves it alone. The pad, orchestral and other spacious presets carry
  `reverb` and `delay_send` levels, so a copy sounds through your project's
  [sends](tools.md#sends); the rest are dry. To hear them all, run `examples/presets`, whose
  `instruments/` folder holds the factory presets.
- The `fx_` presets cover menus (`fx_select`, `fx_confirm`, `fx_error`),
  pickups and progress (`fx_gem`, `fx_heal`, `fx_level_up`), movement
  (`fx_dash`, `fx_footstep`, `fx_splash`), combat (`fx_shoot`, `fx_swing`,
  `fx_hurt`), magic (`fx_spell`, `fx_freeze`) and the world (`fx_switch`,
  `fx_glass_break`, `fx_thunder`). Four of them, `fx_charge`, `fx_alarm`,
  `fx_engine` and `fx_fire`, sound until your game stops them: keep the voice
  `synth.sfx` returns and pass it to `synth.stop`.
- The `drums_sampled_` presets (a crash, a closed and an open hi-hat) are for
  your own recordings. Picking one, or **New** from it, also adds a
  **stand-in** to your `sfx/` folder: a sound made with nekomata's synth, so
  the preset plays at once. Save your recording over it (`sfx/crash.wav`, or
  `sfx/hat.wav` for both hats: use an open one, the closed preset cuts it
  short), or press **SAMPLE** and **Assign** another file, which keeps the
  preset's envelope and `degrade`. A file already there is never overwritten,
  so a `crash.wav` of yours plays right away. Check that a recording's license
  lets you ship it: the export packs `sfx/` into your game.
- **Randomize**, right of the knobs, rolls new values for the instrument's freq
  and volume and the selected part's model, controls, flat envelope, slide and
  shape; **Mutate** nudges those fields a little and keeps the model and shape.
  Both play the result. Each field has a padlock; click it, or press **L** for
  the selected knob's field, to keep that field out of the roll.
- **Ctrl+R** renames the instrument file (**Enter** renames, **Escape**
  cancels). The instrument stays open, and **Ctrl+Z** still undoes what you did
  before the rename. Every song file that links the instrument is rewritten
  to the new name; `require("instruments.<old>")` calls in your game code are
  not, and the toast
  reminds you to fix them by hand.
- **Dup**, left of **Delete**, or **Ctrl+D** copies the open instrument, as
  you hear it, into a new instrument file named `<name>_copy` (then
  `<name>_copy_2`, `_3`, ...; a copy of `kick_copy` is `kick_copy_2`), opens
  it and starts renaming it, as New does. Use it for a second flavor of a
  sound: the two files share nothing afterwards, so editing one never changes
  the other, and a song keeps playing the instrument it links. The copy starts
  with an empty undo history. Dup has no undo: delete the copy instead. A
  read-only instrument can't be duplicated.
- **Delete**, left of **Undo**, deletes the instrument file after a second
  click. While a song file links the instrument, it refuses and names those
  songs: point them at another instrument first.
- **Bounce**, under the file list, bounces the open instrument to
  `sfx/<name>.wav`; **Bounce all** bounces every instrument file. Both play
  each instrument at its base pitch (its `freq`). With **WET** on they bounce
  the reverb and delay too. The toast says what was written and what was
  skipped. See [Bouncing instruments](#bouncing-instruments).

Changes save as the [Tools](tools.md) intro describes. Edits are silent, except
that Randomize and Mutate play what they rolled. An edit to a read-only
instrument says why in a toast.

## Bouncing instruments

A **bounce** prints an instrument, played at one note, to a WAV file:
`instruments/<name>.lua` becomes `sfx/<name>.wav`. From there it's an ordinary
[sample](samples.md): a part with `sample = "<name>"` plays it. Bounce a
sound to freeze it (later edits to the instrument don't change the file), to
play it as a sample instead of synthesizing it, or to take it into another
program.

```sh
nekomata bounce                        # every instrument of the project in .
nekomata bounce path/to/game laser     # just instruments/laser.lua
nekomata bounce --note 48 --wet        # all at C3, with the reverb and delay
```

- Each instrument plays at its base pitch (its `freq`), or at `--note` (a MIDI
  note number, 60 is middle C).
- A one-shot (a struck model, a low-pass gate, an envelope that ends by
  itself) rings out unreleased, as `synth.sfx` plays it. An instrument with a
  part that holds while its note does is held for `--hold` ms (500 unless
  set), then released.
- The file ends once the sound has died away below -60 dBFS, or at 10 seconds
  for one that never does.
- A bounce is dry and mono: the instrument alone, so the bounced sound picks
  up the game's reverb like any other. `--wet` bounces the
  [sends](tools.md#sends) too, as the project's `sends.lua` sets them: a stereo file
  that runs until their tails die.
- Files are 16-bit PCM at 48 kHz, as loud as the synth plays the instrument
  (never normalized).
- Each bounced file is marked as a bounce of its instrument file, so bouncing
  again overwrites it. A sound in `sfx/` of the same name that a bounce didn't
  write is skipped and left as it is; `--force` overwrites it.
- A sample part plays its file from `sfx/`. An instrument playing the very
  file its bounce would write (`instruments/jump.lua` playing
  `sfx/jump.wav`, as [`nekomata migrate`](migrating.md#migrating-from-file-sound-effects)
  writes them) is never
  bounced, even with `--force`, so the recording is never overwritten.
- An instrument file that can't be read, that plays a sample that can't be,
  or that makes no sound, is skipped
  with the reason, and the others are still bounced. `nekomata bounce` exits
  with an error when any instrument was skipped.

Bouncing only happens when you ask: live reload and `nekomata export` never
bounce.
