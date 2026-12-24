-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.VA,
  harmonics = 0.5,
  timbre = 0.5,
  morph = 1,
  freq = 739.99,
  volume = 0.83,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 5, decay = 0, sustain = 1, release = 60 },
    { lfo = synth.LFO_SQUARE, rate = 2.5, dest = synth.PITCH, amount = 2.5 },
  },
}
