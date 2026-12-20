# Animation editor

The Anim tab (ADR 0015; the layout's research is `docs/research/animation-editor-ui.md`). `animations.rs`'s module header lists the bands, rows, drawer and every edit.

- **Files**: the tab is `animations.rs`, the shared ms ruler `timeline.rs`, the sheet view `sheet_view.rs`. The document is `anim_doc.rs`.
- **The preview calls the animation core (`crate::anim`) directly**, so it plays exactly as the game does: a playback change goes in the core, never in the editor.
- **It never paints pixels** (`GLOSSARY.md` → Animation editor): frames are cells of the sprite sheet.
