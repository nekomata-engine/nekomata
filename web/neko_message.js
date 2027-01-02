// Emscripten library: tells the player on the page why a game can't start.
//
// Linked at build time via `--js-library web/neko_message.js` (set in
// `.cargo/config.toml`). The C-side declaration lives in `src/lib.rs`.
//
// Without a window the engine can't draw a message, and the page would stay
// black. It is part of `nekomata.js` rather than of `web/shell.html`, so a
// page of the game's own shows it too.

mergeInto(LibraryManager.library, {
  neko_show_message: function (textPtr) {
    var box = document.createElement("div");
    box.setAttribute("role", "alert");
    box.textContent = UTF8ToString(textPtr);
    // Above whatever the page has over its canvas.
    box.style.cssText =
      "position:fixed;inset:0;z-index:2147483647;display:flex;" +
      "align-items:center;justify-content:center;text-align:center;" +
      "padding:24px;box-sizing:border-box;background:#000;color:#fff1e8;" +
      "font:18px/1.5 system-ui,sans-serif";
    document.body.appendChild(box);
  },
});
