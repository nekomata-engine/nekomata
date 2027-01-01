# Factory preset recipes: a synthesis recipe for every target sound

Research for ticket #278 of spec #274 (**model inits** and **factory
presets**, ADR 0022). Researched 2026-12-17 from primary sources: Gordon
Reid's *Synth Secrets* series in Sound On Sound ([index][ss]), John
Chowning's 1973 FM paper ([C73]), the Plaits manual ([pm]) and source
([ps]), nekomata's own port in `src/plaits/`, and the sfxr source for the
game sound effects ([sfxr]). Every recipe below is written in our own
words. No preset data, no Yamaha voice bytes and no manual text are copied:
the DX7 layouts are designs for nekomata, and the numbers are our starting
points, to be tuned by ear in the listening pass.

## 1. Question and summary

**Question:** for each target sound in #274, what makes it, and how do we
build it from one or two **parts** (a Plaits **model** with harmonics,
timbre, morph, aux, a filter, the low-pass gate, four **modulators**), dry,
with no new DSP?

**Summary.**

1. Most targets have a direct model: the drums (`BASS_DRUM`, `SNARE`,
   `HI_HAT`), plucked strings (`STRING`), mallets and bells (`MODAL`),
   string ensembles (`STRING_MACHINE`), acid bass (`VA_VCF`), supersaw
   (`SWARM`), organ (`ADDITIVE` aux, or a DX7 voice on algorithm 32),
   vowels and choir (`SPEECH`). For these the recipe is mostly picking the
   right corner of the three controls.
2. The classic subtractive recipes (brass, strings, flute, clarinet) map
   onto `VA` or `VA_VCF` with an envelope on the filter. `VA_VCF`'s timbre
   is a cutoff that tracks the note; a part's own filter (`cutoff`) does
   not track, so a filter envelope on a pitched preset is best aimed at
   `VA_VCF`'s **timbre**, not at `CUTOFF`.
3. Chowning's FM recipes ([C73] pp. 532-533) map onto `FM2` almost one to
   one: harmonics picks the ratio (it sticks on musical ones, table in
   §2.3), timbre the depth, and an envelope aimed at `TIMBRE` gives the
   index envelope his brass, bell and drum tones rely on.
4. Five DX7 voices are worth writing for nekomata beyond the four it ships
   (`e_piano`, `bell`, `bass`, `brass`): a drawbar organ, timpani, a glass
   bell, a wood/mallet hit and a soft pad (§3-§6). Layouts in §2.4's terms.
5. Dry substitutes: space comes from a second part detuned a few cents, a
   delayed second part as a single echo, long releases, `PARTICLE`'s built-in
   diffuser and `STRING_MACHINE`'s built-in ensemble. Drive comes from
   `WAVESHAPING` timbre, `VA_VCF` harmonics above 0.7, `BASS_DRUM`
   harmonics above 0.5, `FM2` morph (feedback) and `VA`'s hard-sync aux
   (§2.5).
6. A per-model coverage table (§9) shows every one of the 22 models in at
   least two recipes, as #274 requires.

## 2. How to read a recipe

### 2.1 Controls and units (from the port)

| Control | Range and meaning | Source |
|---|---|---|
| `harmonics`, `timbre`, `morph` | 0-1, per model (each recipe says which does what) | `src/plaits/*.rs` module docs |
| `aux` | 0 = main output, 1 = aux output, crossfade between | `src/plaits/tone.rs` |
| `filter`, `cutoff`, `resonance` | `LOWPASS`/`HIGHPASS`/`BANDPASS`/`NOTCH`; cutoff 0 = 16 Hz, 1 = 16 kHz, an octave per 0.1 (0.5 ≈ 500 Hz, 0.6 ≈ 1 kHz, 0.7 ≈ 2 kHz, 0.8 ≈ 4 kHz). **Does not follow the note.** | `src/plaits/tone.rs` |
| `low_pass_gate`, `gate_decay`, `gate_color` | decay: a few ms at 0, seconds at 1; colour: dark (filter closes with the level) at 0, bright at 1 | `src/plaits/low_pass_gate.rs`, [pm] |
| `transpose`, `detune`, `pin`, `delay` | semitones, cents, a fixed Hz, ms before the part starts | `src/tools/instrument_doc.rs` |
| Modulator dests | `LEVEL` (0-1, multiplies), `PITCH` (semitones), `HARMONICS`/`TIMBRE`/`MORPH`/`CUTOFF`/`RESONANCE`/`AUX` (offset -1..1, clamped) | `src/modulator.rs` |
| Envelopes | `AHD`, `ADSR`, `DRUM`, times in ms; `hold = synth.FOREVER` makes a ramp that stays | `src/modulator.rs` |
| LFOs | `LFO_TRIANGLE`/`SINE`/`RAMP_UP`/`RAMP_DOWN`/`SQUARE`, `rate` in Hz or `sync` to a beat division; swing -1..1 (0..1 dipping from full on `LEVEL`); no delay or fade-in | `src/modulator.rs` |

Two limits shape several recipes:

- **No delayed vibrato.** An LFO starts at full depth with the note. Real
  strings and brass bring vibrato in late ([SS25], [SS49]). Keep pitch LFOs
  shallow (0.08-0.15 semitones), or put the vibrato on a second part that
  enters late (`delay`) and is mixed lower.
- **No velocity.** Accent is fixed (`DEFAULT_ACCENT` = 0.8). Velocity-driven
  brightness, which brass and piano recipes lean on, becomes a fixed
  brightness; step volume changes level only. On `SIX_OP`, harmonics is the
  velocity, fixed per instrument.

Models that **shape their own decay** (`STRING`, `MODAL`, `BASS_DRUM`,
`SNARE`, `HI_HAT`, `SIX_OP`) need no level envelope; their decay lives on a
control (morph for the drums, string and modal; the DX7 envelopes and
morph for `SIX_OP`). Every other model needs a level modulator or the low-pass
gate, or it drones.

### 2.2 The models used most, by control

Paraphrased from the port's module docs, checked against the code and
the Plaits manual ([pm]):

- `VA`: harmonics detunes the second oscillator, **0.5 = unison**, just off
  0.5 a chorus, further out a fifth, an octave, an octave and fifth.
  Timbre: pulse width, then hard-sync above 0.5. Morph: saw (0) to notched
  saw to triangle (1). Aux: two hard-synced waveshapes (a sync lead).
  `src/plaits/virtual_analog.rs`.
- `VA_VCF`: timbre = filter cutoff **relative to the note** (0.2 ≈ at the
  note, +0.1 ≈ one octave up), so it tracks the keyboard. Harmonics = filter
  character: 0.5 = no resonance, toward 0 = four-pole with rising
  resonance, toward 1 = two-pole with resonance and more drive. Morph =
  waveform, with a sub-octave entering at both ends. Aux = the high-pass.
  `src/plaits/virtual_analog_vcf.rs`.
- `WAVESHAPING`: triangle (morph skews toward ramp) through a shaper
  (harmonics, 0.5 = none) and a folder (timbre = fold amount).
