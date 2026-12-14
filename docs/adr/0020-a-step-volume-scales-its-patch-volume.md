# 20. A step volume scales its patch volume

Date: 2026-12-14

## Status

Accepted. Amends ADR 0018.

## Context

A step volume used to replace its track's patch volume. The pattern editor
writes the default step volume (1.0) on every note it enters, as Impulse
Tracker, Pico-8 and the M8 do, so with replacement an editor note ignored
its patch entirely: a lead patch at 0.3 played editor notes at 1.0, and
turning the patch down in the patch editor changed nothing (#176). That is
the copy drift ADR 0014 rejected for patch fields.

The trackers that write a volume with every note keep a second level above
it: Impulse Tracker's final volume is the volume column times the sample
and instrument global volumes, OpenMPT's likewise, the M8's table volume
times its phrase volume. Nekomata's patch volume had no such job.

## Decision

**A step volume is a multiplier.** A step plays at patch volume × step
volume. The step volume runs from 0 to 1; 1 is the patch's level, and a
step without one plays as 1. The patch volume is the level of every step
on that patch, like Impulse Tracker's instrument global volume.

- **On a tie** (ADR 0018) the held voice's volume becomes patch volume ×
  the tie's step volume. Everything else in ADR 0018 stands: it sticks from
  that step on and ramps over 5 ms. So does a note that continues a voice
  a sliding tie glided to it.
- **A note at 1 is saved bare.** The pattern editor saves a note at 1 as
  a bare note and shows a bare note as 100. A tie at 1 keeps its volume:
  a bare tie still follows the note it holds.
- **Out of range is an error.** `pattern.compile` rejects a step volume
  that isn't a number from 0 to 1, naming the track and step, as it does a
  `slide` that isn't a boolean. The editor won't open such a file.
- `synth.set_volume` and a patch's `volume` stay absolute.

## Considered options

- **Keep replacement, stop writing a volume on note entry.** No breaking
  change, but every volume set on purpose still drifts from its patch, and
  it breaks the every-note-has-a-volume workflow.
- **A multiplier from 0 to 2.** Accents above the patch without touching
  it, at the cost of clipping and a knob whose middle is 1. An accent is
  written the velocity way instead: the patch at the loudest level, the
  other steps below it.

## Consequences

- Breaking for pattern files with step volumes: they play at a fraction of
  their patch volume instead. No known users; shipped in 2.2.0 under
  "Changed", no major bump.
- A step can't be louder than its patch. `examples/band`'s lead swells
  above its patch, so its patch is raised and its notes and ties carry
  fractions of it.
