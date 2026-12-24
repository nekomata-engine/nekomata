//! The palette editor tab (ADR 0035): a swatch for every slot of the
//! project's **palette**, each beside its **source slot**'s color, the
//! selected slot's hex field, its **encoders** (R, G and B or H, S and V,
//! and its **lightness**) and "Reset to source color", Add, Insert and
//! Delete for slots, and one cell of the sheet before and after the
//! palette edits ([`palette_preview`]). A greyscale view draws each
//! swatch as the grey of its lightness.
//! Dragging a swatch onto another moves it there; Shift+clicking one makes
//! a **color ramp** of the slots between it and the selected one. Every finished change
//! is saved to `palette/edits.lua` at once (with `sprites/edits.lua` when
//! slots move, its slot numbers following), and the running game
//! recolors on its live reload; `palette.png` is never written. The
//! document lives in
//! [`palette_doc`](super::palette_doc); this module only turns input into
//! its commands and draws it.
//!
//! Dropping a palette file (`.hex`, `.gpl`, `.pal`, `.txt`, `.png`) on
//! the window imports it by position: see
//! [`PaletteDoc::import`](super::palette_doc::PaletteDoc::import).
//!
//! Keys: C copies the selected slot's number, or its `gfx.COLOR_*` name
//! while the palette is Pico-8's; L turns the greyscale view on and off;
//! Alt+←/→ moves the selected slot one place; Ctrl+Z undoes.
//!
//! The tab's own chrome keeps the theme's colors whatever the palette is;
//! only the swatches show it.

use super::color_space::grey_of;
use super::encoder::{self, Action, Encoders, Entry, TextEntry};
use super::palette_dials::{Channel, Dials};
use super::palette_doc::{Command, PaletteEditor, format_hex, typed_hex};
use super::palette_preview::{self, Preview};
use super::{HINT_Y, PANEL_H, PANEL_W, PANEL_X, PANEL_Y, theme};
use crate::palette::COLOR_NAMES;
use sola_raylib::prelude::*;
use std::path::Path;

const SMALL: f32 = (crate::font::MONOGRAM_SIZE * 2) as f32;

/// The swatch grid, left of the selected slot's controls.
const GRID_TOP: f32 = PANEL_Y + 60.0;
const GRID_BOTTOM: f32 = HINT_Y - 16.0;
const GRID_LEFT: f32 = PANEL_X + 16.0;
const GRID_RIGHT: f32 = ART_X - 24.0;
const CELL_PAD: f32 = 6.0;
const LABEL_H: f32 = SMALL + 6.0;

/// The cell preview, between the grid and the selected slot's controls.
const ART_X: f32 = SIDE_X - 24.0 - palette_preview::WIDTH;
const ART_POS: Vector2 = Vector2::new(ART_X, GRID_TOP);
// The preview fits between the grid and the controls.
const _: () = assert!(GRID_RIGHT > GRID_LEFT + 200.0);
const _: () = assert!(GRID_TOP + palette_preview::HEIGHT < GRID_BOTTOM);

/// The selected slot's controls.
const SIDE_W: f32 = 360.0;
const SIDE_X: f32 = PANEL_X + PANEL_W - SIDE_W - 10.0;
const PREVIEW_Y: f32 = GRID_TOP + SMALL + 10.0;
const PREVIEW_H: f32 = 90.0;
const HEX_Y: f32 = PREVIEW_Y + PREVIEW_H + SMALL + 20.0;
const HEX_W: f32 = 120.0;
const FIELD_H: f32 = 30.0;
const KNOB_RADIUS: f32 = 34.0;
const KNOB_STEP: f32 = 90.0;
const KNOB_Y: f32 = HEX_Y + FIELD_H + 40.0 + KNOB_RADIUS;
const RESET_Y: f32 = KNOB_Y + KNOB_RADIUS + 2.0 * SMALL + 30.0;
/// The Add, Insert and Delete buttons, under "Reset to source color".
const SLOTS_Y: f32 = RESET_Y + FIELD_H + 16.0;
const WARNINGS_Y: f32 = SLOTS_Y + FIELD_H + 24.0;

/// The toast when slots moved: Lua code names slots by number.
const RENUMBERED: &str =
    "slot numbers moved: slot numbers in Lua code (cls(9), ...) now name different colors";

/// Which three channels the first encoders set, in the toggle's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Rgb,
    Hsv,
}