- `FM2`: harmonics = modulator:carrier ratio (table below), timbre = depth
  (index rises with timbre squared), morph = feedback (below 0.5 on the
  modulator's phase, above on its output; 0.5 = none). Aux: a sub-octave
  sine modulated by the carrier.
- `STRING`: harmonics = structure: **0.25 = a pure harmonic string**,
  below = a buzzing curved bridge, above = stiffness/dispersion (piano,
  then bell-like). Timbre = brightness of the pluck, morph = decay
  (longer up, near-infinite at the top). Aux: the bare excitation.
  `src/plaits/string.rs`.
- `MODAL`: harmonics = material: 0.25-0.3 harmonic partials, below =
  compressed, above = stretched (bars, then plates and bells near 0.85+).
  Timbre = mallet brightness, morph = decay. Aux: the strike click alone.
  `src/plaits/modal.rs` (stiffness table in `resources.rs`).
- `BASS_DRUM`: harmonics = attack sharpness, then self-FM, then
  overdrive above 0.5; timbre = brightness; morph = decay. Main = 808-like
  (pinged resonant filter), aux = 909-like (swept sine with a click).
- `SNARE`: harmonics = snappy (noise against shell), timbre = shell mode
  balance, morph = decay. Main 808-like, aux 909-like.
- `HI_HAT`: harmonics = metal against filtered noise, timbre = high-pass
  cutoff, morph = decay. Main = six detuned squares (808), aux =
  ring-modulated pairs.
- `FILTERED_NOISE`: harmonics = filter mode low-pass → band-pass → high-pass
  (and its frequency around the note), timbre = noise clock (rumbling
  sample-and-hold low, white hiss high), morph = resonance. Aux: two
  band-passes.
- `SWARM`: harmonics = pitch spread of eight saws, timbre = grain
  density, morph = grain length; near 1 the grains join into steady
  oscillators (a supersaw).
- `PARTICLE`: timbre = density, harmonics = pitch scatter, morph above
  0.5 = resonance of each click's filter, **below 0.5 = a built-in
  diffuser (reverb-like smear)**.
- `SPEECH`: harmonics crossfades three vowel engines: formant filters on a
  pulse (low), SAM's sines (middle, ≈0.5), LPC-10 (high). Morph = vowel,
  timbre = throat size. No words needed. `src/plaits/speech/mod.rs`.
- `CHORDS`, `STRING_MACHINE`, `CHIPTUNE`: harmonics picks the chord (octave,
  fifth, sus4, minor, m7, m9, m11, 6/9, maj9, maj7, major). `CHORDS` morph
  walks organ and string registrations then wavetables; `STRING_MACHINE`
  morph walks saw (string) to square (organ), timbre = filter and, away
  from 0.5, the ensemble chorus; `CHIPTUNE` timbre = inversion, morph =
  square sync, **aux = the triangle bass an octave down**.
- `ADDITIVE`: timbre = where the harmonic peak sits, morph = how narrow,
  harmonics = ripples. **Aux = the same over the eight drawbar harmonics
  of a tonewheel organ.**
- `SIX_OP`: a DX7 voice; harmonics = velocity, timbre = offset on every
  modulator's level (brighter/darker), morph = envelope stretch (below 0.5
  longer, above shorter). Shapes its own decay.

### 2.3 `FM2` ratio plateaus

`FM2`'s harmonics reads a quantizer table that holds still on musical
ratios (`LUT_FM_FREQUENCY_QUANTIZER` in `src/plaits/resources.rs`, read in
`src/plaits/fm2.rs`). Modulator:carrier ratio by harmonics, at the middle of
each plateau:

| harmonics | ≈0.01 | 0.11 | 0.235 | 0.336 | 0.43 | 0.477 | 0.547 | 0.594 | 0.648 | 0.672 | 0.75 | 0.86 | 0.98 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| ratio | 0.5 | 0.707 | 1.0 | 1.414 | 1.75 | 2.0 | 2.25 | 2.75 | 3.0 | π | 4.0 | 5.0 | 8.0 |

### 2.4 Writing a DX7 voice of our own

nekomata's voices are built in `src/plaits/six_op/dx7.rs` with
`shipped(name, algorithm, feedback, [op(rates, levels, level, coarse,
velocity), ...])`, operator 1 first, with `.fine(n)` and `.detune(n)`.
Every parameter is 0-99 unless noted. An operator's envelope rises at rate
R1 to level L1, moves at R2 to L2, at R3 to L3 (held while the key is
down), and at R4 to L4 after release; a higher rate is faster. Coarse 0
means a ratio of 0.5; `fine` adds a percentage of the coarse ratio. Only
**carriers** are heard; a **modulator**'s output level and envelope are
its FM depth over time, so a modulator envelope that decays faster than
its carrier gives a tone that starts bright and mellows (Chowning's
central idea, [C73] p. 533; [SS12], [SS13]).

Algorithms used below, read from the port's opcode table
(`src/plaits/six_op/operator.rs`):

- **1**: 6→5→4→3 and 2→1; carriers 1 and 3; feedback on 6.
- **5**: three pairs, 2→1, 4→3, 6→5; carriers 1, 3, 5; feedback on 6.
- **16**: one carrier (1) modulated by 2, by 3 (itself fed by 4) and by
  5 (itself fed by 6); feedback on 6.
- **22**: 2→1, and 6 feeding 3, 4 and 5; carriers 1, 3, 4, 5; feedback on 6.
- **31**: 6→5; carriers 1-5; feedback on 6.
- **32**: six carriers, feedback on 6 (additive).

The DX7 voices proposed below are layouts and envelope shapes, not tuned
patches; their numbers are a first guess to adjust by ear.

### 2.5 Dry substitutes for effects and drive

