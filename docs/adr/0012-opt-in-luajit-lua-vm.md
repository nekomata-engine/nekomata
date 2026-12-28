# 12. LuaJIT as an opt-in Lua VM

Date: 2026-12-12

## Status

Accepted. Replaces ADR 0007's amendment of 2026-12-08 (LuaJIT measured).

## Context

ADR 0007 kept Lua 5.5 as the only Lua. On #46, LuaJIT ran plain Lua code
about 4x faster than Lua 5.5 with batching (about 8x on a physics loop
alone). The amendment still turned it down, because every game would pay
for it: Lua 5.1 semantics, a second build flavor, and no gain on web. It
said LuaJIT comes back only when a real game misses its frame budget and
an engine feature that moves its hot loop into Rust can't keep up. No game
has hit that bar.

We're adding LuaJIT anyway, because the design rejected then is not the one
adopted here. The cost is now bounded: a game opts in, `lua55` games don't
change, there's no FFI, LuaJIT runs on two targets, and the source stays
portable. The 2026-12-10 rule that an experiment has to work on desktop,
web and Android alike doesn't apply. On targets without LuaJIT the game
runs on `lua55`, which only gives up speed.

## Decision

- **A game picks its Lua VM.** `_config()` returns `lua_vm = "luajit"`
  to opt in, and `"lua55"` is the default. The existing throwaway-VM read
  of `_config()` reads the field, so ADR 0008 holds.
- **One source, both VMs.** A `luajit` game has to run unchanged on
  `lua55`, which is what runs it on every target that has no LuaJIT
  build. Web never gets LuaJIT, since it has no wasm backend.
- **LuaJIT targets in the first version:** Linux x64 and Windows x64.
  Every other platform (macOS, Linux ARM64, Android, web) runs `luajit`
  games on `lua55`, and export prints a one-line note saying so.
- **The standard library follows the declared `lua_vm`.** A `lua55` game
  sees plain Lua 5.5. A `luajit` game sees one portable environment on
  both VMs: `bit` and `table.unpack` are shimmed in, and `unpack`,
  `setfenv`, `jit` and `ffi` are removed.
- **No FFI.** It can't work on web, a bad index crashes the engine instead
  of raising a Lua error, and it would make the engine's buffer layout
  public API.
- **Two binaries.** mlua's Lua features can't be combined, so LuaJIT
  lives in a separate `nekomata-jit`. `nekomata run`/`dev` reads
  `_config()` and hands a `luajit` game over to `nekomata-jit`, which runs
  the whole session, including live reload.
- **Dialect checks.** In dev, `nekomata-jit` runs a lexical check and
  reports, in the error overlay, syntax that LuaJIT accepts but 5.5
  rejects: `LL`/`ULL`/`i` number suffixes, `0b` literals, and non-ASCII
  identifiers. The same check runs wherever a `luajit` game runs on 5.5
  and flags what 5.5 accepts but LuaJIT rejects: `//`, the bitwise
  operators and `<const>`/`<close>`. Export (on the 5.5 binary) compiles every `.lua` file it
  ships (not those `_config().export_exclude` leaves out) on Lua 5.5 and refuses to export a `luajit` game that fails. That gate
  catches the two cases a lexer can't: assigning to a `for` loop
  variable, and a label repeated in a nested block.
- **A UTF-8 BOM and a `#` first line are stripped** before loading, on
  both VMs and for every game.
- **Separate runtime templates** (`linux-x64-luajit`,
  `windows-x64-luajit`), fetched the first time a `luajit` game is run or
  exported.

## Consequences

- Every new standard-library or engine-API surface has to work the same
  on both VMs for `luajit` games.
- Every LuaJIT target doubles its runtime template, release assets and
  CI. Adding macOS or Android later is a separate decision.
- The loop-variable rule needs a line in the docs, because it's the one
  authors will hit on web after testing on native.
