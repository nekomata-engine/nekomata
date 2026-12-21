-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.FORMANT,
  harmonics = 0.6,
  timbre = 0.55,
  morph = 0.4,
  freq = 440,
  volume = 0.9,
  reverb = 0.3,
  amp = 1,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 30, decay = 80, sustain = 0.9, release = 90 },
    { lfo = synth.LFO_SINE, rate = 5, dest = synth.PITCH, amount = 0.08 },
  },
}
