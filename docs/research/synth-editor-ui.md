# Synth editor UI: patterns from Elektron, Teenage Engineering, sfxr, Vital/Bitwig, M8

Research for two planned tabs in the desktop tools window: the **Patch editor**
(shape and audition one `synth.sfx` Patch) and the **Pattern editor** (tracker
step grid, one Patch per Track). Researched 2026-12-13 from primary sources
only (official manuals and guides, first-party source code). Section and page
numbers refer to the manual versions linked below.

## 1. Question and summary

**Question:** What interaction and widget patterns do these products use for
(a) shaping a synth voice and (b) editing step sequences, and how would each
map onto our Patch fields and Pattern grid?

**Summary.** The patterns that carry over best:

1. **A fixed bank of controls tied to a picture.** Elektron puts 8 parameters
   on screen in the same layout as the 8 physical knobs. Teenage Engineering
   colours each encoder and draws the matching parameter in that colour on the
   screen. Our Patch has 12 fields, so it fits on one page with no paging, and
   the graphics (waveform, envelope) can be the controls themselves.
2. **Drag the envelope nodes directly** (Vital): drag a node sideways for time
   and up/down for level, and turn the mouse wheel to zoom the time axis. Each
   of our envelope shapes (AHD / ADSR / DRUM) has 3–4 handles, so this fits.
3. **Relative drag with a fine modifier, a snap modifier, double-click to
   reset, and modifier-click for typed entry** (Vital slider code, OP-1 field
   "shift for fine tuning", Elektron "press and turn for larger steps").
4. **Make sounds before shaping them** (sfxr family): one-click category
   presets, Randomize, and Mutate (small random nudges), each followed by
   instant playback, plus bfxr's per-parameter lock that keeps a field fixed
   during randomize/mutate.
5. **Grid editing in the tracker style** (M8): the cursor sits on a cell, a
   modifier plus arrows changes the value (fine and coarse), and pressing the
   edit key on an empty cell inserts the last value used. Our step grammar
   (note / `-` / `&`) maps straight onto the M8 phrase N column.
6. **Hold a step, then edit it** (Elektron p-locks, OP-XY): select a step and
   the same controls edit that step's override. The visual cue is the
   difference between overridden and inherited values. Our overrides cover
   only `volume` and `slide`, so this is a small, clean subset of p-locks.

## 2. Per-product patterns

### Elektron (Syntakt, Digitakt II, Model:Cycles)

Sources: [Syntakt User Manual OS 1.42][syn],
[Digitakt II User Manual OS 1.17][dt2],
[Model:Cycles User Manual OS 1.13][mc].

**Shaping a voice**
- *Screen mirrors the knobs.* Parameter positions on screen match the physical
  DATA ENTRY knobs A–H, and some labels name their knob, e.g. "(E)"
  ([syn] 7.5, p.23). There are 8 parameters per page, in groups opened by
  [PARAMETER] keys ([syn] 7 main screen legend, p.22).
- *Coarse by pressing.* Encoders are endless. Press-and-turn changes values
  "at a greater speed" ([syn] 7.3, p.22). [FUNC] while editing jumps to useful
  values, e.g. TUNE moves in whole octaves ([syn] 7.5.2, p.23).
- *Reset:* knob + [NO] resets one parameter, and [PARAMETER] + [PLAY] resets
  the whole page. Holding [PARAMETER] shows every value on the page
  ([syn] 7.5.1, p.23).
- *Page-level randomize and revert:* on Digitakt II, [PARAMETER] + [YES]
  randomizes that page "in a new way" each press, and [PARAMETER] + [NO]
  restores the page's last saved state ([dt2] 11.1, p.53).
- *Restore point:* temporary save/reload of a pattern ([FUNC]+[YES]/[NO])
  lets you tweak freely and undo ([dt2] 10.8.6, p.49).
- *Macros instead of depth:* Model:Cycles has four macro knobs per machine
  (Color, Shape, Sweep, Contour). Each one moves several hidden engine
  parameters ([mc] foreword). Its amp envelope is a single DECAY knob
  ([mc] 10.3.2, p.37). This is close to our one `param` knob per waveform.

