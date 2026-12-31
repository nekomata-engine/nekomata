# Speech and DX7 voices

## Factory words

Nekomata ships 48 words, so a game can talk before you record anything. Each
comes in a male and a female voice, `ready_m` and `ready_f`:

- `zero` to `nine`
- `ready`, `set`, `go`, `start`, `pause`, `continue`, `game_over`, `time_up`
- `you_win`, `you_lose`, `level`, `score`, `bonus`, `high_score`, `perfect`
- `warning`, `danger`, `fire`, `jump`, `extra_life`, `player`
- `power`, `up`, `down`, `speed`, `damage`, `hurry`, `laser`, `shotgun`,
  `missile`, `save`
- `all`, `your`, `base`, `are`, `belong`, `to`, `us`

Pick one from the **WORDS** list of the [instrument editor](instrument-editor.md),
or copy its file from `examples/presets/words/` into your project's `words/`.
Either way it's a word file of your own from then on: a newer nekomata never
changes how it sounds. The editor never writes over a word file you already
have.

To say several words in a row, list them in one part and play a note per
word, `harmonics` picking each:

```lua
local talk = {
  model = synth.SPEECH, freq = 100, morph = 1,
  words = { require("words.game_over_m"), require("words.you_win_m") },
}

local function say(i)
  talk.harmonics = (i - 0.5) / #talk.words
  return synth.sfx(talk)
end
```

Start each word once `synth.is_playing` says the one before it is over.
`examples/presets` plays every factory word and does this for a whole sentence.

## Writing a DX7 voice

`synth.SIX_OP` plays a DX7 voice: six **operators**, each a sine wave with its
own envelope and level, wired together by an **algorithm**. An operator that
is heard is a **carrier**; one that bends another's phase is a
**modulator**, and its level is how bright the carrier it feeds becomes. A
voice is written by choosing, for each operator, a frequency ratio and an
envelope, then which algorithm connects them.

- **Algorithm** (1 to 32): which operators feed which. A few go a long way:
  `1` (two stacks: operator 2 into 1, and 6 into 5 into 4 into 3, with
  feedback on 6) for basses and leads; `5` (three pairs, 2 into 1, 4 into 3, 6
  into 5) for electric pianos, one pair per layer of the sound; `22` (2 into
  1, and 6 into each of 3, 4 and 5) for brass and strings; `32` (all six
  carriers, no modulation) for organs, each operator a drawbar.
- **Feedback** (0 to 7): one operator per algorithm modulates itself, from a
  sine at `0` toward a saw, then noise, at `7`.
- **Ratio**: coarse `0` is half the note, `1` to `31` that multiple of it;
  fine (0 to 99) adds a percentage. Carriers on whole ratios play in tune.
  Modulators on whole ratios give harmonic tones (`1` saw-like, `2` hollow,
  `14` a glassy tine); ratios like `3.5` or `1.41` give bells and metal.
  Detune (0 to 14, `7` none) spreads two similar operators a few cents apart
  for chorus.
- **Output level** (0 to 99): about 0.75 dB a step. On a carrier it is
  loudness; on a modulator it is brightness, and above about `80` it gets
  harsh.
- **Envelope**: four rates and four levels (0 to 99, a rate of `99` the
  fastest). The level moves at rate 1 to level 1 on the note-on, then at
  rate 2 to level 2, then at rate 3 to level 3, where it holds while the note
  does; on the note-off it moves at rate 4 to level 4 (usually `0`). A
  struck sound has level 3 at `0`; a held one keeps it high. A modulator
  that decays faster than its carrier gives a bright attack that mellows, the
  heart of most FM keys and plucks; one that rises slowly gives a brass swell.
- **Velocity sensitivity** (0 to 7) and **rate scaling** (0 to 7): how much
  `harmonics` (nekomata's velocity) raises the operator's level, and how much
  faster its envelope runs up the keyboard, as a real piano's high notes die
  sooner.

The four shipped voices are written this way, each a starting point to
change, and a `.syx` file imports as described under [Models](models.md) (or
dropped on the [instrument editor](instrument-editor.md)). You can also write
the `dx7` field's 310 hex digits directly: they are the voice's 155 bytes, two digits each, in the DX7's
single-voice layout. Operator 6 comes first, 21 bytes each:

| Byte  | Operator field                                   |
| ----- | ------------------------------------------------ |
| 0-3   | envelope rates 1-4                               |
| 4-7   | envelope levels 1-4                              |
| 8     | keyboard level scaling break point (`39` is C3)  |
| 9-10  | level scaling left and right depth               |
| 11-12 | level scaling left and right curve               |
| 13    | rate scaling (0-7)                               |
| 14    | amplitude modulation sensitivity (0-3)           |
| 15    | velocity sensitivity (0-7)                       |
| 16    | output level (0-99)                              |
| 17    | oscillator mode (`0` ratio, `1` fixed frequency) |
| 18    | coarse (0-31)                                    |
| 19    | fine (0-99)                                      |
| 20    | detune (0-14)                                    |

The voice's own fields follow the six operators:

| Byte    | Voice field                                            |
| ------- | ------------------------------------------------------ |
| 126-129 | pitch envelope rates 1-4                               |
| 130-133 | pitch envelope levels 1-4 (`50` is no bend)            |
| 134     | algorithm, minus one (0-31)                            |
| 135     | feedback (0-7)                                         |
| 136     | oscillator key sync (`1` restarts every note in phase) |
| 137-140 | LFO speed, delay, pitch depth, amplitude depth         |
| 141-142 | LFO key sync, LFO wave                                 |
| 143     | pitch modulation sensitivity (0-7)                     |
| 144     | transpose (`24` is none)                               |
| 145-154 | the name, ten ASCII characters                         |
