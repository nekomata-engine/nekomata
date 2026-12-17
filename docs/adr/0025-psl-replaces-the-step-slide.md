# 25. A `PSL` step command replaces the step slide

Date: 2026-12-17

## Status

Accepted. Supersedes ADR 0016.

## Context

ADR 0016 made glides from a per-step `slide = true` flag: on a note a
retriggered glide timed by the instrument's `slide_ms`, on a tie a legato
glide to the next note over one step. Step commands (ADR 0023) bring the
M8's `PSL XX`, "portamento … in ticks". Two ways to glide would be one too
many, and a time on the step is what the flag lacked.

## Decision

`PSL xx` on a note glides from the pitch the track last played to the
note over xx ticks. It picks its kind from what is sounding:

- **Legato** while the track's voice still sounds: the same voice moves,
  with no new attack.
- **Retriggered** once that voice has ended: a new voice starts at the
  old pitch and glides, so short plucks glide too.

ADR 0016's rules for *which* pitch it glides from stand: the note the
track last played in this playback, across rests and ties and the loop
wrap; none on a playback's first note, which then plays plain.

- `PSL` is allowed on notes only. The legato glide lives on the note, so
  a sliding tie has no job left.
- `PSL00` is a plain note (ADR 0023: a value that does nothing does
  nothing).
- `slide` leaves pattern files, `pattern.compile` and the editor (its
  toggle and `/` mark). A file or game still using it gets an error that
  says to run `nekomata migrate`.
- The instrument's step-glide `slide_ms` goes, with its instrument editor
  control. A part's own pitch **slide**, the bend inside one note, stays.

## Considered options

- **Keep both the flag and `PSL`.** Two ways to say one thing.
- **Always retrigger, or always legato.** Retriggering loses the 303
  line; legato is silent on a plucked instrument whose note has decayed
  (ADR 0016's own reason for having both).
- **Keep `PSL` on ties too**, gliding to the next note. Redundant once
  the note's own glide can be legato.

## Consequences

- `nekomata migrate` rewrites a sliding note to `PSL` with the
  instrument's `slide_ms` in ticks at the file's `bpm` (rounded, clamped
  to 01–FF), and a sliding tie to `PSL06` on the next note. The examples
  that use `slide` (`examples/glide.lua`, `examples/band/patterns/`) move
  with it.
- A glide now uses the step's one command: it can't share a step with
  `ARP` or `CUT`.
- The glossary retires **step slide**; **glide** names what `PSL` makes.
