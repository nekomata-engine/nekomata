-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.WAVESHAPING,
  harmonics = 0.65,
  timbre = 0.5,
  morph = 0.3,
  freq = 110,
  volume = 0.8,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 2, decay = 250, sustain = 0.6, release = 60 },
    { shape = synth.AHD, dest = synth.TIMBRE, amount = -0.3, attack = 0, hold = 0, decay = 200 },
  },
}
