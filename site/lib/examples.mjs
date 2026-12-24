// The examples the site offers to play, in the order the Examples page shows
// them. An example of the release that isn't listed still gets a page, under
// "More"; SKIP names the ones that make no sense in a browser.

export const EXAMPLE_GROUPS = [
  {
    title: "Small games",
    examples: {
      snake: ["Snake", "The classic, on a fixed tick, in one short file."],
      notetris: ["Notetris", "Falling blocks with hold, ghost piece, music and a shader."],
      jumper: ["Jumper", "A tiny platformer whose every sound is synthesized."],
      waypoint: ["Waypoint", "Click to queue places for a unit to walk to."],
      util: ["Shooter", "A small scene that uses every helper in util."],
    },
  },
  {
    title: "Drawing",
    examples: {
      hello_nekomata: ["Hello, Nekomata", "Two cats, some text and a bounce."],
      shapes: ["Shapes", "Every shape gfx can draw."],
      spr: ["Sprites", "Drawing from the sprite sheet: flip, tint, rotate, scale."],
      text: ["Text", "Scale, rotate and space out text."],
      images: ["Images", "Pictures of any size, drawn by name."],
      scrolling: ["Scrolling", "A world bigger than the screen, and a camera."],
      animation: ["Animation", "A cat played from an animation file."],
      palette_swap: ["Palette swap", "The same art in another palette."],
      custom_font: ["Custom font", "Bake a font and draw many scripts."],
      custom_sprite_size: ["Sprite size", "A 32-pixel sprite grid."],
      effect: ["Effects", "Hitstop, shake, flash and slow-mo on four buttons."],
      shader: ["Shader", "Post-process the whole screen."],
      playdate: ["One-bit screen", "Low resolution and a two-tone shader."],
      spinning_tri: ["Spinning triangle", "Rotate the points yourself."],
      px: ["Reading pixels", "Read colors back from screen and sheet."],
      demoscene: ["Demoscene", "A wireframe cube in a starfield."],
      catmark: ["Catmark", "How many cats before it slows down?"],
    },
  },
  {
    title: "Sound",
    examples: {
      band: ["Band", "Two songs built from song and instrument files."],
      presets: ["Presets", "Every factory instrument, and a song per genre."],
      sections: ["Sections", "Jump between parts of a song as the game changes."],
      sound: ["Sound effects", "Jumps and explosions, stacked and pitched."],
      glide: ["Glide", "Notes that slide into each other."],
      music: ["Music", "Streamed tracks: play, loop and fade."],
    },
  },
  {
    title: "Input",
    examples: {
      input: ["Actions", "Move and act with keys or a pad."],
      input_test: ["Input test", "Every action, stick and trigger, live."],
      mouse: ["Mouse", "Position, buttons and wheel."],
      mouse_ui: ["Mouse UI", "Buttons, swatches, a menu and a draggable box."],
      mouse_physics: ["Mouse physics", "Drag boxes that push each other."],
      touch: ["Touch", "Touch points and on-screen buttons."],
      keyboard: ["Keyboard", "Each key lights up while it's held."],
    },
  },
  {
    title: "Structure and data",
    examples: {
      multifile: ["Several files", "Split a game up with require."],
      scene_switching: ["Scenes", "Menu, gameplay and credits as tables."],
      state_machine: ["State machine", "A player with states that change each other."],
      save: ["Saves", "Data that lasts between runs."],
      menu_item: ["Menu items", "Your own rows in the pause menu."],
      custom_menu: ["Custom pause menu", "Replace the built-in menu."],
      dialog: ["Dialog", "A typewriter text box."],
      level_from_json: ["Level from JSON", "Load tile grids from data files."],
      level_from_csv: ["Level from CSV", "Parse a simple grid in a few lines."],
      to_json: ["To JSON", "Print a Lua table as JSON."],
      localization: ["Localization", "Swap languages while running."],
      operators: ["Operators", "The += family."],
      rng: ["Randomness", "Seeded and unseeded sequences."],
      debug: ["Debug overlay", "Watch values while you play."],
      pico8: ["Pico-8 shim", "cls, spr and btn, the way you know them."],
    },
  },
];

export const SKIP = ["luajit", "resolution", "diagnostics", "pixel_perfect", "sprites"];
