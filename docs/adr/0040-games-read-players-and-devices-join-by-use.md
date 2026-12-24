# 40. Games read players, and devices join by use

Date: 2026-12-24

## Status

Accepted. Brings in the per-pad player assignment that the controller
layout spec (#117) left out of scope.

## Context

Every device fired the same **actions**, so two people with two gamepads
drove the same character and a versus game wasn't possible. The engine
samples each pad apart, but Lua only saw the union.

A pad's slot can't stand for a person. On desktop a pad takes the first
free slot when it connects, so two pads that drop can come back swapped,
and a handheld's built-in pad can hold slot 1 while two friends play on
slots 2 and 3.

## Decision

**Games read a player, not a pad.** `held`, `pressed`, `released`,
`stick`, `trigger`, `mapping_for` and `last_source` take an optional
**player** as their last argument, 1 to 4. Without it, or with `nil`,
they read anyone's device as before, so existing games don't change and
single-player code leaves it out. Any other number is an argument error.

**A device joins by use.** The keyboard, the **touch overlay** and each
pad are one device each. The first press of an action on a device that
belongs to nobody makes it the lowest free player number, and that press
already counts as the player's.

- **The keyboard joins like a pad.** If it were always player 1, the
  first pad would have to be player 1 too, and keyboard against gamepad
  would need a special case. The cost is that one person who moves from
  the keyboard to a pad becomes player 2.
- **A pad that disconnects frees its number**, and the next device to
  join takes the lowest free one. Two pads of the same model can't be
  told apart, so the engine doesn't try to give a pad its old number.
  Losing window focus frees nothing.
- **Presses in the pause menu join nobody.**
- **`input.joined(player)`** says whether a player has a device. The
  engine doesn't pause when one leaves: the game decides.
- **`input.clear_players()`** frees every number, for a join screen. A
  **reset** does the same; **live reload** keeps the players.

**Everything else stays shared**: one keymap and one pad map for all
players, and any device opens and moves through the **pause menu**. The
mouse, raw keys and **touch points** have no player. A touch player's
`last_source` is `"keyboard"`, because ADR 0011 left a touch source out.

## Considered Options

- **Raw pad slots** (`input.held(action, slot)`): every game would have to
  handle reconnects and the handheld case itself.
- **Numbers by connection order**: an untouched built-in pad would be
  player 1.
- **A player object** (`input.player(2).held(action)`): a second way to
  call every function. A game's own player class can store its number.

## Consequences

- On Android, raylib reports every pad as slot 1, so all pads there are
  one device, and never reports one leaving, so its number stays taken
  (#501).
- Two people on one keyboard still need raw keys.
- A right stick, an arrow key or a finger on the touch stick fires no
  action, so none of them joins on its own.
