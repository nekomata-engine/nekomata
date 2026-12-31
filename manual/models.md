# Models

A **model** is the sound source every part plays: a synthesis method ported
from Mutable Instruments Plaits, shaped by three controls that each mean
something different per model. A part without `model` plays `synth.VA`.

```lua
synth.sfx({ model = synth.VA, freq = 220, harmonics = 0.5, timbre = 0.3,
            morph = 0.6, shape = synth.AHD, decay = 300 })
```

- `synth.VA`, virtual analog: two classic oscillators mixed. `timbre` brings in
  a square, from a thin pulse to an even square and then hard-synced for a
  tearing, vocal edge. `morph` shapes the other oscillator from a triangle
  (`0`) through notched saws, then fades it out toward `1`, leaving the square.
  `harmonics` detunes it against the first: in unison at `0.5`, sliding up (or
  down) through a fifth, an octave and an octave and a fifth to two octaves.
  In tune everywhere. Keep `timbre` below `0.5` for clean pulses (around
  `0.3` is hollow and reedy) and push it past `0.6` for sync leads; a slow
  LFO on `timbre` is pulse-width modulation. One of the loudest models.
- `synth.WAVESHAPING`: a triangle wave bent through a waveshaper and then
  folded back on itself, for hollow to metallic tones. `harmonics` picks the
  waveshaper's curve (a straight line at `0.5`, rounder or bumpier either
  side), `timbre` folds harder for more overtones, `morph` skews the triangle
  toward a ramp. Gentle below `timbre = 0.3`, growling between
  `0.4` and `0.6`, glassy and metallic above; an envelope on `timbre` makes a
  fold that opens on the attack and settles. In tune, about as loud as
  `synth.VA`.
- `synth.FM2`, two-operator FM: one sine bends the phase of another, for
  bells, electric pianos and basses. `harmonics` sets the frequency ratio
  between them, lingering on musical ratios; `timbre` how deep the bending
  goes; `morph` adds feedback, grittier below `0.5` and noisier above.
  The ratio sits still on whole ratios only: `harmonics` around `0.23`
  plays 1:1 (saw-like), around `0.47` plays 2:1 (hollow, clarinet-like), and
  just above each (`0.25`, `0.5`) a slightly detuned ratio beats against the
  note and reads a few cents sharp. `timbre` between `0.2` and `0.5` suits
  keys and basses, above `0.6` bells and clangs; an envelope on `timbre`
  falling from the attack is the classic FM pluck. One of the loudest models.
- `synth.FORMANT`: short bursts of a sine restarted on every cycle of the
  note, which sound like a vowel or a resonant filter. `timbre` sets the
  burst's frequency (the formant), `harmonics` the ratio of a second formant
  (below `0.5` the plain note bleeds in), `morph` the shape of each burst.
  A slow LFO on `timbre` makes it talk. Low notes play slightly sharp (about
  ten cents at C2), so tune bass parts by ear. A little quieter than
  `synth.VA`.
- `synth.ADDITIVE`: 24 sine harmonics whose levels form a peak. `timbre`
  moves the peak up the harmonic series, `morph` narrows it from a broad
  spread to a single harmonic, `harmonics` ripples it. Keep `timbre`
  low (below `0.4`) for a sound whose pitch is the note: a narrow peak high
  up is heard as that harmonic, an octave or more above. Its aux output is
  an organ, eight drawbar-like harmonics. Some 4 dB quieter than `synth.VA`.
- `synth.WAVETABLE`: a grid of single-cycle waves, read smoothly between
  neighbours. `timbre` and `morph` pick a column and a row of an 8 by 8
  bank, `harmonics` the bank; past the middle it goes back down the banks
  and steps between waves instead of blending them. The first bank
  (`harmonics` below `0.25`) is soft and quiet, 6 dB or more under
  `synth.VA`; the banks from `0.3` up are brighter and louder. A slow LFO on
  `morph` sweeps through the waves. The aux output is the same sound at 5-bit
  resolution, a lo-fi edge.
