# Speech and DX7 voices

Two of the synth's [models](models.md) play data: `synth.SPEECH` speaks words,
from your own recordings or from the 48 that ship with nekomata, and
`synth.SIX_OP` plays the voices of the Yamaha DX7, a synthesizer of the 1980s.

This plays a DX7 bell each time you press `BTN1`:

```lua
function _update()
  if input.pressed(input.BTN1) then
    synth.sfx({ model = synth.SIX_OP, dx7 = "bell", freq = 523, harmonics = 0.8 })
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("BTN1: ring the bell", 10, 10, gfx.COLOR_WHITE)
end
```

## Speaking your own words

Record each word as a WAV file: 8, 16, 24 or 32-bit, at any common sample rate.
Mono is best; several channels are mixed down to one. Then turn it into a **word
file**:

```sh
nekomata word hello.wav -o words/hello.lua
```

Without `-o` the command prints the file instead. A word file is a Lua module
that returns the word as hex digits. The word is encoded the way speaking toys
of the 1980s did it (LPC-10: 25 ms frames of loudness, pitch and ten filter
coefficients), in about 200 bytes a second.

List the words in a part's `words`, with `require`, up to 32:

```lua
local greet = {
  model = synth.SPEECH, freq = 100, harmonics = 0,
  words = { require("words.hello"), require("words.goodbye") },
}
synth.sfx(greet) -- "hello"
greet.harmonics = 1
synth.sfx(greet) -- "goodbye"
```

Each note speaks one word, once, from its start. With `words`, the model's
controls do this:

- `harmonics` picks the word. The words share its range equally: with two words,
  below `0.5` is the first and above it the second.
- `morph` is how much of your recording's own intonation plays. At `0` the word
  stays on the note's pitch. At `1` it rises and falls as you said it, and
  `freq = 100` plays it at the pitch you recorded.
- `timbre` shifts the formants, for a smaller or larger throat. Toward either
  end it also speeds the word up or slows it down.

