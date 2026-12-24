-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.FM2,
  harmonics = 0.477,
  timbre = 0.35,
  morph = 0.5,
  freq = 261.63,
  volume = 0.31,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 10, hold = 380, decay = 80 },
    { shape = synth.AHD, dest = synth.PITCH, amount = 30, attack = 450, hold = synth.FOREVER, decay = 0 },
    { lfo = synth.LFO_SINE, rate = 30, dest = synth.PITCH, amount = 5 },
  },
}
