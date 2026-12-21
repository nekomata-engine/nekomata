-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.PARTICLE,
  harmonics = 0.7,
  timbre = 0.9,
  morph = 0.1,
  freq = 261.63,
  volume = 0.76,
  reverb = 0.5,
  delay_send = 0.3,
  pin = 3000,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 500, decay = 500, sustain = 0.9, release = 1500 },
  },
}
