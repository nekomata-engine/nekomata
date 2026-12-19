-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.VA,
  harmonics = 0.5,
  timbre = 0,
  morph = 0.48,
  freq = 220,
  volume = 0.3,
  reverb = 0.5,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 120, decay = 200, sustain = 0.8, release = 300 },
  },
  slide_ms = 200,
}
