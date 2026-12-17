-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.VA_VCF,
  harmonics = 0.5,
  timbre = 0.55,
  morph = 0.2,
  freq = 440,
  volume = 1,
  filter = synth.LOWPASS,
  cutoff = 0.8,
  resonance = 0.1,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 120, decay = 200, sustain = 0.8, release = 250 },
    { shape = synth.ADSR, dest = synth.TIMBRE, amount = 0.1, attack = 150, decay = 300, sustain = 0.3, release = 250 },
    { lfo = synth.LFO_SINE, rate = 5.5, dest = synth.PITCH, amount = 0.08 },
  },
}
