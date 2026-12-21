-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 220,
  volume = 0.7,
  reverb = 0.4,
  parts = {
    {
      model = synth.FORMANT,
      harmonics = 0.6,
      timbre = 0.45,
      morph = 0.5,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 400, decay = 300, sustain = 0.85, release = 900 },
        { lfo = synth.LFO_SINE, rate = 0.2, dest = synth.TIMBRE, amount = 0.15 },
      },
    },
    {
      model = synth.SPEECH,
      harmonics = 0.2,
      timbre = 0.5,
      morph = 0.4,
      detune = -9,
      amp = 0.7,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 600, decay = 300, sustain = 0.85, release = 900 },
      },
    },
  },
}
