// Emscripten library: the browser's active touches on the game canvas.
//
// Linked at build time via `--js-library web/neko_touch.js` (set in
// `.cargo/config.toml`). The C-side declarations live in `src/input.rs`
// (`RawTouches::read` and `main_pointer_is_finger`, emscripten cfg).
//
// Why not raylib's touch state: raylib's web touch callback stores only
// the first 8 touches of each event (MAX_TOUCH_POINTS). With 9+ fingers
// down, when one of the first 8 lifts, the waiting finger isn't in
// raylib's list until the next touch event refills it, so a player
// holding still never gets it tracked. Here we keep every touch.
//
// These listeners run alongside raylib's (emscripten registers its own
// on the same canvas); they never call preventDefault, so raylib's touch,
// mouse and gesture handling is unchanged.
//
// Positions are stored as fractions of the canvas's CSS box at event
// time, matching raylib's `targetX / cssWidth`. Rust multiplies by the
// screen size, giving exactly raylib's `GetTouchPosition` space.

mergeInto(LibraryManager.library, {
  $nekoTouch: {
    touches: [],
    installed: false,
    install: function () {
      if (nekoTouch.installed) return;
      var c = Module.canvas || document.getElementById("canvas");
      if (!c) return;
      nekoTouch.installed = true;
      var update = function (e) {
        // e.touches: every finger still down (ended/cancelled ones
        // already removed, positions current), the same list raylib's
        // callback reads, so no finger raylib saw today is dropped.
        var r = c.getBoundingClientRect();
        var w = r.width || 1;
        var h = r.height || 1;
        var list = [];
        for (var i = 0; i < e.touches.length; i++) {
          var t = e.touches[i];
          list.push({
            id: t.identifier,
            x: (t.clientX - r.left) / w,
            y: (t.clientY - r.top) / h,
          });
        }
        nekoTouch.touches = list;
      };
      var opts = { passive: true };
      c.addEventListener("touchstart", update, opts);
      c.addEventListener("touchmove", update, opts);
      c.addEventListener("touchend", update, opts);
      c.addEventListener("touchcancel", update, opts);
    },
  },

  // Listen from module load, before the first frame runs, so no touch is
  // missed. `neko_touch_count` retries in case the canvas wasn't set yet.
  $nekoTouch__postset: "nekoTouch.install();",

  neko_touch_count__deps: ["$nekoTouch"],
  neko_touch_count: function () {
    nekoTouch.install();
    return nekoTouch.touches.length;
  },

  neko_touch_id__deps: ["$nekoTouch"],
  neko_touch_id: function (i) {
    return nekoTouch.touches[i].id;
  },

  neko_touch_x__deps: ["$nekoTouch"],
  neko_touch_x: function (i) {
    return nekoTouch.touches[i].x;
  },

  neko_touch_y__deps: ["$nekoTouch"],
  neko_touch_y: function (i) {
    return nekoTouch.touches[i].y;
  },

  // `pointer` is the main pointer, so a laptop with a touch screen says
  // `fine`. A TV's remote is `coarse` too, but has no touch points.
  neko_touch_is_main_pointer: function () {
    return navigator.maxTouchPoints > 0 && matchMedia("(pointer: coarse)").matches ? 1 : 0;
  },
});
