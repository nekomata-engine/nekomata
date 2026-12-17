-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 190,
  volume = 1,
  parts = {
    {
      model = synth.SNARE,
      harmonics = 0.7,
      timbre = 0.5,
      morph = 0.45,
      pin = 190,
      amp = 1.4,
      aux = 0.4,
    },
    {
      model = synth.SNARE,
      harmonics = 0.7,
      timbre = 0.5,
      morph = 0.65,
      pin = 190,
      delay = 25,
      filter = synth.LOWPASS,
      cutoff = 0.65,
      resonance = 0,
      amp = 0.42,
      aux = 0.4,
    },
  },
}
