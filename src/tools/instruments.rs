//! Instruments tab, the instrument editor: lists the project's instrument
//! files (`instruments/*.lua`), opens the selected one as a [`Document`]
//! and edits it one part at a time ([`layout`] places the controls). The
//! INSTRUMENT [`strip`] holds the encoders of what belongs to the whole
//! instrument, with their names and values under them, and the live output.
//! The part row picks PART 1 or PART 2, adds a plain second part or removes
//! one, copies the selected part (Copy, or Ctrl+C) and pastes the copy over
//! the selected one, or as part 2 of an instrument with one (Paste, or
//! Ctrl+V), and shows the encoder being turned or hovered in large text.
//! Under it, the source row picks the part's source, one of the Plaits
//! models or SAMPLE (the picker opens over the screen; SAMPLE opens the
//! samples picker, the project's `sfx/*.wav` files by stem, held by
//! [`ProjectSamples`] and reloaded when they change: Up / Down or a click
//! highlights one and plays it as recorded, Space plays it again, and only
//! Assign or Enter gives it to the part), for a sample part its play mode,
//! for `synth.SIX_OP` its DX7 voice, and for `synth.SPEECH` its words: the
//! screen lists them, and the words picker removes one, adds a word file
//! from the project's `words/` folder, or copies a factory word
//! ([`factory_words`]) there and adds the copy. The display-only [`screen`]
//! shows the selected part (a sample part's waveform in place of the model
//! controls, marked where its start, loop start, length and slices fall);
//! four encoders turn the fields of the current
//! [`Bank`](instrument_banks::Bank) ([`instrument_banks`]: the model
//! controls or a sample part's start, loop start, length and slices, the
//! placement, the tone (with the degrade), the gate, or the selected
//! modulator). Under them, the bank buttons; the modulator slots, add and
//! remove, and the modulator's kind; and the filter, gate and pin toggles
//! beside the modulator's destination, LFO shape and sync. Slot 1 is the
//! part's **level envelope** (ADR 0048): its remove button and destination
//! are greyed out, and it has no LFO.
//!
//! Tab and Shift+Tab go through the strip and the banks, F1–F5 select an
//! encoder there, the arrows turn it. Input becomes document [`Command`]s;
//! each finished change is saved to the file. Edits are silent, except that
//! Randomize and Mutate play what they rolled. Play, on the name row, plays
//! the instrument at its `freq`, as `synth.sfx` does; Space is its
//! shortcut, except in the samples picker. PageUp / PageDown pick the file.
//! A `.syx` file dropped on the window imports its DX7 voice into a 6-op FM
//! part, or opens the voice picker on its 32-voice bank. The files are
//! handled by [`editor_file`]. A file that isn't plain instrument data
//! opens read-only with its reason, and an edit says so. Ctrl+R renames the
//! open file, keeping its undo history, and rewrites the song files that
//! link it ([`instrument_rename`](super::instrument_rename)). The file
//! buttons sit under the file list. New opens the factory preset picker
//! ([`factory_presets`]), the factory presets under their category labels:
//! picking one copies its file into the project under a numbered name
//! (`fx_coin_1`), opens it and starts renaming it, leaving the open
//! instrument alone. Dup, or Ctrl+D, copies the open instrument into a new
//! file (`kick_copy`, then `kick_copy_2`), opens it and starts renaming it;
//! the two files share nothing after that. Delete deletes it after a second
//! click, unless a song file links it: then it says which, and nothing is
//! deleted. Bounce, Bounce all and WET write instruments to WAV files
//! ([`bounce`]). The two-octave [`piano`] plays the instrument at any note
//! without changing its `freq`; an ADSR note sustains while its key is
//! held.
//!
//! Preset, left of Play on the name row, opens the same picker to replace
//! the open instrument, in one undo step. Randomize and Mutate, right of
//! the encoders, roll the selected part's sound
//! ([`instrument_roll`](super::instrument_roll)). Each value they roll has
//! a padlock on its own drawing of the [`screen`], in its colour; a click
//! (or L for the selected encoder's) locks it against them.

mod layout;
mod screen;
mod strip;

use super::audition;
use super::bounce;
use super::editor_file::{self, ConfirmDelete, EditorFiles, Event, scroll_to};
use super::encoder::{self, Action, Encoders, Entry, TextEntry, geometry};
use super::factory_presets::{self, FactoryPreset};
use super::factory_words;
use super::instrument_banks::{self, INSTRUMENT, Selection, View};
use super::instrument_doc::{
    self, Command, Document, Field, InstrumentDoc, InstrumentKind, LEVEL_SLOT, ModChoice, PartDoc,
    SyxImport,
};
use super::instrument_roll::Lock;
use super::piano::{self, Piano};
use super::pitch;
use super::samples::ProjectSamples;
use super::{HINT_Y, PANEL_H, PANEL_W, PANEL_X, PANEL_Y};
use crate::modulator::{
    DEFAULT_LFO_HZ, LFO_SYNC_CONSTS, LfoRate, LfoShape, ModDest, ModKind, ModShape,
};
use crate::plaits::lpc_words::MAX_WORDS;
use crate::plaits::{FilterType, Model, dx7};
use crate::sample::PlayMode;
use crate::tools::theme;
use layout::*;
use sola_raylib::prelude::*;
use std::path::Path;
use std::time::SystemTime;

/// How long a turned field's name and value stay in the readout.
const VALUE_SECS: f32 = 1.0;

/// How long a sustained (ADSR) voice that Randomize or Mutate played holds
/// before it is released: no key is holding it.
const AUTO_RELEASE_SECS: f32 = 0.4;

/// The toast on adding a word outside a project.
const NO_WORDS_FOLDER: &str = "words live in a project's words/ folder";

/// A list that opens over the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Picker {
    /// The selected part's model.
    Source,
    /// The project's `sfx/*.wav` files by stem, for the selected part to
    /// play in place of a model. Browsing it changes nothing: the
    /// highlighted one is assigned on its own.
    Samples,
    /// The selected 6-op FM part's DX7 voice.
    Dx7,
    /// The selected speech part's words: remove one, or add one of the
    /// project's word files or a factory word.
    Words,
    /// The factory presets, by category: New creates a file from the
    /// picked one.
    NewFrom,
    /// The same list: Preset replaces the open instrument with the picked
    /// one.
    ReplaceWith,
}

impl Picker {
    fn lists_factory_presets(self) -> bool {
        matches!(self, Picker::NewFrom | Picker::ReplaceWith)
    }
}

/// What picking a picker's entry does.
#[derive(Debug, Clone, PartialEq)]
enum Pick {
    Run(Command),
    /// Opens the samples picker.
    Samples,
    /// Highlights the sample of this stem in the samples picker, and plays
    /// it.
    Sample(String),
    /// Voice `i` of the dropped bank: registered when picked.
    BankVoice(usize),
    /// The project's word file `words/<name>.lua`: read when picked.
    AddWord(String),
    /// The factory word of this name: copied into the project when picked.
    FactoryWord(&'static str),
    /// Factory preset `i` of the library.
    FactoryPreset(usize),
    /// A category's label: picks nothing.
    Heading,
}

/// What the bounce buttons bounce.
#[derive(Debug, Clone, Copy, PartialEq)]
enum BounceWhat {
    /// The open instrument (Bounce).
    Open,
    /// Every instrument file of the project (Bounce all).
    All,
}

pub(super) struct State {
    /// The instrument files in the project's `instruments/` folder, and the
    /// open one.
    files: EditorFiles<InstrumentKind>,
    scroll: i32,
    focus: i32,
    /// The voice Play or Space started, released when it comes up (ADSR).
    held_voice: Option<u32>,
    /// Whether the mouse, not Space, pressed Play: its release lets go.
    play_by_mouse: bool,
    /// Counts down to releasing `held_voice` when Randomize or Mutate, not
    /// Play or Space, played it.
    auto_release: Option<f32>,
    can_play: bool,
    encoders: Encoders<Field>,
    /// The bank showing and the selected encoder (drawn with a ring), in it or
    /// in the strip.
    banks: Selection,
    /// The field last turned and how long its value stays in the readout.
    shown: Option<(Field, f32)>,
    /// Whether an arrow-key turn (one gesture while arrows are held) is
    /// open.
    arrow_turning: bool,
    /// The open text box, if a double-click opened one.
    entry: Option<TextEntry<Field>>,
    /// The open picker, and its list's scroll.
    picker: Option<Picker>,
    picker_scroll: i32,
    /// The sample highlighted in the open samples picker, by stem.
    highlight: Option<String>,
    /// The voice playing a sample from the samples picker, stopped when
    /// another starts, the picker closes or the tab is left.
    sample_voice: Option<u32>,
    /// The voices of the last `.syx` bank dropped on the window, offered
    /// in the DX7 picker after the shipped ones.
    bank_voices: Vec<dx7::Dx7Voice>,
    /// Commands from raygui controls, run after the frame's draw.
    pending: Vec<Command>,
    /// A bank voice picked during [`draw`], registered after it.
    picked_voice: Option<usize>,
    /// A word file picked during [`draw`], read after it.
    picked_word: Option<String>,
    /// The project's word files, read when the words picker opens.
    project_words: Vec<String>,
    /// The project's samples, played by the tools window's mixer, listed
    /// by the samples picker and drawn on the screen.
    samples: Option<ProjectSamples>,
    /// A message for the next frame's toast.
    toast: Option<String>,
    /// The new name being typed after Ctrl+R, while a rename is in progress.
    renaming: Option<String>,
    piano: Piano,
    /// Sustained (ADSR) voices the piano keys started, by key, released
    /// when the key comes up.
    piano_voices: Vec<(KeyboardKey, u32)>,
    /// The part last copied, which Paste pastes. It stays while other
    /// instruments are opened, and isn't the system clipboard.
    copied: Option<PartDoc>,
    /// The factory preset last picked, which the picker marks: an index
    /// into [`factory_presets::library`].
    last_preset: Option<usize>,
    /// The factory preset picked for New during [`draw`], created after it.
    new_from: Option<usize>,
    /// Whether Dup was clicked this frame.
    dup_clicked: bool,
    /// Whether Delete was clicked this frame.
    delete_clicked: bool,
    /// Delete's two-click confirmation.
    delete: ConfirmDelete,
    /// Mixed into each Randomize / Mutate seed so two clicks in the same
    /// clock tick still differ.
    rolls: u32,
    /// Whether a bounce bounces the sends too (WET).
    wet: bool,
    /// The bounce Bounce or Bounce all asked for this frame.
    bounce: Option<BounceWhat>,
}

impl State {
    /// `project_dir` is the project root; instrument files live in its
    /// `instruments/` folder. `can_play` is false without an audio device.
    pub fn new(project_dir: Option<&Path>, can_play: bool) -> Self {
        let dir = project_dir.map(|d| d.join("instruments"));
        let kind = InstrumentKind {
            factory_preset: factory_presets::library()[0],
            project: project_dir.map(Path::to_path_buf),
        };
        Self {
            files: EditorFiles::new(kind, dir),
            scroll: 0,
            focus: -1,
            held_voice: None,
            play_by_mouse: false,
            auto_release: None,
            can_play,
            encoders: Encoders::new(),
            banks: Selection::new(),
            shown: None,
            arrow_turning: false,
            entry: None,
            picker: None,
            picker_scroll: 0,
            highlight: None,
            sample_voice: None,
            bank_voices: Vec::new(),
            pending: Vec::new(),
            picked_voice: None,
            picked_word: None,
            project_words: Vec::new(),
            samples: project_dir.map(|p| ProjectSamples::load(p, crate::audio_engine::engine())),
            toast: None,
            renaming: None,
            piano: Piano::new(),
            piano_voices: Vec::new(),
            copied: None,
            last_preset: None,
            new_from: None,
            dup_clicked: false,
            delete_clicked: false,
            delete: ConfirmDelete::default(),
            rolls: 0,
            wet: false,
            bounce: None,
        }
    }

    /// Opens instrument file `name`, as picking it in the list does.
    pub(super) fn select(&mut self, name: &str) {
        self.files.rescan();
        self.files.pick_name(name);
        self.scroll = self.files.scroll_to_picked(self.scroll, LIST_H);
        self.sync(0.0);
    }

    /// The open file's name, and whether it's read-only.
    #[cfg(test)]
    pub(super) fn open_file(&self) -> Option<(&str, bool)> {
        Some((self.files.open_name()?, self.files.read_only().is_some()))
    }

    /// A seed for the next Randomize or Mutate.
    fn next_seed(&mut self) -> u32 {
        self.rolls = self.rolls.wrapping_add(1);
        let clock = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos() ^ d.as_secs() as u32);
        clock ^ self.rolls.wrapping_mul(0x9e37_79b9)
    }

    /// Copies the stand-in samples `preset` plays into the project, for
    /// its sample parts to play at once. Returns the toast's words on it,
    /// empty when there was nothing to copy.
    fn copy_stand_ins(&mut self, preset: &FactoryPreset) -> Result<String, String> {
        let Some(project) = self.files.kind_mut().project.clone() else {
            return Ok(String::new());
        };
        let written = factory_presets::copy_stand_ins(preset, &project)?;
        if written.is_empty() {
            return Ok(String::new());
        }
        self.poll_samples();
        Ok(format!("replace {} with your own", written.join(", ")))
    }

    /// New: opens the factory preset picker to create a file, whatever is
    /// open. A toast says why outside a project.
    fn press_new(&mut self) {
        self.delete.disarm();
        if let Err(reason) = self.files.save_dir() {
            self.toast = Some(reason);
            return;
        }
        // A turn still open would keep the new file from opening.
        end_arrow_turn(self);
        self.open_picker(Picker::NewFrom);
    }

    /// Preset: opens the factory preset picker to replace the open
    /// instrument. A toast says why when there is none to change.
    fn press_preset(&mut self) {
        if let Some(reason) = self.edit_refusal() {
            self.toast = Some(reason);
            return;
        }
        // A turn still open would take the preset into its own undo step.
        end_arrow_turn(self);
        self.open_picker(Picker::ReplaceWith);
    }

    /// Why the open instrument takes no edit, if it doesn't.
    fn edit_refusal(&self) -> Option<String> {
        if self.doc().is_some() {
            return None;
        }
        Some(match self.files.read_only() {
            Some(read_only) => read_only.refusal(),
            None => "select an instrument first".into(),
        })
    }

    /// Copy: keeps a copy of the selected part, for [`press_paste`](Self::press_paste).
    /// A read-only instrument whose text still reads gives its first part,
    /// as no tab selects one there. A toast says what was copied, or why
    /// nothing was.
    fn press_copy(&mut self) {
        let copied = match (self.doc(), self.files.read_only()) {
            (Some(doc), _) => {
                let part = doc.at().part;
                Some((part, doc.patch().part(part).clone()))
            }
            (None, Some(read_only)) => {
                let text = read_only.text.clone();
                let project = self.files.kind_mut().project.clone();
                instrument_doc::load_in(&text, project.as_deref())
                    .ok()
                    .map(|patch| (0, patch.first))
            }
            (None, None) => None,
        };
        self.toast = match copied {
            Some((part, copy)) => {
                self.copied = Some(copy);
                Some(format!("copied part {}", part + 1))
            }
            None => self.edit_refusal(),
        };
    }

    /// Paste: the copied part replaces the selected one, or becomes part 2
    /// of an instrument with one part, in one undo step. A toast says why
    /// when it can't. The command runs in [`after_draw`].
    fn press_paste(&mut self) {
        if let Some(reason) = self.edit_refusal() {
            self.toast = Some(reason);
            return;
        }
        let Some(copied) = self.copied.clone() else {
            self.toast = Some("copy a part first".into());
            return;
        };
        // A turn still open would take the paste into its own undo step.
        end_arrow_turn(self);
        self.pending.push(Command::PastePart(Box::new(copied)));
    }