**Editing sequences**
- *Grid recording:* the 16 [TRIG] keys toggle steps on the active track. Steps
  are either *note trigs* (red), which play a sound, or *lock trigs* (yellow),
  which only change parameters ([syn] 9.3.1–9.3.2, p.37).
- *Step recording* places a note and moves to the next step automatically.
  [NO] inserts a rest and also advances ([syn] 9.3.4, p.38–39).
- *Parameter locks:* hold a trig and turn a knob. The locked parameter is drawn
  **inverted** and the trig LED blinks. Hold the trig and press the knob to
  remove one lock ([syn] 9.10.1, p.43). While a trig is held, the [PARAMETER]
  keys light up red on pages that contain locks. Hold [TRIG]+[PAGE] or
  [TRIG]+[TRK] and turn a knob to lock every trig on the page or track at
  once ([syn] 9.10.1, p.44).
- *Trig parameters* are a page of their own: NOTE, VEL, LEN, PROB, and also
  PTIM/PORT (portamento time and on/off) ([syn] 10.2, p.50–51). Because they
  can be locked, portamento is a per-step setting, which is the closest match
  to our per-step `slide`.
- *Trig conditions* (probability, FILL, PRE, NEI, 1ST, A:B, …) are a separate
  "conditional lock" that takes the PROB slot ([syn] 9.10.3, p.44–45). We have
  nothing like this. It is noted only for scope.
- *Preview a step:* [TRIG]+[YES] plays one trig with its locks applied
  ([syn] 9.3.2 notes, p.38).
- *Copy/paste/clear* uses three fixed chords (FUNC + RECORD/STOP/PLAY) at
  every scope: pattern, track, page, trig. Repeating a chord undoes it
  ([syn] 7.7, p.23; 9.10.6, p.46). Pasting multiple trigs keeps their
  relative spacing ([syn] 9.10.6).

### Teenage Engineering (OP-1 field, OP-Z, OP-XY, EP-133)

Sources: [OP-1 field guide fw 1.7.0 PDF][op1f], [OP-1 guide: synthesizer
mode][op1s], [OP-Z guide][opz], [OP-XY guide][opxy], [EP-133 guide][ep].

**Shaping a voice**
- *Colour-coded encoders bound to the graphic.* The four colour-coded
  encoders are "related to the graphical interface". Turning one controls the
  parameter drawn in the same colour. Shift + encoder "usually allows for fine
  tuning", and tapping an encoder usually means confirm or return to default
  ([op1f] guide conventions / encoder commands).
- *Envelope screen:* on the OP-1, T2 opens an ADSR screen with blue = attack,
  green = decay, white = sustain, orange = release. The graphic changes colour
  to show which stage is being edited ([op1s] envelope). Holding Shift on that
  screen shows play-mode settings such as portamento ([op1f] envelope).
- *Pages coloured by role:* the OP-Z has four endless dials (green, blue,
  yellow, red) and up to four parameter pages per track, each page with its
  own colour. LED brightness shows the value, and a neutral midpoint is shown
  in green ([opz interface overview][opz-if]). The **blue page is the
  envelope** (attack, decay, sustain, release) on every sound track
  ([opz parameter pages][opz-pp]).
- *Momentary tweak:* hold Shift and turn an OP-Z dial to change a value
  temporarily. Releasing Shift puts it back ([opz-if]). This is useful as an
  "audition variant without committing" gesture.
- *OP-XY:* each of the four encoders (dark gray / mid gray / light gray /
  white) controls one ADSR stage. Clicking an encoder switches between the amp
  and filter envelopes, and Shift opens play mode (portamento amount)
  ([opxy instrument][opxy-ins] 14.2).
- *Minimal envelope:* the EP-133 sound envelope has two knobs only: X =
  attack, Y = release ([ep modes][ep-modes] 8.2.3).

**Editing sequences**
- *Last note is sticky:* on OP-XY, play a key, then each step you press records
  that note. Hold a step to hear it or see its notes ([opxy sequencer][opxy-seq]
  7.1).
- *Hold step + second step = length:* holding one step and pressing a later
  step sets the note length ([opxy-seq] 7.1). This is a direct equivalent of
  writing `&` ties.
- *Hold step + turn knob = parameter lock*; hold a step and press −/+ to
  nudge its timing ([opxy-seq] 7.1).