- `synth.CHORDS`: a four-note chord on one note. `harmonics` picks the chord
  (octaves, fifth, sus4, minor, minor 7th, 9th and 11th, 6/9, major 9th,
  major 7th, major), `timbre` its inversion, `morph` its sound, from organ
  through string machine to wavetables. A chord has no single pitch:
  use it for pads and stabs over a bass, and play the root as `freq`. A
  slower attack (tens of ms) makes it a pad. About as loud as `synth.VA`.
- `synth.SPEECH`: sung vowels. `morph` picks the vowel, `timbre` shifts the
  formants (a smaller or larger throat), `harmonics` moves from a filtered
  pulse (`0`) through 8-bit SAM-style sines (`0.5`) to LPC (`1`), the
  speaking-toy technique, which starts each note on a short consonant. Given
  `words`, it speaks them instead (see below). A slow LFO or an
  envelope on `morph` moves through the vowels over a note, which is what
  makes it sound like singing. The SAM range is the quietest (about 9 dB
  under `synth.VA` at full level, and `timbre` and `morph` don't change that);
  LPC, from `harmonics = 0.7` up, is some 12 dB louder. Raise a SAM part with
  `amp` rather than the controls.
- `synth.VA_VCF`, virtual analog with a filter: one oscillator, plus a
  sub-oscillator an octave down, through a resonant low-pass filter that
  saturates when pushed. `timbre` opens the filter. `harmonics` sets the
  resonance, none at `0.5` and rising toward either end; below `0.5` the
  filter is steeper (four poles), above it gentler but peakier. `morph` goes
  from a saw (`0`) to a square (`0.5`), narrows it to a thin pulse (`0.75`)
  and widens it back, bringing in the sub-oscillator near either end. The aux
  output is the filter's high-pass instead. The cutoff tracks the
  note: `timbre = 0.2` sits on the fundamental and each `0.1` above opens it
  an octave, so `0.3` to `0.5` is a usual bass or lead range. An AHD
  envelope on `timbre` is the classic filter sweep. In tune, about as loud as
  `synth.VA`.
- `synth.PHASE_DISTORTION`, phase distortion in the style of Casio's CZ
  synths: a sine read with a bent phase. A second oscillator does the
  bending; `harmonics` sets its pitch against the note (snapping to musical
  ratios), `timbre` how hard it bends, from a pure sine at `0` to a bright,
  resonant buzz, and `morph` skews its shape. On the main output the bending
  oscillator restarts with every cycle of the note, which sounds like a
  resonant filter sweeping; on the aux output it runs free, which gives
  clangorous, bell-like tones. The loudest model at its defaults, a
  couple of dB over `synth.VA`; an envelope on `timbre` is the CZ's filter
  sweep. In tune.
- `synth.WAVE_TERRAIN`, wave terrain synthesis: a point travels in a circle
  over a landscape of hills and valleys, and the height under it is the
  sound. `harmonics` picks the landscape, five smooth ones made of sines and
  then three built from stacks of wavetables, blending between neighbours.
  `timbre` sets the circle's size, from a small one (a soft, near-sine tone)
  to one that crosses the whole landscape (rich and bright), and `morph`
  slides it across the landscape, centred near `0.5`. The aux output reads the
  heights through a sine, a brighter, folded tone. The sine landscapes
  (`harmonics` below about `0.6`) are smooth and vocal; a slow LFO on `morph`
  makes them shimmer. In tune, about as loud as `synth.VA`.
- `synth.STRING_MACHINE`, a 1970s string ensemble: a four-note chord of
  organ-style voices, each a mix of saws and squares an octave apart, through
  a low-pass filter and a lush three-voice chorus. `harmonics` picks the
  chord (octaves, fifths, sus4, minor and major chords up to elevenths),
  `morph` the mix of stops, from bright saws (string-like) to squares
  (organ-like), and `timbre` the filter's brightness; the chorus is strongest
  at either end of `timbre` and off at `0.5`. The chord's notes alternate
  between the main and aux outputs, so the two are different blends of the
  same ensemble, like a stereo pair. Its lowest chord note sits an
  octave over `freq`, so play it an octave down (`transpose = -12`) to land
  on the note. Quiet: about 9 dB under `synth.VA` at full level. A slow attack
  (100 ms and more) and long release make the classic string pad.
- `synth.CHIPTUNE`, a game console's sound chip: a chord of square waves,
  each hard-synced to its note, over a 32-step triangle bass. `harmonics`
  picks the chord as for `synth.STRING_MACHINE`, `timbre` its voicing (each
  step lifts the lowest note an octave), and `morph` the squares' sync, from
  thin pulses (`0`) through plain squares (`0.5`) to buzzing, vocal ones
  (`1`). The aux output is the bass alone, an octave below the note.
  Like the string machine its chord sits an octave over `freq`. Some 4 dB
  quieter than `synth.VA`.
- `synth.SIX_OP`, 6-op FM: plays a DX7 voice, six sine waves bending each
  other's phase in one of the DX7's 32 arrangements, each with its own
  envelope. The voice is the `dx7` option. `harmonics` is how hard the note is
  struck: a voice designed to respond to velocity gets louder and brighter
  toward `1`, one that isn't sounds the same at any setting. `timbre` brightens
  the voice above `0.5` and darkens it below; `morph` lengthens its envelopes
  below `0.5` and shortens them above. The voice shapes its own decay, so
  left without an envelope it plays as designed (see the struck models below).
  Loudness follows `harmonics` for a voice that responds to velocity: the
  shipped `"e_piano"` plays about 9 dB louder at `0.9` than at `0.1`. In
  tune, since every shipped voice uses whole ratios for its carriers; see
  [Writing a DX7 voice](speech-and-dx7.md#writing-a-dx7-voice) to make your own.

`dx7` (string) picks the voice `synth.SIX_OP` plays. nekomata ships four of its
own: `"e_piano"` (the default), `"bell"`, `"bass"` and `"brass"`. To play a
voice of yours, convert it from a DX7 `.syx` file, either a single-voice dump or
a 32-voice bank:

```sh
nekomata dx7 bank.syx            # lists the bank's 32 voices
nekomata dx7 bank.syx --voice 5  # prints voice 5 as a dx7 field
```

The printed line, `dx7 = "…", -- NAME`, goes straight into the options table,
or into one of its `parts`: each part plays its own voice. Its 310 hex digits
are the voice. A file that isn't a DX7 voice dump, or whose
checksum doesn't match, is refused with the reason.

```lua
synth.sfx({ model = synth.SIX_OP, dx7 = "bell", freq = 523, harmonics = 0.8 })
```

`words` (list of strings) gives `synth.SPEECH` words to speak, recorded by you
and encoded the way 1980s speaking toys stored theirs (LPC-10: 25 ms frames of
loudness, pitch and ten filter coefficients, about 200 bytes a second). Record
each word as a WAV file (mono is best; any common sample rate, 8-, 16-, 24- or
32-bit), then turn it into a **word file**:

```sh
nekomata word hello.wav -o words/hello.lua
```

A word file is a Lua module returning the word as hex digits. List up to 32
of them in a speech part with `require`:

```lua
local greet = {
  model = synth.SPEECH, freq = 100,
  words = { require("words.hello"), require("words.goodbye") },
}
synth.sfx(greet)                                       -- "hello"
synth.sfx({ model = synth.SPEECH, freq = 100, harmonics = 1,
            words = greet.words })                     -- "goodbye"
```

With `words`, `harmonics` picks the word: the words share its range equally,
so with two words `0..0.5` is the first and `0.5..1` the second. Each note
speaks the word once from its start. `morph` is how much of your recording's
own intonation plays: at `0` the word is spoken on the note's pitch alone, at
`1` it rises and falls as you said it, `freq = 100` playing it at the pitch you
recorded. `timbre` shifts the formants as for the vowels, and speeds the word
up or slows it down toward either end. A word shapes its own loudness, so left
without an envelope it plays out in full and the voice ends after it (see the
struck models below). A string that isn't an encoded word is an error.

No recording at hand? Nekomata ships [factory words](speech-and-dx7.md#factory-words).

Noise models: textures and effects, pitched loosely by `freq`.

- `synth.SWARM`, eight sawtooth voices scattered around the note in short
  grains. `harmonics` spreads their pitches apart, from a unison chorus at `0`
  to a wide cluster. `timbre` sets how often new grains start, from a lazy
  drift to a busy flutter. `morph` shapes the grains, from short separate blips
  at `0` to long glides that overlap into one moving tone at `1`. Each note-on
  starts the grains together, in a burst that slows down. The aux output plays
  the same grains as sines. Its pitch is a cloud around the note,
  never a clear one. A slow attack lets the burst bloom into a pad. A little
  quieter than `synth.VA`.
- `synth.FILTERED_NOISE`, noise through a resonant filter whose cutoff is the
  note. `timbre` is the noise itself: slow random steps at `0`, a gritty
  sample-and-hold buzz in between, smooth hiss toward `1`. `harmonics` turns
  the filter from low-pass (`0`) through band-pass (`0.5`) to high-pass (`1`).
  `morph` adds resonance until the filter whistles at the note: wind, surf,
  engines, steam. The aux output runs the noise through two band-passes
  instead, the second up to two octaves from the note as `harmonics` sets.
  From `morph = 0.6` up the whistle has a pitch you can play; a slow LFO on
  `harmonics` makes it gust. About as loud as `synth.VA`.
- `synth.PARTICLE`, random clicks, each ringing a filter tuned near the note.
  `timbre` sets how many: a sparse crackle at `0`, rain toward `1`. `harmonics`
  scatters each click's pitch around the note, up to four octaves. `morph` is
  two controls in one: below `0.5` it smears the clicks into a reverb-like wash
  (most at `0`); above `0.5` it makes the filters ring longer, until each click
  is a tiny bell. The aux output is the bare clicks. Very quiet when
  sparse: about 20 dB under `synth.VA` at its defaults. Turn `timbre` up
  (`0.8` and over) for a level that sits with the other models.

Struck models: each note-on strikes them and they fade out by themselves, like
the instruments they imitate. Give one no envelope (no `shape`, envelope times
or `mods`) and it plays at full level, so what you hear is its own decay: a
`synth.sfx` hit is fire-and-forget, its voice ending once the sound has died
away, and `synth.stop` fades it out over a second. The model holds its note
for a second, then releases it as a note-off would (or sooner, on
`synth.stop`): a struck model doesn't notice, but a sustaining `synth.SIX_OP`
voice goes into its release, so `synth.sfx({ model = synth.SIX_OP, dx7 =
"brass" })` ends by itself. To hold such a part longer, give it an `ADSR`. A
part that never gets loud enough to hear (at `amp = 0`, say) ends after that
second too. `synth.SIX_OP` works the same way, and the [low-pass gate](synth.md#tone)
leaves all of them alone. An envelope you do give still applies, so a short
`decay` cuts the tail off on purpose.

- `synth.STRING`, a plucked string. `harmonics` changes what it is made of: a
  buzzing, sitar-like bridge below `0.25`, a plain string around it, then
  stiffer and more bell-like toward `1`, with a little roughness at the top.
  `timbre` brightens the pluck and the string's tone. `morph` sets how long it
  rings; near `1` it rings on. Three strings take turns, so a new note lets the
  last one keep ringing. The aux output is the burst of noise that plucks it.
  It plays in tune with `harmonics` below about `0.3`; from `0.35` the
  stiffer string goes flat (about 70 cents at `0.4`, more above) and from
  `0.7` the pitch is lost. Quiet at its defaults (some 18 dB under
  `synth.VA`): a bright, long pluck (`timbre` and `morph` around `0.8`) is
  where it is loud and in tune.
- `synth.MODAL`, a struck object, its partials tuned like a bar, a plate or a
  bell. `harmonics` stretches the partials, from squeezed and wooden at `0`
  through harmonic (around `0.3`) to wide and bell-like toward `1`. `timbre`
  brightens the strike. `morph` sets how long it rings, from a dull knock to a
  long chime. The aux output is the strike alone. Its strike peaks hard:
  from `timbre` of about `0.2` up a single note goes past full scale (its
  defaults peak 5 dB over it, softened by the mix's soft clip), so keep
  `timbre` low or turn `amp` down. Around `harmonics = 0.3` it is in tune;
  from about `0.6` the partials are too stretched to hear a pitch.
- `synth.BASS_DRUM`, a kick in the style of the 808. `harmonics` adds a pitch
  punch to the attack, then past `0.5` drives it into distortion. `timbre`
  brightens it, from a soft thump to a clicky kick. `morph` sets its decay,
  from a tight knock to a long boom. Its pitch (`freq`) sits low: try 40 to
  80 Hz. The aux output is a 909-style kick: a swept sine with a click.
  `harmonics` also bends the pitch: above `0.3` the punch lifts the note by
  20 to 100 cents. Loudness grows with `harmonics` too, from about 9 dB under
  `synth.VA` at `0.2` to its level at `0.9`, where the drive takes over.
- `synth.SNARE`, a snare in the style of the 808: a drum body under a burst of
  noise. `harmonics` mixes from all body at `0` to all noise at `1`. `timbre`
  tunes the body, from one deep mode to a brighter, ringing set of them.
  `morph` sets its decay. The aux output is a 909-style snare. More
  noise is louder: `harmonics` from `0.5` to `0.7` sits with the other models,
  and above `0.7` with a long `morph` it peaks past full scale. No clear
  pitch; tune the body by `freq` and `timbre` together.
- `synth.HI_HAT`, a hi-hat in the style of the 808: a metallic cluster of
  square waves. `harmonics` blends in plain noise for a softer hat. `timbre`
  brightens it. `morph` opens it, from a closed tick at `0` to a long open
  hat. The aux output is a harsher hat of ring-modulated oscillators, cut
  short once it falls to half level. The quietest drum: `harmonics`
  near `1` with `timbre` low is its loudest, still a dB or two under the
  other drums, and `morph` changes its length far more than its level.
- `synth.RIDE`, a ride cymbal, and nekomata's own model rather than one of
  Plaits': a stick's clear ping over a wash in three bands that fade apart,
  the high ones first, so it darkens as it rings. `harmonics` takes the wash
  from pure metal at `0` to noise at `1`. `timbre` goes from dark to bright.
  `morph` sets its decay, from a short choke at `0` to a ring of about four
  seconds at `1`. The aux output is the wash alone, so a little `aux` makes a
  washier ride. `freq` tunes the ping and the metal: middle C is a ride's tip,
  a few notes lower its bell. For a crash, play a recording with a
  [sample part](samples.md).

How loud each model plays, measured headless at middle C with `amp = 1`: a held model at its
defaults with an `ADSR` envelope at full sustain, a struck model at its
defaults over its own decay. RMS is in dB below full scale; the last column is
what picking the model in the [instrument editor](instrument-editor.md) sets
(its **model init**, below).

| Model                    | Own decay | RMS at defaults | Model init: harmonics, timbre, morph; level; modulators |
| ------------------------ | --------- | --------------- | ------------------------------------------------------- |
| `synth.VA`               | no        | -11.5           | 0.5, 0.3, 0.3; ADSR 5/150/0.08/300; LFO on timbre        |
| `synth.WAVESHAPING`      | no        | -12.7           | 0.3, 0.4, 0.3; ADSR 5/200/0.08/300; AHD on timbre        |
| `synth.FM2`              | no        | -11.2           | 0.47, 0.4, 0.5; ADSR 2/200/0.04/400; AHD on timbre       |
| `synth.FORMANT`          | no        | -13.9           | 0.5, 0.5, 0.5; ADSR 20/200/0.2/300; LFO on timbre        |
| `synth.ADDITIVE`         | no        | -15.7           | 0.1, 0.35, 0.4; ADSR 10/300/0.2/400; LFO on timbre       |
| `synth.WAVETABLE`        | no        | -18.0           | 0.3, 0.5, 0.6; ADSR 5/300/0.25/300; LFO on morph         |
| `synth.CHORDS`           | no        | -12.5           | 0.5, 0.4, 0.3; ADSR 15/400/0.4/500                       |
| `synth.SPEECH`           | no        | -20.8           | 0.5, 0.5, 0.3; ADSR 10/200/1/200; LFO on morph           |
| `synth.SWARM`            | no        | -14.8           | 0.4, 0.7, 0.6; ADSR 200/300/0.2/600                      |
| `synth.FILTERED_NOISE`   | no        | -13.4           | 0.5, 0.9, 0.6; ADSR 5/200/0.25/300; LFO on harmonics     |
| `synth.PARTICLE`         | no        | -31.8           | 0.3, 0.9, 0.7; ADSR 5/300/0.25/400                       |
| `synth.STRING`           | yes       | -29.6           | 0.2, 0.8, 0.8; its own decay                             |
| `synth.MODAL`            | yes       | -23.4           | 0.3, 0.1, 0.6; its own decay                             |
| `synth.BASS_DRUM`        | yes       | -24.2           | 0.2, 0.5, 0.7; its own decay                             |
| `synth.SNARE`            | yes       | -21.1           | 0.6, 0.5, 0.5; its own decay                             |
| `synth.HI_HAT`           | yes       | -23.7           | 0.9, 0.1, 0.8; its own decay                             |
| `synth.VA_VCF`           | no        | -12.2           | 0.7, 0.35, 0.3; ADSR 2/200/0.07/300; AHD on timbre       |
| `synth.PHASE_DISTORTION` | no        | -9.5            | 0.3, 0.5, 0.5; ADSR 2/150/0.04/300; AHD on timbre        |
| `synth.SIX_OP`           | yes       | -12.6           | 0.1, 0.5, 0.5; its own decay; the `"e_piano"` voice      |
| `synth.WAVE_TERRAIN`     | no        | -11.9           | 0.2, 0.5, 0.5; ADSR 10/200/0.07/400; LFO on morph        |
| `synth.STRING_MACHINE`   | no        | -20.3           | 0.0, 0.6, 0.3; ADSR 150/300/0.8/700                      |
| `synth.CHIPTUNE`         | no        | -15.5           | 0.0, 0.5, 0.3; ADSR 2/200/0.8/150                        |
| `synth.RIDE`             | yes       | -22.1           | 0.4, 0.5, 0.7; its own decay                             |

A struck model's number is over a short, loud decay and a held one's over a
second that includes the release, so compare within each group. The
spread is wide: a sustained `synth.PHASE_DISTORTION` at full level is some 20
dB louder than a sparse `synth.PARTICLE`. `amp` (up to `8`) and `volume`
balance them in a mix.

Each **model init** sits within 3 dB of the `synth.VA` init's loudness, about
-21 dB RMS by the measure above, so switching models in the editor compares
sounds rather than levels. Held models reach that with a low sustain, which
makes most of them start as plucks that still hold while the key is down:
raise the sustain (and lower `amp` or `volume`) for a pad or an organ.
