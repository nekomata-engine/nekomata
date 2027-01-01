// The manual's addresses from when it was one file, which bookmarks and search
// results still have. Once the manual is chapters, the build checks that each
// one leads somewhere, and stops with a list of those that don't.

/** Each page's sections, by their ids. The first is the page's title. */
export const ADDRESSES = {
  "getting-started": ["install", "hello-nekomata", "updating-nekomata", "goals-and-non-goals", "feedback-and-issues"],
  "project-layout": [
    "project-layout", "checking-a-game-on-github", "releasing-a-game-on-github", "zed-tasks",
    "nekomata-in-your-code-editor", "script-errors-when-you-save", "errors-of-a-running-game", "asset-names",
    "pictures-of-images", "colors-beside-gfxcolor_", "opening-a-file-in-the-tools-window", "zed", "vs-code",
    "neovim", "connecting-another-code-editor", "completion-snippets",
  ],
  "game-loop": [
    "callbacks", "_config", "writing-a-luajit-game", "window-sizing-and-scaling", "lua-api",
    "compound-assignment-operators", "indexing", "randomness",
  ],
  "live-reload": [
    "writing-reload-friendly-scripts", "mutable-state-goes-in-state", "classes-live-in-their-own-module",
    "the-top-level-of-a-file-only-declares-things", "adding-a-field-to-state-mid-session",
    "closures-stored-in-state-go-stale", "catching-stray-globals", "reset",
  ],
  "coding-agents": ["working-with-coding-agents", "the-agent-files", "working-mode", "how-agents-check-their-work"],
  "from-pico-8": ["coming-from-pico-8"],
  graphics: [
    "gfx", "scrolling-with-the-camera", "custom-palettes-palettepng", "palette-edits-paletteeditslua",
    "custom-fonts-fontpng", "scaling-sprites", "3d-with-a-triangle-batch", "tiled-floors", "water-and-glass",
    "fog", "good-to-know",
  ],
  animation: ["anim", "animation-files-and-the-animation-player"],
  effects: ["effects-hitstop-screen-shake-flash-slow-mo"],
  shaders: ["shaders-advanced"],
  input: [
    "input", "default-bindings", "action-names", "control-glyphs-source-aware", "analog-sticks-and-triggers",
    "several-players", "mouse", "direct-keyboard-if-you-really-need-it",
  ],
  util: ["util"],
  "saves-and-menu": ["neko"],
  "game-data": ["loading-game-data-json-and-text", "encoding-a-lua-table-as-json"],
  connections: [
    "net", "network-access", "connections", "events", "lua-errors-and-network-failures", "limits",
    "what-closes-a-connection", "ws-or-wss", "passing-an-auth-token", "nekomata-check",
  ],
  synth: [
    "synth", "instruments", "samples", "reverb", "delay", "pan", "sends-settings", "spaces",
    "migrating-from-patches", "migrating-from-the-step-slide", "migrating-from-patterns",
    "migrating-from-the-in-phrase-hop", "migrating-from-file-sound-effects", "migrating-from-loop",
    "modulators", "models", "factory-words", "writing-a-dx7-voice", "tone",
  ],
  songs: ["song", "step-commands"],
  "sound-files": ["music"],
  tools: [
    "tools", "instrument-editor", "bouncing-instruments", "bouncing-songs", "songs", "arrangement-screen",
    "phrase-screen", "palette-editor", "sheet-editor", "animation-editor", "saves", "sends",
    "bring-your-own-tools",
  ],
  debugging: ["debugging", "verbose-mode-nekomata_verbose1", "shortcuts", "how-much-fits-in-a-frame"],
  export: [
    "export", "nekomatas-website", "leaving-files-out", "cross-platform-templates", "android",
    "signing-android-exports", "building-for-unsupported-platforms", "web-shell", "notes",
  ],
  "credits-and-license": ["license", "shipping-games", "credits", "reference-and-inspiration", "developing"],
  cheatsheet: ["cheatsheet"],
};

/**
 * Where an old page or section is now, as "chapter" or "chapter#heading". A
 * section whose heading is still on its page, or in one other chapter, is
 * found without an entry. It needs one when its heading has another text now,
 * is in several chapters, or when the only one with that text is another
 * subject. A page that went away always needs one.
 */
export const MOVES = {
  "graphics#custom-fonts-fontpng": "fonts",
  "graphics#3d-with-a-triangle-batch": "3d",
  "project-layout#nekomata-in-your-code-editor": "code-editors",
  // By its text, "Connections" would be the chapter's title.
  "connections#connections": "connections#connecting-and-sending",
  "credits-and-license#developing": "credits-and-license",
  // By its text, "Songs" would be the chapter about the song functions.
  "tools#songs": "song-editor",
};
