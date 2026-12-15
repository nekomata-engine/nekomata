//! The Patch document: one patch file's contents as the patch editor sees
//! them. No drawing: [`load`] turns file text into a document (or the reason
//! the file opens read-only) and [`save`] turns a document back into file
//! text. The Patches tab only translates input into document changes and
//! draws the document.
//!
//! The file format: a header comment, then `return { ... }` with fields in
//! a fixed order (`wave`, `param`, `freq`, `volume`, `shape`, `attack`,
//! `hold`, `decay`, `sustain`, `release`, `slide`, `slide_ms`), waveforms
//! and shapes written by `synth.*` name. `sustain` and `release` are
//! written for ADSR only, `hold` for ADSR only when non-zero, and `slide` /
//! `slide_ms` only when the slide is non-zero. No bus: the game picks it.

use super::encoder::geometry::{self, Curve, Scale, Snap};
use super::patch_presets::Preset;
use super::restricted_loader::{self, Data};
use crate::audio_engine::{Bus, PatchOpts};
use crate::effect::Xorshift32;
use crate::modulator::ModShape;
use crate::synth::Waveform;
use sola_raylib::prelude::Color;
use std::fmt;

/// The first lines of every file the editor writes.
const HEADER: &str = "\
-- Patch file written by the nekomata patch editor.
-- Hand edits that aren't plain data are lost when the editor saves.
";

/// The engine's `param` default (see [`PatchOpts::resolve`]); the one
/// field `resolve` doesn't keep at full precision.
const DEFAULT_PARAM: f32 = 0.5;

/// A numeric patch field, named as in the file and in `synth.sfx`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Field {
    Param,
    Freq,
    Volume,
    Attack,
    Hold,
    Decay,
    Sustain,
    Release,
    Slide,
    SlideMs,
}

impl Field {
    pub(crate) const ALL: [Field; 10] = [
        Field::Param,
        Field::Freq,
        Field::Volume,
        Field::Attack,
        Field::Hold,
        Field::Decay,
        Field::Sustain,
        Field::Release,
        Field::Slide,
        Field::SlideMs,
    ];

    /// The field's key in a patch file and a `synth.sfx` options table.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Field::Param => "param",
            Field::Freq => "freq",
            Field::Volume => "volume",
            Field::Attack => "attack",
            Field::Hold => "hold",
            Field::Decay => "decay",
            Field::Sustain => "sustain",
            Field::Release => "release",
            Field::Slide => "slide",
            Field::SlideMs => "slide_ms",
        }
    }

    /// How the field's encoder maps its sweep onto values.
    pub(crate) fn scale(self) -> Scale {
        const UNIT: Scale = Scale {
            curve: Curve::Linear { min: 0.0, max: 1.0 },
            snap: Snap::Step(0.05),
            per_unit: 1000.0,
        };
        const MS: Scale = Scale {
            curve: Curve::Time { max: 2000.0 },
            snap: Snap::Step(10.0),
            per_unit: 10.0,
        };
        match self {
            Field::Param | Field::Volume | Field::Sustain => UNIT,
            Field::Attack | Field::Hold | Field::Decay | Field::Release | Field::SlideMs => MS,
            // C1 to C8.
            Field::Freq => Scale {
                curve: Curve::Pitch {
                    low: 24.0,
                    high: 108.0,
                },
                snap: Snap::Semitone,
                per_unit: 100.0,
            },
            // Two octaves either way.
            Field::Slide => Scale {
                curve: Curve::Linear {
                    min: -24.0,
                    max: 24.0,
                },
                snap: Snap::Step(1.0),
                per_unit: 100.0,
            },
        }
    }

    /// The values the field may hold. Wider than the encoder's sweep: a
    /// typed value may go past it.
    pub(crate) fn limits(self) -> (f32, f32) {
        match self {
            Field::Param | Field::Volume | Field::Sustain => (0.0, 1.0),
            Field::Attack | Field::Hold | Field::Decay | Field::Release | Field::SlideMs => {
                (0.0, 60_000.0)
            }
            Field::Freq => (1.0, 20_000.0),
            Field::Slide => (-96.0, 96.0),
        }
    }

    /// The value an empty options table plays; right-click resets to it.
    pub(crate) fn default_value(self) -> f32 {
        PatchDoc::default().get(self)
    }

    /// A typed value: a number, or for `freq` also a note name (`C#4`).
    pub(crate) fn parse(self, text: &str) -> Option<f32> {
        let text = text.trim();
        if let Ok(v) = text.parse::<f32>() {
            return v.is_finite().then_some(v);
        }
        if self == Field::Freq {
            return super::pitch::parse_note(text).map(|hz| (hz * 100.0).round() / 100.0);
        }
        None
    }

    /// The value as shown beside its encoder (`A4 440`, `120ms`, `0.50`).
    pub(crate) fn format(self, v: f32) -> String {
        match self {
            Field::Freq => format!("{} {}", super::pitch::note_name(v), v.round()),
            Field::Attack | Field::Hold | Field::Decay | Field::Release | Field::SlideMs => {
                format!("{}ms", v.round())
            }
            Field::Slide => format!("{v:+.1}st"),
            Field::Param | Field::Volume | Field::Sustain => format!("{v:.2}"),
        }
    }

    /// The field's colour, used by its encoder and by its part of the patch
    /// screen. Fixed, so a field reads the same in every editor.
    pub(crate) fn color(self) -> Color {
        let rgb = |r, g, b| Color { r, g, b, a: 0xff };
        match self {
            Field::Param => rgb(0xff, 0x8a, 0x3d),
            Field::Freq => rgb(0x4d, 0xd0, 0xe1),
            Field::Volume => rgb(0xf5, 0xf5, 0xf5),
            Field::Attack => rgb(0x4a, 0x8c, 0xff),
            Field::Hold => rgb(0xb3, 0x8c, 0xff),
            Field::Decay => rgb(0x3e, 0xcf, 0x6e),
            Field::Sustain => rgb(0xf2, 0xd1, 0x4c),
            Field::Release => rgb(0xff, 0x5c, 0x5c),
            Field::Slide => rgb(0xff, 0x6f, 0xb5),
            Field::SlideMs => rgb(0xff, 0xa8, 0xd4),
        }
    }

    fn from_key(key: &str) -> Option<Field> {
        Field::ALL.into_iter().find(|f| f.key() == key)
    }
}