/// What a text box is typing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Hex,
    Channel(Channel),
}

pub(super) struct State {
    editor: PaletteEditor,
    /// The warnings about the files as last opened.
    warnings: Vec<String>,
    /// The selected slot, 1-based.
    selected: i32,
    /// Never saved, like `greyscale`.
    mode: Mode,
    /// Whether the swatches show each slot's **lightness** as a grey.
    greyscale: bool,
    encoders: Encoders<Channel>,
    entry: Option<TextEntry<Field>>,
    preview: Preview,
    /// The slot whose swatch is being dragged to a new place.
    dragging: Option<i32>,
}

impl State {
    pub(super) fn new(project: Option<&Path>, sprite_size: i32) -> Self {
        let (editor, warnings) = PaletteEditor::open(project);
        for warning in &warnings {
            crate::msg::warn!("{warning}");
        }
        State {
            editor,
            warnings,
            selected: 1,
            mode: Mode::Hsv,
            greyscale: false,
            encoders: Encoders::new(),
            entry: None,
            preview: Preview::new(sprite_size),
            dragging: None,
        }
    }

    /// **Live reload**: the sprite sheet or its cell edits changed (or
    /// first loaded), so the preview re-reads them.
    pub(super) fn sheet_reloaded(&mut self, vfs: &dyn crate::vfs::VirtualFs) {
        self.preview
            .set_sheet(palette_preview::SheetSource::read(vfs));
    }

    /// What the tab's encoders ask of the tools window: see [`encoder::Grip`].
    pub(super) fn grip(&self) -> encoder::Grip {
        self.encoders.grip()
    }

    /// Whether a text box takes the keys.
    pub(super) fn is_typing(&self) -> bool {
        self.entry.is_some()
    }

    /// The **palette** the game draws with, for the tabs that show it.
    pub(super) fn palette(&self) -> crate::palette::Palette {
        self.editor.doc().palette()
    }

    /// Whether a save changed the palette since the last call.
    pub(super) fn take_changed(&mut self) -> bool {
        self.editor.take_changed()
    }

    /// **Live reload**: a change to `palette.png`, the palette edits
    /// file or the cell edits file made outside the tab reopens them; the
    /// toast, if any.
    pub(super) fn poll(&mut self) -> Option<String> {
        let warnings = self.editor.poll()?;
        self.entry = None;
        self.keep_selection();
        self.warnings = warnings;
        Some(match self.warnings.first() {
            Some(warning) => format!("reopened the palette files: {warning}"),
            None => "the palette files changed on disk; reopened them".to_owned(),
        })
    }

    /// Keeps the selection on the palette.
    fn keep_selection(&mut self) {
        self.select(self.selected.clamp(1, self.slots().max(1)));
    }

    fn select(&mut self, slot: i32) {
        self.selected = slot;
        self.editor.select(slot);
    }

    fn slots(&self) -> i32 {
        self.editor.doc().palette().len() as i32
    }

    /// Runs `command`; the toast: a refusal, or the warning that slot
    /// numbers in code moved. The selection follows a moved slot and
    /// stays on the palette.
    fn run(&mut self, command: Command) -> Option<String> {
        if let Err(refusal) = self.editor.run(command) {
            return Some(refusal);
        }
        self.select(self.editor.doc().selected_after(command, self.selected));
        self.editor.take_renumbered().then(|| RENUMBERED.to_owned())
    }

    /// Imports the palette file dropped at `path` (ADR 0035); the toast.
    fn import(&mut self, path: &Path) -> String {
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into(),
        );
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().into_owned())
            .unwrap_or_default();
        let imported = std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| self.editor.import(&bytes, &ext));
        match imported {
            Err(refusal) => format!("{name}: {refusal}"),
            Ok(false) => format!("{name}: the palette already has its colors"),
            Ok(true) => {
                self.entry = None;
                self.keep_selection();
                let slots = self.slots();
                let imported = format!("imported {slots} colors from {name}");
                match self.editor.take_renumbered() {
                    true => format!("{imported}\n{RENUMBERED}"),
                    false => imported,
                }
            }
        }
    }

    /// Opens a text box for `field`, refused while the file is read-only.
    fn start_typing(&mut self, field: Field) -> Option<String> {
        let doc = self.editor.doc();
        if let Some(reason) = doc.read_only() {
            return Some(format!("read-only: {reason}"));
        }
        let color = doc.color(self.selected)?;
        let text = match field {
            Field::Hex => format_hex(color),
            Field::Channel(c) => c.shown(doc.dials(self.selected)?.get(c)),
        };
        self.entry = Some(TextEntry::new(field, &text));
        None
    }
}

