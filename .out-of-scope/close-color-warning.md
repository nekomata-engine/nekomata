# Close-color warning

The palette editor doesn't mark palette slots whose colors are merely
close to each other. It marks only slots whose current colors are
identical.

## Why this is out of scope

Close colors are normal in a good pixel-art palette: neighboring shades
are how shading works. Measured as OKLab distance, on a scale where
black to white is 100:

- DB32, a widely used 32-color palette, has several pairs only about 7
  apart (`524b24` and `595652`, `696a6a` and `595652`).
- The closest pairs in Pico-8's 16 colors are about 10 apart (`fff1e8`
  and `ffccaa`).

A threshold that leaves such palettes alone has to sit well below 7,
where it catches little besides near-copies. A higher one marks shades
the artist chose. The swatches also already show the selection, hover, a
drop target and duplicates, so one more mark costs clarity.

The greyscale view (`L`) covers a related need: seeing by eye which
slots have nearly the same lightness.

Bring this back if near-copies in a palette, for example after an
import, turn out to cause real mistakes.

## Prior requests

- #468: "Palette editor: ramp interpolation and a close-color warning"
