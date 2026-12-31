# 8. `_config` stays the only project config

Date: 2026-12-07

## Status

Accepted. Extended by ADR 0047: `touch_buttons` also decides a game's touch
buttons on the website.

## Context

After nekomata forked, upstream usagi (`b082ad2`) added two new places to
configure a game: a `usagi.conf` file of `key = value` lines, and the same
lines as `--` comments at the top of `main.lua`. It deprecated the Lua
`_config()` callback, with removal planned for usagi v2. Its reasons:

- `_config()` only exists once the game's Lua has run, so tools need a Lua
  VM just to read the game id or the title.
- Order of operations is a trap. Top-level code that reads `GAME_W` runs
  before `_config()`, so it sees the default value.

ADR 0007 brings upstream's changes into nekomata, so we had to decide
whether this one comes too.

## Decision

nekomata keeps `_config()` as the only source of project config. It does
not port the conf file or the frontmatter, and it does not port
`9d5f5eb`, which only exists to read the game id from the conf file.

- **The tooling cost is already paid.** `Config::read_for_export`
  (`src/config.rs`) reads `_config()` in a throwaway VM, and the export,
  game-id, icon and macOS-bundle code all share it.
- **Two config sources means double the work.** Each source needs its own
  docs, validation and precedence rules, and every new setting has to
  exist in both.
- **The order-of-operations trap is a documentation issue.** nekomata's
  Lua conventions already say to keep game state in `_init`, and
  `_init` runs after `_config()`.

## Consequences

- New config settings ported from upstream are added as `_config()`
  fields, starting with `initial_fullscreen`.
- zeafy's features may assume `usagi.conf`. When porting them, convert
  that config to `_config()` fields.
