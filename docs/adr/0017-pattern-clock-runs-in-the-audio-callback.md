# 17. The pattern clock runs in the audio callback

Date: 2026-12-14

## Status

Accepted. Amended by ADR 0026: a `TPO` step command changes the
tempo mid-pattern, and step starts count from the last tempo change.

## Context

A playing pattern's rhythm wasn't steady (#203). The pattern clock ran on
the main loop: the session loop and the tools window called the pattern
registry's `advance(dt)` once per frame, adding the frame's duration. When
the clock crossed into a new step, the step's notes went to the mixer as
note-on events with no time attached. The mixer drains its event ring once
per audio buffer (ADR 0002), so each note started at the next buffer
boundary.

Each note was therefore late by up to a frame plus up to a buffer, by a
different amount every time. At 120 bpm with 4 steps a beat that is a 10
to 20% swing on every step. A slow frame delayed its notes further. A
window on a hidden Hyprland workspace gets about one frame a second (ADR
0010), so its patterns all but stopped.

We considered two fixes:

- **Schedule ahead.** Keep the clock on the main loop, but post each step's
  notes a frame or two early with a sample timestamp the mixer honours.
  That evens out the timing, but a stall longer than the lead time still
  drops or bunches notes.
- **The mixer owns the clock.** Count time in output samples in the audio
  callback, and start each step's notes on the sample the step starts.

## Decision

The mixer owns every playing pattern's clock. The glossary's **pattern
clock** entry has promised this upgrade, without an API change, since
patterns were added.

- The clock counts output samples. Each step's start is worked out from
  step 0 (`round(n × samples per step)`), so fractional step lengths don't
  drift.
- The mixer ticks each playing pattern once per output sample, before
  summing that sample's voices. A step's notes, releases, glides and
  volume changes apply on the sample the step starts.
- The step logic (rests, ties, step slide, ADR 0016) moved into
  `PatternPlayer`: a pure, allocation-free type that the mixer ticks. It
  reports what to sound as actions instead of posting events.
- The main thread controls playing patterns only through the event ring:
  start, stop, pause, seek, and a swapped copy of the pattern when the
  pattern editor edits a playing track's steps or patch. Edits take effect
  from the next step, as before.
- The mixer publishes each pattern's current step and a one-shot's end in
  atomics. `pattern.step` returns the step the mixer last started, with no
  correction for output delay.
- **The mixer never allocates or frees.** The pattern registry allocates
  each `PatternPlayer` and pattern copy, hands the mixer pointers, and
  frees them once the engine reports it has applied the event that let go
  of them (a stop, a swap, a one-shot's end). Pattern events wait in a
  main-side queue when the ring is full, rather than being dropped.
- **At most 8 patterns play at once**, in fixed mixer slots. Compiling is
  unlimited. Playing a ninth fails (`play` returns false and logs a
  warning); it never stops an older pattern.
- `pattern.compile` only registers a pattern; `pattern.play` starts it, as
  its documentation already said. Before, compiling also started playback.
- **A stall doesn't pause playback; a pause does.** Patterns keep time
  while the main loop stalls, as streamed music does on desktop (ADR
  0010). The pause menu and Android's background pause stop every
  pattern's clock through an atomic, which any thread may set.
- **One path on every target.** The mixer runs through
  `AttachAudioMixedProcessor` on desktop, web and Android alike. On web it
  shares the main thread with the game, so the hand-off is trivially safe
  there too. There is no main-loop fallback.

## Consequences

- Notes start on the exact sample of their step, whatever the frame rate.
  A unit test renders a pattern in irregular buffers and checks each
  onset to the sample.
- Patterns keep playing through a hidden window, a long frame or a
  blocking load, on every target. A web tab in the background keeps its
  patterns playing for as long as the browser keeps its audio running.
- Patterns only advance while the audio callback runs. Before the browser
  unlocks audio on web (or with no audio device), `pattern.step` stays at
  the start step instead of counting silently.
- Ticking costs one comparison per playing pattern per output sample.
- A game can't play more than 8 patterns at once. With 16 voices, more
  would mostly steal each other's voices anyway.
- Ending or stopping a pattern frees its memory a little later: on the
  next registry call after the mixer's next buffer. While the callback
  doesn't run (no audio device, web audio still locked), nothing is freed:
  each play and stop holds on to its memory until audio starts.
- One-shot `sfx` and `synth` calls still start at the next buffer boundary.
  Only patterns are sample-accurate.
- A test-only counting allocator shows the mixer makes no heap calls while
  patterns play, pause, seek, end and stop.
