# 47. The engine draws a game's touch buttons on the website too

Date: 2026-12-31

## Status

Accepted. Extends ADR 0008 and ADR 0041.

## Context

A game can ask for the **touch overlay** with `touch_buttons` or `touch_stick`
in its `_config`. The engine draws it on Android and in a web export. Most
examples and some **community games** don't ask for it, so the website guesses
buttons from the inputs their Lua names, and adds them under the game.

A guess is sometimes wrong. OBSI is played by tapping, and got a button that did
nothing. Geoarena reads more keys than the guess allows. The site needs a way for
an author to say which buttons a game has.

## Decision

**The engine draws the buttons on the site as well**, for a game that sets
`touch_buttons` or `touch_stick`. The site adds none to it.

**`item.json` has no list of buttons.** `_config` already holds one, and it's the
only project config (ADR 0008).

**A game whose `item.json` lists touch controls gets no guess.** Its author has
said how it's played by touch.

**The guess stays for the other games.** An example gets buttons without setting
anything.

## Considered options

- **A list of buttons in `item.json`**: it could name raw keys, which
  `touch_buttons` can't. But the author would describe the buttons twice, and the
  list would only work on the site.
- **A stick drawn by the site**: a second one to keep like the engine's.
- **No guess**: one rule less, but every example would need `touch_buttons` to
  be played on a phone.

## Consequences

- An author sets the buttons once, for the site, a web export and Android.
- A game that reads raw keys has to read **actions** too before `touch_buttons`
  can help it.
- A community game gets a change to the touch overlay only when its **pinned
  engine** moves.
- Listing touch controls for a game that needs buttons, without setting
  `touch_buttons`, leaves it with none.
- The site finds the setting by searching the bundle's Lua, so it misses one that
  is set in an unusual way.
