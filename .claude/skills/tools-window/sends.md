# Sends tab

The Sends tab (ADR 0027 for the settings, ADR 0029 for spaces). `sends.rs` and `sends_doc.rs`'s module headers say what each holds.

- **Its own file handling**: `SendsEditor` (`sends_doc.rs`) lists the project's spaces, opens one, saves every finished change and reopens a file something else wrote. It does not plug into `editor_file.rs`.
- **The tab and the game read a space the same way**: `crate::sends::read_named`. A file that isn't plain data opens read-only and is never overwritten.
- **The default space** (`sends.lua`) can't be renamed or deleted; New, Rename and Delete manage the others (`sends/<name>.lua`).
- **The open space is what the whole tools window plays through**, and the spaces' live reload hands new settings to the mixer. The tab plays nothing itself.
- **A new setting** joins `crate::sends`'s `SETTINGS` table and gets a `Knob` in `sends_doc.rs`, its knob on the tab.
