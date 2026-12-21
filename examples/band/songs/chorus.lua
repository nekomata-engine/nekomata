-- Song file written by the nekomata song editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  bpm = 112,
  instruments = {
    bass = require("instruments.bass"),
    lead = require("instruments.lead"),
    pad = require("instruments.pad"),
    kick = require("instruments.kick"),
    hat = require("instruments.hat"),
  },
  phrases = {
    bass = {
      steps_per_beat = 4,
      instrument = "bass",
      steps = {
        "F2", "-", "F2", "-",
        "F2", "-", "F2", "-",
        "C3", "-", "C3", "-",
        "C3", "-", "C3", "-",
        "G2", "-", "G2", "-",
        "G2", "-", "G2", "-",
        "A2", "-", "A2", "-",
        "A2", "-", "E2", "-",
      },
    },
    lead = {
      steps_per_beat = 4,
      instrument = "lead",
      steps = {
        { note = "C5", volume = 0.5 }, "&", { note = "A4", volume = 0.5 }, "-",
        { note = "C5", volume = 0.5 }, "&", { note = "D5", volume = 0.5 }, "-",
        { note = "E5", volume = 0.5 }, "&", "&", "&",
        { note = "D5", volume = 0.5 }, "-", { note = "C5", volume = 0.5 }, "-",
        { note = "B4", volume = 0.5 }, "&", { note = "G4", volume = 0.5 }, "-",
        { note = "B4", volume = 0.5 }, "&", { note = "C5", volume = 0.5 }, "-",
        { note = "D5", volume = 0.5 }, "&", { note = "E5", volume = 0.5, cmd = "PSL05" }, "&",
        { note = "&", volume = 1 }, "&", { note = "&", volume = 0.25 }, "-",
      },
    },
    pad = {
      steps_per_beat = 4,
      instrument = "pad",
      steps = {
        "F3", "&", "&", "&",
        "&", "&", "&", "&",
        "C4", "&", "&", "&",
        "&", "&", "&", "&",
        "G3", "&", "&", "&",
        "&", "&", "&", "&",
        "A3", "&", "&", "&",
        "&", "&", "&", "-",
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
    pad = { "pad" },
    kick = { "kick" },
    hat = { "hat" },
  },
  rows = {
    { "bass", "lead", "pad", "kick", "hat", loop_back = true },
  },
}
