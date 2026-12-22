-- Song file written by the nekomata song editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  bpm = 112,
  instruments = {
    bass = require("instruments.bass"),
    lead = require("instruments.lead"),
    kick = require("instruments.kick"),
    hat = require("instruments.hat"),
  },
  phrases = {
    bass = {
      steps_per_beat = 4,
      instrument = "bass",
      steps = {
        "A2", "-", "A2", "-",
        "A2", "-", "G2", "-",
        "F2", "-", "F2", "-",
        "F2", "-", "G2", "-",
        "A2", "-", "A2", "-",
        "A2", "-", "C3", "-",
        "D3", "-", "D3", "-",
        "E3", "-", "E3", "-",
      },
    },
    lead = {
      steps_per_beat = 4,
      instrument = "lead",
      steps = {
        { note = "A4", volume = 0.5 }, "&", "-", { note = "C5", volume = 0.5 },
        { note = "E5", volume = 0.5 }, "&", { note = "D5", volume = 0.5 }, "-",
        { note = "C5", volume = 0.5 }, "-", { note = "A4", volume = 0.5 }, "&",
        { note = "&", volume = 0.67 }, "-", { note = "G4", volume = 0.5 }, "-",
        { note = "A4", volume = 0.5 }, "&", "-", { note = "C5", volume = 0.5 },
        { note = "E5", volume = 0.5 }, "&", { note = "G5", volume = 0.5, cmd = "PSL05" }, "&",
        { note = "E5", volume = 0.5 }, { note = "D5", volume = 0.5 }, { note = "C5", volume = 0.5 }, { note = "D5", volume = 0.5 },
        { note = "E5", volume = 0.5 }, { note = "&", volume = 1 }, { note = "&", volume = 0.33 }, "-",
      },
    },
    kick = {
      steps_per_beat = 4,
      instrument = "kick",
      steps = {
        "C2", "-", "-", "-",
        "-", "-", "-", "-",
        "C2", "-", "-", "-",
        "-", "-", "C2", "-",
        "C2", "-", "-", "-",
        "-", "-", "-", "-",
        "C2", "-", "-", "-",
        "-", "-", "C2", "C2",
      },
    },
    hat = {
      steps_per_beat = 4,
      instrument = "hat",
      steps = {
        "-", "-", "C6", "-",
        "C6", "-", "C6", "-",
        "-", "-", "C6", "-",
        "C6", "-", "C6", "-",
        "-", "-", "C6", "-",
        "C6", "-", "C6", "-",
        "-", "-", "C6", "-",
        "C6", "-", "C6", "C6",
      },
    },
  },
  chains = {
    bass = { "bass" },
    lead = { "lead" },
    kick = { "kick" },
    hat = { "hat" },
  },
  rows = {
    { "bass", "lead", "kick", "hat", loop_back = true },
  },
}
