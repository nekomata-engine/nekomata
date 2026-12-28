# Song editor

The Songs tab (ADR 0028, ADR 0030). `songs.rs`'s module header lists every screen and key; read the part you change.

- **Files**: the phrase screen and the shared tab are `songs.rs`, the arrangement screen `songs/arrangement.rs`, the song overview's time layout `song_time.rs`. The document is `song_doc.rs`; a step's data and its compile checks are `step_doc.rs`; a step cell's look and typing are `step_cell.rs`.
- **The document never holds a song `song.compile` refuses**: `Document::apply` refuses such an edit (`compile_problem`), and a file that doesn't compile opens read-only. A new edit goes through that check.
- **One undo history for the whole song file**: phrases, chains and rows alike.
- **A refused action changes nothing and logs one line**, on both screens. Only a refused song file name is a toast: its box stays open to fix it. Bounce isn't an edit: its toast says what was written, or why nothing was.
- **Escape goes up a level** (phrase screen → chain pane → song grid) and is the tools window's only on the song grid (`takes_escape`).
- **A step command's rules** (which commands a step allows, their values) live in `step_command.rs`, shared with `song.compile`.
