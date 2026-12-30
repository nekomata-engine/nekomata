# 46. The voice limit follows the device

Date: 2026-12-30

## Status

Accepted. Replaces the voice limit of 32 in ADR 0033, and the choice in ADR 0021's
amendment not to play fewer voices on a phone than on desktop.

## Context

The **voice limit** was 32, a number picked to leave room for samples beside a song. No
one had measured how many voices a machine could really mix. `just bench-headroom` now
counts them. The most voices within the voice budget's limits on time, on 2026-12-30:

| Where | Light | Heavy `VA` | Heavy `STRING` | Heavy `FM2` | Heavy samples |
| --- | --- | --- | --- | --- | --- |
| Linux desktop (Ryzen AI 9 HX 370) | 384 | 140 | 116 | 60 | 136 |
| The same, in Claude desktop's built-in browser | 312 | 120 | 102 | 56 | 116 |
| Galaxy S23, in the Claude app's browser | 152 | 66 | 48 | 28 | 41 |
| Galaxy S23, on any core | 232 | 96 | 72 | 42 | 114 |
| Galaxy S23, on its slow cores alone | 41 | 19 | 14 | 16 | 18 |

A light voice is one part of `VA` without sends. A heavy one has two parts, filters,
modulators and both sends. The last row is held to 80% of real time on average and 100%
for the slowest 1% of 4 ms buffers, the others to half of real time in 10 ms buffers.

No single number fits. A limit of 64 would hold a desktop back and still make light
voices crackle on a phone's slow cores, where 64 take 115% of real time. Even 32 heavy
voices took 124% to 137% there.

## Decision

**The voice limit is 128**, the same everywhere. It only sets how much memory the voices
take.

**The mixer plays as many of them as the device keeps up with: the voice allowance.** The
audio callback times each buffer. When the mix takes more than 75% of real time on
average over about 100 ms, the quietest voices fade out until it takes about 64%, and new
notes take the place of the quietest. When the mix is under about half, the allowance
climbs again by 60 voices a second. On the web the mix shares the page's main thread with
the game, so there the voices go at 50%.

**The allowance never goes under the voice budget**, 16 voices. That stays the promise a
game can rely on.

**A voice counts as loud for its first 50 ms.** Voices make way by how loud their
envelope is, and an attack starts from silence, so at the allowance each note of a chord
took the place of the one before it, and only the last one played.

**Rendering offline has no allowance.** A bounce and the tests always play every voice up
to the limit.

## Consequences

- A game with many voices sounds fuller on a fast machine than on a slow phone. Before,
  the phone crackled instead.
- Which voices go depends on the machine and on the moment. A game that needs to know
  asks `synth.is_playing`.
- A sudden burst of notes can still crackle for about a tenth of a second, before the
  average has caught up.
- 128 voices take about 7 MB of memory, where 32 took under 2.
- 16 heavy `STRING` voices took 87% of real time on the S23's slow cores in this
  measurement, over the 80% the voice budget allows. The allowance can't help there,
  since it never cuts the budget.
