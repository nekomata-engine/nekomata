// What the site adds to the manual's chapters.

/**
 * The examples a chapter offers to play (`games`) and the picture that opens
 * it (`visual`, a name in visuals.mjs), by the chapter's file name in manual/.
 * Its place, title and description are in the manual's contents page.
 */
export const EXTRAS = {
  "getting-started": { games: ["hello_nekomata"] },
  "project-layout": { games: ["multifile"] },
  "game-loop": { visual: "loop", games: ["operators", "rng"] },
  "live-reload": { games: ["scene_switching"] },
  "from-pico-8": { games: ["pico8"] },
  graphics: { visual: "palette", games: ["shapes", "spr", "text", "images", "scrolling"] },
  palettes: { games: ["palette_swap"] },
  "3d": { games: ["cube"] },
  animation: { games: ["animation"] },
  effects: { games: ["effect"] },
  shaders: { games: ["shader", "playdate"] },
  synth: { visual: "presets", games: ["presets", "glide"] },
  samples: { games: ["sound"] },
  songs: { games: ["band", "sections"] },
  "sound-files": { games: ["music"] },
  input: { visual: "controls", games: ["input"] },
  "mouse-touch-keyboard": { games: ["mouse", "mouse_physics", "touch"] },
  util: { games: ["util", "catmark", "waypoint", "state_machine"] },
  "saves-and-menu": { games: ["save", "menu_item"] },
  "game-data": { games: ["level_from_json", "level_from_csv", "localization"] },
  debugging: { games: ["debug"] },
  export: { visual: "targets" },
};
