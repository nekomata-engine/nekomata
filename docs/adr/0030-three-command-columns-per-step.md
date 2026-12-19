# 30. Three command columns per phrase step, with `ARC` and `PVX`

Date: 2026-12-19

## Status

Accepted. Amends ADR 0023, which kept one command column "for now" and
left out `ARC` and `PVX` because they need a second one.

## Context

ADR 0023 gave a step one **step command**. One column can't hold an `ARP`
and the `ARC` that shapes it, a vibrato beside a filter move, or a `DEL`
on a retriggered note. The Dirtywave M8 (Operation Manual v20260421,
"Phrase View" and "Sequencer FX Commands") gives each phrase step three
FX columns, and no column is limited to certain commands.

## Decision

A **phrase** step has three **command columns**, written in a song file
as `cmd`, `cmd2` and `cmd3`. Each holds one step command or none, gaps
allowed (`cmd3` without `cmd`). A step with only `cmd` is the ADR 0023
step, so existing song files stay valid.

- **Any command goes in any column.** The rules for which step kinds
  (note, tie, rest) a type is allowed on apply to each command on its own.
- **Of two commands of the same type in one step, the rightmost plays**,
  as ADR 0026 does for two tracks' `TPO`s on one step. `song.compile`
  accepts the duplicate, and the phrase screen dims the command that loses.
  `PVB` and `PVX` set the same vibrato, so they count as one type here.
- **Commands of different types all apply.** A step plays its note first
  (with its `PIT` and `PSL`), then the rest act on it: `ARP` + `PSL`
  glides into the note and arpeggiates from it.
- **`CHA` and `DEL` act on the whole step**, whatever column they are in.
  When `CHA` skips the step, none of its commands apply. `DEL` delays the
  whole step, and the other commands count their ticks from the delayed
  start: `DEL02` with `RET02` plays on tick 2 and retriggers on tick 4
  (its next, tick 6, is the next step's, where a step's ticks stop).

Two commands are added:

| Cmd | Value | Meaning | Note | Tie | Rest |
|---|---|---|---|---|---|
| `ARC` | `xy` | How the `ARP` plays: x is the direction and octave range, y the ticks per arpeggio note (0 = 1) | ✓ | ✓ | ✗ |
| `PVX` | `xy` | `PVB` at 4× the speed and 4× the depth | ✓ | ✓ | ✗ |

`ARC`'s x, as in the M8 beta notes: 0 up, 1 down, 2 up and down; 3–5 the
same three over one more octave, 6–8 over two, 9–B over three, C–E over
four; F up over five. Over n more octaves the arpeggio plays its three
notes, then the same three an octave higher, up to n octaves, before it
turns. Up and down doesn't repeat the top or bottom note. `ARC` does
nothing without an `ARP`, and like every command it lasts until the
track's next note. `ARC00` is the plain `ARP`.

## Considered options

- **One column, as ADR 0023 kept.** A narrower step cell, but no `ARC`,
  and a step can't both move in time and set the sound.
- **Two columns.** Enough for `ARP` + `ARC`. Three matches the M8, and
  step cells only need widening once.
- **The M8's `CHA`.** On the M8, `CHAxy` sets x as the chance for
  everything to its left and y for everything to its right. Ours stays
  ADR 0023's one byte for the whole step, so existing `CHA` values keep
  their meaning.
- **The M8's order.** According to the M8 developer, as quoted in
  community notes (the manual is silent), the M8 runs a row's commands
  right to left, so its leftmost command wins. Rightmost wins reads as a
  later command overriding an earlier one, and it matches ADR 0026.
- **`cmd` as a list** (`cmd = {"ARP37", nil, "ARC12"}`). One key, but
  `cmd` would be a string in some files and a table in others.

## Consequences

- `ARC`'s x values aren't in the M8 manual, which names only the mode
  and speed. If Dirtywave documents something different, this table
  stays as it is.
- The M8 gives no figures for `PVX`. 4× is ours, and a test pins its
  ratio to `PVB`.
- On the phrase screen, the cursor goes note → volume → each column's
  type and value, left to right → instrument. All three columns always
  show. `Ctrl+I` interpolates the column under the cursor. The phrase
  screen has no selection, so it ramps between the nearest step at or
  above the cursor holding a value in that column and the next below
  (two commands of one type; a note or a tie's step volume), skipping
  steps whose kind doesn't take the command.
