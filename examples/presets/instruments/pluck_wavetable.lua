-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.WAVETABLE,
  harmonics = 0.3,
  timbre = 0.4,
  morph = 0.5,
  freq = 440,
  volume = 1,
  amp = 1.8,
  aux = 0,
  low_pass_gate = true,
  gate_decay = 0.4,
  gate_color = 0.6,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 5 },
    { shape = synth.AHD, dest = synth.TIMBRE, amount = -0.3, attack = 0, hold = 0, decay = 150 },
  },
}
