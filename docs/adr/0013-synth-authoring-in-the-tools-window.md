# 13. Synth authoring lives in the tools window

Date: 2026-12-13

## Status

Accepted. Amended by ADR 0028: songs take the M8's Song → Chain →
Phrase structure for nekomata's own reasons, without PICO-8's model.
Option 3 is no longer turned down: since ADR 0028's phrases in chains
and ADR 0036's rows that line up in time and carry loop start, loop
back and stop markers, pikutracker provides it as its own **Nekomata
Export** ([pikutracker's ADR
0040](https://github.com/adamico/pikutracker/blob/main/docs/adr/0040-nekomata-export-writes-each-chain-row-as-a-nekomata-row.md)).
It writes each pikutracker chain row as one nekomata row of one-entry
chains, phrase loops as `HOP` and the whole song as one song file plus
a tune list. The engine doesn't change for it, and the tools window
stays nekomata's own authoring path, for the reasons below.

## Context

Writing patches and patterns by hand means typing `synth.sfx` option tables
and step strings, then reloading to hear them. We want editors with a UI
that write the code for you. There were three ways to build them:

1. A new tab in the **tools window** (Rust, raylib, desktop-only).
2. A nekomata app: an editor written in Lua as a game.
3. A nekomata export added to pikutracker, the author's PICO-8 tracker.

## Decision

The **instrument editor** and the **pattern editor** are tabs in the
tools window. They read and write **instrument files** under
`instruments/` and **pattern files** under `patterns/`, which a game
`require`s. (Before ADR 0021 the instrument editor was the patch editor,
writing patch files under `patches/`.)

- **The output must land in the project.** A Lua game has no file-writing
  or clipboard API. Its save data goes to the per-game-id folder, not
  into the project. Option 2 would need new engine API first, and that
  API would be a liability in shipped games.
- **Auditioning must sound exactly like the game.** The tools window can
  drive the same callback mixer as a session. pikutracker emulates the
  PICO-8 sound chip, so it never sounds like nekomata.
- **PICO-8's model doesn't map onto nekomata's.** pikutracker has a
  Song → Chain → Phrase arrangement, an instrument per step, effects and
  four fixed channels. A nekomata pattern has tracks with one patch
  each, step strings, step volumes and one BPM. An export would lose
  data in both directions, and it would push the engine to follow
  PICO-8's model.
- **Desktop-only costs nothing here.** Authoring needs the developer's
  filesystem anyway, and the tools window is already where per-project
  authoring tools live.

## Consequences

- The tools window attaches the callback mixer (today only a session
  does) and drives a pattern's clock itself while previewing.
- The editors only write what `pattern.compile` and `synth.sfx` accept
  today. New pattern features (such as an arrangement of patterns,
  effects, or more per-step values) are added to the engine first, each
  with its own ADR, and the editors follow.
- The UI research behind the widget design is in
  `docs/research/synth-editor-ui.md`.