    /// Ctrl with `key`: C copies the selected part, V pastes. Neither does
    /// anything while a name or a value is typed or a picker is open, nor
    /// during an encoder drag, whose undo step a paste would join.
    fn part_shortcut(&mut self, key: KeyboardKey) {
        if self.is_typing() || self.encoders.dragging().is_some() {
            return;
        }
        match key {
            KeyboardKey::KEY_C => self.press_copy(),
            KeyboardKey::KEY_V => self.press_paste(),
            _ => {}
        }
    }

    /// Picks factory preset `i` of the library, for what the open picker
    /// is for: [`after_draw`] creates the file or replaces the instrument.
    fn pick_factory_preset(&mut self, i: usize) {
        self.last_preset = Some(i);
        match self.picker {
            Some(Picker::NewFrom) => self.new_from = Some(i),
            Some(Picker::ReplaceWith) => self.replace_instrument(i),
            _ => {}
        }
    }

    /// Sets the open instrument to factory preset `i`. The toast says
    /// which stand-in samples to replace.
    fn replace_instrument(&mut self, i: usize) {
        let preset = factory_presets::library()[i];
        match self.copy_stand_ins(&preset) {
            Ok(note) => {
                self.pending.push(Command::FactoryPreset(preset));
                if !note.is_empty() {
                    self.toast = Some(note);
                }
            }
            Err(reason) => self.toast = Some(reason),
        }
    }

    /// Copies factory word `name` into the project and adds the copy to the
    /// selected part. A full part copies nothing.
    fn pick_factory_word(&mut self, name: &str) {
        if self.doc().is_some_and(|doc| !doc.takes_a_word()) {
            self.toast = Some(format!("a part speaks at most {MAX_WORDS} words"));
            return;
        }
        let Some(project) = self.files.kind_mut().project.clone() else {
            self.toast = Some(NO_WORDS_FOLDER.into());
            return;
        };
        match factory_words::copy(name, &project) {
            Ok(copied) => {
                self.picked_word = Some(name.to_string());
                if copied {
                    self.toast = Some(format!("words/{name}.lua is now the project's own"));
                }
            }
            Err(reason) => self.toast = Some(reason),
        }
    }

    /// Copies factory preset `i` into the project under the next free
    /// `<factory preset>_<n>` name, with the stand-in samples it plays,
    /// opens it and starts renaming it. Returns the toast.
    pub(super) fn create_instrument(&mut self, i: usize) -> String {
        let preset = factory_presets::library()[i];
        self.files.kind_mut().factory_preset = preset;
        // The samples first: the instrument never exists without them.
        let created = self
            .copy_stand_ins(&preset)
            .and_then(|note| Ok((self.files.create()?, note)));
        match created {
            Ok((name, note)) => {
                self.open_and_rename(&name);
                if note.is_empty() {
                    format!("new instrument {name}")
                } else {
                    format!("new instrument {name}: {note}")
                }
            }
            Err(reason) => reason,
        }
    }

    /// Dup (the button, or Ctrl+D): copies the open instrument, as the
    /// editor holds it, into a new file
    /// ([`EditorFiles::duplicate`](editor_file::EditorFiles::duplicate):
    /// `kick_copy`, then `kick_copy_2`), opens it and starts renaming it. A gesture in progress ends first, so the
    /// original's file and the copy both hold what was playing. There is
    /// no undo: delete the copy instead.
    fn press_dup(&mut self) {
        self.delete.disarm();
        self.toast = Some(match self.duplicate() {
            Ok(name) => format!("new instrument {name}"),
            Err(reason) => reason,
        });
    }

    fn duplicate(&mut self) -> Result<String, String> {
        let (name, patch) = match (self.files.open_name(), self.files.opened()) {
            (Some(name), Some(Ok(doc))) => (name.to_string(), doc.patch().clone()),
            (_, Some(Err(_))) => {
                return Err("read-only instrument: it doesn't load, so Dup can't copy it".into());
            }
            // Nothing is open outside a project either: say that first.
            _ => {
                self.files.save_dir()?;
                return Err("select an instrument first".into());
            }
        };
        self.run(Command::End);
        let copy = self.files.duplicate(&name, &patch)?;
        self.open_and_rename(&copy);
        Ok(copy)
    }

    /// Opens the instrument New or Dup just saved as `name` and starts
    /// renaming it, holding its whole name: Enter on it unchanged, or
    /// Escape, keeps the name.
    fn open_and_rename(&mut self, name: &str) {
        self.sync(0.0);
        self.renaming = Some(name.to_string());
    }

    /// Enter in the rename: renames the open file to the typed name
    /// (nothing to do when it is unchanged) and closes the rename.
    /// Returns the toast. A refused name keeps the rename open, so it
    /// can be fixed.
    fn enter_rename(&mut self) -> Option<String> {
        let new = self.renaming.clone()?;
        let Some(old) = self.files.open_name().map(str::to_string) else {
            self.renaming = None;
            return None;
        };
        if new == old {
            self.renaming = None;
            return None;
        }
        match self.files.rename(&new) {
            Ok(renamed) => {
                self.renaming = None;
                Some(renamed.toast(&old, &new))
            }
            Err(reason) => Some(reason),
        }
    }

    /// Escape in the rename: closes it, keeping the name.
    fn escape_rename(&mut self) {
        self.renaming = None;
    }

    /// Delete: refused at once, saying why, while a song file links the
    /// open instrument; otherwise the first press asks for a second, which
    /// deletes the file within [`ConfirmDelete::SECS`] and opens the next
    /// one. There is no undo.
    fn press_delete(&mut self) {
        let name = match self.files.deletable() {
            Ok(name) => name,
            Err(reason) => {
                self.delete.disarm();
                self.toast = Some(reason);
                return;
            }
        };
        if !self.delete.press() {
            self.toast = Some(format!(
                "click Delete again to delete instruments/{name}.lua"
            ));
            return;
        }
        // Checked again: a song may have linked it since the first press.
        match self.files.delete() {
            Ok(_) => {
                self.sync(0.0);
                self.toast = Some(format!("deleted instruments/{name}.lua"));
            }
            Err(reason) => self.toast = Some(reason),
        }
    }

    /// Play (the button, or Space): plays the open instrument at its
    /// `freq`, as `synth.sfx` plays it. A sustained (ADSR) voice is held
    /// until [`release_play`](Self::release_play); a toast says why
    /// nothing played.
    fn press_play(&mut self) {
        let doc = match playable(self) {
            Ok(doc) => doc,
            Err(msg) => {
                self.toast = Some(msg);
                return;
            }
        };
        self.release_play();
        self.auto_release = None;
        let id = audition::note_on(&doc);
        if doc.sustains() {
            self.held_voice = Some(id);
        }
    }

    /// Releases the voice Play holds, if any.
    fn release_play(&mut self) {
        if let Some(id) = self.held_voice.take() {
            audition::note_off(id);
        }
    }

    /// Opens `picker`, closing the one that was open. The samples picker
    /// starts on the selected part's sample, silently.
    fn open_picker(&mut self, picker: Picker) {
        self.close_picker();
        self.picker = Some(picker);
        self.picker_scroll = 0;
        if picker == Picker::Samples {
            self.highlight = self
                .doc()
                .and_then(|doc| doc.patch().part(doc.at().part).sample.clone());
            self.samples_changed();
        }
    }

    /// Closes the open picker, if any, and stops the sample it plays.
    fn close_picker(&mut self) {
        self.picker = None;
        self.highlight = None;
        self.stop_sample();
    }

    /// Stops the sample the samples picker plays, if any.
    fn stop_sample(&mut self) {
        if let Some(id) = self.sample_voice.take() {
            audition::cut(id);
        }
    }

    /// Highlights sample `stem` in the samples picker and plays it: the
    /// part keeps the sample it has.
    fn browse_to(&mut self, stem: String) {
        self.highlight = Some(stem);
        self.reveal_highlight();
        self.play_highlight();
    }

    /// Moves the samples picker's highlight `by` rows, around the ends of
    /// the list, and plays the sample there. With nothing highlighted, it
    /// starts at the first sample going down, the last going up.
    fn step_highlight(&mut self, by: i32) {
        let mut stems = self.sample_stems();
        if stems.is_empty() {
            return;
        }
        let n = stems.len() as i32;
        let row = match self.highlight_row(&stems) {
            Some(row) => (row as i32 + by).rem_euclid(n),
            None if by < 0 => n - 1,
            None => 0,
        };
        self.browse_to(stems.swap_remove(row as usize));
    }

    /// Plays the highlighted sample from its start, as recorded, cutting
    /// off the one playing. Nothing plays without an audio device.
    fn play_highlight(&mut self) {
        self.stop_sample();
        if !self.can_play {
            return;
        }
        let Some(stem) = &self.highlight else {
            return;
        };
        match audition::play_sample(stem) {
            Ok(id) => self.sample_voice = Some(id),
            Err(reason) => self.toast = Some(reason),
        }
    }

    /// Gives the selected part the highlighted sample, one undo step, and
    /// closes the picker. The command runs in [`after_draw`].
    fn assign_highlight(&mut self) {
        let Some(stem) = self.highlight.take() else {
            return;
        };
        // An arrow still held from before the picker opened would take the
        // change into its own undo step.
        end_arrow_turn(self);
        self.pending.push(Command::SetSample(stem));
        self.close_picker();
    }

    /// The highlighted sample's row among `stems`.
    fn highlight_row(&self, stems: &[String]) -> Option<usize> {
        let highlight = self.highlight.as_ref()?;
        stems.iter().position(|stem| stem == highlight)
    }

    /// Scrolls the samples picker to show the highlighted sample.
    fn reveal_highlight(&mut self) {
        let stems = self.sample_stems();
        if let Some(row) = self.highlight_row(&stems) {
            self.picker_scroll = scroll_to(row, self.picker_scroll, PICKER_ROWS, stems.len());
        }
    }

    /// The samples picker's list is new: the highlight stays on its sample,
    /// in view, or clears when the project has no such file.
    fn samples_changed(&mut self) {
        if self.highlight_row(&self.sample_stems()).is_none() {
            self.highlight = None;
        }
        self.reveal_highlight();
    }

    /// **Bounces** the open instrument or every instrument file of the
    /// project, at its base pitch: the toast says what became of them.
    /// Renders on an engine of its own, so it needs no audio device.
    fn press_bounce(&mut self, what: BounceWhat) {
        let Some(project) = self.files.kind_mut().project.clone() else {
            self.toast = Some("bouncing needs a project".into());
            return;
        };
        let only = match what {
            BounceWhat::All => None,
            BounceWhat::Open => match self.files.open_name() {
                Some(name) => Some(name.to_string()),
                None => {
                    self.toast = Some("select an instrument first".into());
                    return;
                }
            },
        };
        let opts = bounce::Options {
            only,
            wet: self.wet,
            ..bounce::Options::default()
        };
        self.toast = Some(match bounce::bounce_project(&project, &opts) {
            Ok(report) if report.instruments.is_empty() => "no instruments to bounce".into(),
            Ok(report) => report.summary(),
            Err(reason) => reason,
        });
    }

    /// True while a rename or an encoder value is being typed, or a
    /// picker is open: the tools window then leaves Escape to this tab.
    pub(super) fn is_typing(&self) -> bool {
        self.renaming.is_some() || self.entry.is_some() || self.picker.is_some()
    }

    /// What the tab's encoders ask of the tools window: see [`encoder::Grip`].
    pub(super) fn grip(&self) -> encoder::Grip {
        self.encoders.grip()
    }

    /// The field the part row names in large text with its value: the one
    /// being turned, else the encoder the mouse is over. Nothing while a
    /// picker covers the editor.
    fn readout(&self) -> Option<Field> {
        let hovered = self.encoders.hovered().filter(|_| self.picker.is_none());
        self.shown.map(|(field, _)| field).or(hovered)
    }

    fn doc(&self) -> Option<&Document> {
        self.files.doc()
    }

    /// Runs `command` through the open file ([`EditorFiles::run`]): saved
    /// once no gesture is open. A refusal, a failed write or an outside
    /// change saved over is the next toast. Returns whether the patch
    /// changed.
    fn run(&mut self, command: Command) -> bool {
        let outcome = self.files.run(command);
        if let Some(msg) = outcome.message(self.files.open_name().unwrap_or_default()) {
            self.toast = Some(msg);
        }
        outcome.changed()
    }

    /// Advances the folder's rescan clock by `dt` and opens the picked
    /// file, or re-reads it when it changed outside the editor. A new
    /// document: no gesture, text box or picker carries over. With no file
    /// open, there is nothing to pick a sample or a replacement for.
    fn sync(&mut self, dt: f32) {
        let event = self.files.poll(dt);
        if matches!(event, Event::Opened | Event::Closed) {
            // An armed delete was for the file that was open.
            self.delete.disarm();
        }
        if event == Event::Closed
            && matches!(self.picker, Some(Picker::Samples | Picker::ReplaceWith))
        {
            self.close_picker();
        }
        if matches!(event, Event::Opened | Event::Reread) {
            self.encoders = Encoders::new();
            self.entry = None;
            self.close_picker();
            self.arrow_turning = false;
            self.shown = None;
        }
    }

    /// **Live reload** of the project's samples, whichever tab shows: the
    /// files saved, added or removed since they were read.
    pub(super) fn poll_samples(&mut self) -> Vec<String> {
        let changed = self
            .samples
            .as_mut()
            .map_or_else(Vec::new, ProjectSamples::poll);
        if !changed.is_empty() && self.picker == Some(Picker::Samples) {
            self.samples_changed();
        }
        changed
    }

    /// The stem of every `.wav` file under the project's `sfx/`, sorted:
    /// the samples picker's list.
    fn sample_stems(&self) -> Vec<String> {
        self.samples
            .as_ref()
            .map_or_else(Vec::new, ProjectSamples::stems)
    }

    /// Imports the `.syx` file at `path` into the selected part: a single
    /// voice at once, a bank into the DX7 picker. Returns the toast.
    fn import_syx(&mut self, path: &Path) -> String {
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into(),
        );
        let Some(doc) = self.doc() else {
            return self.edit_refusal().unwrap_or_default();
        };
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) => return format!("{name}: {e}"),
        };
        match instrument_doc::import_syx(doc, &name, &bytes) {
            Ok(SyxImport::Voice(command)) => {
                self.run(command);
                format!("DX7 voice from {name}")
            }
            Ok(SyxImport::Bank(voices)) => {
                let n = voices.len();
                self.bank_voices = voices;
                self.open_picker(Picker::Dx7);
                format!("{name}: pick one of its {n} voices")
            }
            Err(reason) => reason,
        }
    }
}

