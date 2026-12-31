# Step commands

A step can carry up to three **step commands**, as on the Dirtywave M8: three
upper-case letters for its type and two upper-case hex digits for its value,
written `cmd = "ARP37"` in a note, tie or rest table. A step has three
**command columns**, `cmd`, `cmd2` and `cmd3`, each holding one command or
none: `{ note = "C4", cmd = "ARP37", cmd3 = "ARC12" }` leaves the second
empty. Step strings can't carry one; use a token array. The Song tab's phrase
screen shows a step's three columns after its volume.

- **Any command goes in any column.** Which kinds of step allow a type (the
  table below) holds for each column on its own.
- **Of two commands of the same type in one step, the rightmost plays**; the
  phrase screen dims the other. `PVB` and `PVX` count as one type here.
- **Commands of different types all apply.** The step's note plays first,
  with its `PIT` and `PSL`, and the rest act on it: `ARP` with `PSL` glides
  into the note and arpeggiates from it.
- **`CHA` and `DEL` act on the whole step**, in whichever column. When `CHA`
  skips the step, none of its commands apply. `DEL` delays the whole step,
  and the other commands count their ticks from the delayed start:
  `DEL02` with `RET02` plays on tick 2 and again on tick 4.

```lua
local beat = song.compile({
  bpm = 100,
  instruments = { lead = require("instruments.lead") },
  phrases = {
    lead = {
      instrument = "lead",
      steps = {
        { note = "C4", cmd = "OFF03" }, -- released halfway through its step
        { note = "E4", cmd = "DEL02" }, -- starts two ticks late
        "&",
        { note = "-", cmd = "KIL01" }, -- cuts the release tail a tick in
      },
    },
  },
  chains = { lead = { "lead" } },
  rows = { { "lead" } },
})
```

A step has six **ticks**. Commands that count time count in ticks, and each
tick starts on its exact sample, as steps do. Ticks stop at the next step, so a
value that reaches it does nothing there (`KIL06` never kills), except that a
`DEL` of a step or more plays on the last tick, as `DEL05`.

| Cmd | Value | Meaning | Note | Tie | Rest |
|---|---|---|---|---|---|
| `ARP` | `xy` | Arpeggio: the note, +x, +y semitones, one per tick | ✓ | ✓ | ✗ |
| `ARC` | `xy` | How the `ARP` plays: x the direction and octaves, y the ticks per note | ✓ | ✓ | ✗ |
| `RET` | `xy` | Retrigger every y ticks; x 0–7 lowers, 8–F raises the volume each time. y = 0: one retrigger after x ticks | ✓ | ✗ | ✗ |
| `DEL` | `xx` | Delay the step by xx ticks, at most 05 | ✓ | ✓ | ✓ |
| `KIL` | `xx` | Stop the voice dead after xx ticks | ✓ | ✓ | ✓ |
| `OFF` | `xx` | Release the voice after xx ticks | ✓ | ✓ | ✗ |
| `CHA` | `xx` | The step plays with chance xx/FF; otherwise the track holds | ✓ | ✗ | ✗ |
| `HOP` | `xx` | After this step, end the phrase: the next phrase starts at step xx. `FF` silences the track until its row ends | ✓ | ✓ | ✓ |
| `TPO` | `xx` | Song tempo in bpm | ✓ | ✓ | ✓ |
| `PIT` | `xx` | Transpose this note by xx semitones, signed | ✓ | ✗ | ✗ |
| `PSL` | `xx` | Glide into this note over xx ticks | ✓ | ✗ | ✗ |
| `PBN` | `xx` | Continuous bend, 00–7F up, 80–FF down, until the next note | ✓ | ✓ | ✗ |
| `PVB` | `xy` | Vibrato, x speed, y depth | ✓ | ✓ | ✗ |
| `PVX` | `xy` | `PVB` at 4× the speed and 4× the depth | ✓ | ✓ | ✗ |
| `HAR` `TBR` `MOR` | `xx` | Set the model's harmonics, timbre, morph | ✓ | ✓ | ✓ |
| `STA` `LOP` `LEN` `DEG` | `xx` | Set a sample's start, loop start, length; any part's degrade | ✓ | ✓ | ✓ |
| `SLI` | `xx` | Cue slice xx of a sliced sample, from its start | ✓ | ✓ | ✓ |
| `PLY` | `xx` | Set a sample's play mode, 00 to 05 | ✓ | ✓ | ✓ |
| `CUT` `RES` `AUX` | `xx` | Set the cutoff, resonance, aux mix | ✓ | ✓ | ✓ |
| `PAN` | `xx` | Move the voice from its instrument's pan: 00 hard left, 80 none, FF hard right | ✓ | ✓ | ✓ |
| `SRV` `SDL` | `xx` | Set how much of the voice feeds the reverb, the delay | ✓ | ✓ | ✓ |