/// How many swatch columns `count` slots take.
fn cols_for(count: usize) -> usize {
    match count {
        0..=16 => 4,
        17..=64 => 8,
        _ => 16,
    }
}

/// The grid cell of slot `slot` (1-based) among `count`.
fn cell_rect(slot: i32, count: usize) -> Rectangle {
    let cols = cols_for(count);
    let rows = count.div_ceil(cols).max(1);
    let i = slot as usize - 1;
    let cell_w = (GRID_RIGHT - GRID_LEFT) / cols as f32;
    let cell_h = (GRID_BOTTOM - GRID_TOP) / rows as f32;
    Rectangle::new(
        GRID_LEFT + (i % cols) as f32 * cell_w,
        GRID_TOP + (i / cols) as f32 * cell_h,
        cell_w,
        cell_h,
    )
}

/// Whether swatches among `count` have room for a label under them.
fn labelled(count: usize) -> bool {
    cols_for(count) <= 8
}

/// The swatch inside `cell`, above its label if it has one.
fn swatch_rect(cell: Rectangle, count: usize) -> Rectangle {
    let label = if labelled(count) { LABEL_H } else { 0.0 };
    Rectangle::new(
        cell.x + CELL_PAD,
        cell.y + CELL_PAD,
        cell.width - 2.0 * CELL_PAD,
        cell.height - 2.0 * CELL_PAD - label,
    )
}

/// The slot under `point`, if any.
fn slot_at(point: Vector2, count: usize) -> Option<i32> {
    (1..=count as i32).find(|&slot| cell_rect(slot, count).check_collision_point_rec(point))
}

/// Where the encoders sit: the three of `mode`, then the lightness.
fn knob_layout(mode: Mode) -> [(Channel, Vector2); 4] {
    let [a, b, c] = match mode {
        Mode::Rgb => Channel::RGB,
        Mode::Hsv => Channel::HSV,
    };
    let mut x = SIDE_X + KNOB_RADIUS + 10.0 - KNOB_STEP;
    [a, b, c, Channel::Lightness].map(|channel| {
        x += KNOB_STEP;
        (channel, Vector2::new(x, KNOB_Y))
    })
}

/// The first button of the RGB and HSV toggle, beside the hex field.
fn mode_rect() -> Rectangle {
    Rectangle::new(SIDE_X + 204.0, HEX_Y, 76.0, FIELD_H)
}

/// The greyscale view's button, under the cell preview, beside the grid.
fn greyscale_rect() -> Rectangle {
    let y = GRID_TOP + palette_preview::HEIGHT + 24.0;
    Rectangle::new(ART_X, y, palette_preview::WIDTH, FIELD_H + 6.0)
}

fn hex_rect() -> Rectangle {
    Rectangle::new(SIDE_X + 60.0, HEX_Y, HEX_W, FIELD_H)
}

fn reset_rect() -> Rectangle {
    Rectangle::new(SIDE_X, RESET_Y, 260.0, FIELD_H + 6.0)
}

/// The Add, Insert and Delete buttons, left to right.
fn slot_button_rects() -> [Rectangle; 3] {
    let w = (SIDE_W - 2.0 * 10.0) / 3.0;
    [0.0, 1.0, 2.0].map(|i| Rectangle::new(SIDE_X + i * (w + 10.0), SLOTS_Y, w, FIELD_H + 6.0))
}

/// An encoder's colour.
fn channel_color(channel: Channel) -> Color {
    match channel {
        Channel::R => Color::new(232, 72, 72, 255),
        Channel::G => Color::new(72, 200, 96, 255),
        Channel::B => Color::new(72, 132, 240, 255),
        Channel::H => Color::new(184, 112, 232, 255),
        Channel::S => Color::new(64, 192, 192, 255),
        Channel::V => Color::new(240, 160, 64, 255),
        Channel::Lightness => Color::new(224, 224, 224, 255),
    }
}

fn rgb((r, g, b): (u8, u8, u8)) -> Color {
    Color::new(r, g, b, 255)
}

