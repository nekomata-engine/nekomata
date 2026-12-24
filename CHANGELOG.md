# Changelog

Release history for nekomata, generated from Conventional Commits by
[git-cliff](https://git-cliff.org) (`just changelog`); do not edit by hand.
Pre-fork history (upstream usagi releases through 1.1.0-dev) lives in
`git log` and the upstream repository.

## [4.0.0] - 2026-12-24

### Added

- **synth:** `synth.space("cave")` switches the reverb and delay to the space in `sends/cave.lua`, and `synth.space()` goes back to `sends.lua`
- **tools:** the Sends tab picks a space, and the whole tools window plays through the one open there
- **synth:** live reload covers every space: saving the playing one applies at once, and added or removed `sends/*.lua` files can or can't be switched to
- **tools:** the Sends tab's New, Rename and Delete create, rename and delete spaces
- **tools:** the song and phrase screens show the space heard as SPACE in their headers, and a click on it opens the Sends tab
- **songs:** phrase steps get three command columns, with `ARC` shaping the arpeggio and `PVX` a fast, deep vibrato
- **tools:** the song editor's CLEAR UNUSED removes the chains and phrases the song grid doesn't reach, in one undoable edit
- **songs:** `Ctrl+I` on the phrase screen ramps the volume or the command column under the cursor
- **tools:** hovering an instrument encoder names its field, and a dragged encoder holds the mouse with the cursor locked until release
- **synth:** instruments pan left and right, moved by synth.set_pan and the PAN step command
- **init:** new projects get agent guidance in NEKOMATA_AGENTS.md, reached from AGENTS.md and CLAUDE.md
- **init:** agents in a game project coach or write code, as the developer picks in their first session
- **cli:** nekomata check runs a game without a window and fails on its first error
- **tools:** the number keys no longer switch tabs in the tools window; click a tab to switch
- **songs:** the SRV and SDL step commands set how much of a step's voice feeds the reverb and the delay
- **presets:** the pad and orchestral factory presets, the choirs, and the ambient demo's bell and mallet carry reverb and delay send levels
- **tools:** the instrument editor's Play button, left of Delete, plays the instrument at its freq as synth.sfx does; Space is its shortcut
- **tools:** the Sheet tab flips, turns, recolors, clears and resets a cell, saved as cell edits in sprites/edits.lua that the sprite sheet applies on every platform
- **util:** util.state_machine runs a table of named states on any object, which keeps only its state's name, so edited states run after a live reload
- **song:** **Breaking:** HOP ends its phrase and starts the next one at step xx, as on the M8; HOPFF stops the track
- **tools:** the song overview follows HOPs, ending a phrase's block at its HOP, starting the next on its step, and ending a lane at HOPFF
- **migrate:** nekomata migrate lists the song files whose phrases use HOP, which now ends the phrase, so you can check how they play
- **tools:** the instrument editor's Dup copies the open instrument and starts renaming it (#412)
- **song:** rows line up in time and carry loop start, loop back and stop markers
- **tools:** the song editor sets loop start, loop back and stop on a row (Ctrl+L, Ctrl+B, Ctrl+E or a click), and its LOOP field goes
- **song:** song.play takes a row, song.jump changes section on the beat, and song.row reports the row
- **song:** **Breaking:** nekomata migrate turns a song's loop into a loop back on its last row, and song.compile refuses loop
- **tools:** the song overview lines its rows up in time and brackets loops, and the song editor's cursor follows loop backs and jumps
- **palette:** palette/edits.lua recolors, reorders, adds and deletes palette slots, and the sprite sheet, images, cls, tints and pixel reads follow it
- **tools:** the palette editor tab recolors a slot by hex field or R, G and B encoders, saving to palette/edits.lua so the running game follows, with undo and reset to source color
- **tools:** the palette editor previews one sheet cell before and after your palette changes, marking off-palette pixels; arrows step through the cells that draw something, and a click on a pixel selects its slot
- **tools:** the palette editor adds, inserts, deletes and reorders slots (drag a swatch or Alt+←/→), keeping the art and the sheet's cell edits on the same colors
- **tools:** drop a palette file (.hex, .gpl, .pal, .txt or .png) on the palette editor to import it by position, recoloring the art slot by slot as Pico-8 does
- **android:** the audio thread asks for a fast enough core with a performance hint (API 33+)
- **bench:** `just bench-android` also measures the voice budget pinned to the slowest cores and unpinned, in 4 ms buffers
- **anim:** an animation player's done(name) and playing(name) ask about one animation by name, so a game no longer pairs done() with a check of p.name
- **synth:** an instrument part can play a sample, `sample = "kick"` playing sfx/kick.wav in the synth's mixer, on its song step and through the sends
- **synth:** synth.is_playing(id) tells whether a voice still sounds, from the synth.sfx or synth.music call until it runs out, is stolen or is released to silence
- **synth:** the synth plays up to 32 voices at once, up from 16, so sound effects from samples can share it with songs
- **synth:** a sample part can cut its sample into slices, `slices = N`, and the note picks which one plays
- **synth:** a sample part's `degrade` lowers its sample rate for a lo-fi crunch, and modulators aim at it with `synth.DEGRADE`
- **migrate:** nekomata migrate turns each sfx/*.wav into a sample instrument and sfx.play calls into synth.sfx
- **tools:** in the instrument editor, a part can play a sample from sfx/, and the screen draws its waveform
- **synth:** sample parts loop, reverse and ping-pong over a start, loop start and length
- **tools:** the instrument editor sets a sample part's play mode, start, loop start, length, slices and degrade, marked on its waveform
- **synth:** **Breaking:** the `sfx` namespace goes: a .wav sound effect is an instrument with a sample part, and `sfx.*` calls fail naming `synth.sfx` and `nekomata migrate`
- **song:** step commands STA, LOP, LEN, DEG, SLI and PLY set a sample part's controls from a song step
- **tools:** Esc asks "Close the tools window?" before closing it: Enter closes, Esc stays
- **tools:** **Breaking:** the tools window drops its Jukebox tab and opens on the instrument editor; it no longer plays the music in music/
- **tools:** the instrument editor's samples list plays samples as you browse it with Up/Down or clicks, and gives one to the part only on Assign or Enter
- **synth:** each part of an instrument can have its own pan, added to the instrument's
- **tools:** the animation editor starts renaming a new file and a duplicated animation at once (#403)
- **tools:** the Song tab's header has < and > buttons that switch song files, and a file that isn't a song says why the screen is empty
- **tools:** the palette editor sets a color by hue, saturation and value or by lightness, and L shows the swatches in greyscale to check a ramp
- **synth:** degrade works on model parts, so synthesized drums can play at an early sampler's low rate
- **presets:** punchier kick and clap, brighter hats, and two lo-fi drum machine kicks
- **presets:** more drum machine kicks, snares and a darker clap
- **synth:** synth.RIDE, a ride cymbal with a clear ping over a wash that darkens as it rings
- **tools:** crash and hi-hat presets that bring a stand-in sample to replace with your own recording
- **tools:** the song editor renames the open song file with Ctrl+Shift+R or a click on its name, and starts renaming a new one at once (#479)
- **tools:** Shift+click in the palette editor makes a color ramp between two slots
- **tools:** the song editor deletes the open song file with its Del button or Ctrl+Shift+Delete, on a second press (#484)
- **synth:** modulators can aim at synth.PAN, moving their part's pan (#366)
- **synth:** a panned voice's delay echoes come from its own side at delay width 0
- **site:** a website with a playable manual and a community shelf
- **site:** publish the website at nekomata-engine.github.io
- **tools:** add 43 game sound effect presets
- **tools:** add the fx_punch preset and a sharper fx_gunshot
- **input:** local versus and co-op, each player on their own gamepad or keyboard

### Fixed

- **sends:** the sends reader is desktop and test code, so web and Android builds stay warning-free
- **spaces:** a sends/default.lua is skipped with a warning, since `default` names the default space
- **tools:** a space the Sends tab fails to delete stays open and playing
- **tools:** the Sends tab's warnings about a space name its own file, not sends.lua
- **tools:** the Sends tab's picker scrolls, so every space can be opened however many there are
- **tools:** Bounce's wet render reads sends.lua again after merging main
- **examples:** the band's hat is heard in the mix: louder, with a longer decay
- **init:** the agent guidance names every command, lints at the level that shows lowercase-global, and refresh reports seeded files as kept
- **cli:** nekomata check times each callback, and a pcall can't swallow its timeout
- **presets:** the dark drone no longer clips the ambient demo, and the slow pads play as loud as the other pads
- **tools:** a voice the instrument editor's Play button holds lets go even when a rename starts mid-hold, and Play locks like Delete under a picker
- **tools:** a voice held by Space, Play or a piano key lets go when you open another tab, instead of sounding on
- **tools:** the Sheet tab opens an edits file with an entry it can't read read-only, so a save never drops it
- **util:** a state machine's exit may change another owner without lifting its own guard, and an exit that raises no longer blocks its owner's next change
- **song:** song.row and song.position give nothing for a song that was never played
- **song:** the row-marker refusals count rows from 0, as the song grid and song.play do
- **tools:** played from the top, the song overview follows a loop back once, so the loop's first repeat shows
- **migrate:** every run lists every song's uneven rows, names the songs that used to loop with no `loop` and now stop, and the songs it couldn't check
- **palette:** off-palette pixels and duplicate palette.png colors warn without palette edits too, palette.png keeps to 256 slots, and the palette editor's preview marks and selects pixels by their own slot
- **song:** the first song a game plays reports its start row from song.play, so a game polling song.row each frame no longer sees it as not playing until the mixer catches up
- **tools:** the song overview's ruler times snap to whole pixels, so a label on a bar at a half-pixel x (chorus's 0:06) no longer comes out with a mangled first digit
- **tools:** bounce plays a sample instrument's sample instead of bouncing silence, and never overwrites the sample it plays
- **migrate:** list every sfx use it leaves, and every wav it can't name an instrument after; setting an sfx field raises like reading one
- **bench:** the voice budget check holds its 16 voices again: each new note takes the oldest voice's place, where under the 32-voice limit it added one
- **tools:** a click in the animation editor's file name box no longer presses the Rename or Delete button under it
- **tools:** the animation editor's last row answers the first click on its loop/once, ren, dup and del
- **tools:** double-clicking a block on the animation editor's last visible row opens its event name
- **palette:** **Breaking:** palette slots always draw opaque; a palette.png slot's alpha is ignored with a warning
- **tools:** the song editor waits for a turning knob before it makes or renames a song file, and long names in any script show in its name box (#479)
- **tools:** a color ramp keeps the remembered hue of the slots at its ends
- **site:** games on the website play on touch screens
- **site:** the cat starts Rooftops on the roof, not above it
- **site:** the logo has no square behind it
- **site:** Rooftops starts faster and keeps speeding up
- **site:** Rooftops takes a jump pressed just before landing
- **site:** every lantern in Rooftops can be collected
- **examples:** the playdate example's shader works on web and Android

### Changed

- **spaces:** a Space type replaces Option<&str>, each space's settings keep their mtime, and the spaces' tests share one helper module
- **song:** one home for row markers, loop starts, HOPFF and a song's row check
- **bench:** nekomata-synth-bench --model NAME runs one model's busiest scenario, for profiling it on a phone
- **synth:** modulators step once per 12-sample block and ramp across it, so envelopes and LFOs cost a fraction of what they did on slow phone cores
- **synth:** each part renders a block at a time through its ramps, tone and filter, so the mixer costs less on slow phone cores; song steps still start on their exact sample
- **synth:** PARTICLE runs its six band-passes side by side and its diffuser without bounds checks, so it costs less on slow phone cores
- **synth:** ADDITIVE shares one phase and one harmonic series between its banks and runs each harmonic across the block, so it costs about 40% less on slow phone cores
- **synth:** WAVETABLE reads its eight neighbouring waves side by side, so it costs less on slow phone cores
- **synth:** FORMANT computes its two grainlets' shared window once a sample and reads its sines without a general wrap, so it costs less on slow phone cores
- **synth:** ADDITIVE works out its harmonic levels a stage at a time and ramps them without a buffer, so it costs about 40% less again on slow phone cores
- **synth:** STRING skips its strike filters between notes, so it costs about a quarter less; it sounds exactly as before
- **bench:** just bench-android fails when the voice budget pinned to the slowest cores, in 192-frame buffers, is over the slow-core budget (80% mean, 100% p99); the unpinned run stays report only
- **samples:** bounce reads sample files and words their errors as the game's sample bank does, and a headless link's bank no longer leaks a mixer
- **samples:** a sample part's controls and their defaults live in one place, and the engine and the instrument editor share what counts as a part shaping its own decay
- **samples:** which modulator destinations move a sample part or a model part is the engine's word, and a part's sound commands and modulators add up in one place
- **bench:** the voice budget check renders the budget, 16 voices of two parts, and a scenario of looping stereo samples; 32 is the voice limit
- **tools:** play_sample's dead-code expectation carries its reason
- **tools:** the samples picker keeps sample_stems, and play_sample drops its dead-code expectation now that the picker calls it
- **palette:** the ignored-alpha warning names its slots first, and stale palette comments are corrected

### Documentation

- **adr:** phrase steps get three command columns, adding ARC and PVX
- **adr:** a game switches between named sends spaces from Lua (ADR 0029)
- ADR 0029's spaces are marked built, ADR 0027 points to it, and the Sends tab's doc comments match its spaces
- **examples:** the band example switches between three spaces with BTN3, and its lead, pad, hat and coin send to the reverb and delay so the switch is heard
- **glossary:** define unused chains and phrases
- **glossary:** define the encoder, the tools window's dial that holds the mouse while dragged
- **adr:** instruments pan, and the synth's dry mix becomes stereo
- **adr:** ADR 0024 and the glossary know about pan, and the PAN row joins ADR 0023's table
- **adr:** ADR 0031 says a game places a sound with synth.set_pan, since the table synth.sfx takes is the instrument
- **glossary:** define the document model, a tools window editor's plain-data side
- **glossary:** a space's file is an editor file, which the Sends tab rewrites
- **meta:** the meta README names nekomata.lua and the binding modules it mirrors
- **agents:** project skills for engine work
- **glossary:** define a gesture, and say how a game names a space's file
- **meta:** the meta README's gfx example lives with the drawing closures in session.rs
- the coding standards name the sends tab's document model too
- **agents:** the project skills' facts match the code, with each editor's rules in its own file
- **manual:** the lowercase-global lint comes from lua-language-server's defaults, not the shipped .luarc.json
- **agents:** the writing-examples skill reads the game-side rules from the guidance nekomata init ships
- **glossary:** a part can sit to one side of its instrument's pan (#351)
- **glossary:** a modulator can aim at its part's pan (#351)
- **glossary:** the sends hear each voice after its pan, so a panned voice's echoes come from its side (#351)
- **adr:** parts pan, pan is a modulator destination, and the delay echoes from a voice's side (#351)
- **tools:** tighten the tab bar's comments after the number-key removal
- **adr:** ADR 0023's table gains SRV and SDL, now that the sends give the M8's send commands something to act on
- **manual:** SRV and SDL say how they hold through ties and glide on a tie, and the six sound commands' rules sit under them again
- **glossary:** an instrument file's frequency is the pitch synth.sfx and synth.music play it at; a song step plays its own note
- **manual:** the Instruments tab's screenshot shows the Play button and the new hints
- **synth:** the voice budget holds on Android's slow cores too, measured there in 4 ms buffers
- **adr:** the sheet editor flips, turns, recolors and clears cells through cell edits, leaving sprites.png untouched
- **adr:** samples become instrument parts and replace file sound effects
- **adr:** ADR 0034 says a state machine keeps only its state's name on the owner, so its states survive live reload
- **manual:** the tools window screenshots show the Sheet tab (#400)
- **examples:** scene_switching switches its scenes with a state machine, and a new state_machine example runs one player on two at once
- **manual:** the Instruments tab's screenshot shows the Dup button and its ^D hint (#420)
- ADR 0036 is built, a migrated one-shot pattern pads its shorter tracks with rests, and song docs say song cell
- **examples:** a new sections example plays a level song in sections, an intro, a calm loop, a combat loop and an outro, and switches between them on the bar with song.jump
- amend ADR 0033 for the palette editor, and bring the glossary, manual and CLAUDE.md up to date with the art compose
- **manual:** explain each topic once, and fix the pause keys, palette slot 0, a data path, the export targets and the fullscreen and _config notes to match the engine
- README and manual explain working with coding agents and the coach/code mode
- **manual:** the Song tab's screenshot shows the row markers, their keys and the overview following a loop back
- **adr:** note pikutracker's Nekomata Export in ADR 0013 (#440)
- **claude:** CLAUDE.md names the sample modules and no longer lists the sfx table
- **manual:** the tools window screenshots show the tab bar without the Jukebox
- **glossary:** lightness is how bright a color looks to the eye, from 0 to 100
- **manual:** the phrase screen and the Sheet tab have screenshots, and the arrangement screen's sits beside its text (#431)
- **manual:** the phrase screen's alt text uses the glossary's step volume and step command
- **synth:** the manual lists a part's pan wherever it lists a part's fields
- **glossary:** degrade covers model parts, and a model can be nekomata's own
- **adr:** nekomata adds models of its own where Plaits has none (ADR 0037)
- **adr:** the first model of nekomata's own is a ride, and crashes are left to samples (ADR 0037)
- **glossary:** a color ramp is a run of palette slots whose colors step evenly
- **manual:** the Palette editor section opens with a screenshot of the tab
- **adr:** propose how a song bounces to WAV files, whole or one per track
- **adr:** accept ADR 0038, songs bounce to WAV files
- **adr:** accept ADR 0039, the website is static and community items are files
- **site:** plainer text on the website
- **site:** the community tune is now the Jumper example's music
- **site:** picture for the Jumper tune
- **glossary:** define Player
- **adr:** accept ADR 0040, games read players and devices join by use
- **input:** say that Android keeps a gamepad's player number, and cap the versus ball
- **manual:** the Song tab's screenshots show the file buttons, and the pause menu's its confirm and back keys

### Tests

- **game:** an exported game switches spaces from Lua
- **tools:** an instrument is measured dry, so its send levels leave its level and pitch alone
- **tools:** an instrument's held parts are measured once they have swelled, so a slow pad reads at the level it plays at
- **synth:** the voice budget plays every voice through both sends, on desktop, web and Android

### Chores

- start 3.1.0-dev
- **release:** the wizard names all five screenshots and skips the push's second just ok
- cache the web smoke job's Ubuntu packages and Playwright browsers
- **synth:** import Fraction on every target, not only desktop
- just stand-ins regenerates the stand-in samples from the presets they are bounces of
- satisfy the lints Rust 1.101's clippy adds
- satisfy the lints Rust 1.101's clippy adds
- website and issue form changes skip the engine builds
- a PR that touches the website has to pass its tests

## [3.0.0] - 2026-12-19

### Added

- **gfx:** scroll the world with gfx.camera(x, y)
- **util:** follow a player with util.camera_follow
- **examples:** add a persistent Pico-8 camera() to the pico8 shim and scroll its example
- **util:** lay out rects with util.grid, util.vstack and util.hstack
- **util:** count down with util.timer and util.cooldown
- **synth:** play Mutable Instruments Plaits' virtual-analog model with synth.sfx({ model = synth.VA })
- **synth:** play a DX7 voice with synth.sfx({ model = synth.SIX_OP, dx7 = ... })
- **synth:** play Plaits' 2023 models: virtual analog with filter, phase distortion, wave terrain, string machine and chiptune
- **synth:** aim up to four envelopes at a voice's level, pitch, harmonics, timbre or morph with synth.sfx({ mods = ... })
- **synth:** play instruments of up to two parts from one synth.sfx call
- **pattern:** a pattern track plays a two-part instrument, gliding over the instrument's slide_ms
- **synth:** play seven more Plaits models with synth.sfx: WAVESHAPING, FM2, FORMANT, ADDITIVE, WAVETABLE, CHORDS and SPEECH
- **synth:** shape a model's sound with a filter, amp level, aux crossfade and low-pass gate
- **synth:** aim modulators at a model's filter cutoff, resonance and aux crossfade
- **synth:** LFO modulators, at a rate in Hz or synced to the pattern's tempo
- **synth:** play Plaits' noise and percussion models: swarm, filtered noise, particle, string, modal, bass drum, snare, hi-hat
- **synth:** let drums, string, modal and 6-op FM ring out their own decay when given no envelope
- **synth:** let the low-pass gate alone shape a plucked part, and skip it for drums, string, modal and 6-op FM
- **tools:** patch and pattern files can use every synth constant a game can
- **tools:** patch files hold two-part instruments: models, placement, tone, low-pass gate, modulators and a DX7 voice
- **synth:** a speech part speaks the author's own LPC-10 words, harmonics picking which
- **cli:** nekomata word encodes a WAV recording into an LPC-10 word file
- **tools:** instrument files keep a speech part's words as require links to word files, and the pattern editor plays them
- **tools:** the instrument document edits both parts, their models, tone and modulators
- **tools:** the patch editor edits instruments: both parts, any model, tone, gate and modulators
- instrument files live in instruments/, and `nekomata migrate` moves a project's patch files there
- **Breaking:** waveforms become models; run `nekomata migrate` in your project to move patch files to instruments/
- **tools:** the instrument editor shows a speech part's words and adds or removes them from the project's word files
- **tools:** the instrument and pattern editors reload an instrument when a word file it links changes
- **tools:** step harmonics through chords and words and name the pick in the instrument editor
- **tools:** open a knob's typed-value box with its value selected, so typing replaces it
- **instruments:** picking a model in the instrument editor loads its model init
- just measure-instrument prints an instrument file's peak, loudness and pitch
- **tools:** the instrument editor starts from factory presets, instrument files grouped by category, and New copies one into your project
- **presets:** ambient factory presets (pads, drones, bells, textures) and an ambient demo pattern
- **instruments:** factory presets for a rock band: kit, bass guitar, driven guitars, organs and electric piano
- **examples:** the presets example plays a rock demo made of factory presets
- **synth:** symphonic and voice factory presets (strings, brass, woodwinds, timpani, harp, choir)
- **examples:** the presets example plays a symphonic demo made of factory presets
- **instruments:** electro factory presets: analog-style kits, acid and sub basses, supersaws, plucks, an arp, explosion and power-up
- **examples:** the presets example plays an electro demo made of factory presets
- **examples:** in the presets example, BTN2 stops every sound and the demo
- **examples:** the presets example shows which demo plays and how far through it is
- **tools:** the instrument editor's Presets button opens the factory presets, which list their categories in capitals with the picked one marked
- **tools:** delete instrument files, and rename and delete animation files, from their editors; an instrument a pattern links isn't deleted
- **pattern:** a pattern step can carry a step command (cmd = "KIL03"); DEL, KIL and OFF play on their exact tick
- **tools:** the pattern editor keeps a step's step command, saves it after the volume and shows it under the volume in the grid
- **patterns:** Ctrl+arrows change the step volume on the volume part
- **pattern:** HAR, TBR, MOR, CUT, RES and AUX step commands set a note's harmonics, timbre, morph, cutoff, resonance and aux mix
- **patterns:** the TPO step command sets the pattern's tempo from its step on
- **pattern:** PSL glides a note in from the track's last pitch, legato while its voice still sounds
- **tools:** the pattern editor's command column — type, change and clear a step's step command from the keyboard
- **pattern:** ARP arpeggiates a note, RET retriggers it with a volume ramp, and PIT transposes it
- **pattern:** **Breaking:** the step slide retires for PSL, and `nekomata migrate` rewrites slides as PSL
- **pattern:** PBN bends a note and PVB adds vibrato, until the track's next note
- **pattern:** CHA gives a note a chance to play and HOP sends a track to another step
- **patterns:** Ctrl+I on a command part interpolates step command values
- **synth:** an instrument's `reverb` level (0-1) plays it in a shared hall, Mutable Instruments' reverb from Rings, returning wide stereo tails over the dry mix; F5 silences the tail
- **synth:** an instrument's `delay_send` level (0-1) echoes it through a shared stereo delay, each repeat darker and bouncing left and right; F5 silences the echoes
- **instruments:** the instrument editor's SEND bank turns an instrument's reverb and delay_send levels
- **synth:** a project's `sends.lua` sets the reverb's decay, tone and level and the delay's time, feedback, tone, width and level
- **tools:** a Sends tab (key 8) turns the reverb's and the delay's settings and saves them to sends.lua
- **patterns:** the playhead follows each track after a HOP, and previews start at the tempo above them
- **patterns:** the Step panel explains what a command's value does, like "RET83: every 3 ticks, volume +1/16 each"
- **patterns:** the step command gets its own column after the volume, and the grid scrolls across to the cursor's track
- **pattern:** pattern files keep their column order in `opts.order`, so the rightmost track's TPO wins
- **song:** a song of one-phrase chains plays from Lua through the new `song` namespace
- **song:** tracks run free through their chains and down their rows, and a chain entry's `transpose` shifts its phrase
- **song:** a phrase's step can name the instrument it plays, and the steps after it keep it
- **song:** a `TPO` in any phrase sets the song's tempo on every track, from its step on, the rightmost track winning a tie
- **migrate:** `nekomata migrate` writes a song file for each pattern file, which plays as the pattern did, and lists the game files still calling `pattern.*`
- **song:** song.compile refuses what the song editor can't make: fractional transposes, chains of more than 16 entries, and chain or phrase names not 1 to 8 of a-z, 0-9 and _
- **migrate:** migrate cuts track names to fit a song's names, and a clash takes the clone-name form (abcdefgh -> abcde_01)
- **tools:** the Song tab's phrase screen opens a song file and edits its phrases: steps, step instruments, step commands, steps per beat and length, with undo, and plays a phrase alone as song.play would
- **tools:** the song document arranges songs: song cells, chain entries, clones and renames, and a song file that doesn't compile opens read-only
- **song:** a song can start from any row, each track with a chain there starting on it
- **tools:** the Song tab's arrangement screen: a song grid of chains and the chain pane beside it
- **song:** **Breaking:** songs replace patterns: `pattern.*` calls fail naming `song` and `nekomata migrate`, and the Patterns tab is gone
- **tools:** the Song tab's song overview: the song in time order, a lane per track, following the playhead
- **tools:** `nekomata bounce` and the instrument editor's Bounce buttons print instruments to WAV files in sfx/

### Fixed

- **util:** report camera_follow config errors at the game's line and reject negative half_life, dt and empty screen sizes
- **examples:** stop the player flickering in the scrolling example
- **examples:** stop rows shimmering while the scrolling example scrolls vertically
- **tools:** the pattern editor keeps a drag through an outside change
- **tools:** renaming a patch keeps its undo history
- **tools:** the animation editor says when a drag saved over an outside change
- **tools:** the patch and animation editors open the first file
- **tools:** keep a track's cut steps when the pattern editor renames it
- **pause:** resume music, synth and patterns after F5 with the pause menu open
- **synth:** play synth pitch and pattern tempo right whatever rate the audio hardware runs at
- a list ending in require(...) no longer gains the module's file name, so words = { require("words.a") } speaks one word
- **tools:** keep the plain-text instrument loader to tests
- **audio:** keep synth pitch and pattern tempo right on 48 kHz audio devices
- reading a retired synth waveform constant raises its migration error from Lua, so it can't abort the game on Windows
- a self-shaped part with no envelope releases its note after a second, so a sustaining SIX_OP sound effect and a part too quiet to hear both end
- `nekomata migrate` keeps a loud patch as loud as it was: a part's `amp` can now go up to 8 to make up a quiet model's level
- an instrument whose `freq` isn't a finite number is an error, and the mixer ignores a non-finite pitch change instead of going silent
- a long editing session no longer runs out of room for DX7 voices and word lists: each registry holds 65 536
- a slide turned into a modulator holds forever instead of snapping back after a minute: instrument files write `hold = synth.FOREVER`
- a pattern note that ends before an instrument's delayed part starts no longer drops that part; only synth.stop cancels it
- an unknown flat `shape` is an error, as it is in a `mods` entry, instead of quietly playing AHD
- a Plaits model that didn't fit its work buffer would play silence instead of aborting the game from the audio thread
- Lua bindings raise option and I/O errors from Lua, not Rust
- a reset names every _config field you changed, and says it applies on restart
- **presets:** rebuild the clap, crash, FM kick, hats, grain hat and snares the listening pass flagged
- **presets:** slow the contrabass bow, brighten the violin, tame the bell and terrain pad, drop the finger bass
- **presets:** FM timpani, a clean reverse crash, a lower blip, a noisier explosion and an "aah" vowel
- **web:** the web page warns players when the browser runs the game without its optimizer
- **patterns:** undoing a track rename or removal keeps its cut steps
- **patterns:** cut steps survive the open pattern being read again after an outside change
- **pattern:** a sliding tie after a TPO glides over a step of the new tempo
- **pattern:** a PSL glide takes the tempo a TPO set, and a legato PSL note starts from the instrument's sound
- **pattern:** a step CHA skips holds the track's arpeggio as a tie would; a HOP's landing note still ends it
- the Android build no longer warns of dead code in the instrument slide window and animation pass time
- **synth:** a project's sends.lua settings reach the mixer before `_init` plays a note
- **synth:** a reverb at a low or zero level rings as long as at full level, and a setting that is no number counts as 0
- **pattern:** a DEL of a whole step or more plays on the last tick, as DEL05, instead of dropping the note
- **migrate:** a sliding tie's PSL06 wins over the next note's own slide, as the tie's one-step glide is what played
- **patterns:** Ctrl+I spaces PIT and PBN as signed values and each digit of ARP, RET and PVB on its own
- the Android and web builds no longer warn of dead code in the pattern player's per-track rows
- **pattern:** the editor's tempo_before finds the rightmost column's TPO without walking every track
- **song:** a tie or glide opening a phrase follows the held note's own instrument
- **song:** song.position reports a track silent from the sample it falls silent
- **migrate:** the pattern.* callers list skips calls inside long strings and long comments
- **song:** a song track that falls silent no longer frees memory on the audio thread
- **songs:** every phrase starts on an instrument, the phrase screen logs its refusals, and Ctrl+N adds the new phrase to the open chain

### Changed

- **pattern:** **Breaking:** a step volume scales its patch volume instead of replacing it
- one envelope-defaults reader, one Lua-constant lookup, one reader-error mapping, and word lists kept by part index
- rename patch types and modules to instrument, as the glossary has it (InstrumentOpts, Instrument, InstrumentDoc, the Instruments tab)
- move the Lua engine bindings out of the session into the API module
- the session runs one Game that owns the game's Lua state and engine link
- live reload runs through the Game, which keeps its own reload timestamps
- the Game resets itself and fires menu items, so both are tested without a window
- the session reloads assets when the game says live reload is on
- the frame loop borrows the game's Lua state, callbacks and error slot as one
- **examples:** examples/presets replaces examples/synth.lua as the place to hear every model
- **examples:** the presets example follows the Lua style
- **instrument-editor:** name factory presets and instruments as the glossary does
- **instrument-editor:** each model init row names its envelope times and sets its low-pass gate
- **plaits:** iterate envelope and formant arrays directly to satisfy clippy
- **synth:** one send-level clamp applied once, the send events handled with the rest, and shared test helpers
- **plaits:** the reverb and the diffuser share one port of stmlib's fx_engine
- **tools:** the Sends tab turns the settings through the reader's own table and the instrument editor's send colours
- **pattern:** clearer names in the pattern player, sound ramps built from SoundControl's one order, and shared setup for the allocation tests
- share the pattern editor's selection walks and the editors' number reading
- **audio:** the pause of every pattern's and song's clock is named for music sequencing
- **audio:** the pattern and song registries share one hand-off of events and memory to the mixer
- **song:** song handles are a SongHandle, which documents why song ids start past every pattern's
- **migrate:** writing out a looping track's passes says what it found, and the pattern editor's track limit is the song's
- **tools:** the pattern grid's step cell (note, volume, command column) is a module of its own, for the phrase screen to share
- **songs:** glossary names in the song editor, and CLAUDE.md describes the tools after patterns

### Documentation

- **agents:** move review rules to CODING_STANDARDS.md and trim CLAUDE.md
- **agents:** make filed tickets carry every settled answer and only checked claims
- record the Camera's per-frame reset and the Camera follow term
- **tools:** place the Anim tab's "+ Add" under the last row in its module doc
- fix doc comments rustdoc reads as broken links or HTML tags
- **examples:** add a scrolling example with a Camera, a HUD and mouse picking
- record that a step volume scales its patch volume (ADR 0020)
- **examples:** centre a difficulty menu in mouse_ui with align and justify
- **examples:** fade between scenes in scene_switching
- **examples:** count down to the enemy's lunge in the util demo
- **adr:** propose instruments of two Plaits-model parts
- **adr:** settle sample rate, low-pass gate, aux and 6-op FM data
- **adr:** handle denormals in the synth port and keep 16 two-part voices
- **adr:** merge the 6-op FM models and give harmonics to velocity
- draft the instrument tickets for spec #239
- remove the filed instrument tickets
- **adr:** instruments of two Plaits-model parts (ADR 0021)
- document word files, the words field and nekomata word
- the patch editor opens and saves whole instrument files
- **agents:** claim a flaky test before fixing it
- **examples:** jumper's coin starts its second blip with a part delay instead of a long attack
- **adr:** ADRs 0005, 0013 and 0014 say what instruments (ADR 0021) changed
- CLAUDE.md names the instrument editor and the Plaits port
- tests that change a polled file set its modification time
- name the game a session runs, and say which sounds reset and live reload stop
- say what the session does now that the game owns its Lua state
- name model inits and factory presets, and record where factory presets live
- name step commands, the command column and ticks for the pattern editor
- a PSL step command makes a glide, replacing the step slide
- record the step command decisions in ADRs 0023-0026
- the manual gives each model's useful ranges, loudness and model init, and how to write a DX7 voice
- research a synthesis recipe for every factory preset target sound
- **presets:** ADR 0022 lists what the factory preset tuning check skips
- record the synth sends design (reverb and delay) in ADR 0027
- decide how games open WebSocket connections (ADR 0019)
- list the Sends tab and its document model among the tools window's tabs
- M8 manual facts on song tempo, grooves and per-track song positions
- **glossary:** name the song, chain and phrase that songs (#303) will add
- record the songs design (phrases in chains on free-running tracks) in ADR 0028
- **manual:** RET 8–F can't raise a note already at full volume, as a note without a volume is
- the pattern player's header names where TPO and PSL act, the LSP meta lists every step command and takes a step's note first, and long lines rewrap
- song docs name what the songs branch builds, and test and helper docs sit on what they describe
- the manual describes the Song tab's arrangement screen
- the manual, glossary and API mirror describe songs only, with step commands under `song`
- the manual describes the Song tab's song overview
- **glossary:** a bounce prints an instrument at one note to a WAV file
- **manual:** show the Song tab in the tools screenshot
- **manual:** show the Instruments tab in its screenshot, now instruments.png
- **manual:** re-record the Anim tab screenshot with the current tabs and file buttons

### Tests

- **synth:** record reference audio from Mutable Instruments Plaits' own code
- **tools:** an outside write in the editor-file test lands in its own tick
- **tools:** editor outside-change tests no longer depend on the clock ticking
- **synth:** check the voice budget, 16 voices of two parts, on desktop, web and Android
- **synth:** the voice budget's busiest instrument moves its morph with an LFO
- name the loud migration cases' tuple type
- **synth:** every model mixes without touching the heap
- **synth:** the every-model mix also runs LFOs and every DX7 voice
- the reset-after-reloads test takes the audio lock once, through Dev
- one helper takes the audio test lock
- one helper dates a file the engine polls for changes
- a bundled game never reloads, even when its files read as changed
- a reset that fails to build leaves no menu items behind
- reset and menu item tests that drive only the game live with the game
- **presets:** the library test leaves chord and noise presets out of the tuning check
- **presets:** the library test checks every model plays in two factory presets
- **presets:** measure struck instruments over the whole decay a game hears
- **presets:** check the tuning of every pitched sound effect
- **tools:** the two-part reload test rewrites its instrument to a new length, so it passes on Windows
- **pattern:** a PSL note stops a running arpeggio, legato or not
- **pattern:** a bend or vibrato goes on on top of an arpeggio; PBN and PVB's help gives their units
- **pattern:** a legato PSL note plays at its own step volume, not the tie's before it
- **pattern:** every step command plays allocation-free, and the PSL examples sound through the mixer
- **audio:** step commands keep a voice feeding the reverb and delay, and a KIL leaves their tails ringing
- **song:** the next phrase of a chain starts on its own instrument, however the one before it ended
- **migrate:** jumper's and glide's hand-ported songs play sample for sample as their patterns did
- the game's song tests share one helper each for song.play and song.position

### Chores

- start 2.2.0-dev
- **changelog:** stop git-cliff warning about merge commits on every run
- **release:** run the macOS, Windows and Linux arm64 checks in the release workflow
- **release:** make a release one wizard run and one PR
- fail the web smoke Playwright install after 8 minutes, not 20
- lint Lua with lua-language-server and reject raw target_os gates
- fail on broken doc comments with just doc-check
- **examples:** name the camera helpers for what they do and share the example-loading test setup
- **deps:** take sola-raylib's audio_48khz from the fork's fix/web-touch-bounds branch
- call stop_all the same way everywhere in the game and session
- **deps:** regenerate third-party licence notices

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
