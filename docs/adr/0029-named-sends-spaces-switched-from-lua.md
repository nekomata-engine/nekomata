# 29. Named sends spaces, switched from Lua

Date: 2026-12-19

## Status

Accepted. Amends ADR 0027 (sends set per project, "Lua can't change
them") and settles the per-song sends ADR 0028 left out of scope.
Decided in the design Q&A on #328; built in #337-#340.

## Context

ADR 0027 gives a game one reverb and one delay, set in `sends.lua`, for
its whole run, and left "per-scene sends, from Lua or from a future
song" for later. With songs (ADR 0028) a game can want a cave level and
a hall level, or a dry title screen. Up to 8 songs play at once, and the
sends also colour every synth sound effect.

## Decision

A game switches between named **spaces** from Lua. There is still one
reverb and one delay; a space is a set of their settings.

- **Files.** `sends.lua` at the root is the **default space**; every
  other space is `sends/<name>.lua`, in the same format. All load and are
  checked at startup, so a switch reads no file. `default` names the
  default space, so a `sends/default.lua` is skipped with a warning.
- **`synth.space(name)`** switches to a space; `synth.space()` goes back
  to the default. An unknown name raises an error that names the files
  looked for. Lua can't set raw values.
- **At once.** A switch applies immediately and ringing tails ring on
  under the new settings, as a save of `sends.lua` does (the delay time
  glides; the rest jump).
- **Reset.** Starting the game and F5 go back to the default space and
  clear the tails.
- **Live reload.** Saving the playing space applies it at once; saving
  another changes nothing heard until Lua switches to it. If the playing
  space's file is removed, the game keeps its settings and warns.
- **Songs carry no sends.** `song.play` never changes the space.
- **The tools window plays through one space**, the one open in the
  Sends tab, on every tab. The tab picks, creates (as a copy), renames
  and deletes spaces; the default can't be deleted, and a rename doesn't
  touch game code. The song and phrase screens show the space heard.

## Considered options

- **Sends per playing song** (a reverb and delay each). Multiplies the
  cost ADR 0027 turned down, and puts songs and sound effects in
  separate rooms.
- **Songs carrying settings** that `song.play` applies. Two songs at once
  would fight over the one pair, a jingle would change the whole game's
  room, and what the tools play would depend on the last song played.
- **Raw values from Lua** (`synth.sends{...}`), alone or as overrides.
  A space set in code can't be heard in the tools window. Overrides, for
  fades, can be their own design if a game needs them.
- **A glide on every switch**, fixed or chosen from Lua. Left until a
  switch is heard to click.
- **An editor-only "heard through" space in each song file.** Brings
  sends back into song files; one space for the whole tools window is
  enough.
