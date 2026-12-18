# Glossary

Canonical domain language for nekomata. Definitions only — no implementation
details, no specs.

## Session

- **Session** — one running instance of a game: the frame loop that
  drives the **lifecycle callbacks**, polls input, and presents the
  **render target**.
- **Game** — a **project** running in a **session**: its Lua state, the
  **lifecycle callbacks** bound from it, the settings `_config` gave it,
  and its last script error. Built once when the session starts, replaced
  by a fresh one on **reset**, and changed in place by **live reload**. A
  session runs exactly one game at a time.
- **Lifecycle callbacks** — the four global functions a game defines and
  the engine calls: `_config` (project settings, once), `_init` (start
  and every **reset**), `_update` (game logic, per frame), and `_draw`
  (rendering, per frame).
- **Dev mode** — a **session** in which **live reload** is active.
  Shipped games run without it.
- **Live reload** — re-applying edited **project** files to a running
  **session** in **dev mode** while keeping game state. Playing
  **patterns** stop; sounding **voices** keep playing, since the game
  still holds their **voice ids** and can stop them. Distinct from
  **reset**.
  _Avoid_: hot reload, hot restart.
- **Reset** — wiping all game state without restarting the **session**:
  the game's Lua state is rebuilt from scratch (globals and loaded
  modules included), registered **menu items** and active **effects** are
  cleared, every sounding **voice** and playing **pattern** stops (no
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

## Graphics

- **Game resolution** — the fixed logical size of the game's canvas,
  320×180 unless the **project** overrides it.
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
  of window pixels, with **letterbox** bars filling the rest.
- **Aspect-fit scaling** — the default presentation: the **render
  target** fills the window at any scale that preserves its aspect
  ratio.
- **Letterbox** — the bars around the scaled **render target** where the
  window has no game content.
- **Palette** — the ordered list of colors a game draws with; Pico-8's 16
  colors unless the **project** supplies its own.
- **Palette slot** — a 1-based index into the **palette**; slot `0` is
  always true white.
- **Sprite sheet** — the **project**'s image cut into a grid of equal
  square cells, each addressed by a 1-based **sprite index**. There is
  only ever one.
  _Avoid_: "multiple sprite sheets" (those are **images**).
- **Image** — a **project** image file addressed by name, drawn whole or
  by a source rectangle; never cut into a grid or addressed by **sprite
  index**.
- **Tint** — a **palette slot** color multiplied over a sprite or text as
  it is drawn.
- **Alpha** — per-draw opacity in `0..1`, `1` being opaque.
- **Extended variant (`_ex`)** — a drawing or sound call that takes every
  optional parameter of its plain counterpart, all required. The plain
  form stays the terse common case.
- **Sprite batch** — one drawing call that places the same sprite at many
  positions, with flip, rotation, **tint** and **alpha** shared by every
  copy.
  _Avoid_: buffer, instancing.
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
  time. Distinct from a **step command**, which changes how a **pattern**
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
- **Manual** — the user documentation for one engine version
  (`NEKOMATA_MANUAL.md`). Every **project** carries a copy of the manual
  for the engine that created or last refreshed it, never a separate
  document.
  _Avoid_: README (that's the repo's front page, which points into the
  manual).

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

## Export

- **Bundle** — a single archive (`.neko`) of everything a **project**
  ships, minus **meta files**. The unit the **VFS** reads a shipped game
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

## Input

- **Action** — a named game input that any key, gamepad button or
  **touch overlay** button bound to it fires: the four directions, the
  face buttons `BTN1`–`BTN4` (`BTN1` confirms and `BTN2` cancels on every
  controller family), the shoulder buttons `L1` `L2` `R1` `R2`, and
  `SELECT`. Start is not an action: it belongs to the **pause menu**.
  _Avoid_: button (that is the physical control).
- **Touch point** — one finger currently on a touch screen, addressed by
  a 1-based index it keeps until it lifts, and reported in **game-space
  pixels**. On the **web build** a tap also counts as a mouse press.
  _Avoid_: touch slot (a slot can change while the finger is down).
- **Touch overlay** — on-screen buttons, and optionally a **touch
  stick**, drawn over the game that a **touch point** presses like
  gamepad buttons, so a game built on input actions plays on a touch
  screen unchanged. Hidden until the first **touch point** lands, except
  on Android, where it shows from the first frame.
  _Avoid_: virtual gamepad, touch controls.
- **Touch stick** — the **touch overlay**'s optional analog stick for
  stick 2: a finger landing in the right half of the window, on no
  overlay button, becomes its centre, and the drag from there is the
  stick's reading.
  _Avoid_: virtual stick, virtual joystick, thumbstick.
- **Pause button** — the **touch overlay**'s built-in button that opens
  the **pause menu**. It belongs to the engine: games can't read it.

## Pause menu

- **Pause menu** — the built-in overlay every game gets, offering
  Continue, **menu items**, **settings** and input remapping, **reset**,
  Clear Save, and Quit.
- **Menu item** — a game-registered row on the **pause menu**, cleared on
  every **reset**.

## Tools

- **Tools window** — the in-engine developer workbench, separate from any
  running **session**. Its tabs: jukebox, **instrument editor**,
  **pattern editor**, color palette, tilepicker, **animation editor**,
  save inspector, the **sends** tab and the **song editor**. **Desktop-only**.
- **Song editor** — the **tools window** tab for writing **song files**
  (`songs/<name>.lua`). Its **phrase screen** edits one **phrase** at full
  width: each step a **step cell** (note, **step volume**, **command
  column**) and the **instrument** it plays. Every edit of the song file
  shares one undo history. (ADR 0028)
- **Song overview** — the strip along the bottom of the **song editor**'s
  arrangement screen: the **song** in time order, a lane per **track**,
  so steps that start together line up whatever **row** each track is
  on. It follows the playhead; a click moves the song grid's cursor
  there. (ADR 0028)
- **Step cell** — one step as the **pattern editor**'s grid and the
  **phrase screen** show it: note, **step volume** and **command column**
  side by side, each a **cursor part**.
- **Pattern editor** — the **tools window** tab for authoring a
  **pattern** on a step grid while hearing it exactly as the game will.
  It reads and writes **pattern files**. It never edits an
  **instrument**: it plays each track's **instrument file** as last saved
  by the **instrument editor**.
  _Avoid_: tracker, sequencer.
- **Cursor part** — in the **pattern editor**, the part of a grid cell
  the cursor is on: a track's note, its **step volume**, or its **step
  command**'s type or value. Left/Right step through them; digits typed on
  the volume part write the step volume.
- **Command column** — in the **pattern editor**, the part of a track's
  column, after the **step volume**, that shows each step's **step
  command**. One per track.
- **Edit step** — in the **pattern editor**, how many **steps** the
  cursor moves down after a note, rest, tie or typed **step volume** is
  entered. Adjustable;
  `0` keeps the cursor in place.
- **Shadow** — in the **pattern editor**, the **steps** `Ctrl+E` cut off
  a **track**'s end, kept so lengthening the track brings them back. It
  follows the track through a rename and comes back with it on undo.
  Never saved; forgotten when another **pattern file** opens.
- **Pattern file** — a **module** under the **project**'s `patterns/`
  folder holding one **pattern**'s data, named after the file. Owned by
  the **pattern editor**: plain data only, rewritten whole on save. A
  game requires it and compiles it. Its **tracks**' **instruments** are
  links to **instrument files**, never copies, so editing an instrument
  file changes every pattern that uses it.
- **Instrument editor** — the **tools window** tab for shaping one
  **instrument**, a **part** at a time, and auditioning it at any pitch.
  It reads and writes **instrument files**.
  _Avoid_: patch editor (retired with patches, ADR 0021).
- **Model init** — the starting settings a **model** gives a **part**
  when it is picked in the **instrument editor**: its three controls, its
  **aux output** mix, its **low-pass gate** and its **modulators**, chosen
  so the model shows what it can do from the first note. It also clears
  the part's words (the speech model's init sings vowels) and its flat
  slide (a pitch modulator). The part's placement, filter and level stay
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
- **Instrument file** (ADR 0021) — a **module** under the **project**'s
  `instruments/` folder holding one **instrument**, named after the file,
  linked as `require("instruments.<name>")`. Carries no **bus**: the game
  picks the bus where it plays the instrument. Its frequency is the
  instrument's base pitch, which a **pattern**'s notes override.
  `nekomata migrate` turns the patch files of before instruments into
  instrument files.
  _Avoid_: patch file (retired, ADR 0021).
