---
name: tools-window
description: Tools window work (`src/tools/`): a new tab, a new field or control on an editor (instrument, song, animation, sends), a keyboard shortcut, or an undoable edit.
---

The **tools window** is the desktop-only developer workbench (`GLOSSARY.md` → Tools). Every editor in it splits the same way, and that split is what keeps it testable.

## The split

- **Document model** (`GLOSSARY.md`): `instrument_doc`, `song_doc`, `anim_doc`, `sends_doc`, `sheet_doc`, `palette_doc`. Every edit is a command on it, tested without a window; one undo takes back one **gesture**.
- **`editor_file.rs`**: the file rules the instrument, song and animation editors share (folder list, read-only opening, saving whole once a gesture ends, outside changes, create/rename/delete), plugged in through each editor's `Kind` adapter. Three editors are the exceptions: `SendsEditor` in `sends_doc.rs` handles its spaces itself, borrowing only `ConfirmDelete`, `Fingerprint` and `is_file_name`, and `SheetEditor` in `sheet_doc.rs` ties the sheet editor to its one fixed file, `sprites/edits.lua`, borrowing only `Fingerprint`, and `PaletteEditor` in `palette_doc.rs` ties the palette editor to `palette/edits.lua` (and reads `palette.png`, never writing it), borrowing only `Fingerprint`.
- **The tab** (`instruments.rs`, `songs.rs`, `animations.rs`, `sends.rs`, `sheet_editor.rs`, `palette_editor.rs`): turns input into document commands, lays out and draws; the three `editor_file` tabs also turn its `Outcome`s and `Event`s into their toasts. Colours come from `theme.rs`.

A new behaviour starts in the document model with its test, then gets its control on the tab (CODING_STANDARDS.md → Tests).

## Branches

- **A new tab**: a module with `State` + `handle_input` + `draw` (`tools/mod.rs`'s header), a `Tool` variant, and its place in `TABS` in `tools/mod.rs`; `every_tool_has_one_tab` checks every `Tool` has one. No key switches tabs. A tab for a new folder of editor files also goes in `ListTab` and `FOLDERS` in `tools/opening.rs`, so `nekomata tools <file>` and the language server open them.
- **A new value to set**: an **encoder** (`tools/encoder/`) unless the value is a choice. Every dial in the window is an encoder.
- **A keyboard shortcut**: read the tab's module header for the keys it already takes. Escape opens the close dialog (`close_dialog.rs`) except while a tab is typing, an instrument picker is open, or the Songs tab takes it to go up a level or drop a selection; a tab that needs Escape joins `State::tab_takes_escape` in `tools/mod.rs`. List the shortcut in the manual.
- **One editor's own rules**: read its sibling file before changing it:
  - song editor: [`songs.md`](songs.md)
  - instrument editor: [`instruments.md`](instruments.md)
  - animation editor: [`animations.md`](animations.md)
  - Sends tab: [`sends.md`](sends.md)

## Done

- The edit lives in the document model, tested headless, undone in one gesture.
- The tab's chapter of the manual says what the user can now do: `manual/instrument-editor.md`, `manual/song-editor.md`, `manual/art-editors.md` (Palette, Sheet, Anim), or `manual/tools.md` (Saves, Sends, and what all tabs share).
- When the change alters what a tab looks like, its picture in `docs/images/` is retaken in the same PR: `python3 scripts/take_screenshots.py NAME.png` (Linux). The script holds the steps for each picture, with the places it clicks, so a control that moved moves there too. Where it can't run, the PR body names the stale picture; the release wizard's "Manual screenshots" stage finds it.