/// One patch, every field resolved. A field the file left out holds the
/// engine's default, so the document always describes what plays.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PatchDoc {
    pub wave: Waveform,
    pub shape: ModShape,
    pub param: f32,
    pub freq: f32,
    pub volume: f32,
    pub attack: f32,
    pub hold: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    pub slide: f32,
    pub slide_ms: f32,
}

impl Default for PatchDoc {
    /// The patch an empty options table plays.
    fn default() -> Self {
        PatchDoc::from_opts(read_opts(None, None, &[]))
    }
}

impl PatchDoc {
    pub(crate) fn get(&self, field: Field) -> f32 {
        match field {
            Field::Param => self.param,
            Field::Freq => self.freq,
            Field::Volume => self.volume,
            Field::Attack => self.attack,
            Field::Hold => self.hold,
            Field::Decay => self.decay,
            Field::Sustain => self.sustain,
            Field::Release => self.release,
            Field::Slide => self.slide,
            Field::SlideMs => self.slide_ms,
        }
    }

    /// Sets a field, kept in its limits and at its scale's resolution.
    pub(crate) fn set(&mut self, field: Field, value: f32) {
        let (lo, hi) = field.limits();
        let per_unit = field.scale().per_unit;
        let v = ((value.clamp(lo, hi) * per_unit).round() / per_unit).max(lo);
        let slot = match field {
            Field::Param => &mut self.param,
            Field::Freq => &mut self.freq,
            Field::Volume => &mut self.volume,
            Field::Attack => &mut self.attack,
            Field::Hold => &mut self.hold,
            Field::Decay => &mut self.decay,
            Field::Sustain => &mut self.sustain,
            Field::Release => &mut self.release,
            Field::Slide => &mut self.slide,
            Field::SlideMs => &mut self.slide_ms,
        };
        *slot = v;
    }

    /// The `synth.sfx` options this document saves as: exactly the fields
    /// [`save`] writes, so playing these and playing the saved file sound
    /// the same.
    pub(crate) fn to_opts(self) -> PatchOpts {
        let written: Vec<(Field, f32)> = self
            .written_fields()
            .into_iter()
            .map(|f| (f, self.get(f)))
            .collect();
        read_opts(Some(self.wave), Some(self.shape), &written)
    }

    /// The numeric fields the file holds, in file order.
    fn written_fields(&self) -> Vec<Field> {
        let adsr = self.shape == ModShape::Adsr;
        let slides = self.slide != 0.0;
        Field::ALL
            .into_iter()
            .filter(|f| match f {
                Field::Hold => !adsr || self.hold != 0.0,
                Field::Sustain | Field::Release => adsr,
                Field::Slide | Field::SlideMs => slides,
                _ => true,
            })
            .collect()
    }

    /// A patch with the given wave, shape and numeric fields; the rest
    /// hold the engine's defaults, as in a file that leaves them out.
    pub(crate) fn from_fields(wave: Waveform, shape: ModShape, fields: &[(Field, f32)]) -> Self {
        PatchDoc::from_opts(read_opts(Some(wave), Some(shape), fields))
    }

    fn from_opts(opts: PatchOpts) -> Self {
        let p = opts.resolve(0, Bus::Sfx);
        PatchDoc {
            wave: Waveform::from_i32(p.spec.wave),
            shape: p.shape,
            param: opts.param.unwrap_or(DEFAULT_PARAM),
            freq: p.freq_hz,
            volume: p.volume,
            attack: p.env.attack_ms,
            hold: p.env.hold_ms,
            decay: p.env.decay_ms,
            sustain: p.env.sustain,
            release: p.env.release_ms,
            slide: p.slide_semitones,
            slide_ms: p.slide_ms,
        }
    }
}

thread_local! {
    /// Where the editor builds options tables. Lives as long as the thread,
    /// so a note-on costs a small table, not a Lua state.
    static OPTS_LUA: mlua::Lua = mlua::Lua::new();
}

