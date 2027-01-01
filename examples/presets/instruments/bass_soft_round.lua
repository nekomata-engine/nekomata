-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.VA_VCF,
  harmonics = 0.5,
  timbre = 0.25,
  morph = 0.7,
  freq = 65.41,
  volume = 0.6,
  amp = 5.5,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 60, decay = 400, sustain = 0.7, release = 600 },
    { lfo = synth.LFO_SINE, rate = 0.2, dest = synth.TIMBRE, amount = 0.05 },
  },
}
