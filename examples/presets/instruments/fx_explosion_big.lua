-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 220,
  volume = 0.65,
  parts = {
    {
      model = synth.FILTERED_NOISE,
      harmonics = 0.1,
      timbre = 0.7,
      morph = 0.1,
      pin = 1600,
      filter = synth.LOWPASS,
      cutoff = 0.75,
      resonance = 0.1,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.AHD, dest = synth.LEVEL, amount = 1, attack = 4, hold = 200, decay = 1900 },
        { shape = synth.AHD, dest = synth.CUTOFF, amount = -0.3, attack = 1500, hold = synth.FOREVER, decay = 0 },
        { lfo = synth.LFO_SINE, rate = 9, dest = synth.LEVEL, amount = 0.3 },
      },
    },
    {
      model = synth.BASS_DRUM,
      harmonics = 0.9,
      timbre = 0.5,
      morph = 0.75,
      pin = 42,
      amp = 0.45,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 0, decay = 0, sustain = 1, release = 1000, model_gate = 1000 },
      },
    },
  },
}