/// The options a `synth.sfx` table holding `wave`, `shape` and `fields`
/// means, read by the session's own reader ([`PatchOpts::from_lua_table`])
/// so the editor and the game can't disagree about a patch.
fn read_opts(
    wave: Option<Waveform>,
    shape: Option<ModShape>,
    fields: &[(Field, f32)],
) -> PatchOpts {
    OPTS_LUA.with(|lua| {
        let read = || -> mlua::Result<PatchOpts> {
            let t = lua.create_table()?;
            if let Some(wave) = wave {
                t.set("wave", wave.lua_const().1)?;
            }
            if let Some(shape) = shape {
                t.set("shape", shape.lua_const().1)?;
            }
            for (field, value) in fields {
                t.set(field.key(), *value)?;
            }
            PatchOpts::from_lua_table(&t)
        };
        read().expect("a table of numbers reads as options")
    })
}

/// Why a patch file opens read-only: it isn't plain patch data, so saving
/// over it would lose what the user wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReadOnly(pub String);

impl fmt::Display for ReadOnly {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Reads a patch file's text into a document, or the reason it opens
/// read-only.
pub(crate) fn load(text: &str) -> Result<PatchDoc, ReadOnly> {
    let data = restricted_loader::read(text).map_err(ReadOnly)?;
    let Data::Table(entries) = data else {
        return Err(ReadOnly("it doesn't return a table".into()));
    };
    let mut wave = None;
    let mut shape = None;
    let mut fields = Vec::new();
    for (key, value) in entries {
        let Data::Str(key) = key else {
            return Err(ReadOnly(format!(
                "it has a {} key; a patch only has named fields",
                kind(&key)
            )));
        };
        match key.as_str() {
            "wave" => {
                let v = constant(&key, &value)?;
                wave = Some(
                    Waveform::from_lua_value(v)
                        .ok_or_else(|| ReadOnly(format!("`wave = {v}` isn't a synth waveform")))?,
                );
            }
            "shape" => {
                let v = constant(&key, &value)?;
                shape = Some(
                    ModShape::from_lua_value(v)
                        .ok_or_else(|| ReadOnly(format!("`shape = {v}` isn't a synth shape")))?,
                );
            }
            _ => {
                let Some(field) = Field::from_key(&key) else {
                    return Err(ReadOnly(format!("`{key}` isn't a patch field")));
                };
                fields.push((field, number(&key, &value)?));
            }
        }
    }
    Ok(PatchDoc::from_opts(read_opts(wave, shape, &fields)))
}

/// The file text for a document.
pub(crate) fn save(doc: &PatchDoc) -> String {
    let mut lines = vec![("wave", format!("synth.{}", doc.wave.lua_const().0))];
    let written = doc.written_fields();
    for field in Field::ALL {
        if field == Field::Attack {
            // `shape` sits between the oscillator and the envelope fields.
            lines.push(("shape", format!("synth.{}", doc.shape.lua_const().0)));
        }
        if written.contains(&field) {
            lines.push((field.key(), format_number(doc.get(field))));
        }
    }
    let mut out = String::from(HEADER);
    out.push_str("return {\n");
    for (key, value) in lines {
        out.push_str(&format!("  {key} = {value},\n"));
    }
    out.push_str("}\n");
    out
}

/// A number as Lua source: the shortest text that reads back as the same
/// `f32`, with no `.0` on whole numbers.
pub(crate) fn format_number(v: f32) -> String {
    let v = if v == 0.0 { 0.0 } else { v }; // no "-0"
    format!("{v}")
}

fn kind(data: &Data) -> &'static str {
    match data {
        Data::Bool(_) => "boolean",
        Data::Int(_) | Data::Num(_) => "number",
        Data::Str(_) => "string",
        Data::Table(_) => "table",
        Data::PatchLink(_) => "patch link",
    }
}

fn number(key: &str, value: &Data) -> Result<f32, ReadOnly> {
    let v = match value {
        Data::Int(i) => *i as f64,
        Data::Num(n) => *n,
        other => {
            return Err(ReadOnly(format!(
                "`{key}` is a {}, not a number",
                kind(other)
            )));
        }
    };
    if !v.is_finite() {
        return Err(ReadOnly(format!("`{key}` isn't a finite number")));
    }
    Ok(v as f32)
}

/// A `synth.*` constant's integer value.
fn constant(key: &str, value: &Data) -> Result<i32, ReadOnly> {
    let v = number(key, value)?;
    if v.fract() != 0.0 {
        return Err(ReadOnly(format!("`{key} = {v}` isn't a synth constant")));
    }
    Ok(v as i32)
}

/// One edit to a [`Document`]. A gesture (a mouse press to its release)
/// is the commands between [`Command::Begin`] and [`Command::End`]; any
/// other command is a gesture on its own. Undo takes back one gesture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Command {
    /// A gesture starts (mouse press).
    Begin,
    /// The gesture ends (mouse release).
    End,
    /// Sets a field to a value, kept in the field's limits.
    Set(Field, f32),
    /// Turns a field's encoder by `travel` of its sweep (see
    /// [`geometry`]), finer when `fine`, snapped when `snap`.
    Turn {
        field: Field,
        travel: f32,
        fine: bool,
        snap: bool,
    },
    SetWave(Waveform),
    SetShape(ModShape),
    /// Replaces the whole patch with a preset's, locks or not.
    Preset(Preset),
    /// Sets every unlocked field, the wave and the envelope shape, to a
    /// random value drawn from this seed.
    Randomize(u32),
    /// Nudges every unlocked numeric field a little along its sweep, by
    /// amounts drawn from this seed. Wave and shape stay.
    Mutate(u32),
    /// Locks or unlocks a field against Randomize and Mutate. Not a patch
    /// edit: nothing to undo.
    ToggleLock(Lock),
    /// Takes back the last gesture.
    Undo,
    /// Back to the patch as the file held it when opened.
    Revert,
}

