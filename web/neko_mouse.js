// Emscripten library: keeps the mouse inside the game (pointer lock), and
// tells how far it moved, held or free.
//
// Linked at build time via `--js-library web/neko_mouse.js` (set in
// `.cargo/config.toml`). The C-side declarations live in
// `src/mouse_grab.rs` (web cfg).
//
// Why not raylib's `DisableCursor`: raylib keeps only the last movement
// event of a frame, so a mouse that reports faster than the game draws
// loses most of its movement. Here every event is added up.
//
// A free mouse is measured from pointer events, which say what moved: the
// mouse events a browser makes up after a tap would read as a jump.
//
// A browser gives the mouse only just after a click or a key press, and
// refuses it for about a second after the player took it back with Esc, so
// a refusal is normal: the next click or key asks again.

mergeInto(LibraryManager.library, {
  $nekoMouse: {
    wanted: false,
    broken: false,
    x: 0,
    y: 0,
    // Where the free mouse last was, or null when that isn't known.
    last: null,
    installed: false,
    canvas: function () {
      return Module.canvas || document.getElementById("canvas");
    },
    held: function () {
      var c = nekoMouse.canvas();
      return !!c && document.pointerLockElement === c;
    },
    ask: function () {
      var c = nekoMouse.canvas();
      if (!nekoMouse.wanted || nekoMouse.held() || !c.requestPointerLock) return;
      try {
        // Older browsers return nothing rather than a promise.
        var asked = c.requestPointerLock();
        if (asked && asked.catch) asked.catch(function () {});
      } catch (e) {}
    },
    install: function () {
      if (nekoMouse.installed) return;
      var c = nekoMouse.canvas();
      if (!c) return;
      nekoMouse.installed = true;
      c.addEventListener("mousedown", nekoMouse.ask);
      window.addEventListener("keydown", function (e) {
        if (e.key !== "Escape") nekoMouse.ask();
      });
      c.addEventListener("mousemove", function (e) {
        if (!nekoMouse.held()) return;
        var r = c.getBoundingClientRect();
        nekoMouse.x += e.movementX / (r.width || 1);
        nekoMouse.y += e.movementY / (r.height || 1);
      });
      c.addEventListener("pointermove", function (e) {
        if (nekoMouse.held() || e.pointerType === "touch") return;
        var r = c.getBoundingClientRect();
        var last = nekoMouse.last;
        if (last) {
          nekoMouse.x += (e.clientX - last.x) / (r.width || 1);
          nekoMouse.y += (e.clientY - last.y) / (r.height || 1);
        }
        nekoMouse.last = { x: e.clientX, y: e.clientY };
      });
      document.addEventListener("pointerlockchange", function () {
        nekoMouse.x = nekoMouse.y = 0;
        nekoMouse.last = null;
        // Still wanted and the page still has the focus: it was Esc.
        nekoMouse.broken =
          nekoMouse.wanted && !nekoMouse.held() && document.hasFocus();
      });
    },
  },

  neko_mouse_want__deps: ["$nekoMouse"],
  neko_mouse_want: function (wanted) {
    nekoMouse.install();
    if (nekoMouse.wanted === !!wanted) return;
    nekoMouse.wanted = !!wanted;
    if (wanted) nekoMouse.ask();
    else if (nekoMouse.held()) document.exitPointerLock();
  },

  neko_mouse_held__deps: ["$nekoMouse"],
  neko_mouse_held: function () {
    return nekoMouse.held() ? 1 : 0;
  },

  neko_mouse_take_x__deps: ["$nekoMouse"],
  neko_mouse_take_x: function () {
    var x = nekoMouse.x;
    nekoMouse.x = 0;
    return x;
  },

  neko_mouse_take_y__deps: ["$nekoMouse"],
  neko_mouse_take_y: function () {
    var y = nekoMouse.y;
    nekoMouse.y = 0;
    return y;
  },

  neko_mouse_take_broken__deps: ["$nekoMouse"],
  neko_mouse_take_broken: function () {
    var broken = nekoMouse.broken;
    nekoMouse.broken = false;
    return broken ? 1 : 0;
  },
});
