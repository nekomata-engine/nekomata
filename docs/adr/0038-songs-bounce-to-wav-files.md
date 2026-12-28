# 38. Songs bounce to WAV files, whole or one per track

Date: 2026-12-24

## Status

Accepted. Extends the **bounce** from instruments to songs.

Built: `nekomata bounce --song` with `--row`, `--seed`, `--wet` and
`--force` (#492), `--loop` (#493), `--tracks` (#494) and the Song tab's
Bounce button (#495).

## Context

`nekomata bounce` prints **instruments** only. An author who wants to hear
a song outside the engine, finish its mix in a DAW, or hand it to someone
has no way to get it out. `docs/IDEAS.md` asks for a "tracker tool with
export".

The parts are there. `AudioEngine::offline` runs the mixer with no audio
device, and a `SongPlayer` runs inside that mixer. What a song adds is that
it may never end, that its tracks share one tempo and one mixer, and that
its `CHA` steps draw new dice on every playback.

Importing music is a separate question, and stays out of the engine:
pikutracker reads PICO-8 carts and MIDI files and writes nekomata songs
(ADR 0013).

## Decision

**`nekomata bounce --song <name>` prints `songs/<name>.lua`** to 16-bit
stereo WAV files at 48 kHz, through the mixer the game uses. Pan is kept,
unlike in an instrument's dry bounce: a song's pan is part of its mix.

**Files go to `bounces/<song>/`**, a folder of their own at the project's
root:

| File | Written |
|---|---|
| `mix.wav` | Always, unless `--loop` replaces it |
| `loop.wav` | With `--loop` |
| `track_1.wav` to `track_8.wav` | With `--tracks`, for each track that sounds |

Nothing in `bounces/` is loaded or bundled. An author who wants the game to
stream a bounce copies it to `music/`. The files carry the bounce marker,
and one without it is skipped unless `--force` is given, as for instruments.

**A song is bounced once through, then rings out.** Play follows the row
markers from row 0 and ends at the first loop back or stop it reaches, or
after the last row. Its notes are then released, and the file ends as an
instrument's bounce does: once the sound has died away, or after 10 s.
`--row <n>` starts at another row, as `song.play(handle, row)` does, which
is how a section only `song.jump` reaches is bounced.

**`--loop` prints the loop alone, ready to repeat.** The song is played
until its loop has gone round once, and the second pass is what's kept, cut
at its exact length. The first pass's tails ring into its start, so the
file repeats without a gap where the sound was cut. A song that reaches no
loop back is refused.

**A track's file is the whole song played with the other tracks' voices
left out.** The song itself is never cut down to one track: the other
tracks still set the tempo with `TPO` and still give each row its length, so
all the files line up. `--tracks` with `--loop` prints the tracks' loops.

**Dry by default, `--wet` for the mix.** `--wet` adds the **sends** as the
project's `sends.lua` sets its default **space**. Track files are always
dry: the reverb and delay are shared by the tracks, and a DAW mix brings
its own.

**`CHA` dice are seeded.** Every file of a bounce is played with the same
seed, so a step the dice skip in the mix is skipped in its track too, and
bouncing again gives the same take. `--seed <n>` picks another.

## Considered options

- **Writing to `music/`.** The game could stream the file at once, but every
  bounce would ship in the exported game beside the song it came from.
- **Writing to `sfx/`.** Files there are **samples**, listed in the
  instrument editor.
- **N loops, then a fade.** What a soundtrack release wants. Left out until
  someone asks: `--loop` gives the material to build one.
- **Cutting the loop from the first pass.** Simpler, but the loop would
  start in silence where a repeat starts in the previous pass's tails.
- **Building a one-track song for each track file.** No filter in the
  player, but it loses the other tracks' `TPO`s, and a row would last only
  as long as that track's own chain.
- **Turning off the soft clip so the tracks sum to the mix.** The mix would
  no longer be what the game plays, or the track files would clip.
- **A fresh roll of the dice for each bounce**, as in the game. The track
  files would not match each other.
- **Ogg Vorbis with loop tags**, for other engines. It needs an encoder, and
  a WAV already opens everywhere.

## Consequences

- **The track files don't add up exactly to the mix.** The mixer soft-clips
  the sum of the voices, so a loud mix is rounder than its tracks. The
  manual says so.
- `--tracks` removes the file an earlier bounce wrote for a track that makes
  no sound now, so the folder never mixes two versions of a song. A file
  without the marker is never removed.
- A song that would play for more than an hour is refused, so a tempo near 0
  can't fill the memory.
- A track file never loses a note to the voice limit, where a very dense mix
  may.
- The song player takes a seed and a track filter. Games keep a fresh seed
  for every playback.
- A loop holding `CHA` steps is one take of them, repeated.
- The glossary's **bounce** covers songs, and `--song` can't be combined with
  an instrument name, `--note` or `--hold`.
- `nekomata bounce` without `--song` still prints every instrument, and no
  song.
- The Song tab's Bounce button calls the same code, as the instrument
  editor's does. It makes the plain dry mix: the loop, the track files and
  the other options stay on the command line.
- `nekomata init`'s `.gitignore` leaves `bounces/` out of git: the files can
  be made again from the song.
