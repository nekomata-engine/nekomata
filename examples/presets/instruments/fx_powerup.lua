-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.VA,
  harmonics = 0.5,
  timbre = 0.5,
  morph = 0,
  freq = 440,
  volume = 0.55,
  transpose = 6,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 5, hold = 400, decay = 200 },
    { shape = synth.AHD, dest = synth.PITCH, amount = 12, attack = 500, hold = synth.FOREVER, decay = 0 },
    { lfo = synth.LFO_SQUARE, rate = 14, dest = synth.PITCH, amount = 6 },
  },
}
