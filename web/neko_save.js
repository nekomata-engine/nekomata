// Emscripten library: backs Nekomata's save/load API with `localStorage`.
//
// Linked at build time via `--js-library web/neko_save.js` (set in the
// justfile recipes). The C-side declarations live in `src/save.rs`'s
// emscripten cfg block.
//
// Memory ownership:
// - `neko_save_read` returns a pointer to a freshly malloc'd C string
//   the Rust caller must free via `neko_save_free`. We can't return
//   the JS string directly because Rust's `CStr::from_ptr` reads from
//   wasm memory until the trailing NUL.
// - `neko_save_free` calls `_free` (libc free, which `_malloc` here
//   pairs with). Routing free through the JS side keeps the pairing
//   symmetric and obvious.
//
// Failures (quota exceeded, localStorage disabled in private mode,
// etc.) are logged to console. A failed read or write doesn't surface as
// a Rust error: localStorage can fail per-browser-tab in ways the game
// code can't usefully recover from. A logged warning is more honest than
// a fabricated success. A failed remove does surface, because Clear Save
// Data resets the game only once its save is gone.

mergeInto(LibraryManager.library, {
  neko_save_write: function (keyPtr, valPtr) {
    var key = UTF8ToString(keyPtr);
    var val = UTF8ToString(valPtr);
    try {
      localStorage.setItem(key, val);
    } catch (e) {
      console.error("[nekomata] save write failed for key '" + key + "':", e);
    }
  },

  neko_save_read: function (keyPtr) {
    var key = UTF8ToString(keyPtr);
    var val = null;
    try {
      val = localStorage.getItem(key);
    } catch (e) {
      console.error("[nekomata] save read failed for key '" + key + "':", e);
    }
    if (val === null) return 0;
    var len = lengthBytesUTF8(val) + 1;
    var ptr = _malloc(len);
    stringToUTF8(val, ptr, len);
    return ptr;
  },

  // Returns 1 if the key is gone, 0 if the browser refused.
  neko_save_remove: function (keyPtr) {
    var key = UTF8ToString(keyPtr);
    try {
      localStorage.removeItem(key);
      return 1;
    } catch (e) {
      console.error("[nekomata] save remove failed for key '" + key + "':", e);
      return 0;
    }
  },

  neko_save_free: function (ptr) {
    _free(ptr);
  },
});
