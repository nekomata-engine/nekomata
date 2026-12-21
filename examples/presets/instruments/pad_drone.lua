-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 130.81,
  volume = 1,
  reverb = 0.5,
  parts = {
    {
      model = synth.WAVE_TERRAIN,
      harmonics = 0.5,
      timbre = 0.5,
      morph = 0.5,
      amp = 1.78,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 2000, decay = 500, sustain = 0.9, release = 3000 },
        { lfo = synth.LFO_SINE, rate = 0.05, dest = synth.MORPH, amount = 0.3 },
        { lfo = synth.LFO_TRIANGLE, rate = 0.13, dest = synth.TIMBRE, amount = 0.15 },
      },
    },
    {
      model = synth.SWARM,
      harmonics = 0.35,
      timbre = 0.3,
      morph = 0.8,
      transpose = -12,
      amp = 0.53,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 2500, decay = 500, sustain = 0.9, release = 3000 },
      },
    },
  },
}