- *Step components* are per-step modifiers chosen from a palette: hold Shift,
  select steps, press the component key, then set its value with the
  accidental keys ([opxy step components][opxy-sc] 8.2). There are 14 of
  them, including portamento, velocity, ramp, random, skip
  ([opxy-sc] 8.3). The OP-Z works the same way ([opz step
  components][opz-sc] 6.2–6.3).
- *Step recording:* while stopped, hold record and play notes; + skips a step
  and − steps back ([opxy-seq] 7.3). The EP-133 works the same way. Shift +
  knob X sets velocity on the current step and Shift + knob Y sets duration;
  Shift + GROUPB undoes ([ep play and record][ep-pr] 9.2, 9.6).

### sfxr family (jsfxr, bfxr)

Sources: [jsfxr source @ b7b6aa2][jsfxr], [bfxr source][bfxr].

- *Generators first:* jsfxr's left column is a row of one-click buttons:
  Random, Pickup/coin, Laser/shoot, Explosion, Powerup, Hit/hurt, Jump,
  Click, Blip/select, Synth, Tone, then Mutate and Play ([jsfxr]
  `index.html` `#generators`). Each preset is a function that draws random
  values inside ranges that suit the category. For example, `pickupCoin`
  uses a saw wave, attack 0, decay 0.1–0.5, and adds an arpeggio half the
  time ([jsfxr] `sfxr.js` `Params.prototype.pickupCoin`).
- *Mutate:* each parameter has a 50% chance of moving by up to ±0.05
  ([jsfxr] `sfxr.js` `Params.prototype.mutate`). This gives "the same
  sound, slightly different" in one click.
- *Every change plays the sound:* generating, mutating, changing the wave
  radio button and releasing a slider all call `play()`. While dragging, the
  slider only updates its label; it plays on release (`change`, not `input`)
  ([jsfxr] `index.html` slider setup, `gen`, `mut`).
- *Sliders show real units:* sliders run 0..1 internally, but a per-parameter
  converter displays the value in real units next to the slider
  ([jsfxr] `index.html` `convert()`).
- *Hide what doesn't apply:* the duty sliders are disabled unless the wave
  is square or saw ([jsfxr] `index.html` `disable()`). This maps onto our
  `param`, whose meaning depends on `wave`.
- *Shareable state:* parameters are serialized into the URL hash and into a
  copy box ([jsfxr] `play()`). This is our equivalent of the Patch file and a
  copy-as-Lua button.
- *Per-parameter lock:* bfxr keeps a list of locked parameters that
  randomize/mutate skip ([bfxr] `SfxrParams.as` `_lockedParams`,
  `setParamLocked`). Each parameter also has a one-line help string
  ([bfxr] `SfxrParams.as` `ParamData`).

### Vital and Bitwig (direct manipulation on desktop)

Sources: [Vital source @ 636ca0e][vital] (official Vital docs could not be
found; the open-source code is the first-party reference), [Bitwig User
Guide][bw].

- *Envelope node dragging* (Vital `envelope_editor.cpp`): the cursor picks the
  nearest handle. Dragging the attack/hold/release nodes sets time (x). The
  sustain node is 2-D: x sets decay time and y sets sustain level. A handle
  halfway along each segment changes curvature with a vertical drag, and
  double-clicking it resets the curve to linear. **Mouse wheel zooms the time
  window** (4 s by default, clamped to a maximum of 64 s) (`mouseDrag`,
  `mouseDoubleClick`, `mouseWheelMove`, `zoom`). Each node's x is relative
  to the node before it, so moving attack shifts everything after it.
- *Slider/knob conventions* (Vital `synth_slider.cpp`): dragging is
  **relative** (`setSliderSnapsToMousePosition(false)`). **Cmd/Ctrl-drag is
  slow and fine** (`kSlowDragMultiplier`). **Shift-drag snaps** to integer
  steps where defined (`shift_index_amount_`). **Double-click returns to the
  default.** **Alt-click opens a text box**, and the right-click menu has
  "Enter Value". A value popup appears while you drag (`mouseDown`,
  `mouseDrag`, `showPopup`).
