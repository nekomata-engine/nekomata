// What the site adds to the manual's chapters, and how the chapters are made
// from a release whose manual is one file.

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

// The rest of this file is for a manual that is one file. It can go once the
// latest release has the chapters.
//
// GROUPS is how the manual's sections are grouped into chapters. `take` names
// `##` and `###` headings of NEKOMATA_MANUAL.md, in reading order.
//
// Nothing here has to change when the manual does. A `###` section no
// chapter takes follows its `##` parent, a `##` section no chapter takes gets
// a chapter of its own under "More", and a name the release's manual doesn't
// have is skipped. So the list may name sections that aren't released yet.
//
// `games` are the examples a chapter offers to play; `visual` names a picture
// in visuals.mjs that opens it; `blurb` is its line in the contents.

export const GROUPS = [
  {
    title: "Start",
    chapters: [
      {
        slug: "getting-started",
        title: "Getting started",
        blurb: "How to install it and create a project.",
        take: ["Install", "Hello, Nekomata", "Updating Nekomata", "Goals and non-goals", "Feedback and Issues"],
        games: ["hello_nekomata"],
      },
      {
        slug: "project-layout",
        title: "Project layout",
        blurb: "The files and folders of a project.",
        take: ["Project Layout"],
        games: ["multifile"],
      },
      {
        slug: "game-loop",
        title: "The game loop",
        blurb: "The four callbacks and the _config fields.",
        take: ["Callbacks", "Lua API", "Compound assignment operators", "Indexing", "Randomness"],
        visual: "loop",
        games: ["operators", "rng"],
      },
      {
        slug: "live-reload",
        title: "Live reload",
        blurb: "How to write scripts that reload without breaking.",
        take: ["Writing Reload-Friendly Scripts", "Reset"],
        games: ["scene_switching"],
      },
      {
        slug: "coding-agents",
        title: "Coding agents",
        blurb: "Using coding agents as a coach or to write code.",
        take: ["Working with Coding Agents"],
      },
      {
        slug: "from-pico-8",
        title: "Coming from Pico-8",
        blurb: "Differences from Pico-8, and a shim for its API.",
        take: ["Coming from Pico-8?"],
        games: ["pico8"],
      },
    ],
  },
  {
    title: "Draw",
    chapters: [
      {
        slug: "graphics",
        title: "Graphics",
        blurb: "Shapes, sprites, text, camera, palettes and fonts.",
        take: ["`gfx`"],
        visual: "palette",
        games: ["shapes", "spr", "text", "images", "scrolling", "palette_swap", "cube"],
      },
      {
        slug: "animation",
        title: "Animation",
        blurb: "Playing sprite animations from files.",
        take: ["`anim`"],
        games: ["animation"],
      },
      {
        slug: "effects",
        title: "Effects",
        blurb: "Hitstop, screen shake, flash and slow-mo.",
        take: ["Effects: hitstop, screen shake, flash, slow-mo"],
        games: ["effect"],
      },
      {
        slug: "shaders",
        title: "Shaders",
        blurb: "Post-processing with GLSL.",
        take: ["Shaders (advanced)"],
        games: ["shader", "playdate"],
      },
    ],
  },
  {
    title: "Play",
    chapters: [
      {
        slug: "input",
        title: "Input",
        blurb: "Keyboard, gamepad, mouse and touch.",
        take: ["`input`"],
        visual: "controls",
        games: ["input", "mouse", "mouse_physics", "touch"],
      },
      {
        slug: "util",
        title: "Helpers",
        blurb: "Math, vectors, collisions and timers.",
        take: ["`util`"],
        games: ["util", "catmark", "waypoint", "state_machine"],
      },
      {
        slug: "saves-and-menu",
        title: "Saves and menu",
        blurb: "Save data, custom menu items and platform info.",
        take: ["`neko`"],
        games: ["save", "menu_item"],
      },
      {
        slug: "game-data",
        title: "Game data",
        blurb: "Loading levels and dialogs from JSON and text files.",
        take: ["Loading game data: JSON and text", "Encoding a Lua table as JSON"],
        games: ["level_from_json", "level_from_csv", "localization"],
      },
      {
        slug: "connections",
        title: "Connections",
        blurb: "Talking to a server over WebSocket.",
        take: ["`net`"],
      },
    ],
  },
  {
    title: "Sound",
    chapters: [
      {
        slug: "synth",
        title: "Synth",
        blurb: "The synth models and the factory sounds.",
        take: ["`synth`"],
        visual: "presets",
        games: ["presets", "glide"],
      },
      {
        slug: "songs",
        title: "Songs",
        blurb: "Writing songs with phrases and chains.",
        take: ["`song`"],
        games: ["band", "sections"],
      },
      {
        slug: "sound-files",
        title: "Sound files",
        blurb: "Playing .wav effects and music files.",
        take: ["`sfx`", "`music`"],
        games: ["sound", "music"],
      },
    ],
  },
  {
    title: "Make and ship",
    chapters: [
      {
        slug: "tools",
        title: "Tools window",
        blurb: "The instrument, song and animation editors.",
        take: ["Tools"],
      },
      {
        slug: "debugging",
        title: "Debugging and shortcuts",
        blurb: "Errors, debug output, GIF recording and shortcuts.",
        take: ["Debugging", "Shortcuts"],
        games: ["debug"],
      },
      {
        slug: "export",
        title: "Export",
        blurb: "Exporting to desktop, web and Android.",
        take: ["Export"],
        visual: "targets",
      },
      {
        slug: "credits-and-license",
        title: "Credits and license",
        blurb: "You can sell your games. What to include with them.",
        take: ["License", "Credits", "Reference and Inspiration", "Developing"],
      },
    ],
  },
];

// The front page and the Examples page cover the first two; the cheatsheet
// has a page of its own.
export const LEFT_OUT = ["Features", "Examples", "Cheatsheet"];
