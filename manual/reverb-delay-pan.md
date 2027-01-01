# Reverb, delay and pan

These place a synth sound in space. The **reverb** is a room that all sounds
share, the **delay** repeats a sound as echoes, and **pan** puts it to the left
or right. All three are fields of an [instrument](synth.md). The reverb and the
delay are together called the **sends**.

```lua
function _update()
  if input.pressed(input.LEFT) then
    synth.sfx({ model = synth.STRING, reverb = 0.4, pan = -0.7 })
  end
  if input.pressed(input.RIGHT) then
    synth.sfx({ model = synth.MODAL, delay_send = 0.5, pan = 0.7 })
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("LEFT: a string in a room", 4, 4, gfx.COLOR_WHITE)
  gfx.text("RIGHT: a bell with echoes", 4, 16, gfx.COLOR_WHITE)
end
```

An instrument sets how much of it goes to the reverb and the delay. How the
reverb and the delay themselves sound is set for the whole project, in its
[sends settings](#sends-settings). A game can switch between several of those,
its [spaces](#spaces).

## Reverb

An instrument's `reverb` (number, `0..1`, default `0`) is how much of it goes to
the room. Both its parts share it. Write it beside `parts`, or among the fields
of an instrument without `parts`:

```lua
synth.sfx({ model = synth.STRING, reverb = 0.4 })
synth.music({ reverb = 0.6, parts = { { model = synth.VA }, { model = synth.FM2 } } })
```

The room returns a different sound on the left and on the right, so a sound with
reverb is wide. The reverb is Mutable Instruments' reverb from Rings and
Elements.

## Delay

An instrument's `delay_send` (number, `0..1`, default `0`) is how much of it goes
to the delay. Both its parts share it. Write it where `reverb` goes:

```lua
synth.sfx({ model = synth.MODAL, delay_send = 0.5 })
synth.music({ reverb = 0.3, delay_send = 0.4, parts = { { model = synth.VA } } })
```

Don't confuse it with a part's `delay`, which is how many ms after the note-on
the part starts.

By default an echo comes every 300 ms. Each is quieter and darker than the one
before, and they alternate between left and right. The echoes don't go through
the reverb.

## What goes to the reverb and the delay

- Every synth voice can, with a model or a [sample](samples.md).
  [Music files](sound-files.md) can't.
- A voice goes there after its `volume` and the pause menu's volume for it. With
  the SFX or Music slider at zero, its reverb and echoes are silent too.
- The reverb and the echoes ring on after the note ends. A
  [reset](live-reload.md#reset) silences them.
- In a song, the step commands
  [`SRV` and `SDL`](step-commands.md#srv-and-sdl-reverb-and-delay) set the two
  levels for a note.

## Pan

An instrument's `pan` (number, `-1..1`, default `0`) is where it sits: `-1` is
hard left, `1` is hard right. Write it where `reverb` goes:

```lua
synth.sfx({ model = synth.BASS_DRUM, pan = -0.5 })
synth.music({ pan = 0.3, parts = { { model = synth.VA }, { model = synth.FM2 } } })
```

Each entry of `parts` can have a `pan` of its own (`-1..1`, default `0`): how far
that part sits from the instrument's pan. This makes a sound wide, and the
instrument's pan still moves the whole. In an instrument without `parts`, `pan` is
the instrument's.

```lua
-- Two detuned saws, one to each side.
synth.music({
  parts = {
    { model = synth.VA, detune = -6, pan = -0.6 },
    { model = synth.VA, detune = 6, pan = 0.6 },
  },
})
```

To move a voice while it plays, a game calls
[`synth.set_pan`](synth.md) and a song uses the
[`PAN`](step-commands.md#pan-left-and-right) step command. Both move all parts
together. A [modulator](synth.md#modulators) aimed at `synth.PAN` moves its own
part. Here a sine LFO moves the sound from side to side:

```lua
synth.music({
  model = synth.VA,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, release = 200 },
    { lfo = synth.LFO_SINE, rate = 0.5, dest = synth.PAN, amount = 0.8 },
  },
})
```

A part's place is the sum of all these: the instrument's pan, the part's own, the
voice's (`synth.set_pan` or `PAN`) and the modulators'. The sum is kept within
`-1..1`: in an instrument with `pan = 0.5`, a part with `pan = 0.75` is hard
right.

What pan does to the loudness and the sends:

- The loudness stays the same as a voice moves. For that, a hard-panned voice is
  a little louder on its side (√2, about 3 dB). A voice in the center is as loud
  as one without `pan`.
- The delay hears a voice where it sits. With the delay's `width` at `0`, the
  echoes come from the voice's side. At `1`, they alternate and start on the
  left, whatever the pan.
- The reverb comes back from both sides. It is a little quieter (3 dB) for a
  hard-panned voice.
- A [bounced instrument](instrument-editor.md#bouncing-instruments) without the
  sends is centered, because the game pans the sound when it plays it. With the
  sends it keeps every pan: the instrument's, its parts' and the modulators'.

## Sends settings

The settings of the reverb and the delay are in `sends.lua`, in the project's
root. The file is optional. You can write it by hand, or turn the encoders
(round dials) in the tools window's [Sends tab](tools.md#sends). It returns a
table of plain values:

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
    width = 1,      -- 0..1: echoes from each voice's side to alternating sides
    level = 0.5,    -- 0..1: how loud the echoes return
  },
}
```

These values are the defaults. They apply when there is no `sends.lua`, and to
each key you leave out.

The file can't use Lua's standard library. A mistake in it gives a warning that
names the problem:

- When the file has an error or doesn't return a table, all settings keep their
  defaults.
- When a value is out of its range or isn't a number, that setting keeps its
  default.
- A key that doesn't exist is ignored.

In `nekomata dev`, saving the file applies it at once. Your script doesn't run
again, songs play on, and what already rings goes on. When the delay's `time`
changes, the echoes glide to the new time, which bends their pitch on the way.

`sends.lua` is part of an export, like the project's other files. The tools
window reads it too, so an instrument sounds there as in the game. It plays
through the space that is open in the Sends tab.

## Spaces

A **space** is a set of sends settings with a name. With spaces, a cave can echo
and a title screen can be dry. `sends.lua` is the **default space**. Each file in
the `sends/` folder is another one, named after its file:

```
my_game/
  sends.lua      -- the default space
  sends/
    cave.lua     -- the space "cave"
    hall.lua     -- the space "hall"
```

The files have the format of `sends.lua`, with the same defaults and warnings.
A file named `sends/default.lua` is skipped with a warning, because `default` is
the name of the default space.

`synth.space(name)` switches to a space:

```lua
synth.space("cave") -- the settings of sends/cave.lua
synth.space()       -- back to the default space
```

- The switch applies at once. There is still one reverb and one delay, so what
  already rings goes on with the new settings.
- A name without a file raises an error. It names the missing file and the
  spaces there are.
- A game starts in the default space, and a reset goes back to it.
- A song never changes the space.
- Lua can't change the settings themselves. They are only in the files.

All spaces are read when the game starts. A mistake in one gives its warning
then, and a switch reads no file. The `sends/` files are part of an export. In
`nekomata dev`, saving, adding or removing one never runs your script again.
When you remove the file of the space that plays, its settings stay until the
next switch, with a warning.