When this was written, factory presets carried no send effects (ADR 0021,
#275). They now carry reverb and delay levels where space suits them (ADR
0027, #311); the substitutes below still give the dry presets their space and
drive. What each effect becomes:

| Effect the recipe wants | Dry substitute |
|---|---|
| Chorus / ensemble | Second part, same model, `detune` ±5-12 cents; or `STRING_MACHINE` (built-in ensemble, timbre away from 0.5); or `VA` harmonics just off 0.5; or `SWARM` |
| Reverb tail | Long ADSR release or `gate_decay` near 1; a second part with a slower attack and longer release, lower `amp`, darker `cutoff`; `PARTICLE` morph < 0.5 (diffuser) for a wet texture |
| Echo | Second part, same settings, `delay` 120-375 ms (a beat division at the demo's tempo), `amp` 0.3-0.5, `cutoff` lower: one repeat |
| Overdrive / distortion | `WAVESHAPING` timbre 0.6-0.9; `VA_VCF` harmonics 0.75-1 (its drive stage); `BASS_DRUM` harmonics 0.6-1; `FM2` morph 0.75-1; `VA` aux (hard sync); then a part `LOWPASS` near 0.75 (≈3 kHz) as a speaker cabinet |
| Rotary speaker / vibrato scanner | `LFO_SINE` 5.5-7 Hz on `PITCH` (±0.1 semitone) plus a slower one on `CUTOFF` or `AUX` |
| Phaser | `LFO_TRIANGLE` 0.3-1 Hz on `CUTOFF` of a `NOTCH` filter with resonance 0.3 |

## 3. Symphonic

### 3.1 Strings (`pad_strings`, `orch_strings`)

**Ingredients.** A bowed string is close to a sawtooth; its body adds fixed
formants (near 300 Hz, 700 Hz and a broad one near 3 kHz), the bow gives a
slow attack, and vibrato around 5-8 Hz arrives after the note starts
([SS48], [SS49]). An ensemble is many slightly detuned saws; string
machines got it from divide-down saws and a chorus ([SS46], [SS47]).

**Part A: `STRING_MACHINE`.** Harmonics 0 (octave "chord", so the part
plays a single note with octave reinforcement), morph 0-0.2 (saw, string
registration), timbre 0.7 (open filter, ensemble on). ADSR on `LEVEL`:
attack 250 ms, decay 300, sustain 0.85, release 600. `LFO_SINE` 0.3 Hz on
`TIMBRE` ±0.08 for movement.

**Part B: `VA` saw** (morph 0, timbre 0, harmonics 0.52 for a slight
unison chorus), `detune` +7 cents, part `BANDPASS` near 0.55 (≈700 Hz) with
resonance 0.25 for a body formant, `amp` 0.5. Same ADSR, attack 400. An
`LFO_SINE` 5.5 Hz on `PITCH` ±0.1 gives the vibrato; it sits on the quieter
part, so it reads as ensemble shimmer rather than a vibrato from the first
moment.

**Variants.** Staccato section: attack 15, decay 180, sustain 0.3, release
120. Solo violin: `VA_VCF` (morph 0, harmonics 0.5, timbre 0.55) with the
5.5 Hz pitch LFO on the only part.

**Sources.** [SS46], [SS47], [SS48], [SS49], [SS51]; `STRING_MACHINE`
from [ps] `engine2/string_machine_engine`.

### 3.2 Brass (`orch_brass`, `orch_horn`)

**Ingredients.** A bright, rich wave whose harmonics grow with loudness; a
fast attack that briefly overshoots in brightness before settling (the
"blat"), then a sustain; a short release ([SS25], [SS26]). Chowning's
version: carrier and modulator at 1:1, with the index following the
amplitude envelope, so the spectrum widens with level ([C73] p. 532,
brass, Fig. 11).

**Part A: `VA_VCF`.** Morph 0.1 (saw), harmonics 0.45 (four-pole, gentle
resonance). Timbre 0.25 at rest. ADSR on `LEVEL`: attack 40, decay 150,
sustain 0.85, release 150. ADSR on `TIMBRE`: amount +0.3, attack 60, decay
250, sustain 0.4, release 150: the filter opens past its sustain and
settles, the overshoot.

**Part B: `FM2`** (Chowning's brass). Harmonics 0.235 (1:1), timbre 0.35,
morph 0.5. ADSR on `LEVEL` (attack 50, decay 200, sustain 0.8, release 150)
and the same shape on `TIMBRE` amount +0.35 so the index tracks the level.
`amp` 0.5, `detune` -5 cents.

**FM alternative.** The shipped `brass` DX7 voice (algorithm 22, three
swelling carriers under one feedback modulator). For a horn, a second voice
of our own: algorithm 16, carrier 1 at ratio 1; modulators 2 (ratio 1,
level ~70) and 3←4 (ratios 1 and 1, levels ~65/60) with envelopes that
rise slower than the carrier's (R1 ~55 against the carrier's ~65) and
overshoot (L1 99, L2 85); 5←6 at ratio 1 with feedback 6 and a low level
(~45) for the buzz. Morph 0.5, harmonics 0.7.

**Sources.** [SS25], [SS26], [SS27], [C73] (brass simulation, p. 532),
`src/plaits/six_op/dx7.rs` (`brass`).

### 3.3 Woodwind (`orch_flute`, `orch_clarinet`, `orch_oboe`)

**Flute ingredients.** A soft, nearly pure tone: high-pass a few hundred Hz,
low-pass near 2 kHz, a slightly slow attack, full sustain, and a 5-6 Hz
wobble on brightness (not pitch) from breath pressure ([SS53], [SS54]).

- **Part A: `VA`** morph 0.95 (a narrow pulse: section 7.1 says why not
  1), timbre 0, `amp` 1.8. Part `LOWPASS` 0.7
  (≈2 kHz), resonance 0.2. ADSR on `LEVEL`: attack 70, decay 100, sustain
  1, release 120. `LFO_SINE` 5.5 Hz on `CUTOFF` ±0.04.
- **Part B (breath): `FILTERED_NOISE`**, harmonics 0.5 (band-pass), timbre
  1 (white), morph 0.3, `transpose` +24, `amp` 0.48, same ADSR. A touch
  of air the article leaves out; drop it if it sounds hissy.

**Clarinet ingredients.** Mostly odd harmonics, from a closed tube
([SS24]). Chowning gets it with carrier:modulator 3:2, the played pitch
sitting a twelfth (×3) below the carrier, the index falling as the level
rises ([C73] p. 532).

- **Part A: `VA`** square: timbre 0.5 (pulse width 0.5), morph 1 (saw
  gain to its floor). Part `LOWPASS` 0.72. ADSR: attack 30, decay 80,
  sustain 0.9, release 90.
- **Part B: `FM2`** harmonics ≈0.09 (between table points, ratio ≈0.667,
  i.e. 2:3; no plateau sits there, so set it by ear until the beating
  stops). With carrier:modulator 3:2 the fundamental is a third of the
  carrier, 19 semitones below it, so `transpose` +19 (`detune` +2) puts
  that fundamental on the note. Timbre 0.5 with an AHD on `TIMBRE` amount
  -0.2 over the attack (the index falls as the note grows, Chowning's
  inverse index). `amp` 0.6. Drop Part B if the reed sounds out of tune.

**Oboe / double reed.** `FORMANT` (the grain engine), timbre ≈0.55 (formant
near 1.2 kHz), harmonics 0.6, morph 0.4, ADSR as the clarinet; nasal by
construction ([SS23]: a harmonic source through fixed formants).

**Sources.** [SS23], [SS24], [SS53], [SS54], [C73].

### 3.4 Timpani (`orch_timpani`)

**Ingredients.** A pitched drum with four main modes near 1.0, 1.5, 1.98
and 2.44 times the principal, falling in level roughly 5:4:3:1, the higher
modes decaying faster; a short inharmonic strike; a little brightness on
the attack that darkens ([SS31], [SS32]).

**Part A: `MODAL`.** Harmonics 0.32 (just past the harmonic setting, so
the partials stretch a little), timbre 0.3 (soft mallet), morph 0.65 (long
ring). No level envelope (it decays itself). A `DRUM` envelope on `PITCH`,
amount +0.4, decay 120: the head's pitch settles after the hit.

**Part B: `BASS_DRUM`** aux (909, `aux` = 1), harmonics 0.15, timbre 0.2,
morph 0.5, `amp` 0.5: a low thump under the modes.

**FM alternative: a DX7 voice of our own, algorithm 31.** Carriers 1-4 at
ratios 1.0, 1.5 (coarse 1, fine 50), 1.98 (coarse 1, fine 98) and 2.44
(coarse 2, fine 22), levels about 99, 94, 88, 75 (the 5:4:3:1 balance on a
log scale), decay rates rising with ratio (R2 ~30, 34, 38, 44), all L2-L4
at 0. Carrier 5 at ratio 3.5 modulated by 6 (ratio 7, feedback 7, a very
fast decay, R1 99, R2 ~85) is the strike noise. Shapes its own decay; morph
lengthens or shortens it.

**Sources.** [SS31], [SS32] (mode ratios and balance).

### 3.5 Reverse crash (`orch_reverse_crash`, `fx_swell`)

**Ingredients.** A cymbal's dense, inharmonic noise ([SS37], [SS38]) with
its envelope reversed: a slow swell that stops dead. A real cymbal model
decays by itself and can't be reversed, so the swell must come from a model
that holds.

**Part A: `FILTERED_NOISE`.** Harmonics 0.85 (high-pass), timbre 1 (white),
morph 0.35. AHD on `LEVEL`: attack 1500, hold 0, decay 25. AHD on
`HARMONICS` amount -0.25 with the same timing (the filter sweeps down,
widening as it swells).

**Part B: `PARTICLE`**, pinned near 6 kHz (`pin = 6000`), timbre 0.9
(dense), harmonics 0.6 (scattered), morph 0.75 (ringing clicks, metallic),
same AHD, `amp` 0.5. The tones of the rings stand in for a cymbal's
modes.

**Sources.** [SS37], [SS38], [SS39].

### 3.6 Choir (`voice_choir`, `orch_choir`)

**Ingredients.** Vowels are a harmonic source through two or three
formants (for example "ee" near 270/2300/3000 Hz, "oo" near 300/870/2250
Hz) ([SS23]). A choir is several such voices, slightly out of tune with
each other, with slow attacks.

**Part A: `SPEECH`.** Harmonics 0.5 (SAM's sines, the smoothest vowels),
morph 0.3 (an "ah"-to-"oh" region; pick by ear), timbre 0.45. ADSR on
`LEVEL`: attack 300, decay 200, sustain 0.9, release 700. `LFO_SINE` 0.15
Hz on `MORPH` ±0.06: the vowel drifts.

**Part B: `SPEECH`**, harmonics 0.25 (formant filters on a pulse, a reedier
tone), `detune` +10 cents, timbre 0.5 (a different throat size, a second
singer), same ADSR, `amp` 0.7. An `LFO_SINE` 5 Hz on `PITCH` ±0.08 for a
mild vibrato.

**Alternative:** `FORMANT` aux with timbre swept by a slow LFO, mixed under
`STRING_MACHINE`, for a "string choir".

**Sources.** [SS15], [SS23]; `SPEECH` from [ps] `engine/speech_engine`
and `src/plaits/speech/mod.rs`.

### 3.7 Harp (`pluck_harp`, `orch_harp`)

**Ingredients.** A plucked, nearly harmonic string. Where it's plucked
removes harmonics (plucking at 1/n of the length removes every nth); a
soft finger dulls the top; the tone darkens as it decays ([SS28]).

**Part A: `STRING`.** Harmonics 0.25 (harmonic, no buzz), timbre 0.45
(finger, not plectrum), morph 0.7 (long ring). Decays itself; three strings
take turns, so arpeggios ring into each other like a real harp.

**Part B: `MODAL`**, harmonics 0.27, timbre 0.6, morph 0.45, `amp` 0.35,
`transpose` +12: the bright soundboard ring at the start.

**Alternative:** `VA` triangle (morph 1) with the low-pass gate on
(`gate_decay` 0.6, `gate_color` 0.3): Plaits' own pluck.

**Sources.** [SS28], [SS29]; [pm] (string model, low-pass gate).

## 4. Rock

### 4.1 Drum kit (`drums_rock_kick`, `drums_rock_snare`, `drums_rock_hat`, `drums_rock_crash`, `drums_rock_tom`)

**Kick ingredients.** A resonant filter (or sine) pinged by a pulse with a
falling pitch sweep, an instant attack that gives the click, and a decay to
silence ([SS33], [SS34]). An acoustic kick is shorter and has more beater.

- **`BASS_DRUM`**, pinned (`pin = 55`), aux 1 (909-like, more click),
  harmonics 0.3 (sharp attack, no drive), timbre 0.55, morph 0.3 (short).
  **Part B** (beater): `FILTERED_NOISE` band-pass, `pin = 3000`, `DRUM`
  decay 12 on `LEVEL`, `amp` 0.25.

**Snare ingredients.** A shell tone (two or three modes) plus band-passed
noise for the wires, both with short decays ([SS35], [SS36]).

- **`SNARE`**, pinned (`pin = 190`), aux 0.4 (between the two designs),
  harmonics 0.7 (more wire), timbre 0.5, morph 0.45. Part B, room: the
  same `SNARE` at `delay` 25, `amp` 0.3, morph 0.65 and `LOWPASS` 0.65.

**Hi-hat ingredients.** Six inharmonic squares, band-passed and
high-passed, with a fast decay; open hats decay longer ([SS37], [SS39]).

- **`HI_HAT`**, `pin = 400`, aux 0 (808 squares), harmonics 0.6 (more
  noise for a real hat), timbre 0.6, morph 0.2 (closed). Open hat: morph
  0.6 (`drums_rock_hat_open`).

**Crash.** `HI_HAT` aux 1 (ring-modulated, clangier), harmonics 0.4,
timbre 0.45, morph 0.9 (long); Part B `FILTERED_NOISE` high-pass (harmonics
0.9), AHD attack 1, decay 1400, `amp` 0.4, for the wash.

**Ride.** `synth.RIDE`, nekomata's own model (ADR 0037): `pin = 262` with
aux 0.3 for a washy one, `pin = 200` and harmonics 0.1 for the bell. The same
bands as a crash, without the ping, convinced nobody by ear: a real crash is
a sample part's job.

**Sampled crash and hats** (`drums_sampled_crash`, `drums_sampled_hat`,
`drums_sampled_hat_open`). A sample part at its recorded speed (C4), degrade
0.1 (32 kHz) for an early sampled drum machine's grain. The crash fades with
an `AHD` of 4000 ms; both hats play one open hat, cut by a `DRUM` of 120 ms or
an `AHD` of 900 ms. The stand-ins in `examples/presets/sfx/` are dry bounces of
`drums_crash_bright` (its first 2.5 s) and `drums_hat_open` (0.8 s), the last
30% faded out, normalized to -1 dBFS as recordings usually are; `just stand-ins`
regenerates them.

**Tom.** `BASS_DRUM` aux 0, unpinned (the note sets the pitch, so one
preset plays every tom), harmonics 0.2, timbre 0.45, morph 0.45; or
`MODAL` harmonics 0.28, timbre 0.4, morph 0.4 with a `DRUM` pitch envelope
amount +2, decay 80.

**Sources.** [SS33]-[SS39]; [pm] (drum controls).

### 4.2 Bass guitar (`bass_finger`, `bass_pick`)

**Ingredients.** A plucked string: bright attack, a body that darkens over
the note, mostly harmonic; a pick adds a sharper transient ([SS28],
[SS30]).

- **Part A: `STRING`**, harmonics 0.25, timbre 0.3 (finger; 0.5 for pick),
  morph 0.5, `amp` 4.2 for pick. **Part B: `VA_VCF`**, morph 0.65,
  harmonics 0.5, timbre 0.35 (filter near the note), ADSR `LEVEL` attack 20
  (the string is the pick), decay 400, sustain 0.6, release 80, AHD on
  `TIMBRE` amount +0.15 decay 120, `amp` 1.4.
  Part B holds the low end steady under the string's ring.
- **FM alternative.** The shipped `bass` DX7 voice; harmonics 0.6.

**Sources.** [SS28], [SS30].

### 4.3 Overdriven guitar: lead and rhythm (`lead_drive`, `lead_rhythm_power`)

**Ingredients.** A guitar string's plucked attack into a clipping amplifier
and a speaker that cuts everything above a few kHz ([SS29], [SS30]). We
have no clipper, so the drive comes from models that fold or saturate
(§2.5).

**Lead.**

- **Part A: `WAVESHAPING`**, harmonics 0.7 (a shaper curve), timbre 0.7
  (heavy fold: the drive), morph 0.6. Part `LOWPASS` 0.76 (≈3 kHz),
  resonance 0.2 (cabinet). ADSR `LEVEL`: attack 4, decay 300, sustain 0.75,
  release 150. `LFO_SINE` 5.5 Hz on `PITCH` ±0.15 (finger vibrato).
- **Part B: `VA` aux** (hard sync), timbre 0.6, `detune` +6, `amp` 0.5,
  same filter and envelope: the second string's beating thickens it.

**Rhythm (power chord).**

- **Part A: `VA_VCF`**, harmonics 0.9 (two-pole with drive), morph 0.1,
  timbre 0.45. Part `LOWPASS` 0.74. ADSR attack 2, decay 250, sustain 0.6,
  release 60. Low-pass gate off.
- **Part B:** the same at `transpose` +7 (the fifth), `amp` 0.8. Palm mute
  variant: sustain 0, decay 90.

**Sources.** [SS29], [SS30]; drive substitutes from the port
(`waveshaping.rs`, `virtual_analog_vcf.rs`).

### 4.4 Organ (`keys_organ_rock`, `keys_organ_church`)

**Ingredients.** A tonewheel organ is additive: drawbars at 16', 5⅓', 8',
4', 2⅔', 2', 1⅗', 1⅓' and 1' set sine levels at harmonics 1, 3, 2, 4, 6, 8,
10, 12, 16 of the 16' pitch ([SS55], [SS56]). It has a gate envelope (on
and off, no decay), key click, a percussion blip on the 2nd or 3rd
harmonic that decays fast, and a scanner vibrato/chorus ([SS57]).

- **Part A: `ADDITIVE` aux 1** (drawbar harmonics), timbre 0.35, morph
  0.3 (broad), harmonics 0.2. ADSR `LEVEL` attack 3, decay 0, sustain 1,
  release 25.
- **Part B (percussion): `FM2`** harmonics 0.235, timbre 0 (a sine),
  `transpose` +19 (the 2⅔' third harmonic), AHD `LEVEL` attack 1, decay
  220, `amp` 0.5. Key click: an extra `DRUM` modulator on Part A's `AUX`,
  amount -0.5, decay 8: a few ms of the main output's different harmonic
  set reads as a click. Tune by ear, or leave it out.
- Rotary speaker: `LFO_SINE` 6.5 Hz on Part A `PITCH` ±0.08.

**FM alternative: a drawbar organ DX7 voice of our own, algorithm 32.**
Six carriers at ratios 0.5 (coarse 0), 1, 1.5 (coarse 1, fine 50), 2, 3, 4:
the 16', 8', 5⅓', 4', 2⅔' and 2' drawbars. Levels set the registration.
Envelopes R1 99, L1-L3 99, R4 ~80, L4 0 (organ gate). Feedback on 6 at 1-2
for a slightly gritty top. Harmonics (velocity) 0.8, velocity sensitivity
0 on every operator. For the church organ, raise ratios 0.5 and 4 and drop
1.5: a principal chorus.

**Sources.** [SS55], [SS56], [SS57], [SS58].

### 4.5 Electric piano (`keys_epiano`, `keys_epiano_soft`)

**Ingredients.** A struck tine: a bright, inharmonic attack that decays in
a fraction of a second, over a near-sine body that rings for seconds;
harder hits are brighter ([SS42] on struck strings; [C73] on index
envelopes for struck tones). FM suits it: a high-ratio modulator on a fast
envelope makes the "tine" bark, a 1:1 pair the body.

- **`SIX_OP` with the shipped `e_piano`** (algorithm 5: body pair 1:1,
  tine pair with a ratio-14 modulator on a short envelope, a detuned
  shimmer pair). Harmonics 0.75 (velocity), timbre 0.5, morph 0.5.
- **Soft variant:** the same voice, harmonics 0.45 (the tine modulator's
  velocity sensitivity dims it), timbre 0.4. Part B: `VA` triangle,
  `transpose` 0, low-pass gate on (`gate_decay` 0.75, `gate_color` 0.2),
  `amp` 0.3, for a rounder body.
- **Non-FM alternative:** `STRING` harmonics 0.55 (stiff, piano-like
  partials), timbre 0.35, morph 0.65, with `MODAL` at harmonics 0.7,
  `transpose` +24, `amp` 0.25 for the tine ping.

**Sources.** [C73], [SS13], [SS42]; `src/plaits/six_op/dx7.rs` (`e_piano`).

## 5. Electro

### 5.1 Analog-style kick (`drums_808_kick`, `drums_909_kick`)

**Ingredients.** As §4.1: a pinged resonant filter (808) or a swept sine
with a click (909), long tail for 808 ([SS33], [SS34]).

- **808:** `BASS_DRUM` aux 0, `pin = 50`, harmonics 0.1 (soft attack),
  timbre 0.3, morph 0.75 (long boom).
- **What shipped for the 909** (`drums_click_kick` and its variants): a
  `DRUM` envelope on `PITCH`, amount 12-14 and decay 24-45, gives the punch
  the model lacks alone. Longer morph and a lower pin make it deep,
  harmonics 0.85 drives it, amount 24 sweeps it, and a 10 ms noise part adds
  a beater's snap.
- **Early sampling drum machines** (`drums_dry_kick`, `drums_tight_kick`,
  `drums_dry_snare`): a short aux kick or snare at `degrade` 1/6, which
  plays it at 24 kHz.
- **909:** `BASS_DRUM` aux 1, `pin = 55`, harmonics 0.45 (sharp attack with
  self-FM), timbre 0.6, morph 0.45. Harder: harmonics 0.7 (overdrive).
- **FM kick** (two parts' worth): `FM2` harmonics 0.235, timbre 0.6, `DRUM`
  on `LEVEL` decay 220, `DRUM` on `TIMBRE` amount -0.6 decay 40 and AHD on
  `PITCH` amount +24 attack 0, decay 50. The example band's kick is a
  simpler version.

**Sources.** [SS33], [SS34]; [pm].

### 5.2 Snare (`drums_808_snare`, `drums_909_snare`)

- **808:** `SNARE` aux 0, `pin = 180`, harmonics 0.5, timbre 0.4, morph 0.4.
- **909:** `SNARE` aux 1, `pin = 200`, harmonics 0.75, timbre 0.55, morph
  0.45.
- **Brighter:** a high-passed `FILTERED_NOISE` part at `pin` 5000-5500, a
  `DRUM` decay of 110-120 on `LEVEL` (`drums_analog_snare_bright`,
  `drums_crack_snare`).

**Sources.** [SS35], [SS36].

### 5.3 Hats (`drums_808_hat`, `drums_808_hat_open`, `drums_hat_fm`)

- **Closed:** `HI_HAT` aux 0, `pin = 270`, harmonics 0.3 (metallic),
  timbre 0.9, morph 0.2. Timbre 0.75 puts the band near 3.4 kHz, too low
  for an 808's.
- **Open:** same, morph 0.6.
- **Noisier, towards a 909:** `pin = 400`, harmonics 0.6, timbre 0.95.
- **Ring-mod hat:** `HI_HAT` aux 1, harmonics 0.2, timbre 0.8, morph 0.25.
- **Noise hat (lo-fi):** `PARTICLE` `pin = 14000` (as the example band's
  hat), or `FILTERED_NOISE` high-pass with a `DRUM` decay of 35.

**Sources.** [SS37], [SS38], [SS39].

### 5.4 Clap (`drums_clap`)

**Ingredients.** A clap is several hands landing a few ms apart, so several
quick noise bursts, then a longer band-passed noise tail, around 1-2 kHz.
No *Synth Secrets* part covers claps; the ingredients are the noise-burst
techniques of [SS35]/[SS36] applied as described.

- **Part A (the bursts): `FILTERED_NOISE`**, `pin = 1200`, harmonics 0.5
  (band-pass), timbre 1, morph 0.35. Modulators: `LFO_SQUARE` 90 Hz on
  `LEVEL` amount 1 (an 11 ms on/off chop) and an AHD on `LEVEL` attack 1,
  hold 25, decay 10, so three or so bursts pass. The square never lets a
  burst fade: the shipped claps use two `LFO_RAMP_DOWN`s at 100-115 Hz,
  which multiply to a curved decay per burst.
- **Part B (the tail):** the same noise, `delay` 25, `DRUM` decay 160,
  `amp` 0.7.
- **Alternative:** `SNARE` harmonics 1 (all wire), timbre 0.8, morph 0.35,
  `pin = 900`, as Part B.

**Sources.** [SS35], [SS36] (noise snare techniques); the burst
structure is a general observation about the sound, not from a cited
source.

### 5.5 Acid bass (`bass_acid`)

**Ingredients.** One saw or square through a resonant low-pass with an
envelope on cutoff that decays quickly, plus slides between notes ([SS6],
[SS10]).

- **`VA_VCF`**, morph 0.1 (saw; 0.55 for the square variant), harmonics
  0.1 (four-pole, strong resonance), timbre 0.22 (closed, near the note).
  AHD on `TIMBRE` amount +0.35, attack 1, hold 0, decay 180: the cutoff
  envelope, tracking the note. ADSR on `LEVEL` attack 2, decay 200, sustain
  0.7, release 40. `slide_ms` 60 for step slides.
- **Accent substitute:** none per step (accent is fixed); vary step volume,
  or keep a second preset with harmonics 0.05 and the `TIMBRE` amount +0.5
  for a "squelch" track.
- **Drive:** harmonics 0.92 instead (two-pole with drive) for a dirtier
  acid.

**Sources.** [SS6], [SS8], [SS10]; `src/plaits/virtual_analog_vcf.rs`.

### 5.6 Sub bass (`bass_sub`, `bass_sub_chip`)

**Ingredients.** A sine or near-sine one or two octaves below the line,
no harmonics above the second ([SS1] on spectra).

- **`FM2`** timbre 0 (no modulation: a sine), aux 0. ADSR `LEVEL` attack 5,
  decay 0, sustain 1, release 60. For a touch of grit, `FM2` aux 1 (the
  sub-octave sine modulated by the carrier) at timbre 0.15.
- **Chip sub:** `CHIPTUNE` aux 1 (the triangle bass alone, an octave
  down), ADSR as above.
- **Two-part:** add `VA_VCF` morph 0.9 (sub-heavy), timbre 0.15, `amp`
  0.4, for an audible edge on small speakers.

**Sources.** [SS1]; [pm]; `src/plaits/chiptune.rs`.

### 5.7 Supersaw (`lead_supersaw`, `pad_supersaw`)

**Ingredients.** Many saws detuned by a few cents, spread across the
stereo field, high-passed a little ([SS46] on detuned saws beating).

- **Part A: `SWARM`**, morph 0.95 (grains joined into steady
  oscillators), harmonics 0.2 (small spread), timbre 0.5. ADSR `LEVEL`
  attack 8, decay 200, sustain 0.85, release 250.
- **Part B: `VA`** morph 0, harmonics 0.53 (unison detune), `detune` -8,
  `amp` 0.6, part `HIGHPASS` 0.35 (≈180 Hz) so the low end stays clean.
- **Pad version:** attack 400, release 1200, `LFO_TRIANGLE` 0.2 Hz on
  Part A `HARMONICS` ±0.05.

**Sources.** [SS46], [SS47]; [pm] (swarm).

### 5.8 Plucks (`pluck_saw`, `pluck_bell`, `pluck_chip`)

**Ingredients.** A bright attack that closes fast in both level and
brightness: a filter envelope with a short decay and no sustain, or a
low-pass gate ([SS7], [SS8]; [pm] on the low-pass gate).

- **Saw pluck:** `VA` morph 0, harmonics 0.52, low-pass gate on
  (`gate_decay` 0.35, `gate_color` 0.5). Part B: the same at `detune` +9,
  `delay` 0, `amp` 0.7.
- **Glassy pluck:** `PHASE_DISTORTION` harmonics 0.65, timbre 0.6, morph
  0.3, low-pass gate (`gate_decay` 0.45, `gate_color` 0.8).
- **Chip pluck:** `CHIPTUNE` harmonics 0 (octave), timbre 0.3, morph 0.4,
  AHD `LEVEL` attack 1, hold 20, decay 120.
- **Wavetable pluck:** `WAVETABLE` timbre 0.4, morph 0.5, harmonics 0.2,
  AHD on `TIMBRE` amount -0.3 decay 150, low-pass gate on.

**Sources.** [SS7], [SS8]; [pm].

### 5.9 Arps (`pluck_arp_octave`, `pluck_arp_chord`)

**Ingredients.** Notes stepping in rhythm. In a pattern the sequencer plays
the arpeggio; a preset can still fake one with a synced square LFO on
pitch.

- **Octave arp:** `VA` square (timbre 0.5, morph 1), `transpose` +6,
  `LFO_SQUARE` `sync = synth.SYNC_1_16` on `PITCH` amount 6 (the square
  swings -6/+6 around +6: the note and its octave). ADSR `LEVEL` attack
  2, decay 150, sustain 0.5, release 80. Not the low-pass gate: it is
  struck once per note, so the later steps of the LFO would play into a
  closed gate.
- **Chord arp:** `CHIPTUNE` harmonics picks the chord; the chord is
  played at once (the port doesn't arpeggiate, see `chiptune.rs`), so a
  chord "arp" is a pattern of short `CHIPTUNE` steps.
- **FM arp:** `FM2` harmonics 0.477 (2:1), timbre 0.4, AHD on `TIMBRE`
  amount -0.35 decay 90, AHD `LEVEL` decay 160.

**Sources.** [sfxr] (arpeggio as a pitch jump within one sound);
`src/plaits/chiptune.rs`, `src/modulator.rs`.

## 6. Ambient

### 6.1 Pads (`pad_warm`, `pad_glass`, `pad_chord`)

**Ingredients.** Slow attack, long release, a mellow spectrum that moves
slowly, two or more detuned sources ([SS46], [SS47]: PWM and detuning give
the ensemble movement without effects).

- **Warm:** `VA` morph 0.3, timbre 0.15, harmonics 0.51; `LOWPASS` 0.62,
  `LFO_TRIANGLE` 0.25 Hz on `TIMBRE` ±0.1 (PWM). ADSR attack 600, decay
  500, sustain 0.8, release 1500. Part B: the same at `detune` +11,
  `LFO_TRIANGLE` 0.31 Hz (a different rate, so the two drift apart).
- **Glass:** `WAVETABLE` harmonics 0.15, timbre 0.4, morph 0.6,
  `LFO_SINE` 0.1 Hz on `MORPH` ±0.2; Part B `SIX_OP` with a soft pad voice
  of our own (below), `amp` 0.4.
- **Chord pad:** `CHORDS` harmonics picks the chord (minor 9 or major 9 for
  ambient), timbre 0.4 (inversion), morph 0.35 (string registration). ADSR
  attack 800, release 2000. One key plays a whole chord.

**Soft pad DX7 voice of our own, algorithm 5.** Three pairs, every carrier
at ratio 1 (one detuned +3, one -3), modulators at ratios 1, 2 and 0.5 with
low levels (~40-55). All envelopes slow: R1 ~35 rising to L1 99, sustain L3
~90, R4 ~30 for a long release. Modulator envelopes slower still (R1 ~25),
so the pad brightens as it opens. A small LFO on amplitude in the voice is
left out; use a part LFO instead.

**Sources.** [SS46], [SS47], [C73]; [pm] (chords, wavetable).

### 6.2 Drones (`pad_drone`, `pad_drone_dark`)

**Ingredients.** One sustained pitch, rich in partials that change slowly,
never quite repeating ([SS10] on slow modulation).

- **`WAVE_TERRAIN`**, harmonics 0.3 (a sine terrain), timbre 0.5, morph
  0.5. `LFO_SINE` 0.05 Hz on `MORPH` ±0.3 and `LFO_TRIANGLE` 0.13 Hz on
  `TIMBRE` ±0.15. ADSR attack 2000, release 3000. Part B: `SWARM` morph 0.8,
  harmonics 0.35, timbre 0.3, `transpose` -12, `amp` 0.5.
- **Dark:** `FILTERED_NOISE` low-pass (harmonics 0.1), timbre 0.15
  (rumbling sample-and-hold), morph 0.7 (resonant: pitched wind), with
  `VA_VCF` morph 0.9 (sub) at `transpose` -12, timbre 0.18.

**Sources.** [SS10], [SS16] (sample-and-hold); [pm].

### 6.3 Bells (`keys_bell`, `pad_bell_glass`, `pluck_mallet`)

**Ingredients.** Inharmonic partials: a brief clangy strike, a strike note
of a few strong stretched partials, and a hum an octave down that rings
longest; nearly identical modes beat against each other ([SS40]).
Chowning's bell: carrier:modulator 1:1.4, index starting high (≈10) and
falling with the amplitude over a long exponential decay ([C73] p. 533).

- **FM2 bell (Chowning):** `FM2` harmonics 0.336 (1.414), timbre 0.75.
  AHD on `LEVEL` attack 1, hold 0, decay 4000; AHD on `TIMBRE` amount
  -0.6, attack 1, decay 2500 (index falls with the level, so the tone goes
  from clang to sine). Part B: `FM2` timbre 0, `transpose` -12 (the hum),
  AHD decay 6000, `amp` 0.4, `detune` +3 (the warble).
- **Modal bell:** `MODAL` harmonics 0.85 (bell-like stretch), timbre 0.6,
  morph 0.8. Decays itself. Part B the shipped `bell` DX7 voice, `amp` 0.5.
- **Mallet:** `MODAL` harmonics 0.35, timbre 0.4, morph 0.4 (a marimba
  bar); Part B `MODAL` aux 1 (the strike click), `amp` 0.3.

**Glass bell DX7 voice of our own, algorithm 5.** Carriers 1, 3, 5 at
ratios 1, 0.5 (coarse 0: the hum) and 2.0 (`detune` +2 against the first:
the beat). Modulators 2, 4, 6 at 1.41 (coarse 1, fine 41), 1.41 and 3.5
(coarse 3, fine 17). Carrier envelopes R1 99 then slow decays to 0 (R2
~25 for ratio 1, ~18 for the hum, ~32 for ratio 2). Modulator envelopes
decay faster (R2 ~35-45) so the strike clangs and then clears. Feedback
0-1.

**Sources.** [SS40], [C73] (bell, p. 533), `src/plaits/six_op/dx7.rs`
(`bell`).

### 6.4 Textures (`pad_rain`, `pad_wind`, `pad_shimmer`)

**Ingredients.** Noise and grains rather than notes: dense random events,
smeared and filtered ([SS16], [SS17] on sampled noise; [pm] on particle
and swarm).

- **Rain:** `PARTICLE` timbre 0.7 (dense), harmonics 0.7, morph 0.25 (the
  diffuser smears the clicks into a wash), `pin = 3000`. ADSR attack 500,
  release 1500.
- **Wind:** `FILTERED_NOISE` harmonics 0.5 (band-pass), timbre 1, morph 0.6
  (resonant); `LFO_SINE` 0.08 Hz on `HARMONICS` ±0.15 (gusts sweep the band)
  and `LFO_TRIANGLE` 0.2 Hz on `LEVEL` amount 0.4.
- **Shimmer:** `SWARM` morph 0.3 (short grains), harmonics 0.6 (wide
  scatter), timbre 0.6, `transpose` +12; Part B `STRING_MACHINE` harmonics
  0.3 (fifth chord), timbre 0.85 (ensemble), `amp` 0.5. Long ADSR.

**Sources.** [SS16], [SS17]; [pm].

## 7. Game FX

sfxr's generators ([sfxr], `main.cpp`) give the recipe for each category,
paraphrased: coin is a square with no slide and often a quick upward
pitch jump; laser a square, saw or sine with a strong downward slide;
explosion noise, mostly sliding down, often with repeat; power-up a saw or
square sliding up, sometimes with repeat or vibrato; hit a square, saw or
noise with a steep downward slide; jump a square with a moderate upward
slide; blip a short square or saw at a fixed pitch.

| Preset | Recipe |
|---|---|
| `fx_coin` | `VA` square (timbre 0.5, morph 1), AHD `LEVEL` attack 1, hold 40, decay 160. Part B: the same at `transpose` +5, `delay` 60: the jump up a fourth is a second part entering late (cleaner than a pitch ramp). |
| `fx_jump` | `VA` square (timbre 0.35), AHD `LEVEL` attack 1, hold 60, decay 120; AHD on `PITCH` amount +12, attack 180, hold `FOREVER` (a rising ramp). |
| `fx_laser` | `FM2` harmonics 0.477 (2:1), timbre 0.5, morph 0.7 (feedback grit); AHD `PITCH` amount -30, attack 160, hold `FOREVER`; AHD `LEVEL` decay 200. |
| `fx_hit` | Part A `FILTERED_NOISE` low-pass (harmonics 0.2), timbre 0.6, `DRUM` decay 90; Part B `BASS_DRUM` `pin = 70`, harmonics 0.7 (overdrive), morph 0.2. |
| `fx_blip` | `CHIPTUNE` harmonics 0 (octave), morph 0.2, AHD attack 1, hold 30, decay 40. |
| `fx_explosion` | Part A `FILTERED_NOISE` low-pass (harmonics 0.15), timbre 0.25 (rumbling clocked noise), morph 0.2, AHD `LEVEL` attack 2, decay 900; AHD on `TIMBRE` amount -0.2 decay 700 (the noise slows as it fades). Part B `BASS_DRUM` `pin = 40`, harmonics 0.9 (overdrive), morph 0.8. |
| `fx_powerup` | `VA` saw (morph 0), AHD `PITCH` amount +12 attack 500 hold `FOREVER`; `LFO_SQUARE` 14 Hz on `PITCH` amount 6 with `transpose` +6 (a fast note/octave trill, sfxr's repeat/arpeggio); AHD `LEVEL` attack 5, hold 400, decay 200. |
| `fx_laser_zap` (extra) | `PHASE_DISTORTION` aux 1 (free-running, clangy), timbre 0.6, AHD `PITCH` -24 attack 100 hold `FOREVER`. |
| `fx_select` (extra) | `WAVETABLE` harmonics 0.9 (snapped waves), timbre 0.3, aux 1 (5-bit), AHD decay 60. |

### 7.1 More game sounds

The other `fx_` presets were built from these patterns:

| Pattern | How | Presets |
|---|---|---|
| A run of notes in one part | `freq` is the last note. Each earlier interval is an AHD on `PITCH` with attack 0 and decay 0, whose hold ends when the next note starts: for C E G C at 90 ms, amounts -4, -3, -5 with holds 90, 180, 270. Three envelopes beside the level give four notes; a second part with `delay` adds four more. | `fx_confirm`, `fx_cancel`, `fx_gem`, `fx_heal`, `fx_secret`, `fx_extra_life`, `fx_level_up`, `fx_game_over` |
| A slide with a wobble | A ramp on `PITCH` (AHD, hold `FOREVER`) plus an LFO on `PITCH`: slow and shallow for a spring, fast and square for damage | `fx_double_jump`, `fx_powerdown`, `fx_bounce`, `fx_bubble`, `fx_shoot`, `fx_hurt`, `fx_enemy_defeat`, `fx_spell`, `fx_teleport`, `fx_zap`, `fx_charge`, `fx_alarm` |
| Moving air | `FILTERED_NOISE` band-pass, pinned, with an envelope on `PITCH`: up and back down is a swing, up alone a dash | `fx_swing`, `fx_dash` |
| A thump under noise | Low-passed `FILTERED_NOISE`, its `CUTOFF` falling, over a pinned `BASS_DRUM` | `fx_land`, `fx_footstep`, `fx_punch`, `fx_explosion_small`, `fx_explosion_big`, `fx_thunder` |
| Noise in two layers | Pinned `FILTERED_NOISE` (no `BASS_DRUM`: with one, a shot reads as a punch): a 70 ms crack over a darkening tail | `fx_gunshot` |
| A thump and a whoosh | A sine (`FM2`, timbre 0.3) falling 28 semitones under a falling `FILTERED_NOISE` | `fx_fireball` |
| Crackle | `PARTICLE` at morph 0.56 and a high pin, so each click lasts a millisecond or two, and timbre near 0.45, for about six a second (denser or ringing, it's rain), with a slow LFO on `TIMBRE` to bunch them, over a noise bed so faint it is barely there | `fx_fire` |
| Debris | `PARTICLE`, morph 0.65-0.9: the higher the pin, the more it is glass than wood | `fx_glass_break`, `fx_crate_break`, `fx_footstep_gravel`, `fx_splash`, `fx_freeze` |
| Struck metal | Two `FM2` parts at inharmonic ratios (harmonics 0.336 and 0.594), the depth falling faster than the level | `fx_clang` |

Two limits met on the way:

- **A narrow pulse is quieter than its peak says.** The mixer takes the
  constant offset out of every model (#673), and a `VA` pulse at morph 1,
  timbre 0 was almost all offset: what is left is short spikes, which clip
  before they reach the category's loudness. Widen it a little (morph 0.95
  at timbre 0) before raising `amp`. A `VA_VCF` pulse at morph 0.7 or more
  has the same trouble under a short attack, where the offset still jumps
  for an instant: `bass_pick` uses 0.65 and a 20 ms attack, and leaves the
  pick to its string. No `HIGHPASS` is needed for the
  offset any more. Use `CHIPTUNE` aux for a triangle bass.
- **`MODAL` peaks far above its ring**, so a short metal hit clips before it
  reaches the FX loudness. `FM2` doesn't.

**Sources.** [sfxr]; [SS10] (pitch modulation as an effect).

## 8. Voice

The speech model sings vowels with no word file (`src/plaits/speech/mod.rs`;
#274 leaves words to #264). Three engines sit on harmonics: formant filters
on a pulse (0-0.33, buzzy, "vocoder-like"), SAM's sines (≈0.5, the
clearest vowels), LPC-10 (toward 1, a gritty, 1980s speaking-toy tone);
morph is the vowel and timbre the throat size ([SS23] on formants, [SS15] on
vocoders).

| Preset | Recipe |
|---|---|
| `voice_aah` | `SPEECH` harmonics 0.5, morph 0.25, timbre 0.5; ADSR attack 80, sustain 0.9, release 300; `LFO_SINE` 5 Hz `PITCH` ±0.1. |
| `voice_talk` | `SPEECH` harmonics 0.5; AHD on `MORPH` amount +0.6 attack 200, hold 0, decay 300 (the vowel walks "oo"-"ah"-"ee" and back); ADSR `LEVEL`. A "talking" lead. |
| `voice_robot` | `SPEECH` harmonics 0.9 (LPC), timbre 0.4; `LFO_SQUARE` `sync = SYNC_1_8` on `MORPH` amount 0.4 (vowels switch on the beat). |
| `voice_choir` | §3.6. |
| `voice_formant_pad` | `FORMANT` timbre 0.45, harmonics 0.6, morph 0.5, `LFO_SINE` 0.2 Hz on `TIMBRE` ±0.15; Part B `SPEECH` harmonics 0.2, `detune` -9; slow ADSR. |
| `voice_whisper` | `SPEECH` aux 1 (the excitation alone) blended with `FILTERED_NOISE` band-pass at `transpose` +24; slow attack. |

**Sources.** [SS15], [SS23]; [ps] `engine/speech_engine`.

## 9. Model coverage

Every model in at least two recipes (#274 user story 22). Counted once per
preset; alternatives included.

| Model | Recipes |
|---|---|
| `VA` | strings B, harp alt, guitar lead B, flute, clarinet, epiano soft B, pluck, arp, supersaw B, warm pad, coin, jump, powerup |
| `WAVESHAPING` | guitar lead, (drive substitute generally) — add a second: `bass_fold` (harmonics 0.65, timbre 0.5, AHD on `TIMBRE` -0.3) |
| `FM2` | brass B, clarinet B, organ percussion, FM kick, sub bass, FM arp, FM2 bell, laser |
| `FORMANT` | oboe, formant pad, choir alt |
| `ADDITIVE` | rock organ; second: `keys_organ_church` A (aux 1, timbre 0.5, morph 0.15) |
| `WAVETABLE` | wavetable pluck, glass pad, fx_select |
| `CHORDS` | chord pad; second: `keys_organ_chord` (morph 0.15, organ registration) |
| `SPEECH` | choir A and B, voice presets |
| `SWARM` | supersaw, drone B, shimmer |
| `FILTERED_NOISE` | flute breath, reverse crash, rock kick beater, crash wash, clap, wind, dark drone, hit, explosion, whisper |
| `PARTICLE` | reverse crash B, lo-fi hat, rain |
| `STRING` | harp, bass guitar, epiano alt |
| `MODAL` | timpani, harp B, tom, modal bell, mallet, epiano alt |
| `BASS_DRUM` | timpani B, kicks, tom, hit B, explosion B |
| `SNARE` | snares, clap alt |
| `HI_HAT` | hats, crash |
| `VA_VCF` | violin, brass A, bass guitar B, rhythm guitar, acid bass, sub bass, dark drone |
| `PHASE_DISTORTION` | glassy pluck, laser zap |
| `SIX_OP` | brass alt, timpani alt, organ alt, epiano, bass alt, glass pad B, modal bell B, glass bell |
| `WAVE_TERRAIN` | drone; second: `pad_terrain` (harmonics 0.8, a wavetable terrain, LFO on `TIMBRE`) |
| `STRING_MACHINE` | strings A, shimmer B |
| `CHIPTUNE` | chip sub, chip pluck, chord arp, blip |

`WAVESHAPING`, `ADDITIVE`, `CHORDS` and `WAVE_TERRAIN` have one main
recipe plus a named second; the builder should keep both.

## 10. Open questions for the preset builder

1. **Loudness.** Model output gains differ (`OUT_GAIN` per model in
   `src/plaits/*.rs`); the category ±3 dB check in #274 will force `amp`
   and `volume` adjustments after these settings. Two-part presets need
   `amp` balanced first, then `volume`.
2. **Pinned drums and the ±10 cent check.** Kit pieces are pinned and
   exempt; the tom and timpani recipes follow the note and are pitched, so
   they fall under the tuning check. `MODAL` and `STRING` at stretched
   harmonics settings may read as off-pitch to a pitch detector even when
   they sound right; the test may need to measure the lowest partial.
3. **The `FM2` clarinet** depends on a ratio between plateaus and a
   `transpose` of +19 landing the perceived pitch on the note; it is the
   least certain recipe here and should be checked by ear and by the tuning
   test before shipping.
4. **New DX7 voices** (organ, timpani, glass bell, soft pad, horn) belong
   in `SHIPPED` next to the existing four, written with the `shipped()`
   helper, so a factory preset can name them.

## Sources

Sound On Sound, *Synth Secrets*, Gordon Reid, 1999-2004 (series index
[ss]). Cited parts:

- [SS1] Part 1, *What's In A Sound?*
- [SS6] Part 6, *Of Responses & Resonance*
- [SS7] Part 7, *Envelopes, Gates & Triggers*
- [SS8] Part 8, *More About Envelopes*
- [SS10] Part 10, *Modulation*
- [SS12] Part 12, *An Introduction To Frequency Modulation*
- [SS13] Part 13, *More On Frequency Modulation*
- [SS15] Part 15, *An Introduction To ESPs & Vocoders*
- [SS16] Part 16, *From Sample & Hold To Sample-rate Converters (1)*
- [SS17] Part 17, *From Sample & Hold To Sample-rate Converters (2)*
- [SS23] Part 23, *Formant Synthesis*
- [SS24] Part 24, *Synthesizing Wind Instruments*
- [SS25] Part 25, *Synthesizing Brass Instruments*
- [SS26] Part 26, *Brass Synthesis On A Minimoog*
- [SS27] Part 27, *Roland SH101 & ARP Axxe Brass Synthesis*
- [SS28] Part 28, *Synthesizing Plucked Strings*
- [SS29] Part 29, *The Theoretical Acoustic Guitar Patch*
- [SS30] Part 30, *A Final Attempt To Synthesize Guitars*
- [SS31] Part 31, *Synthesizing Percussion*
- [SS32] Part 32, *Practical Percussion Synthesis: Timpani*
- [SS33] Part 33, *Synthesizing Drums: The Bass Drum*
- [SS34] Part 34, *Practical Bass Drum Synthesis*
- [SS35] Part 35, *Synthesizing Drums: The Snare Drum*
- [SS36] Part 36, *Practical Snare Drum Synthesis*
- [SS37] Part 37, *Analysing Metallic Percussion*
- [SS38] Part 38, *Synthesizing Realistic Cymbals*
- [SS39] Part 39, *Practical Cymbal Synthesis*
- [SS40] Part 40, *Synthesizing Bells*
- [SS42] Part 42, *Synthesizing Pianos*
- [SS46] Part 46, *Synthesizing Strings: String Machines*
- [SS47] Part 47, *Synthesizing Strings: PWM & String Sounds*
- [SS48] Part 48, *Synthesizing Bowed Strings: The Violin Family*
- [SS49] Part 49, *Practical Bowed-string Synthesis*
- [SS51] Part 51, *Articulation & Bowed-string Synthesis*
- [SS53] Part 53, *Synthesizing Simple Flutes*
- [SS54] Part 54, *Practical Flute Synthesis*
- [SS55] Part 55, *Synthesizing Tonewheel Organs: Part 1*
- [SS56] Part 56, *Synthesizing Tonewheel Organs: Part 2*
- [SS57] Part 57, *Synthesizing Hammond Organ Effects*
- [SS58] Part 58, *Synthesizing The Rest Of The Hammond Organ: Part 1*

Others:

- [C73] John M. Chowning, "The Synthesis of Complex Audio Spectra by Means
  of Frequency Modulation", *Journal of the Audio Engineering Society*
  21(7), September 1973, pp. 526-534. Simulations of brass, woodwind,
  bell, drum and wood-drum tones, pp. 532-533.
- [pm] Mutable Instruments, *Plaits* manual (model controls, low-pass gate).
- [ps] Émilie Gillet, `pichenettes/eurorack`, `plaits/dsp/` (MIT); the
  port's files name the upstream file each came from.
- [sfxr] Tomas Pettersson, *sfxr* (2007), `main.cpp`, the generator
  buttons.
- nekomata source: `src/plaits/` (each model's module doc and control
  code), `src/plaits/six_op/dx7.rs` and `operator.rs` (voice layout,
  algorithms), `src/plaits/resources.rs` (`FM2` ratio table),
  `src/plaits/tone.rs`, `src/modulator.rs`, `src/tools/instrument_doc.rs`
  (file format).

[ss]: https://www.soundonsound.com/series/synth-secrets-sound-sound
[SS1]: https://www.soundonsound.com/techniques/whats-sound
[SS6]: https://www.soundonsound.com/techniques/responses-resonance
[SS7]: https://www.soundonsound.com/techniques/envelopes-gates-triggers
[SS8]: https://www.soundonsound.com/techniques/more-about-envelopes
[SS10]: https://www.soundonsound.com/techniques/modulation
[SS12]: https://www.soundonsound.com/techniques/introduction-frequency-modulation
[SS13]: https://www.soundonsound.com/techniques/more-frequency-modulation
[SS15]: https://www.soundonsound.com/techniques/introduction-esps-vocoders
[SS16]: https://www.soundonsound.com/techniques/sample-hold-sample-rate-converters-1
[SS17]: https://www.soundonsound.com/techniques/sample-hold-sample-rate-converters-2
[SS23]: https://www.soundonsound.com/techniques/formant-synthesis
[SS24]: https://www.soundonsound.com/techniques/synthesizing-wind-instruments
[SS25]: https://www.soundonsound.com/techniques/synthesizing-brass-instruments
[SS26]: https://www.soundonsound.com/techniques/brass-synthesis-minimoog
[SS27]: https://www.soundonsound.com/techniques/roland-sh101-arp-axxe-brass-synthesis
[SS28]: https://www.soundonsound.com/techniques/synthesizing-plucked-strings
[SS29]: https://www.soundonsound.com/techniques/theoretical-acoustic-guitar-patch
[SS30]: https://www.soundonsound.com/techniques/final-attempt-synthesize-guitars
[SS31]: https://www.soundonsound.com/techniques/synthesizing-percussion
[SS32]: https://www.soundonsound.com/techniques/practical-percussion-synthesis-timpani
[SS33]: https://www.soundonsound.com/techniques/synthesizing-drums-bass-drum
[SS34]: https://www.soundonsound.com/techniques/practical-bass-drum-synthesis
[SS35]: https://www.soundonsound.com/techniques/synthesizing-drums-snare-drum
[SS36]: https://www.soundonsound.com/techniques/practical-snare-drum-synthesis
[SS37]: https://www.soundonsound.com/techniques/analysing-metallic-percussion
[SS38]: https://www.soundonsound.com/techniques/synthesizing-realistic-cymbals
[SS39]: https://www.soundonsound.com/techniques/practical-cymbal-synthesis
[SS40]: https://www.soundonsound.com/techniques/synthesizing-bells
[SS42]: https://www.soundonsound.com/techniques/synthesizing-pianos
[SS46]: https://www.soundonsound.com/techniques/synthesizing-strings-string-machines
[SS47]: https://www.soundonsound.com/techniques/synthesizing-strings-pwm-string-sounds
[SS48]: https://www.soundonsound.com/techniques/synthesizing-bowed-strings-violin-family
[SS49]: https://www.soundonsound.com/techniques/practical-bowed-string-synthesis
[SS51]: https://www.soundonsound.com/techniques/articulation-bowed-string-synthesis
[SS53]: https://www.soundonsound.com/techniques/synthesizing-simple-flutes
[SS54]: https://www.soundonsound.com/techniques/practical-flute-synthesis
[SS55]: https://www.soundonsound.com/techniques/synthesizing-tonewheel-organs-part-1
[SS56]: https://www.soundonsound.com/techniques/synthesizing-tonewheel-organs-part-2
[SS57]: https://www.soundonsound.com/techniques/synthesizing-hammond-organ-effects
[SS58]: https://www.soundonsound.com/techniques/synthesizing-rest-hammond-organ-part-1
[C73]: https://web.eecs.umich.edu/~fessler/course/100/misc/chowning-73-tso.pdf
[pm]: https://pichenettes.github.io/mutable-instruments-documentation/modules/plaits/manual/
[ps]: https://github.com/pichenettes/eurorack/tree/master/plaits/dsp
[sfxr]: https://github.com/grimfang4/sfxr/blob/master/sfxr/source/main.cpp