/// The keys and mouse gestures no control names: the greyscale button
/// shows its own.
fn hint(pico8: bool, can_undo: bool) -> String {
    let copies = if pico8 { "gfx.COLOR_*" } else { "slot number" };
    let undo = if can_undo { "  ^Z undo" } else { "" };
    format!(
        "drag/alt+arrows: move  shift+click: ramp  C: copy {copies}  double-click type  RMB source{undo}"
    )
}

/// Turns clicks, the encoders, C, L and Ctrl+Z into commands; the toast, if
/// any.
pub(super) fn handle_input(rl: &mut RaylibHandle, state: &mut State) -> Option<String> {
    if rl.is_file_dropped() {
        let dropped = rl.load_dropped_files();
        if let Some(path) = crate::launcher::dropped_paths(&dropped).first() {
            return Some(state.import(path));
        }
    }
    if state.is_typing() {
        return None;
    }
    let ctrl = rl.is_key_down(KeyboardKey::KEY_LEFT_CONTROL)
        || rl.is_key_down(KeyboardKey::KEY_RIGHT_CONTROL);
    let mut toast = None;
    if ctrl && rl.is_key_pressed(KeyboardKey::KEY_Z) {
        toast = state.run(Command::Undo);
    }
    let alt =
        rl.is_key_down(KeyboardKey::KEY_LEFT_ALT) || rl.is_key_down(KeyboardKey::KEY_RIGHT_ALT);
    let pressed = |rl: &RaylibHandle, key| rl.is_key_pressed(key) || rl.is_key_pressed_repeat(key);
    if alt {
        let step = if pressed(rl, KeyboardKey::KEY_LEFT) {
            -1
        } else if pressed(rl, KeyboardKey::KEY_RIGHT) {
            1
        } else {
            0
        };
        if step != 0 && (1..=state.slots()).contains(&(state.selected + step)) {
            let slot = state.selected;
            toast = state.run(Command::Move {
                slot,
                to: slot + step,
            });
        }
    }
    if !ctrl && rl.is_key_pressed(KeyboardKey::KEY_C) {
        let snippet = state.editor.doc().snippet(state.selected);
        let msg = if rl.set_clipboard_text(&snippet).is_ok() {
            format!("copied {snippet}")
        } else {
            format!("{snippet} (clipboard unavailable)")
        };
        crate::msg::info!("{msg}");
        toast = Some(msg);
    }
    if !ctrl && rl.is_key_pressed(KeyboardKey::KEY_L) {
        state.greyscale = !state.greyscale;
    }
    let slot = state.selected;
    let layout = knob_layout(state.mode);
    for (channel, action) in state.encoders.update(rl, &layout, KNOB_RADIUS) {
        let command = match action {
            Action::Begin => Command::Begin,
            Action::Turn {
                travel, fine, snap, ..
            } => Command::Turn {
                slot,
                channel,
                travel,
                fine,
                snap,
            },
            Action::End => Command::End,
            // Right-click: the channel's source value, as reset does for
            // the whole color.
            Action::Reset => Command::ResetChannel { slot, channel },
            Action::Type => {
                toast = state.start_typing(Field::Channel(channel));
                continue;
            }
        };
        // A refused drag says why once, when it starts.
        if let Some(refusal) = state.run(command)
            && !matches!(command, Command::Turn { .. } | Command::End)
        {
            toast = Some(refusal);
        }
    }
    if state.encoders.dragging().is_none()
        && rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT)
    {
        let mouse = rl.get_mouse_position();
        let shift = rl.is_key_down(KeyboardKey::KEY_LEFT_SHIFT)
            || rl.is_key_down(KeyboardKey::KEY_RIGHT_SHIFT);
        // Only a swatch drags or ends a ramp; a pixel of the preview just
        // selects.
        if let Some(slot) = slot_at(mouse, state.slots() as usize) {
            if shift {
                toast = state.run(Command::Ramp {
                    from: state.selected,
                    to: slot,
                });
            } else {
                state.select(slot);
                state.dragging = Some(slot);
            }
        } else if let Some(slot) = palette_preview::slot_at(&state.preview, ART_POS, mouse) {
            state.select(slot);
        } else if hex_rect().check_collision_point_rec(mouse) {
            toast = state.start_typing(Field::Hex);
        }
    }
    // A swatch dropped on another moves there: one gesture.
    if rl.is_mouse_button_released(MouseButton::MOUSE_BUTTON_LEFT)
        && let Some(slot) = state.dragging.take()
        && let Some(to) = slot_at(rl.get_mouse_position(), state.slots() as usize)
        && to != slot
    {
        toast = state.run(Command::Move { slot, to });
    }
    toast
}

