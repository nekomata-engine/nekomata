# Instrument editor

The Instruments tab (ADR 0021, ADR 0022). `instruments.rs`'s module header lists the controls and keys; `instrument_doc.rs`'s gives the file format, field by field.

- **Files**: the tab is `instruments.rs`, its control placement `instruments/layout.rs`, the INSTRUMENT strip `instruments/strip.rs`, the display `instruments/screen.rs`, the strip's and the banks' fields and the keys' way through them `instrument_banks.rs`.
- **The instrument apart from the part**: a setting of the whole instrument goes in the INSTRUMENT strip, as a small encoder (`encoder::draw_small`, its name from `Field::label`); no bank shows one.
- **Randomize and Mutate** (`instrument_roll.rs`) roll only the selected part's source controls, transpose, level envelope and pitch envelope, after listing its modulators (`level_envelope.rs`). Each rolled value has a `Lock`; `Lock::of` gives the one an encoder's value has.
- **The editor and the game read a file the same way**: the restricted loader, then the game's own reader (`InstrumentOpts::from_lua_table`). A new field is added to that reader and to `save` in field order.
- **Picking a model applies its model init** (`model_init.rs`); a file that leaves a field out plays the engine's plain default, not the init.
- **Renaming rewrites the song files that link the instrument** (`instrument_rename.rs`); deleting is refused while a song file links it.
- **Starting points** are the factory presets (`factory_presets.rs`): New creates a file from one and never touches the open instrument, Preset replaces the open one as a single undo step; the WORDS list offers the factory words (`factory_words.rs`).
- A change to how an instrument sounds also takes the `sound-design-by-numbers` skill.
