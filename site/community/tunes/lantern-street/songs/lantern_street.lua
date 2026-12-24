return {
  bpm = 84,
  instruments = {
    bell = require("instruments.bell"),
    bass = require("instruments.bass"),
    pad = require("instruments.pad"),
    hat = require("instruments.hat"),
  },
  phrases = {
    bell_a = { instrument = "bell", steps = "A4, -, C5, E5, -, D5, -, C5, A4, -, G4, A4, -, -, E4, -" },
    bell_b = { instrument = "bell", steps = "F4, -, A4, C5, -, B4, -, A4, G4, -, B4, D5, -, C5, B4, -" },
    bell_c = { instrument = "bell", steps = "E5, -, D5, C5, -, A4, -, C5, D5, -, -, E5, -, -, -, -" },
    bass_a = { instrument = "bass", steps_per_beat = 2, steps = "A2, -, -, E2, A2, -, G2, -" },
    bass_b = { instrument = "bass", steps_per_beat = 2, steps = "F2, -, -, C3, G2, -, B2, -" },
    pad_a = { instrument = "pad", steps_per_beat = 1, steps = "E4, &, C4, &" },
    pad_b = { instrument = "pad", steps_per_beat = 1, steps = "A3, &, B3, &" },
    hat = { instrument = "hat", steps = "-, -, C6, -, -, -, C6, C6, -, -, C6, -, -, C6, C6, -" },
  },
  chains = {
    bell = { "bell_a", "bell_b", "bell_a", "bell_c" },
    bass = { "bass_a", "bass_b" },
    pad = { "pad_a", "pad_b" },
    hat = { "hat" },
  },
  rows = {
    { "bell", "bass", "pad", "hat" },
  },
}