- *Modulation display* (Bitwig): when routing, available targets are
  highlighted, current modulated values are shown as markers, and the depth is
  set by dragging the target itself ([bw unified modulation][bw-mod]).
  We have no modulation, but "draw the live value on top of the set value"
  works for a playhead on the envelope.
- *Keyboard coarse/fine* (Bitwig): Up/Down transposes ±1 semitone and
  Shift+Up/Down ±12 semitones. Expression points use fixed coarse and fine
  steps, e.g. gain ±2.5 dB coarse, ±0.5 dB with Shift
  ([bw precise editing][bw-kbd]). Note that this differs from M8, where
  vertical arrows are coarse.
- *Many notes at once* (Bitwig): with several notes selected, the Inspector
  shows the **average** of each value and editing it moves all of them
  ([bw inspecting note clips][bw-insp]). Velocity can be set by dragging
  vertically on the velocity bar ([bw note events][bw-notes]).

### Dirtywave M8 (keyboard-driven tracker)

Source: [M8 Operation Manual v3.2.0 (2023-06-30)][m8]. The PDF is the one
Dirtywave hosts on its store CDN; dirtywave.com itself was not reachable to
confirm the link.

- *Four editing verbs:* EDIT+Left/Right = fine, EDIT+Up/Down = coarse,
  EDIT+OPTION = clear or reset to default, and double-tapping EDIT gives the
  next free slot ([m8] Key Shortcuts p.58). Notes go up a semitone with
  Left/Right and up an octave with Up/Down ([m8] Phrase View p.14).
- *Insert the last value:* EDIT on an empty cell inserts "the last edited or
  deleted value" ([m8] Phrase View Shortcuts p.15). This is the keyboard
  version of OP-XY's sticky last note.
- *Columns:* a phrase is 16 rows. Columns are N (note), V (volume 00–7F,
  default 64), I (instrument), and FX1–3. An empty I lets a note change
  without retriggering ([m8] p.14). `---` is an empty step, and OFF is
  entered as a note value ([m8] p.14, p.20).
- *Selection mode* (SHIFT+OPTION) gives copy/cut/paste. Paste over a
  single-column range **interpolates** it (e.g. a volume ramp), and there are
  also fill and randomize-notes commands ([m8] p.15).
- *Instrument screen:* every value has a visual slider. EDIT+touch sets the
  value from the finger position, and EDIT+OPTION resets to default
  ([m8] Instrument editing p.17).
- *Envelopes with our exact shapes:* M8's modulator types include **AHD,
  ADSR, and DRUM** envelopes. The DRUM envelope has PEAK (transient shape),
  BODY (hold), and DEC parameters. ADSR needs an OFF note to reach release
  ([m8] Instrument Modulation View p.20). This confirms that our three shapes
  are a known trio, and M8's DRUM labels give the editor a vocabulary.

## 3. Mapping table

Patch fields (`synth.sfx` opts) and Pattern grid actions → widget → origin.

