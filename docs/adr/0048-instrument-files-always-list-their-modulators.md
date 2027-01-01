# 48. Instrument files always list their modulators

Date: 2027-01-01

## Status

Accepted. Extends ADR 0021.

## Context

A part's envelope and slide are **modulators**, but there are two ways to write
them: a `mods` list, or the **short form**, plain fields such as `attack`,
`decay` and `slide`. The instrument editor showed both, as a FLAT / MODS choice.
That turned a detail of the file into a choice about the sound, and hid that an
envelope is a modulator.

A part could also have no **level envelope** at all, when its `mods` aimed only
elsewhere.

## Decision

**The instrument editor shows and saves only modulators.** There is no FLAT
mode.

**Every part it saves has a level envelope, in its first slot.** Its destination
can't be changed and it can't be removed. A part whose level something else
shapes, such as a struck model, gets one that opens at once and stays open while
the note is held, so it sounds as before.

**The default envelope means the same written out.** A struck model, a gated
part or a sample with no envelope closes its model's gate after a second, which
is what ends a sustaining `SIX_OP` sound effect. The engine does the same when a
part's `mods` hold exactly that default envelope, so a converted file ends too.
Any other envelope holds the gate for as long as the note.

**Older instrument files are migrated.** `nekomata migrate` rewrites them, and
the editor makes the same conversion when it opens one, saving it only once
there is an edit.

**Lua code keeps the short form.** `synth.sfx({ freq = 440, decay = 80 })` still
works, and the engine still reads the short form from a file, so a game that
hasn't been migrated plays as it did.

## Considered Options

- **Remove the short form from the engine too.** One way to write a sound, but it
  breaks existing games, and a sound effect written on one line in code gets
  longer.
- **Refuse unmigrated files in the editor**, as it does patch files. The
  conversion changes nothing that is heard, so a refusal would only add a step.
- **Keep FLAT, under a clearer name.** It would still offer two ways to set the
  same thing.
