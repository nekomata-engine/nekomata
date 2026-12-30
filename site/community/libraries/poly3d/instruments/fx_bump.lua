-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.FM2,
  harmonics = 0.235,
  timbre = 0.35,
  morph = 0.5,
  freq = 196,
  volume = 0.438,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 2, hold = 60, decay = 350 },
    { shape = synth.AHD, dest = synth.PITCH, amount = 14, attack = 0, hold = 0, decay = 90 },
    { lfo = synth.LFO_SINE, rate = 11, dest = synth.PITCH, amount = 3 },
  },
}
