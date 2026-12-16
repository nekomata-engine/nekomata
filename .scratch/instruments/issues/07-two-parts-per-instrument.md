# 07: Two parts per instrument

**Parent:** #239 (Instruments of two Plaits-model parts replace one-voice patches)

**What to build:** An **instrument** holds up to two **parts** that sound together from one note-on, each with its own pitch placement: transpose in semitones, detune in cents, an optional pin to a fixed pitch, and a start delay in ms. The instrument plays as one **voice** with one **voice id**.

**Blocked by:** 02 (Play a Plaits model from synth.sfx)

**Status:** ready-for-agent

- [ ] An instrument with two parts plays both from one `synth.sfx` call and returns one voice id
- [ ] Transpose and detune offset a part from the note; a pinned part plays its own pitch on every note
- [ ] A part with a start delay starts that many ms after the note-on
- [ ] `synth.stop` releases both parts and cancels a part whose delay hasn't run out, which then never starts
- [ ] `synth.set_freq` moves every unpinned part and keeps its offset; `synth.set_volume` scales both parts
- [ ] When all voices are busy, stealing takes a whole instrument, never one part
- [ ] An instrument with more than two parts is an error that names the problem
- [ ] The mixer still allocates nothing
