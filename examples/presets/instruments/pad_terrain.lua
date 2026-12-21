-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 261.63,
  volume = 1,
  reverb = 0.45,
  parts = {
    {
      model = synth.WAVE_TERRAIN,
      harmonics = 0.2,
      timbre = 0.35,
      morph = 0.5,
      amp = 0.6,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 900, decay = 600, sustain = 0.8, release = 2000 },
        { lfo = synth.LFO_TRIANGLE, rate = 0.2, dest = synth.MORPH, amount = 0.15 },
      },
    },
    {
      model = synth.WAVE_TERRAIN,
      harmonics = 0.2,
      timbre = 0.35,
      morph = 0.55,
      detune = -8,
      amp = 0.35,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 1200, decay = 600, sustain = 0.8, release = 2200 },
        { lfo = synth.LFO_TRIANGLE, rate = 0.27, dest = synth.MORPH, amount = 0.15 },
      },
    },
  },
}
