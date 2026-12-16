# 01: Run the synth at 48 kHz

**Parent:** #239 (Instruments of two Plaits-model parts replace one-voice patches)

**What to build:** The audio device and the synth agree on one rate, 48 kHz, on every target (ADR 0021). Today the synth assumes 44.1 kHz while raylib opens the device at the hardware's own rate, so on 48 kHz hardware synth notes likely play about 1.5 semitones sharp and **patterns** run about 9% fast. After this ticket, pitch and tempo are right whatever the hardware runs at, and raylib's audio library converts where the hardware differs.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] The raylib audio device is opened at 48 kHz on desktop, web and Android
- [ ] The synth's sample rate is 48 000, and the oscillator, envelope timing, volume ramp and **pattern clock** all derive from it
- [ ] Test helpers and constants that hard-code 44 100 derive from the synth's sample rate instead
- [ ] A test renders a known pitch and a known pattern tempo at the new rate and measures both
- [ ] File-based sound effects and music still play at the right pitch
- [ ] `just ok` passes, and the web and Android builds build