A word shapes its own loudness. Without an envelope it plays in full, and the
voice ends after it (see [Struck models](models.md#struck-models)). An empty
`words`, or a string in it that isn't an encoded word, is an error.

To say several words in a row, play a note per word. Start each one once
`synth.is_playing` says that the one before it is over:

```lua
Talk = {
  model = synth.SPEECH, freq = 100, morph = 1,
  words = { require("words.game_over_m"), require("words.you_win_m") },
}

function _init()
  State = { said = 0, voice = nil }
end

function _update()
  local speaking = State.voice and synth.is_playing(State.voice)
  if not speaking and State.said < #Talk.words then
    State.said = State.said + 1
    Talk.harmonics = (State.said - 0.5) / #Talk.words
    State.voice = synth.sfx(Talk)
  end
end
```

[`examples/presets`](https://github.com/nekomata-engine/nekomata/tree/main/examples/presets)
says a whole sentence this way.

## Factory words

Nekomata ships 48 words, so a game can talk before you record anything. Each
comes in a male and a female voice, such as `ready_m` and `ready_f`:

- `zero` to `nine`
- `ready`, `set`, `go`, `start`, `pause`, `continue`, `game_over`, `time_up`
- `you_win`, `you_lose`, `level`, `score`, `bonus`, `high_score`, `perfect`
- `warning`, `danger`, `fire`, `jump`, `extra_life`, `player`
- `power`, `up`, `down`, `speed`, `damage`, `hurry`, `laser`, `shotgun`,
  `missile`, `save`
- `all`, `your`, `base`, `are`, `belong`, `to`, `us`

Pick one from the **WORDS** list of the [instrument
editor](instrument-editor.md), or copy its file from
[`examples/presets/words`](https://github.com/nekomata-engine/nekomata/tree/main/examples/presets/words)
into your project's `words/`. From then on it is a word file of your own: a
newer nekomata never changes how it sounds, and the editor never writes over a
word file you already have.

[`examples/presets`](https://github.com/nekomata-engine/nekomata/tree/main/examples/presets)
plays every one.

## Playing a DX7 voice

`dx7` (string) picks the voice that `synth.SIX_OP` plays. Nekomata ships four of
its own: `"e_piano"` (the default), `"bell"`, `"bass"` and `"brass"`. What
`harmonics`, `timbre` and `morph` do is in
[Models](models.md#synthsix_op-a-dx7-voice).

To play another voice, convert it from a DX7 `.syx` file, which holds one voice
or a bank of 32:

```sh
nekomata dx7 bank.syx            # lists the bank's 32 voices
nekomata dx7 bank.syx --voice 5  # prints voice 5 as a dx7 field
```

The printed line, `dx7 = "…", -- NAME`, goes straight into the options table, or
into one of its `parts`: each part plays its own voice. Its 310 hex digits are
the voice. For a file with one voice, leave out `--voice`. A file that isn't a
DX7 voice dump, or whose checksum is wrong, is refused with the reason. The
[instrument editor](instrument-editor.md) takes a `.syx` file dropped on its
window too.

## Writing a DX7 voice

A DX7 voice has six **operators**, each a sine wave with its own envelope and
level. An **algorithm** connects them. An operator that you hear is a
**carrier**. One that bends another's phase is a **modulator**, and its level
sets how bright the carrier it feeds is.

To write a voice, choose a frequency ratio and an envelope for each operator,
then the algorithm that connects them. The four voices that ship are made this
way, and you can start from any of them.

- **Algorithm** (1 to 32): which operators feed which. A few are enough for most
  sounds:
  - `1`: two stacks, operator 2 into 1, and 6 into 5 into 4 into 3, with
    feedback on 6. For basses and leads.
  - `5`: three pairs, 2 into 1, 4 into 3, 6 into 5. For electric pianos, one
    pair per layer of the sound.
  - `22`: 2 into 1, and 6 into each of 3, 4 and 5. For brass and strings.
  - `32`: all six carriers, no modulation. For organs, each operator a drawbar.
- **Feedback** (0 to 7): one operator per algorithm modulates itself, from a
  sine at `0` toward a saw, then noise, at `7`.
- **Ratio**: the operator's frequency against the note.
  - Coarse `0` is half the note, and `1` to `31` that multiple of it. Fine (0 to
    99) adds a percentage.
  - Carriers on whole ratios play in tune. Modulators on whole ratios give
    harmonic tones (`1` like a saw, `2` hollow, `14` a glassy tine). Ratios like
    `3.5` or `1.41` give bells and metal.
  - Detune (0 to 14, `7` is none) puts two similar operators a few cents apart,
    for chorus.
- **Output level** (0 to 99): about 0.75 dB a step. It is loudness on a carrier
  and brightness on a modulator, where above about `80` it gets harsh.
- **Envelope**: four rates and four levels (0 to 99, a rate of `99` is the
  fastest).
  - When the note starts, the level moves at rate 1 to level 1, then at rate 2
    to level 2, then at rate 3 to level 3. It stays there while the note is
    held. When the note ends, it moves at rate 4 to level 4 (usually `0`).
  - A struck sound has level 3 at `0`, a held one keeps it high.
  - A modulator that decays faster than its carrier gives a bright attack that
    mellows, as in most FM keys and plucks. One that rises slowly gives the
    swell of brass.
- **Velocity sensitivity** (0 to 7): how much `harmonics` raises the operator's
  level.
- **Rate scaling** (0 to 7): how much faster the envelope runs on higher notes,
  as a piano's high notes end sooner.

Write the voice in any program that saves DX7 `.syx` files, or write the `dx7`
field's 310 hex digits yourself. They are the voice's 155 bytes, two digits
each, in the DX7's single-voice layout. Operator 6 comes first, then 5 down to
1, with 21 bytes each:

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
