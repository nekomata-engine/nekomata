# 26. `TPO` changes the pattern clock's tempo mid-pattern

Date: 2026-12-17

## Status

Accepted. Amends ADR 0017. Amended by ADR 0028: `TPO` sets the song's
tempo, and patterns give way to phrases in songs.

## Context

A tempo change is one of the most used tracker commands, and the M8 has
`TPO XX`. ADR 0017's pattern clock works out each step's start from step
0 as `round(n × samples per step)` at one tempo, so a tempo that changes
mid-pattern breaks the formula.

## Decision

`TPO xx` sets the tempo of the **whole pattern** to xx bpm from the start
of its step. All tracks keep sharing one clock.

- Step starts are counted from the last tempo change instead of from step
  0: the clock keeps the sample and step where the tempo last changed. No
  drift builds up, as before.
- The tempo holds until the next `TPO` or until `pattern.play` starts the
  pattern fresh from its file's `bpm`. Tracks of different lengths wrap
  on their own, so there is no single loop point to reset it at; a `TPO`
  on step 0 makes every pass the same. (A looping pattern's tracks do
  share one wrap for `HOP`s, ADR 0023, but the tempo carries across it.)
- Two tracks with a `TPO` on the same step: the rightmost wins. A Lua
  table forgets the order its keys were written in, so a pattern keeps its
  column order in `opts.order`, which the pattern editor writes and
  `pattern.compile` takes as the track order. Without it, tracks go in name
  order and the last by name wins.
- `01`–`FF` are whole bpm; `TPO00` does nothing (ADR 0023). A fractional
  or faster tempo stays in the file's `bpm`.
- Beat-synced LFOs follow the new tempo.

## Considered options

- **A clock per track, `TPO` per track** (polytempo). The shared clock is
  a choice that can be revisited, but per-track clocks need a per-track
  `pattern.step`, a playhead per track in the editor and drifting tracks.
  A separate design, which `TPO` doesn't block.
- **Reset the tempo when the pattern loops.** Undefined with tracks of
  different lengths.

## Consequences

- A seek (the pattern editor playing from a row) keeps the tempo the
  pattern has. The editor starts its preview at the tempo of the last
  `TPO` above the row it plays from, as if the pattern had played down to
  it.