pub(super) fn handle_input(rl: &mut RaylibHandle, state: &mut State, dt: f32) -> Option<String> {
    // First, so a rename or picker opened while Play is held can't keep
    // the voice from letting go.
    play_release_input(rl, state);
    if rl.is_file_dropped() {
        let dropped = rl.load_dropped_files();
        if let Some(path) = crate::launcher::dropped_paths(&dropped).first() {
            let toast = state.import_syx(path);
            state.toast = Some(toast);
        }
    }
    if state.renaming.is_some() {
        return type_rename(rl, state);
    }
    if state.picker.is_some() && rl.is_key_pressed(KeyboardKey::KEY_ESCAPE) {
        state.close_picker();
    }

    let typing = state.entry.is_some();
    let n = state.files.names().len();
    if n > 0 && !typing && state.encoders.dragging().is_none() {
        let picked = state.files.picked();
        if rl.is_key_pressed(KeyboardKey::KEY_PAGE_UP) {
            state.files.pick(Some(match picked {
                Some(i) if i > 0 => i - 1,
                _ => n - 1,
            }));
        }
        if rl.is_key_pressed(KeyboardKey::KEY_PAGE_DOWN) {
            state.files.pick(Some(match picked {
                Some(i) if i + 1 < n => i + 1,
                _ => 0,
            }));
        }
    }
    state.delete.tick(dt);
    state.sync(dt);

    if !typing {
        samples_input(rl, state);
        edit_input(rl, state, dt);
    }

    if let Some(t) = &mut state.auto_release {
        *t -= dt;
        if *t <= 0.0 {
            state.auto_release = None;
            state.release_play();
        }
    }
    play_input(rl, state, typing);
    if let Some(msg) = piano_input(rl, state, typing) {
        return Some(msg);
    }
    // Ctrl+C and Ctrl+V copy and paste a part, Ctrl+D duplicates the
    // instrument, Ctrl+R renames it (not F2: F1–F5 select encoders).
    let ctrl = rl.is_key_down(KeyboardKey::KEY_LEFT_CONTROL)
        || rl.is_key_down(KeyboardKey::KEY_RIGHT_CONTROL);
    for key in [KeyboardKey::KEY_C, KeyboardKey::KEY_V] {
        if ctrl && rl.is_key_pressed(key) {
            state.part_shortcut(key);
        }
    }
    if !typing && ctrl && rl.is_key_pressed(KeyboardKey::KEY_D) {
        state.press_dup();
        return state.toast.take();
    }
    if !typing && ctrl && rl.is_key_pressed(KeyboardKey::KEY_R) {
        return match state.files.open_name() {
            Some(name) => {
                state.renaming = Some(name.to_string());
                None
            }
            None => Some("select an instrument first".into()),
        };
    }
    state.toast.take()
}

/// Edits the new name: Enter renames, Escape cancels. The open patch
/// keeps its undo history under the new name, and the song files that
/// link it are rewritten.
fn type_rename(rl: &mut RaylibHandle, state: &mut State) -> Option<String> {
    let typed = state.renaming.as_mut()?;
    while let Some(c) = rl.get_char_pressed() {
        if editor_file::takes_char(c) {
            typed.push(c);
        }
    }
    if rl.is_key_pressed(KeyboardKey::KEY_BACKSPACE)
        || rl.is_key_pressed_repeat(KeyboardKey::KEY_BACKSPACE)
    {
        typed.pop();
    }
    if rl.is_key_pressed(KeyboardKey::KEY_ESCAPE) {
        state.escape_rename();
        return None;
    }
    if rl.is_key_pressed(KeyboardKey::KEY_ENTER) || rl.is_key_pressed(KeyboardKey::KEY_KP_ENTER) {
        return state.enter_rename();
    }
    None
}

/// The samples picker's keys: Up / Down highlight and play the sample
/// above or below, Space plays the highlighted one again, Enter assigns it.
fn samples_input(rl: &RaylibHandle, state: &mut State) {
    if state.picker != Some(Picker::Samples) {
        return;
    }
    for (key, by) in [(KeyboardKey::KEY_UP, -1), (KeyboardKey::KEY_DOWN, 1)] {
        if rl.is_key_pressed(key) || rl.is_key_pressed_repeat(key) {
            state.step_highlight(by);
        }
    }
    if rl.is_key_pressed(KeyboardKey::KEY_SPACE) {
        state.play_highlight();
    }
    if rl.is_key_pressed(KeyboardKey::KEY_ENTER) || rl.is_key_pressed(KeyboardKey::KEY_KP_ENTER) {
        state.assign_highlight();
    }
}

/// Lets go of the voice Play or Space holds once Space or the mouse
/// button that pressed Play is up, wherever the pointer is.
fn play_release_input(rl: &RaylibHandle, state: &mut State) {
    let mouse_up = !rl.is_mouse_button_down(MouseButton::MOUSE_BUTTON_LEFT);
    if rl.is_key_released(KeyboardKey::KEY_SPACE) || (state.play_by_mouse && mouse_up) {
        state.play_by_mouse = false;
        state.release_play();
    }
}

/// Play and its shortcut Space: a press plays the open instrument at its
/// `freq`, and a sustained voice holds until [`play_release_input`] lets
/// go. In the samples picker Space is [`samples_input`]'s. The button
/// presses on mouse-down, not on raygui's click (a release), so it can
/// hold.
fn play_input(rl: &RaylibHandle, state: &mut State, typing: bool) {
    let left = MouseButton::MOUSE_BUTTON_LEFT;
    let browsing = state.picker == Some(Picker::Samples);
    if !typing && !browsing && rl.is_key_pressed(KeyboardKey::KEY_SPACE) {
        state.press_play();
    }
    // Only where the button is drawn enabled: see `draw_play`.
    if play_clickable(state)
        && rl.is_mouse_button_pressed(left)
        && play_button().check_collision_point_rec(rl.get_mouse_position())
    {
        state.play_by_mouse = true;
        state.press_play();
    }
}

/// Whether Play takes a click: an instrument open that can play, and no
/// picker or rename over the editor.
fn play_clickable(state: &State) -> bool {
    state.picker.is_none() && state.renaming.is_none() && playable(state).is_ok()
}

/// The tab hears no more input, since another tab or the close dialog
/// takes it: every voice Play, Space or a piano key holds goes into its
/// release, the samples picker's sample stops, and an arrow-key turn ends
/// and is saved, since the key or button that would end it comes up where
/// this tab no longer hears it.
pub(super) fn leave(state: &mut State) {
    end_arrow_turn(state);
    state.play_by_mouse = false;
    state.auto_release = None;
    state.release_play();
    state.stop_sample();
    for (_, id) in state.piano_voices.drain(..) {
        audition::note_off(id);
    }
}

/// The piano keys: a press plays the instrument at the key's note, a
/// release ends its sustained voice. `[` and `]` shift the octave. Ctrl
/// leaves the keys to shortcuts (Ctrl+Z).
fn piano_input(rl: &RaylibHandle, state: &mut State, typing: bool) -> Option<String> {
    state.piano_voices.retain(|&(key, id)| {
        let held = rl.is_key_down(key);
        if !held {
            audition::note_off(id);
        }
        held
    });
    let ctrl = rl.is_key_down(KeyboardKey::KEY_LEFT_CONTROL)
        || rl.is_key_down(KeyboardKey::KEY_RIGHT_CONTROL);
    if typing || ctrl || state.picker.is_some() {
        return None;
    }
    if rl.is_key_pressed(piano::OCTAVE_DOWN) {
        state.piano.shift(-1);
    }
    if rl.is_key_pressed(piano::OCTAVE_UP) {
        state.piano.shift(1);
    }
    let mut toast = None;
    for key in piano::KEYS {
        if rl.is_key_pressed(key)
            && let Some(midi) = state.piano.note(key)
        {
            toast = toast.or(play_key(state, key, midi));
        }
    }
    toast
}

/// Encoders and editing keys: turns the encoder actions and the section,
/// F1–F5 and arrow keys into document commands, saves and plays.
fn edit_input(rl: &RaylibHandle, state: &mut State, dt: f32) {
    let ctrl = rl.is_key_down(KeyboardKey::KEY_LEFT_CONTROL)
        || rl.is_key_down(KeyboardKey::KEY_RIGHT_CONTROL);
    let Some(view) = state.doc().map(View::of) else {
        // A read-only patch takes no edit: an editing key says why.
        let arrows = [
            KeyboardKey::KEY_UP,
            KeyboardKey::KEY_DOWN,
            KeyboardKey::KEY_LEFT,
            KeyboardKey::KEY_RIGHT,
        ];
        let tried = (ctrl && rl.is_key_pressed(KeyboardKey::KEY_Z))
            || (!ctrl && rl.is_key_pressed(KeyboardKey::KEY_L))
            || arrows.into_iter().any(|k| rl.is_key_pressed(k));
        if tried && let Some(read_only) = state.files.read_only() {
            state.toast = Some(read_only.refusal());
        }
        return;
    };
    let shift =
        rl.is_key_down(KeyboardKey::KEY_LEFT_SHIFT) || rl.is_key_down(KeyboardKey::KEY_RIGHT_SHIFT);
    if ctrl && rl.is_key_pressed(KeyboardKey::KEY_Z) {
        state.run(Command::Undo);
    }
    if rl.is_key_pressed(KeyboardKey::KEY_TAB) {
        if shift {
            state.banks.previous_section(&view);
        } else {
            state.banks.next_section(&view);
        }
    }
    if !ctrl
        && state.picker.is_none()
        && rl.is_key_pressed(KeyboardKey::KEY_L)
        && let Some(field) = state.banks.field(&view)
        && let Some(lock) = state.doc().and_then(|doc| Lock::of(doc, field))
    {
        state.run(Command::ToggleLock(lock));
    }
    if state.picker.is_none()
        && rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT)
        && let Some(doc) = state.doc()
        && let Some(lock) =
            screen::lock_at(rl.get_mouse_position(), doc.patch().part(doc.at().part))
    {
        state.run(Command::ToggleLock(lock));
    }
    let f_keys = [
        KeyboardKey::KEY_F1,
        KeyboardKey::KEY_F2,
        KeyboardKey::KEY_F3,
        KeyboardKey::KEY_F4,
        KeyboardKey::KEY_F5,
    ];
    for (slot, key) in f_keys.into_iter().enumerate() {
        if rl.is_key_pressed(key) {
            state.banks.select(slot, &view);
        }
    }
    arrow_input(rl, state, &view, shift);

    let knobs = live_knobs(state, &view);
    for (field, action) in state.encoders.update_sized(rl, &knobs) {
        state.banks.pick(field, &view);
        match action {
            Action::Begin => {
                state.run(Command::Begin);
            }
            Action::Turn {
                travel,
                fine,
                snap,
                tick,
            } => {
                state.shown = Some((field, VALUE_SECS));
                state.run(Command::Turn {
                    field,
                    travel,
                    fine,
                    snap,
                    tick,
                });
            }
            Action::End => {
                state.run(Command::End);
            }
            Action::Reset => {
                state.shown = Some((field, VALUE_SECS));
                state.run(Command::Reset(field));
            }
            Action::Type => {
                let Some(doc) = state.doc() else { continue };
                let value = doc.patch().get_at(doc.at(), field);
                state.entry = Some(TextEntry::new(field, &instrument_doc::format_number(value)));
            }
        }
    }

    if let Some(field) = state.encoders.dragging() {
        state.shown = Some((field, VALUE_SECS));
    } else if let Some((_, t)) = &mut state.shown {
        *t -= dt;
        if *t <= 0.0 {
            state.shown = None;
        }
    }
}

/// The arrows turn the selected encoder: Up / Down by a wheel tick,
/// Left / Right by a fine one, Shift snapping. Holding arrows is one
/// gesture (one undo step).
fn arrow_input(rl: &RaylibHandle, state: &mut State, view: &View, snap: bool) {
    const ARROWS: [(KeyboardKey, f32, bool); 4] = [
        (KeyboardKey::KEY_UP, 1.0, false),
        (KeyboardKey::KEY_DOWN, -1.0, false),
        (KeyboardKey::KEY_RIGHT, 1.0, true),
        (KeyboardKey::KEY_LEFT, -1.0, true),
    ];
    if state.encoders.dragging().is_some() || state.picker.is_some() {
        return;
    }
    let Some(field) = state.banks.field(view) else {
        return;
    };
    for (key, ticks, fine) in ARROWS {
        // A repeat only carries on a turn: an arrow still held from browsing
        // the samples picker turns nothing once it closes.
        let repeats = state.arrow_turning && rl.is_key_pressed_repeat(key);
        if !(rl.is_key_pressed(key) || repeats) {
            continue;
        }
        if !state.arrow_turning {
            state.arrow_turning = true;
            state.run(Command::Begin);
        }
        state.run(Command::Turn {
            field,
            travel: geometry::wheel_travel(ticks),
            fine,
            snap,
            tick: true,
        });
        state.shown = Some((field, VALUE_SECS));
    }
    let held = ARROWS.iter().any(|(key, _, _)| rl.is_key_down(*key));
    if !held {
        end_arrow_turn(state);
    }
}

/// Ends the arrow-key turn's gesture, if one is under way.
fn end_arrow_turn(state: &mut State) {
    if state.arrow_turning {
        state.arrow_turning = false;
        state.run(Command::End);
    }
}

/// Each encoder's field, centre and radius: the strip's, then the showing
/// bank's.
fn knob_layout(state: &State, view: &View) -> Vec<(Field, Vector2, f32)> {
    let strip = INSTRUMENT
        .iter()
        .enumerate()
        .map(|(i, f)| (*f, strip_knob_center(i), encoder::SMALL_RADIUS));
    let fields = state.banks.bank(view).fields(view);
    let bank = fields
        .iter()
        .enumerate()
        .map(|(i, f)| (*f, knob_center(i), KNOB_RADIUS));
    strip.chain(bank).collect()
}

/// The encoders that take the mouse: none under an open picker, which
/// covers some of them.
fn live_knobs(state: &State, view: &View) -> Vec<(Field, Vector2, f32)> {
    if state.picker.is_some() {
        return Vec::new();
    }
    knob_layout(state, view)
}

/// The opened patch, or the toast saying why it can't play.
fn playable(state: &State) -> Result<InstrumentDoc, String> {
    if !state.can_play {
        return Err("no audio device".into());
    }
    match state.files.opened() {
        Some(Ok(doc)) => Ok(doc.patch().clone()),
        Some(Err(_)) => Err("read-only instrument: see the reason".into()),
        None => Err("select an instrument first".into()),
    }
}

/// Plays the opened instrument at MIDI note `midi` for the piano `key`; a
/// sustained (ADSR) voice is held until the key comes up. The
/// instrument's own `freq` is unchanged.
fn play_key(state: &mut State, key: KeyboardKey, midi: i32) -> Option<String> {
    let doc = match playable(state) {
        Ok(doc) => doc,
        Err(msg) => return Some(msg),
    };
    let id = audition::note_on(&InstrumentDoc {
        freq: pitch::midi_to_hz(midi as f32),
        ..doc.clone()
    });
    if doc.sustains() {
        state.piano_voices.push((key, id));
    }
    None
}

/// Runs the commands the raygui controls produced during [`draw`], and
/// picks up a mouse selection made in the list.
pub(super) fn after_draw(state: &mut State) {
    if let Some(i) = state.picked_voice.take()
        && let Some(&voice) = state.bank_voices.get(i)
    {
        match instrument_doc::pick_voice(voice) {
            Ok(command) => state.pending.push(command),
            Err(reason) => state.toast = Some(reason),
        }
    }
    if let Some(name) = state.picked_word.take() {
        let project = state.files.kind_mut().project.clone();
        match project
            .as_deref()
            .map(|p| instrument_doc::word_file(p, &name))
        {
            Some(Ok(word)) => state.pending.push(Command::AddWord(word)),
            Some(Err(reason)) => state.toast = Some(reason),
            None => state.toast = Some(NO_WORDS_FOLDER.into()),
        }
    }
    for command in std::mem::take(&mut state.pending) {
        // Randomize and Mutate play what they rolled; other edits are silent.
        let audition = matches!(command, Command::Randomize(_) | Command::Mutate(_));
        if state.run(command) && audition {
            state.press_play();
            if state.held_voice.is_some() {
                state.auto_release = Some(AUTO_RELEASE_SECS);
            }
        }
    }
    if let Some(i) = state.new_from.take() {
        state.toast = Some(state.create_instrument(i));
    }
    if std::mem::take(&mut state.dup_clicked) {
        state.press_dup();
    }
    if std::mem::take(&mut state.delete_clicked) {
        state.press_delete();
    }
    if let Some(what) = state.bounce.take() {
        state.press_bounce(what);
    }
    state.sync(0.0);
}