| Field / action | Recommended widget and interaction | From |
|---|---|---|
| `wave` | 5 icon toggles, each showing one cycle of the wave. Keys 1–5 pick one. Re-render the waveform preview right away | sfxr wave radios; OP-1 engine screen |
| `param` | One knob/slider whose **label and drawing change with `wave`** (pulse width, skew, softness, phase), shown directly on the waveform preview. Drag the duty edge on SQUARE. Dim it where it has no audible effect | Model:Cycles macros; jsfxr `disable()`; OP-1 colour binding |
| `freq` | Knob with a **note readout** (A4 / 440 Hz). Shift-drag snaps to semitones, Ctrl-drag is fine cents. Alt-click types Hz or a note name. Optional: a small keyboard strip that sets freq and auditions | Vital shift-index snap; Elektron FUNC octave jump; M8 semitone/octave |
| `volume` | Vertical fader 0..1, also shown as the envelope's peak height | Elektron AMP level; Vital envelope y |
| `shape` | 3-way toggle AHD / ADSR / DRUM. **Switches which handles the envelope graph shows** (DRUM uses M8-style labels) | M8 modulator types; OP-XY envelope page |
| `attack` `hold` `decay` `release` | **Draggable nodes on one envelope graph**: x = ms, each node relative to the one before it. Mouse wheel zooms the time axis. Each stage has a matching colour and a matching numeric field below the graph | Vital envelope editor; OP-1/OP-Z colour per stage |
| `sustain` | The sustain node's y (2-D drag together with decay x), ADSR only | Vital sustain node |
| `slide`, `slide_ms` | A **pitch graph** drawn over the envelope's time axis (pitch line bending by `slide` semitones over `slide_ms`). Drag the end point: y = semitones (snapped), x = ms | Vital node idea applied to pitch; sfxr slide sliders |
| Audition | Space or click plays. **Auto-play on mouse release** of any control. Hold-to-play for ADSR (release on key up) | jsfxr play-on-change; M8 OFF needed for release |
| Presets / randomize | Category buttons (coin, jump, laser, hit, blip, drum, bass, pad) as presets with randomized ranges. **Mutate** (±small). Per-field **lock pin** that randomize/mutate skip | jsfxr generators/mutate; bfxr locks; Digitakt II page randomize |
| Revert / undo | "Revert to saved" for the Patch file plus normal undo. Optionally a temporary snapshot slot (A/B) | Digitakt II [PARAMETER]+[NO], temp save/reload |
| Grid: place note | The cursor cell takes a note typed on the keyboard (piano layout across two keyboard rows) or **Enter = last-used note**. Cursor moves down by an "edit step" | M8 EDIT inserts last value; OP-XY sticky note; Elektron step record |
| Grid: rest `-` / tie `&` | Dedicated keys (e.g. `-`/Delete for rest, `&`/Tab for tie). Mouse: click toggles note/rest. **Drag down from a note to draw ties** (hold step + press later step) | OP-XY length gesture; M8 `---`; Elektron [NO] = rest |
| Grid: change pitch | Ctrl/Alt + Left/Right = semitone, + Up/Down = octave (M8). Or mouse wheel over the cell | M8; Bitwig Up/Shift+Up |
| Per-step `volume` override | Selecting a step turns the patch `volume` fader into that **step's override**. Draw it **inverted/highlighted** when set, and clear it per field. Also a small velocity bar in a V column, drag vertically. Ramp by interpolating a selection | Elektron p-locks; M8 V column + interpolate; Bitwig velocity drag/histogram |
| Per-step `slide` override | A boolean toggle per step (a glide glyph in the cell), set with a key or click | Syntakt PORT trig param; OP-XY portamento component |
| Track ↔ Patch | Track header shows the patch name; click to open it in the Patch tab. Hold a step + Space plays that step through its patch | Elektron [TRIG]+[YES] preview; M8 I column |
| Pattern opts | Header fields: `bpm` (drag/type), `steps_per_beat` (stepper), `loop` toggle. Beat lines drawn every `steps_per_beat` rows | Elektron tempo screen; M8 groove ticks |
| Copy/paste/clear | The same three shortcuts at every scope (step, selection, track). Paste keeps relative positions | Elektron 7.7/9.10.6; M8 selection mode |

**Conflicts and gaps the mapping exposes**

- **P-locks vs our two overrides.** An Elektron trig can lock any parameter
  on the parameter pages ([syn] 9.10.1). Ours can override only `volume` and
  `slide`. The "selected step takes over the knobs" gesture therefore applies
  to only two controls. Every other Patch control has to look visibly
  **not lockable** while a step is selected, otherwise users will expect
  Elektron behaviour.
- **Per-step `slide` is a boolean, the Patch `slide` is semitones.**
  `StepParams.slide` is `Option<bool>` (`src/pattern.rs`), while the Patch
  field is a semitone amount over `slide_ms`. Syntakt works the same way: a
  per-trig on/off PORT plus a time ([syn] 10.2.7–10.2.8). Also, no playback
  code reads `StepParams.slide` (grep `src/` finds only parse/test uses), so
  what the toggle does today has to be confirmed before drawing it.
- **No trig conditions, probability, micro-timing, retrig, length, or step
  components.** These make up most of the Elektron/TE step vocabulary. Showing
  them as disabled would promise features we don't have, so it's better to
  leave them out.
- **Ties vs length.** Elektron/TE store a per-step LEN. We store `&` tokens.
  The OP-XY gesture (hold a step, press a later one) can write the `&` run, so
  users get length editing without a new data field.
