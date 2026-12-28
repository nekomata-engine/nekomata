# 23. Step commands: one M8-style command per step, lasting until the track's next note

Date: 2026-12-17

## Status

Accepted. Amended by ADR 0030: a step has three command columns,
which add `ARC` and `PVX`.
Amended by ADR 0031: a `PAN` sound command.
Amended for ADR 0027's sends (#310): the `SRV` and `SDL` send commands.
Amended by ADR 0035: in a song a `HOP` ends its phrase, as on the M8, and
`HOPFF` stops the track. What follows on `HOP` holds for the retired
patterns only.

## Context

A pattern step carries a pitch, a step volume and a slide flag, and
nothing else. Trackers give each row a command column on top, which moves
notes in time or pitch and sets the instrument's sound for that note. The
Dirtywave M8 (Operation Manual v6.0.0, "Sequencer FX Commands" and
"Instrument FX Commands") is the model: a three-letter type and two hex
digits.

## Decision

A **step** can carry one **step command**, written in a pattern file as
`cmd = "ARP37"`: three upper-case letters, then two hex digits.
`pattern.compile` checks it, and the game and the pattern editor play it
the same way.

The commands are:

| Cmd | Value | Meaning | Note | Tie | Rest |
|---|---|---|---|---|---|
| `ARP` | `xy` | Arpeggio: the note, +x, +y semitones, one per tick | ✓ | ✓ | ✗ |
| `RET` | `xy` | Retrigger every y ticks, x 0–7 lowers and 8–F raises the volume each time; y = 0 retriggers once after x ticks | ✓ | ✗ | ✗ |
| `DEL` | `xx` | Delay the step by xx ticks | ✓ | ✓ | ✓ |
| `KIL` | `xx` | Stop the voice dead after xx ticks | ✓ | ✓ | ✓ |
| `OFF` | `xx` | Release the voice after xx ticks | ✓ | ✓ | ✗ |
| `CHA` | `xx` | The step plays with chance xx/FF; otherwise the track holds | ✓ | ✗ | ✗ |
| `HOP` | `xx` | After this step, this track jumps to step xx | ✓ | ✓ | ✓ |
| `TPO` | `xx` | Pattern tempo in bpm (ADR 0026) | ✓ | ✓ | ✓ |
| `PIT` | `xx` | Transpose this note by xx semitones, signed | ✓ | ✗ | ✗ |
| `PSL` | `xx` | Glide into this note over xx ticks (ADR 0025) | ✓ | ✗ | ✗ |
| `PBN` | `xx` | Continuous bend, 00–7F up, 80–FF down, until the next note | ✓ | ✓ | ✗ |
| `PVB` | `xy` | Vibrato, x speed, y depth | ✓ | ✓ | ✗ |
| `HAR` `TBR` `MOR` | `xx` | Set the model's harmonics, timbre, morph (ADR 0024) | ✓ | ✓ | ✓ |
| `STA` `LOP` `LEN` `DEG` | `xx` | Set a sample part's start, loop start, length, any part's degrade (ADR 0033) | ✓ | ✓ | ✓ |
| `SLI` | `xx` | Cue slice xx of a sliced sample part (ADR 0033) | ✓ | ✓ | ✓ |
| `PLY` | `xx` | Set a sample part's play mode, 00–05 (ADR 0033) | ✓ | ✓ | ✓ |
| `CUT` `RES` `AUX` | `xx` | Set the cutoff, resonance, aux mix (ADR 0024) | ✓ | ✓ | ✓ |
| `PAN` | `xx` | Move the voice from its instrument's pan, 80 none (ADR 0031) | ✓ | ✓ | ✓ |
| `SRV` `SDL` | `xx` | Set the voice's reverb and delay send levels, in place of its instrument's (ADR 0027) | ✓ | ✓ | ✓ |

On a rest, a sound command shapes the release tail of the voice the rest
released.

- **A tick is a sixth of a step**, counted in samples by the pattern
  player, so timing commands keep ADR 0017's sample accuracy.
- **A command lasts until the track's next note**: through the ties after
  its note; from its step on when it's on a tie. The next note starts from
  the instrument file's values again. This is the M8's rule ("all
  parameters are reset to the instrument's assigned values" on a new
  note), and it keeps the instrument file the one source of truth (ADR
  0014). A looping pattern sounds the same every pass.
- **Sound commands set; they don't add.** `TBR80` sets timbre to 0.5 on
  every part, and the part's modulators still add on top. Sweeps come
  from the editor interpolating command values across steps (`Ctrl+I`),
  not from relative commands that pile up.
- **A value that does nothing does nothing.** `PSL00`, `DEL00` and
  `TPO00` play as if the command weren't there, and a `HOP` past the
  track's end is ignored. Only a malformed command is a compile error: an
  unknown type, anything but two hex digits, a type the step's kind
  doesn't allow, or a `PLY` naming no play mode (ADR 0033). The editor
  can't type any of those.
- `CHA` is random on every playback; there is no seed command.
- `HOP` is allowed in a one-shot pattern, even where it keeps it playing.

## Considered options

- **Three command columns per step, as on the M8.** More power (an `ARP`
  beside an `ARC`), but a wider grid and a harder editor. One column for
  now.
- **Commands that stick until the pattern stops.** Handy for sweeps, but
  a looping pattern would sound different on its second pass.
- **Relative sound commands, as the M8's `VOL` and `PIT`.** Smooth sweeps
  without a repeat command, but the value on a step no longer says what
  plays there.
- **The rest of the M8 list.** Grooves, scales, tables, randomise and
  repeat, song control and the mixer commands have nothing to act on in
  nekomata. `PVX` and `ARC` need a second column. The M8's send commands
  had nothing to act on until the sends (ADR 0027): `SRV` and `SDL` joined
  then, and its chorus send (`SCH`) has no send to set.

## Consequences

- The glossary's **step command**, **command column** and **tick** name
  the feature; "effect" stays the hitstop/shake/flash/slow-mo word.
- Step strings stay pitch-only: a command needs the table form.
- In the editor, Ctrl+arrows act on the part under the cursor: transpose
  a note, ±1/±10 a volume, cycle a command's type (Up/Down), ±1/±16 its
  value.
- The pattern clock counts ticks: tick `k` of step `n` starts on sample
  `round(n × step + k × step / 6)`, so tick 0 is the step's own start and
  nothing drifts. Ticks stop at the next step, as in trackers: a value
  that reaches it does nothing there (`KIL06` never kills). A `DEL` of
  06 or more plays as `DEL05`, on the last tick, so a delayed step
  always plays (a value that does nothing must not drop the note).
  `pattern.step` reports a step from its tick 0, even when a `DEL` holds
  back what it plays.
- `KIL` fades the voice out over the ~5 ms volume ramp instead of
  cutting it, so a kill doesn't click.
- `CHA` draws from dice the pattern player owns, seeded afresh on every
  playback; only tests and a song's **bounce** (ADR 0038) can seed them.
- After a `HOP` a track counts its own steps, but a looping pattern
  starting over brings every track back to step 0 (unless a `HOP` on the
  last step sends it elsewhere), so each pass plays the same. This reset
  on the wrap was added during implementation and approved by the spec
  owner.
- `pattern.step` keeps counting the shared steps; in a one-shot a `HOP`
  keeps playing it wraps with the longest track, so it never runs past the
  end. The pattern editor's playhead shows each track's own row, where a
  `HOP` sent it.
