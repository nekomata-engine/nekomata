-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.CHORDS,
  harmonics = 0.6,
  timbre = 0.4,
  morph = 0.35,
  freq = 261.63,
  volume = 1,
  reverb = 0.4,
  amp = 1.3,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 800, decay = 600, sustain = 0.8, release = 2000 },
    { lfo = synth.LFO_SINE, rate = 0.15, dest = synth.MORPH, amount = 0.05 },
  },
}
