# 31. Instruments pan, and the dry mix is stereo

Date: 2026-12-19

## Status

Accepted. Amends ADR 0027, which kept the dry mix mono ("Voices keep no
pan") and turned down "a stereo mixer with pan per voice first".
Decided in a design Q&A on 2026-12-19. Whether pan, or any other mix
setting, should be set per part is left to #351.
Amended by ADR 0032: parts pan too, pan is a modulator destination, and
the delay hears where a voice sits.

## Context

The M8 has a PAN setting on every instrument, centred at 80, among its
mixer settings. (The manual's text doesn't list it, but the instrument
screen shows it.) Nekomata's synth sums every voice to one mono dry
signal and writes it to both channels, so a song can't place its hi-hat
off to one side. A game also can't place a synth sound effect where it
happens on screen, though `sfx.play_ex` already pans WAV files.

## Decision

- **One pan per instrument**, shared by both parts, as on the M8
  (amended by ADR 0032: each part adds its own pan). It
  goes from −1 to 1, defaults to 0, and is saved only when not 0, so
  every existing file plays as before.
- **Equal-power, unity at centre**: left gain √2·cos θ, right gain
  √2·sin θ. A centred voice sounds exactly as it did through the mono
  mix, and a voice moving across the screen keeps the same loudness.
- **A voice can be offset from its instrument's pan.** Games set it with
  `synth.set_pan(id, pan)`. The offset is added to the instrument's pan
  and the sum is clamped to −1…1, so an instrument authored a little
  right stays a little right of wherever the game puts it. The table
  `synth.sfx`/`synth.music` take is the instrument itself, so a `pan`
  key there is the instrument's pan, not an offset; a game placing one
  sound calls `synth.set_pan` right after starting it, which lands at
  once because the voice hasn't sounded yet.
- **A `PAN` step command** sets the same offset: 00–FF with 80 as
  centre, as on the M8. It is a sound command like `HAR`…`AUX` (ADR
  0024): it glides over about 5 ms and goes back to the instrument's
  pan at the next note.
- **The sends hear a voice before its pan.** They stay mono-fed and
  unchanged, so a panned voice's tail comes back from both sides
  (amended by ADR 0032: they hear the voice after its pans, and the
  delay echoes from the voice's side).
- **Pan is not a modulator destination yet.** Modulators belong to a
  part and pan to the instrument; #351 decides how they meet (amended
  by ADR 0032: a `PAN` modulator moves its own part's pan).
- **A dry bounce stays mono and ignores pan.** A game places a bounced
  sound effect with `sfx.play_ex`'s own pan, and baking pan in would
  apply it twice. A wet bounce, already stereo, applies pan.

## Considered options

- **Balance law** (1/1 at centre, 1/0 at the edges). It never adds
  level, but a sound gets 3 dB quieter at the edges, and 6 dB quieter on
  a single-speaker phone.
- **Equal-power at −3 dB in the centre**, raylib's law for WAV sound
  effects. Same curve as the chosen law, but every existing song and
  preset would get 3 dB quieter.
- **M8-style 00–FF in files and Lua.** Every other instrument setting is
  a plain float, and `sfx.play_ex` already takes −1…1. Only the step
  command, whose values are bytes, uses 00–FF.
- **Pan per part.** Lets one part sit left and the other right, but no
  other mix setting is per part yet. Left to #351.
- **Sends after pan**, so echoes start on the voice's side. The reverb
  would need a stereo input path and the delay would have to decide how
  to mix its input.

## Consequences

- A hard-panned voice drives one channel 3 dB harder into the master
  tanh soft clip, so a loud voice panned hard is slightly squashed.
