# Glossary

Canonical domain language for nekomata. Definitions only — no implementation
details, no specs.

## Session

- **Session** — one running instance of a game: the frame loop that
  drives the **lifecycle callbacks**, polls input, and presents the
  **render target**.
- **Game** — a **project** running in a **session**, or under a
  **check**: its Lua state, the **lifecycle callbacks** bound from it, the
  settings `_config` gave it, and its last script error. Built once when
  the session starts, replaced by a fresh one on **reset**, and changed in
  place by **live reload**. A session runs exactly one game at a time.
- **Check** — running a **game** without a window for a fixed number of
  frames, with no player input and nothing drawn, to catch its script
  errors (`nekomata check`).
- **Lifecycle callbacks** — the four global functions a game defines and
  the engine calls: `_config` (project settings, once), `_init` (start
  and every **reset**), `_update` (game logic, per frame), and `_draw`
  (rendering, per frame).
- **Dev mode** — a **session** in which **live reload** is active.
  Shipped games run without it.
- **Live reload** — re-applying edited **project** files to a running
  **session** in **dev mode** while keeping game state. Playing
  **songs** stop; sounding **voices** keep playing, since the game
  still holds their **voice ids** and can stop them. Distinct from
  **reset**.
  _Avoid_: hot reload, hot restart.
- **Reset** — wiping all game state without restarting the **session**:
  the game's Lua state is rebuilt from scratch (globals and loaded
  modules included), registered **menu items** and active **effects** are
  cleared, every sounding **voice** and playing **song** stops (no
  voice id survives to stop them later), and `_init` runs again. The
  settings `_config` gave at startup stay: a reset names each `_config`
  field that changed, which applies on restart.
- **Module** — a **project** Lua file other than the main script, loaded
  with `require`. Holds no mutable game state (that lives in `State`). A
  module that returns a table keeps returning the same table across
  **live reloads**, with its contents replaced by the edited version.
- **Frame cap** — the most frames per second a **session** runs, set by
  the **project** and the same on every **platform**: 60 unless the
  project chooses another. Never uncapped.
- **Focus pause** — the **session** not calling `_update` while the game
  window is unfocused; drawing continues and no overlay appears. On by
  default; a **project** can opt out. Distinct from the **pause menu**.
- **Background pause** — on Android, the game and all its audio stopping
  while the app is off screen, and resuming when it returns. Unlike the
  **focus pause**, it silences audio and a game can't opt out. Distinct
  from the **pause menu**.
- **Timer** — a game-owned countdown that runs once for a duration and
  reports the one update where it runs out; it starts over only when the
  game resets it. It lives in the game's state and advances with the
  game's own time.
  _Avoid_: alarm, delay, callback timer.
- **Cooldown** — a game-owned countdown that gates something that
  repeats (an action, or a hit landing): ready until the game resets it, then ready again once its duration has
  passed. Lives in the game's state like a **timer**.
- **Stepper** — a game-owned count of the fixed steps a game owes: it
  turns the game's own time in each update into a whole number of steps
  at a set rate and carries the rest. Lives in the game's state like a
  **timer**. One of its steps is one frame of the game's own rules, not
  the **step** of a **phrase**.
  _Avoid_: fixed update, tick, accumulator.
- **State machine** — a named set of **states** shared by every object
  that runs it. Each object keeps only the name of the state it is in,
  and is in exactly one state of a machine at a time; one object can run
  several machines at once, one per concern (movement, health).
  _Avoid_: FSM, scene manager, gamestate.
- **State** (of a **state machine**) — one named behaviour of a **state
  machine**: what happens as an object enters it, runs in it, is drawn
  in it, and leaves it. Never the game's `State` table, which holds all
  game data; say "machine state" where the two could be confused.

## Graphics

- **Game resolution** — the fixed logical size of the game's canvas,
  320×180 unless the **project** overrides it.
- **Interface scale** — the whole number of times larger the engine draws
  its own interface (the **pause menu**, the debug overlay) in a game of a
  high **game resolution**, so that it stays as readable as at 320×180.
  1 up to 640 pixels a side.
  _Avoid_: UI zoom.
- **Render target** — the off-screen canvas, sized to the **game
  resolution**, that all game drawing lands on before being scaled to
  the window.
- **Game-space pixel** — one pixel of the **render target**; the unit of
  every drawing and mouse coordinate the game sees, regardless of window
  size.
  _Avoid_: screen pixel (that is a window pixel).
- **Camera** — the whole-pixel world position drawn at the **render
  target**'s top-left; every drawing coordinate is offset by it. Set
  per frame (it starts each frame at the origin), position only (no
  zoom or rotation). Clearing, reading back pixels, and mouse and
  **touch point** coordinates stay in unshifted **game-space pixels**,
  and **screen shake** stacks on top of it without moving any
  coordinate.
  _Avoid_: viewport, scroll, view.
- **Camera follow** — a game-owned value that moves a position toward a
  target through a deadzone, with optional smoothing, kept inside level
  bounds; its position is what the game hands to the **Camera**. It
  lives in the game's state and advances with the game's own time.
  _Avoid_: camera controller, follow cam.
- **Pixel-perfect scaling** — presenting the **render target** at integer
  multiples only, so every **game-space pixel** maps to an equal square
  of window pixels, with **letterbox** bars filling the rest. A game
  larger than the window is shrunk to fit it, at any scale.
- **Aspect-fit scaling** — the default presentation: the **render
  target** fills the window at any scale that preserves its aspect
  ratio.
- **Letterbox** — the bars around the scaled **render target** where the
  window has no game content.
- **Palette** — the ordered list of colors a game draws with: the
  **source palette** with its **palette edits** applied. Sprites and
  **images** follow it: a pixel painted in a **source slot**'s color
  draws in that slot's color now.
- **Source palette** — `palette.png`, or Pico-8's 16 colors without one:
  the colors the **source image** and **images** are painted in. Only
  external tools change it; the engine never writes it.
- **Source slot** — a slot of the **source palette**. A source pixel
  belongs to the source slot whose color it matches exactly.