- **AHD vs DRUM vocabulary.** M8 shows that DRUM has its own params
  (PEAK/BODY/DEC). Ours reuses `attack/hold/decay`. The graph must make clear
  which of our fields each DRUM handle edits.

## 4. Mouse and keyboard translation of hardware gestures

| Hardware gesture | Desktop translation | Basis |
|---|---|---|
| Turn endless encoder | **Vertical relative drag** on the knob/handle (no jump to the mouse position). **Mouse wheel** over the control = one step | Vital `setSliderSnapsToMousePosition(false)`; Elektron relative encoders [syn] 7.3 |
| Press-and-turn (coarse) / Shift+turn (fine) | **Ctrl-drag = fine.** **Shift-drag = snap** to musical units (semitones, 10 ms, 0.05). With the keyboard, follow M8: Left/Right = fine, Up/Down = coarse | Vital Cmd slow / Shift index; OP-1 shift fine; M8 p.58 |
| Tap encoder = default | **Double-click resets** to the default. Right-click menu: Reset, Enter value, Lock (for randomize) | Vital `setDoubleClickReturnValue`; OP-1 tap; Elektron knob+[NO] |
| Colour-coded encoder ↔ graphic | Give each envelope stage a palette colour, used for its node, its segment, and its numeric field. Hovering one highlights the others | OP-1 / OP-Z / OP-XY colour binding |
| Hold trig + turn knob (p-lock) | **Select a step (click or cursor)**: the override-capable controls (`volume`, `slide`) now edit that step and show an "overridden" style. Esc or clicking empty space returns to editing the Patch. Optionally, **hold a modifier while hovering a step** for a momentary lock, closer to the hardware gesture | Elektron 9.10.1; OP-XY 7.1 |
| Hold trig + press knob (clear lock) | Right-click the overridden control → Clear override. Or Delete while that control has focus | Elektron 9.10.1 |
| Hold step + press later step (length) | **Drag down from a note cell** to fill `&` ties. Shift+click a later cell does the same | OP-XY 7.1 |
| Shift + turn = temporary tweak | Hold a key (e.g. Alt) while dragging to **audition a value that springs back** on release. This is optional and the lowest priority | OP-Z Shift momentary |
| Trig key on/off | Click a cell to toggle note (last-used) ↔ rest. Paint by dragging across cells | Elektron grid recording 9.3.2 |
| Step record (auto-advance) | Typing a note writes it and moves the cursor down by "edit step" rows (0 = stay) | Elektron 9.3.4; OP-XY 7.3; M8 |
| FUNC+REC/STOP/PLAY (copy/paste/clear) | Ctrl+C / Ctrl+V / Delete on the current selection, same at every scope. Repeat-to-undo becomes plain Ctrl+Z | Elektron 7.7 |

**Where text boxes fit**

- Every numeric control gets an **inline numeric field** (beside the knob, or
  under each envelope node). Click or Alt-click a knob to focus it, type, then
  Enter commits and Esc cancels. Vital puts its text box over the knob and
  selects all on focus (`synth_slider.cpp` text_entry). M8 shows exact values
  next to every slider.
- `freq` accepts **Hz or a note name** (`A4`, `C#3`), reusing the step-string
  pitch parser. A grid note cell accepts the same tokens.
- Show times in ms and levels in 0..1 (or %) with units, like jsfxr
  `convert()`, so typed and dragged values read the same.
- An optional **raw step-string field per track** (read/write
  `"A3, -, C4, &"`) gives a lossless text path for power users and a check
  that the grid and the step string agree.
- A **"copy as Lua"** button produces the `synth.sfx{...}` table or the
  `pattern.compile` call, similar to jsfxr's serialized copy box.

## 5. Open questions for the design

1. **What does per-step `slide = true` do?** Nothing reads it at playback
   today. Decide its meaning first: glide from the previous note (Syntakt
   PORT, 303-style), or apply the Patch's `slide` on that step. Then decide
   whether a per-step semitone amount is needed.
2. **Is selecting a step the same as "hold to lock"?** Choose between a
   sticky selection that redirects the controls (desktop-friendly) and a
   momentary hold (hardware-faithful). Also decide how non-overridable
   controls look in that mode.
