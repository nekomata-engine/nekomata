-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.BASS_DRUM,
  harmonics = 0.5,
  timbre = 0.7,
  morph = 0.48,
  freq = 50,
  volume = 0.72,
  pin = 50,
  amp = 1,
  aux = 1,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 5 },
    { shape = synth.DRUM, dest = synth.PITCH, amount = 24, attack = 0, hold = 0, decay = 55 },
  },
}