The rules for every command:

- **The kind of step decides what's allowed.** ✓ marks where each type may
  go. An unknown type, anything but two upper-case hex digits, a type the
  kind of step doesn't allow, or a `PLY` past `05` is an error naming the
  phrase and step, so it shows up while you develop.
- **A value that does nothing does nothing.** `DEL00`, `PSL00`, `TPO00`,
  `ARP00`, `RET00` and `PIT00` play as if the command weren't there; they're
  never an error.
- **What a command sets lasts until the track's next note**: through the ties
  after its note, and from its step on when it's on a tie. The next note starts
  from the instrument's own values again, so a phrase sounds the same every
  time it plays, and a step without a command plays exactly as its instrument says.

Each command:

- **`ARP xy`** — arpeggio: the note, then x semitones up, then y up, one a
  tick, round and round. A step has six ticks, so every step plays the three
  pitches twice (`ARP37` on a C plays C, E♭, G, C, E♭, G: a minor chord). On
  a note it goes on through the ties after the note, until the next note or
  rest; on a tie it arpeggiates the held note from that tie on. `ARP00` on a
  note plays a plain note, and on a tie it stops an arpeggio and goes back to
  the note's pitch. An `ARC` in another column shapes it.
- **`ARC xy`** — how the `ARP` plays. x is the direction and range: `0` up,
  `1` down, `2` up and down; `3`–`5` the same three over one more octave,
  `6`–`8` over two, `9`–`B` over three, `C`–`E` over four; `F` up over five.
  Over more octaves the arpeggio plays its three notes, then the same three
  an octave higher, up to the top octave, then starts over or turns (`ARP37`
  with `ARC30` on a C plays C, E♭, G, C', E♭', G'). Up and down doesn't play
  the top or bottom note twice. y is the ticks each arpeggio note holds (`0`
  is one, as `ARP`). The arpeggio runs on through the ties after its note
  without starting over. Without an `ARP`, `ARC` does nothing; like every
  command it lasts until the track's next note, so an `ARC` on a note shapes
  an `ARP` on a tie after it, and an `ARC` on a tie reshapes the arpeggio
  already running, from its first note. `ARC00` is the plain `ARP`.
- **`RET xy`** — retrigger: plays the note again every y ticks, within its
  step (`RET02` plays it on ticks 0, 2 and 4: a roll). Each time, x moves the
  step volume: 0–7 lower it by x sixteenths (0 keeps it), 8–F raise it by 1
  to 8 sixteenths (8 by one, F by eight), stopping at silence and full. A
  note without a `volume` is already full, so 8–F only raise a note given a
  lower `volume` (`{ note = "C4", volume = 0.25, cmd = "RETF2" }`). With
  y = 0 the note plays once more, x ticks in, at its own volume (`RET30`: a
  flam). A rate of 6 or more, or `RET00`, plays a plain note.
- **`DEL xx`** — waits xx ticks before playing the step. On a note it delays
  the note and the release of the note before it, so the note before rings
  on until then; on a tie it delays the tie's volume change; on a rest it
  delays the release, so the note before plays longer by part of a step.
  Delaying a few steps by a tick or two adds swing or flams. The step
  always plays: past `DEL05` it waits five ticks, as the tick rule says.
- **`KIL xx`** — stops the track's voice dead xx ticks into the step: no
  release, just a fade of about 5 ms so it doesn't click. On a note or tie it
  stops the note (`KIL00` on a note stops it as it starts); on a rest, which
  releases the note before, it cuts that note's release tail short. What the
  voice already fed the [reverb](reverb-delay-pan.md#reverb) and [delay](reverb-delay-pan.md#delay) rings on.
- **`OFF xx`** — releases the track's voice xx ticks into the step, as a rest
  would: the instrument plays its release. Use it to play a sustained
  instrument shorter than a step without a click.
- **`CHA xx`** — the note plays with chance xx/FF: `CHAFF` always plays, `CHA80`
  about half the time, `CHA00` never. When it doesn't, the track holds as if the
  step weren't there: the note before rings on, with no release, and its
  arpeggio, sound and bend go on as through a tie. The draw is random on every
  playback, so a looping hi-hat line with a few `CHA` steps varies by itself,
  and a game's music doesn't repeat exactly. There is no seed.
- **`HOP xx`** — as on the M8: after this step, the phrase ends, and the
  track plays its next phrase (the chain's next entry, or in the chain's
  last entry the chain again, as it repeats to fill its row) from step xx
  (0-based) instead of from step 0. The other tracks play on where they
  are. Use it to cut a phrase short (an odd-length bar, a fill) or to start
  the next phrase part-way in. Where the next phrase has no step xx, it
  starts from step 0. **`HOPFF`** silences the track until its row ends:
  its note is released, and on the next row it plays whatever chain is
  there, so a chain can play once and rest for the rest of its row. A
  row's length counts `HOP`s: a chain lasts one pass from step 0,
  following its `HOP`s and ending at a `HOPFF`. A `CHA` step the dice
  skip doesn't `HOP`.
- **`TPO xx`** — sets the song's tempo to xx bpm (hex: `TPO78` is 120 bpm,
  `TPOFF` 255), on every track, from the start of its step: a track
  part-way through a step plays the rest of it at the new tempo, and each
  track keeps its own `steps_per_beat`, so the tracks still meet on the
  beat. When two tracks set a tempo on the same tick, the rightmost wins.
  The tempo holds into the phrases that follow, until the next `TPO` or
  until `song.play` starts the song fresh from its `bpm`. Instruments the
  song starts from then on sync their LFOs to the new tempo. For a tempo
  that isn't a whole bpm, or above 255, use the song's `bpm`.
- **`PIT xx`** — transposes the note by xx semitones: 00–7F up, 80–FF down,
  counting back from FF (`PIT07` up a fifth, `PITFF` down a semitone,
  `PITF4` down an octave). The ties after the note hold the transposed
  pitch. `PIT00` plays the note as written.
- **`PSL xx`** — glides into the note over xx ticks, from the pitch the
  track last played: across rests and ties, and on a loop wrap from the end
  of the previous pass. A playback's first note has nothing to glide from and
  plays plain. While the track's voice
  still sounds (a held or sustaining note, or a tie), the same voice moves to
  the new pitch with no new attack: the legato line of a 303. Once that
  voice has ended (a pluck that has died away, or a rest or `OFF` before the
  note), a new voice starts at the old pitch and glides, so short plucks
  glide too. The glide can run past its step: `PSL0C` takes two steps, at
  the tempo a `TPO` last set. The note's own `volume` still applies, and a
  legato note starts from the instrument's sound again, undoing a sound
  command (`HAR` … `SDL`) earlier on that voice, and stops a `PBN` bend or
  `PVB` vibrato, gliding from the bent pitch.
- **`PBN xx`** — bend. The pitch moves steadily from the step on: `00`–`7F`
  up, `80`–`FF` down, by xx sixteenths of a semitone a tick (`PBN10` rises a
  semitone a tick, six a step; `PBNF0` falls as fast; `PBNFF` is the slowest
  fall). It goes on through the ties after it, up to four octaves away, and
  the next note starts on its own pitch. On a tie it bends the held note from
  where it is; a new `PBN` on a later tie changes the rate from there. Bends
  are counted in ticks, so they follow the tempo. Use it for dives and risers.
- **`PVB xy`** — vibrato. The pitch swings y eighths of a semitone either
  side of the note (`PVB_4` half a semitone), a cycle every 64/x ticks
  (`PVB8_` a cycle every 8 ticks, three every four steps; `PVBF_` is the
  fastest). It lasts through the ties after it, on top of any bend, until the
  next note. On a tie it starts on the held note; a later `PVB` changes the
  speed and depth without restarting the swing. With x or y `0` it does nothing.
- **`PVX xy`** — `PVB` four times as fast and four times as deep (`PVX84`
  a cycle every 2 ticks, two semitones either side): a trill or a warble.

  `PBN00` and `PVB00` do nothing: a tie with one leaves the bend or vibrato
  before it running.
- **`HAR` `TBR` `MOR` `xx`** — set the model's harmonics, timbre and morph
  to xx/FF (`00` is 0, `80` about 0.5, `FF` 1), on every part of the
  instrument. On the chord model `HAR` picks the chord; on the speech model
  speaking words it picks the word, when the word starts (so on a note, not
  mid-word on a tie).
- **`CUT` `RES` `AUX` `xx`** — set the filter's cutoff and resonance and the
  aux mix the same way. A part without a filter has no cutoff or resonance
  to move.
- **`STA` `LOP` `LEN` `DEG` `xx`** — set a [sample](samples.md) part's
  `start`, `loop_start` and `length`, and any part's [`degrade`](synth.md#tone), to
  xx/FF the same way, as the M8's sampler commands do. `STA80` on a note starts the sample half way in;
  on a tie it moves the stretch the held note plays.
- **`SLI xx`** — cue slice xx of a sliced sample part (`SLI00` is the first,
  the one C0 picks): it plays that slice from the start of its stretch, in
  place of the one the note picked, or on a tie in place of the slice the
  held note plays, even one that has run out. A slice past the part's last,
  or a part without `slices`, plays on as it was.
- **`PLY xx`** — set a sample part's play mode, numbered as the
  `play_mode` constants: `00` forward, `01` reverse, `02` forward loop, `03`
  reverse loop, `04` ping-pong, `05` reverse ping-pong. On a tie the held
  note plays on from where it is, in the new mode's direction.

  `HAR`, `TBR`, `MOR` and `AUX` do nothing on a sample part, and the five
  sample commands nothing on a model part; on an instrument layering both,
  each moves the parts it applies to.

- **`PAN xx`** — move the voice left or right of its instrument's
  [pan](reverb-delay-pan.md#pan): `00` hard left, `80` no move, `FF` hard right, as on the M8.
  Unlike the others it *adds* to the instrument's value and each part's own
  `pan` (clamped), so an
  instrument set a little right stays a little right of where `PAN` puts it.

  The part sound commands *set* the control, they don't add to it, and
  the part's modulators still move it from the new value. On a note the value
  holds for the note and the ties after it; on a tie it changes the held
  note from that step on, gliding there over about 5 ms so it doesn't
  click; on a rest it shapes the release tail of the note the rest
  released. The
  model, the filter type and the low-pass gate stay as the instrument says.
- **`SRV` `SDL` `xx`** — set how much of the voice feeds the
  [reverb](reverb-delay-pan.md#reverb) and the [delay](reverb-delay-pan.md#delay), xx/FF, in place of the
  instrument's `reverb` and `delay_send`, as the M8's send commands do.
  `SRV00` plays the note dry; `SDLFF` sends all of it to the delay. Like
  the sound commands, on a note the level holds through its ties, on a tie
  it changes the held note's level from that step, gliding over about
  5 ms. On a
  rest they change what the released note's tail still sends, so
  `{ note = "-", cmd = "SRVFF" }` lets a note's release bloom into the
  room. Echoes and tails already in the sends keep going.
