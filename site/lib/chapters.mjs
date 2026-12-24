// How the manual's sections are grouped into the site's chapters. `take`
// names `##` and `###` headings of NEKOMATA_MANUAL.md, in reading order.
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
        blurb: "Install, make a project, see it move.",
        take: ["Install", "Hello, Nekomata", "Updating Nekomata", "Goals and non-goals", "Feedback and Issues"],
        games: ["hello_nekomata"],
      },
      {
        slug: "project-layout",
        title: "Project layout",
        blurb: "What goes in which file and folder.",
        take: ["Project Layout"],
        games: ["multifile"],
      },
      {
        slug: "game-loop",
        title: "The game loop",
        blurb: "The four callbacks, and every _config field.",
        take: ["Callbacks", "Lua API", "Compound assignment operators", "Indexing", "Randomness"],
        visual: "loop",
        games: ["operators", "rng"],
      },
      {
        slug: "live-reload",
        title: "Live reload",
        blurb: "Write code that survives being swapped mid-game.",
        take: ["Writing Reload-Friendly Scripts", "Reset"],
        games: ["scene_switching"],
      },
      {
        slug: "coding-agents",
        title: "Coding agents",
        blurb: "Have an agent coach you, or write the code.",
        take: ["Working with Coding Agents"],
      },
      {
        slug: "from-pico-8",
        title: "Coming from Pico-8",
        blurb: "What's the same, what moved, and a shim.",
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
        games: ["shapes", "spr", "text", "images", "scrolling", "palette_swap"],
      },
      {
        slug: "animation",
        title: "Animation",
        blurb: "Timelines of sprites, played by name.",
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
        blurb: "Post-process the whole screen with GLSL.",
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
        blurb: "One set of actions for keys, pads, sticks and mouse.",
        take: ["`input`"],
        visual: "controls",
        games: ["input", "mouse", "mouse_physics", "touch"],
      },
      {
        slug: "util",
        title: "Helpers",
        blurb: "Maths, vectors, overlap tests and timers.",
        take: ["`util`"],
        games: ["util", "catmark", "waypoint", "state_machine"],
      },
      {
        slug: "saves-and-menu",
        title: "Saves and menu",
        blurb: "Save data, menu items and the running platform.",
        take: ["`neko`"],
        games: ["save", "menu_item"],
      },
      {
        slug: "game-data",
        title: "Game data",
        blurb: "Read levels and dialog from JSON and text.",
        take: ["Loading game data: JSON and text", "Encoding a Lua table as JSON"],
        games: ["level_from_json", "level_from_csv", "localization"],
      },
    ],
  },
  {
    title: "Sound",
    chapters: [
      {
        slug: "synth",
        title: "Synth",
        blurb: "Every model and factory sound, ready to hear.",
        take: ["`synth`"],
        visual: "presets",
        games: ["presets", "glide"],
      },
      {
        slug: "songs",
        title: "Songs",
        blurb: "Phrases in chains on up to eight tracks.",
        take: ["`song`"],
        games: ["band", "sections"],
      },
      {
        slug: "sound-files",
        title: "Sound files",
        blurb: "Play .wav effects and streamed music.",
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
        blurb: "Edit instruments, songs and animations by hand.",
        take: ["Tools"],
      },
      {
        slug: "debugging",
        title: "Debugging and shortcuts",
        blurb: "Read errors, watch values, record a GIF.",
        take: ["Debugging", "Shortcuts"],
        games: ["debug"],
      },
      {
        slug: "export",
        title: "Export",
        blurb: "One command, six platforms.",
        take: ["Export"],
        visual: "targets",
      },
      {
        slug: "credits-and-license",
        title: "Credits and license",
        blurb: "Sell what you make. What to ship with it.",
        take: ["License", "Credits", "Reference and Inspiration", "Developing"],
      },
    ],
  },
];

// The front page and the Examples page cover the first two; the cheatsheet
// has a page of its own.
export const LEFT_OUT = ["Features", "Examples", "Cheatsheet"];
