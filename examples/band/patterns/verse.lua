-- Pattern file written by the nekomata pattern editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  tracks = {
    bass = {
      "A2", "-", "A2", "-",
      "A2", "-", "G2", "-",
      "F2", "-", "F2", "-",
      "F2", "-", "G2", "-",
      "A2", "-", "A2", "-",
      "A2", "-", "C3", "-",
      "D3", "-", "D3", "-",
      "E3", "-", "E3", "-",
    },
    lead = {
      "A4", "&", "-", "C5",
      "E5", "&", "D5", "-",
      "C5", "-", "A4", "&",
      { note = "&", volume = 0.4 }, "-", "G4", "-",
      "A4", "&", "-", "C5",
      "E5", "&", { note = "G5", slide = true }, "&",
      "E5", "D5", "C5", "D5",
      "E5", { note = "&", volume = 0.6 }, { note = "&", volume = 0.2 }, "-",
    },
    kick = {
      "C2", "-", "-", "-",
      "-", "-", "-", "-",
      "C2", "-", "-", "-",
      "-", "-", "C2", "-",
      "C2", "-", "-", "-",
      "-", "-", "-", "-",
      "C2", "-", "-", "-",
      "-", "-", "C2", "C2",
    },
    hat = {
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
  opts = {
    bpm = 112,
    steps_per_beat = 4,
    loop = true,
    patches = {
      bass = require("patches.bass"),
      lead = require("patches.lead"),
      kick = require("patches.kick"),
      hat = require("patches.hat"),
    },
  },
}
