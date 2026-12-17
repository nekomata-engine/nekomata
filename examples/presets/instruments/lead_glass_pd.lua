-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 523.25,
  volume = 0.4,
  parts = {
    {
      model = synth.PHASE_DISTORTION,
      harmonics = 0.3,
      timbre = 0.35,
      morph = 0.5,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 30, decay = 400, sustain = 0.6, release = 700 },
        { lfo = synth.LFO_TRIANGLE, rate = 0.4, dest = synth.TIMBRE, amount = 0.1 },
      },
    },
    {
      model = synth.PHASE_DISTORTION,
      harmonics = 0.3,
      timbre = 0.3,
      morph = 0.5,
      detune = 9,
      delay = 30,
      amp = 0.5,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 150, decay = 400, sustain = 0.6, release = 900 },
      },
    },
  },
}