- **Animation editor** — the **tools window** tab for building
  **animations** from cells of the **sprite sheet** and previewing them
  as the game will play them. It reads and writes **animation files**.
  It never paints pixels.
  _Avoid_: sprite editor, graphics editor, pixel editor.
- **Animation file** — a **module** under the **project**'s
  `animations/` folder holding one character's or object's named
  **animations**, named after the file. Owned by the **animation
  editor**: plain data only, rewritten whole on save.
- **Editor file** — an **instrument file**, **pattern file** or **animation
  file**: a **module** a **tools window** editor owns, holding plain data
  that the editor rewrites whole. Its name is letters, digits, `_` and
  `-`, so `require` links it.
- **Debug overlay** — a toggleable layer drawn over a running game,
  showing the frame rate and, in **dev mode** only, the named values the
  game has set for inspection, in the order they were first set.
  Distinct from the **tools window**.

## Audio

- **Sound effect (sfx)** — a short, fire-and-forget audio cue, either
  file-based or synthesized. Triggered by `sfx.play` and friends. Rides
  the **sfx bus**. Overlapping file plays are served by a **voice pool**.
- **Bus** — the volume role a sounding voice belongs to, governed by one
  pause-menu slider: the **sfx bus** or the **music bus**. Orthogonal to
  the trigger namespace (`sfx` / `music` / `pattern`) — a voice declares its
  bus independently of how it was triggered. Direct synth calls
  (`synth.sfx` / `synth.music`) choose their bus at the call site;
  patterns always ride the music bus.