/// What a lock keeps Randomize and Mutate off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lock {
    Wave,
    /// The envelope shape (Mutate never changes it anyway).
    Shape,
    Field(Field),
}

/// A patch being edited: the [`PatchDoc`] plus its undo history, the
/// state "revert to saved" goes back to, and the locked fields.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Document {
    patch: PatchDoc,
    opened: PatchDoc,
    undo: Vec<PatchDoc>,
    gesture: Option<Gesture>,
    locks: Vec<Lock>,
}

/// The gesture in progress: the patch before it, and the unsnapped
/// sweep position of the field being turned, so a slow snapped drag keeps
/// moving.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Gesture {
    before: PatchDoc,
    turning: Option<(Field, f32)>,
}

impl Document {
    /// Opens `patch` for editing; "revert to saved" goes back to it.
    pub(crate) fn new(patch: PatchDoc) -> Self {
        Document {
            patch,
            opened: patch,
            undo: Vec::new(),
            gesture: None,
            locks: Vec::new(),
        }
    }

    /// Whether Randomize and Mutate skip `lock`.
    pub(crate) fn is_locked(&self, lock: Lock) -> bool {
        self.locks.contains(&lock)
    }

    pub(crate) fn patch(&self) -> &PatchDoc {
        &self.patch
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether a gesture is open (between `Begin` and `End`).
    pub(crate) fn in_gesture(&self) -> bool {
        self.gesture.is_some()
    }

    /// Whether the patch differs from the file as opened.
    pub(crate) fn is_changed(&self) -> bool {
        self.patch != self.opened
    }

    fn end_gesture(&mut self) {
        if let Some(g) = self.gesture.take()
            && g.before != self.patch
        {
            self.undo.push(g.before);
        }
    }
}

/// Patch files, as [`editor_file`](super::editor_file) handles them. A new
/// file starts from `preset` and is named after it (`jump_1`).
pub(crate) struct PatchKind {
    pub preset: Preset,
}

impl super::editor_file::Kind for PatchKind {
    type Data = PatchDoc;
    type Doc = Document;
    type Command = Command;
    type Moved = super::patch_rename::Renamed;

    fn noun(&self) -> &'static str {
        "patch"
    }
    fn load(&self, text: &str) -> Result<PatchDoc, String> {
        load(text).map_err(|r| r.0)
    }
    fn save(&self, patch: &PatchDoc) -> String {
        save(patch)
    }
    fn new_file(&self) -> PatchDoc {
        self.preset.patch()
    }
    fn stem(&self) -> &str {
        self.preset.name()
    }
    fn open(&self, patch: PatchDoc) -> Document {
        Document::new(patch)
    }
    fn data<'a>(&self, doc: &'a Document) -> &'a PatchDoc {
        doc.patch()
    }
    fn apply(&self, doc: &mut Document, command: Command) -> Result<(), String> {
        *doc = apply(doc.clone(), command);
        Ok(())
    }
    fn in_gesture(&self, doc: &Document) -> bool {
        doc.in_gesture()
    }
    /// Renames the patch file and rewrites the pattern files that link it
    /// ([`patch_rename::rename`](super::patch_rename::rename)).
    fn move_file(
        &self,
        dir: &std::path::Path,
        old: &str,
        new: &str,
    ) -> Result<super::patch_rename::Renamed, String> {
        let project = dir.parent().unwrap_or(dir);
        super::patch_rename::rename(project, old, new)
    }
}

/// The document after `command`.
pub(crate) fn apply(mut doc: Document, command: Command) -> Document {
    match command {
        Command::Begin => {
            doc.end_gesture();
            doc.gesture = Some(Gesture {
                before: doc.patch,
                turning: None,
            });
        }
        Command::End => doc.end_gesture(),
        Command::ToggleLock(lock) => {
            if let Some(i) = doc.locks.iter().position(|l| *l == lock) {
                doc.locks.remove(i);
            } else {
                doc.locks.push(lock);
            }
        }
        Command::Undo => {
            doc.end_gesture();
            if let Some(before) = doc.undo.pop() {
                doc.patch = before;
            }
        }
        edit => {
            let own_gesture = doc.gesture.is_none();
            if own_gesture {
                doc = apply(doc, Command::Begin);
            }
            change(&mut doc, edit);
            if own_gesture {
                doc.end_gesture();
            }
        }
    }
    doc
}

/// Applies an edit inside the open gesture.
fn change(doc: &mut Document, edit: Command) {
    let p = &mut doc.patch;
    match edit {
        Command::Set(field, value) => p.set(field, value),
        Command::Turn {
            field,
            travel,
            fine,
            snap,
        } => {
            let scale = field.scale();
            let gesture = doc.gesture.as_mut().expect("edits run in a gesture");
            let n = match gesture.turning {
                Some((f, n)) if f == field => n,
                _ => scale.to_n(p.get(field)),
            };
            let n = geometry::turned(n, travel, fine);
            gesture.turning = Some((field, n));
            p.set(field, scale.value_at(n, snap));
        }
        Command::SetWave(wave) => p.wave = wave,
        Command::SetShape(shape) => p.shape = shape,
        Command::Revert => *p = doc.opened,
        Command::Preset(preset) => *p = preset.patch(),
        Command::Randomize(seed) => randomize(p, &doc.locks, seed),
        Command::Mutate(seed) => mutate(p, &doc.locks, seed),
        Command::Begin | Command::End | Command::Undo | Command::ToggleLock(_) => unreachable!(),
    }
}

