-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.WAVESHAPING,
  harmonics = 0.65,
  timbre = 0.5,
  morph = 0.3,
  freq = 65.41,
  volume = 0.62,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 150, decay = 500, sustain = 0.7, release = 700 },
    { shape = synth.AHD, dest = synth.TIMBRE, amount = -0.3, attack = 10, hold = 0, decay = 900 },
  },
}
