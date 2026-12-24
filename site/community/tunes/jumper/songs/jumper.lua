return {
  bpm = 167,
  instruments = {
    bass = require("instruments.bass"),
    pad = require("instruments.pad"),
  },
  phrases = {
    bass = { instrument = "bass", steps_per_beat = 2, steps = "A2, -, A2, -, A2, C3, D3, -, A2, -, A2, -, C3, D3, E3, -, E2, -, E2, -, E3, D3, C3, -, E2, -, E2, -, D3, C3, B2, -" },
    pad1 = { instrument = "pad", steps_per_beat = 2, steps = "A3, &, &, &, &, &, &, &, &, &, &, &, &, &, &, &, E3, &, &, &, &, &, &, &, &, &, &, &, &, &, &, &" },
    pad2 = { instrument = "pad", steps_per_beat = 2, steps = "C4, &, &, &, &, &, &, &, &, &, &, &, &, &, &, &, G3, &, &, &, &, &, &, &, &, &, &, &, &, &, &, &" },
    pad3 = { instrument = "pad", steps_per_beat = 2, steps = "E4, &, &, &, &, &, &, &, &, &, &, &, &, &, &, &, D4, &, &, &, &, &, &, &, &, &, &, &, &, &, &, &" },
  },
  chains = {
    bass = { "bass" },
    pad1 = { "pad1" },
    pad2 = { "pad2" },
    pad3 = { "pad3" },
  },
  rows = {
    { "bass", "pad1", "pad2", "pad3", loop_back = true },
  },
}
