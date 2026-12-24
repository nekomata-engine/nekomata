-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.VA,
  harmonics = 0.5,
  timbre = 0.5,
  morph = 0,
  freq = 659.26,
  volume = 0.6,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 5, hold = 400, decay = 250 },
    { shape = synth.AHD, dest = synth.PITCH, amount = -24, attack = 650, hold = synth.FOREVER, decay = 0 },
    { lfo = synth.LFO_TRIANGLE, rate = 9, dest = synth.PITCH, amount = 3 },
  },
}
