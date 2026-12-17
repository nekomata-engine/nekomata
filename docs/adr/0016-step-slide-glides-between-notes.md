# 16. A step slide glides between notes: retriggered on a note, legato on a tie

Date: 2026-12-13

## Status

Superseded by ADR 0025: a `PSL` step command replaces the step
slide.

## Context

`pattern.compile` accepts a per-step `slide = true` and documents it, but
playback ignores it (#163). The pattern editor's slide toggle (#197) waits
on a meaning, because the editor never offers what the game won't play.

What the engine does today:

- **Every pitch step starts a new voice.** The pattern registry sends the
  track's old voice a note-off and posts a note-on for a new one. A tie
  sends nothing, so the old voice keeps sounding. A rest sends a note-off.
- **The patch's `slide` is a bend, not a glide.** A pitch envelope ramps
  the voice from its own note to `slide` semitones away over `slide_ms`,
  then holds. `slide_ms` falls back to the patch's `decay`.
- **No engine path moves a voice's pitch over time.** A **parameter
  change** sets the new frequency in one jump. The phase stays
  continuous, so it doesn't click.

## Decision

A **step slide** makes a **glide**: the track's pitch moves from the note it
last played to a new note. Linear in semitones, like the patch's bend.
Where the flag sits picks the kind of glide.

**On a pitch step** (`{ note = "E4", slide = true }`): retriggered glide.
The step starts a new voice as usual, with a fresh attack, but its pitch
starts at the track's previous note and glides to E4 over the track
patch's `slide_ms`. The patch's own `slide` bend still applies on top:
the two offsets add.

**On a tie** (`{ note = "&", slide = true }`): legato glide. The held voice
isn't retriggered. Over exactly one step (`60 / (bpm * steps_per_beat)`
seconds), its pitch glides to the track's next pitch step, then holds
there. When that next note's step arrives it continues the same voice: no
note-off, no new attack. Its own step volume, if any, still applies. Its
own `slide` flag changes nothing, because the voice is already at that
pitch.

```lua
{ "C4", { note = "&", slide = true }, "E4" }
-- C4 sounds, bends up to E4 across the tie step, and E4 continues it.
```

The edge cases:

- **The previous note is what the track last played in this playback.**
  Rests don't clear it. A playback starts with no previous note:
  `pattern.compile`, and `pattern.play` after `pattern.stop`, both start
  fresh. Pausing and resuming keeps it.
- **First step, first pass.** No previous note, so a sliding note plays
  plain.
- **After a rest.** `C4, -, {E4 slide}` glides from C4. The rest released
  C4's voice, but C4 is still the previous note.
- **Across a plain tie.** `C4, &, {E4 slide}` glides from C4, which the
  tie held.
- **Loop wrap.** A sliding note on step 0 glides from the last note of the
  previous pass. A sliding tie on a track's last step glides to that
  track's first pitch step on the next pass.
- **No next note.** A sliding tie with no pitch step after it (a rest
  comes next, or a one-shot track ends) holds its pitch like a plain tie.
- **Nothing sounding.** A legato glide moves whatever voice the tie is
  holding. If the patch's envelope has already finished (an AHD or DRUM
  patch), the glide is silent. Ties already work this way: use
  `shape = synth.ADSR` to make tied notes ring out.
- **Several ties in a row.** The glide lasts one step from the first
  sliding tie. A later tie (sliding or not) holds the target pitch until
  the next note.
- **Tracks are independent.** Each track has its own previous note.

`slide` stays a strict boolean. `slide = false` means the same as leaving
it out. Any other non-nil value (`slide = 0`, `slide = "yes"`) is a
compile error; today mlua reads it as true. `slide` on a rest
(`{ note = "-", slide = true }`) is a compile error; today it is dropped
without a word.

- **Two placements, two musical jobs.** A sliding note gets a fresh attack,
  so it works with every envelope shape, including the default AHD
  plucks. A sliding tie is the 303-style legato line, and it only makes
  sense where a voice is still held, which is what ties are for.
- **The retriggered glide reuses `slide_ms`.** It needs no new patch field
  and no new patch editor control. A per-step glide time was rejected to
  keep the step flag a toggle.
- **The legato glide is tempo-relative.** One step means the voice lands
  exactly when the next note is due, at any tempo.

## Considered options

- **Retrigger only.** Simplest, but a slide would never be truly legato.
- **Legato only.** Silent on the default AHD patch, because the previous
  voice has usually decayed by the time the next note arrives.
- **Apply the patch's `slide` bend on that step only.** Duplicates the
  patch's bend and gives patterns no way to glide between their own notes.
- **Glide from the note written to the left of the step, not the one
  played.** The same every pass, but at step 0 of a looping pattern it
  glides from a note that has never sounded on the first pass, and it
  needs special cases for ties and rests.
- **A new `glide_ms` patch field.** More control, but it adds a patch field
  and a patch editor control for one feature.

## Consequences

- The callback mixer needs a second pitch offset on a voice, separate from
  the bend: one that starts at a given number of semitones and ramps to
  zero over a given time. A note-on carries it for a retriggered glide.
  A legato glide reaches a held voice through a new event, or a timed
  form of the parameter change.
- The pattern registry tracks each track's previous pitch per playback.
  A note after a sliding tie doesn't send a note-off and a note-on: it
  keeps the held voice.
- This ships as a fix, not a breaking change. The documented `slide = true`
  never played. The new compile errors only reject input that never did
  what it said.
- The pattern editor's slide toggle (#197) is allowed on notes and ties
  and refused on rests.
