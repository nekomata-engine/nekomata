# Step commands

A **step command** changes how one step of a [song](songs.md) plays: it slides
into the note, delays it, repeats it, or sets its sound. The commands are those of
the Dirtywave M8 tracker, with a few differences.

A command is three letters for its type and two hex digits for its value, such as
`ARP37`, all in upper case. It goes in a step table:

```lua
local TUNE = {
  bpm = 100,
  instruments = {
    lead = { model = synth.VA, shape = synth.ADSR, volume = 0.4, release = 400 },
  },
  phrases = {
    lead = {
      instrument = "lead",
      steps = {
        { note = "C4", cmd = "OFF03" }, -- released halfway through its step
        { note = "E4", cmd = "DEL02" }, -- starts two ticks late
        "&",
        { note = "-", cmd = "KIL01" }, -- cuts the note's release after a tick
        { note = "A3", cmd = "ARP37", cmd2 = "PSL06" }, -- slides in, as an arpeggio
        "&",
        "&",
        "-",
      },
    },
  },
  chains = { lead = { "lead" } },
  rows = { { "lead", loop_back = true } },
}

TuneStale = true

function _update()
  if TuneStale then
    song.play(song.compile(TUNE))
    TuneStale = false
  end
end
```

A step string (`"C4, -, &"`) can't hold commands. Use a list of steps, as here. In
the tools window, the song editor's
[phrase screen](song-editor.md#phrase-screen) shows them after a step's volume.

## All commands

In the value, `xx` is one number from `00` to `FF` (0 to 255). `xy` is two digits
with a meaning each, from `0` to `F` (0 to 15). ✓ marks the steps a command can be
on.

| Command | Value | What it does | Note | Tie | Rest |
|---|---|---|---|---|---|
| [`ARP`](#arp-arpeggio) | `xy` | Arpeggio: the note, +x, +y semitones, one per tick | ✓ | ✓ | ✗ |
| [`ARC`](#arc-arpeggio-shape) | `xy` | How the `ARP` plays: x the direction and octaves, y the ticks per note | ✓ | ✓ | ✗ |
| [`RET`](#ret-retrigger) | `xy` | Play the note again every y ticks, x changes the volume each time | ✓ | ✗ | ✗ |
| [`DEL`](#del-delay) | `xx` | Delay the step by xx ticks, at most 5 | ✓ | ✓ | ✓ |
| [`KIL`](#kil-stop) | `xx` | Stop the voice at once after xx ticks | ✓ | ✓ | ✓ |
| [`OFF`](#off-release) | `xx` | Release the voice after xx ticks | ✓ | ✓ | ✗ |
| [`CHA`](#cha-chance) | `xx` | Play the step with a chance of xx in FF | ✓ | ✗ | ✗ |
| [`HOP`](#hop-go-to-the-next-phrase) | `xx` | End the phrase after this step. The next one starts at step xx. `FF`: silence until the row ends | ✓ | ✓ | ✓ |
| [`TPO`](#tpo-tempo) | `xx` | Set the song's tempo to xx bpm | ✓ | ✓ | ✓ |
| [`PIT`](#pit-transpose) | `xx` | Transpose the note by xx semitones, up or down | ✓ | ✗ | ✗ |
| [`PSL`](#psl-glide) | `xx` | Glide into the note over xx ticks | ✓ | ✗ | ✗ |
| [`PBN`](#pbn-bend) | `xx` | Bend the pitch until the next note, 00–7F up, 80–FF down | ✓ | ✓ | ✗ |
| [`PVB`](#pvb-and-pvx-vibrato) | `xy` | Vibrato, x the speed, y the depth | ✓ | ✓ | ✗ |
| [`PVX`](#pvb-and-pvx-vibrato) | `xy` | `PVB`, four times as fast and as deep | ✓ | ✓ | ✗ |
| [`HAR` `TBR` `MOR`](#har-tbr-and-mor-the-model) | `xx` | Set the model's harmonics, timbre, morph | ✓ | ✓ | ✓ |
| [`CUT` `RES` `AUX`](#cut-res-and-aux-the-tone) | `xx` | Set the cutoff, the resonance, the aux mix | ✓ | ✓ | ✓ |
| [`STA` `LOP` `LEN`](#sta-lop-and-len-the-sample) | `xx` | Set a sample's start, loop start, length | ✓ | ✓ | ✓ |
| [`DEG`](#deg-degrade) | `xx` | Set a part's degrade | ✓ | ✓ | ✓ |
| [`SLI`](#sli-slice) | `xx` | Play slice xx of a sample cut into slices | ✓ | ✓ | ✓ |
| [`PLY`](#ply-play-mode) | `xx` | Set a sample's play mode, 00 to 05 | ✓ | ✓ | ✓ |
| [`PAN`](#pan-left-and-right) | `xx` | Move the voice: 00 hard left, 80 not at all, FF hard right | ✓ | ✓ | ✓ |
| [`SRV` `SDL`](#srv-and-sdl-reverb-and-delay) | `xx` | Set how much of the voice goes to the reverb, the delay | ✓ | ✓ | ✓ |

An unknown command, a value that isn't two upper-case hex digits, a `PLY` above
`05`, or a command on a step it can't be on is an error of `song.compile`. The
error names the phrase and the step.

## Ticks

A step has six **ticks**, 0 to 5. Commands that count time count in ticks, and
each tick starts at an exact time, as steps do.

The ticks end with the step. A command that waits for a later tick does nothing:
`KIL06` never stops the voice. `DEL` is the exception, because its step always
plays: `DEL06` and above wait 5 ticks. `PSL` can take longer than its step.

## Several commands on a step

A step can have three commands, in the **command columns** `cmd`, `cmd2` and
`cmd3`. Any command can go in any column, and you can leave columns out:
`{ note = "C4", cmd = "ARP37", cmd3 = "ARC12" }`.

- Commands of different types all apply. The note plays first, with its `PIT` and
  `PSL`, and the others change it. An `ARP` with a `PSL` glides into the note and
  plays the arpeggio from it.
- Of two commands of the same type, the rightmost applies. The phrase screen dims
  the other. `PVB` and `PVX` count as the same type.
- `CHA` and `DEL` act on the whole step, in any column. When `CHA` skips the step,
  none of its commands apply. After a `DEL`, the others count their ticks from the
  delayed start: `DEL02` with `RET02` plays the note on ticks 2 and 4.

## How long a command lasts

What a command sets lasts until the track's next note, through the ties in
between. The next note starts from the instrument's own values again. Only `TPO`
lasts longer.

The value `00` of `ARP`, `RET`, `DEL`, `TPO`, `PIT`, `PSL`, `PBN` and `PVB` does
nothing, and isn't an error. On a tie, `ARP00` stops an arpeggio.

## Arpeggio: ARP, ARC

### `ARP`: arpeggio

`ARPxy` plays the note, then x semitones up, then y semitones up, one per tick,
over and over. Each step plays the three pitches twice. `ARP37` on a C plays C,
E♭, G, C, E♭, G: a minor chord.

- On a note, it goes on through the ties after it, until the next note or rest.
- On a tie, it starts there, on the note that goes on.
- `ARP00` on a tie stops the arpeggio and goes back to the note's pitch.

### `ARC`: arpeggio shape

`ARCxy` changes how an `ARP` plays. Without an `ARP` it does nothing.

x is the direction, and how many octaves it adds:

| x | Up | Down | Up and down |
|---|---|---|---|
| The three notes | `0` | `1` | `2` |
| One octave more | `3` | `4` | `5` |
| Two more | `6` | `7` | `8` |
| Three more | `9` | `A` | `B` |
| Four more | `C` | `D` | `E` |
| Five more | `F` | | |

With more octaves, it plays the three notes, then the same three an octave higher,
up to the top octave. Then it starts again or turns. `ARP37` with `ARC30` on a C
plays C, E♭, G, C', E♭', G'. "Up and down" doesn't play the top and the bottom
note twice.

y is how many ticks each note of the arpeggio lasts. `0` is one, as without `ARC`.
The arpeggio doesn't start again on a tie, so it can be longer than a step.

- An `ARC` on a note also shapes an `ARP` on a tie after it.
- An `ARC` on a tie changes the arpeggio that plays, and starts it again from its
  first note.
- `ARC00` is the arpeggio as without `ARC`.

## Timing: RET, DEL, KIL, OFF, CHA

### `RET`: retrigger

`RETxy` plays the note again every y ticks, within its step. `RET02` plays it on
ticks 0, 2 and 4: a roll.

x changes the step's volume each time:

- `0` keeps it.
- `1` to `7` lower it by 1 to 7 sixteenths, down to silence.
- `8` to `F` raise it by 1 to 8 sixteenths, up to full. A note without a `volume`
  is already full, so give it a lower one:
  `{ note = "C4", volume = 0.25, cmd = "RETF2" }`.

With y at `0`, the note plays once more after x ticks, at its own volume. `RET30`
is a flam.

When the next time would be after the step (y above 5, or x above 5 when y is
`0`), the note plays as usual.

### `DEL`: delay

`DELxx` waits xx ticks before the step plays. A delay of a tick or two on some
steps gives swing or a flam.

- On a note, it delays the note. The note before goes on until then.
- On a tie, it delays the tie's volume change.
- On a rest, it delays the release. The note before is longer by a part of a step.

### `KIL`: stop

`KILxx` stops the track's voice xx ticks into the step, without its release. It
fades over about 5 ms, so that it doesn't click.

- On a note or a tie, it stops the note. `KIL00` on a note stops it as it starts.
- On a rest, which has just released the note before, it cuts off that note's
  release.

What the voice already sent to the [reverb](reverb-delay-pan.md#reverb) and the
[delay](reverb-delay-pan.md#delay) rings on.

### `OFF`: release

`OFFxx` releases the track's voice xx ticks into the step, as a rest does. The
instrument plays its release. Use it for notes shorter than a step.

### `CHA`: chance

`CHAxx` plays the note with a chance of xx in FF. `CHAFF` always plays it, `CHA80`
about half the time, and `CHA00` never.

When the note doesn't play, the track goes on as if the step were a tie. The note
before isn't released, and its arpeggio, sound and bend go on.

The chance is random each time the song plays, so a looping line varies. You can't
set a seed in the game. A
[bounced song](song-editor.md#bouncing-songs) can have one.

## Phrase and tempo: HOP, TPO

### `HOP`: go to the next phrase

`HOPxx` ends the phrase after this step. The track goes to the next phrase of its
chain, and starts it at step xx, counted from 0. Use it to cut a phrase short, or
to start the next one in its middle.

- After the chain's last phrase comes the first one again, when the chain repeats
  to fill its [row](songs.md#how-long-a-row-lasts).
- When the next phrase has no step xx, it starts at step 0.
- The other tracks don't change.
- `HOPFF` silences the track until the row ends. Its note is released. With it, a
  chain can play once and rest for the rest of the row.
- When `CHA` skips the step, its `HOP` doesn't happen.

A row's length takes `HOP`s into account. A chain counts for one pass from step 0,
the way its `HOP`s go, and up to a `HOPFF`.

### `TPO`: tempo

`TPOxx` sets the tempo of the whole song to xx bpm, from the start of its step.
The value is hex: `TPO78` is 120 bpm, and `TPOFF` is 255. For a tempo above that,
or one that isn't a whole number, use the song's `bpm`.

- It changes every track at once. A track in the middle of a step plays the rest
  of it at the new tempo. Each track keeps its `steps_per_beat`, so the tracks
  still meet on the beat.
- It lasts until the next `TPO`, also through the phrases after it. `song.play`
  starts a song at its `bpm`.
- When two tracks set the tempo on the same tick, the rightmost track wins.
- An instrument's LFOs with `sync` follow the new tempo from the next note on.

## Pitch: PIT, PSL, PBN, PVB, PVX

### `PIT`: transpose

`PITxx` transposes the note by xx semitones. `00` to `7F` go up. `FF` down to `80`
go down: `FF` is one semitone, `FE` two. So `PIT07` is a fifth up, `PITFF` a
semitone down, and `PITF4` an octave down. The ties after the note keep the
transposed pitch.

### `PSL`: glide

`PSLxx` glides into the note over xx ticks, from the pitch the track played last.
The glide can be longer than its step: `PSL0C` takes two steps. It follows the
tempo that a `TPO` set last.

- The last pitch counts across rests and ties, and when a song loops, from the end
  of the pass before. The first note after `song.play` has no pitch to glide from,
  and plays as usual.
- When the note before still sounds, its voice moves to the new pitch without a new
  attack, as on a TB-303. When it has ended (it died away, or came before a rest or
  an `OFF`), a new voice starts at the old pitch and glides. So short notes glide
  too.
- The note's own `volume` applies.
- A voice that goes on starts from the instrument's sound again. This undoes the
  sound commands before it (`HAR` to `SDL` in the table), and stops a `PBN` or
  `PVB`. The glide starts from the bent pitch.

### `PBN`: bend

`PBNxx` moves the pitch steadily, by xx sixteenths of a semitone per tick. `00` to
`7F` go up, `FF` down to `80` go down. `PBN10` rises a semitone per tick, six per
step. `PBNF0` falls as fast, and `PBNFF` is the slowest fall. Use it for dives and
risers.

- It goes on through the ties after it, up to four octaves away. The next note
  starts on its own pitch.
- On a tie, it bends from where the pitch is. Another `PBN` on a later tie changes
  the speed from there. `PBN00` leaves the bend as it is.
- It counts in ticks, so it follows the tempo.

### `PVB` and `PVX`: vibrato

`PVBxy` moves the pitch up and down around the note:

- x is the speed: a cycle every 64/x ticks. With `8` that is a cycle every 8 ticks,
  three in every four steps. `F` is the fastest.
- y is the depth: y eighths of a semitone to each side. `4` is half a semitone.

`PVXxy` is four times as fast and four times as deep, for a trill or a warble.
`PVX84` has a cycle every 2 ticks and goes two semitones to each side.

- It goes on through the ties after it, on top of a bend, until the next note.
- On a tie, it starts on the note that goes on. Another one on a later tie changes
  the speed and the depth without a new start.
- With x or y at `0`, it does nothing, and leaves a vibrato from before as it is.

## Sound: HAR, TBR, MOR, CUT, RES, AUX

The commands from here on set a control of the instrument to a value. Unless a
command says otherwise, `00` is 0, `80` is about 0.5 and `FF` is 1.

- The value replaces the instrument's, on every part that has the control. The
  part's [modulators](synth.md#modulators) still move it, from the new value.
- On a note, it lasts through the ties after it.
- On a tie, it changes the note that goes on, over about 5 ms, so that it doesn't
  click.
- On a rest, it changes the release of the note before.
- No command changes the model, the filter's type or the low-pass gate.

### `HAR`, `TBR` and `MOR`: the model

They set the model's `harmonics`, `timbre` and `morph`. On the chord model, `HAR`
picks the chord. On the speech model with words, it picks the word. A word is
picked when it starts, so use it on a note, not on a tie. They do nothing on a
[sample](samples.md) part.

### `CUT`, `RES` and `AUX`: the tone

They set the part's [`cutoff`, `resonance` and `aux`](synth.md#tone). A part
without a filter has no cutoff and no resonance to set. `AUX` does nothing on a
sample part.

## Samples: STA, LOP, LEN, DEG, SLI, PLY

All but `DEG` do nothing on a part with a model. An instrument can have a sample
part and a model part: then each command changes the parts it applies to.

### `STA`, `LOP` and `LEN`: the sample

They set the sample's [`start`, `loop_start` and `length`](samples.md). `STA80` on
a note starts the sample in its middle. On a tie, they move the stretch that the
note plays.

### `DEG`: degrade

It sets the part's [`degrade`](synth.md#tone), with a sample or a model.

### `SLI`: slice

`SLIxx` plays slice xx of a sample cut into `slices`, from the slice's start, in
place of the one the note picks. `SLI00` is the first slice, the one that C0 picks.

- On a tie, it replaces the slice that the note plays, even one that has run out.
- When there is no slice xx, or the part has no `slices`, nothing changes.

### `PLY`: play mode

`PLYxx` sets the sample's `play_mode`:

| Value | Play mode |
|---|---|
| `00` | forward |
| `01` | reverse |
| `02` | forward loop |
| `03` | reverse loop |
| `04` | ping-pong |
| `05` | reverse ping-pong |

On a tie, the note plays on from where it is, in the direction of the new mode.

## Pan and sends: PAN, SRV, SDL

### `PAN`: left and right

`PANxx` moves the voice from its instrument's [pan](reverb-delay-pan.md#pan). `00`
is hard left, `80` doesn't move it, and `FF` is hard right. The value is added to
the pan of the instrument and of each part, and doesn't replace them. An
instrument that sits a little to the right stays a little to the right of where
`PAN` puts it, but not beyond hard right.

### `SRV` and `SDL`: reverb and delay

They set how much of the voice goes to the [reverb](reverb-delay-pan.md#reverb) and
the [delay](reverb-delay-pan.md#delay), in place of the instrument's `reverb` and
`delay_send`. `SRV00` plays the note without reverb. `SDLFF` sends all of it to the
delay.

On a rest, they change what the note's release still sends. With
`{ note = "-", cmd = "SRVFF" }`, a release fills the room. What is already in the
reverb and the delay doesn't change.
