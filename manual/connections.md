# Connections

Links your game to a server over WebSocket, to send and receive text and bytes, with the
`net` table. Use it for online scores or for playing together. The same code works on every
platform. A game only connects out: it can't accept connections, so two copies of a game
talk through a server you run.

This game says hello to a server, and shows the answer:

```lua
function _config()
  return { network = true }
end

function _init()
  State = { conn = net.connect("ws://localhost:8080"), reply = "" }
end

function _update()
  for e in State.conn:events() do
    if e.type == "open" then
      State.conn:send("hello")
    elseif e.type == "message" then
      State.reply = e.data
    elseif e.type == "error" then
      print("connection failed: " .. e.message)
    elseif e.type == "close" then
      State.is_offline = true
    end
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text(State.is_offline and "Offline" or State.reply, 8, 8, gfx.COLOR_WHITE)
end
```

[`examples/echo`](https://github.com/nekomata-engine/nekomata/tree/main/examples/echo)
is a runnable demo with its own small server: it shows the status, sends
messages, and offers to try again when the server can't be reached.

## Connecting and sending

- `net.connect(url, opts?)`: starts connecting, and returns the connection at once. The URL
  starts with `ws://` or, encrypted, `wss://` ([which one?](#ws-or-wss)). `opts.protocols`
  is a list of subprotocols to offer the server, the most wanted first, for a server that
  needs one.
- `conn.status`: `"connecting"`, `"open"`, `"closing"` or `"closed"`. It's the status right
  now, so it can be `"closed"` while the last events still wait to be read.
- `conn:events()`: goes over the [events](#events) that arrived since the last time, oldest
  first. Call it every frame.
- `conn:send(s)`: sends text. `conn:send_binary(s)`: sends bytes. Neither waits. They return
  `true` when the message was queued, which doesn't mean that it arrived. They return `false`
  when the connection isn't open, and drop the message, so wait for the `open` event first.
- `conn:close(code?, reason?)`: sends what is queued, then closes the connection. The code
  is `1000` (a normal close, the default with a reason) or `3000` to `4999`, and the
  reason at most 123 bytes of UTF-8. The `close` event comes once the server answers, and
  messages that arrive until then are dropped. A connection that is still connecting closes
  at once.

A connection that closed never opens again, and the engine doesn't reconnect for
you: call `net.connect` for a new one. Do that on a button press or after a
delay, not every frame.

Messages are plain Lua strings. [`neko.to_json`](game-data.md#encoding-a-lua-table-as-json)
turns a table into one, but the engine has no function that reads JSON from a
string: use a JSON library in Lua, or a simpler text format your game splits
itself. For compact binary messages, Lua 5.5 has `string.pack` and
`string.unpack`; LuaJIT doesn't.

## Events

Each event is a table with a `type`:

- `{ type = "open" }`: the connection is ready to send.
- `{ type = "message", data = "...", binary = false }`: a message from the
  server. `binary` is `true` for a binary message and `false` for text.
- `{ type = "error", message = "..." }`: the connection failed, and `message`
  says why. A `close` always follows. In a browser the message is vague about a
  failed connection, because browsers hide the cause from the page. The
  browser's console often says more.
- `{ type = "close", code = 1000, reason = "...", clean = true }`: the connection
  ended, and this is its last event. `code` and `reason` are what the server
  sent; without them, `code` is `nil` and `reason` is `""`. `clean` is `true` when
  both sides closed it, and `false` when it failed, was lost or never opened.
  On desktop and Android, a code that the WebSocket protocol doesn't allow, such
  as `2000`, arrives as `1002` with the reason `"Protocol violation"`: have your
  server use `1000` or `3000` to `4999`.

So handle every ending in `close`, and use `error` for logging.

## Network access

`network = true` in [`_config`](game-loop.md#_config) declares that the game talks to the
network. Without it, `net.connect` raises an error. A change to it applies when
you restart the game, not on a reset.

It also decides what an Android export asks for: the APK has the internet
permission only when the game sets `network = true`. Android grants that
permission at install, without asking the player.

It doesn't protect a computer. A game there has Lua's full standard library, `os.execute`
and `io` included, so it can run programs, read files and reach the network whatever
`_config` says. Run, check or export someone else's
project only when you trust it.

Games on the nekomata website can connect to one server only, the project's own
[leaderboard server](https://github.com/nekomata-engine/leaderboard), which keeps
scores for the games it lists. For any other address, `net.connect` gives
`error`, then `close` there.

To give your game an online top 10 on that server, copy the
[leaderboard library](https://nekomata-engine.github.io/community/libraries/leaderboard.html)
into it: one Lua file that connects, posts the scores and reads the answers.

## Lua errors and network failures

A mistake in the code raises a Lua error. A problem with the network never does:
it arrives as an `error` event, then `close`. These raise:

- `net.connect` with an invalid URL (anything but `ws://` or `wss://`, or one with
  spaces, a `#` fragment or a user name), or with a malformed or repeated
  subprotocol.
- `net.connect` with a URL and subprotocols over 8192 bytes together.
- `net.connect` in a game without network access.
- `net.connect` with 8 connections open already, or 64 running in the background.
- `conn:send` with text that isn't valid UTF-8. `send_binary` takes any bytes.
- `conn:close` with another code, or a reason that is too long or isn't UTF-8.

## What closes a connection

- `conn:close()`, the server, or a failure.
- A [reset](live-reload.md#reset), which closes every connection before `_init` runs again.
  Quitting does too.
- Lua collecting a connection your game no longer refers to. That can take a
  while, so call `conn:close()` when you want it closed right away.

These leave it open:

- A [live reload](live-reload.md). A connection kept in `State`
  carries on where it was.
- Any pause: the pause menu, the window losing focus, an Android app in the
  background, or a web build in a hidden browser tab. `_update` doesn't run
  then, so events wait until the game resumes, and a server that sends a lot
  can go over the limit meanwhile. Android may also drop the connection of an app
  in the background: the game reads its `close` when it resumes, and can connect
  again.

## `ws://` or `wss://`

Use `wss://` for a server on the internet. A web build on an HTTPS page, such as
on itch.io, needs it: browsers block `ws://` from there, and the connection gives
`error`, then `close`.

Use `ws://` for a server on your own machine or network. On desktop and Android,
`wss://` trusts a fixed list of public certificate authorities that ships with
the engine, not the operating system's, so a self-signed certificate fails. In a
web build the browser decides which certificates it trusts.

To try a web build with a server on your computer, open the page from
`localhost` too. A browser can block a page from
anywhere else, such as itch.io or your computer's network address, from
connecting to `localhost`, and Chromium does: the game gets `error`, then
`close`, and the browser's console says it was blocked.

On a phone, `localhost` is the phone itself. To reach a server on your computer
over a USB cable, run `adb reverse tcp:8080 tcp:8080` first.

## Passing an auth token

Custom headers aren't supported, because browsers don't let a page set them. Send
a token as the first message instead, and have the server ignore everything else
until it gets one it accepts:

```lua
function _config() return { network = true } end

function _init()
  State = { conn = net.connect("wss://example.com/play"), token = "a1b2c3" }
end

function _update()
  for e in State.conn:events() do
    if e.type == "open" then
      State.conn:send(neko.to_json({ type = "auth", token = State.token }))
    end
  end
end
```

Or put it in the URL, if the server must know who connects before it accepts.
Servers often log URLs, so prefer a token that expires soon:

```lua
function _config() return { network = true } end

-- Percent-encodes what a URL can't hold as it is.
local function url_encode(s)
  return (s:gsub("[^%w%-_.~]", function(c)
    return string.format("%%%02X", c:byte())
  end))
end

function _init()
  local token = "a1b2c3"
  State = { conn = net.connect("wss://example.com/play?token=" .. url_encode(token)) }
end
```

Either way, use `wss://`, so nobody on the way can read the token.

## `nekomata check`

[`nekomata check`](coding-agents.md#how-agents-check-their-work) never connects: every connection
there gives `error`, then `close`. So a check passes with no server running, and
it runs your game's offline path.

## Limits

The limits are the same on every platform, and fixed:

- **8 connections at once**, counting those still connecting or closing. A closed
  one frees its place. Close a connection you're done with: one you only stop
  referencing keeps its place until Lua collects it.
- **64 connections running in the background.** On desktop and Android, one you
  close while it still looks up its server's name goes on until the lookup is
  over, which can take most of a minute without a working network. Only a game
  that keeps connecting and closing many times a second gets there.
- **30 seconds to connect.** A connection that hasn't opened by then fails.
- **2 seconds to answer `conn:close()`.** They start over as long as the server
  still takes what you sent before the close, so a slow network doesn't cut it
  off. A server that hasn't answered by then gives an unclean `close`.
- **1024 events, or 16 MiB of messages, waiting to be read.** One more and the
  connection fails, so read `conn:events()` every frame. What was waiting is
  still there to read, before the `error` and the `close`. 16 MiB is also the
  largest message a game can receive.
- **16 MiB of sent messages waiting for the network**, counting 64 bytes more for
  each. A send that goes over returns `false`, and the connection fails.
- **1 MiB of answers to the server's pings.** The engine answers pings by itself.
  On desktop and Android, the connection fails when a server keeps sending them
  and doesn't read the answers.
