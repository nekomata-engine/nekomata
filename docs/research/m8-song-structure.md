# M8 song structure and tempo

Facts from the Dirtywave M8 manual for the design of songs (#303). Source:
M8 Operation Manual v20260421 (PDF supplied by the maintainer; page numbers
are the manual's own).

## Tempo is one per song

- `TPO XX` "Set the song tempo in BPM" (FX Commands, p.72). There is no
  per-track tempo command.
- The project's TEMPO field is "the song's speed in beats per minute"
  (Project View).

## Tracks run at different speeds through grooves, not tempo

- A groove defines "the speed of each of the 16 steps in a phrase by
  altering the number of ticks each step consumes. This allows swing,
  shuffle, triplets, slower, or faster phrases" (Groove View, p.26).
- "Each track can use a different groove independently", set with the
  `GRV` FX command in a phrase (p.26).
- So two tracks can step at different rates, but both count ticks of the
  one song tempo.

## Each track has its own play position through the song

- "each track has its own independent play position, and the pattern is
  broken up even further into what are called chains and phrases"
  (Introduction, p.5).
- Song view: "8 tracks from left to right, with a list of chains for each
  track to play though vertically. When the song is playing, each track's
  song position will increment vertically through the list of chains until
  it reaches an empty column ("--"), at which point the given track will
  loop back to the beginning of its list of chains" (p.10).
- "Since each chain can contain 1 to 16 phrases it is possible to have
  different play lengths for each track, causing individual track play
  positions to be misaligned." To keep a silent track aligned, use a chain
  of empty phrases (p.10).
- A chain is "a playlist of phrases", up to 16 rows, each with an optional
  transpose (`TSP`). An empty phrase row ends the chain and "the song will
  continue on to the next chain in the song view" (Chain View, p.12).
- Live mode plays, cues or stops each track on its own; a cued chain waits
  for the playing chain to finish by default (LIVE QUANTIZE) (p.10).
