# Cheatsheet

<!-- `just cheatsheet` writes this list from meta/nekomata.lua. -->

Everything in the API, by what it's for. A `?` marks what you can leave out.
`opts`, `data` and other tables you pass have a line for each field: `[n]` is an
item of a list, and `<name>` a name you choose. The manual has the details.

```lua
-- Callbacks

_init() -- Called once when the game starts, and on every reset
_update(dt) -- Called every frame before _draw, to update the game by dt seconds
_draw(dt) -- Called every frame after _update, to draw; dt is the time since the last frame

-- Config

_config() -- Optional: returns the game's settings, read once before the window opens
config -- What _config() returns; a field left out keeps the engine's default
config.name? -- the game's name (default: the project's folder name)
config.pixel_perfect? -- true = only whole-number scales, with bars around the game (default false)
config.game_id? -- reverse-DNS identifier (e.g. "com.you.mygame"), required for save/load
config.icon? -- the sprite used as the window icon, by its index (default: the Nekomata cat)
config.game_width? -- game render width in pixels (default 320)
config.game_height? -- game render height in pixels (default 180)
config.sprite_size? -- side length, in pixels, of one cell in sprites.png (default 16)
config.pause_menu? -- false = no built-in pause menu, so the game can have its own (default true)
config.initial_fullscreen? -- true = fullscreen on a player's first run (default false: a window)
config.pause_on_focus_lost? -- false = keep updating while another window is in front (default true)
config.network? -- true = the game may open connections with net.connect (default false)
config.max_fps? -- the most frames per second the game runs, a positive whole number (default 60)
config.default_keys? -- the keys players start with, e.g. { BTN1 = "K", BTN2 = "L" } (default: the engine's keys)
config.default_pad? -- the gamepad buttons players start with, e.g. { L2 = "R2", R2 = "L2" } (default: the engine's)
config.action_names? -- what the game calls its actions, e.g. { L1 = "Left arm", BTN1 = "Start" } (default: their own names)
config.touch_buttons? -- input actions to show as on-screen touch buttons, e.g. { input.LEFT, input.BTN1 } (default: none)
config.touch_stick? -- analog sticks on the touch overlay: "left", "right" (or true) or "both" (default false)
config.android_version_code? -- Android only: the APK's version code, which must go up with every release (default 1)
config.android_version_name? -- Android only: the version players see, e.g. "1.2.0" (default "1.0")
config.lua_vm? -- the Lua VM the game runs on, "lua55" or "luajit" (default "lua55")
config.export_exclude? -- files and folders nekomata export leaves out, e.g. { "tests", "tests.lua" } (default: none)
config.orientation? -- Android only: how the screen turns, "landscape", "portrait" or "sensor" (default "landscape")
config.default_keys = { LEFT?, RIGHT?, UP?, DOWN?, BTN1?, BTN2?, BTN3?, BTN4?, L1?, L2?, R1?, R2?, SELECT? } -- The key of each action, such as "K", "Left" or "Space"
config.default_pad = { LEFT?, RIGHT?, UP?, DOWN?, BTN1?, BTN2?, BTN3?, BTN4?, L1?, L2?, R1?, R2?, SELECT? } -- The gamepad button of each action, such as "FaceDown", "DpadLeft" or "L1"
config.action_names = { LEFT?, RIGHT?, UP?, DOWN?, BTN1?, BTN2?, BTN3?, BTN4?, L1?, L2?, R1?, R2?, SELECT? } -- The name of each action in the pause menu

-- Graphics: colors

gfx.COLOR_TRUE_WHITE -- pure white (255, 255, 255), not in the palette: the tint that changes nothing (0)
gfx.COLOR_BLACK, gfx.COLOR_DARK_BLUE, gfx.COLOR_DARK_PURPLE, gfx.COLOR_DARK_GREEN, gfx.COLOR_BROWN, gfx.COLOR_DARK_GRAY, gfx.COLOR_LIGHT_GRAY, gfx.COLOR_WHITE, gfx.COLOR_RED, gfx.COLOR_ORANGE, gfx.COLOR_YELLOW, gfx.COLOR_GREEN, gfx.COLOR_BLUE, gfx.COLOR_INDIGO, gfx.COLOR_PINK, gfx.COLOR_PEACH -- The palette's 16 colors, 1 to 16: PICO-8's, unless palette.png changes them

-- Graphics: screen

gfx.clear(color) -- Fills the whole screen with a color, whatever the Camera (gfx.camera)

-- Graphics: camera

gfx.camera(x?, y?) -- Shifts drawing by a world position, for this _draw only; no arguments = back to the origin

-- Graphics: shapes

gfx.px(x, y, color, alpha?) -- Draws a single pixel
gfx.line(x1, y1, x2, y2, color, alpha?) -- Draws a line from (x1, y1) to (x2, y2)
gfx.line_ex(x1, y1, x2, y2, thickness, color, alpha?) -- Draws a line with a thickness
gfx.rect(x, y, w, h, color, alpha?) -- Draws a rectangle outline
gfx.rect_fill(x, y, w, h, color, alpha?) -- Draws a filled rectangle
gfx.rect_ex(x, y, w, h, thickness, color, alpha?) -- Draws a rectangle outline with a thickness
gfx.circ(x, y, r, color, alpha?) -- Draws a circle outline centered at (x, y)
gfx.circ_fill(x, y, r, color, alpha?) -- Draws a filled circle centered at (x, y)
gfx.circ_ex(x, y, r, thickness, color, alpha?) -- Draws a circle outline with a thickness
gfx.tri(x1, y1, x2, y2, x3, y3, color, alpha?) -- Draws a triangle outline from three points
gfx.tri_fill(x1, y1, x2, y2, x3, y3, color, alpha?) -- Draws a filled triangle from three points

-- Graphics: text

gfx.text(text, x, y, color, alpha?) -- Draws text at (x, y) in the given color
gfx.text_ex(text, x, y, scale, rotation, color, alpha, spacing) -- Draws text with a scale, a rotation, an alpha and letter spacing

-- Graphics: sprites

gfx.spr(index, x, y, alpha?) -- Draws a sprite of sprites.png at (x, y), by its index
gfx.spr_ex(index, x, y, flip_x, flip_y, rotation, tint, alpha) -- Draws a sprite with flips, a rotation, a tint and an alpha, all required
gfx.spr_batch(index, positions) -- Draws one sprite at every point of positions, {x1, y1, x2, y2, ...}
gfx.spr_batch_ex(index, positions, flip_x, flip_y, rotation, tint, alpha) -- gfx.spr_batch with the flips, rotation, tint and alpha of gfx.spr_ex
gfx.sspr(sx, sy, sw, sh, dx, dy, alpha?) -- Draws the rectangle (sx, sy, sw, sh) of sprites.png at (dx, dy), at its own size
gfx.sspr_ex(sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha) -- Draws a rectangle of sprites.png stretched to (dw, dh), with flips, rotation, tint and alpha

-- Graphics: images

gfx.img(name, x, y, alpha?) -- Draws the image images/<name>.png with its top-left at (x, y)
gfx.img_ex(name, x, y, flip_x, flip_y, rotation, tint, alpha) -- Draws an image with flips, a rotation, a tint and an alpha, all required
gfx.img_sspr(name, sx, sy, sw, sh, dx, dy, alpha?) -- Draws a rectangle of an image at (dx, dy), at its own size
gfx.img_sspr_ex(name, sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha) -- Draws a rectangle of an image stretched to (dw, dh), with flips, rotation, tint and alpha
gfx.img_size(name) -- An image's width and height in pixels, or nil, nil when there's no such image
gfx.has_img(name) -- True when images/<name>.png exists

-- Graphics: reading pixels

gfx.get_spr_px(index, x, y) -- Reads a pixel of a sprite: red, green, blue and palette index
gfx.get_px(x, y) -- Reads a screen pixel of the last frame: red, green, blue and palette index; expensive on web

-- Graphics: 3D

gfx.tri_batch(triangles, options?) -- Draws 3D triangles, each x, y, distance, u, v for three corners, then a color
options -- The texture (sheet or image, not both) and the look of the whole batch
options.sheet? -- true takes the texture from sprites.png
options.image? -- takes the texture from this image, images/<name>.png; a missing one draws nothing
options.rect? -- the part of the sheet or image that is the texture, such as one cell; u, v count from its corner
options.alpha? -- opacity in 0..1, opaque by default; below 1 the batch hides nothing, so draw it after the solid ones
options.fog? -- fades into a color with distance
options.rect -- A rectangle of the sprite sheet or an image, in whole pixels
options.rect.x -- left edge
options.rect.y -- top edge
options.rect.w -- width, 1 or more
options.rect.h -- height, 1 or more
options.fog -- Fades what is far away into a color
options.fog.color -- palette color that things fade into
options.fog.from -- distance where the fog starts, 0 or more
options.fog.to -- distance from which only the fog's color is left; more than from

-- Graphics: shaders

gfx.shader_set(name) -- Runs the shader shaders/<name>.fs over the whole picture; nil = none
gfx.shader_uniform(name, value) -- Sets a uniform of the active shader: a number, or a table of 2 to 4 numbers

-- Effects

effect -- Effects for the whole screen, the "juice": hitstop, screen shake, flash and slow motion
effect.hitstop(time) -- Freezes _update for time seconds; _draw goes on
effect.screen_shake(time, intensity) -- Shakes the picture for time seconds, by up to intensity game pixels
effect.flash(time, color) -- Covers the picture with a color that fades out over time seconds
effect.slow_mo(time, scale) -- Multiplies the dt that _update gets by scale, for time seconds
effect.stop() -- Stops all running effects at once (hitstop, screen_shake, flash, slow_mo)

-- Animation: frames and events

anim -- Plays animations without keeping state: what shows depends only on the time
anim.frame(a, t) -- The sprite index showing at t seconds
a -- An animation: an ordered list of animation frames and how it plays past its last one
a.mode -- "loop" starts over, "once" holds its last frame
a.frames -- the sprites to show, in order
a.frames[n] -- One step of an animation: a sprite index held for ms milliseconds
a.frames[n].spr -- 1-based sprite index, as gfx.spr takes
a.frames[n].ms -- how long the frame shows, in milliseconds (at least 1)
a.frames[n].event? -- animation event fired as the frame starts
anim.events(a, t0, t1) -- The animation events of the frames that start in [t0, t1) seconds, in time order

-- Animation: players

anim.player(set) -- Returns an animation player for set, a table of animations by name
animation_player -- Plays one animation at a time, on its own clock
animation_player.name -- the animation playing, nil before the first play
animation_player.t -- seconds since the animation started
animation_player.speed -- clock multiplier (default 1); 0 freezes, 2 doubles
animation_player:play(name, restart?) -- Plays an animation of the set; does nothing if it's already playing, unless restart
animation_player:update(dt) -- Advances by dt * speed seconds and returns the animation events crossed, in time order
animation_player:spr() -- The sprite index showing now, or nil before the first play
animation_player:done(name?) -- True once a "once" animation has ended; with name, only if it's that one
animation_player:playing(name?) -- True from a play until a "once" animation ends; with name, only if it's that one

-- Music files

music.play(name) -- Plays the track music/<name> once
music.loop(name) -- Plays the track music/<name> over and over
music.stop() -- Stops the music
music.play_ex(name, volume, pitch, pan, looping) -- Plays a track with a volume, a pitch, a pan, and looping or not
music.mutate(volume, pitch, pan) -- Changes the volume, pitch and pan of the music that is playing

-- Synth: play and stop

synth -- Generated sounds, and .wav files as samples, mixed on the audio thread
synth.sfx(opts) -- Starts a voice on the SFX volume bus, for a sound effect, and returns its id
synth.music(opts) -- Starts a voice on the Music volume bus, for synthesized music, and returns its id
synth.stop(id) -- Releases a voice: it goes into its envelope's release
synth.stop_all() -- Releases every voice
synth.is_playing(id) -- True while the voice still sounds

-- Synth: change a playing voice

synth.set_freq(id, freq) -- Changes the frequency of a playing voice, in Hz
synth.set_volume(id, volume) -- Changes the volume of a playing voice, 0..1, for swells and fades
synth.set_pan(id, pan) -- Moves a voice left (-1) or right (1) of its instrument's pan

-- Synth: spaces

synth.space(name?) -- Switches the sends to the space sends/<name>.lua; no name = the default space, sends.lua

-- Synth: notes to frequencies

util.note(name) -- The frequency in Hz of a note name, such as "C#4" (A4 = 440)
util.midi_to_freq(midi?) -- The frequency in Hz of a MIDI note number (69 = A4 = 440)

-- Synth: instrument options

opts -- An instrument: the fields of one part, or parts with up to two that sound as one voice
opts.freq? -- the note in Hz (default 440)
opts.volume? -- 0..1 over every part (default 1)
opts.reverb? -- 0..1: how much of the voice feeds the shared reverb (default 0, dry)
opts.delay_send? -- 0..1: how much of the voice feeds the shared delay (default 0, dry)
opts.pan? -- -1..1: where the instrument sits, -1 hard left, 1 hard right (default 0)
opts.parts? -- one or two tables with the part fields below; more is an error
opts.model? -- the part's model, such as synth.FM2 (default synth.VA)
opts.sample? -- play sfx/<sample>.wav in place of a model
opts.play_mode? -- how a sample plays, such as synth.PING_PONG (default synth.FORWARD)
opts.start? -- where a sample part's stretch starts, 0..1 of the sample (default 0)
opts.loop_start? -- where a looping mode's loop starts, 0..1 of the sample (default 0)
opts.length? -- how long the stretch is from start, 0..1 of the sample (default 1); it stops at the sample's end
opts.slices? -- cut the sample into this many slices, 1..128, one per note from C0 up (default 1, off)
opts.degrade? -- lo-fi crunch, 0..1, of a model or a sample (default 0, off)
opts.harmonics? -- model control 0..1 (default 0.5)
opts.timbre? -- model control 0..1 (default 0.5)
opts.morph? -- model control 0..1 (default 0.5)
opts.dx7? -- the DX7 voice synth.SIX_OP plays, such as "bell" (default "e_piano")
opts.words? -- the words synth.SPEECH speaks, up to 32, each require("words.<name>")
opts.filter? -- the filter type, such as synth.LOWPASS (default none)
opts.cutoff? -- filter cutoff 0..1, 16 Hz to 16 kHz (default 1)
opts.resonance? -- filter resonance 0..1 (default 0)
opts.amp? -- the part's level 0..8 (default 1); above 1 makes up a quiet model
opts.aux? -- crossfade from the model's main output, 0, to its aux output, 1 (default 0)
opts.low_pass_gate? -- close filter and level together over gate_decay on each note-on (default false)
opts.gate_decay? -- low-pass gate decay 0..1 (default 0.5)
opts.gate_color? -- low-pass gate colour 0..1 (default 0.5)
opts.shape? -- the envelope's shape, synth.AHD, synth.ADSR or synth.DRUM (default AHD)
opts.attack? -- the envelope's attack time in ms
opts.hold? -- the envelope's hold time in ms
opts.decay? -- the envelope's decay time in ms
opts.sustain? -- ADSR level 0..1 (default 1)
opts.release? -- the envelope's release time in ms
opts.slide? -- pitch bend in semitones, reached over slide_ms
opts.slide_ms? -- slide window in ms (defaults to decay)
opts.transpose? -- semitones from the note (default 0)
opts.detune? -- cents from the note (default 0)
opts.pin? -- a fixed pitch in Hz, played whatever the note
opts.delay? -- ms after the note-on before the part starts
opts.pan? -- -1..1, in a parts entry: how far the part sits left or right of the instrument's pan (default 0)
opts.mods? -- up to four modulators (envelopes, or LFOs with lfo set), in place of shape to slide
opts.mods[n] -- A modulator: an envelope, or an LFO with lfo set, that moves one parameter
opts.mods[n].dest? -- the parameter it moves, such as synth.PITCH (default synth.LEVEL)
opts.mods[n].amount? -- how far it moves it; semitones for synth.PITCH (default 1)
opts.mods[n].shape? -- an envelope's shape, synth.AHD, synth.ADSR or synth.DRUM (default AHD)
opts.mods[n].attack? -- an envelope's attack time in ms
opts.mods[n].hold? -- an envelope's hold time in ms; synth.FOREVER never ends
opts.mods[n].decay? -- an envelope's decay time in ms
opts.mods[n].sustain? -- an ADSR envelope's level 0..1 while the note is held (default 1)
opts.mods[n].release? -- an envelope's release time in ms
opts.mods[n].model_gate? -- ms after which a synth.LEVEL envelope releases the part's model (default: at the note's end)
opts.mods[n].lfo? -- an LFO's shape, such as synth.LFO_SINE; makes this an LFO
opts.mods[n].rate? -- an LFO's speed in Hz (default 1)
opts.mods[n].sync? -- an LFO's cycle as a note value, such as synth.SYNC_1_8, in place of rate

-- Synth: models

synth.VA, synth.WAVESHAPING, synth.FM2, synth.FORMANT, synth.ADDITIVE, synth.WAVETABLE, synth.CHORDS, synth.SPEECH, synth.SWARM, synth.FILTERED_NOISE, synth.PARTICLE, synth.STRING, synth.MODAL, synth.BASS_DRUM, synth.SNARE, synth.HI_HAT, synth.VA_VCF, synth.PHASE_DISTORTION, synth.WAVE_TERRAIN, synth.STRING_MACHINE, synth.CHIPTUNE, synth.RIDE, synth.SIX_OP -- The models, for a part's model

-- Synth: filters

synth.LOWPASS, synth.HIGHPASS, synth.BANDPASS, synth.NOTCH -- The filter types, for a part's filter

-- Synth: envelope shapes

synth.AHD, synth.ADSR, synth.DRUM -- The envelope shapes, for a part's or a modulator's shape
synth.FOREVER -- An envelope hold that never ends (math.huge ms)

-- Synth: sample play modes

synth.FORWARD, synth.REVERSE, synth.FORWARD_LOOP, synth.REVERSE_LOOP, synth.PING_PONG, synth.REVERSE_PING_PONG -- The play modes of a sample, for a part's play_mode

-- Synth: modulator destinations

synth.LEVEL, synth.PITCH, synth.HARMONICS, synth.TIMBRE, synth.MORPH, synth.CUTOFF, synth.RESONANCE, synth.AUX, synth.DEGRADE, synth.START, synth.LOOP_START, synth.LENGTH, synth.PAN -- What a modulator moves, for its dest

-- Synth: LFO shapes

synth.LFO_TRIANGLE, synth.LFO_SINE, synth.LFO_RAMP_UP, synth.LFO_RAMP_DOWN, synth.LFO_SQUARE -- The LFO shapes, for a modulator's lfo

-- Synth: LFO beat divisions

synth.SYNC_4_1, synth.SYNC_2_1, synth.SYNC_1_1, synth.SYNC_1_2, synth.SYNC_1_4, synth.SYNC_1_8, synth.SYNC_1_16, synth.SYNC_1_32, synth.SYNC_1_4T, synth.SYNC_1_8T, synth.SYNC_1_16T -- How long an LFO's cycle lasts, as a note value, for a modulator's sync

-- Songs: write and compile

song -- Synth music: rows of chains of phrases, up to 8 tracks, on the Music volume bus
song.compile(data) -- Checks a song and returns its handle; a mistake raises an error that says where it is
data -- A song's data, the shape a song file holds
data.bpm? -- beats per minute (default 120)
data.instruments -- instruments by name, each often require("instruments.<name>")
data.phrases -- phrases by name (1 to 8 of a-z, 0-9, _, as chain names)
data.chains -- chains by name, each 1 to 16 phrase names or { phrase = "a", transpose = 2 }
data.rows -- the rows, played top to bottom as their row markers say
data.phrases.<name> -- A phrase: one track's steps, with its own step rate and the instrument it starts on
data.phrases.<name>.steps -- a step string such as "A3, -, C#4, &", or a table of them
data.phrases.<name>.steps_per_beat? -- steps per beat of the song's tempo (default 4)
data.phrases.<name>.instrument? -- the name of one of the song's instruments; optional when the first step names one
data.phrases.<name>.steps[n] -- One step of a phrase's token array, as a table ({ note = "A3", volume = 0.8 })
data.phrases.<name>.steps[n].note -- a note ("A3"), "-" (rest) or "&" (tie)
data.phrases.<name>.steps[n].volume? -- step volume, 0 to 1
data.phrases.<name>.steps[n].cmd? -- step command in the first command column: type and two hex digits, "KIL03"
data.phrases.<name>.steps[n].cmd2? -- step command in the second command column
data.phrases.<name>.steps[n].cmd3? -- step command in the third command column
data.phrases.<name>.steps[n].instrument? -- one of the song's instruments, from this step until a step names another
data.rows[n] -- A row: up to 8 song cells, one per track, and its row markers
data.rows[n][n] -- the chain each track plays, by name, from the left; false = none
data.rows[n].loop_start? -- where a loop_back returns to
data.rows[n].loop_back? -- at its end, play goes to the nearest loop_start at or above it, or to row 0
data.rows[n].stop? -- the song ends when this row does

-- Songs: play

song.play(handle, row?) -- Starts a song at once from row, 0-based (default 0)
song.jump(handle, row) -- Moves a playing song to row, 0-based, when its playing row ends
song.stop(handle) -- Stops a song and forgets its handle
song.stop_all() -- Stops every song and releases their voices
song.row(handle) -- The row a song is on, 0-based; nothing unless it's playing
song.position(handle, track) -- Track 0 to 7's row, entry and step, 0-based: row, nil, nil when silent, nothing unless playing

-- Input: actions

input.LEFT, input.RIGHT, input.UP, input.DOWN, input.BTN1, input.BTN2, input.BTN3, input.BTN4, input.L1, input.L2, input.R1, input.R2, input.SELECT -- The input actions, each fired by a key, a gamepad button or a stick
input.SOURCE_KEYBOARD -- "keyboard", from input.last_source
input.SOURCE_GAMEPAD -- "gamepad", from input.last_source
input.pressed(action, player?) -- True the frame action goes down; player 1 to 4 = only on their device, none = anyone's
input.held(action, player?) -- True while action is held; player as in input.pressed
input.released(action, player?) -- True the frame action is let go; player as in input.pressed
input.mapping_for(action, player?) -- The name of an action's key or button, such as "J", to show in a hint
input.last_source(player?) -- Which kind of device was used last, input.SOURCE_KEYBOARD or input.SOURCE_GAMEPAD

-- Input: sticks and triggers

input.stick(n, player?) -- Stick n, 1 = left or 2 = right (arrow keys on keyboard), as x, y in -1..1
input.trigger(n, player?) -- Trigger n, 1 = L2 or 2 = R2, from 0 (released) to 1 (fully pulled)

-- Input: players

input.joined(player) -- True while that player has a device
input.clear_players() -- Frees every player number, for example when a join screen opens

-- Input: mouse

input.MOUSE_LEFT, input.MOUSE_RIGHT, input.MOUSE_MIDDLE -- The mouse buttons
input.mouse() -- The mouse's x, y in game-space pixels
input.mouse_pressed(button) -- True the frame a mouse button goes down
input.mouse_held(button) -- True while a mouse button is held
input.mouse_released(button) -- True the frame a mouse button is let go
input.mouse_over(x, y, w, h) -- True when the mouse is over a rectangle, in game-space pixels
input.mouse_scroll() -- How far the wheel turned this frame: above 0 = up, below 0 = down
input.mouse_delta() -- How far the mouse moved this frame, dx, dy in game-space pixels
input.set_mouse_visible(visible) -- Shows or hides the mouse cursor over the game window
input.mouse_visible() -- True when the mouse cursor is shown over the window
input.set_mouse_grabbed(grabbed) -- Keeps the mouse inside the game view, or lets it go
input.mouse_grabbed() -- True while the mouse is held inside the game view

-- Input: touch

input.MAX_TOUCHES -- how many fingers the engine follows (8)
input.touch(i) -- Where finger i is, x, y in game-space pixels, or nil when there's no such finger
input.touch_pressed(i) -- True the frame finger i lands
input.touch_held(i) -- True while finger i is down
input.touch_released(i) -- True the frame finger i lifts
input.touch_overlay_visible() -- True while the player sees the on-screen touch buttons and sticks

-- Input: keys

input.KEY_A .. input.KEY_Z, input.KEY_0 .. input.KEY_9, input.KEY_F1 .. input.KEY_F12, input.KEY_SPACE, input.KEY_ENTER, input.KEY_ESCAPE, input.KEY_TAB, input.KEY_BACKSPACE, input.KEY_DELETE, input.KEY_LEFT, input.KEY_RIGHT, input.KEY_UP, input.KEY_DOWN, input.KEY_LSHIFT, input.KEY_RSHIFT, input.KEY_LCTRL, input.KEY_RCTRL, input.KEY_LALT, input.KEY_RALT, input.KEY_BACKTICK, input.KEY_MINUS, input.KEY_EQUAL, input.KEY_LBRACKET, input.KEY_RBRACKET, input.KEY_BACKSLASH, input.KEY_SEMICOLON, input.KEY_APOSTROPHE, input.KEY_COMMA, input.KEY_PERIOD, input.KEY_SLASH -- Keyboard keys, read past the action keymap: prefer actions for game input
input.key_pressed(key) -- True the frame a keyboard key goes down
input.key_held(key) -- True while a keyboard key is held
input.key_released(key) -- True the frame a keyboard key is let go

-- Util: math

util -- Helpers for math and geometry, in plain Lua
util.clamp(v, lo, hi) -- Keeps v between lo and hi
util.sign(v) -- The sign of v: -1, 0 or 1
util.round(v) -- Rounds to the nearest whole number, halves up
util.approach(current, target, max_delta) -- Moves current toward target by at most max_delta, never overshooting
util.lerp(a, b, t) -- The value between a and b at t: a at 0, b at 1
util.remap(v, start_a, end_a, start_b, end_b) -- Moves v from the range start_a to end_a into the range start_b to end_b
util.wrap(v, lo, hi) -- Wraps v around, from lo up to but not hi
util.flash(t, hz) -- True and false in turn, hz changes a second at the time t, for blinking

-- Util: easing

util.ease -- Easing curves: each takes progress t in [0, 1] and returns the eased progress
util.ease.sine_in(t) -- Sine ease-in: starts slow, ends fast
util.ease.sine_out(t) -- Sine ease-out: starts fast, ends slow
util.ease.sine_in_out(t) -- Sine ease-in-out: slow at both ends, 0.5 at t = 0.5
util.ease.circ_in(t) -- Circular ease-in: sharper than sine, starts very slow
util.ease.circ_out(t) -- Circular ease-out: sharper than sine, ends very slow
util.ease.circ_in_out(t) -- Circular ease-in-out: slow at both ends, 0.5 at t = 0.5
util.ease.expo_in(t) -- Exponential ease-in: barely moves, then rushes to the end
util.ease.expo_out(t) -- Exponential ease-out: rushes off the start, then settles
util.ease.expo_in_out(t) -- Exponential ease-in-out: the sharpest _in_out, 0.5 at t = 0.5

-- Util: vectors

util.vec_from_angle(angle, len?) -- A vector {x, y} at an angle in radians, len long (default 1)
util.vec_normalize(v) -- The vector v made 1 long
v = { x, y }
util.vec_dist(a, b) -- The distance between two points
util.vec_dist_sq(a, b) -- The squared distance between two points

-- Util: overlaps

util.point_in_rect(p, r) -- True when a point is inside a rectangle
r = { x, y, w, h }
util.point_in_circ(p, c) -- True when a point is inside a circle
c = { x, y, r }
util.rect_overlap(a, b) -- True when two rectangles overlap
util.circ_overlap(a, b) -- True when two circles overlap
util.circ_rect_overlap(c, r) -- True when a circle and a rectangle overlap

-- Util: layout

util.grid(bounds, cols, rows, opts?) -- Splits bounds into cols * rows cells and returns them row by row; draws nothing
opts.gap? -- pixels between cells on both axes, 0 or more; default 0
opts.gap_x? -- pixels between columns; default gap
opts.gap_y? -- pixels between rows; default gap
util.vstack(bounds, sizes, opts?) -- Stacks items top to bottom in bounds and returns their rectangles; draws nothing
sizes[n] = { w, h }
opts.gap? -- pixels between items, 0 or more; default 0
opts.align? -- where each item sits across the stack; "start", "center" or "end" (default "start")
opts.justify? -- where the whole stack sits along bounds; "start", "center" or "end" (default "start")
util.hstack(bounds, sizes, opts?) -- Stacks items left to right in bounds and returns their rectangles; draws nothing

-- Util: camera follow

util.camera_follow(opts?) -- Returns a camera follow at 0, 0; call snap to start on the player
opts.deadzone_w? -- how far the target can move across before the camera follows (default 0: always centred)
opts.deadzone_h? -- how far it can move up and down before the camera follows (default 0)
opts.half_life? -- seconds to close half the gap to the target, 0 or more (default nil: no smoothing)
opts.bounds? -- the level's rectangle in world pixels, which the camera stays in
opts.w? -- screen width, above 0; default neko.GAME_W at construction
opts.h? -- screen height, above 0; default neko.GAME_H at construction
camera_follow -- A camera that follows a target: pass its x, y to gfx.camera in _draw
camera_follow.x -- world x at the screen's left edge (a float)
camera_follow.y -- world y at the screen's top edge (a float)
camera_follow.deadzone_w -- width of the deadzone centred on the screen, in pixels
camera_follow.deadzone_h -- height of the deadzone centred on the screen, in pixels
camera_follow.half_life -- seconds (0 or more) to close half the gap to the goal; 0 or nil snaps
camera_follow.bounds -- level rect in world pixels; nil means unbounded
camera_follow.w -- screen width in pixels, above 0
camera_follow.h -- screen height in pixels, above 0
camera_follow:update(tx, ty, dt) -- Follows the target at tx, ty; call it in _update with its dt
camera_follow:snap(tx, ty) -- Centres on tx, ty at once, still kept inside bounds

-- Util: timers and cooldowns

util.timer(duration) -- Returns a countdown timer of duration seconds, already running
timer -- A countdown; call update in _update with its dt
timer.duration -- seconds the countdown starts from, 0 or more
timer.left -- seconds left, down to 0
timer.fired -- true once it has run out, until reset
timer:update(dt) -- Counts down by dt seconds, and returns true on the one call where it runs out
timer:done() -- True once the timer has run out, until reset
timer:reset(duration?) -- Starts over, from duration seconds if given
util.cooldown(duration) -- Returns a cooldown of duration seconds that starts ready
cooldown -- Ready until reset, then again duration seconds later; call update in _update with its dt
cooldown.duration -- seconds a reset cools down for, 0 or more
cooldown.left -- seconds until ready; 0 when ready
cooldown:update(dt) -- Counts down by dt seconds, and returns true on the one call where it expires
cooldown:ready() -- True when the cooldown has expired, or was never reset
cooldown:reset(duration?) -- Starts cooling down, for duration seconds if given

-- Util: stepper

util.stepper(rate) -- Returns a stepper of rate steps a second
stepper -- Runs a fixed number of steps a second on any display; call update in _update
stepper.rate -- steps a second, above 0
stepper.carry -- the time not yet run, in steps; can be a little below 0 or above 1
stepper.progress -- how far the time is into the next step, at least 0 and below 1, for drawing between two steps
stepper:update(dt) -- How many whole steps to run now, 0 or more, after dt more seconds

-- Util: state machines

util.state_machine(states, opts?) -- Returns a state machine for states, a table of states by name
states.<name> -- One state: functions that all get the owner first, each optional
states.<name>.enter? -- runs on entering; from is the previous state, nil on the first change
states.<name>.exit? -- runs on leaving, before the owner's field changes; can't change state
states.<name>.update? -- runs from machine:update
states.<name>.draw? -- runs from machine:draw
opts.field? -- the owner's field that holds its state's name (default "state")
state_machine -- States by name, shared by every owner; build it in module code, never in State
state_machine.states -- the states it was built from
state_machine:change(owner, name, ...) -- Runs the old state's exit, sets owner.state, then runs the new state's enter with ...
state_machine:update(owner, ...) -- Runs the update of the owner's state; a state name it returns changes the state
state_machine:draw(owner, ...) -- Runs the draw of the owner's state
state_machine:current(owner) -- The name of owner's state, or nil before its first change

-- Engine: game and platform

neko -- The game's size, the platform and the engine's version
neko.GAME_W -- game render width in pixels
neko.GAME_H -- game render height in pixels
neko.SPRITE_SIZE -- side length, in pixels, of one cell in sprites.png (drives gfx.spr indexing)
neko.PLATFORM -- build target: "web" | "android" | "macos" | "linux" | "windows" | "unknown"
neko.IS_DEV -- true under nekomata dev; false for nekomata run and compiled binaries
neko.IS_RELEASE -- inverse of IS_DEV; true for nekomata run and compiled binaries
neko.VERSION -- version of the engine that runs the game, as text: "4.4.0", or "4.4.0-dev" between releases
neko.elapsed -- wall-clock seconds since session start; updated once per frame before _update

-- Engine: text size

neko.measure_text(text, scale?, spacing?) -- The width and height of a text in pixels, as gfx.text_ex draws it

-- Engine: saves

neko.save(t) -- Saves a Lua table as JSON
neko.load() -- Reads the saved table back, or nil on the first run (no save file)

-- Engine: game data

neko.read_json(path) -- Reads the JSON file data/<path> as a Lua table
neko.read_text(path) -- Reads the text file data/<path> as a string (UTF-8)
neko.to_json(t) -- Turns a Lua table into a JSON string, with the same shape rules as neko.save

-- Engine: pause menu

neko.menu_item(label, callback) -- Adds a pause menu row, up to 3, or replaces one with that label; return true to keep the menu open
neko.clear_menu_items() -- Removes every row that neko.menu_item added

-- Engine: window

neko.toggle_fullscreen() -- Flips fullscreen and returns the new state, true or false
neko.is_fullscreen() -- True when the window is fullscreen
neko.quit() -- Ends the game; on web the picture only stops on its last frame

-- Engine: debugging

neko.dump(v) -- Turns any Lua value into readable text, for print or gfx.text
neko.debug -- Named values shown live in the debug overlay
neko.debug.set(key, value) -- Shows a row on the debug overlay, in dev mode only
neko.debug.get(key) -- The text of a row, or nil if it was never set

-- Connections

net -- WebSocket connections to a server; they need network = true in _config
net.connect(url, opts?) -- Starts connecting to a ws:// or wss:// URL and returns the connection at once
opts.protocols? -- subprotocols to offer the server, most wanted first
connection -- A connection, from net.connect
connection.status -- "connecting", "open", "closing" or "closed"; read-only
connection:events() -- Goes over the new events, oldest first: for e in conn:events() do ... end
connection:send(s) -- Sends text; true if queued, false if the connection isn't open
connection:send_binary(s) -- Sends bytes; true if queued, false if the connection isn't open
connection:close(code?, reason?) -- Closes the connection, after sending what is queued

-- Connections: events

open_event -- The connection is ready to send
open_event.type -- always "open"
message_event -- A message arrived
message_event.type -- always "message"
message_event.data -- the text, or the bytes
message_event.binary -- true = a binary message, false = text
close_event -- The connection ended
close_event.type -- always "close"
close_event.code -- the code the server sent, or nil if it sent none
close_event.reason -- the reason the server sent, or ""
close_event.clean -- true = both sides closed it; false = it failed, was lost, or never opened
error_event -- The connection failed
error_event.type -- always "error"
error_event.message -- what went wrong

-- Bit operations

bit -- LuaJIT's bit operations, only in games that declare lua_vm = "luajit"
bit.band(x, ...) -- Bitwise and of every argument
bit.bor(x, ...) -- Bitwise or of every argument
bit.bxor(x, ...) -- Bitwise xor of every argument
bit.bnot(x) -- Bitwise not
bit.lshift(x, n) -- Logical left shift by n (only the low 5 bits of n count)
bit.rshift(x, n) -- Logical right shift by n (only the low 5 bits of n count)
bit.arshift(x, n) -- Arithmetic right shift by n (keeps the sign bit)
bit.rol(x, n) -- Rotates left by n bits
bit.ror(x, n) -- Rotates right by n bits
bit.tobit(x) -- Normalizes x to a signed 32-bit integer (wraps modulo 2^32)
bit.tohex(x, n?) -- x as a hex string of n digits (default 8); negative n gives uppercase digits
bit.bswap(x) -- Swaps the byte order of a 32-bit value
```
