# 2. Audio-thread callback mixer for synthesized sound

Date: 2026-05-30

## Status

Accepted — implemented on branch `feat/sfx-synth`. The engine lives in
`src/audio_engine.rs` (SPSC event ring + audio-thread voice array +
`AttachAudioMixedProcessor`), with amplitude modulators in
`src/modulator.rs` (AHD / ADSR / DRUM) and oscillator primitives in
`src/synth.rs`. The Lua surface is `sfx.synth(opts) -> id` / `sfx.stop(id)`
/ `sfx.stop_all()` with `sfx.AHD/ADSR/DRUM` shape constants. The retired
paths (`render_wav`, `synth_pools` + FIFO cache, `SynthLoops` stream
feeder) are gone; file `.wav` sfx stay on `Sound` / `VoicePool`.

Amended by ADR 0033: file `.wav` sound effects no longer stay on raylib
`Sound` / `VoicePool`. A `.wav` file plays only as a **sample** part in this
callback mixer, the `sfx` namespace is gone (every `sfx.*` call raises an
error naming `synth.sfx` and `nekomata migrate`), and the raylib sound pools
are removed.

## Context

ADR 0001 added fire-and-forget synthesis (`sfx.oscillator` / `sfx.synth`)
by rendering tones to in-memory WAVs played as raylib `Sound`s, and a
separate looping path that fed a raylib `AudioStream` from the game loop
each frame. We then set out to unify everything onto one stream + envelope
engine with M8-style modulators (AHD / ADSR / DRUM), targeting amplitude
first.

Two questions blocked that unification, both settled by throwaway
prototypes (`proto-audio-latency/`):

1. **Can synth one-shots feed an `AudioStream` from the game loop?**
   No. A main-thread feed must keep the subbuffer ≥ the frame time
   (~16.6ms at 60fps) or it underruns — measured: 256 frames garble, 512
   click, only 1024 (~23ms) is clean → 23–46ms latency. Too laggy for
   tight one-shots (jump/shoot/hit).

2. **Does an audio-*thread* callback synth fix it?** Yes. Using raylib
   `AttachAudioMixedProcessor` (a callback invoked on the audio thread
   over the master mix every device buffer), a blip synthesized in the
   callback and triggered lock-free from the game loop was: as snappy as
   `Sound::play`, click-free as a steady train, and **unaffected by a
   60ms main-thread stall**. This is the Pico-8 / Picotron architecture.

## Decision

**Build nekomata's synthesized-sound engine as an audio-thread callback
mixer.** A single `'static` processor attached via
`AttachAudioMixedProcessor` synthesizes and mixes all synth voices into
the master output. The game loop only **posts events** (note-on with
patch params, note-off, param change, stop) over a **lock-free SPSC
queue**; voice state lives on the audio thread.

- One engine for **all** synthesis: one-shots (timed note-off) and loops
  (held note-off) are the same voice, differing only in note-off timing.
- **Modulators** (AHD / ADSR / DRUM, amplitude-only for now) are
  evaluated per-sample inside the callback.
- File `.wav` sfx stay on `Sound` / `VoicePool` and simply coexist in the
  master mix — they are decoded samples, not generated, and already
  low-latency.

### Retired by this decision

`render_wav`, the in-memory WAV encoder, `synth_pools`, the FIFO cache,
and the main-thread `SynthLoops` stream feeder — all replaced by the
callback mixer. (The `LoopOsc` generator math is reused inside the
callback.) These shipped in earlier commits and remain valid until the
engine lands.

## Consequences

- **Real-time discipline.** The callback must do no heap allocation, take
  no locks, and never panic; all state it reads must be `'static` and
  outlive the stream. The SPSC queue must never block the audio thread —
  on overflow it drops events rather than waiting. Voice cap / steal is
  decided audio-side from posted events.
- **`unsafe` + threading.** The processor is a raw `extern "C"` fn over a
  cross-thread buffer; correctness rests on the lock-free protocol, not
  the borrow checker.
- **Latency solved.** One-shots regain `Sound`-class snappiness while
  gaining full synthesis (polyphony, modulators, future effects).
- **Web is validated, no fallback needed.** `AttachAudioMixedProcessor`
  fires on the emscripten / Web-Audio backend: the `proto-web` prototype
  (dual-target, mirrors `emscripten_set_main_loop_arg`) produced an
  audible callback-synthesized click train in-browser, stall-immune to a
  60ms main-thread stall — same behavior as native. One audio-thread
  callback mixer serves native AND web; no main-thread-fill fallback
  required. Constraint: ASYNCIFY=1 is mandatory on web (miniaudio init
  busy-waits on `emscripten_sleep`); it coexists with `-fwasm-exceptions`.
  *Superseded:* the ADR 0007 batch-6 amendment ("Dropping ASYNCIFY on
  web") found our miniaudio build never compiles that sleep, so the web
  build no longer links with ASYNCIFY.
- **Bigger than ADR 0001.** This is a v2 sound engine, not a small step;
  it is the architecture the modulator / effects vision needs to work at
  low latency.

## Validation

Prototype verdicts live in `proto-audio-latency/NOTES.md` (throwaway,
git-excluded). Validated on native macOS AND web (emscripten / Web Audio).
