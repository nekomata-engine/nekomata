# 24. A pattern changes a playing voice's sound controls

Date: 2026-12-17

## Status

Accepted. Amended by ADR 0031: a seventh control, the voice's pan
offset (`-1` to `1`, added to the instrument's pan rather than set),
moved by a `PAN` step command and by the game's `synth.set_pan`.
Amended for ADR 0027's sends (#310): the voice's reverb and delay send
levels, set (not added) by the `SRV` and `SDL` step commands; `None`
puts back the instrument's.

## Context

A voice's models and modulators were baked at note-on: a **parameter
change** could only move its frequency and volume. Step commands (ADR
0023) need a tie to change the held voice's timbre or cutoff, and a note's
command to last through its ties. The mixer already rebuilds each part's
harmonics, timbre and morph, and its cutoff, resonance and aux offsets,
every sample as a base value plus the modulators' offsets
(`src/audio_engine.rs`, the part's `next_sample`), so only the base needs
to move.

## Decision

The mixer can set the base of six continuous controls on a playing
voice: **harmonics, timbre, morph, cutoff, resonance and aux**. A new
event carries them, posted by the pattern player.

- The value is a set, 0 to 1, on **every part** of the voice. The
  modulators keep running and add on top of the new base.
- A change ramps over about 5 ms, as a tie's volume does (ADR 0018), so
  it doesn't click or zipper. Plaits' own block interpolation doesn't
  cover the filter or the aux mix.
- The model itself, the filter type, the low-pass gate and the modulators
  stay fixed at note-on: switching a model mid-note resets its state and
  clicks, and a modulator is a running state machine.
- Only patterns use it. Games get no `synth.set_*` call for these yet; the
  event is built so one can be added.

## Considered options

- **Apply sound commands at note-on only.** No mixer change, but a tie
  couldn't sweep a held pad, the main use.
- **A command per part (`TB1`, `TB2`).** Doubles the list for a rare need.
  A part-addressing command can come later.

## Consequences

- The glossary's **parameter change** (game-facing) is unchanged.
- The ring's events grow by one kind; the mixer stays allocation-free.