- **Palette edits** — the **palette editor**'s changes on top of the
  **source palette**: which **source slots** the **palette** keeps, in
  what order, each one's color, and slots added with no source pixels.
  Without any, the palette is the source palette.
  _Avoid_: palette override, palette patch.
- **Off-palette pixel** — a source pixel whose color matches no kept
  **source slot**. It draws as painted and follows no recolor.
- **Palette slot** — a 1-based index into the **palette**; slot `0` is
  always true white. A slot's color is always opaque: translucency is
  the **alpha** of a draw call, never of a slot.
- **Lightness** — how bright a color looks to the eye, from 0 (black)
  to 100 (white). Two colors of one lightness look equally bright
  whatever their hue; HSV's value doesn't promise that.
  _Avoid_: luminance, brightness, value (that is HSV's V).
- **Color ramp** — a run of neighboring **palette slots** whose colors
  step evenly from the first to the last.
  _Avoid_: gradient; "ramp" alone where a sound's could be meant.
- **Sprite sheet** — the **project**'s **source image** with its
  **palette edits** and then its **cell edits** applied, cut into a grid of equal square cells, each addressed
  by a 1-based **sprite index**. There is only ever one.
  _Avoid_: "multiple sprite sheets" (those are **images**), tile (for
  a cell), tileset.
- **Source image** — `sprites.png`, the pixels of the **sprite sheet**
  before any **cell edit**. Only external tools paint it; the engine
  never writes it.
- **Cell edit** — the change made to one cell of the **sprite sheet** on
  top of its **source image** pixels: a flip, quarter turns and **palette
  slot** remaps, or empty (the cell draws nothing). A cell without one
  shows its source pixels unchanged.
  _Avoid_: sidecar, override, patch.
- **Image** — a **project** image file addressed by name, drawn whole or
  by a source rectangle; never cut into a grid or addressed by **sprite
  index**.
- **Tint** — a **palette slot** color multiplied over a sprite, text or a
  textured triangle as it is drawn.
- **Alpha** — per-draw opacity in `0..1`, `1` being opaque.
- **Extended variant (`_ex`)** — a drawing or sound call that takes every
  optional parameter of its plain counterpart, all required. The plain
  form stays the terse common case.
- **Sprite batch** — one drawing call that places the same sprite at many
  positions, with flip, rotation, **tint** and **alpha** shared by every
  copy.
  _Avoid_: buffer, instancing.
- **Triangle batch** — one drawing call that draws many triangles, flat or
  textured from the **sprite sheet** or one **image** (or a repeated
  rectangle of it), each hiding what is farther away. **Alpha** and
  **fog** are shared by the whole batch.
  _Avoid_: mesh (that is what a game makes them from), polygon list.
- **3D camera** — the point and direction a 3D scene is seen from, kept by
  the game or by a library it copied in.
  _Avoid_: camera alone (that is the **Camera**), viewpoint.
- **Mesh** — the points and faces of one 3D object, as plain data. It can
  stand at many places of a scene. Meshes that show the same texture are
  drawn in one **triangle batch**.
  _Avoid_: model (that is a synth's), 3D object.
- **Billboard** — a sprite or **image** that stands at a point of a 3D scene
  and always faces the viewer. It gets smaller with distance.
  _Avoid_: imposter, 3D sprite.
- **Fog** — a **palette slot** color that a **triangle batch** fades into
  with distance, until nothing else is left.
- **Animation** — a named, ordered list of **animation frames** played
  back over time.
  _Avoid_: clip, sequence, anim strip.
- **Animation frame** — one step of an **animation**: a single **sprite
  index** shown for its own duration.
  _Avoid_: bare "frame" (that is one tick of a **session**), cel, key.
- **Animation event** — a name attached to an **animation frame**,
  marking a moment the game reacts to (a footstep, the hit of an
  attack). Reported once each time playback crosses that frame.
  _Avoid_: bare "event" (that is the audio **event ring**'s message),
  trigger, callback, marker.
- **Animation player** — an object that plays one **animation** at a
  time from an **animation file**, keeping its own clock advanced by the
  game's frame time.
  _Avoid_: animator, animation controller, state machine.
- **Engine font** — the bundled pixel font the engine uses for its own
  overlays (**pause menu**, **tools window**, error overlay). Never
  replaced by a game.
- **Custom font** — a **project**-supplied **baked glyph atlas** that
  replaces the **engine font** for the game's own text only.
- **Letter spacing** — extra space added after each glyph of drawn text,
  in font pixels, so it grows with the text's scale. Negative values
  tighten. Chosen per draw, not per font.
- **Baked glyph atlas** — a single image holding a font's rasterized
  glyphs together with their metrics, so one file carries the whole
  font.

## Effects

- **Effect** — an engine-level "juice" primitive: **hitstop**, **screen
  shake**, **flash**, or **slow-mo**, each running for a duration in real
  time. Distinct from a **step command**, which changes how a **phrase**'s
  **step** plays.
- **Hitstop** — a brief freeze of game logic (drawing continues) to sell
  an impact.
- **Screen shake** — a random per-frame jolt of the presented **render
  target** that eases to zero.
- **Flash** — a full-screen overlay of one **palette slot** color that
  fades out over its duration.
- **Slow-mo** — scaling the game's frame time by a factor for a duration.

## Assets

- **Project** — a game's source: a directory holding `main.lua` plus its
  assets, or a single `.lua` file.
- **Virtual filesystem (VFS)** — the single read boundary through which a
  **session** reaches project files, whether they come from a **project**
  on disk or from a **bundle**.
- **Data file** — any file under the **project**'s `data/` folder (for
  example level JSON) that the game reads at runtime.
- **Meta file** — a Lua file of LSP type stubs. Never executed, required,
  or bundled.
- **Manual** — the user documentation for one engine version: a contents
  page (`NEKOMATA_MANUAL.md`) and its **chapters**. Every **project** carries
  a copy of the manual for the engine that created or last refreshed it,
  never a separate document.
  _Avoid_: README (that's the repo's front page, which points into the
  manual).
- **Chapter** — one file of the **manual** (`manual/<name>.md`), about one
  subject. The contents page gives it its group, title and description, and
  the website shows it as one page.
- **Agent guidance** — the engine's instructions for coding agents
  working on a **project**: how its API, **live reload** and project
  files work. Like the **manual**, every project carries the copy for
  its engine version; the game's own notes for agents are the
  developer's, kept apart from it.
  _Avoid_: AI features, AI instructions.
- **Working mode** — how coding agents help on a **project**, as its
  developer chose: **coach** (the agent explains and points to the
  functions and the chapters of the **manual** to use, and leaves the
  developer's files alone) or **code** (the agent writes the game's code).

## Persistence

- **Game id** — the stable reverse-DNS string identifying a game (such as
  `com.example.snake`) that namespaces everything it persists on every
  **platform**. Changing it orphans existing saves.
- **Save data** — the single Lua table a game persists between runs, one
  slot per **game id**.
- **Settings** — the engine-owned per-game preferences (volumes,
  fullscreen) the player changes in the **pause menu**. Separate from
  **save data**; a game never writes them.
- **Save location** — where a game's persisted files live for a
  **platform**: a per-**game id** folder on native targets, browser local
  storage on the web.

## Network

- **Network access** — a game's declaration, in its project settings,
  that it talks to the network. A game without it can't open a
  **connection**, and its Android **APK** asks for no internet permission.
- **Connection** — an outgoing WebSocket link from a game to a server,
  carrying text and binary messages both ways. A game only ever connects
  out; it never accepts connections. A **reset** closes every
  connection; **live reload** and every kind of pause leave them open.
  _Avoid_: socket, websocket (WebSocket names the protocol, not the
  thing a game holds).
- **Run recording** (ADR 0044) — how one run of a game was played: what it
  takes to play it again and get the same score. Only the game that made
  it can read it. Called a recording for short where no **sample** is near.
- **Replay** (ADR 0044) — playing a **run recording** again without a window,
  to see that it leads to the posted score.

## Export

- **Bundle** — a single archive (`.neko`) of everything a **project**
  ships, minus **meta files** and what its `export_exclude` setting leaves
  out. The unit the **VFS** reads a shipped game
  from.
- **Fused mode** — running a game from an engine binary with a **bundle**
  appended to it, so a desktop export ships as one executable.
- **Export target** — a distribution format `nekomata export` can
  produce: a desktop platform (yielding a fused executable), `web`,
  `android` (yielding an **APK**), or a bare **bundle**.
- **Runtime template** — the prebuilt, game-agnostic engine runtime for
  one **export target**, onto which a **bundle** is fused (or beside which
  it is placed, for web; or packed with it into an **APK**, for Android).
- **APK** — the single installable Android app file an `android` export
  produces: the **Android build** for each ABI, the **bundle**, and the
  app's manifest, icon and signature. Its package name is the **game id**,
  mapped to a valid Android package name when the id isn't one.
- **Debug key** — the signing key that ships with the engine, used when no
  release key is given. Good for sideloading; a store needs the game
  maker's own key, kept the same across updates.

## Website

- **Community item** — something a person shares on the website's community
  page for others to use in their games: a snippet, library, sound effect,
  tune, palette or sprite sheet. It runs on the latest release.
- **Community game** — a complete game made with nekomata, playable on the
  website from start to end, whose source is its author's public
  repository. It is there to be played, not reused, and stays on its
  **pinned engine**. A small jam game is one; a prototype or a tech demo
  isn't.
  _Avoid_: example (those teach the engine and ship with it), demo.
- **Cover** — what a **community game**'s page shows until the game starts:
  its title, description and controls, over a picture, in the game's own
  colors. Lists show its picture and title.
  _Avoid_: title screen (that is part of the game), splash, thumbnail.
- **Pinned engine** — the engine release a **community game** names and
  keeps running on after newer ones come out. It changes only when the
  author asks.
- **Submission** — a request to list a **community game**, or a new version
  of one, made as an issue.
  _Avoid_: request, entry.
- **Acceptance** — the maintainer's decision to publish a **submission**, at
  the exact commit that was checked.
  _Avoid_: approval, merge (the step that follows it).

## Code editors

- **Code editor** — the program a developer writes a **project**'s Lua in,
  such as VS Code, Zed or Neovim. Never part of the engine: the engine's own
  editors are tabs of the **tools window**.
  _Avoid_: editor alone (that is a tools window editor), IDE.
- **Editor plug-in** — an add-on for one **code editor** that brings the
  nekomata commands, **completion snippets** and script errors into it.
  _Avoid_: extension, add-on, engine plug-in.
- **Completion snippet** — a short piece of Lua an **editor plug-in** offers
  as the developer types, with blanks to fill in. Distinct from a snippet
  shared on the website, which is a **community item**.
  _Avoid_: snippet alone, template.

- **Language server** — `nekomata lsp`, the program a **code editor**
  starts and talks to while the developer works on a **project**: it marks
  script errors, completes asset names, shows **images** and the
  **palette**'s colors, and opens files in the **tools window**. It runs
  beside lua-language-server, which knows Lua and the engine's API; say that
  name in full where both could be meant.
  _Avoid_: LSP (that is the protocol), backend.
- **Game record** — what a running `nekomata dev` leaves on the developer's
  machine for the **language server**: the **project** it runs, and the
  **game**'s script error while it has one. It counts only as long as that
  game runs. A game run any other way keeps none.
  _Avoid_: log, session file, error file.

## Platform

- **Platform** — the build target a game is running on (`web`, `macos`,
  `linux`, `windows`, `android`), which a game can query to gate behavior.
- **Desktop** — the `macos`, `linux` and `windows` **platforms**: the only
  ones with a CLI, **dev mode**, the **tools window** and **fused mode**.
- **Web build** — the engine compiled to WebAssembly and run in a
  browser. Has no CLI, **dev mode**, **tools window**, or **fused mode**.
- **Android build** — the engine compiled as a shared library that an
  Android app loads; it runs the **bundle** packed into its **APK**. Has
  no CLI, **dev mode**, **tools window**, or **fused mode**.
- **Desktop-only** — a feature compiled out of the **web build** and the
  **Android build** because it needs a developer filesystem, a CLI, or a
  native toolchain.
  _Avoid_: native-only (Android is native too).
- **Lua VM** — the Lua implementation a game asks to run on: `lua55`
  (the default) or `luajit`. A game opts into `luajit` from its config;
  a **platform** that has no `luajit` build runs the game on `lua55`
  instead, so a `luajit` game must also run unchanged on `lua55`.
  _Avoid_: Lua runtime (**runtime** means the engine binary).
- **Stress test** — the example **project** that finds, scene by scene,
  how much work a game can do on a machine before it stops averaging 60
  frames per second. Each scene's answer is its **limit**.
  _Avoid_: benchmark (those run without a window), stress game.

## Input

- **Action** — a named game input that any key, gamepad button or
  **touch overlay** button bound to it fires: the four directions, the
  face buttons `BTN1`–`BTN4` (`BTN1` confirms and `BTN2` cancels on every
  controller family), the shoulder buttons `L1` `L2` `R1` `R2`, and
  `SELECT`. Start is not an action: it belongs to the **pause menu**.
  _Avoid_: button (that is the physical control).
- **Binding** — the key or gamepad button that fires an **action**. Each
  fires one **action** at most. For each **action** the player's
  **remap** comes first, then the game's **default bindings**, then the
  engine's own. The left stick fires the directions whatever they are
  bound to.
- **Remap** — a **binding** the player chose in the **pause menu**. Only
  remaps are saved.
  _Avoid_: override (that is the code's word), custom key.
- **Default bindings** — the **bindings** a game starts its players on,
  from `_config()`'s `default_keys` and `default_pad`.
- **Action name** — what a game calls an **action** in the **pause menu**'s
  input screens, from `_config()`'s `action_names`. An **action** the
  game leaves out is **hidden** there, and still works.
  _Avoid_: label (that is a key's or button's text), alias.
- **Player** — one of the people playing on the same machine, numbered
  from 1, whose devices fire their own **actions**. An **action** read
  for no player in particular is fired by anyone's device.
  _Avoid_: pad number, gamepad slot (a slot can change when a pad
  reconnects).
- **Mouse grab** — the game holding the mouse inside its view while it
  is played, so it can't reach another window. The player gets it back in
  the pause menu.
  _Avoid_: mouse capture (a capture is a screenshot or GIF), mouse lock
  (the mouse still moves).
- **Touch point** — one finger currently on a touch screen, addressed by
  a 1-based index it keeps until it lifts, and reported in **game-space
  pixels**. On the **web build** a tap also counts as a mouse press.
  _Avoid_: touch slot (a slot can change while the finger is down).
- **Touch overlay** — on-screen buttons, and optionally **touch
  sticks**, drawn over the game that a **touch point** presses like
  gamepad buttons, so a game built on input actions plays on a touch
  screen unchanged. Shows from the first frame on Android and in a
  browser whose main pointer is a finger, and elsewhere once the first
  **touch point** lands.
  _Avoid_: virtual gamepad, touch controls.
- **Touch stick** — an analog stick on the **touch overlay**, if the game
  asks for it: the left one is stick 1 and fires the directions, in place
  of the d-pad, and the right one is stick 2. A finger landing in its half
  of the window, on no overlay button, becomes its centre, and the drag
  from there is the stick's reading.
  _Avoid_: virtual stick, virtual joystick, thumbstick.
- **Pause button** — the on-screen button that opens the **pause menu**.
  The **touch overlay** has a built-in one, which games can't read. The
  one among the **guessed buttons** presses Esc, which a game can read.
- **Guessed buttons** — the on-screen buttons the website adds for a game
  that doesn't set up the **touch overlay**, from the inputs its code
  names. They press keys, and the page draws them, not the engine.
  _Avoid_: touch buttons (they include the touch overlay's), touch pad.

## Pause menu

- **Pause menu** — the built-in overlay every game gets, offering
  Continue, **menu items**, **settings** and input remapping, **reset**,
  Clear Save (which wipes the **save data**, then does a **reset**), and
  Quit.
- **Menu item** — a game-registered row on the **pause menu**, cleared on
  every **reset**.

## Tools

- **Tools window** — the in-engine developer workbench, separate from any
  running **session**. Its tabs: **instrument editor**, **song editor**,
  **palette editor**, **sheet editor**, **animation editor**, save inspector
  and the **sends** tab. **Desktop-only**.
- **Encoder** — a round dial in a **tools window** editor that sets one
  value: dragged up or down, wheeled, or turned by the arrows; a
  double-click types an exact value, a right-click resets it. While one
  is dragged it holds the mouse: no other control in the window
  responds until the button is released.
  _Avoid_: knob.
- **Song editor** — the tracker: the **tools window** tab for writing **song files**
  (`songs/<name>.lua`). Its **phrase screen** edits one **phrase** at full
  width: each step a **step cell** (note, **step volume**, three
  **command columns**) and the **instrument** it plays. Every edit of the song file
  shares one undo history. (ADR 0028)
- **Clone** — on the **song editor**'s arrangement screen, giving the
  selected **song cells** (or **chain entries**) copies of their own
  **chains** (or **phrases**), so editing them no longer changes the
  other places that shared the original. A deep clone also copies the
  chains' phrases.
  _Avoid_: duplicate (which adds a copy next to the original and changes
  no link).
- **Song overview** — the strip along the bottom of the **song editor**'s
  arrangement screen: the **song** in time order, a lane per **track**,
  so steps that start together line up, with each **row**'s start and
  the loops its **row markers** make marked across the lanes. It follows the playhead; a click moves the song grid's cursor
  there. (ADR 0028)
- **Step cell** — one step as the **phrase screen** shows it: note,
  **step volume** and three **command columns**
  side by side, each a **cursor part**.
- **Cursor part** — on the **phrase screen**, the part of a **step
  cell** the cursor is on: the note, its **step volume**, or a **step
  command**'s type or value in one of the **command columns**. Left/Right step through them; digits typed on
  the volume part write the step volume.
- **Command column** — one of a **step**'s three slots for a **step
  command**, shown left to right after the **step volume** in each
  **step cell**. Any command goes in any column. Of two commands of the
  same type in one step, the rightmost one plays. (ADR 0030)
- **Song file** — a **module** under the **project**'s `songs/` folder
  holding one **song**'s data, named after the file. Owned by the **song
  editor**: plain data only, rewritten whole on save. A game requires it
  and compiles it (`song.compile`). Its **instruments** are links to
  **instrument files**, never copies, so editing an instrument file
  changes every song that uses it. `nekomata migrate` writes one from
  each pattern file of before songs.
  _Avoid_: pattern file (retired with patterns, ADR 0028).
- **Instrument editor** — the **tools window** tab for shaping one
  **instrument**, a **part** at a time, and auditioning it at any pitch.
  What belongs to the whole instrument shows above the selected part,
  whose settings are grouped in named **sections**. It reads and writes
  **instrument files**.
  _Avoid_: patch editor (retired with patches, ADR 0021).
- **Section** — a named group of settings in the **instrument editor**:
  INSTRUMENT for the whole **instrument**, and for the selected **part**
  SOURCE (its **model** or **sample**), PITCH, FILTER, LOW-PASS GATE,
  OUTPUT and MODULATORS. A section shows all its **encoders** at once, and
  the choice that turns it on or picks its type sits beside its name.
  _Avoid_: bank (the four encoders' changing set of fields, retired),
  TONE, OSC, PLACE.
- **Model init** — the starting settings a **model** gives a **part**
  when it is picked in the **instrument editor**: its three controls, its
  **aux output** mix, its **low-pass gate** and its **modulators**, chosen
  so the model shows what it can do from the first note. It also clears
  the part's words (the speech model's init sings vowels) and its
  **slide**. The part's placement, filter and level stay
  as they were. Only the editor applies one: a file that leaves a part's
  fields out still plays the engine's plain defaults. Every model has
  one.
  _Avoid_: init patch, default (what a file that leaves a field out
  plays).
- **Harmonics choice** — what harmonics picks on a **model** that uses
  it to choose rather than to shape the sound: one of Plaits' 11 chords
  on the chord models (`synth.CHORDS`, `synth.STRING_MACHINE`,
  `synth.CHIPTUNE`), one of a speech **part**'s **word files** when it
  lists words. The **instrument editor** turns harmonics one choice at a
  time, with no fine steps, shows the choice's name (`m7`, `hello`)
  instead of the number, and stores the middle of the choice's share of
  harmonics, so the file keeps a plain 0 to 1 harmonics a **modulator**
  can still sweep.
  _Avoid_: chord index, harmonics step.
- **Factory preset** (ADR 0022) — an **instrument file** shipped with the
  engine, in a category (drums, bass, lead, keys, pad/strings, pluck,
  orchestral, FX, voice), that the **instrument editor** copies into a
  **project**'s `instruments/` to start a new instrument from. The copy
  is the project's own: a game never links to a factory preset, so a new
  engine version never changes how a game sounds.
  _Avoid_: bare "preset" (an **instrument** is not a preset), template,
  category preset (the nine one-part starting points of before factory
  presets).
- **Stand-in** (ADR 0022) — the **sample** a **factory preset**'s sample
  part plays until the author puts a recording in its place: a `.wav`
  rendered from nekomata's own synth, copied into the **project**'s `sfx/`
  with the preset, never over a file already there.
  _Avoid_: placeholder, dummy sample.
- **Instrument file** (ADR 0021) — a **module** under the **project**'s
  `instruments/` folder holding one **instrument**, named after the file,
  linked as `require("instruments.<name>")`. Carries no **bus**: the game
  picks the bus where it plays the instrument. Its frequency is the
  pitch `synth.sfx` and `synth.music` play it at; a **song** step plays
  it at the step's note instead.
  `nekomata migrate` turns the patch files of before instruments into
  instrument files.
  _Avoid_: patch file (retired, ADR 0021).
- **Bounce** (ADR 0038) — printing an **instrument** played at one note, or
  a **song** played once through or its loop alone, to a WAV file. Instruments bounce to
  `sfx/`, one file per **instrument file**, for every instrument in the
  **project** at once or for the one open in the **instrument editor**; the
  file can come back into the game as a **sample** or leave the engine. A
  song bounces to a folder of its own in `bounces/`, whole and, when asked,
  one file per **track**; the game never loads them. Dry by default; the **sends** only when asked for.
  _Avoid_: export (that is a game for a platform), render (that is
  drawing), bake (that is a font).
- **Animation editor** — the **tools window** tab for building
  **animations** from cells of the **sprite sheet** and previewing them
  as the game will play them. It reads and writes **animation files**.
  It never paints pixels.
  _Avoid_: sprite editor, graphics editor, pixel editor.
- **Sheet editor** — the **tools window** tab that shows the **sprite
  sheet**, copies a cell's **sprite index** or a source rectangle for
  drawing, and writes **cell edits**. It never paints pixels.
  _Avoid_: tilepicker, tile picker, sprite editor, pixel editor.
- **Palette editor** — the **tools window** tab that shows the
  **palette** and changes it: a **palette slot**'s color, the order and
  number of slots, or a whole palette imported from another program.
  It never paints pixels.
  _Avoid_: palette tool, color palette, ColorPalette.
- **Animation file** — a **module** under the **project**'s
  `animations/` folder holding one character's or object's named
  **animations**, named after the file. Owned by the **animation
  editor**: plain data only, rewritten whole on save.
- **Editor file** — an **instrument file**, **song file**, **animation
  file**, a **space**'s file (`sends.lua`, `sends/<name>.lua`) or the
  **sprite sheet**'s **cell edits** (`sprites/edits.lua`) or the
  **palette edits** (`palette/edits.lua`): a
  **module** a **tools window** editor owns, holding plain data that the
  editor rewrites whole. The cell edits have two writers: the **sheet
  editor** owns them, and the **palette editor** rewrites them when
  slots move, so their slot numbers follow. Its name is letters, digits, `_` and `-`, so a
  game can name it: `require` links the first three, and a space is
  switched to by its name.
- **Document model** — the plain data a **tools window** editor edits:
  the **editor file**'s contents and their undo history, apart from
  anything the editor draws.
  _Avoid_: doc state, editor state.
- **Gesture** — one finished action in a **tools window** editor: a drag
  from press to release, a typed value, a key press. One undo takes back
  one gesture, and the **editor file** is saved when one ends.
  _Avoid_: edit (any change, a gesture's or a frame's), step (a
  **song**'s).
- **Debug overlay** — a toggleable layer drawn over a running game,
  showing the frame rate and, in **dev mode** only, the named values the
  game has set for inspection, in the order they were first set.
  Distinct from the **tools window**.

## Audio

- **Sound effect (sfx)** — a short, fire-and-forget audio cue: an
  **instrument** played with `synth.sfx`, synthesized by its **models** or
  playing a **sample** (a sound effect from a file is an instrument with a
  sample part, ADR 0033). Rides the **sfx bus**. The `sfx` namespace that
  played `.wav` files on raylib is gone: its calls raise an error naming
  `synth.sfx` and `nekomata migrate`.
- **Bus** — the volume role a sounding voice belongs to, governed by one
  pause-menu slider: the **sfx bus** or the **music bus**. Orthogonal to
  the trigger namespace (`synth` / `music` / `song`) — a voice declares its
  bus independently of how it was triggered. Direct synth calls
  (`synth.sfx` / `synth.music`) choose their bus at the call site;
  songs always ride the music bus.
- **Pattern** — retired (ADR 0028): a multi-track sequence of steps on
  one clock, played with `pattern.*`, which now raises an error naming
  `song` and `nekomata migrate`. Each pattern became a one-row **song**,
  its tracks **phrases**. In the engine, `Pattern` still names the form a
  **phrase** compiles to: tracks of **steps** on one **pattern clock**.
  _Avoid_: for anything a game writes; say **song** or **phrase**.
- **Pattern clock** — the timing source a **track** of a **song** plays
  its **phrases** on, at the **song**'s BPM or the one a `TPO` **step
  command** last set (ADR 0026), each phrase at its own step rate. Keeps
  time in audio samples, so notes start exactly on step boundaries
  whatever the frame rate, and songs keep time while frames stall (ADR
  0017).
- **Track** — one of a **song**'s up to 8 columns: on each **row** it
  plays the **chain** in its **song cell**, repeating it to fill the row,
  or is silent where the cell is empty. Each **step** plays the
  **instrument** the phrase gives it. Distinct from the "music track"
  (streamed file) concept.
- **Song** — a piece of synth music: **rows** by **tracks**, where each
  **song cell** names a **chain** or is empty. Every track plays the same
  row at the same time, and play goes down the rows, steered by their
  **row markers**, stopping after the last. Holds the tempo every track
  plays at. (ADR 0028, ADR 0036)
  _Avoid_: arrangement, tune, sequence.
- **Row** — one line of a **song**: its index, one **song cell** per
  **track** and its **row markers**. It lasts as long as its longest
  **chain**, in beats; a row of empty song cells lasts no time.
  (ADR 0036)
  _Avoid_: pattern (PICO-8's word for it; see **Pattern**), frame.
- **Song cell** — one **track**'s place on a **row**, naming a **chain**
  or empty. An empty song cell is silence for its row. Always "song
  cell", since the phrase screen has cells too.
  _Avoid_: song entry, a bare "cell", slot.
- **Row marker** — a mark on a **row** that steers play at the row's
  end: **loop start**, **loop back** or **stop**. A row can carry any of
  them. Several loop start and loop back pairs divide a **song** into
  sections. (ADR 0036)
  _Avoid_: pattern flag, loop point.
- **Loop start** — the **row marker** a **loop back** returns to.
  _Avoid_: loop begin, loop point.
- **Loop back** — the **row marker** that sends play to the nearest
  **loop start** at or above its **row**, or to row 0 without one.
  _Avoid_: loop end, loop point.
- **Stop** (row marker) — the **row marker** that ends the **song** at
  its **row**'s end. Distinct from `song.stop`, which ends it at once.
  _Avoid_: end mark.
- **Chain** — an ordered list of 1 to 16 **chain entries**: the unit a
  **song cell** plays, so a run of **phrases** can be reused and
  transposed as one. Once a chain entry's phrase ends, the track plays
  the next; after the last, it starts the chain again until its **row**
  ends. Chains and
  phrases are named with 1 to 8 of lowercase `a-z`, digits and `_`.
  (ADR 0028)
  _Avoid_: phrase list, pattern list.
- **Chain entry** — one position in a **chain**: a **phrase** and its
  transpose, in whole semitones.
  _Avoid_: a bare "entry", slot.
- **Phrase** — one track's worth of **steps** of any length, with its own
  step rate (steps per beat of the **song**'s tempo) and a starting
  **instrument** that any step can change. The unit of note writing.
  (ADR 0028)
  _Avoid_: pattern (the retired multi-track unit it replaced), clip, sequence.
- **Unused** (of a **chain** or **phrase**) — not reached from the
  **song** grid: a chain no **song cell** names, or a phrase no **chain
  entry** of a chain a song cell names plays. A phrase only an unused
  chain plays is itself unused.
  _Avoid_: orphan, unreferenced, dead.
- **Step** — one slot of a **phrase**: a **pitch** (note name like
  `"C4"`), a **rest** (`"-"`, releases the voice), or a **tie** (`"&"`,
  holds the previous note). Steps fire at BPM-derived intervals. There
  is no empty step: a rest is what a cleared or new step holds.
- **Step volume** — a **step**'s own level, from 0 to 1, that scales its
  track's **instrument** volume: the step plays at instrument volume ×
  step volume, so 1 (and a step without one) plays at the instrument's
  level and turning the instrument down turns every step down with it. On
  a pitch step it holds for that note; on a **tie** it changes the held
  voice's level from that step on (ramped over ~5 ms).
  _Avoid_: parameter lock, p-lock, override, velocity.
- **Step command** — a **step**'s instruction for how it plays, beyond
  its pitch and **step volume**: a three-letter type and a two-digit hex
  value (`ARP37`, `TBR80`). Up to three per step, one in each **command
  column**. Some move notes in time
  or pitch; some set the playing **voice**'s **model** controls, filter,
  **pan** or **send** levels, over the **instrument**'s own values.
  _Avoid_: effect, FX, step FX (an **effect** is hitstop, shake, flash or
  slow-mo), parameter lock, p-lock.
- **Tick** — a sixth of a **step**: the unit **step commands** count time
  in (a delay, a retrigger, an arpeggio's rate).
  _Avoid_: frame (one tick of a **session**), sub-step.
- **Glide** — a pitch move from the note a **track** last played to a
  new note over a number of **ticks**, made by a `PSL` **step command** on
  the new note. Legato when the track's **voice** is still sounding (no
  new attack); otherwise a new voice starts at the old pitch. Distinct
  from a **part**'s **slide**, which bends one note away from its own
  pitch.
  _Avoid_: portamento, porta, step slide (the per-step flag `PSL`
  replaced).
- **Step string** — a compact way to write a **phrase**'s steps: comma-delimited
  note tokens (`"A3, -, C4, &"`), one token per step, whitespace
  optional. Pitch-only by design (no duration/effect syntax); richer
  notation is deferred to future MML support.
- **MML (Music Macro Language)** — a compact text notation for music
  authoring (planned future extension): `"ceg4"` encodes pitch, duration,
  and octave in fewer characters than step strings. Digits mean duration
  (not octave, unlike step strings' scientific pitch). Stateful: octave
  and default duration carry forward. When implemented, will compile
  through the same `song.compile` entry point as step strings.
- **Voice budget** — the most synth sound a game can rely on playing
  without dropouts: 16 **voices** of two **parts** each, of any **model**,
  on every target (desktop, web and Android). A target that can't play the
  dearest model at the full budget is a bug in the engine, not a smaller
  budget for that target.
- **Voice limit** — the most **voices** that sound at once on any device: 128
  (`MAX_VOICES`). Past it a new note **steals** the quietest voice. Higher
  than the **voice budget**: the voices past the budget are room for cheap
  sounds, such as **samples** and short decays, beside a song, and aren't
  promised: a slow device's **voice allowance** may be lower.
- **Voice allowance** — how many **voices** the mixer lets sound on this
  device now (ADR 0046). It starts at the **voice limit**, comes down when the
  mix takes too much of its time, dropping the quietest voices, and climbs back
  when the mix is light again. Never under the **voice budget**.
- **Music** — streamed file playback only (ogg/mp3/wav/flac under
  `music/`), one track at a time, on the **music bus**. The trigger
  namespace `music` is file-streaming exclusively; synth-composed songs
  live under `song`, not `music`.
- **Synthesized sound (synth sound)** — audio generated at runtime by an
  **instrument**'s **models** and **modulators** rather than loaded from a
  file. Synthesized and
  mixed entirely on the audio thread by the **callback mixer**, in its
  shared voices (up to the **voice limit**), beside the **sample** parts that play `.wav` files.
- **Callback mixer** — the audio-thread engine (`src/audio_engine.rs`) for
  synth sound. A single `'static` processor attached via raylib's
  `AttachAudioMixedProcessor` synthesizes + sums all synth voices into the
  master mix every device buffer. The game thread never touches a voice;
  it only posts events. Keeps synth low-latency and immune to frame
  stalls (ADR 0002). It plays **sample** parts too (ADR 0033), the only
  way a `.wav` sound effect plays: it keeps the song's timing and reaches
  the **sends**. Only streamed **music** plays outside it, on raylib.
- **Event ring** — the lock-free single-producer/single-consumer queue
  carrying note-on / note-off / stop-all events from the game thread to
  the callback mixer. Full ring drops events rather than blocking the
  audio thread.
- **Voice** — one sounding instance of an **instrument**, posted on
  note-on by `synth.sfx(opts)`, `synth.music(opts)` or a **song**, and
  owned by the audio thread.
  A **one-shot** voice self-terminates (an AHD / DRUM envelope runs to
  zero on its own); a **sustained** voice (ADSR) holds until the game
  calls `synth.stop(id)`. Up to the **voice limit** (128) play at once, fewer on
  a device that can't mix them all; a new note past it **steals** the quietest voice.
- **Voice id** — the integer returned by `synth.sfx` or `synth.music`,
  used to address a later `synth.stop`. Unique per call (never reused).
- **Note-on / note-off** — the start and end triggers of a voice's
  envelope. Note-on carries an **instrument**; note-off (gate drop) sends the
  envelope into its release. One-shots need no explicit note-off.
- **Parameter change** — a live update to a sounding voice addressed by
  its id, posted as an event like note-on/off. Frequency
  (`synth.set_freq`, a click-free jump, not a **glide**) and volume
  (`synth.set_volume`, ramped over ~5 ms so it doesn't click, ADR 0018)
  and **pan** (`synth.set_pan`, likewise ramped) only; the **models** and
  **modulators** stay baked from note-on.
- **Modulator** — one of a **part**'s four slots (ADR 0021), evaluated
  per sample in the callback: an **envelope**
  or an **LFO** aimed at one parameter (level, pitch, harmonics, timbre, morph, pan) with an
  amount. Level modulators scale the gain (multiplicative), the others
  add an offset. A part's **slide** is a modulator too: a ramp aimed at the
  pitch that then holds. The slide bends a note away from its own pitch; it never moves
  between notes (that is a **glide**).
  _Avoid_: mod slot, modulation source.
- **Level envelope** (ADR 0048) — the **modulator** that opens and closes a
  **part**'s level. In the **instrument editor** and the files it writes,
  every part has one, in its first slot, always aimed at the level. A
  struck **model**, whose own decay shapes it, has one that opens at once
  and stays open while the note is held.
  _Avoid_: amp envelope (`amp` is the part's fixed output level), flat
  envelope.
- **Short form** (ADR 0048) — writing a **part**'s **level envelope** and
  **slide** as plain fields (`shape`, `attack`, `decay`, `slide`) in place
  of a list of **modulators**. Lua code may use it; **instrument files**
  don't.
  _Avoid_: flat.
- **Envelope shape** — the named contour of a modulator: **AHD**
  (attack–hold–decay, self-terminating one-shot), **ADSR**
  (attack–decay–sustain–release, sustains while held), **DRUM** (a
  percussive one-shot: fast attack, curved decay to zero).
- **Instrument** (ADR 0021) — the sound a **track** or a sound effect
  plays: up to two **parts** sounding together from one note, at a base
  pitch the note overrides.
  _Avoid_: patch (the one-voice sound of before instruments, retired),
  multi-patch, layered patch, preset.
- **Part** (ADR 0021) — one sound source inside an **instrument**:
  a **model** or a **sample** (ADR 0033), with its own pitch offset, start
  delay, filter, level and **modulators**. A part can be pinned to a fixed
  pitch so it ignores the note.
  _Avoid_: layer, oscillator, element, partial.
- **Model** (ADR 0021) — the synthesis method of a **part**, taken
  from Mutable Instruments Plaits (virtual analog, FM, speech, snare, and
  others) or nekomata's own for a sound no Plaits model makes, shaped by
  three controls: harmonics, timbre and morph. Every
  part plays one; a part that names none plays virtual analog
  (`synth.VA`).
  _Avoid_: waveform and shape parameter (the five oscillators and their
  one control of before instruments, retired; `nekomata migrate` maps
  each to its nearest model), shape, engine.
- **Sample** (ADR 0033) — a recording, a mono or stereo `.wav` file under
  the **project**'s `sfx/` folder, that a **part** plays as its source in
  place of a **model**. It is the only way a `.wav` file plays: a sound
  effect from a file is an instrument with a sample part.
  _Avoid_: sampler (the M8's instrument type, which here is a part with a
  sample), clip, word file (the speech model's LPC-10 words).
- **Play mode** (ADR 0033) — how a **sample** part runs through its
  sample: forward or in reverse, once, looping, or ping-pong. A part that
  plays once ends when its sample runs out.
  _Avoid_: effect, FX, direction.
- **Slice** (ADR 0033) — one of the equal pieces (up to 128) a **sample**
  part cuts its sample into; the note picks which one plays, from C0 up, at
  the sample's own pitch.
  _Avoid_: effect, FX, chop, region.
- **Degrade** (ADR 0033) — a **part**'s lowering of its sample rate, for a
  lo-fi crunch, whether it plays a **model** or a **sample**.
  _Avoid_: effect, FX, bit-crush (that lowers the bit depth, which
  nekomata doesn't do).
- **DX7 voice** (ADR 0021) — one DX7 sound's parameters (Yamaha's 155-byte
  single-voice data: six operators, an algorithm, envelopes, an LFO), which
  the 6-op FM **model** plays. An instrument carries one, as a shipped
  voice's name or as hex digits `nekomata dx7` converts from a `.syx` file.
  _Avoid_: DX7 patch (Yamaha's word), preset, cartridge.
- **Word file** — one word for the speech **model** to speak, recorded by
  the game author, or copied from a **factory word**, and LPC-10 encoded by
  `nekomata word` (25 ms frames of energy, pitch and reflection
  coefficients, the bitstream Plaits' word decoder reads). A Lua module under the **project**'s `words/` folder
  returning the word as hex digits; a **part** lists up to 32 with
  `words = { require("words.<name>"), ... }` and harmonics picks one.
  _Avoid_: word bank (Plaits' fixed sets of TI words, which nekomata
  doesn't ship), phrase, sample.
- **Factory word** (ADR 0022) — a **word file** shipped with the engine, in
  a male and a female voice (`ready_m`, `ready_f`), that the **instrument
  editor** copies into a **project**'s `words/` when a speech **part** picks
  it, never over a file already there. As with a **factory preset**, the
  copy is the project's own: a game never links to a factory word.
  _Avoid_: word bank, built-in word.
- **LFO** (ADR 0021) — a **modulator** that repeats a contour at a
  rate in Hz or at a beat division locked to the **song**'s
  tempo; played as a sound effect, with no clock, it keeps 120 bpm.

- **Low-pass gate** (ADR 0021) — an optional decay on a **part**
  that closes a filter and the level together after each note, for a
  plucked sound. Off by default: a part's level comes from its
  **modulators**. Each part turns its own on (`low_pass_gate = true`).
  _Avoid_: LPG, vactrol.
- **Aux output** (ADR 0021) — a **model**'s second output, a
  variant of its main sound. A **part** crossfades between the two (`aux`).
- **Send** — one of the synth's two shared processors, **reverb** or
  **delay**, that every synth voice feeds by its own level: its
  **instrument**'s, or a step's `SRV` or `SDL`. There is one of
  each for the whole synth, and both return in stereo over the dry mix.
  They hear each voice after its **pan**: the delay's echoes come back
  from the voice's side, while the reverb's room spreads every voice
  across both sides. Only synth voices reach them, **sample** parts
  included (ADR 0033): streamed music doesn't.
  _Avoid_: effect (hitstop, shake, flash or slow-mo), FX, insert, bus
  effect.
- **Pan** — where a synth **voice** sits between left and right, from −1
  to 1 with 0 in the centre. An **instrument** carries one pan for the
  whole sound; each **part** can sit to one side of it, to spread the
  sound wide, and a game can offset a **voice** from it, to place a sound
  where it happens on screen. A sound effect played from a file has its
  own pan, outside the synth.
  _Avoid_: balance, stereo position, width (a send's spread).
- **Space** (ADR 0029) — one named set of the **sends**' settings: the
  reverb's and the delay's. A game hears one space at a time and switches
  between them from Lua; the tools window plays through the space open in
  its Sends tab. Songs carry none.
  _Avoid_: room (reverb only), sends preset (presets are instruments'),
  scene.
- **Default space** (ADR 0029) — the **space** a game starts in and goes
  back to on reset: the project's own sends settings, or the engine's
  defaults when it has none.