pub(super) fn draw(d: &mut RaylibDrawHandle, font: &Font, state: &mut State) {
    const SMALL: f32 = (crate::font::MONOGRAM_SIZE * 2) as f32;
    let text = |d: &mut RaylibDrawHandle, s: &str, x: f32, y: f32, color: Color| {
        d.draw_text_ex(font, s, Vector2::new(x, y), SMALL, 0.0, color);
    };

    d.gui_panel(Rectangle::new(PANEL_X, PANEL_Y, PANEL_W, PANEL_H), "");
    text(d, "instruments", LIST_X, ROW_Y, theme::TEXT_MUTED);

    let (list_x, list_y) = (LIST_X, LIST_Y);
    let mut active = state.files.picked().map_or(-1, |i| i as i32);
    left_aligned_lists(d, |d| {
        d.gui_list_view_ex(
            Rectangle::new(list_x, list_y, LIST_W, LIST_H),
            state.files.names().iter(),
            &mut state.scroll,
            &mut active,
            &mut state.focus,
        );
    });
    state.files.pick(usize::try_from(active).ok());
    if state.files.names().is_empty() {
        text(
            d,
            "no .lua files found",
            list_x + 10.0,
            list_y + 20.0,
            theme::TEXT_MUTED,
        );
    }

    let x = EDIT_X;
    let y = ROW_Y;
    match state.files.open_name() {
        None if state.files.dir().is_none() => {
            let s = "no project. Run `nekomata tools path/to/project`.";
            // Under the name row, whose buttons the line would reach.
            text(d, s, x, y + 40.0, theme::TEXT_DIM);
        }
        None => text(d, "select an instrument", x, y, theme::TEXT_MUTED),
        Some(name) => {
            match &state.renaming {
                Some(typed) => text(d, &format!("rename to: {typed}_"), x, y, theme::ACCENT),
                None => text(d, name, x, y, theme::TEXT),
            }
            match state.files.opened() {
                None => {}
                Some(Err(read_only)) => {
                    text(
                        d,
                        "read-only: the editor can't change this file.",
                        x,
                        y + 40.0,
                        theme::DANGER,
                    );
                    for (i, line) in lines(&read_only.reason).iter().enumerate() {
                        text(d, line, x, y + 66.0 + 26.0 * i as f32, theme::DANGER);
                    }
                }
                Some(Ok(doc)) => {
                    let doc = doc.clone();
                    draw_editor(d, font, state, &doc);
                }
            }
        }
    }

    // A rename takes the row up to Undo: New and Dup open it, so it often
    // holds a long generated name.
    if state.renaming.is_none() {
        draw_preset(d, state);
        draw_play(d, state);
    }
    draw_file_buttons(d, state);
    draw_factory_presets(d, state);

    let hint = if state.renaming.is_some() {
        "type the new name   enter: rename   esc: cancel"
    } else if state.entry.is_some() {
        "type a value   enter: set   esc: cancel"
    } else if state.picker == Some(Picker::Samples) {
        "up/down or click: hear a sample   space: play again   enter: assign   esc: cancel"
    } else if state.picker == Some(Picker::NewFrom) {
        "click a preset: create a new instrument from it   esc: cancel"
    } else if state.picker == Some(Picker::ReplaceWith) {
        "click a preset: replace the open instrument with it   esc: cancel"
    } else if state.picker.is_some() {
        "click to pick   esc: close"
    } else if state.can_play {
        "tab section  F1-F5 knob  arrows turn  L lock  space play  ^Z undo  PgUp/Dn file  ^D dup  ^R rename"
    } else {
        "tab section  F1-F5 knob  arrows turn  L lock  ^Z undo  PgUp/Dn file  ^D dup  ^R rename  (no audio)"
    };
    text(d, hint, 30.0, HINT_Y, theme::TEXT_MUTED);
    if state.can_play && !state.is_typing() {
        let octave = state.piano.octave();
        let piano_hint = format!(
            "piano: Z-M (C{octave})  Q-U (C{})   [ ]: octave   notes, not freq",
            octave + 1
        );
        text(d, &piano_hint, EDIT_X, PIANO_HINT_Y, theme::TEXT_MUTED);
    }
}

/// The strip, the part row, the source row, the screen, the four encoders,
/// the bank, modulator and detail rows, Undo and Revert, an open text box and
/// an open picker.
fn draw_editor(d: &mut RaylibDrawHandle, font: &Font, state: &mut State, doc: &Document) {
    let view = View::of(doc);
    let at = doc.at();
    let part = doc.patch().part(at.part).clone();
    let bank = state.banks.bank(&view);
    let selected = state.banks.field(&view);
    // An open picker takes the mouse: everything under it is locked.
    if state.picker.is_some() {
        d.gui_lock();
    }
    strip::draw(d, font, doc, selected);
    draw_part_row(d, state, doc);
    if let Some(field) = state.readout() {
        draw_readout(d, font, doc, field);
    }
    draw_source_row(d, state, &part);
    let wave = part.sample.as_deref().map(|stem| match &mut state.samples {
        Some(samples) => samples.waveform(stem, screen::WAVE_COLUMNS),
        None => Err("samples live in a project's sfx/ folder".into()),
    });
    screen::draw(d, font, doc, bank.element(), wave);

    // Four encoders, coloured, unlabelled; a slot the bank leaves empty is
    // drawn blank.
    let fields = bank.fields(&view);
    for slot in 0..4 {
        let c = knob_center(slot);
        match fields.get(slot) {
            Some(&field) => encoder::draw(
                d,
                c,
                KNOB_RADIUS,
                doc.patch().knob_n(at, field),
                field.color(),
                true,
                selected == Some(field),
            ),
            None => encoder::draw(d, c, KNOB_RADIUS, 0.0, theme::BORDER, false, false),
        }
    }

    // The bank row: one button per bank the part has.
    for (i, b) in instrument_banks::banks(&view).into_iter().enumerate() {
        let mut on = b == bank;
        d.gui_toggle(bank_button(i), b.label(), &mut on);
        if on && b != bank {
            state.banks.show(b);
        }
    }

    draw_modulator_row(d, state, &part, at.slot);
    draw_detail_row(d, state, &part, at.slot);

    // Randomize and Mutate, right of the encoders.
    if d.gui_button(randomize_button(), "Randomize") {
        let seed = state.next_seed();
        state.pending.push(Command::Randomize(seed));
    }
    if d.gui_button(mutate_button(), "Mutate") {
        let seed = state.next_seed();
        state.pending.push(Command::Mutate(seed));
    }

    // Undo and Revert, top right beside the instrument's name.
    if !doc.can_undo() {
        d.gui_disable();
    }
    if d.gui_button(undo_button(), "Undo") {
        state.pending.push(Command::Undo);
    }
    d.gui_enable();
    if !doc.is_changed() {
        d.gui_disable();
    }
    if d.gui_button(revert_button(), "Revert to saved") {
        state.pending.push(Command::Revert);
    }
    d.gui_enable();
    d.gui_unlock();

    let knobs = knob_layout(state, &view);
    if let Some(entry) = &mut state.entry {
        let (c, radius) = knobs
            .iter()
            .find(|(field, _, _)| *field == entry.key)
            .map_or((knob_center(0), KNOB_RADIUS), |&(_, c, radius)| (c, radius));
        let bounds = Rectangle::new(c.x - 44.0, c.y + radius + 4.0, 88.0, 30.0);
        match entry.draw(d, bounds) {
            None => {}
            Some(Entry::Cancel) => state.entry = None,
            Some(Entry::Commit(typed)) => {
                let field = entry.key;
                state.entry = None;
                match field.parse(&typed) {
                    Some(v) => state.pending.push(Command::Set(field, v)),
                    None => {
                        state.toast =
                            Some(format!("`{}` isn't a {} value", typed.trim(), field.key()))
                    }
                }
            }
        }
    }

    // The factory preset picker opens with or without an open instrument:
    // draw_factory_presets draws it.
    if let Some(picker) = state.picker.filter(|p| !p.lists_factory_presets()) {
        let stems = state
            .samples
            .as_ref()
            .map_or_else(Vec::new, ProjectSamples::stems);
        let entries = picker_entries(
            picker,
            &part,
            &state.bank_voices,
            &state.project_words,
            &stems,
            state.highlight.as_deref(),
        );
        draw_picker(d, state, entries);
        if state.picker == Some(Picker::Samples) {
            draw_assign(d, state);
        }
    }
}

/// The part tabs, and add, copy, paste and remove a part.
fn draw_part_row(d: &mut RaylibDrawHandle, state: &mut State, doc: &Document) {
    let count = doc.patch().part_count();
    let tabs = if count == 2 {
        "PART 1;PART 2"
    } else {
        "PART 1"
    };
    let mut active = doc.at().part as i32;
    d.gui_toggle_group(part_tabs(), tabs, &mut active);
    if active as usize != doc.at().part {
        state.pending.push(Command::SelectPart(active as usize));
    }
    if count == 1 && d.gui_button(add_part(), "+") {
        state.pending.push(Command::AddPart);
    }
    if d.gui_button(copy_part(), "Copy") {
        state.press_copy();
    }
    enabled(d, state.copied.is_some(), |d| {
        if d.gui_button(paste_part(), "Paste") {
            state.press_paste();
        }
    });
    enabled(d, count == 2, |d| {
        if d.gui_button(remove_part(), "-") {
            state.pending.push(Command::RemovePart);
        }
    });
}

/// The name and value of `field`, whose encoder is turned or hovered, in the
/// middle of the part row's [`readout`]. A chord or a word reads as its
/// name alone.
fn draw_readout(d: &mut RaylibDrawHandle, font: &Font, doc: &Document, field: Field) {
    const LARGE: f32 = (crate::font::MONOGRAM_SIZE * 2) as f32;
    let at = doc.at();
    let choice = (field == Field::Harmonics)
        .then(|| doc.patch().part(at.part).harmonics_choice())
        .flatten();
    let s = choice.unwrap_or_else(|| {
        let value = field.format(doc.patch().get_at(at, field));
        format!("{}  {value}", field.label())
    });
    let r = readout();
    let width = font.measure_text(&s, LARGE, 0.0).x;
    let x = (r.x + (r.width - width) / 2.0).max(r.x).round();
    let y = r.y + ((r.height - LARGE) / 2.0).round();
    d.draw_text_ex(font, &s, Vector2::new(x, y), LARGE, 0.0, field.color());
}

/// The model button, and for a 6-op FM part the DX7 voice button, for a
/// speech part its words, for a sample part its play mode.
fn draw_source_row(d: &mut RaylibDrawHandle, state: &mut State, part: &PartDoc) {
    let source = match &part.sample {
        Some(stem) => format!("SAMPLE {stem} ..."),
        None => format!("{} ...", part.model.lua_name()),
    };
    if d.gui_button(source_button(), &source) {
        state.open_picker(Picker::Source);
    }
    // A sample part plays no model: no words or DX7 voice, but its play
    // mode where they go.
    if part.sample.is_some() {
        let modes = PlayMode::LUA_CONSTS;
        let mut active = modes
            .iter()
            .position(|(_, _, m)| *m == part.play_mode)
            .unwrap_or(0) as i32;
        let before = active;
        let labels: Vec<String> = modes
            .iter()
            .map(|(name, _, _)| name.replace('_', " "))
            .collect();
        d.gui_combo_box(play_mode_combo(), &labels.join(";"), &mut active);
        if active != before
            && let Some(&(_, _, mode)) = modes.get(active as usize)
        {
            state.pending.push(Command::SetPlayMode(mode));
        }
        return;
    }
    if part.model == Model::Speech {
        let label = match part.words.as_ref().map_or(0, Vec::len) {
            0 => "WORDS: vowels ...".to_string(),
            n => format!("WORDS: {n} ..."),
        };
        if d.gui_button(dx7_button(), &label) {
            state.project_words =
                instrument_doc::project_words(state.files.kind_mut().project.as_deref());
            state.open_picker(Picker::Words);
        }
    }
    if part.model == Model::SixOp {
        let name = dx7::voice(part.dx7).name();
        if d.gui_button(dx7_button(), &format!("DX7 {name} ...")) {
            state.open_picker(Picker::Dx7);
        }
    }
}

/// The modulator slots, add and remove, and the selected modulator's kind:
/// for the level envelope, only its shape.
fn draw_modulator_row(d: &mut RaylibDrawHandle, state: &mut State, part: &PartDoc, slot: usize) {
    let Some(mods) = part.mods else {
        return;
    };
    let count = mods.count();
    for i in 0..crate::modulator::MOD_SLOTS {
        enabled(d, i < count, |d| {
            let mut on = i == slot && i < count;
            d.gui_toggle(mod_slot(i), &(i + 1).to_string(), &mut on);
            if on && i != slot {
                state.pending.push(Command::SelectMod(i));
            }
        });
    }
    let room = count < crate::modulator::MOD_SLOTS;
    enabled(d, room, |d| {
        if d.gui_button(add_envelope(), "+ENV") {
            state
                .pending
                .push(Command::AddMod(ModChoice::Envelope(ModShape::Ahd)));
        }
        if d.gui_button(add_lfo(), "+LFO") {
            state.pending.push(Command::AddMod(ModChoice::Lfo));
        }
    });
    enabled(d, slot != LEVEL_SLOT, |d| {
        if d.gui_button(remove_mod(), "-") {
            state.pending.push(Command::RemoveMod);
        }
    });
    if let Some(m) = part.modulator(slot) {
        let choices = if slot == LEVEL_SLOT {
            "AHD;ADSR;DRUM"
        } else {
            "AHD;ADSR;DRUM;LFO"
        };
        let mut active = ModChoice::ALL
            .iter()
            .position(|c| *c == ModChoice::of(m))
            .unwrap_or(0) as i32;
        let before = active;
        d.gui_toggle_group(kind_group(), choices, &mut active);
        if active != before
            && let Some(&choice) = ModChoice::ALL.get(active as usize)
        {
            state.pending.push(Command::SetModKind(choice));
        }
    }
}

/// The filter type, the gate and pin toggles, then the selected
/// modulator's destination, LFO shape and sync.
fn draw_detail_row(d: &mut RaylibDrawHandle, state: &mut State, part: &PartDoc, slot: usize) {
    let mut active = filter_index(part.filter);
    let before = active;
    d.gui_combo_box(filter_combo(), &filter_labels(), &mut active);
    if active != before {
        state.pending.push(Command::SetFilter(filter_at(active)));
    }
    let mut gate = part.low_pass_gate;
    d.gui_toggle(gate_toggle(), "GATE", &mut gate);
    if gate != part.low_pass_gate {
        state.pending.push(Command::SetLowPassGate(gate));
    }
    let mut pin = part.pin.is_some();
    d.gui_toggle(pin_toggle(), "PIN", &mut pin);
    if pin != part.pin.is_some() {
        state.pending.push(Command::SetPinned(pin));
    }

    let Some(m) = part.modulator(slot) else {
        return;
    };
    let dests = part.mod_dests();
    let mut active = dests.iter().position(|d| *d == m.dest).unwrap_or(0) as i32;
    let before = active;
    let labels: Vec<&str> = dests
        .iter()
        .filter_map(|d| {
            ModDest::LUA_CONSTS
                .iter()
                .find(|(_, _, c)| c == d)
                .map(|(name, _, _)| *name)
        })
        .collect();
    enabled(d, slot != LEVEL_SLOT, |d| {
        d.gui_combo_box(dest_combo(), &labels.join(";"), &mut active);
    });
    if active != before
        && let Some(&dest) = dests.get(active as usize)
    {
        state.pending.push(Command::SetModDest(dest));
    }
    let ModKind::Lfo { shape, rate } = m.kind else {
        return;
    };
    let shapes = LfoShape::LUA_CONSTS;
    let mut active = shapes.iter().position(|(_, _, s)| *s == shape).unwrap_or(0) as i32;
    let before = active;
    let labels: Vec<&str> = shapes
        .iter()
        .map(|(name, _, _)| name.trim_start_matches("LFO_"))
        .collect();
    d.gui_combo_box(lfo_shape_combo(), &labels.join(";"), &mut active);
    if active != before
        && let Some(&(_, _, shape)) = shapes.get(active as usize)
    {
        state.pending.push(Command::SetLfoShape(shape));
    }
    let mut active = sync_index(rate);
    let before = active;
    d.gui_combo_box(sync_combo(), &sync_labels(), &mut active);
    if active != before {
        state.pending.push(Command::SetLfoRate(sync_at(active)));
    }
}

