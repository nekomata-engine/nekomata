-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.BASS_DRUM,
  harmonics = 0.45,
  timbre = 0.6,
  morph = 0.68,
  freq = 46,
  volume = 0.72,
  pin = 46,
  amp = 1,
  aux = 1,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 5 },
    { shape = synth.DRUM, dest = synth.PITCH, amount = 14, attack = 0, hold = 0, decay = 45 },
  },
}
