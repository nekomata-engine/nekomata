# Music files

`music` plays music from the audio files in the project's `music/` folder. One
track plays at a time. For music made of notes and instruments, see
[Songs](songs.md).

This plays `music/theme.ogg` in a loop, and makes it quieter while a button is
held:

```lua
function _init()
  State = { volume = 1 }
  music.loop("theme")
end

function _update(dt)
  local target = input.held(input.BTN1) and 0.3 or 1
  State.volume = util.approach(State.volume, target, dt * 2)
  music.mutate(State.volume, 1, 0)
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("hold BTN1: quieter", 4, 4, gfx.COLOR_WHITE)
end
```

A track's name is its file's name without the extension: `music/intro.ogg` is
`"intro"`. Starting a track stops the one that plays, also when it is the same
one. A name that has no file does nothing. You can start a track in `_init`, so
that it plays from the moment the window opens.

- `music.play(name)` plays a track once and stops at its end.
- `music.loop(name)` plays a track over and over.
- `music.stop()` stops the music. It does nothing when no music plays.
- `music.play_ex(name, volume, pitch, pan, looping)` plays a track with these
  values from the start:
  - `volume`: `0..1`, multiplied with the pause menu's Music volume.
  - `pitch`: a speed multiplier. `1` is as recorded, `2` is twice as fast and an
    octave up.
  - `pan`: `-1..1`, from left to right. `0` is the center.
  - `looping`: `true` to play over and over, `false` to play once.
- `music.mutate(volume, pitch, pan)` changes the track that plays, with the same
  ranges. It does nothing when no music plays. Use it to lower the music under
  dialogue, to bend its pitch during a hitstun, or to fade it out on a death.

Each call of `music.mutate` sets all three values. They replace the ones from
`music.play_ex` or the call before, and don't add up with them. No function reads
them back, so keep them in your own `State` when you change them over time. The
[`music` example](https://github.com/nekomata-engine/nekomata/tree/main/examples/music)
does this for all three.

The pause menu pauses the music. A [reset](live-reload.md#reset) doesn't stop
it. Saving, adding or removing a file in `music/` while `nekomata dev` runs loads
the files again and stops the music.

## File formats

The formats are `.ogg`, `.mp3`, `.wav` and `.flac`. Use `.ogg` when you can: its
files are small, and it works on every platform.

Music is decoded little by little while it plays. A [sample](samples.md) from
`sfx/` is decoded as a whole and played by the synth, which suits short sounds.
That's why the two have a folder each.

On the web and on Android, a frame that takes too long can leave a gap in the
music. On desktop the music plays on.