/// Runs `draw` with the raygui controls disabled unless `on`.
fn enabled(d: &mut RaylibDrawHandle, on: bool, draw: impl FnOnce(&mut RaylibDrawHandle)) {
    if !on {
        d.gui_disable();
    }
    draw(d);
    d.gui_enable();
}

/// The filter combo box's labels: OFF, then each filter type.
fn filter_labels() -> String {
    let mut labels = vec!["OFF"];
    labels.extend(FilterType::LUA_CONSTS.iter().map(|(name, _)| *name));
    labels.join(";")
}

fn filter_index(filter: Option<FilterType>) -> i32 {
    filter.map_or(0, |f| f as i32 + 1)
}

fn filter_at(index: i32) -> Option<FilterType> {
    FilterType::from_i32(index - 1)
}

/// The sync combo box's labels: HZ, then each beat division.
fn sync_labels() -> String {
    let mut labels = vec!["HZ"];
    labels.extend(
        LFO_SYNC_CONSTS
            .iter()
            .map(|(name, _, _)| name.trim_start_matches("SYNC_")),
    );
    labels.join(";")
}

fn sync_index(rate: LfoRate) -> i32 {
    match rate {
        LfoRate::Hz(_) => 0,
        LfoRate::Beats(beats) => LFO_SYNC_CONSTS
            .iter()
            .position(|(_, _, b)| *b == beats)
            .map_or(0, |i| i as i32 + 1),
    }
}

/// The rate the sync combo box's entry `index` sets; HZ starts at the
/// reader's default rate.
fn sync_at(index: i32) -> LfoRate {
    usize::try_from(index - 1)
        .ok()
        .and_then(|i| LFO_SYNC_CONSTS.get(i))
        .map_or(LfoRate::Hz(DEFAULT_LFO_HZ), |(_, _, beats)| {
            LfoRate::Beats(*beats)
        })
}

/// A picker's entries for `part`: their labels, what picking each does,
/// and which one the part has now. `stems` are the project's samples, the
/// one marked being `highlight`, not the part's.
fn picker_entries(
    picker: Picker,
    part: &PartDoc,
    bank: &[dx7::Dx7Voice],
    project_words: &[String],
    stems: &[String],
    highlight: Option<&str>,
) -> (Vec<(String, Pick)>, Option<usize>) {
    match picker {
        Picker::Words => {
            let mut entries: Vec<(String, Pick)> = part
                .words
                .iter()
                .flatten()
                .enumerate()
                .map(|(i, w)| {
                    let label = format!("remove {}", w.label());
                    (label, Pick::Run(Command::RemoveWord(i)))
                })
                .collect();
            entries.extend(
                project_words
                    .iter()
                    .map(|name| (format!("add {name}"), Pick::AddWord(name.clone()))),
            );
            entries.push(("FACTORY WORDS".into(), Pick::Heading));
            entries.extend(
                factory_words::WORDS
                    .iter()
                    .filter(|(name, _)| !project_words.iter().any(|own| own == name))
                    .map(|&(name, _)| (format!("  add {name}"), Pick::FactoryWord(name))),
            );
            (entries, None)
        }
        Picker::Source => {
            let mut entries: Vec<(String, Pick)> = Model::ALL
                .iter()
                .map(|&m| (m.lua_name().to_string(), Pick::Run(Command::SetModel(m))))
                .collect();
            entries.push(("SAMPLE ...".into(), Pick::Samples));
            let current = match part.sample {
                Some(_) => Some(entries.len() - 1),
                None => Model::ALL.iter().position(|m| *m == part.model),
            };
            (entries, current)
        }
        Picker::Samples if stems.is_empty() => {
            (vec![("no .wav files in sfx/".into(), Pick::Heading)], None)
        }
        Picker::Samples => {
            let entries = stems
                .iter()
                .map(|stem| (stem.clone(), Pick::Sample(stem.clone())))
                .collect();
            let current = highlight.and_then(|h| stems.iter().position(|stem| stem == h));
            (entries, current)
        }
        Picker::NewFrom | Picker::ReplaceWith => {
            (factory_preset_entries(factory_presets::library()), None)
        }
        Picker::Dx7 => {
            let mut entries: Vec<(String, Pick)> = dx7::SHIPPED
                .iter()
                .filter_map(|(name, _)| {
                    let id = dx7::shipped_id(name)?;
                    Some((name.to_string(), Pick::Run(Command::SetDx7(id))))
                })
                .collect();
            let current = entries
                .iter()
                .position(|(_, pick)| *pick == Pick::Run(Command::SetDx7(part.dx7)));
            entries.extend(
                bank.iter()
                    .enumerate()
                    .map(|(i, v)| (format!("{:2} {}", i + 1, v.name()), Pick::BankVoice(i))),
            );
            (entries, current)
        }
    }
}

/// The factory preset picker's entries for `library`: each category's
/// label in capitals, then its factory presets, indented, in `library`'s
/// order (grouped by category).
fn factory_preset_entries(library: &[FactoryPreset]) -> Vec<(String, Pick)> {
    let mut entries = Vec::new();
    let mut heading = None;
    for (i, preset) in library.iter().enumerate() {
        let label = preset.category.map_or("other", |c| c.label);
        if heading != Some(label) {
            heading = Some(label);
            entries.push((label.to_uppercase(), Pick::Heading));
        }
        entries.push((format!("  {}", preset.name), Pick::FactoryPreset(i)));
    }
    entries
}

/// Which of the factory preset picker's `entries` is factory preset
/// `picked`, the one the picker marks.
fn factory_preset_current(entries: &[(String, Pick)], picked: usize) -> Option<usize> {
    entries
        .iter()
        .position(|(_, pick)| *pick == Pick::FactoryPreset(picked))
}

/// An open picker over the screen, listing `entries` ([`picker_entries`])
/// with the current one marked: a click on an entry picks it and closes
/// the picker, except that a sample is only highlighted and played.
fn draw_picker(
    d: &mut RaylibDrawHandle,
    state: &mut State,
    (entries, current): (Vec<(String, Pick)>, Option<usize>),
) {
    let r = layout::picker();
    d.draw_rectangle_rec(r, theme::SURFACE);
    let mut active = current.map_or(-1, |i| i as i32);
    let before = active;
    let mut focus = -1;
    d.gui_list_view_ex(
        r,
        entries.iter().map(|(label, _)| label.as_str()),
        &mut state.picker_scroll,
        &mut active,
        &mut focus,
    );
    if active == before {
        return;
    }
    // A click on the current entry unselects it in raygui: it still picks.
    let picked = if active < 0 { before } else { active };
    match usize::try_from(picked).ok().and_then(|i| entries.get(i)) {
        Some((_, Pick::Run(command))) => state.pending.push(command.clone()),
        // The source picker gives way to the samples picker.
        Some((_, Pick::Samples)) => {
            state.open_picker(Picker::Samples);
            return;
        }
        // Browsing: the picker stays open until Assign or Escape.
        Some((_, Pick::Sample(stem))) => {
            state.browse_to(stem.clone());
            return;
        }
        Some((_, Pick::BankVoice(i))) => state.picked_voice = Some(*i),
        Some((_, Pick::AddWord(name))) => state.picked_word = Some(name.clone()),
        Some((_, Pick::FactoryPreset(i))) => {
            state.pick_factory_preset(*i);
        }
        Some((_, Pick::FactoryWord(name))) => state.pick_factory_word(name),
        // A label stays open: pick an entry under it.
        Some((_, Pick::Heading)) => return,
        None => {}
    }
    state.close_picker();
}

/// Assign, beside the samples picker's list: gives the part the
/// highlighted sample. Disabled with none.
fn draw_assign(d: &mut RaylibDrawHandle, state: &mut State) {
    enabled(d, state.highlight.is_some(), |d| {
        if d.gui_button(assign_button(), "Assign") {
            state.assign_highlight();
        }
    });
}

/// Preset, left of Play: drawn whatever is open, so a click says why
/// there is nothing to replace.
fn draw_preset(d: &mut RaylibDrawHandle, state: &mut State) {
    if state.picker.is_some() {
        d.gui_lock();
    }
    if d.gui_button(preset_button(), "Preset ...") {
        state.press_preset();
    }
    d.gui_unlock();
}

/// Play, left of Undo: drawn for its look only, as [`play_input`]
/// reads its press. Disabled when the instrument can't play. Preset and
/// Play are hidden during a rename and locked under a picker.
fn draw_play(d: &mut RaylibDrawHandle, state: &State) {
    if state.picker.is_some() {
        d.gui_lock();
    }
    enabled(d, playable(state).is_ok(), |d| {
        d.gui_button(play_button(), "Play");
    });
    d.gui_unlock();
}

/// The file buttons under the file list: New, Dup and Delete, then Bounce
/// (the open instrument), Bounce all and WET. New works with nothing open.
/// Dup and Delete need an open file, which can be read-only: it can be
/// deleted, and a click on Dup says why it can't be copied. Delete reads
/// "Delete?" while it waits for the second click. All are locked under a
/// picker and during a rename.
fn draw_file_buttons(d: &mut RaylibDrawHandle, state: &mut State) {
    if state.picker.is_some() || state.renaming.is_some() {
        d.gui_lock();
    }
    let open = state.files.open_name().is_some();
    let has_project = state.files.dir().is_some();
    if d.gui_button(new_button(), "New ...") {
        state.press_new();
    }
    enabled(d, open, |d| {
        if d.gui_button(dup_button(), "Dup") {
            state.dup_clicked = true;
        }
        let label = if state.delete.is_armed() {
            "Delete?"
        } else {
            "Delete"
        };
        if d.gui_button(delete_button(), label) {
            state.delete_clicked = true;
        }
    });
    enabled(d, has_project && open, |d| {
        if d.gui_button(bounce_button(), "Bounce") {
            state.bounce = Some(BounceWhat::Open);
        }
    });
    enabled(d, has_project && !state.files.names().is_empty(), |d| {
        if d.gui_button(bounce_all_button(), "Bounce all") {
            state.bounce = Some(BounceWhat::All);
        }
    });
    d.gui_toggle(wet_toggle(), "WET", &mut state.wet);
    d.gui_unlock();
}

/// The factory preset picker when New or Preset opened it, the last picked
/// one marked. Drawn with or without an open instrument: New works on an
/// empty `instruments/` folder. Its text sits left, so the presets indent
/// under their category labels.
fn draw_factory_presets(d: &mut RaylibDrawHandle, state: &mut State) {
    if !state.picker.is_some_and(Picker::lists_factory_presets) {
        return;
    }
    let entries = factory_preset_entries(factory_presets::library());
    let current = state
        .last_preset
        .and_then(|i| factory_preset_current(&entries, i));
    left_aligned_lists(d, |d| draw_picker(d, state, (entries, current)));
}

