# 15: Measure on web and Android

**Parent:** #239 (Instruments of two Plaits-model parts replace one-voice patches)

**What to build:** Before release, the per-model benchmark runs on the web build and an Android device, and the voice budget ADR 0021 chose, 16 voices of two parts, is confirmed to play without stutter there. Wasm has no flush-to-zero mode, so this is where the port's denormal guards prove themselves.

**Blocked by:** 03, 04, 05, 06 (every model ported), 07 (Two parts per instrument)

**Status:** ready-for-agent

- [ ] The per-model benchmark runs in the web build and on an Android device, and the results are recorded in the ticket
- [ ] 16 voices of two parts of the most expensive model play without dropouts on both
- [ ] 16 voices of decaying models (string, modal, drums) play without dropouts in the web build as they fade to silence
- [ ] Any model or budget that fails is filed as its own issue
