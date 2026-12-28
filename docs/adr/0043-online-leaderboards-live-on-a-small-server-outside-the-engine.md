# 43. Online leaderboards live on a small server, outside the engine

Date: 2026-12-27

## Status

Accepted. Extends ADR 0039. Extended by ADR 0044: a daily job replays the best
scores of the games that ask for it.

## Context

Games can open **connections** (ADR 0019), and OBSI, a community game, is to
get an online leaderboard (#567). A game only connects out, so somebody has to
run a server. The project has avoided that so far: ADR 0039 keeps the website
static because the engine has one maintainer.

The website also keeps every game offline. A shared link can hold any code, and
that code would run in the visitor's browser.

OBSI's code is public and its scores are computed on the player's machine, so no
server can fully trust them.

## Decision

**The engine gets no leaderboard feature.** A game talks to the server through
`net.connect`, in its own Lua.

**The server is a Cloudflare Worker with a Durable Object for each game**, in the
`nekomata-engine/leaderboard` repository. It serves only the **game ids** in its
settings.

**It keeps nothing personal.** A player is a random id in the game's **save
data**, and three letters.

**It refuses careless fakes and no more**: scores over a generous ceiling, and
too many at once. The maintainer deletes what gets through.

**The website's player page will allow this one server** in its Content Security
Policy. Every other address stays blocked.

## Considered options

- **A leaderboard table in the engine**: less code in each game, but it would fix
  an API before any game had used one, and tie the engine to a server.
- **A ready-made leaderboard service**: most take HTTP requests, which a game
  can't send through the engine.
- **A program on a rented machine**: full control, with updates, certificates and
  backups to look after.
- **Replaying a recorded run on the server**: the strongest check of a score, but
  the server would have to run the game, and a replay may differ between
  platforms. Put off to #560, which became ADR 0044.
- **Leaving the website's games offline**: no change to its policy, but the
  website is where a game can be played without installing it.

## Consequences

- The project runs a server. If it stops, games keep their local scores and the
  website still works.
- The server's address ships in every copy of a game. If it changes, old copies
  lose the online list.
- A modified game can still send a believable fake score. For a game that opts
  in, a daily job finds the ones in the top 10 (ADR 0044).
- Any game on the website can reach the server, a shared link's code included.
  The server refuses game ids it doesn't list and limits how often anyone sends.
- Going past the free plan's daily limits stops the online list until they reset.
- Each game's Lua client was written again, so the client became a library
  that a game copies in: `site/community/libraries/leaderboard/` (#588). A change
  to the server's messages has to work with the copies already in games. The
  server's own tests run the library against it.
