# 02: Play a Plaits model from synth.sfx

**Parent:** #239 (Instruments of two Plaits-model parts replace one-voice patches)

**What to build:** The first end-to-end slice of instruments (ADR 0021). A game author writes a one-part **instrument** with `model = synth.VA` and plays it through `synth.sfx` or `synth.music`: a Rust port of Mutable Instruments Plaits' virtual-analog **model** sounds at the note's pitch, shaped by its harmonics, timbre and morph controls and by today's single amplitude envelope. This ticket lays the port's groundwork that later model tickets reuse: Plaits' block rendering at 48 kHz feeding the per-sample mixer, a fixed work buffer per part allocated with the engine, denormal guards, a reference-recording test against Plaits' C++ output, and a per-model benchmark. It expands beside today's patches: flat waveform patches keep working unchanged.

**Blocked by:** 01 (Run the synth at 48 kHz)

**Status:** ready-for-agent

- [ ] `synth.sfx({ model = synth.VA, harmonics = …, timbre = …, morph = … })` plays a sounding voice with one voice id
- [ ] The note-on event carrying an instrument stays a fixed-size value, and the mixer allocates nothing while instruments play (allocation-counting test)
- [ ] The virtual-analog model's output matches a short reference recording made with Plaits' C++ code at 48 kHz, within a stated tolerance
- [ ] A per-model benchmark reports the model's cost per second of audio
- [ ] The port flushes tiny values to zero in its feedback loops and decay tails, and a long decay to silence doesn't slow rendering
- [ ] Existing waveform patches, patterns and examples play as before
- [ ] The model constant and the instrument fields are in the Lua `synth` table and in `meta/nekomata.lua`, and the constants parity test passes
- [ ] `THIRD_PARTY_LICENSES.md` carries the Plaits and stmlib MIT notice