/// Draws the panel, the swatches, the selected slot's controls and an
/// open text box; the toast, if any.
pub(super) fn draw(d: &mut RaylibDrawHandle, font: &Font, state: &mut State) -> Option<String> {
    d.gui_panel(
        Rectangle::new(PANEL_X, PANEL_Y, PANEL_W, PANEL_H),
        "Palette editor",
    );
    let text = |d: &mut RaylibDrawHandle, s: &str, at: Vector2, color: Color| {
        d.draw_text_ex(font, s, at, SMALL, 0.0, color);
    };
    let centred = |s: &str, x: f32| x - font.measure_text(s, SMALL, 0.0).x / 2.0;

    let doc = state.editor.doc();
    state.preview.update(doc.source(), doc.slots());
    palette_preview::draw(d, font, &mut state.preview, ART_POS);
    let doc = state.editor.doc();
    let palette = doc.palette();
    let count = palette.len();
    let (intro, intro_color) = match doc.read_only() {
        Some(reason) => (
            format!("{} is read-only: {reason}", crate::palette_edits::FILE),
            theme::DANGER,
        ),
        None => (
            format!(
                "{count} slots in {}; palette.png is never written. Drop a palette file to import.",
                crate::palette_edits::FILE
            ),
            theme::TEXT,
        ),
    };
    text(
        d,
        &intro,
        Vector2::new(PANEL_X + 10.0, PANEL_Y + 30.0),
        intro_color,
    );

    // The swatches: the current color, with the source slot's color in a
    // band at the right (crossed out for a slot added with no source).
    let duplicates = doc.duplicates();
    let pico8 = doc.is_pico8();
    let mouse = d.get_mouse_position();
    for slot in 1..=count as i32 {
        let cell = cell_rect(slot, count);
        let swatch = swatch_rect(cell, count);
        let band_w = (swatch.width / 4.0).max(3.0);
        let current = Rectangle::new(swatch.x, swatch.y, swatch.width - band_w, swatch.height);
        let band = Rectangle::new(
            swatch.x + swatch.width - band_w,
            swatch.y,
            band_w,
            swatch.height,
        );
        let color = palette.lookup(slot);
        let color = if state.greyscale {
            rgb(grey_of((color.r, color.g, color.b)))
        } else {
            color
        };
        d.draw_rectangle_rec(current, color);
        match doc.source_color(slot) {
            Some(source) => d.draw_rectangle_rec(band, rgb(source)),
            None => {
                d.draw_rectangle_rec(band, theme::SURFACE);
                d.draw_line_ex(
                    Vector2::new(band.x, band.y + band.height),
                    Vector2::new(band.x + band.width, band.y),
                    1.0,
                    theme::TEXT_MUTED,
                );
            }
        }
        let duplicate = duplicates[slot as usize - 1];
        let drop_target = state.dragging.is_some_and(|from| from != slot)
            && cell.check_collision_point_rec(mouse);
        let (border, thickness) = if drop_target {
            (theme::ACCENT, 5.0)
        } else if slot == state.selected {
            (theme::SELECTION, 3.0)
        } else if cell.check_collision_point_rec(mouse) {
            (theme::ACCENT, 3.0)
        } else if duplicate {
            (theme::DANGER, 2.0)
        } else {
            (theme::BORDER, 1.0)
        };
        d.draw_rectangle_lines_ex(swatch, thickness, border);
        if duplicate {
            // A corner flag, which shows on a selected swatch too.
            let s = (swatch.width.min(swatch.height) / 4.0).clamp(4.0, 12.0);
            d.draw_triangle(
                Vector2::new(swatch.x, swatch.y),
                Vector2::new(swatch.x, swatch.y + s),
                Vector2::new(swatch.x + s, swatch.y),
                theme::DANGER,
            );
        }
        if labelled(count) {
            // The longest label that fits the cell.
            let dup = if duplicate { "  dup" } else { "" };
            let named = COLOR_NAMES
                .get(slot as usize - 1)
                .filter(|_| pico8 && cols_for(count) == 4)
                .map(|name| format!("{slot}  {name}{dup}"));
            let room = cell.width - 2.0 * CELL_PAD;
            let fits = |s: &String| font.measure_text(s, SMALL, 0.0).x <= room;
            let label = named
                .into_iter()
                .chain([format!("{slot}{dup}")])
                .find(fits)
                .unwrap_or_else(|| slot.to_string());
            let color = if duplicate {
                theme::DANGER
            } else {
                theme::TEXT
            };
            let at = Vector2::new(cell.x + CELL_PAD, cell.y + cell.height - LABEL_H + 2.0);
            text(d, &label, at, color);
        }
    }

    // The selected slot.
    let slot = state.selected;
    let current = doc.color(slot).unwrap_or_default();
    let source = doc.source_color(slot);
    let title = if duplicates.get(slot as usize - 1) == Some(&true) {
        format!("slot {slot}: another slot has its color")
    } else {
        format!("slot {slot}")
    };
    text(d, &title, Vector2::new(SIDE_X, GRID_TOP), theme::TEXT);
    let half = (SIDE_W - 20.0) / 2.0;
    let now_rect = Rectangle::new(SIDE_X, PREVIEW_Y, half, PREVIEW_H);
    let source_rect = Rectangle::new(SIDE_X + half + 20.0, PREVIEW_Y, half, PREVIEW_H);
    d.draw_rectangle_rec(now_rect, rgb(current));
    d.draw_rectangle_lines_ex(now_rect, 1.0, theme::BORDER);
    let below = PREVIEW_Y + PREVIEW_H + 4.0;
    text(d, "current", Vector2::new(SIDE_X, below), theme::TEXT_DIM);
    match source {
        Some(source) => {
            d.draw_rectangle_rec(source_rect, rgb(source));
            text(
                d,
                &format!("source {}", format_hex(source)),
                Vector2::new(source_rect.x, below),
                theme::TEXT_DIM,
            );
        }
        None => text(
            d,
            "added: no source pixels",
            Vector2::new(source_rect.x, below),
            theme::TEXT_DIM,
        ),
    }
    d.draw_rectangle_lines_ex(source_rect, 1.0, theme::BORDER);

    let enabled = doc.read_only().is_none();
    text(d, "hex", Vector2::new(SIDE_X, HEX_Y + 6.0), theme::TEXT_DIM);
    let hex = hex_rect();
    if state.entry.as_ref().is_none_or(|e| e.key != Field::Hex) {
        d.draw_rectangle_rec(hex, theme::SURFACE);
        let border = if enabled && hex.check_collision_point_rec(mouse) {
            theme::ACCENT
        } else {
            theme::BORDER
        };
        d.draw_rectangle_lines_ex(hex, 1.0, border);
        text(
            d,
            &format_hex(current),
            Vector2::new(hex.x + 8.0, hex.y + 6.0),
            theme::TEXT,
        );
    }

    let layout = knob_layout(state.mode);
    let dials = doc.dials(slot).unwrap_or_else(|| Dials::of(current));
    for (channel, c) in &layout {
        let value = dials.get(*channel);
        let n = channel.scale().to_n(value);
        encoder::draw(
            d,
            *c,
            KNOB_RADIUS,
            n,
            channel_color(*channel),
            enabled,
            false,
        );
        let y = c.y + KNOB_RADIUS + 10.0;
        let label = channel.label();
        text(
            d,
            label,
            Vector2::new(centred(label, c.x), y),
            theme::TEXT_DIM,
        );
        let shown = channel.shown(value);
        let at = Vector2::new(centred(&shown, c.x), y + SMALL + 2.0);
        text(d, &shown, at, theme::TEXT);
    }

    let mut mode = state.mode as i32;
    d.gui_toggle_group(mode_rect(), "RGB;HSV", &mut mode);
    if mode != state.mode as i32 {
        state.mode = if mode == 0 { Mode::Rgb } else { Mode::Hsv };
        // The box being typed in may belong to an encoder that just left.
        state.entry = None;
    }
    d.gui_toggle(greyscale_rect(), "Greyscale (L)", &mut state.greyscale);

    let mut toast = None;
    let recolored = source.is_some_and(|s| s != current);
    if !enabled || !recolored {
        d.gui_lock();
    }
    if d.gui_button(reset_rect(), "Reset to source color") {
        toast = state.run(Command::ResetColor(slot));
    }
    d.gui_unlock();

    if !enabled {
        d.gui_lock();
    }
    let [add, insert, delete] = slot_button_rects();
    if d.gui_button(add, "Add") {
        toast = state.run(Command::Add);
    }
    if d.gui_button(insert, "Insert") {
        toast = state.run(Command::Insert { after: slot });
    }
    if d.gui_button(delete, "Delete") {
        toast = state.run(Command::Delete(slot));
    }
    d.gui_unlock();

    let doc = state.editor.doc();
    let mut y = WARNINGS_Y;
    for warning in &state.warnings {
        text(d, warning, Vector2::new(SIDE_X, y), theme::DANGER);
        y += SMALL + 4.0;
    }

    text(
        d,
        &hint(doc.is_pico8(), doc.can_undo()),
        Vector2::new(PANEL_X + 10.0, HINT_Y),
        theme::TEXT_MUTED,
    );

    toast.or_else(|| draw_entry(d, state, &knob_layout(state.mode)))
}

