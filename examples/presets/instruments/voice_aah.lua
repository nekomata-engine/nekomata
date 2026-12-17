-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  model = synth.SPEECH,
  harmonics = 0.5,
  timbre = 0.5,
  morph = 0.25,
  freq = 220,
  volume = 1,
  amp = 1.6,
  aux = 0,
  mods = {
    { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 80, decay = 200, sustain = 0.9, release = 300 },
    { lfo = synth.LFO_SINE, rate = 5, dest = synth.PITCH, amount = 0.06 },
  },
}
