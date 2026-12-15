# 18. A tie's step volume changes the held note, ramped over 5 ms

Date: 2026-12-14

## Status

Accepted. Amended by ADR 0020: a step volume now scales the patch volume,
so a tie sets the held voice to patch volume × its step volume.

## Context

`pattern.compile` accepts `{ note = "&", volume = 0.5 }` but drops the
volume without a word (#201): a tie carries only `slide`. A game has no way
to make a held note louder or quieter part-way through, such as fading a
long pad.

The engine can already change a held voice's volume: a **parameter change**
(`synth.set_volume`, and pattern playback when a note continues a voice a
sliding tie glided to it). It sets the new volume in one jump, which can
click on a sustained voice.

## Decision

**A tie can carry a step volume.** When playback reaches it and the track is
holding a voice, the voice's volume becomes the step volume, as a note's
step volume replaces its patch volume. The pitch stays put. A tie with no
voice to hold (the first step, or after a rest) does nothing. With
`slide = true` the held voice both glides and changes volume.

```lua
{ "C2", "&", { note = "&", volume = 0.3 }, { note = "&", volume = 0.1 }, "-" }
-- C2 sounds at the patch volume, then steps down twice before the rest.
```

**The volume sticks.** It is the held voice's volume from that step on, not
for that step only: later plain ties keep it, and the next note starts a new
voice at its own volume. A run of ties with falling volumes is a fade.

**Every volume change ramps.** A parameter change now moves the voice's
volume linearly to the new value over 5 ms (220 samples) instead of
jumping. This covers `synth.set_volume` and the legato continuation too,
not only ties.

- **The ramp scales the output beside the envelope, not through it.** A
  voice's sample is `oscillator × envelope gain × volume`; the ramp moves
  only the last factor. The envelope keeps running its own state machine,
  so a ramp during attack or release shapes the level without changing the
  envelope's timing, and voice stealing (which scores on envelope gain)
  ignores it.
- **A change mid-ramp starts from where the volume is now.** Calling
  `synth.set_volume` every frame keeps re-aiming the ramp, so it follows
  the latest value without steps.
- **5 ms** is short enough to sound immediate and long enough not to click
  (about two cycles at 440 Hz).

## Considered options

- **Volume for the tie's step only, then back to the patch volume.** Makes
  a fade need a volume on every tie, and the return jump is a second change
  nobody wrote.
- **Ramp only pattern volume changes.** `synth.set_volume` clicks the same
  way, and one code path is simpler.
- **Ramp over the whole step.** Tempo-dependent and sluggish at slow tempos;
  a fade is better written as a run of ties.

## Consequences

- `Step::Tie` carries `volume: Option<f32>`; a bare `"&"` has none.
- `synth.set_volume` lags its target by up to 5 ms. No game is expected to
  depend on the jump.
- The pattern editor edits a tie's volume like a note's (#202). `Ctrl+I`
  ramps from a selection's first note to its last note or tie, ties
  included, so a note and its ties fade. The Step panel knob over a
  selection moves notes and ties that have a volume and leaves bare ties
  to follow the note they hold (a selection of bare ties alone moves
  them). An unset end of a ramp, or a tie's knob, starts from what the
  step plays at: the held note's volume for a tie.
