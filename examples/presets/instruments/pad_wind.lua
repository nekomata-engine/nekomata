-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.FILTERED_NOISE,
  harmonics = 0.5,
  timbre = 1,
  morph = 0.6,
  freq = 261.63,
  volume = 1,
  reverb = 0.5,
  pin = 700,
  amp = 1.18,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 800, decay = 500, sustain = 0.9, release = 2000 },
    { lfo = synth.LFO_SINE, rate = 0.08, dest = synth.HARMONICS, amount = 0.15 },
    { lfo = synth.LFO_TRIANGLE, rate = 0.2, dest = synth.LEVEL, amount = 0.4 },
  },
}