/// The part of a field's sweep Randomize draws from, so a roll stays
/// playable: short envelopes, a mid-range pitch, an audible volume.
fn random_range(field: Field) -> (f32, f32) {
    match field {
        Field::Param | Field::Sustain | Field::Slide => (0.0, 1.0),
        // MIDI 48 to 96 (C3 to C7) on the C1 to C8 sweep.
        Field::Freq => (24.0 / 84.0, 72.0 / 84.0),
        Field::Volume => (0.5, 1.0),
        // 0 to 180 ms.
        Field::Attack | Field::Hold => (0.0, 0.3),
        // 20 to 720 ms.
        Field::Decay | Field::Release | Field::SlideMs => (0.1, 0.6),
    }
}

/// How far Mutate moves a field at most, in sweep positions.
const MUTATE_SWEEP: f32 = 0.06;

/// Randomize: every draw is taken whether or not its field is locked, so
/// locking one field doesn't change what the others roll.
fn randomize(p: &mut PatchDoc, locks: &[Lock], seed: u32) {
    let mut rng = Xorshift32::new(seed);
    let waves = Waveform::LUA_CONSTS;
    let wave = waves[(rng.next_f32() * waves.len() as f32) as usize % waves.len()].2;
    if !locks.contains(&Lock::Wave) {
        p.wave = wave;
    }
    // Half the rolls have no slide.
    let slides = rng.next_f32() < 0.5;
    for field in Field::ALL {
        let (lo, hi) = random_range(field);
        let n = lo + rng.next_f32() * (hi - lo);
        if locks.contains(&Lock::Field(field)) {
            continue;
        }
        let v = match field {
            Field::Slide if !slides => 0.0,
            _ => field.scale().value_at(n, true),
        };
        p.set(field, v);
    }
    let shapes = ModShape::LUA_CONSTS;
    let shape = shapes[(rng.next_f32() * shapes.len() as f32) as usize % shapes.len()].2;
    if !locks.contains(&Lock::Shape) {
        p.shape = shape;
    }
}

