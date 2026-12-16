# 09: Four modulator slots per part

**Parent:** #239 (Instruments of two Plaits-model parts replace one-voice patches)

**What to build:** Each **part** gets four **modulator** slots. Each slot is an AHD, ADSR or DRUM envelope, timed in ms, aimed at one part parameter (level, pitch, filter cutoff and resonance, harmonics, timbre, morph, aux) with an amount. They replace the single fixed amplitude envelope and the fixed pitch slide: a flat patch's envelope and slide map onto modulator slots, so existing sounds don't change.

**Blocked by:** 02 (Play a Plaits model from synth.sfx)

**Status:** ready-for-agent

- [ ] A part with an envelope aimed at a parameter moves that parameter over the note, scaled by its amount
- [ ] Four slots can run at once on one part
- [ ] An ADSR modulator holds while the note is held and releases on note-off
- [ ] A flat patch's envelope and slide play identically through modulator slots (render-and-compare test)
- [ ] Envelope times are in ms and an attack of a few ms is click-free
- [ ] The mixer still allocates nothing
