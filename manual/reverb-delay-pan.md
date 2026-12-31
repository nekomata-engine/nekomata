# Reverb, delay and pan

## Reverb

Every synth voice can play in one shared room: the synth's **reverb**, Mutable
Instruments' reverb from Rings and Elements. An instrument's `reverb` (number,
`0..1`, default `0`) is how much of it feeds the room, shared by both its
parts; set it beside `parts`, or among a one-part table's fields:

```lua
synth.sfx({ model = synth.STRING, reverb = 0.4 })
synth.music({ reverb = 0.6, parts = { { model = synth.VA }, { model = synth.FM2 } } })
```

The voice feeds the room after its `volume` and its bus slider, so the
pause menu's SFX or Music slider at zero leaves no tail either. The dry mix
stays mono; the room returns different tails on the left and the right, so
a wet voice sounds wide. The tail rings on after the note ends, and a reset
(F5) silences it. Only synth voices reach the reverb: sampled sound effects
and streamed music play dry. An instrument without `reverb` plays as it did.
The room's decay, tone and level are the project's
[sends settings](#sends-settings). A song's `SRV` step command sets the
level for one step (see [Step commands](step-commands.md)).

## Delay

Beside the room, every synth voice can echo through one shared **delay**.
An instrument's `delay_send` (number, `0..1`, default `0`) is how much of it
feeds the delay, shared by both its parts, set where `reverb` is:

```lua
synth.sfx({ model = synth.MODAL, delay_send = 0.5 })
synth.music({ reverb = 0.3, delay_send = 0.4, parts = { { model = synth.VA } } })
```

It is `delay_send`, not `delay`: a part's `delay` is how many ms after the
note-on it starts. The echoes come back every 300 ms by default, each quieter and
darker than the one before, and bounce from left to right. Like the reverb,
the delay is fed after the voice's `volume` and bus slider, rings on after
the note ends, is silenced by a reset (F5), and only hears synth voices. The
two are side by side: the echoes don't go through the room. The echo time,
feedback, tone, width and level are the project's
[sends settings](#sends-settings). A song's `SDL` step command sets the
level for one step (see [Step commands](step-commands.md)).

## Pan

An instrument's `pan` (number, `-1..1`, default `0`) is where it sits between
left and right: `-1` hard left, `1` hard right. It is set where `reverb` is:

```lua
synth.sfx({ model = synth.BASS_DRUM, pan = -0.5 })
synth.music({ pan = 0.3, parts = { { model = synth.VA }, { model = synth.FM2 } } })
```

Each entry of `parts` can have a `pan` of its own (`-1..1`, default `0`): how
far that part sits from the instrument's pan. It spreads a sound wide, while
the instrument's pan still places the whole:

```lua
-- Two detuned saws, one to each side.
synth.music({
  parts = {
    { model = synth.VA, detune = -6, pan = -0.6 },
    { model = synth.VA, detune = 6, pan = 0.6 },
  },
})
```

A part sits at the instrument's pan plus its own plus the voice's
(`synth.set_pan` or `PAN`), plus whatever its [modulators](synth.md#modulators) aimed
at `synth.PAN` add, and the sum is clamped to `-1..1`: under a `pan` of `0.5`,
a part's `0.75` is hard right. In a one-part table without `parts`, `pan` is
the instrument's. A sine LFO on `PAN` auto-pans the part:

```lua
synth.music({
  model = synth.VA,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, release = 200 },
    { lfo = synth.LFO_SINE, rate = 0.5, dest = synth.PAN, amount = 0.8 },
  },
})
```

A centred voice plays exactly as loud as before; a voice keeps the same
loudness as it moves, so a hard-panned one is a little louder on its side
(√2, about +3 dB). The delay hears every voice where it sits: at a delay
`width` of `0` a panned voice echoes from its own side, and at `1` the
ping-pong starts on the left whatever the pan. The reverb's room comes back
from both sides, a little quieter (3 dB) for a hard-panned voice. A game moves a
playing voice with `synth.set_pan`, and a song with the `PAN` step command;
both move every part together. A dry bounce stays centred (the game pans the sound effect when it plays it);
a wet one keeps the instrument's pan, its parts' and their pan modulators. A sample part pans like
any other part.

## Sends settings

The reverb and the delay are set once for the whole project, in an optional
`sends.lua` at its root. It returns a table of plain values; every key is
optional, and a missing one keeps its default:

```lua
return {
  reverb = {
    decay = 0.5, -- 0..1: a short room to a long hall
    tone = 0.5,  -- 0..1: dark to bright
    level = 0.5, -- 0..1: how loud the room returns
  },
  delay = {
    time = 300,     -- 1..2000 ms between echoes
    feedback = 0.4, -- 0..1: one echo to a long trail
    tone = 0.5,     -- 0..1: how bright the echoes stay
    width = 1,      -- 0..1: echoes from each voice's side to full ping-pong
    level = 0.5,    -- 0..1: how loud the echoes return
  },
}
```

The values above are the defaults, which apply when the project has no
`sends.lua`. The file runs with no standard library and must return a table.
If it doesn't (a syntax error, say), a warning names the problem and every
setting keeps its default; a value out of its range or no number, and a key
the file doesn't know, each get a warning too, and the default stands for that
value.

`sends.lua` ships in an export like any other project file. In `nekomata dev`, saving it applies the new settings at once
without re-running your script or stopping songs, and tails already ringing
carry on; a delay time change glides the echoes to the new time, bending
their pitch on the way, rather than clicking. The tools window reads the same
file, so the instrument editor's preview sounds as the game does (it plays
through the [space](#spaces) open in the [Sends tab](tools.md#sends)).

## Spaces

A game can switch the sends between **spaces**: a cave level that echoes, a
hall, a dry title screen. A space is a set of the sends settings; there is
still one reverb and one delay. `sends.lua` is the **default space**, and every
file in a `sends/` folder at the project root is another, named by its file:

```
my_game/
  sends.lua      -- the default space
  sends/
    cave.lua     -- the space "cave"
    hall.lua     -- the space "hall"
```

Each space file has the same format as `sends.lua`, with the same defaults and
warnings. `default` names the default space, so a `sends/default.lua` is
skipped with a warning. Switch with `synth.space`:

```lua
synth.space("cave") -- the sends play the settings of sends/cave.lua
synth.space()       -- back to the default space
```

A switch applies at once, and tails already ringing ring on under the new
settings. Every space is read and checked when the game starts, so a broken
space file warns before a scene needs it, and a switch reads no file. A name
with no file raises an error naming the file looked for and the spaces there
are. Lua can't set the values themselves: they live in the files.

A game starts in the default space, and a reset (F5) goes back to it and
silences the tails. A song never changes the space. A project with no
`sends/` folder has only the default space and sounds as it does without one.
The `sends/` files ship in an export with the rest of the project, and live
reload never re-runs your script for them.