/// Mutate: like [`randomize`], draws for locked fields too. A patch
/// without a slide keeps none.
fn mutate(p: &mut PatchDoc, locks: &[Lock], seed: u32) {
    let mut rng = Xorshift32::new(seed);
    for field in Field::ALL {
        let nudge = (rng.next_f32() * 2.0 - 1.0) * MUTATE_SWEEP;
        if locks.contains(&Lock::Field(field)) || (field == Field::Slide && p.slide == 0.0) {
            continue;
        }
        let scale = field.scale();
        p.set(
            field,
            scale.value_at(scale.to_n(p.get(field)) + nudge, false),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The band example's patch files are written as the editor writes
    /// them, so opening one and saving it changes nothing.
    #[test]
    fn the_band_example_patches_open_for_editing_unchanged() {
        let mut seen = 0;
        for entry in std::fs::read_dir("examples/band/patches").unwrap() {
            let path = entry.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            let doc = load(&text).unwrap_or_else(|e| panic!("{}: {e:?}", path.display()));
            assert_eq!(save(&doc), text, "{}", path.display());
            seen += 1;
        }
        assert!(seen > 0, "the band example has patch files");
    }

    /// An AHD patch exactly as the editor writes it.
    const AHD_FILE: &str = "\
-- Patch file written by the nekomata patch editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  wave = synth.SQUARE,
  param = 0.25,
  freq = 523.25,
  volume = 0.8,
  shape = synth.AHD,
  attack = 4,
  hold = 10,
  decay = 120,
  slide = 12,
  slide_ms = 80,
}
";

    #[test]
    fn an_unchanged_editor_written_file_saves_to_identical_text() {
        let doc = load(AHD_FILE).unwrap();
        assert_eq!(save(&doc), AHD_FILE);
    }

    /// An ADSR patch with a hand-written non-zero `hold`.
    const ADSR_HOLD_FILE: &str = "\
-- Patch file written by the nekomata patch editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  wave = synth.TRIANGLE,
  param = 0.5,
  freq = 220,
  volume = 0.6,
  shape = synth.ADSR,
  attack = 12,
  hold = 30,
  decay = 200,
  sustain = 0.7,
  release = 450,
  slide = -5,
  slide_ms = 60,
}
";

    #[test]
    fn an_adsr_hold_survives_a_load_and_save() {
        let doc = load(ADSR_HOLD_FILE).unwrap();
        assert_eq!(doc.hold, 30.0);
        assert_eq!(save(&doc), ADSR_HOLD_FILE);
    }

    #[test]
    fn a_zero_adsr_hold_is_not_written() {
        let text = ADSR_HOLD_FILE.replace("  hold = 30,\n", "  hold = 0,\n");
        let saved = save(&load(&text).unwrap());
        assert_eq!(saved, ADSR_HOLD_FILE.replace("  hold = 30,\n", ""));
    }

    #[test]
    fn a_file_missing_fields_saves_with_the_engine_defaults() {
        let saved = save(&load("return {}").unwrap());
        assert_eq!(
            saved,
            "\
-- Patch file written by the nekomata patch editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  wave = synth.SINE,
  param = 0.5,
  freq = 440,
  volume = 1,
  shape = synth.AHD,
  attack = 4,
  hold = 0,
  decay = 120,
}
"
        );
    }

    #[test]
    fn a_hand_written_file_is_saved_in_field_order_by_name() {
        let doc = load("return { shape = 2, slide = 3, wave = 1, freq = 100.5 }").unwrap();
        assert_eq!(
            save(&doc),
            "\
-- Patch file written by the nekomata patch editor.
-- Hand edits that aren't plain data are lost when the editor saves.
return {
  wave = synth.SAW,
  param = 0.5,
  freq = 100.5,
  volume = 1,
  shape = synth.DRUM,
  attack = 4,
  hold = 0,
  decay = 120,
  slide = 3,
  slide_ms = 120,
}
"
        );
    }

    fn reason(text: &str) -> String {
        load(text).unwrap_err().0
    }

    #[test]
    fn files_that_are_not_plain_patch_data_load_read_only_with_a_reason() {
        assert_eq!(reason("return { bus = 1 }"), "`bus` isn't a patch field");
        assert_eq!(
            reason(r#"return { freq = "A4" }"#),
            "`freq` is a string, not a number"
        );
        assert_eq!(
            reason("return { wave = 9 }"),
            "`wave = 9` isn't a synth waveform"
        );
        assert_eq!(
            reason("return { shape = 1.5 }"),
            "`shape = 1.5` isn't a synth constant"
        );
        assert_eq!(
            reason("return { 440 }"),
            "it has a number key; a patch only has named fields"
        );
        assert_eq!(reason("return 440"), "it doesn't return a table");
        assert_eq!(
            reason(r#"return require("patches.other")"#),
            "it doesn't return a table"
        );
        assert_eq!(
            reason("return { freq = math.floor(440.5) }"),
            "it uses `math`; only synth constants and require(\"patches.<name>\") are allowed"
        );
        // Code a save would flatten opens read-only.
        assert_eq!(
            reason("return { freq = 220 * 2 }"),
            "`*` on line 1 isn't plain data"
        );
    }

    /// Engine acceptance: the saved text, run as Lua with the real engine
    /// API and read by the real `synth.sfx` options reader, plays the patch
    /// the document describes.
    #[test]
    fn saved_text_resolves_through_the_synth_sfx_reader_to_the_document() {
        let doc = load(ADSR_HOLD_FILE).unwrap();
        let lua = mlua::Lua::new();
        crate::api::setup_api_lua55(&lua);
        let opts: mlua::Table = lua.load(save(&doc)).eval().unwrap();
        let p = PatchOpts::from_lua_table(&opts)
            .unwrap()
            .resolve(1, Bus::Sfx);

        assert_eq!(p.spec.wave, 4); // TRIANGLE
        assert_eq!(p.spec.param_milli, 500);
        assert_eq!(p.freq_hz, 220.0);
        assert_eq!(p.volume, 0.6);
        assert_eq!(p.shape, ModShape::Adsr);
        assert_eq!(p.env.attack_ms, 12.0);
        assert_eq!(p.env.hold_ms, 30.0);
        assert_eq!(p.env.decay_ms, 200.0);
        assert_eq!(p.env.sustain, 0.7);
        assert_eq!(p.env.release_ms, 450.0);
        assert_eq!(p.slide_semitones, -5.0);
        assert_eq!(p.slide_ms, 60.0);
    }

    #[test]
    fn document_options_play_the_same_patch_as_the_saved_text() {
        let lua = mlua::Lua::new();
        crate::api::setup_api_lua55(&lua);
        for text in [AHD_FILE, ADSR_HOLD_FILE, "return { shape = 1 }"] {
            let doc = load(text).unwrap();
            let opts: mlua::Table = lua.load(save(&doc)).eval().unwrap();
            let from_text = PatchOpts::from_lua_table(&opts)
                .unwrap()
                .resolve(1, Bus::Sfx);
            let from_doc = doc.to_opts().resolve(1, Bus::Sfx);
            assert_eq!(format!("{from_text:?}"), format!("{from_doc:?}"));
        }
    }

    /// The saved text after running `commands` on the patch in `text`.
    fn edit(text: &str, commands: &[Command]) -> String {
        let mut doc = Document::new(load(text).unwrap());
        for &c in commands {
            doc = apply(doc, c);
        }
        save(doc.patch())
    }

    fn turn(field: Field, travel: f32, fine: bool, snap: bool) -> Command {
        Command::Turn {
            field,
            travel,
            fine,
            snap,
        }
    }

    #[test]
    fn set_field_saves_the_value() {
        let saved = edit(AHD_FILE, &[Command::Set(Field::Volume, 0.5)]);
        assert_eq!(saved, AHD_FILE.replace("volume = 0.8", "volume = 0.5"));
    }

    #[test]
    fn set_field_keeps_the_value_in_the_field_limits() {
        let saved = edit(
            AHD_FILE,
            &[
                Command::Set(Field::Volume, 3.0),
                Command::Set(Field::Decay, -5.0),
            ],
        );
        assert_eq!(
            saved,
            AHD_FILE
                .replace("volume = 0.8", "volume = 1")
                .replace("decay = 120", "decay = 0")
        );
    }

    #[test]
    fn turn_moves_a_field_along_its_encoder_sweep() {
        let coarse = edit(AHD_FILE, &[turn(Field::Volume, 0.1, false, false)]);
        assert_eq!(coarse, AHD_FILE.replace("volume = 0.8", "volume = 0.9"));
        let fine = edit(AHD_FILE, &[turn(Field::Volume, 0.1, true, false)]);
        assert_eq!(fine, AHD_FILE.replace("volume = 0.8", "volume = 0.81"));
    }

    #[test]
    fn a_snapped_turn_lands_on_a_semitone() {
        // C5 plus 1.68 semitones snaps to D5.
        let saved = edit(AHD_FILE, &[turn(Field::Freq, 0.02, false, true)]);
        assert_eq!(saved, AHD_FILE.replace("freq = 523.25", "freq = 587.33"));
    }

    #[test]
    fn a_slow_snapped_drag_still_moves() {
        // Each pixel is a third of a semitone of slide: alone it would snap
        // back, but the gesture keeps the unsnapped position.
        let mut commands = vec![Command::Begin];
        commands.extend([turn(Field::Slide, geometry::drag_travel(1.0), false, true); 10]);
        commands.push(Command::End);
        let saved = edit(AHD_FILE, &commands);
        assert_eq!(saved, AHD_FILE.replace("slide = 12", "slide = 15"));
    }

    #[test]
    fn set_wave_saves_the_waveform_by_name() {
        let saved = edit(AHD_FILE, &[Command::SetWave(Waveform::Saw)]);
        assert_eq!(saved, AHD_FILE.replace("synth.SQUARE", "synth.SAW"));
    }

    #[test]
    fn set_shape_to_adsr_writes_sustain_and_release() {
        let saved = edit(AHD_FILE, &[Command::SetShape(ModShape::Adsr)]);
        assert_eq!(
            saved,
            AHD_FILE.replace("synth.AHD", "synth.ADSR").replace(
                "  decay = 120,\n",
                "  decay = 120,\n  sustain = 1,\n  release = 30,\n"
            )
        );
    }

    #[test]
    fn undo_takes_back_one_whole_gesture() {
        let drag = [
            Command::Begin,
            turn(Field::Volume, 0.05, false, false),
            turn(Field::Volume, 0.05, false, false),
            Command::End,
        ];
        let mut commands = vec![Command::SetWave(Waveform::Saw)];
        commands.extend(drag);
        assert_eq!(
            edit(AHD_FILE, &commands),
            AHD_FILE
                .replace("synth.SQUARE", "synth.SAW")
                .replace("volume = 0.8", "volume = 0.9")
        );
        commands.push(Command::Undo);
        assert_eq!(
            edit(AHD_FILE, &commands),
            AHD_FILE.replace("synth.SQUARE", "synth.SAW")
        );
        commands.push(Command::Undo);
        assert_eq!(edit(AHD_FILE, &commands), AHD_FILE);
        commands.push(Command::Undo);
        assert_eq!(edit(AHD_FILE, &commands), AHD_FILE);
    }

    #[test]
    fn a_gesture_that_changes_nothing_leaves_nothing_to_undo() {
        let commands = [
            Command::SetWave(Waveform::Saw),
            Command::Begin,
            Command::End,
            Command::Undo,
        ];
        assert_eq!(edit(AHD_FILE, &commands), AHD_FILE);
    }

    #[test]
    fn revert_goes_back_to_the_opened_file_and_can_be_undone() {
        let changes = [
            Command::SetWave(Waveform::Saw),
            Command::Set(Field::Decay, 300.0),
        ];
        let changed = edit(AHD_FILE, &changes);
        let mut commands = changes.to_vec();
        commands.push(Command::Revert);
        assert_eq!(edit(AHD_FILE, &commands), AHD_FILE);
        commands.push(Command::Undo);
        assert_eq!(edit(AHD_FILE, &commands), changed);
    }

    /// The document after `commands` on the patch in `text`.
    fn document(text: &str, commands: &[Command]) -> Document {
        let mut doc = Document::new(load(text).unwrap());
        for &c in commands {
            doc = apply(doc, c);
        }
        doc
    }

    #[test]
    fn randomize_is_deterministic_for_a_seed() {
        let a = edit(AHD_FILE, &[Command::Randomize(7)]);
        assert_eq!(a, edit(AHD_FILE, &[Command::Randomize(7)]));
        assert_ne!(a, edit(AHD_FILE, &[Command::Randomize(8)]));
        assert_ne!(a, AHD_FILE);
    }

    #[test]
    fn randomize_rolls_every_unlocked_field_and_the_wave() {
        let before = load(AHD_FILE).unwrap();
        let rolls: Vec<PatchDoc> = (0..20)
            .map(|seed| *document(AHD_FILE, &[Command::Randomize(seed)]).patch())
            .collect();
        for field in Field::ALL {
            let moved = rolls.iter().filter(|r| r.get(field) != before.get(field));
            assert!(moved.count() >= 10, "{field:?} rarely moves");
        }
        assert!(rolls.iter().filter(|r| r.wave != before.wave).count() >= 10);
    }

    #[test]
    fn randomize_rolls_the_envelope_shape_unless_it_is_locked() {
        let shapes = |setup: &[Command]| -> Vec<ModShape> {
            (0..30)
                .map(|seed| {
                    let mut commands = setup.to_vec();
                    commands.push(Command::Randomize(seed));
                    document(AHD_FILE, &commands).patch().shape
                })
                .collect()
        };
        let free = shapes(&[]);
        for shape in [ModShape::Ahd, ModShape::Adsr, ModShape::Drum] {
            assert!(free.contains(&shape), "{shape:?} never rolls");
        }
        let locked = shapes(&[Command::ToggleLock(Lock::Shape)]);
        assert!(locked.iter().all(|s| *s == ModShape::Ahd));
    }

    #[test]
    fn mutate_is_deterministic_for_a_seed() {
        let a = edit(AHD_FILE, &[Command::Mutate(7)]);
        assert_eq!(a, edit(AHD_FILE, &[Command::Mutate(7)]));
        assert_ne!(a, edit(AHD_FILE, &[Command::Mutate(8)]));
        assert_ne!(a, AHD_FILE);
    }

    #[test]
    fn mutate_only_nudges_each_field_along_its_sweep() {
        let before = load(AHD_FILE).unwrap();
        for seed in 0..50 {
            let after = *document(AHD_FILE, &[Command::Mutate(seed)]).patch();
            assert_eq!(after.wave, before.wave);
            assert_eq!(after.shape, before.shape);
            for field in Field::ALL {
                let scale = field.scale();
                let moved = (scale.to_n(after.get(field)) - scale.to_n(before.get(field))).abs();
                assert!(moved <= 0.1, "{field:?} moved {moved} with seed {seed}");
            }
        }
    }

    #[test]
    fn randomize_and_mutate_never_change_a_locked_field() {
        let before = load(AHD_FILE).unwrap();
        let locked = [Field::Freq, Field::Decay, Field::Slide];
        let mut setup: Vec<Command> = locked
            .iter()
            .map(|&f| Command::ToggleLock(Lock::Field(f)))
            .collect();
        setup.push(Command::ToggleLock(Lock::Wave));
        setup.push(Command::ToggleLock(Lock::Shape));
        for seed in 0..50 {
            for roll in [Command::Randomize(seed), Command::Mutate(seed)] {
                let mut commands = setup.clone();
                commands.extend([roll, roll, roll]);
                let after = *document(AHD_FILE, &commands).patch();
                assert_eq!(after.wave, before.wave, "{roll:?}");
                assert_eq!(after.shape, before.shape, "{roll:?}");
                for field in locked {
                    assert_eq!(after.get(field), before.get(field), "{field:?} {roll:?}");
                }
            }
        }
    }

    #[test]
    fn a_lock_toggles_and_shows_on_the_document() {
        let lock = Lock::Field(Field::Volume);
        let doc = document(AHD_FILE, &[Command::ToggleLock(lock)]);
        assert!(doc.is_locked(lock));
        assert!(!doc.is_locked(Lock::Wave));
        assert!(!doc.can_undo(), "a lock isn't a patch edit");
        let doc = apply(doc, Command::ToggleLock(lock));
        assert!(!doc.is_locked(lock));
    }

    #[test]
    fn locking_a_field_leaves_the_others_rolls_alone() {
        let free = *document(AHD_FILE, &[Command::Randomize(11)]).patch();
        let locked = *document(
            AHD_FILE,
            &[
                Command::ToggleLock(Lock::Field(Field::Param)),
                Command::Randomize(11),
            ],
        )
        .patch();
        for field in Field::ALL.into_iter().filter(|f| *f != Field::Param) {
            assert_eq!(locked.get(field), free.get(field), "{field:?}");
        }
    }

    #[test]
    fn randomize_mutate_and_presets_undo_in_one_step() {
        for command in [
            Command::Randomize(5),
            Command::Mutate(5),
            Command::Preset(Preset::Laser),
        ] {
            assert_eq!(edit(AHD_FILE, &[command, Command::Undo]), AHD_FILE);
        }
    }

    #[test]
    fn a_preset_replaces_the_whole_patch_even_locked_fields() {
        let doc = document(
            AHD_FILE,
            &[
                Command::ToggleLock(Lock::Field(Field::Freq)),
                Command::Preset(Preset::Jump),
            ],
        );
        assert_eq!(*doc.patch(), Preset::Jump.patch());
    }

    #[test]
    fn typed_values_parse_per_field() {
        assert_eq!(Field::Freq.parse("C#4"), Some(277.18));
        assert_eq!(Field::Freq.parse(" 440 "), Some(440.0));
        assert_eq!(Field::Volume.parse("0.25"), Some(0.25));
        assert_eq!(Field::Volume.parse("loud"), None);
        assert_eq!(Field::Attack.parse("C4"), None);
        assert_eq!(Field::Attack.parse("inf"), None);
    }

    #[test]
    fn every_field_resets_to_the_engine_default() {
        let doc = PatchDoc::default();
        for field in Field::ALL {
            assert_eq!(field.default_value(), doc.get(field), "{field:?}");
        }
        assert_eq!(Field::Freq.default_value(), 440.0);
    }
}
