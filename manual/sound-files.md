# Music files

Background music streamed from disk (or the fused bundle). Only one track plays
at a time; calling `play`, `loop`, or `play_ex` while another is playing stops
the old one first.

- `music.play(name)` — play `music/<name>.<ext>` once and stop at the end.
- `music.loop(name)` — play and loop forever.
- `music.stop()` — stop whatever's playing. No-op if nothing is.
- `music.play_ex(name, volume, pitch, pan, loop)` — play with explicit initial
  params. `loop` is a boolean (`true` to loop forever, `false` to play once).
  `volume` is a `0..1` multiplier on the pause-menu music volume, `pitch` a
  speed multiplier (`1.0` as recorded, `2.0` an octave up) and `pan` `-1..1`
  (left to right). The chosen volume / pitch / pan become
  the initial values that subsequent `music.mutate` calls modulate from.
- `music.mutate(volume, pitch, pan)` — modulate the **currently playing**
  track's params in place. Replace semantics: each call sets the absolute
  values, no stacking. No-op when nothing is playing. Use this for ducking music
  under dialogue, pitch-warping during hitstun, and fade-outs on death. Volume /
  pitch / pan ranges match `music.play_ex`. The engine doesn't expose getters by
  design. Track values in your own game state if you want to tween (see
  `examples/music`).

All four play / loop / stop / play_ex calls are callable from `_init`, so a
title track can start the moment the window opens (no one-frame gap waiting for
`_update`).

Recognized extensions: `.ogg`, `.mp3`, `.wav`, `.flac`. **OGG is recommended for
music as they're small and cross-platform.**

The file stem is the name; `music/intro.ogg` is `music.play("intro")`. Music
lives in a separate directory from `sfx/` because the formats and lifetimes
differ: a sample is loaded fully into memory and played by the synth's mixer,
music is decoded incrementally on the audio thread.
