# 19. WebSocket connections are polled and limited to what browsers allow

Date: 2026-12-14

## Status

Accepted.

## Context

Games want to talk to servers: multiplayer relays, leaderboards, lobbies.
The engine had no networking. Only the desktop-only `export` and `update`
commands use HTTP (`ureq`). WebSocket is the one protocol every
**platform** can use, the web build included, so a game gets a single
primitive: an outgoing **connection** carrying text and binary messages.
Rooms, reconnecting and framing are left to Lua.

There were three choices that games would come to depend on:

- **How events reach the game.** Callbacks (`on_message`) that the engine
  calls before `_update`, or a queue that the game drains itself.
- **What the API allows.** Native sockets can set custom headers and see
  pings. The browser WebSocket API takes only a URL and subprotocols, and
  hides pings.
- **How native I/O runs.** Non-blocking sockets polled on the main thread
  each frame, or a background thread for each connection.

## Decision

- **Polling.** `net.connect(url, { protocols = {...} })` returns a
  connection. The game drains `conn:events()` (`open`, `message`, `close`,
  `error`) whenever it likes. Callbacks were rejected because **live
  reload** would leave a stored closure pointing at the old code, and
  because they would run game code at a time the game didn't choose. A
  queue also fits the web build: its main loop never blocks or suspends
  (no ASYNCIFY).
- **Only what browsers allow, on every platform.** A connection takes a
  URL and optional subprotocols and nothing else: no custom headers.
  Pings are answered invisibly. There's no keepalive or idle timeout. A
  connect timeout of 30 s is enforced by the engine everywhere. A game
  that works on desktop works the same in a browser.
- **One I/O thread for each native connection** (desktop and Android). It
  handles connecting, TLS (`rustls` with bundled `webpki-roots`), reading
  and writing, and talks to the session over channels, as in ADR 0010.
  Web feeds the same queue from the browser's event loop.

Limits and lifetime:

- At most 8 open connections.
- Inbound and outbound queues are capped, at roughly 1024 events or
  16 MiB. Going over the cap closes the connection with an error.
- A **reset** closes every connection. Garbage collection closes a
  dropped one. Live reload and every pause leave them open.
- Games declare **network access** in `_config`. Without it, `net.connect`
  is a Lua error, and the Android APK asks for no `INTERNET` permission.

## Consequences

- Games can't send auth headers. Tokens go in the URL or the first
  message.
- Every desktop and Android runtime ships `rustls`, `ring` and the root
  certificates, so it gets bigger, even for games that never connect.
- A game that stops draining its queue, or is backgrounded for a long
  time, sees its connection closed with an overflow error instead of
  growing memory without bound.
- Adding callbacks or headers later is additive. Removing them would not
  be, which is why the narrow surface comes first.
- What a browser rejects with an exception raises a Lua error on every
  platform: a close code other than 1000 or 3000–4999, a close reason over
  123 bytes, a malformed or repeated subprotocol, and text that isn't UTF-8.
- A URL and subprotocols over 8 KiB together raise too, on every platform.
  Servers take little more, and TLS holds only so much of a handshake.
- A `close` event's `code` is `nil` when the server sent none, where a
  browser reports 1005 or 1006.
- An I/O thread sleeps on its socket and on a wake-up from the game's side
  at once, through the `polling` crate, so a send goes out immediately and
  nothing polls on a timer, except while a connection is closing.
- An I/O thread ends as soon as the game lets go of its connection, even
  one still connecting, without waiting for the server. The exception is a
  thread looking up the host's name: the system call can't be cancelled, so
  the thread ends when the lookup does.
  Such threads no longer take one of the 8 places, so `net.connect` raises once
  64 threads are running. A game that retries every few seconds stays far below
  that.
- A server can't use up memory or hold a thread. An I/O thread stops reading
  after 1 MiB to look at its orders, and ends the connection when over 1 MiB of
  answers to pings waits because the server doesn't read them.
- A message waiting to be sent counts for 64 bytes besides its own, so that a
  game can't fill the memory with empty ones. A browser's `bufferedAmount` doesn't
  tell how many messages wait, so there the page keeps count.
- An `error` names the server by scheme, host and port only, because a URL can
  hold a token. An invalid URL isn't quoted at all.
- tungstenite replaces a close code that the protocol doesn't allow (1016 to
  2999 among others) with 1002 "Protocol violation" and doesn't tell the
  original, so that is what a game on desktop or Android reads.
- Network access isn't a sandbox: a desktop game has Lua's full standard library.
  The website's player limits connections itself, with a Content Security Policy.
- Quitting waits at most 100 ms for the open connections' last bytes to
  reach the system, and never for a server.
- `nekomata check` never connects: every connection there gives `error`,
  then `close`.
- The 8 connections include those still connecting or closing, and those a
  game dropped but Lua hasn't collected yet. `net.connect` doesn't collect
  garbage to make room: that would hide a game that reconnects every frame.
- The largest message a game can receive is 16 MiB, the cap on unread bytes.
- On the web a connection goes through `web/neko_net.js`, not emscripten's
  WebSocket library, which lets the exception of a browser that refuses a
  connection out of `new WebSocket`. Here it becomes `error`, then `close`.
- Browsers don't tell a page why a connection failed, so the `error` there is
  general. The browser's own console says more.
- A server gets 2 s to answer a close on every platform, counted from the last
  time some of what was queued before the close went out. So a slow network
  doesn't cut a message off, and a server that stopped reading still can't hold
  the connection. A browser may wait much longer (Chromium over 15 s), so on the
  web the engine stops waiting itself. "Went out" is what each system tells:
  confirmed by the server's side on Linux, Android and macOS, handed to the
  system on Windows and in a browser.
- When sending fails, what the server said before is still read, its close
  included, for at most those 2 s. A Windows system discards it when the other
  side resets the connection, so there it can be lost, on whichever side of the
  connection the Windows system is.
- A host with several addresses has them tried 250 ms apart, the earlier ones
  going on meanwhile, so an IPv6 address that leads nowhere doesn't use up the
  30 s. Browsers do the same.
