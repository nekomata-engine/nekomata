// The examples the site offers to play, in the order the Examples page shows
// them. An example of the release that isn't listed still gets a page, under
// "More"; SKIP names the ones that make no sense in a browser.

export const EXAMPLE_GROUPS = [
  {
    title: "Small games",
    examples: {
      snake: ["Snake", "Snake in one short file, with a fixed tick."],
      notetris: ["Notetris", "A falling blocks game with hold, ghost piece, music and a shader."],
      jumper: ["Jumper", "A small platformer. All the sounds use the synth."],
      waypoint: ["Waypoint", "Click to add waypoints and a unit walks to them."],
      util: ["Shooter", "A small shooter that uses the util functions."],
    },
  },
  {
    title: "Drawing",
    examples: {
      hello_nekomata: ["Hello, Nekomata", "The hello world example."],
      shapes: ["Shapes", "All the gfx shape functions."],
      spr: ["Sprites", "Drawing sprites with flip, tint, rotation and scale."],
      text: ["Text", "Text with scale, rotation and spacing."],
      images: ["Images", "Drawing image files of any size."],
      scrolling: ["Scrolling", "A camera in a world bigger than the screen."],
      animation: ["Animation", "A cat animated from an animation file."],
      palette_swap: ["Palette swap", "The same sprites with a different palette."],
      custom_font: ["Custom font", "Using your own font, with different scripts."],
      custom_sprite_size: ["Sprite size", "Using 32x32 sprites."],
      effect: ["Effects", "Hitstop, shake, flash and slow-mo."],
      shader: ["Shader", "Post-processing shaders."],
      playdate: ["One-bit screen", "A Playdate-like screen made with a shader."],
      spinning_tri: ["Spinning triangle", "Rotating a triangle by moving its points."],
      px: ["Reading pixels", "Reading colors from the screen and the sprite sheet."],
      cube: ["Cube", "A textured 3D cube, drawn with a triangle batch."],
      demoscene: ["Demoscene", "A spinning cube with a two-tailed cat, over a starfield, drawn with a triangle batch."],
      stress_test: ["Stress test", "Finds how much a game can do at 60 fps, scene by scene."],
      catmark: ["Catmark", "A benchmark: add cats until it slows down."],
    },
  },
  {
    title: "Sound",
    examples: {
      band: ["Band", "Two songs made with song and instrument files."],
      presets: ["Presets", "All the factory instruments, and songs in different genres."],
      sections: ["Sections", "Changing the section of a song during the game."],
      sound: ["Sound effects", "Playing sound effects with different pitch and volume."],
      glide: ["Glide", "Sliding from one note to another."],
      music: ["Music", "Playing, looping and fading music files."],
    },
  },
  {
    title: "Input",
    examples: {
      input: ["Actions", "Moving with the keyboard or a gamepad."],
      input_test: ["Input test", "Shows all the actions, sticks and triggers."],
      mouse: ["Mouse", "Position, buttons and wheel."],
      mouse_ui: ["Mouse UI", "Buttons, color swatches, a menu and a draggable box."],
      mouse_physics: ["Mouse physics", "Drag the boxes and they push each other."],
      versus: ["Versus", "Two players on one machine, each with a gamepad or the keyboard."],
      touch: ["Touch", "Touch points and on-screen buttons."],
      keyboard: ["Keyboard", "Shows the keys you are pressing."],
    },
  },
  {
    title: "Structure and data",
    examples: {
      multifile: ["Several files", "Splitting a game in several files with require."],
      scene_switching: ["Scenes", "Switching between menu, game and credits."],
      state_machine: ["State machine", "A player with a state machine."],
      save: ["Saves", "Saving and loading data."],
      menu_item: ["Menu items", "Adding items to the pause menu."],
      custom_menu: ["Custom pause menu", "Replacing the built-in pause menu."],
      dialog: ["Dialog", "A typewriter text box."],
      level_from_json: ["Level from JSON", "Loading tile maps from JSON files."],
      level_from_csv: ["Level from CSV", "Loading a simple level from a CSV file."],
      to_json: ["To JSON", "Converting a Lua table to JSON."],
      localization: ["Localization", "Changing the language while the game runs."],
      operators: ["Operators", "Compound assignment operators, like +=."],
      rng: ["Randomness", "Random numbers with and without a seed."],
      debug: ["Debug overlay", "Showing values on screen while you play."],
      pico8: ["Pico-8 shim", "Using Pico-8 function names like cls, spr and btn."],
    },
  },
];

export const SKIP = ["luajit", "resolution", "diagnostics", "pixel_perfect", "sprites", "echo"];
