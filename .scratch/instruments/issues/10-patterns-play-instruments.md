# 10: Patterns play instruments

**Parent:** #239 (Instruments of two Plaits-model parts replace one-voice patches)

**What to build:** A **pattern** **track** plays an **instrument** instead of a single patch. The step rules keep their meaning at instrument level: a **step volume** scales the whole instrument (ADR 0020), a **step slide** glides every unpinned part and keeps each part's offset (ADR 0016), and a **tie** holds the whole instrument.

**Blocked by:** 07 (Two parts per instrument)

**Status:** ready-for-agent

- [ ] `pattern.compile` accepts an instrument for a track, and a flat patch as a one-part instrument
- [ ] A step volume scales both parts of a two-part instrument
- [ ] A step slide glides both unpinned parts over the instrument's slide time and keeps their offsets; a pinned part doesn't glide
- [ ] A sliding tie glides the held instrument and the next note continues it
- [ ] A rest releases the whole instrument
- [ ] The band example still plays its pattern files
