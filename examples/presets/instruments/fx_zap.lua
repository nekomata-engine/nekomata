-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.PHASE_DISTORTION,
  harmonics = 0.5,
  timbre = 0.6,
  morph = 0.5,
  freq = 440,
  volume = 0.33,
  amp = 1,
  aux = 1,
  mods = {
    { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 0, hold = 140, decay = 60 },
    { lfo = synth.LFO_SQUARE, rate = 37, dest = synth.PITCH, amount = 9 },
    { lfo = synth.LFO_RAMP_DOWN, rate = 23, dest = synth.PITCH, amount = 5 },
  },
}
