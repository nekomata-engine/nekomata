# Changelog

Release history for nekomata, generated from Conventional Commits by
[git-cliff](https://git-cliff.org) (`just changelog`); do not edit by hand.
Pre-fork history (upstream usagi releases through 1.1.0-dev) lives in
`git log` and the upstream repository.

## [2.1.0] - 2026-12-14

### Added

- **menu:** neko.menu_item replaces an entry with the same label
- **reload:** keep module tables across live reload so existing objects run edited methods
- **dev:** skip a live reload when a changed file doesn't compile
- **update:** name the backup after the replaced version and keep only the latest
- **build:** build the engine as nekomata-jit on LuaJIT
- opt a game into LuaJIT with lua_vm and hand off to nekomata-jit
- **export:** refuse luajit games that don't compile on Lua 5.5
- report LuaJIT-only syntax in dev for luajit games
- give luajit games one portable standard library on both VMs
- **export:** fuse luajit games onto the LuaJIT runtime templates
- **examples:** check the LuaJIT dev loop and compare catmark across Lua VMs
- **examples:** add a benchmark ramp to catmark
- **examples:** start catmark's benchmark ramp with B
- **examples:** ramp catmark to 500,000 cats in 10,000 steps
- **examples:** add 10,000 or 500 cats per press in catmark
- **examples:** drive catmark from the action buttons
- **tools:** add a Patches tab that plays patch files
- **tools:** edit and save patches with the shared encoder widget
- **tools:** rename a patch and rewrite its pattern links
- **tools:** rename the selected patch with F2 in the Patches tab
- **tools:** lay out the patch editor as a colour screen over encoder banks
- **tools:** play a patch at any note from a two-octave QWERTY piano
- **tools:** add a master volume encoder to the tools window header
- **tools:** add presets, Randomize, Mutate and field locks to the patch editor
- **tools:** lock each patch field from its drawing on the screen
- **tools:** stop the patch editor playing on every edit
- **tools:** play the patch after Randomize and Mutate
- **api:** add anim.frame and anim.events for playing animations
- **tools:** add the animation document and timeline geometry
- **tools:** find a sprite index's cell on the sheet
- **tools:** reload the sprite sheet when sprites.png changes
- **tools:** add a read-only animation editor tab
- **api:** add anim.player to play animation files with your own dt
- **tools:** edit animation frames in the animation document
- **tools:** edit and autosave animation files in the animation editor
- **tools:** add, rename, duplicate and delete animations in the document
- **tools:** manage animations and animation files in the animation editor
- **tools:** show a resize cursor on animation frame edges
- **tools:** even out animation frames at a preset frame rate
- **tools:** add animations from a row at the end of the table
- **tools:** open and play pattern files in a Patterns tab
- **tools:** write notes, rests and ties in the pattern editor's edit mode
- **tools:** reload linked patches into the playing pattern when they change
- **tools:** insert, delete, transpose and set the track end in the pattern editor
- **tools:** set a pattern's bpm, steps per beat and loop
- **tools:** turn the pattern editor's header encoders
- **tools:** select, copy, paste and loop steps in the pattern editor
- **tools:** transpose and set the track end over a pattern selection
- **tools:** set and interpolate step volumes in the pattern editor
- **tools:** add, rename, remove and relink pattern tracks in the pattern document
- **tools:** create patterns and add, rename, mute, solo and remove tracks in the Patterns tab
- **tools:** select a cell range in the pattern editor by dragging the mouse
- **tools:** change a selection's step volumes and select tracks with Ctrl+A in the pattern editor
- **tools:** pick, add and delete patterns from a dropdown in the pattern editor
- **tools:** lengthen pattern tracks by mouse and bring back the steps Ctrl+E cut
- **tools:** switch mode and octave by mouse in the pattern editor header
- **tools:** lay the pattern editor's header out as one uniform toolbar
- **tools:** keep the pattern editor's steps per beat a whole number
- **tools:** reorder the tools window's tabs
- **tools:** move a pattern onto the new grid when its steps per beat changes
- **tools:** set the pattern editor's piano octave with a knob
- **tools:** redo in the pattern editor with Ctrl+Shift+Z
- **audio:** start pattern notes on the exact sample of their step
- **touch:** add an opt-in touch stick that feeds input.stick(2)
- **examples:** show every touch button in input_test
- **pattern:** a tie's step volume changes the held note's volume
- **tools:** toggle per-step slide in the pattern editor
- **pattern:** edit step volumes on ties in the pattern editor
- **examples:** add a band example that plays pattern and patch files

### Fixed

- **reload:** objects spawned between live reloads pick up later edits too
- **menu:** neko.menu_item works at the top level of the main script on first load
- **examples:** keep jumper's music playing across live reloads
- **install:** install to ~/.local/bin and fix the Windows installer
- load Lua files that start with a UTF-8 BOM or a # line
- keep the file name in Lua errors from deeply nested games
- **export:** run the dialect check in the luajit export gate
- keep LuaJIT-only modules out of luajit games and let them require bit
- decide a game's Lua VM in one place and run a lua55 game's main.lua once
- **install:** install nekomata-jit next to nekomata on Linux x64 and Windows x64
- hand a luajit .neko bundle to nekomata-jit on nekomata run
- report Lua 5.5-only syntax in a luajit game
- read lua_vm only from _config()
- fetch nekomata-jit only for luajit games
- name every platform that runs a luajit game on Lua 5.5
- only dialect-check the files a luajit game loads
- **examples:** give the luajit example its own folder
- **ci:** skip builds for docs-only PRs when main has moved on
- **tools:** open a patch file that isn't plain data read-only
- **tools:** roll the envelope shape in Randomize unless it is locked
- **tools:** tidy the patch editor's hint, value readout, text box and trace
- **pattern:** play per-step slide
- **pattern:** retrigger a note a sliding tie didn't glide to
- **anim:** refuse an events range over 10000 loop cycles instead of hanging
- **tools:** size tab buttons to their labels so the Anim tab fits
- **tools:** draw animation editor sprites at a whole-number scale
- **tools:** use dark text on a selected animation frame block
- **tools:** widen the animation preview speed toggles
- **tools:** make the animation editor's action buttons readable
- **tools:** show the selected animation's time within its pass
- **tools:** make the selected animation row stand out
- **tools:** make text boxes being typed in readable
- **tools:** open the animation name box where the Add button sits
- **tools:** mute and solo tracks in the pattern editor's looped preview too
- **tools:** let the step volume encoder turn in the pattern editor's play mode too
- **tools:** undo in the pattern editor's play mode too
- **tools:** play pattern editor edits on the next step of a running preview
- **tools:** name new pattern tracks so they can be renamed, and keep the name box to valid characters
- **tools:** shift the pattern editor's piano octave with [ and ], as in the patch editor
- **tools:** space the pattern editor's header knobs so their labels don't overlap
- **tools:** show the master volume only on the tabs that play sound
- **tools:** keep the pattern grid's border over the rows past a track's end
- **tools:** open a tools tab only on a click that starts on it
- **tools:** centre the pattern editor's bpm and steps per beat knobs on their defaults

### Changed

- **session:** run the live reload script step without a window
- **reload:** name live reload sources, share the meta-stub skip and tidy reload tests
- list the platforms with LuaJIT in one place
- name LuaVm by one path
- open a source project's files once for the Lua VM hand-off and the session
- let the hand-off decision skip reading lua_vm on nekomata-jit
- **synth:** move the synth options reader beside PatchOpts
- **tools:** build editor patches with synth.sfx's own options reader
- **tools:** give each patch field its own colour
- **tools:** share the patch file listing and harden test cleanup
- **tools:** extract the sheet view from the tilepicker
- **tools:** let the restricted loader read plain data only
- **anim:** name the frame and named-animation types after the glossary
- **anim:** keep the rules for a valid animation in the anim core
- **tools:** pass the sprite sheet and track row to draw_track as structs
- **tools:** drop Revert from the animation editor
- **tools:** gate the preview's registry hooks on desktop and share their track lookup
- **tools:** share the Lua-name check and drop a stale allow in the pattern document
- **tools:** keep each pattern editor knob's label, sweep and default in one table
- **tools:** call the pattern editor's grid a pattern grid, as the glossary does
- **tools:** play the whole pattern through the same helper as the selection loop
- **tools:** move the pattern editor's preview playback into its own module

### Documentation

- give the repo a proper README and call the manual NEKOMATA_MANUAL.md
- **glossary:** add Module, prefer "live reload" over "hot reload"
- **manual:** spell out the rules for scripts that live reload cleanly
- **init:** state the live reload rules in the new-project template
- explain that classes keep their identity on live reload only in their own module
- **manual:** describe reset as rebuilding the Lua state from scratch
- **pattern:** show a pattern example that keeps playing across live reloads
- call it live reload in code comments and the API stubs
- **style:** document Capitalized module and class tables as the exception to snake_case locals
- bring LuaJIT back as an opt-in Lua VM (ADR 0012)
- triage IDEAS.md and define the camera
- explain why LuaJIT template cache ids differ from release asset names
- explain why the Lua VM feature guards name cargo features directly
- say the luajit example draws its frame time on screen
- **examples:** record catmark on both Lua VMs
- design the patch and pattern editors for synth authoring
- rename parameter lock to step volume
- design the animation editor and animation files
- decide what a per-step slide plays
- **adr:** describe the animation player's update as returning the events crossed
- **examples:** point the images example to anim.player for sprite-sheet animation
- **manual:** note that animations index the sprite sheet only
- **manual:** document the Patches, Patterns and Anim tools
- **agents:** list all seven tools window tabs
- **readme:** list the patch, pattern and animation editors
- **release:** check every tools tab and the tools screenshot at release
- **manual:** show the Patterns, Patches and Anim tabs in screenshots

### Tests

- pin whole-number floats wherever the engine takes an integer
- set up the engine API for a lua55 game with one helper
- add a headless catmark benchmark for both Lua VMs
- **audio:** share one lock for tests that drive the global engine
- **tools:** open the example animation file in the animation document
- **anim:** check an animation removed by a re-saved file fails loudly in a playing player
- **anim:** run the animation example test on LuaJIT too
- **tools:** check a note written on a rest sounds in the running pattern preview

### Chores

- skip the heavy jobs for examples-only changes and just check every example parses
- **art:** generate the GitHub organization avatar with just cat-art
- start 2.1.0-dev
- run clippy and tests on the nekomata-jit build too
- format the nested-path error test
- cargo fmt src/assets.rs
- **release:** build and publish the LuaJIT runtime templates
- drop test patches committed by mistake
- drop test patches and pattern committed by mistake

## [2.0.0] - 2026-12-11

### Added

- **gfx:** **Breaking:** letter spacing in gfx.text_ex and neko.measure_text (add a trailing 0 to existing text_ex calls)
- **android:** add pc= and fault= to crash lines in error.txt
- **util:** add `util.ease` easing curves (sine, circ, expo)
- set the frame cap with _config().max_fps on desktop and Android
- **web:** honour max_fps in the browser
- **input:** **Breaking:** add BTN4, L1, L2, R1, R2 and SELECT; LB/RB no longer fire BTN1/BTN2 and west no longer fires BTN3
- **input:** read analog sticks with input.stick(n)
- **pause:** remap every action from the pause menu on keyboard and gamepad
- **touch:** add BTN4, L1, L2, R1, R2 and SELECT touch overlay buttons
- **input:** read analog triggers with input.trigger(n)
- **input:** **Breaking:** one keyboard key per action (WASD, J/K/L/;, U/7/O/9, Tab); arrows, Z/X/C/V, Q/E, I and 1/3 no longer fire actions
- **input:** the arrow keys aim stick 2 on keyboard and navigate the pause menu

### Fixed

- **input:** count a trigger as held only once it fires L2/R2
- **pause:** undo a Pad Config capture with a stick click
- **examples:** lift bottom-line hints clear of the screen edge and name the new keys in comments

### Changed

- **web:** drop ASYNCIFY, shrinking nekomata.wasm by about 900 KB
- gate frame_pacer to web and tests instead of allowing dead code
- **input:** resolve action bindings from a sampled controller frame
- **input:** read raylib once per frame and share the analog fallback

### Documentation

- point the Windows zlib reference at check.yml and add the platforms run to Release Prep
- record the batch-6 decisions on the remaining rlyrvra/usagi gaps
- note in ADR 0002 that the batch-6 amendment drops ASYNCIFY
- document the Based-on: usagi trailer for re-implemented upstream features
- reflow the examples/text.lua header comment
- list every input action and note triggers without an analog axis
- **examples:** show all 13 actions, both sticks and both triggers in input_test
- document the one-key-per-action keyboard layout and arrow-key stick 2
- give J as BTN1's keyboard label in the input.mapping_for example

### Tests

- **web:** add a headless browser smoke test that checks the first sound plays

### Chores

- **android:** relaunch the smoke-test app if it is paused before boot
- run macOS, Windows and Linux arm64 checks on demand, not on every PR
- run the web smoke test after the web build
- **web:** give headless Firefox software WebGL in the web smoke test
- **web:** run the smoke test's Firefox headed under Xvfb

## [1.3.3] - 2026-12-10

### Fixed

- **deps:** vendor apk to drop zip 0.6 and rsa 0.7

## [1.3.2] - 2026-12-10

### Fixed

- **release:** stop a stale release wizard before it pushes
- **audio:** keep streamed music playing while the window is hidden

### Documentation

- keep rlyrvra/usagi as an experimental fork and nekomata small

### Chores

- start 1.4.0-dev
- **release:** suggest the open issues a release refers to

## [1.3.1] - 2026-12-10

### Added

- **android:** pause audio off screen and show the touch overlay from the start

### Fixed

- **android:** keep one game instance per process
- **audio:** retry starting the audio device when it opens but doesn't start

### Chores

- **examples:** make the synth examples playable on a touch screen
- **android:** find the SDK in Android Studio's default folder
- **release:** release through PRs and refuse a foreign release tag

## [1.3.0] - 2026-12-10

### Added

- warn in dev mode when a require path's letter case differs from disk
- let gfx.text and gfx.text_ex draw numbers, booleans and nil
- **web:** add a `?verbose` query param for diagnostic logging
- **web:** exported pages are titled with the game's name
- universal macOS builds for Apple Silicon and Intel
- **input:** add input.mouse_over(x, y, w, h) for game-space hover checks
- open the window at a display-relative integer scale
- initial_fullscreen _config field and a --fullscreen launch flag
- running nekomata with no arguments opens a drop window
- **pause:** show confirm and back bindings in the pause menu
- **pause:** Backspace backs out of the pause menu like Esc
- **config:** **Breaking:** pause the game while its window is unfocused
- add neko.IS_RELEASE, the inverse of neko.IS_DEV
- nekomata init creates sfx, music, and data folders
- **font:** bake arrows, math, box-drawing, geometric and symbol glyphs
- only run the GIF recorder in dev mode
- **sfx:** add sfx.stop, sfx.stop_all and sfx.is_playing
- **gfx:** plain draw calls take an optional trailing alpha
- port upstream usagi up to 44c0d3e (batch 1) (#44)
- draw PNGs from an images/ folder by name with gfx.img
- show live values in the debug overlay with neko.debug.set/get
- **Breaking:** remove the `nekomata loveify` command and the Love2D shim
- **examples:** catmark shows its frame time and records a sprite baseline
- **gfx:** draw a sprite batch with gfx.spr_batch
- **gfx:** draw an extended sprite batch with gfx.spr_batch_ex
- **input:** read every finger on a touch screen with input.touch
- **examples:** add a touch example that draws each finger with its index
- **input:** add on-screen touch buttons with _config().touch_buttons
- **examples:** show the touch overlay in the touch example
- **input:** pause, navigate and resume the pause menu by touch
- `neko.PLATFORM` reports "android" on Android builds
- **android:** build the engine as `libnekomata.so` for Android
- **android:** log "session ready" once an Android game is up
- **export:** export Android games as a debug-signed APK
- **export:** release-sign Android APKs with a PKCS#12 keystore
- **export:** fetch the Android template like the other targets
- **android:** keep save data, settings and remaps across app launches
- **android:** report crashes and boot errors in logcat, error.txt and on screen
- **android:** set the APK's version, orientation and launcher icon from _config()
- **android:** run games full-screen with the system bars hidden
- **android:** send Lua print output to logcat

### Fixed

- cap the frame dt at 0.1s so a stalled frame doesn't jump the game
- raise a catchable Lua error when a data file is missing
- warn when sprites.png is too large for the GPU
- declare util.remap in the Lua API stubs
- neko.GAME_W, GAME_H, SPRITE_SIZE and elapsed report live values
- **input:** update sola-raylib to 6.4.1, fixing gamepads in web builds
- use OpenGL ES 2.0 for Linux ARM builds
- **web:** right-clicking the game no longer opens the browser menu
- **web:** Clear Save in the pause menu now deletes saved data
- **input:** ignore gamepads while the game window is unfocused
- pixel_perfect no longer drops to 1x at fractional display scales
- **pause:** draw pause menu outlines crisply at fractional scales
- **pause:** close the pause menu when resetting with F5 or Ctrl+R
- **web:** suspend audio while the browser tab is hidden
- **loveify:** refuse a destination inside the source project
- **sfx:** use sound aliases for voice pools to cut memory use
- **gfx:** semi-transparent drawing no longer renders too dark
- reset rebuilds the game's Lua state from scratch, and sfx works in _init
- record a non-boolean initial_fullscreen as a _config error
- **web:** block the context menu on the canvas only
- the drop window no longer crashes when a drop carries non-UTF-8 bytes
- mashing F5 or Ctrl/Cmd+R now triggers one reset instead of a pile-up
- **debug:** neko.debug.set and get reject a non-string key with a clear Lua error
- **gfx:** word a bad sprite batch position like other argument errors
- **api:** reject out-of-range integer arguments in the Lua validator
- **web:** stop touches on the game from scrolling or zooming the page
- **input:** hide the release of an input swallowed by the pause menu
- **input:** only a finger landing on the pause button opens the pause menu
- **web:** fill the page with the canvas so touch buttons fit portrait phones
- **pause:** name the on-screen buttons in the pause menu hint for touch players
- **web:** stop a phantom touch point when more than 8 fingers are down
- **web:** let a waiting ninth finger take a freed touch index without another touch event
- **android:** keep sound working when Android restarts the game's activity
- **export:** refuse an Android template that is missing an ABI
- **export:** stop an Android export on a bad version or orientation
- **export:** give Java-keyword game ids a valid Android package name
- **export:** wipe the decrypted Android signing key after use
- **android:** keep tombstones for native crashes and drop the crash trigger from games

### Changed

- build a game's Lua state in one windowless function
- **gfx:** copy the frame back from the GPU only once a game calls `gfx.get_px`
- gate native-only window sizing and launch fullscreen off web
- **examples:** share one mouse-in-game check in the mouse example
- **web:** stop sleeping 12 ms every frame and prefetch the game bundle
- **images:** share one texture lookup across the gfx.img draw calls
- **vfs:** list images/ PNGs in one place for names and the reload manifest
- generate a fixed-arity argument validator per API binding
- **gfx:** keep sprite batch arg specs with the other gfx specs and import fallible
- **gfx:** share one sprite batch body across its four registrations
- name the finger tracker's per-index state after fingers, not slots
- spell an input action's bitmask bit in one place
- label the touch overlay's face buttons explicitly
- let the touch overlay draw itself
- **examples:** read the touch example's face buttons from one list
- build the engine as a library crate with a thin `nekomata` binary
- **android:** gather the Android modules under src/android/
- gate desktop-only code instead of allowing dead code on Android
- **android:** spell the APK and template layout in one place
- **android:** handle missing JNI functions the same way in immersive mode

### Documentation

- record the plan to join the rlyrvra/usagi fork
- name zeafy's GitHub account in ADR 0007
- ADR 0007 no longer requires a review to merge (#26)
- plan the upstream usagi port and keep _config (#27)
- name gfx.COLOR_TRUE_WHITE as the no-op tint for spr_ex and sspr_ex
- document the 8192px sprites.png limit in the _config reference
- restore the music API doc comment onto register_music_api
- gamepads are ignored while unfocused regardless of pause_on_focus_lost
- **export:** describe the macOS target as universal in --help
- record the batch-2 porting decisions
- **examples:** name the magic numbers in the debug and images examples
- document neko.debug.set/get and the debug overlay
- **examples:** catmark records p99 and average baselines side by side
- record batch-3 decisions for batching and performance
- keep Lua 5.5 as the only Lua after measuring LuaJIT (#55)
- **examples:** update catmark baselines for the generated validators
- record batch-4 touch input decisions
- decide the library-crate layout for the Android port (ADR 0009)
- document the Android toolchain and symbol audit
- explain exporting, sideloading and itch.io for Android games
- point Android exporters at the version, orientation and icon fields
- describe the Android port in CLAUDE.md's architecture notes

### Tests

- cover a reset closing the pause menu
- pin the Lua argument validator with an equivalence table
- **api:** move the validator equivalence table into its own file

### Chores

- start 1.3.0-dev
- accept commas and # in the release wizard issue list (#24)
- point repo addresses at nekomata-engine/nekomata
- skip build and test jobs for docs-only changes (#25)
- drop an orphaned comment from .gitignore
- **android:** add a symbol audit for the Android library
- build and audit the Android library on every PR
- **android:** assemble a local Android export template
- **release:** publish the Android template and a demo APK
- verify the Android NDK download against Google's checksum
- make the NDK install script executable
- **deps:** regenerate third-party licence notices

## [1.2.0] - 2026-12-07

### Added

- open-source relicence, full manual in init, cat art and diverge follow-ups (#17)
- **export:** ship license notices in every export zip (#22)

### Fixed

- **tracker:** align Status/Blocked-by vocab with ralph fs picker
- **deps:** patch RustSec advisories (zip 9, rustls, serde_json, libz-sys) (#4)

### Documentation

- removed fork obsolete doc
- remove obsolete quickstart video and playlist links
- add issues for syncing version references, automating changelog, pruning README_DEV, and extending glossary
- add initial ideas for audio, video, ECS, entity management, events, physics, UI, and scene management
- updated ideas doc
- **changelog:** add synth and pattern sequencer entries (#3)
- rename CONTEXT.md to GLOSSARY.md for mattpocock-skills v1.3.2 (#8)
- **agents:** move issue tracker from .scratch to GitHub Issues (#9)
- licence ADR, catmark rename, custom font keyword fix (#21)
- re-record demo screenshots with the nekomata title

### Chores

- remove Homebrew formula and tap tooling
- **deps:** bump tar from 0.4.45 to 0.4.46 (#2)
- added ralph ACTIVE feature tracking
- fix ralph
- **branding:** sweep upstream identity refs
- ignore ralph active feature
- remove inherited usagi website, relocate install scripts and images (#5)
- enable mattpocock-skills plugin at project scope (#7)
- source mattpocock-skills from upstream marketplace [skip ci]
- disable bundled skills at project scope [skip ci]
- add an interactive release checklist script (#23)
- **deps:** regenerate third-party licence notices

## [1.1.0] - 2026-06-04

### Added

- **sfx:** audio-thread callback synth engine
- **seq:** step sequencer on the synth engine
- **pattern:** make envelope shape explicit, drop sustain inference

### Fixed

- **pattern:** tag dispatched voices with owning pattern id
- **bundle:** correct bundle extension to .neko (was .nekomata)
- **font:** re-bake bundled monogram.png with nekomata-font zTXt keyword
- **release:** stop staging deleted UNLICENSE file

### Changed

- **audio:** **Breaking:** separate synth namespace and simplify seq bus logic
- rename seq to pattern for clarity
- move progress.txt to usagi-agent-config
- unify patch pipeline on PatchOpts/resolve()
- move audio dispatch into pattern_registry::advance
- rename engine usagi -> nekomata

### Documentation

- drop symlink/agent-config-repo references
- add FORK.md recounting the divergence rationale

### Chores

- remove progress.txt from version control
- exclude progress.txt symlink from git tracking
- remove one-time migration script
- diverge from usagi — sever upstream, relicense private
- absorb usagi-agent-config into the repo
- clean slate — drop upstream contributing/license remnants
- regen THIRD_PARTY_LICENSES with proprietary header
- **release:** prep v1.1.0 release artifacts
