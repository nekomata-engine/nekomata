# 22. Factory presets are copied from one embedded folder, never linked

Date: 2026-12-17

## Status

Accepted. Builds on ADR 0021 (instruments) and ADR 0014 (editor files
linked by `require`). Replaces the instrument editor's nine category
presets. Amended 2026-12-24: a preset may play a stand-in sample (see the
end).

## Context

The instrument editor starts a new instrument from one of nine category
presets (coin, jump, laser, hit, blip, drum, bass, lead, pad). They are
one-part values hard-coded in Rust, the sfxr-style ideas of before
instruments, mapped to the nearest model by the waveform each used to
play. Most of the 22 models appear in none of them, and nothing shows what
two parts, the low-pass gate or an LFO can do.

The engine should instead ship a library of about 80 instruments, built
by sound design rather than mapped from old waveforms. They come in nine
categories (drums, bass, lead, keys, pad/strings, pluck, orchestral, FX,
voice), and together they must cover four genres with a full arrangement
each: symphonic, rock, electro and ambient. To check that by ear, an
example game plays each genre from the library alone.

That raises three questions: what form a factory preset takes, how a game
gets one, and how the example game plays the same sounds the editor offers
without a second copy drifting from the first.

## Decision

**Factory presets are ordinary instrument files in
`examples/presets/instruments/`, the only copy, which the engine embeds at
build time. The instrument editor copies one into a project; a game never
links to one.**

- **Instrument files, not engine values.** A factory preset is written
  in the same format a project's instrument files use, and read by the
  same reader. What the library holds is what a game author can write,
  and a reader change that breaks a preset fails the build's tests.
- **One copy, owned by the example.** `examples/presets` plays the
  factory presets as its own instrument files, linked by `require` like
  any project's (ADR 0014). The engine embeds that folder, so editing a
  file there changes the engine's library: the example is load-bearing.
- **Copied, never linked.** New in the instrument editor copies a factory
  preset into the project's `instruments/` under a numbered name
  (`bass_acid_1`). From then on the file is the project's: the game
  links it, the bundle ships it, and a newer engine with a retuned preset
  leaves the game's sound alone. No `require` path reaches the engine's
  copy.
- **Flat names, category first.** `bass_acid.lua`, `orch_timpani.lua`,
  `fx_coin.lua`. A table in the engine gives the categories' order and
  labels, and the picker groups by the prefix. Subfolders would make the
  copy's name a path, which an editor file's name can't hold.
- **Genre is a check, not a tag.** The four genres decide what the
  library must contain; no file records a genre. Tags can be added later
  without changing a file.
- **Our own sound data only.** DX7 voices in factory presets are written
  for nekomata, not taken from Yamaha's banks (ADR 0021); no TI words; no
  product names in file names (`keys_epiano`, not a brand).
- **No new DSP.** Factory presets use what an instrument can do today.
  Drive comes from the waveshaping and VA models. Space came from detuned
  second parts and slow modulation while V1 had no send effects (ADR
  0021); since the sends (ADR 0027), the pad and orchestral presets, and
  the voice, keys and pluck presets the ambient and symphonic demos play
  (`voice_choir`, `voice_formant_pad`, `keys_bell`, `pluck_mallet`), carry
  `reverb` and `delay_send` levels, set against the default send settings.
  A copy plays through its own project's sends. Basses, drums and the rest
  stay dry.
- **Checked by a test and by ear.** One headless test over the folder
  checks that every factory preset sounds, peaks below full scale, follows
  the note within ±10 cents from C2 to C6 (unless pinned, a drum, all
  chord or noise models, or one of the few sound effects that bend or
  stack pitch on purpose, each named in the test with its reason), sits
  within ±3 dB RMS of its category's median (a sound of sparse clicks, named in
  the test, may read quieter), and that every model appears
  in at least two. A maintainer listens to every preset and the four genre
  demos before the library is done.

Factory presets are distinct from **model inits**: a model init is the
starting settings a model gives one part when it's picked in the editor,
applied by the editor alone and never stored as a file.

## Considered options

- **Keep presets as Rust values.** Today's form. Not in the format authors
  write, so they can drift from what the reader accepts, and a game can't
  play them without a copy.
- **Let games `require` factory presets from the engine.** No copy at all,
  but a game's sound would change with each engine version that retunes a
  preset, and a project could no longer be read without the engine that
  made it.
- **Engine assets plus a copy in the example.** Keeps the engine's files
  apart from an example, but two copies of 80 files need a test to stop
  them drifting, and every edit has to happen twice.
- **Folders per category.** Reads well in the repo, but the copy's
  `require` name would become a path.

## Consequences

- `examples/presets` replaces `examples/synth.lua` as the place to hear
  what the models do.
- Changing a factory preset is an engine change: it lands in the
  changelog and passes the folder's test.
- A project made before a preset was retuned keeps its copy as it was.

## Amendment, 2026-12-24 (stand-in samples)

A crash and a sampled drum machine's hats are recordings (ADR 0037), and we
have none we may ship. A factory preset can still carry what surrounds the
recording: the envelope, the level and the degrade.

- **A preset may have a sample part (ADR 0033) that plays a stand-in**, a
  `.wav` in `examples/presets/sfx/`. It is rendered from our own synth, so
  "our own sound data only" holds: never a recording.
- **The stand-in is copied with the preset**, by New or by picking the
  preset over an open instrument, into the project's `sfx/`. A file already
  there is left alone: it may be the author's recording.
- **Games don't change.** A part naming a missing file is still an error.
- **Every engine binary carries the stand-ins**, about 310 KB for the first
  two, so presets share them: both hats play `hat.wav`. A test fails on one
  no preset plays.

Rejected: a part that names a model to play until its file exists (a
mistyped name would play the wrong sound in a shipped game), and a silent
empty slot (nothing to hear while browsing, and easy to ship).