/// Runs `draw` with the text of raygui's lists at their left edge.
fn left_aligned_lists(d: &mut RaylibDrawHandle, draw: impl FnOnce(&mut RaylibDrawHandle)) {
    let align = GuiControlProperty::TEXT_ALIGNMENT;
    let before = d.gui_get_style(GuiControl::LISTVIEW, align);
    d.gui_set_style(
        GuiControl::LISTVIEW,
        align,
        GuiTextAlignment::TEXT_ALIGN_LEFT as i32,
    );
    draw(d);
    d.gui_set_style(GuiControl::LISTVIEW, align, before);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_engine::{Event, engine, lock_engine_for_test};

    /// A project with instruments `bass` and `lead`, `bass` open, and
    /// `songs/verse.lua` linking `lead`.
    fn project() -> (tempfile::TempDir, State) {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        std::fs::create_dir_all(p.join("instruments")).unwrap();
        std::fs::create_dir_all(p.join("songs")).unwrap();
        for name in ["bass", "lead"] {
            std::fs::write(
                p.join(format!("instruments/{name}.lua")),
                "return { volume = 0.5 }",
            )
            .unwrap();
        }
        std::fs::write(
            p.join("songs/verse.lua"),
            "return { instruments = { l = require(\"instruments.lead\") } }\n",
        )
        .unwrap();
        let mut state = State::new(Some(p), false);
        state.select("bass");
        (dir, state)
    }

    /// A project with an audio device and instruments `pad` (ADSR, held)
    /// and `blip` (AHD, a one-shot), `pad` open, both quick to fall silent.
    /// Holds the engine's test lock and starts with no audition voice
    /// sounding.
    fn playable_project() -> (tempfile::TempDir, State, std::sync::MutexGuard<'static, ()>) {
        let guard = lock_engine_for_test();
        stop_auditions();
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        std::fs::create_dir_all(p.join("instruments")).unwrap();
        std::fs::write(
            p.join("instruments/pad.lua"),
            "return { shape = synth.ADSR, sustain = 0.8, release = 1 }",
        )
        .unwrap();
        std::fs::write(p.join("instruments/blip.lua"), "return { decay = 50 }").unwrap();
        let mut state = State::new(Some(p), true);
        state.select("pad");
        (dir, state, guard)
    }

    fn stop_auditions() {
        engine().post(Event::StopOwner {
            owner: audition::AUDITION_OWNER,
        });
        // A stopped voice releases before it leaves the mix: 200 renders
        // are 133 ms, past the test instruments' tails.
        for _ in 0..200 {
            let _ = engine().active_owners();
        }
        assert!(!engine().active_owners().contains(&audition::AUDITION_OWNER));
    }

    /// Lets the mixer run past the fade of a voice stopped dead.
    fn run_mixer() {
        for _ in 0..20 {
            let _ = engine().active_owners();
        }
    }

    /// Whether an audition voice is sounding, after letting the mixer run.
    fn auditioning() -> bool {
        run_mixer();
        engine().active_owners().contains(&audition::AUDITION_OWNER)
    }

    #[test]
    fn play_holds_a_sustained_instrument_until_it_is_released() {
        let (_dir, mut state, _guard) = playable_project();
        state.press_play();
        assert!(auditioning(), "Play sounds the open instrument");
        assert!(state.toast.is_none());

        state.release_play();
        assert_eq!(state.held_voice, None, "the held voice is released");
        assert!(!auditioning(), "and falls silent");
    }

    #[test]
    fn play_lets_a_one_shot_run_out_by_itself() {
        let (_dir, mut state, _guard) = playable_project();
        state.select("blip");
        state.press_play();
        assert!(auditioning(), "Play sounds the open instrument");
        assert_eq!(state.held_voice, None, "a one-shot holds nothing");
        state.release_play();
        stop_auditions();
    }

    #[test]
    fn play_again_while_one_is_held_releases_the_first() {
        let (_dir, mut state, _guard) = playable_project();
        state.press_play();
        let first = state.held_voice;
        state.press_play();
        assert!(first.is_some() && state.held_voice != first);
        state.release_play();
        assert!(!auditioning(), "the first voice was released too");
    }

    #[test]
    fn leaving_the_tab_mid_arrow_turn_ends_the_gesture_and_saves_it() {
        let (dir, mut state) = project();
        let file = dir.path().join("instruments/bass.lua");
        let before = std::fs::read_to_string(&file).unwrap();
        state.arrow_turning = true;
        state.run(Command::Begin);
        state.run(Command::Turn {
            field: Field::Volume,
            travel: geometry::wheel_travel(1.0),
            fine: false,
            snap: false,
            tick: true,
        });
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);

        leave(&mut state);
        assert!(!state.arrow_turning);
        assert_ne!(std::fs::read_to_string(&file).unwrap(), before);
    }

    #[test]
    fn leaving_the_tab_releases_every_voice_it_holds() {
        let (_dir, mut state, _guard) = playable_project();
        state.play_by_mouse = true;
        state.press_play();
        state.auto_release = Some(AUTO_RELEASE_SECS);
        assert_eq!(play_key(&mut state, KeyboardKey::KEY_Z, 60), None);
        assert!(state.held_voice.is_some() && !state.piano_voices.is_empty());
        assert!(auditioning(), "Play and the piano key sound");

        leave(&mut state);
        assert_eq!(state.held_voice, None, "Play holds nothing on return");
        assert!(state.piano_voices.is_empty(), "nor do the piano keys");
        assert!(!state.play_by_mouse);
        assert_eq!(state.auto_release, None);
        assert!(!auditioning(), "both voices were released");
    }

    #[test]
    fn play_without_an_audio_device_says_so_and_sounds_nothing() {
        let (_dir, mut state) = project();
        state.press_play();
        assert_eq!(state.toast.take().as_deref(), Some("no audio device"));
        assert_eq!(state.held_voice, None);
    }

    #[test]
    fn play_on_a_read_only_instrument_says_why_and_sounds_nothing() {
        let (dir, mut state, _guard) = playable_project();
        std::fs::write(
            dir.path().join("instruments/odd.lua"),
            "local x = 1\nreturn { freq = x }",
        )
        .unwrap();
        state.select("odd");
        state.press_play();
        assert_eq!(
            state.toast.take().as_deref(),
            Some("read-only instrument: see the reason")
        );
        assert!(!auditioning());
    }

    #[test]
    fn play_with_no_instrument_open_asks_for_one() {
        let (dir, mut state, _guard) = playable_project();
        std::fs::remove_file(dir.path().join("instruments/pad.lua")).unwrap();
        std::fs::remove_file(dir.path().join("instruments/blip.lua")).unwrap();
        state.select("pad");
        state.press_play();
        assert_eq!(
            state.toast.take().as_deref(),
            Some("select an instrument first")
        );
        assert!(!auditioning());
    }

    /// The mouse resting at `at`, over the encoders as the tab lays them
    /// out.
    fn hover(state: &mut State, at: Vector2) {
        let view = View::of(state.doc().unwrap());
        let input = encoder::Input {
            mouse: at,
            ..Default::default()
        };
        let knobs = live_knobs(state, &view);
        state.encoders.step_sized(&input, &knobs);
    }

    const OFF: Vector2 = Vector2 { x: 0.0, y: 0.0 };

    #[test]
    fn hovering_an_encoder_names_its_field_until_the_mouse_leaves() {
        let (_dir, mut state) = project();
        hover(&mut state, strip_knob_center(4));
        assert_eq!(state.readout(), Some(Field::DelaySend));
        hover(&mut state, knob_center(1));
        assert_eq!(state.readout(), Some(Field::Timbre));
        hover(&mut state, OFF);
        assert_eq!(state.readout(), None);
    }

    #[test]
    fn hovering_an_empty_slot_names_nothing() {
        let (_dir, mut state) = project();
        // OSC has three encoders.
        hover(&mut state, knob_center(3));
        assert_eq!(state.readout(), None);
    }

    #[test]
    fn a_turned_field_wins_over_the_hovered_one() {
        let (_dir, mut state) = project();
        state.shown = Some((Field::Freq, VALUE_SECS));
        hover(&mut state, strip_knob_center(1));
        assert_eq!(state.readout(), Some(Field::Freq));
    }

    #[test]
    fn an_open_picker_takes_the_mouse_from_the_encoders_under_it() {
        let (_dir, mut state) = project();
        hover(&mut state, knob_center(0));
        state.picker = Some(Picker::Source);
        assert_eq!(state.readout(), None, "the readout goes at once");
        hover(&mut state, knob_center(0));
        assert_eq!(state.encoders.hovered(), None);
    }

    fn exists(dir: &tempfile::TempDir, name: &str) -> bool {
        dir.path().join(format!("instruments/{name}.lua")).exists()
    }

    #[test]
    fn deleting_an_instrument_takes_a_second_click_and_opens_the_next() {
        let (dir, mut state) = project();
        state.press_delete();
        assert!(exists(&dir, "bass"), "the first click only asks");
        assert!(state.toast.take().is_some_and(|t| t.contains("again")));

        state.press_delete();
        assert!(!exists(&dir, "bass"));
        assert_eq!(
            state.toast.take().as_deref(),
            Some("deleted instruments/bass.lua")
        );
        assert_eq!(state.files.open_name(), Some("lead"));
    }

    #[test]
    fn an_instrument_a_song_links_is_refused_at_the_first_click() {
        let (dir, mut state) = project();
        state.select("lead");
        state.press_delete();
        assert_eq!(
            state.toast.take().as_deref(),
            Some("can't delete instruments/lead.lua: linked by song verse")
        );
        assert!(!state.delete.is_armed(), "nothing to confirm");
        state.press_delete();
        assert!(exists(&dir, "lead"));
    }

    #[test]
    fn opening_another_instrument_disarms_delete() {
        let (dir, mut state) = project();
        std::fs::write(dir.path().join("songs/verse.lua"), "return {}").unwrap();
        state.press_delete();
        state.select("lead");
        state.press_delete();
        assert!(exists(&dir, "lead"), "the armed click was for bass");
        assert!(exists(&dir, "bass"));
    }

    fn instrument(dir: &tempfile::TempDir, name: &str) -> InstrumentDoc {
        let path = dir.path().join(format!("instruments/{name}.lua"));
        instrument_doc::open_in(&std::fs::read_to_string(path).unwrap(), None).unwrap()
    }

    fn set_volume(state: &mut State, volume: f32) {
        state.run(Command::Begin);
        state.run(Command::Set(Field::Volume, volume));
        state.run(Command::End);
    }

    #[test]
    fn dup_copies_the_open_instrument_opens_it_and_starts_renaming_it() {
        let (dir, mut state) = project();
        set_volume(&mut state, 0.25);
        state.press_dup();
        assert_eq!(
            state.toast.take().as_deref(),
            Some("new instrument bass_copy")
        );
        assert_eq!(instrument(&dir, "bass_copy"), instrument(&dir, "bass"));
        assert_eq!(instrument(&dir, "bass_copy").volume, 0.25);
        assert_eq!(state.files.open_name(), Some("bass_copy"));
        assert!(!state.doc().unwrap().can_undo(), "a fresh undo history");
        assert_eq!(state.renaming.as_deref(), Some("bass_copy"));
    }

    #[test]
    fn dup_again_counts_up_and_so_does_a_dup_of_the_copy() {
        let (dir, mut state) = project();
        state.press_dup();
        state.select("bass");
        state.press_dup();
        assert_eq!(state.files.open_name(), Some("bass_copy_2"));
        state.press_dup();
        assert_eq!(state.files.open_name(), Some("bass_copy_3"));
        assert!(exists(&dir, "bass_copy") && exists(&dir, "bass_copy_2"));
    }

    #[test]
    fn a_name_taken_in_another_letter_case_counts_as_taken() {
        let (dir, mut state) = project();
        std::fs::write(
            dir.path().join("instruments/Bass_Copy.lua"),
            "return { volume = 1 }",
        )
        .unwrap();
        state.press_dup();
        assert_eq!(state.files.open_name(), Some("bass_copy_2"));
        assert_eq!(instrument(&dir, "Bass_Copy").volume, 1.0, "not overwritten");
    }

    #[test]
    fn editing_the_copy_leaves_the_original_alone_and_back() {
        let (dir, mut state) = project();
        state.press_dup();
        state.renaming = None;
        set_volume(&mut state, 0.75);
        assert_eq!(instrument(&dir, "bass").volume, 0.5);
        state.select("bass");
        set_volume(&mut state, 0.125);
        assert_eq!(instrument(&dir, "bass_copy").volume, 0.75);
    }

    #[test]
    fn dup_in_the_middle_of_a_drag_copies_what_is_playing() {
        let (dir, mut state) = project();
        state.run(Command::Begin);
        state.run(Command::Set(Field::Volume, 0.25));
        state.press_dup();
        assert_eq!(instrument(&dir, "bass_copy").volume, 0.25);
        assert_eq!(
            instrument(&dir, "bass").volume,
            0.25,
            "the drag ends and is saved to the original"
        );
    }

    #[test]
    fn dup_on_a_read_only_instrument_is_refused() {
        let (dir, mut state) = project();
        std::fs::write(
            dir.path().join("instruments/odd.lua"),
            "local x = 1\nreturn { freq = x }",
        )
        .unwrap();
        state.select("odd");
        state.press_dup();
        assert_eq!(
            state.toast.take().as_deref(),
            Some("read-only instrument: it doesn't load, so Dup can't copy it")
        );
        assert!(!exists(&dir, "odd_copy"));
        assert_eq!(state.renaming, None);
    }

    #[test]
    fn a_dup_click_on_a_read_only_instrument_says_why_it_cant_copy() {
        let (dir, mut state) = project();
        std::fs::write(dir.path().join("instruments/odd.lua"), "return {").unwrap();
        state.select("odd");
        state.dup_clicked = true;
        after_draw(&mut state);
        assert_eq!(
            state.toast.take().as_deref(),
            Some("read-only instrument: it doesn't load, so Dup can't copy it")
        );
    }

    #[test]
    fn dup_with_nothing_open_asks_for_an_instrument() {
        let (dir, mut state) = project();
        std::fs::remove_file(dir.path().join("instruments/bass.lua")).unwrap();
        std::fs::remove_file(dir.path().join("instruments/lead.lua")).unwrap();
        state.select("bass");
        state.press_dup();
        assert_eq!(
            state.toast.take().as_deref(),
            Some("select an instrument first")
        );
    }

    #[test]
    fn dup_outside_a_project_says_there_is_nowhere_to_save() {
        let mut state = State::new(None, false);
        state.press_dup();
        assert_eq!(
            state.toast.take().as_deref(),
            Some("no project: nowhere to save an instrument")
        );
    }

    fn preset_index(name: &str) -> usize {
        factory_presets::library()
            .iter()
            .position(|p| p.name == name)
            .unwrap()
    }

    /// Clicks preset `name` in the open picker, as [`draw_picker`] does,
    /// and returns the toast.
    fn pick_preset(state: &mut State, name: &str) -> Option<String> {
        state.pick_factory_preset(preset_index(name));
        state.close_picker();
        after_draw(state);
        state.toast.take()
    }

    fn file_text(dir: &tempfile::TempDir, name: &str) -> String {
        std::fs::read_to_string(dir.path().join(format!("instruments/{name}.lua"))).unwrap()
    }

    fn instrument_count(dir: &tempfile::TempDir) -> usize {
        std::fs::read_dir(dir.path().join("instruments"))
            .unwrap()
            .count()
    }

    /// Opens `odd`, a file that isn't plain instrument data.
    fn open_read_only(dir: &tempfile::TempDir, state: &mut State) {
        std::fs::write(
            dir.path().join("instruments/odd.lua"),
            "local x = 1\nreturn { freq = x }",
        )
        .unwrap();
        state.select("odd");
    }

    #[test]
    fn new_creates_the_picked_preset_opens_it_and_starts_renaming_it() {
        let (dir, mut state) = project();
        let bass = file_text(&dir, "bass");
        state.press_new();
        assert_eq!(state.picker, Some(Picker::NewFrom));
        assert_eq!(
            pick_preset(&mut state, "fx_coin").as_deref(),
            Some("new instrument fx_coin_1")
        );
        let coin = factory_presets::library()[preset_index("fx_coin")];
        assert_eq!(file_text(&dir, "fx_coin_1"), coin.text);
        assert_eq!(state.files.open_name(), Some("fx_coin_1"));
        assert_eq!(state.renaming.as_deref(), Some("fx_coin_1"));
        assert_eq!(state.picker, None);
        assert_eq!(file_text(&dir, "bass"), bass, "the open one is untouched");

        state.escape_rename();
        state.press_new();
        pick_preset(&mut state, "fx_coin");
        assert_eq!(state.files.open_name(), Some("fx_coin_2"));
    }

    #[test]
    fn closing_the_new_list_without_picking_creates_nothing() {
        let (dir, mut state) = project();
        state.press_new();
        state.close_picker();
        after_draw(&mut state);
        assert_eq!(instrument_count(&dir), 2);
        assert_eq!(state.files.open_name(), Some("bass"));
        assert_eq!(state.renaming, None);
    }

    #[test]
    fn new_works_with_no_instrument_open() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = State::new(Some(dir.path()), false);
        state.sync(0.0);
        assert_eq!(state.files.open_name(), None);
        state.press_new();
        pick_preset(&mut state, "fx_coin");
        assert_eq!(state.files.open_name(), Some("fx_coin_1"));
    }

    #[test]
    fn new_works_with_a_read_only_instrument_open() {
        let (dir, mut state) = project();
        open_read_only(&dir, &mut state);
        let odd = file_text(&dir, "odd");
        state.press_new();
        pick_preset(&mut state, "fx_coin");
        assert_eq!(state.files.open_name(), Some("fx_coin_1"));
        assert_eq!(file_text(&dir, "odd"), odd);
    }

    #[test]
    fn new_outside_a_project_says_so_and_opens_no_list() {
        let mut state = State::new(None, false);
        state.press_new();
        assert_eq!(state.picker, None);
        assert_eq!(
            state.toast.take().as_deref(),
            Some("no project: nowhere to save an instrument")
        );
    }

    #[test]
    fn new_in_the_middle_of_an_arrow_turn_saves_the_turn_and_opens_the_new_file() {
        let (dir, mut state) = project();
        state.arrow_turning = true;
        state.run(Command::Begin);
        state.run(Command::Set(Field::Volume, 0.25));
        state.press_new();
        pick_preset(&mut state, "fx_coin");
        assert_eq!(instrument(&dir, "bass").volume, 0.25);
        assert_eq!(state.files.open_name(), Some("fx_coin_1"));
    }

    #[test]
    fn preset_replaces_the_open_instrument_and_one_undo_takes_it_back() {
        let (dir, mut state) = project();
        let before = instrument(&dir, "bass");
        state.press_preset();
        assert_eq!(state.picker, Some(Picker::ReplaceWith));
        assert_eq!(pick_preset(&mut state, "fx_coin"), None);
        let coin = factory_presets::library()[preset_index("fx_coin")];
        assert_eq!(
            instrument(&dir, "bass"),
            instrument_doc::load(coin.text).unwrap()
        );
        assert_eq!(state.files.open_name(), Some("bass"));
        assert_eq!(instrument_count(&dir), 2, "no file is created");
        assert_eq!(state.renaming, None);

        state.run(Command::Undo);
        assert_eq!(instrument(&dir, "bass"), before);
    }

    #[test]
    fn preset_in_the_middle_of_an_arrow_turn_is_its_own_undo_step() {
        let (dir, mut state) = project();
        state.arrow_turning = true;
        state.run(Command::Begin);
        state.run(Command::Set(Field::Volume, 0.25));
        state.press_preset();
        pick_preset(&mut state, "fx_coin");
        state.run(Command::Undo);
        assert_eq!(instrument(&dir, "bass").volume, 0.25);
    }

    /// Presses Copy, then Paste, each to the end of its frame.
    fn copy(state: &mut State) {
        state.press_copy();
        after_draw(state);
    }

    fn paste(state: &mut State) {
        state.press_paste();
        after_draw(state);
    }

    #[test]
    fn a_copied_part_pastes_into_another_instrument_as_part_2() {
        let (dir, mut state) = project();
        state.run(Command::SetModel(Model::Fm2));
        copy(&mut state);
        assert_eq!(state.toast.take().as_deref(), Some("copied part 1"));
        let copied = instrument(&dir, "bass").first;

        state.select("lead");
        let before = instrument(&dir, "lead");
        paste(&mut state);
        let lead = instrument(&dir, "lead");
        assert_eq!(lead.first, before.first);
        assert_eq!(lead.second.as_ref(), Some(&copied));
        assert_eq!(state.doc().unwrap().at().part, 1);

        state.run(Command::Undo);
        assert_eq!(instrument(&dir, "lead"), before);
    }

    #[test]
    fn editing_either_part_after_a_paste_leaves_the_copy_alone() {
        let (dir, mut state) = project();
        let copied = instrument(&dir, "bass").first;
        copy(&mut state);
        state.run(Command::Set(Field::Timbre, 0.9));
        paste(&mut state);
        state.run(Command::Set(Field::Timbre, 0.1));
        assert_ne!(instrument(&dir, "bass").second.as_ref(), Some(&copied));
        // Over the selected part 2, which was edited.
        paste(&mut state);
        let bass = instrument(&dir, "bass");
        assert_eq!(bass.first.timbre, 0.9);
        assert_eq!(bass.second.as_ref(), Some(&copied));
    }

    #[test]
    fn paste_with_nothing_copied_only_says_so() {
        let (dir, mut state) = project();
        let before = file_text(&dir, "bass");
        paste(&mut state);
        assert_eq!(state.toast.take().as_deref(), Some("copy a part first"));
        assert_eq!(file_text(&dir, "bass"), before);
    }

    #[test]
    fn paste_in_the_middle_of_an_arrow_turn_is_its_own_undo_step() {
        let (dir, mut state) = project();
        copy(&mut state);
        state.arrow_turning = true;
        state.run(Command::Begin);
        state.run(Command::Set(Field::Volume, 0.25));
        paste(&mut state);
        assert_eq!(instrument(&dir, "bass").part_count(), 2);
        state.run(Command::Undo);
        let bass = instrument(&dir, "bass");
        assert_eq!((bass.part_count(), bass.volume), (1, 0.25));
    }

    #[test]
    fn a_read_only_instrument_refuses_a_paste_and_says_why() {
        let (dir, mut state) = project();
        copy(&mut state);
        state.toast = None;
        open_read_only(&dir, &mut state);
        let odd = file_text(&dir, "odd");
        paste(&mut state);
        let toast = state.toast.take().unwrap();
        assert!(toast.starts_with("read-only: "), "{toast}");
        assert_eq!(file_text(&dir, "odd"), odd);
    }

    #[test]
    fn a_read_only_instrument_whose_text_reads_can_be_copied_from() {
        let (dir, mut state) = project();
        let speaks = "return { model = synth.SPEECH, words = { require(\"words.ready_m\") } }";
        std::fs::write(dir.path().join("instruments/talk.lua"), speaks).unwrap();
        state.select("talk");
        assert!(state.files.read_only().is_some(), "no such word yet");
        factory_words::copy("ready_m", dir.path()).unwrap();
        state.press_copy();
        assert_eq!(state.toast.take().as_deref(), Some("copied part 1"));
        state.select("bass");
        paste(&mut state);
        let second = instrument_doc::load_in(&file_text(&dir, "bass"), Some(dir.path()))
            .unwrap()
            .second
            .unwrap();
        assert_eq!(second.model, Model::Speech);
    }

    /// A part whose four modulators leave no slot for a level envelope.
    const FULL: &str = "return { model = synth.VA, mods = {
        { lfo = synth.LFO_SINE, dest = synth.PITCH, amount = 0.1 },
        { lfo = synth.LFO_SINE, dest = synth.TIMBRE, amount = 0.1 },
        { lfo = synth.LFO_SINE, dest = synth.MORPH, amount = 0.1 },
        { lfo = synth.LFO_SINE, dest = synth.LEVEL, amount = 0.1 } } }\n";

    #[test]
    fn a_part_with_no_slot_for_a_level_envelope_is_read_only_and_not_pasted() {
        let (dir, mut state) = project();
        std::fs::write(dir.path().join("instruments/full.lua"), FULL).unwrap();
        state.select("full");
        let reason = state.files.read_only().unwrap().reason.clone();
        assert!(reason.contains("no slot for a level envelope"), "{reason}");
        state.press_copy();
        assert_eq!(state.toast.take().as_deref(), Some("copied part 1"));
        state.select("bass");
        let bass = file_text(&dir, "bass");
        paste(&mut state);
        let toast = state.toast.take().unwrap();
        assert!(toast.contains("no slot for a level envelope"), "{toast}");
        assert_eq!(file_text(&dir, "bass"), bass);
        assert_eq!(file_text(&dir, "full"), FULL);
    }

    #[test]
    fn an_older_file_is_rewritten_only_once_it_is_edited() {
        const OLDER: &str = "-- by hand\nreturn { model = synth.VA, decay = 80, slide = 5 }\n";
        let (dir, mut state) = project();
        std::fs::write(dir.path().join("instruments/older.lua"), OLDER).unwrap();
        state.select("older");
        assert!(state.doc().is_some(), "it opens for editing");
        state.run(Command::SelectMod(1));
        state.run(Command::Begin);
        state.run(Command::End);
        state.select("bass");
        assert_eq!(file_text(&dir, "older"), OLDER);

        state.select("older");
        state.run(Command::Set(Field::ModDecay, 90.0));
        let saved = file_text(&dir, "older");
        assert!(
            saved.contains("dest = synth.LEVEL, amount = 1, attack = 4, hold = 0, decay = 90 }"),
            "{saved}"
        );
        assert!(!saved.contains("slide"), "{saved}");
    }

    #[test]
    fn a_read_only_instrument_with_no_part_to_read_keeps_the_last_copy() {
        let (dir, mut state) = project();
        copy(&mut state);
        let copied = state.copied.clone();
        open_read_only(&dir, &mut state);
        state.press_copy();
        let toast = state.toast.take().unwrap();
        assert!(toast.starts_with("read-only: "), "{toast}");
        assert_eq!(state.copied, copied);
    }

    #[test]
    fn copy_with_no_instrument_open_only_says_to_select_one() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = State::new(Some(dir.path()), false);
        state.press_copy();
        assert_eq!(
            state.toast.take().as_deref(),
            Some("select an instrument first")
        );
    }

    #[test]
    fn the_part_shortcuts_wait_while_a_name_or_a_value_is_typed_or_a_list_is_open() {
        let (dir, mut state) = project();
        let idle = |state: &mut State| {
            state.part_shortcut(KeyboardKey::KEY_C);
            assert_eq!(state.copied, None);
            assert_eq!(state.toast, None);
        };
        state.renaming = Some("bas".into());
        idle(&mut state);
        state.renaming = None;
        state.entry = Some(TextEntry::new(Field::Volume, "0.5"));
        idle(&mut state);
        state.entry = None;
        state.open_picker(Picker::Source);
        idle(&mut state);
        state.close_picker();

        state.part_shortcut(KeyboardKey::KEY_C);
        state.part_shortcut(KeyboardKey::KEY_V);
        after_draw(&mut state);
        assert_eq!(instrument(&dir, "bass").part_count(), 2);
    }

    #[test]
    fn preset_with_no_instrument_open_only_says_to_select_one() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = State::new(Some(dir.path()), false);
        state.press_preset();
        assert_eq!(state.picker, None);
        assert_eq!(
            state.toast.take().as_deref(),
            Some("select an instrument first")
        );
    }

    #[test]
    fn preset_on_a_read_only_instrument_only_says_why() {
        let (dir, mut state) = project();
        open_read_only(&dir, &mut state);
        state.press_preset();
        assert_eq!(state.picker, None);
        let toast = state.toast.take().unwrap();
        assert!(toast.starts_with("read-only: "), "{toast}");
    }

    #[test]
    fn the_preset_list_closes_when_the_open_instrument_goes_away() {
        let (dir, mut state) = project();
        for (picker, left) in [
            (Picker::ReplaceWith, None),
            (Picker::NewFrom, Some(Picker::NewFrom)),
        ] {
            std::fs::write(dir.path().join("instruments/bass.lua"), "return {}").unwrap();
            state.select("bass");
            state.open_picker(picker);
            for name in ["bass", "lead"] {
                let _ = std::fs::remove_file(dir.path().join(format!("instruments/{name}.lua")));
            }
            state.files.rescan();
            state.sync(0.0);
            assert_eq!(state.files.open_name(), None);
            assert_eq!(state.picker, left);
        }
    }

    #[test]
    fn new_from_a_sample_preset_brings_its_stand_in_and_says_to_replace_it() {
        let (dir, mut state) = project();
        state.press_new();
        assert_eq!(
            pick_preset(&mut state, "drums_sampled_hat").as_deref(),
            Some("new instrument drums_sampled_hat_1: replace sfx/hat.wav with your own")
        );
        assert!(dir.path().join("sfx/hat.wav").exists());
        assert_eq!(state.sample_stems(), ["hat"], "read before the next poll");
        state.press_new();
        assert_eq!(
            pick_preset(&mut state, "drums_sampled_hat").as_deref(),
            Some("new instrument drums_sampled_hat_2"),
            "the file is there: it may be the author's by now"
        );
    }

    #[test]
    fn replacing_with_a_sample_preset_brings_its_stand_in() {
        let (dir, mut state) = project();
        state.press_preset();
        assert_eq!(
            pick_preset(&mut state, "drums_sampled_crash").as_deref(),
            Some("replace sfx/crash.wav with your own")
        );
        assert!(dir.path().join("sfx/crash.wav").exists());
        assert_eq!(part_sample(&state), Some("crash"));
    }

    #[test]
    fn a_stand_in_that_cant_be_saved_leaves_the_instruments_alone() {
        let (dir, mut state) = project();
        std::fs::write(dir.path().join("sfx"), "a file, not a folder").unwrap();
        let bass = file_text(&dir, "bass");
        for press in [State::press_preset, State::press_new] {
            press(&mut state);
            let toast = pick_preset(&mut state, "drums_sampled_crash").unwrap();
            assert!(toast.starts_with("can't save sfx/crash.wav: "), "{toast}");
        }
        assert_eq!(file_text(&dir, "bass"), bass);
        assert!(!exists(&dir, "drums_sampled_crash_1"));
    }

    #[test]
    fn escape_or_an_unchanged_enter_keeps_the_generated_name() {
        let (dir, mut state) = project();
        state.press_dup();
        state.toast = None;
        assert_eq!(state.enter_rename(), None);
        assert_eq!(state.renaming, None);
        assert_eq!(state.files.open_name(), Some("bass_copy"));

        state.select("bass");
        state.press_dup();
        state.renaming.as_mut().unwrap().push('x');
        state.escape_rename();
        assert_eq!(state.renaming, None);
        assert_eq!(state.files.open_name(), Some("bass_copy_2"));
        assert!(exists(&dir, "bass_copy_2"));
    }

    #[test]
    fn a_typed_name_renames_the_copy_and_a_refused_one_keeps_the_field_open() {
        let (dir, mut state) = project();
        state.press_dup();
        state.renaming = Some("lead".into());
        assert_eq!(
            state.enter_rename().as_deref(),
            Some("an instrument named lead already exists")
        );
        assert_eq!(state.renaming.as_deref(), Some("lead"), "still open");
        state.renaming = Some("bass_soft".into());
        assert!(state.enter_rename().is_some());
        assert_eq!(state.renaming, None);
        assert!(exists(&dir, "bass_soft") && !exists(&dir, "bass_copy"));
        assert_eq!(state.files.open_name(), Some("bass_soft"));
    }

    #[test]
    fn dup_and_new_disarm_delete() {
        let (dir, mut state) = project();
        state.press_delete();
        state.press_dup();
        state.press_delete();
        assert!(exists(&dir, "bass_copy"), "the armed click was for bass");

        state.press_new();
        pick_preset(&mut state, "fx_coin");
        state.press_delete();
        assert!(
            exists(&dir, "fx_coin_1"),
            "the armed click was for bass_copy"
        );

        // A refused Dup disarms too.
        std::fs::write(dir.path().join("instruments/odd.lua"), "return {").unwrap();
        state.select("odd");
        state.press_delete();
        state.press_dup();
        state.press_delete();
        assert!(exists(&dir, "odd"), "the armed click went with Dup");
    }

    fn part(text: &str) -> PartDoc {
        instrument_doc::load(text).unwrap().first
    }

    #[test]
    fn the_factory_preset_picker_lists_the_factory_presets_under_their_category_labels() {
        let category = |prefix| {
            factory_presets::CATEGORIES
                .into_iter()
                .find(|c| c.prefix == prefix)
        };
        let preset = |name, prefix| factory_presets::FactoryPreset {
            category: category(prefix),
            name,
            text: "return {}",
        };
        let library = [
            preset("drums_kick", "drums"),
            preset("drums_snare", "drums"),
            preset("pad_warm", "pad"),
            preset("fx_coin", "fx"),
        ];
        let entries = factory_preset_entries(&library);
        let labels: Vec<&str> = entries.iter().map(|(l, _)| l.as_str()).collect();
        assert_eq!(
            labels,
            [
                "DRUMS",
                "  drums_kick",
                "  drums_snare",
                "PAD/STRINGS",
                "  pad_warm",
                "FX",
                "  fx_coin"
            ]
        );
        assert_eq!(entries[0].1, Pick::Heading);
        assert_eq!(entries[2].1, Pick::FactoryPreset(1));
        assert_eq!(entries[6].1, Pick::FactoryPreset(3));
        assert_eq!(
            factory_preset_current(&entries, 2),
            Some(4),
            "the picked factory preset is marked"
        );
    }

    /// A picker's entries for `part` with no bank, words or samples.
    fn entries_for(picker: Picker, part: &PartDoc) -> (Vec<(String, Pick)>, Option<usize>) {
        picker_entries(picker, part, &[], &[], &[], None)
    }

    #[test]
    fn the_source_picker_lists_every_model_then_sample() {
        let (entries, current) = entries_for(Picker::Source, &part("return {}"));
        assert_eq!(entries.len(), Model::ALL.len() + 1);
        assert_eq!(current, Some(0), "a part without a model plays VA");
        for (i, &model) in Model::ALL.iter().enumerate() {
            assert_eq!(entries[i].0, model.lua_name());
            assert_eq!(entries[i].1, Pick::Run(Command::SetModel(model)));
        }
        assert_eq!(entries.last().unwrap().0, "SAMPLE ...");
        assert_eq!(entries.last().unwrap().1, Pick::Samples);
        let chiptune = part("return { model = synth.CHIPTUNE }");
        let (entries, current) = entries_for(Picker::Source, &chiptune);
        assert_eq!(entries[current.unwrap()].0, "CHIPTUNE");
        let sample = part("return { sample = \"kick\" }");
        let (entries, current) = entries_for(Picker::Source, &sample);
        assert_eq!(
            current,
            Some(entries.len() - 1),
            "a sample part marks SAMPLE"
        );
    }

    #[test]
    fn the_samples_picker_lists_the_projects_sfx_files_and_marks_the_highlight() {
        let stems = ["kick".to_string(), "snare".to_string()];
        let sample = part("return { sample = \"snare\" }");
        let (entries, current) =
            picker_entries(Picker::Samples, &sample, &[], &[], &stems, Some("kick"));
        let labels: Vec<&str> = entries.iter().map(|(l, _)| l.as_str()).collect();
        assert_eq!(labels, ["kick", "snare"]);
        assert_eq!(current, Some(0), "the highlight, not the part's sample");
        assert_eq!(entries[1].1, Pick::Sample("snare".into()));
        let (entries, current) = entries_for(Picker::Samples, &part("return {}"));
        assert_eq!(current, None);
        assert_eq!(
            entries,
            [("no .wav files in sfx/".to_string(), Pick::Heading)]
        );
    }

    /// Writes `sfx/<stem>.wav`, two seconds long, into the project.
    fn write_sample(dir: &tempfile::TempDir, stem: &str) {
        let sfx = dir.path().join("sfx");
        std::fs::create_dir_all(&sfx).unwrap();
        std::fs::write(
            sfx.join(format!("{stem}.wav")),
            crate::sample::test_support::wav16(48_000, 1, &[8000; 96_000]),
        )
        .unwrap();
    }

    /// [`playable_project`] with samples `hat`, `kick` and `snare`, and an
    /// instrument `drum` playing `kick` open, its samples picker open.
    fn browsing_project() -> (tempfile::TempDir, State, std::sync::MutexGuard<'static, ()>) {
        let (dir, _, guard) = playable_project();
        for stem in ["hat", "kick", "snare"] {
            write_sample(&dir, stem);
        }
        std::fs::write(
            dir.path().join("instruments/drum.lua"),
            "return { sample = \"kick\" }",
        )
        .unwrap();
        let mut state = State::new(Some(dir.path()), true);
        state.select("drum");
        state.open_picker(Picker::Samples);
        (dir, state, guard)
    }

    /// Whether voice `id` sounds once the mixer has run past the fade of a
    /// voice stopped dead.
    fn sounds(id: u32) -> bool {
        run_mixer();
        engine().is_sounding(id)
    }

    /// Ends a test with no sample sounding: a released one plays on to
    /// its end, into the next test.
    fn silence(state: &mut State) {
        state.stop_sample();
        run_mixer();
    }

    fn drum_file(dir: &tempfile::TempDir) -> String {
        std::fs::read_to_string(dir.path().join("instruments/drum.lua")).unwrap()
    }

    fn part_sample(state: &State) -> Option<&str> {
        state.doc().unwrap().patch().first.sample.as_deref()
    }

    #[test]
    fn the_samples_picker_opens_silently_on_the_parts_sample() {
        let (_dir, mut state, _guard) = browsing_project();
        assert_eq!(state.highlight.as_deref(), Some("kick"));
        assert!(!auditioning());

        state.select("blip");
        state.open_picker(Picker::Samples);
        assert_eq!(state.highlight, None, "a model part highlights nothing");
    }

    #[test]
    fn browsing_samples_plays_each_and_changes_nothing() {
        let (dir, mut state, _guard) = browsing_project();
        let before = drum_file(&dir);

        state.step_highlight(1);
        assert_eq!(state.highlight.as_deref(), Some("snare"));
        let first = state.sample_voice.expect("Down plays the sample");
        assert!(sounds(first));

        state.step_highlight(-1);
        assert_eq!(state.highlight.as_deref(), Some("kick"));
        let second = state.sample_voice.expect("Up plays the sample");
        assert!(sounds(second));
        assert!(!sounds(first), "and cuts off the one before");

        state.browse_to("hat".into());
        assert_eq!(state.highlight.as_deref(), Some("hat"));
        let third = state.sample_voice.expect("a click plays the sample");
        assert!(sounds(third) && !sounds(second));

        after_draw(&mut state);
        assert_eq!(state.picker, Some(Picker::Samples), "the picker stays open");
        assert_eq!(part_sample(&state), Some("kick"));
        assert!(!state.doc().unwrap().can_undo());
        assert_eq!(drum_file(&dir), before);
        silence(&mut state);
    }

    #[test]
    fn the_highlight_wraps_and_starts_at_either_end() {
        let (_dir, mut state, _guard) = browsing_project();
        for (from, by, to) in [
            (Some("snare"), 1, "hat"),
            (Some("hat"), -1, "snare"),
            (None, 1, "hat"),
            (None, -1, "snare"),
        ] {
            state.highlight = from.map(str::to_string);
            state.step_highlight(by);
            assert_eq!(state.highlight.as_deref(), Some(to), "{from:?} by {by}");
        }
        silence(&mut state);
    }

    #[test]
    fn replaying_the_highlighted_sample_starts_it_again() {
        let (_dir, mut state, _guard) = browsing_project();
        state.play_highlight();
        let first = state.sample_voice.expect("the highlighted sample plays");
        state.play_highlight();
        let again = state.sample_voice.unwrap();
        assert!(sounds(again) && !sounds(first));
        silence(&mut state);
    }

    #[test]
    fn assigning_sets_the_highlighted_sample_and_undoes_in_one_step() {
        let (dir, mut state, _guard) = browsing_project();
        state.step_highlight(1);
        let voice = state.sample_voice.unwrap();
        state.assign_highlight();
        after_draw(&mut state);
        assert_eq!(state.picker, None);
        assert_eq!(part_sample(&state), Some("snare"));
        assert!(drum_file(&dir).contains("sample = \"snare\""));
        assert!(!sounds(voice), "closing the picker stops the sample");

        state.run(Command::Undo);
        assert_eq!(part_sample(&state), Some("kick"));
        assert!(!state.doc().unwrap().can_undo());
    }

    #[test]
    fn cancelling_the_samples_picker_leaves_the_part_and_stops_the_sample() {
        let (dir, mut state, _guard) = browsing_project();
        let before = drum_file(&dir);
        state.step_highlight(1);
        let voice = state.sample_voice.unwrap();
        state.close_picker();
        after_draw(&mut state);
        assert_eq!(state.picker, None);
        assert!(!sounds(voice));
        assert_eq!(part_sample(&state), Some("kick"));
        assert!(!state.doc().unwrap().can_undo());
        assert_eq!(drum_file(&dir), before);
    }

    #[test]
    fn the_sample_stops_when_the_tab_or_the_instrument_is_left() {
        let (dir, mut state, _guard) = browsing_project();
        state.play_highlight();
        let voice = state.sample_voice.unwrap();
        leave(&mut state);
        assert!(!sounds(voice), "another tab opened");

        state.play_highlight();
        let voice = state.sample_voice.unwrap();
        state.select("pad");
        assert_eq!(state.picker, None);
        assert!(!sounds(voice), "another instrument opened");

        state.open_picker(Picker::Samples);
        state.browse_to("hat".into());
        let voice = state.sample_voice.unwrap();
        for name in ["blip", "drum", "pad"] {
            std::fs::remove_file(dir.path().join(format!("instruments/{name}.lua"))).unwrap();
        }
        state.sync(0.0);
        assert_eq!(state.picker, None);
        assert!(!sounds(voice), "the last instrument file is gone");
    }

    #[test]
    fn with_nothing_highlighted_replaying_and_assigning_do_nothing() {
        let (_dir, mut state, _guard) = playable_project();
        state.open_picker(Picker::Samples);
        state.step_highlight(1);
        state.play_highlight();
        state.assign_highlight();
        after_draw(&mut state);
        assert_eq!(state.highlight, None, "the project has no .wav files");
        assert_eq!(state.picker, Some(Picker::Samples));
        assert_eq!(part_sample(&state), None);
        assert!(!auditioning());
        assert_eq!(state.toast, None);
    }

    #[test]
    fn without_an_audio_device_samples_are_silent_but_assign() {
        let (dir, _, _guard) = browsing_project();
        let mut state = State::new(Some(dir.path()), false);
        state.select("drum");
        state.open_picker(Picker::Samples);
        state.step_highlight(1);
        assert!(!auditioning());
        assert_eq!(state.toast, None);
        state.assign_highlight();
        after_draw(&mut state);
        assert_eq!(part_sample(&state), Some("snare"));
    }

    #[test]
    fn the_highlight_follows_its_sample_as_files_come_and_go() {
        let (dir, mut state, _guard) = browsing_project();
        write_sample(&dir, "clap");
        assert_eq!(state.poll_samples(), ["sfx/clap.wav"]);
        assert_eq!(state.highlight.as_deref(), Some("kick"));

        std::fs::remove_file(dir.path().join("sfx/kick.wav")).unwrap();
        state.poll_samples();
        assert_eq!(state.highlight, None);
        assert_eq!(state.picker, Some(Picker::Samples));
    }

    #[test]
    fn the_samples_list_scrolls_only_as_far_as_shows_the_highlight() {
        // 20 samples, 6 rows showing.
        assert_eq!(scroll_to(3, 0, 6, 20), 0, "already in view");
        assert_eq!(scroll_to(6, 0, 6, 20), 1, "one below the last row");
        assert_eq!(scroll_to(19, 0, 6, 20), 14);
        assert_eq!(scroll_to(2, 5, 6, 20), 2, "above the first row");
        assert_eq!(scroll_to(3, 14, 6, 4), 0, "a list that got shorter");
    }

    #[test]
    fn a_new_tab_lists_the_projects_samples_and_draws_the_picked_one() {
        let (dir, mut state) = project();
        let sfx = dir.path().join("sfx");
        std::fs::create_dir_all(&sfx).unwrap();
        std::fs::write(
            sfx.join("kick.wav"),
            crate::sample::test_support::wav16(44_100, 2, &[0, 0]),
        )
        .unwrap();
        let samples = state.samples.as_mut().expect("a project's samples");
        assert!(samples.stems().is_empty(), "read when the tab opened");
        assert_eq!(samples.poll(), ["sfx/kick.wav"]);
        assert_eq!(samples.stems(), ["kick"]);
        assert_eq!(samples.waveform("kick", 4).unwrap().lanes.len(), 2);
    }

    #[test]
    fn the_dx7_picker_lists_the_shipped_voices_then_a_dropped_bank() {
        let six_op = part("return { model = synth.SIX_OP, dx7 = \"bass\" }");
        let bank = [dx7::SHIPPED[1].1, dx7::SHIPPED[0].1];
        let (entries, current) = picker_entries(Picker::Dx7, &six_op, &bank, &[], &[], None);
        let shipped = dx7::SHIPPED.len();
        assert_eq!(entries.len(), shipped + 2);
        assert_eq!(entries[current.unwrap()].0, "bass");
        assert_eq!(entries[shipped].1, Pick::BankVoice(0));
        assert!(
            entries[shipped].0.starts_with(" 1 "),
            "{}",
            entries[shipped].0
        );
    }

    #[test]
    fn the_words_picker_removes_the_parts_words_and_adds_the_projects() {
        let speech =
            part("return { model = synth.SPEECH, words = { 'a7e832cccd6cdffce6378707' } }");
        let project = ["bye".to_string(), "hello".to_string()];
        let (entries, current) = picker_entries(Picker::Words, &speech, &[], &project, &[], None);
        assert_eq!(current, None);
        let labels: Vec<&str> = entries.iter().map(|(l, _)| l.as_str()).collect();
        assert_eq!(
            labels[..3],
            ["remove a7e832cc...", "add bye", "add hello"],
            "the part's words, then the project's word files"
        );
        assert_eq!(entries[0].1, Pick::Run(Command::RemoveWord(0)));
        assert_eq!(entries[2].1, Pick::AddWord("hello".into()));
        let linked = instrument_doc::Word {
            link: Some("hi".into()),
            hex: String::new(),
        };
        assert_eq!(linked.label(), "hi");
    }

    #[test]
    fn the_words_picker_ends_with_the_factory_words_the_project_lacks() {
        let speech = part("return { model = synth.SPEECH }");
        let project = ["hello".to_string(), "ready_m".to_string()];
        let (entries, _) = picker_entries(Picker::Words, &speech, &[], &project, &[], None);
        assert_eq!(
            entries[1],
            ("add ready_m".into(), Pick::AddWord("ready_m".into()))
        );
        assert_eq!(entries[2], ("FACTORY WORDS".into(), Pick::Heading));
        let factory = &entries[3..];
        assert_eq!(
            factory.len(),
            factory_words::WORDS.len() - 1,
            "all but the one the project has"
        );
        assert!(factory.contains(&("  add ready_f".into(), Pick::FactoryWord("ready_f"))));
        assert!(
            !factory
                .iter()
                .any(|(_, p)| *p == Pick::FactoryWord("ready_m"))
        );
    }

    /// A project whose open instrument, `talk`, is a speech part.
    fn speech_project() -> (tempfile::TempDir, State) {
        let (dir, mut state) = project();
        std::fs::write(
            dir.path().join("instruments/talk.lua"),
            "return { model = synth.SPEECH }",
        )
        .unwrap();
        state.select("talk");
        (dir, state)
    }

    /// The names of the words the open instrument's first part links.
    fn linked_words(state: &State) -> Vec<String> {
        let words = &state.doc().unwrap().patch().first.words;
        words.iter().flatten().map(|w| w.label()).collect()
    }

    #[test]
    fn picking_a_factory_word_copies_it_and_links_the_copy() {
        let (dir, mut state) = speech_project();
        state.pick_factory_word("ready_m");
        after_draw(&mut state);
        assert!(dir.path().join("words/ready_m.lua").exists());
        assert_eq!(linked_words(&state), ["ready_m"]);
        assert_eq!(
            state.toast.as_deref(),
            Some("words/ready_m.lua is now the project's own")
        );
        let saved = std::fs::read_to_string(dir.path().join("instruments/talk.lua")).unwrap();
        assert!(
            saved.contains("words = { require(\"words.ready_m\") }"),
            "{saved}"
        );
    }

    #[test]
    fn a_factory_word_that_cant_be_saved_is_not_linked() {
        let (dir, mut state) = speech_project();
        std::fs::write(dir.path().join("words"), "a file, not a folder").unwrap();
        state.pick_factory_word("ready_m");
        after_draw(&mut state);
        let toast = state.toast.take().unwrap();
        assert!(
            toast.starts_with("can't save words/ready_m.lua: "),
            "{toast}"
        );
        assert!(linked_words(&state).is_empty());
    }

    #[test]
    fn a_part_that_lists_every_word_it_can_copies_no_factory_word() {
        let (dir, mut state) = speech_project();
        let word = "'a7e832cccd6cdffce6378707', ".repeat(MAX_WORDS);
        std::fs::write(
            dir.path().join("instruments/full.lua"),
            format!("return {{ model = synth.SPEECH, words = {{ {word} }} }}"),
        )
        .unwrap();
        state.select("full");
        state.pick_factory_word("ready_m");
        after_draw(&mut state);
        assert_eq!(
            state.toast.as_deref(),
            Some("a part speaks at most 32 words")
        );
        assert!(!dir.path().join("words").exists());
    }

    #[test]
    fn the_filter_combo_maps_off_and_every_filter_type() {
        assert_eq!(filter_labels(), "OFF;LOWPASS;HIGHPASS;BANDPASS;NOTCH");
        assert_eq!(filter_at(filter_index(None)), None);
        for (_, v) in FilterType::LUA_CONSTS {
            let f = FilterType::from_i32(*v);
            assert_eq!(filter_at(filter_index(f)), f);
        }
    }

    #[test]
    fn the_sync_combo_maps_hz_and_every_division() {
        assert!(sync_labels().starts_with("HZ;4_1;2_1;1_1;"));
        assert_eq!(sync_index(LfoRate::Hz(3.0)), 0);
        assert_eq!(sync_at(0), LfoRate::Hz(DEFAULT_LFO_HZ));
        for (_, _, beats) in LFO_SYNC_CONSTS {
            let rate = LfoRate::Beats(*beats);
            assert_eq!(sync_at(sync_index(rate)), rate);
        }
    }
}
