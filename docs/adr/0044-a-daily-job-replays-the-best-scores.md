# 44. A daily job replays the best scores

Date: 2026-12-28

## Status

Accepted. Extends ADR 0043.

## Context

The leaderboard server refuses only careless fakes (ADR 0043). A modified game can
still send a believable score, and the maintainer deletes it by hand. A recording of
the run would prove the score: the same inputs in the same game lead to it again
(#560).

An experiment on 2026-12-28, with engine 4.2.0 and a community game, showed that
this works:

- 12 runs of up to 10 minutes gave the same scores on Linux and in Chromium.
  Positions differed slightly, because `math.sin` and `math.cos` aren't bit-identical
  on the two. With both in plain arithmetic, the 8 runs compared were bit-identical.
- `nekomata check` can run a replay script as it is, and replays 10 minutes in about
  6 seconds.

Windows, macOS, Android and other browsers were not tried.

## Decision

**A GitHub job in the `nekomata-engine/leaderboard` repository replays the top 10 once
a day.** It marks a score that comes out the same as checked. The engine doesn't
change.

**A game opts in, from one rules version on.** Every post under those rules needs a
recording and the version of the game that made it. Older rules keep their lists and
need none.

**A recording is text that the server never looks into.** Only the game's own replay
script reads it. The server deletes it once the score is checked.

**A mismatch is reported first, and deleted later.** Each game starts with a trial
that only reports. After about two weeks the maintainer switches it to deleting. That
never blocks a player, since a replay can also differ through a mistake in the game.

**The game's code runs in a sandbox** without a network, the maintainer's key or the
rest of the machine's files: a recording comes from a stranger. The steps before and
after it, in the same GitHub job, get the key.

## Considered options

- **Replaying inside the Cloudflare server**: a score could be checked before it is
  shown. But a Worker can't start a native program, so it needs an engine build that
  runs without a page, and likely the paid plan.
- **Replaying by hand**: nothing to build beyond the recordings, but fakes stay until
  the maintainer finds the time.
- **A GitHub job of its own for the replays**: no key on that machine at all. But one
  job can only hand the recordings to another as a file that anyone can download from a
  public repository, and a stolen recording can be posted as one's own.
- **Replaying every score**: more work each day for entries that few players see.

## Consequences

- A fake can be in the top 10 for up to a day.
- A game has to play in fixed steps, from a seed, with nothing else that changes a
  run. The server's README lists what that takes.
- A replay only proves that the inputs lead to the score. It doesn't catch a bot, or a
  run played in slow motion.
- Each version of a game that can post has to stay downloadable at its commit.
- GitHub switches a schedule off after 60 days without activity in a public
  repository. Scores then stay unchecked until someone switches it on again.
