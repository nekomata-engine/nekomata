-- Instrument file written by the nekomata instrument editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  freq = 220,
  volume = 0.9,
  reverb = 0.4,
  parts = {
    {
      model = synth.STRING_MACHINE,
      harmonics = 0,
      timbre = 0.3,
      morph = 0.2,
      transpose = -12,
      amp = 1,
      aux = 0,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 350, decay = 300, sustain = 0.85, release = 800 },
      },
    },
    {
      model = synth.FORMANT,
      harmonics = 0.5,
      timbre = 0.45,
      morph = 0.5,
      detune = 6,
      amp = 0.7,
      aux = 1,
      mods = {
        { shape = synth.ADSR, dest = synth.LEVEL, amount = 1, attack = 500, decay = 300, sustain = 0.85, release = 800 },
        { lfo = synth.LFO_SINE, rate = 0.2, dest = synth.TIMBRE, amount = 0.12 },
      },
    },
  },
}
