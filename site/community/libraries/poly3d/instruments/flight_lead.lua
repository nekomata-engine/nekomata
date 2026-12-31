-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.VA,
  harmonics = 0.5,
  timbre = 0.8,
  morph = 0,
  freq = 440,
  volume = 0.27,
  reverb = 0.12,
  delay_send = 0.3,
  amp = 1,
  aux = 0.5,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 5, decay = 300, sustain = 0.7, release = 200 },
    { shape = synth.DRUM, dest = synth.TIMBRE, amount = 0.15, attack = 0, hold = 0, decay = 80 },
    { lfo = synth.LFO_SINE, rate = 5.5, dest = synth.PITCH, amount = 0.05 },
  },
}