3. **Patch tab and Pattern tab: separate or one screen?** Elektron and TE
   edit the sound and the sequence on one screen with shared knobs. A split
   view (grid on top, the selected track's Patch below) may beat two tabs.
4. **How big are randomize/mutate, and per what?** Decide whether there are
   category presets (and which ones for game SFX vs music), the mutate
   step size, whether `freq` is mutated, and whether locks are saved in the
   Patch file or only in the editor session.
5. **Auto-audition policy:** play on release (jsfxr) or continuously while
   dragging. Also decide how an ADSR patch is auditioned (hold key, or a
   fixed gate length).
6. **Envelope time axis:** fixed window, auto-fit (Vital `magnifyReset`), or
   wheel zoom. Should the axis be in ms only, or also in steps at the
   pattern's BPM? M8 envelopes are tempo-relative in ticks
   ([m8] p.20); ours are ms.
7. **Grid orientation and size:** M8 has 16 rows per phrase. Our tracks can
   have different lengths and wrap independently, so decide how a short track
   is drawn next to a long one, and what an "edit step" default should be.
8. **Note entry on the keyboard:** piano-row mapping (tracker convention,
   but conflicts with tool-window shortcuts) vs M8-style "insert last + nudge".
9. **Is `volume` an absolute per-step value or a multiplier?** The table form
   `{ volume = 0.2 }` reads as absolute. M8's V column is absolute. Bitwig
   edits several notes through their average. Pick one meaning and label the
   column with it.
10. **Undo granularity:** one drag = one undo step, and is undo shared
    between the two tabs? Elektron repeats a chord to undo it and keeps a
    single clipboard ([syn] 7.7). That is too limited for a desktop tool.

[syn]: https://www.elektron.se/wp-content/uploads/2026/10/Syntakt-User-Manual_ENG_OS1.42_260930.pdf
[dt2]: https://elektron.se/wp-content/uploads/2026/10/Digitakt-2-User-Manual_ENG_OS1.17_260930.pdf
[mc]: https://www.elektron.se/media/2024/10/Model-Cycles-User-Manual_ENG_OS1.13_241030.pdf
[op1f]: https://assets.teenage.engineering/_img/69f248938d433104c4dd1846_original.pdf
[op1s]: https://teenage.engineering/guides/op-1/original/synthesizer-mode
[opz]: https://teenage.engineering/guides/op-z
[opz-if]: https://teenage.engineering/guides/op-z/interface-overview
[opz-pp]: https://teenage.engineering/guides/op-z/parameter-pages
[opz-sc]: https://teenage.engineering/guides/op-z/step-components
[opxy]: https://teenage.engineering/guides/op-xy
[opxy-ins]: https://teenage.engineering/guides/op-xy/instrument
[opxy-seq]: https://teenage.engineering/guides/op-xy/sequencer
[opxy-sc]: https://teenage.engineering/guides/op-xy/step-components
[ep]: https://teenage.engineering/guides/ep-133
[ep-modes]: https://teenage.engineering/guides/ep-133/modes
[ep-pr]: https://teenage.engineering/guides/ep-133/play-and-record
[jsfxr]: https://github.com/chr15m/jsfxr/tree/b7b6aa27d62f8f356db267276bf54b451555c49d
[bfxr]: https://github.com/increpare/bfxr/blob/master/src/com/increpare/bfxr/synthesis/Synthesizer/SfxrParams.as
[vital]: https://github.com/mtytel/vital/tree/636ca0ef517a4db087a6a08a6a8a5e704e21f836/src/interface/editor_components
[bw]: https://www.bitwig.com/userguide/latest/
[bw-mod]: https://www.bitwig.com/userguide/latest/the_unified_modulation_system/
[bw-kbd]: https://www.bitwig.com/userguide/latest/precise_editing_notes/
[bw-insp]: https://www.bitwig.com/userguide/latest/inspecting_note_clips/
[bw-notes]: https://www.bitwig.com/userguide/latest/working_with_note_events/
[m8]: https://cdn.shopify.com/s/files/1/0455/0485/6229/files/m8_operation_manual_v20230630.pdf
