# 13: The instrument editor

**Parent:** #239 (Instruments of two Plaits-model parts replace one-voice patches)

**What to build:** The tools window's **patch editor** becomes an instrument editor. A sound designer builds an instrument without writing Lua: both **parts**, each part's **model** and controls, placement, filter, amp, aux and **low-pass gate**, its four **modulators**, and a DX7 voice imported from a `.syx` file. They audition it at any pitch, as patches are auditioned today, and hear exactly what the game will play.

**Blocked by:** 12 (Instrument files)

**Status:** ready-for-agent

- [ ] The editor shows and edits every instrument field, for both parts
- [ ] The model picker lists every ported model
- [ ] A `.syx` file can be imported into a 6-op FM part, and a bad file shows a clear message
- [ ] Auditioning plays the instrument at any pitch through the same reader as the game, and a held key holds an ADSR instrument
- [ ] Saving writes an instrument file that round-trips
