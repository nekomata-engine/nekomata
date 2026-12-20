---
name: tools-window
description: Working in the tools window (`src/tools/`): a new tab, a new field or control on an editor (instrument, song, animation, sends), a keyboard shortcut, or an undoable edit.
---

The **tools window** is the desktop-only developer workbench (`GLOSSARY.md` → Tools). Every editor in it splits the same way, and that split is what keeps it testable.

## The split

- **Document model** (`instrument_doc`, `song_doc`, `anim_doc`, `sends_doc`): the **editor file** being edited and its undo history, as plain data. It draws nothing, so every edit is tested without a window. An edit is a command on the document; undo takes back one **gesture** (a drag, a typed value, one key press), never a single frame of one.
- **`editor_file.rs`**: the rules every editor file shares: the folder list, opening read-only when a file isn't plain data, running commands, saving whole once a gesture ends, noticing outside changes, create/rename/delete. An editor plugs in through its `Kind` adapter; it never reimplements these.
- **The tab** (`instruments.rs`, `songs.rs`, `animations.rs`, `sends.rs`): input, layout, drawing, and turning `Outcome`s and `Event`s into its own toasts. Colours come from `theme.rs`, the theme's single source of truth.

A new behaviour starts in the document model with its test, then gets its control on the tab. A test that needs a window is a design smell (CODING_STANDARDS.md → Tests).

## Branches

- **A new tab**: a module with `State` + `handle_input` + `draw` (`tools/mod.rs`'s header), registered in `TABS` in `tools/mod.rs`; the tab tests in `tools/mod.rs` check the bar's layout.
- **A new value to set**: an **encoder** (`tools/encoder/`) unless the value is a choice. Every dial in the window is an encoder, holding the mouse while dragged.
- **A keyboard shortcut**: check the tab's existing keys and the tools window's own (`Esc` asks before closing) before taking one; list it in the manual.
- **Song editor**: the phrase screen is `songs.rs`, the arrangement screen `songs/arrangement.rs`; a step's cell is `step_cell.rs`, its data `step_doc.rs`. ADR 0028 and ADR 0030 hold the decisions.
- **Instrument editor**: the screen layout is `instruments/layout.rs`; picking a model applies its **model init** (`model_init.rs`). Sound changes also take the `sound-design-by-numbers` skill.

## Done

- The edit lives in the document model, tested headless, undone in one gesture.
- `NEKOMATA_MANUAL.md` → `## Tools` → the tab's section says what the user can now do.
- When the change alters what a tab looks like, the PR body names the stale image in `docs/images/` (`tools.png`, `instruments.png`, `anim.png`) for the release's screenshot pass (stage 7 of `scripts/release_wizard.sh`). A person re-records it.