/// Draws an open text box over its field, and sets the typed value once
/// it is committed; the toast, if any.
fn draw_entry(
    d: &mut RaylibDrawHandle,
    state: &mut State,
    layout: &[(Channel, Vector2)],
) -> Option<String> {
    let entry = state.entry.as_mut()?;
    let bounds = match entry.key {
        Field::Hex => hex_rect(),
        Field::Channel(channel) => {
            let c = layout
                .iter()
                .find(|(k, _)| *k == channel)
                .map_or(Vector2::zero(), |(_, c)| *c);
            Rectangle::new(c.x - 44.0, c.y + KNOB_RADIUS + 4.0, 88.0, FIELD_H)
        }
    };
    let typed = match entry.draw(d, bounds)? {
        Entry::Cancel => {
            state.entry = None;
            return None;
        }
        Entry::Commit(typed) => typed,
    };
    let field = entry.key;
    state.entry = None;
    let slot = state.selected;
    let command = match field {
        Field::Hex => typed_hex(&typed).map(|to| Command::Recolor { slot, to }),
        Field::Channel(channel) => {
            let set = |to| Command::SetChannel { slot, channel, to };
            channel.typed(&typed).map(set)
        }
    };
    match command {
        Ok(command) => state.run(command),
        Err(refusal) => Some(refusal),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_largest_palette_fits_the_grid_left_of_the_controls() {
        let last = cell_rect(256, 256);
        assert!(last.x + last.width <= GRID_RIGHT + 0.5);
        assert!(last.y + last.height <= GRID_BOTTOM + 0.5);
        assert!(swatch_rect(last, 256).height > 4.0);
        for count in [1, 16, 17, 64, 65, 256] {
            assert_eq!(
                slot_at(Vector2::new(GRID_LEFT + 1.0, GRID_TOP + 1.0), count),
                Some(1)
            );
        }
    }

    #[test]
    fn the_longest_hint_line_fits_the_panel() {
        let font = crate::font::bundled_for_measuring();
        for pico8 in [true, false] {
            let width = font.measure_text(&hint(pico8, true), SMALL, 0.0).x;
            assert!(width <= PANEL_W - 20.0, "{width}");
        }
    }

    #[test]
    fn the_controls_fit_the_panel() {
        for mode in [Mode::Rgb, Mode::Hsv] {
            let knobs = knob_layout(mode);
            assert!(knobs[0].1.x - KNOB_RADIUS >= SIDE_X);
            assert!(knobs[3].1.x + KNOB_RADIUS <= SIDE_X + SIDE_W);
            for pair in knobs.windows(2) {
                assert!(pair[1].1.x - pair[0].1.x > 2.0 * KNOB_RADIUS);
            }
        }
        // Two buttons, with raygui's gap between them.
        assert!(hex_rect().x + hex_rect().width < mode_rect().x);
        assert!(mode_rect().x + 2.0 * mode_rect().width + 4.0 <= SIDE_X + SIDE_W);
        assert!(greyscale_rect().y + greyscale_rect().height < GRID_BOTTOM);
        assert!(reset_rect().y + reset_rect().height < SLOTS_Y);
        let [_, _, delete] = slot_button_rects();
        assert!(delete.x + delete.width <= SIDE_X + SIDE_W);
        assert!(delete.y + delete.height < WARNINGS_Y);
        const { assert!(WARNINGS_Y + SMALL < HINT_Y) };
    }
}
