// Emscripten library: the browser's WebSocket, for connections (`net`).
//
// Linked at build time via `--js-library web/neko_net.js` (set in
// `.cargo/config.toml`). The C-side declarations live in `src/net/web.rs`,
// which also has the rules; this file only passes things on.
//
// A connection is known by its `listener`, the address Rust gave
// `neko_net_open`. What happens to it goes to Rust's `report` as it happens,
// from the browser's event loop, between two frames. A message, a reason or
// an exception's text waits in `nekoNet.incoming` during that call: Rust
// makes room for it, then copies it with `neko_net_read`. `report` returns 0
// once the connection is over, and the socket ends with it.
//
// Text crosses with its length, never as a C string: a message may hold
// zero bytes, and a leading byte order mark is part of it.

mergeInto(LibraryManager.library, {
  $nekoNetEncoder: "new TextEncoder()",
  $nekoNetDecoder: "new TextDecoder('utf-8', { ignoreBOM: true })",

  $nekoNet__deps: ["$nekoNetEncoder", "$nekoNetDecoder"],
  $nekoNet: {
    // The kinds of `report`, as `src/net/web.rs` numbers them.
    OPENED: 0,
    TEXT: 1,
    BINARY: 2,
    CLOSED: 3,
    LOST: 4,
    REFUSED: 5,

    // By listener: { socket, report, timer, sent, ends, settling }. `sent` is
    // how many bytes of messages the socket was given, and `ends` what it was
    // after each message that may still wait.
    links: {},
    incoming: null,

    text: function (ptr, len) {
      return nekoNetDecoder.decode(HEAPU8.subarray(ptr, ptr + len));
    },

    // `content` is a string or an ArrayBuffer.
    report: function (listener, report, kind, content, code) {
      nekoNet.incoming =
        typeof content === "string" ? nekoNetEncoder.encode(content) : new Uint8Array(content);
      var len = nekoNet.incoming.length;
      // After an abort the wasm can't be called any more.
      var goes_on = !ABORT && {{{ makeDynCall('iiiii', 'report') }}}(listener, kind, len, code);
      nekoNet.incoming = null;
      if (!goes_on) nekoNet.end(listener);
    },

    // Drops the messages that went out from `ends`. `bufferedAmount` counts no
    // message, only bytes, and goes down only once the page's script lets the
    // browser run, so this runs in a task of its own.
    settle: function (link) {
      link.settling = false;
      var gone = link.sent - link.socket.bufferedAmount;
      var waiting = link.ends.findIndex(function (end) {
        return end > gone;
      });
      link.ends = waiting < 0 ? [] : link.ends.slice(waiting);
    },

    // Forgets the connection and closes its socket, which first sends what
    // it still has. Nothing is reported after this.
    end: function (listener) {
      var link = nekoNet.links[listener];
      if (!link) return;
      delete nekoNet.links[listener];
      clearInterval(link.timer);
      var socket = link.socket;
      socket.onopen = socket.onmessage = socket.onclose = socket.onerror = null;
      // Does nothing on one already closing or closed.
      socket.close(1000);
    },
  },

  // `protocols` is a list with commas between, empty for none. Returns 0 when
  // the browser refused, after reporting why.
  neko_net_open__deps: ["$nekoNet"],
  neko_net_open: function (listener, report, url, url_len, protocols, protocols_len) {
    var tell = function (kind, content, code) {
      nekoNet.report(listener, report, kind, content, code);
    };
    var offered = nekoNet.text(protocols, protocols_len);
    var socket;
    try {
      socket = new WebSocket(nekoNet.text(url, url_len), offered ? offered.split(",") : []);
    } catch (e) {
      tell(nekoNet.REFUSED, String((e && e.message) || e), 0);
      return 0;
    }
    socket.binaryType = "arraybuffer";
    socket.onopen = function () {
      tell(nekoNet.OPENED, "", 0);
    };
    socket.onmessage = function (e) {
      tell(typeof e.data === "string" ? nekoNet.TEXT : nekoNet.BINARY, e.data, 0);
    };
    // Also follows the `error` event, which says nothing more.
    socket.onclose = function (e) {
      tell(e.wasClean ? nekoNet.CLOSED : nekoNet.LOST, e.reason, e.code);
    };
    // Except in Chromium when the page's Content Security Policy blocks the
    // connection: no `close` comes. One that does comes before the timeout.
    socket.onerror = function () {
      setTimeout(function () {
        var link = nekoNet.links[listener];
        if (link && link.socket === socket && socket.readyState === 3) {
          tell(nekoNet.LOST, "", 0);
        }
      }, 0);
    };
    nekoNet.links[listener] = { socket: socket, report: report, timer: 0, sent: 0, ends: [], settling: false };
    return 1;
  },

  // Copies what is being reported to `ptr`, which has room for it.
  neko_net_read__deps: ["$nekoNet"],
  neko_net_read: function (ptr) {
    HEAPU8.set(nekoNet.incoming, ptr);
  },

  neko_net_send__deps: ["$nekoNet"],
  neko_net_send: function (listener, ptr, len, binary) {
    var link = nekoNet.links[listener];
    if (!link) return;
    // `slice`: the browser may read the bytes after this returns.
    link.socket.send(binary ? HEAPU8.slice(ptr, ptr + len) : nekoNet.text(ptr, len));
    link.sent += len;
    link.ends.push(link.sent);
    if (!link.settling) {
      link.settling = true;
      setTimeout(function () {
        nekoNet.settle(link);
      }, 0);
    }
  },

  neko_net_unsent__deps: ["$nekoNet"],
  neko_net_unsent: function (listener, overhead) {
    var link = nekoNet.links[listener];
    return link ? link.socket.bufferedAmount + link.ends.length * overhead : 0;
  },

  // Starts the closing handshake; `code` is 0 for none. The connection is
  // lost when the server hasn't answered `grace_ms` after the browser last
  // got some of what was queued out: a browser may wait much longer (Chromium
  // over 15 s), and the connection keeps its place.
  neko_net_close__deps: ["$nekoNet"],
  neko_net_close: function (listener, code, reason, reason_len, grace_ms) {
    var link = nekoNet.links[listener];
    if (!link) return;
    if (code) {
      link.socket.close(code, nekoNet.text(reason, reason_len));
    } else {
      link.socket.close();
    }
    var unsent = link.socket.bufferedAmount;
    var by = performance.now() + grace_ms;
    link.timer = setInterval(function () {
      var left = link.socket.bufferedAmount;
      if (left < unsent) {
        unsent = left;
        by = performance.now() + grace_ms;
      } else if (performance.now() >= by) {
        nekoNet.report(listener, link.report, nekoNet.LOST, "", 0);
      }
    }, 100);
  },

  neko_net_end__deps: ["$nekoNet"],
  neko_net_end: function (listener) {
    nekoNet.end(listener);
  },
});
