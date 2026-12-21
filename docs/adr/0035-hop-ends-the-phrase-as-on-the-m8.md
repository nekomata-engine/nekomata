# 35. `HOP` ends the phrase, as on the M8

Date: 2026-12-21

## Status

Accepted. Amends ADR 0023's `HOP` for songs (ADR 0028).
Amended by ADR 0036: rows line up in time, so a `HOP` at a chain's end
restarts the chain within its row, and `HOPFF` silences its track only
until the row ends.

## Context

ADR 0023 gave `HOPxx` the meaning it needed in a multi-track pattern:
after its step the track jumps to step xx of its own steps, while the
other tracks go on. Songs (ADR 0028) replaced patterns with phrases in
chains, as on the M8, but kept that `HOP`. In a phrase it only loops part
of the phrase, and a track that loops stays in that phrase for good, so a
`HOP` can't shorten a phrase or start the next one part-way in, and
nothing stops a track.

On the M8 a phrase's `HOP XY` ends the phrase: the track goes on to row Y
of the next phrase in its chain or song, ignoring X, and `HOP FF` stops the
track. The M8's phrases are always 16 rows, so Y (0 to F) reaches every
row.

## Decision

In a song, after a step with `HOPxx`:

- **The phrase ends.** The track plays its next phrase, as it does once a
  phrase runs out (the chain's next entry, else its next row's chain, else
  with `loop` its first row), from step xx instead of step 0. Its clock
  carries on from the sample the next step would have started, as at any
  phrase change.
- **xx is the whole byte**, 00 to FE, not the M8's low digit: Nekomata's
  phrases may be longer than 16 steps. Every `HOP` an M8 user writes in a
  phrase (X = 0) means the same here.
- **Past the next phrase's end, step 0.** The phrase still ends where the
  `HOP` is, so editing the next phrase never changes where this one ends.
- **`HOPFF` stops the track:** its voice is released and it plays nothing
  more in this playback, even in a looping song. A song whose tracks have
  all stopped or run out has ended.
- With no next phrase (the end of a one-shot song) the track falls silent,
  as it would at the phrase's end.
- A `CHA` step the dice skip doesn't `HOP`; a `DEL`ed one still does.

`song.position` reports the step played, so after a `HOPxx` the next
phrase's step xx.

## Considered options

- **The M8's digits exactly**, Y the row and X ignored. Strictly 1:1, but a
  phrase's steps past 16 could never be reached.
- **A second command for long phrases**, keeping `HOP` strictly 1:1. One
  more command to learn for what the whole byte does.
- **Keeping the in-phrase loop** under another name. No example game used it, and
  a chain or a looping song repeats phrases already.

## Consequences

- A song file written with the old `HOP` plays differently: there is no
  way to write an in-phrase loop with the new one, so no migration
  rewrites it. `nekomata migrate` lists each song file whose phrases use
  `HOP`, with those phrases, for the user to check by ear.
- `nekomata migrate` writes a pattern's `HOP`s out as the steps they
  played, drops every `HOP` from the phrases it writes, and leaves a
  pattern without a song, with the reason, where a `HOP` kept a one-shot
  track playing for ever.
- The pattern player keeps ADR 0023's `HOP` for patterns, which only
  migrate's tests still play, as the reference its songs are checked
  against.
- The song overview (`song_time`) follows `HOP`s: a phrase's span ends
  after its `HOP` and the next starts on its target step, a `HOPFF` ends
  the track's lane, and each lap of a looping song starts where the `HOP`
  before it sent the track. It can't know the `CHA` dice, so it takes a
  `HOP` on a `CHA` step to play, unless that step's `CHA` is `CHA00`.