- **Pattern** — a synth pattern played on a clock: multi-track note/step
  sequences fired as synth voices over time. Authored as declarative data
  (note strings / tables) rather than imperative scheduling code.
  Compiled once at init (`pattern.compile`), then played/stopped by
  handle. Its own trigger namespace (`pattern`), distinct from one-shot
  `sfx` and streamed `music`. Always rides the **music bus** (the
  pause-menu Music slider). Tracks share one clock so they stay
  synchronized (no drift). Parse errors fail at compile time (dev live
  reload), not when first triggered in a shipped game. The current step
  is pollable for syncing visuals to beats. Live reload re-compiles
  automatically; old patterns are torn down so notes don't orphan.
  Its voices can feed the **sends** (reverb, delay). Extensible to MML
  notation without breaking existing game code. May gain file-based steps later.
  Being replaced by the **phrase** and the **song** (#303): a
  pattern's tracks become phrases, played together by a one-row song.
  _Avoid_: tune, song (a **song** is an arrangement of **chains**).
- **Pattern handle** — an opaque integer identifier returned by
  `pattern.compile`, used to play/stop/query a compiled pattern. Stable
  across the pattern's lifetime; invalid after live reload.
- **Pattern clock** — the shared timing source advancing all tracks
  within one pattern in lockstep at the authored BPM, or the one a `TPO`
  **step command** last set (ADR 0026). Keeps time in audio
  samples, so notes start exactly on step boundaries whatever the frame
  rate, and patterns keep time while frames stall (ADR 0017).
- **Track** — a single named sequence of note/rest/tie steps within a
  pattern, each assigned an **instrument**. All tracks in a pattern share one
  clock; differing-length tracks wrap independently (loop mode) or fall
  silent past their end (one-shot). Distinct from the "music track"
  (streamed file) concept. Once **songs** are built (#303), a track is
  one of a song's 8 columns instead, played through its own **chains**.
- **Song** — a piece of synth music: **rows** by **tracks**, where each
  **song cell** names a **chain** or is empty. Each track moves down its own column at
  its own pace, so tracks need not be on the same row; a track loops back
  to its first row at an empty one, or falls silent there in a one-shot
  song. Holds the tempo every track plays at. (ADR 0028)
  _Avoid_: arrangement, tune, sequence.
- **Row** — one line of a **song**: its index and one **song cell** per
  **track**. (ADR 0028)
- **Song cell** — one **track**'s place on a **row**, naming a **chain**
  or empty. Always "song cell", since the phrase screen has cells too.
  _Avoid_: song entry, a bare "cell", slot.
- **Chain** — an ordered list of 1 to 16 **chain entries**: the unit a
  **song cell** plays, so a run of **phrases** can be reused and
  transposed as one. Once a chain entry's phrase ends, the track plays
  the next; after the last, it moves to its next **row**. Chains and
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
  _Avoid_: pattern (the multi-track unit it replaces), clip, sequence.
- **Step** — one slot in a track's sequence: a **pitch** (note name like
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
  value (`ARP37`, `TBR80`). At most one per step. Some move notes in time
  or pitch; some set the playing **voice**'s **model** controls or filter,
  over the **instrument**'s own values.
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
- **Step string** — a compact pattern authoring format: comma-delimited
  note tokens (`"A3, -, C4, &"`), one token per step, whitespace
  optional. Pitch-only by design (no duration/effect syntax); richer
  notation is deferred to future MML support.
- **MML (Music Macro Language)** — a compact text notation for music
  authoring (planned future extension): `"ceg4"` encodes pitch, duration,
  and octave in fewer characters than step strings. Digits mean duration
  (not octave, unlike step strings' scientific pitch). Stateful: octave
  and default duration carry forward. When implemented, will compile
  through the same `pattern.compile` entry point as step strings.
- **Voice pool** — the fixed set of simultaneously-playable copies of one
  sound. When all are busy, the oldest is stolen for the next play.
- **File-stem sound** — an sfx whose identity is the filename (without
  extension) of a `.wav` under `sfx/`. Rebuilt from disk on live reload.
- **Music** — streamed file playback only (ogg/mp3/wav/flac under
  `music/`), one track at a time, on the **music bus**. The trigger
  namespace `music` is file-streaming exclusively; synth-composed songs
  live under `pattern`, not `music`.
- **Synthesized sound (synth sound)** — audio generated at runtime by an
  **instrument**'s **models** and **modulators** rather than loaded from a
  file. Synthesized and
  mixed entirely on the audio thread by the **callback mixer**; has no
  source file and is unaffected by sfx-file live reload. File-based sfx
  (`sfx.play`) and synthesized voices (`synth.*`) use separate voice
  pools and run through different audio paths: file sounds live on raylib
  `Sound` objects with per-file 8-voice pools; synth voices live in the
  callback mixer with a shared 16-voice pool. They don't interact.
- **Callback mixer** — the audio-thread engine (`src/audio_engine.rs`) for
  synth sound. A single `'static` processor attached via raylib's
  `AttachAudioMixedProcessor` synthesizes + sums all synth voices into the
  master mix every device buffer. The game thread never touches a voice;
  it only posts events. Keeps synth low-latency and immune to frame
  stalls (ADR 0002). Distinct from file `.wav` sfx, which stay on raylib
  `Sound` / voice pools.
- **Event ring** — the lock-free single-producer/single-consumer queue
  carrying note-on / note-off / stop-all events from the game thread to
  the callback mixer. Full ring drops events rather than blocking the
  audio thread.
- **Voice** — one sounding instance of an **instrument**, posted on
  note-on by `synth.sfx(opts)`, `synth.music(opts)` or a **pattern**, and
  owned by the audio thread.
  A **one-shot** voice self-terminates (an AHD / DRUM envelope runs to
  zero on its own); a **sustained** voice (ADSR) holds until the game
  calls `synth.stop(id)`. Up to 16 voices play at once; a new note past
  the cap **steals** the quietest voice.
- **Voice id** — the integer returned by `synth.sfx` or `synth.music`,
  used to address a later `synth.stop`. Unique per call (never reused).
- **Note-on / note-off** — the start and end triggers of a voice's
  envelope. Note-on carries an **instrument**; note-off (gate drop) sends the
  envelope into its release. One-shots need no explicit note-off.
- **Parameter change** — a live update to a sounding voice addressed by
  its id, posted as an event like note-on/off. Frequency
  (`synth.set_freq`, a click-free jump, not a **glide**) and volume
  (`synth.set_volume`, ramped over ~5 ms so it doesn't click, ADR 0018)
  only; the **models** and **modulators** stay baked from note-on.
- **Modulator** — one of a **part**'s four slots (ADR 0021), evaluated
  per sample in the callback: an **envelope**
  or an **LFO** aimed at one parameter (level, pitch, harmonics, timbre, morph) with an
  amount. Level modulators scale the gain (multiplicative), the others
  add an offset. A part's flat envelope and **slide** are two modulators: the
  envelope aimed at the level, the slide (a ramp that then holds) at the
  pitch. The slide bends a note away from its own pitch; it never moves
  between notes (that is a **glide**).
  _Avoid_: mod slot, modulation source.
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
  a **model** with its own pitch offset, start delay, filter, level and
  **modulators**. A part can be pinned to a fixed pitch so it ignores the
  note.
  _Avoid_: layer, oscillator, element, partial.
- **Model** (ADR 0021) — the synthesis method of a **part**, taken
  from Mutable Instruments Plaits (virtual analog, FM, speech, snare, and
  others), shaped by three controls: harmonics, timbre and morph. Every
  part plays one; a part that names none plays virtual analog
  (`synth.VA`).
  _Avoid_: waveform and shape parameter (the five oscillators and their
  one control of before instruments, retired; `nekomata migrate` maps
  each to its nearest model), shape, engine.
- **DX7 voice** (ADR 0021) — one DX7 sound's parameters (Yamaha's 155-byte
  single-voice data: six operators, an algorithm, envelopes, an LFO), which
  the 6-op FM **model** plays. An instrument carries one, as a shipped
  voice's name or as hex digits `nekomata dx7` converts from a `.syx` file.
  _Avoid_: DX7 patch (Yamaha's word), preset, cartridge.
- **Word file** — one word for the speech **model** to speak, recorded by
  the game author and LPC-10 encoded by `nekomata word` (25 ms frames of
  energy, pitch and reflection coefficients, the bitstream Plaits' word
  decoder reads). A Lua module under the **project**'s `words/` folder
  returning the word as hex digits; a **part** lists up to 32 with
  `words = { require("words.<name>"), ... }` and harmonics picks one.
  _Avoid_: word bank (Plaits' fixed sets of TI words, which nekomata
  doesn't ship), phrase, sample.
- **LFO** (ADR 0021) — a **modulator** that repeats a contour at a
  rate in Hz or at a beat division locked to the **pattern clock**'s
  tempo; played as a sound effect, with no clock, it keeps 120 bpm.

- **Low-pass gate** (ADR 0021) — an optional decay on a **part**
  that closes a filter and the level together after each note, for a
  plucked sound. Off by default: a part's level comes from its
  **modulators**. Each part turns its own on (`low_pass_gate = true`).
  _Avoid_: LPG, vactrol.
- **Aux output** (ADR 0021) — a **model**'s second output, a
  variant of its main sound. A **part** crossfades between the two (`aux`).
- **Send** — one of the synth's two shared processors, **reverb** or
  **delay**, that every synth voice feeds by its own level. There is one of
  each for the whole synth, and both return in stereo over the mono dry
  mix. Only synth voices reach them: sampled sound effects and streamed
  music don't.
  _Avoid_: effect (hitstop, shake, flash or slow-mo), FX, insert, bus
  effect.
