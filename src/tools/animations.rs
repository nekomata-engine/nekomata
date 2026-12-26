//! Animations tab (the **animation editor**): lists the project's
//! animation files (`animations/*.lua`), opens the selected one as an
//! animation [`Document`](anim_doc::Document) and shows it in the tracks layout
//! (`docs/research/animation-editor-ui.md`):
//!
//! - **Top band:** every animation in the file playing side by side from
//!   one preview clock, its animation events flashing as they fire, beside
//!   the transport (play/pause, restart, speed) and the whole-animation
//!   actions ("Undo", "Reverse", "Even out").
//! - **Rows:** one per animation, name and mode on the left, its frames as
//!   blocks on a shared ms ruler on the right ([`timeline`]), events as
//!   flags above their blocks, and a playhead. The wheel zooms the time
//!   axis; Shift+wheel scrolls it.
//! - **Drawer:** the sheet, with the selected animation's cells numbered
//!   in play order, and the file's text.
//!
//! The preview calls the animation core ([`crate::anim`]) directly, so it
//! plays exactly as the game does.
//!
//! Editing: picking sheet cells inserts frames into the selected row,
//! dragging a block's right edge retimes it, dragging a block onto another
//! moves it, Delete removes the selected frame, and double-clicking a
//! block or its flag edits its animation event. Clicking a row's mode
//! toggles loop/once, and its `ren`, `dup` and `del` rename, duplicate and
//! delete its animation; "+ Add" under the last row adds one, and "New
//! file" under the list creates an animation file with the next free name.
//! "Rename" and "Delete" under it rename the open file (keeping its undo
//! history) and delete it after a second click.
//! A duplicate or a new file starts out being renamed.
//! "Reverse" flips the selected animation's frames and "Even out" gives
//! them one duration at the frame rate picked beside it. Every finished
//! gesture is written to the file at once, as the instrument editor does, so a
//! game running in dev mode reloads it; Ctrl+Z undoes one gesture. The
//! files are handled by [`editor_file`](super::editor_file): a file that
//! isn't plain animation data opens read-only and refuses edits, saying
//! why, and one changed outside the editor is read again.

use super::anim_doc::{self, AnimationKind, Command};
use super::editor_file::{ConfirmDelete, EditorFiles, Event, plain_move_toast};
use super::encoder::{Entry, TextEntry};
use super::sheet_view::{self, Cell, Highlight, SheetEvent, SheetView};
use super::timeline::{self, Hit, Timeline};
use super::{HINT_Y, PANEL_H, PANEL_W, PANEL_X, PANEL_Y};
use crate::anim::{Animation, Mode};
use crate::tools::theme;
use sola_raylib::prelude::*;
use std::path::Path;

/// How long an animation event's name stays lit after it fires.
const FLASH_SECS: f32 = 0.4;
/// Preview speeds, as the transport's toggle group labels them.
const SPEEDS: [f64; 4] = [0.25, 0.5, 1.0, 2.0];
const SPEED_LABELS: &str = "0.25x;0.5x;1x;2x";
/// Index of 1x in [`SPEEDS`].
const NORMAL_SPEED: i32 = 2;
/// Two presses on the same block this close together (seconds) are a
/// double-click.
const DOUBLE_CLICK_SECS: f64 = 0.4;
/// The frame rates "Even out" offers: the ones pixel-art cycles use.
const FPS_PRESETS: [u32; 4] = [6, 8, 12, 24];
const FPS_LABELS: &str = "6;8;12;24";
/// Index of 8 fps in [`FPS_PRESETS`], the rate the tab opens with.
const DEFAULT_FPS_PRESET: i32 = 1;

const SMALL: f32 = (crate::font::MONOGRAM_SIZE * 2) as f32;
const TINY: f32 = crate::font::MONOGRAM_SIZE as f32;

const LIST_X: f32 = 30.0;
const LIST_Y: f32 = PANEL_Y + 60.0;
const LIST_W: f32 = 190.0;
/// A file button's height: "New file", and "Rename" and "Delete" in the
/// row under it, below the file list.
const NEW_FILE_H: f32 = 30.0;
const FILE_BUTTON_GAP: f32 = 6.0;
const LIST_H: f32 = HINT_Y - 10.0 - 2.0 * (NEW_FILE_H + FILE_BUTTON_GAP) - LIST_Y;
const NEW_FILE_Y: f32 = LIST_Y + LIST_H + FILE_BUTTON_GAP;
const FILE_ROW_Y: f32 = NEW_FILE_Y + NEW_FILE_H + FILE_BUTTON_GAP;
const FILE_BUTTON_W: f32 = (LIST_W - FILE_BUTTON_GAP) / 2.0;
/// The area right of the file list.
const AREA_X: f32 = LIST_X + LIST_W + 15.0;
const AREA_R: f32 = PANEL_X + PANEL_W - 10.0;

const BAND_Y: f32 = LIST_Y;
const PREVIEW_W: f32 = 90.0;
const PREVIEW_SPRITE: f32 = 56.0;
/// Each speed toggle, wide enough for "0.25x" inside its 1 px border.
const SPEED_W: f32 = 64.0;
/// raygui's gap between toggles in a group (`GROUP_PADDING`).
const SPEED_GAP: f32 = 2.0;
const TRANSPORT_W: f32 = SPEEDS.len() as f32 * (SPEED_W + SPEED_GAP) - SPEED_GAP;
const TRANSPORT_X: f32 = AREA_R - TRANSPORT_W;
/// The whole-animation actions (undo, reverse, even out), left
/// of the transport.
const ACTIONS_W: f32 = 200.0;
const ACTIONS_X: f32 = TRANSPORT_X - ACTIONS_W - 10.0;
const ACTION_H: f32 = 26.0;

const RULER_Y: f32 = BAND_Y + 92.0;
const RULER_H: f32 = 18.0;
const ROWS_Y: f32 = RULER_Y + RULER_H;
const ROW_H: f32 = 44.0;
/// Room above a block for its event flag.
const FLAG_H: f32 = 12.0;
const LABEL_W: f32 = 150.0;
/// The loop/once toggle under a row's name.
const MODE_W: f32 = 40.0;
/// The rename, duplicate and delete chips right of the mode toggle.
const CHIP_W: f32 = 29.0;
const CHIP_GAP: f32 = 3.0;
const TIME_X: f32 = AREA_X + LABEL_W;
const TIME_W: f32 = AREA_R - TIME_X;

const DRAWER_Y: f32 = 470.0;
const DRAWER_H: f32 = HINT_Y - 8.0 - DRAWER_Y;
const ROWS_H: f32 = DRAWER_Y - 8.0 - ROWS_Y;
const SHEET_W: f32 = 500.0;
const TEXT_X: f32 = AREA_X + SHEET_W + 10.0;
const TEXT_W: f32 = AREA_R - TEXT_X;
const TEXT_LINE_H: f32 = TINY + 2.0;

/// An animation event lit in the top band after it fired.
struct Flash {
    animation: usize,
    event: String,
    left: f32,
}

/// A mouse drag on a row, from press to release.
#[derive(Debug, Clone, Copy)]
enum Drag {
    /// Retiming `frame` by its right edge: one gesture, saved on release.
    Edge {
        animation: usize,
        frame: usize,
        start_ms: u32,
        press_x: f32,
    },
    /// Carrying `frame` to drop it on another block of the same row.
    Move { animation: usize, frame: usize },
}

/// What an open name box names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Naming {
    /// A new animation, added at the end.
    Add,
    /// Animation `.0`, renamed.
    Rename(usize),
    /// The open file, renamed.
    File,
}

/// A row control right of the mode toggle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowChip {
    Rename,
    Duplicate,
    Delete,
}

impl RowChip {
    const ALL: [RowChip; 3] = [RowChip::Rename, RowChip::Duplicate, RowChip::Delete];

    fn label(self) -> &'static str {
        match self {
            RowChip::Rename => "ren",
            RowChip::Duplicate => "dup",
            RowChip::Delete => "del",
        }
    }
}

/// The last press on a block, to tell a double-click.
#[derive(Debug, Clone, Copy)]
struct Press {
    animation: usize,
    frame: usize,
    at: f64,
}

pub(super) struct State {
    /// The animation files in the project's `animations/` folder, and the
    /// open one.
    files: EditorFiles<AnimationKind>,
    scroll: i32,
    focus: i32,
    /// The drawer's text: the Lua the editor writes for a document, or the
    /// file as it is when it opens read-only.
    lines: Vec<String>,
    timeline: Timeline,
    /// The preview clock, in seconds, shared by every animation.
    clock: f64,
    playing: bool,
    /// Index into [`SPEEDS`].
    speed: i32,
    flashes: Vec<Flash>,
    /// The selected row: its cells are numbered on the sheet, and picked
    /// cells go into it.
    selected: usize,
    /// The selected block in the selected row: picked cells are inserted
    /// after it, and Delete removes it.
    selected_frame: Option<usize>,
    drag: Option<Drag>,
    last_press: Option<Press>,
    /// The open animation-event text box, for (animation, frame).
    entry: Option<TextEntry<(usize, usize)>>,
    /// The open animation-name or file-name text box.
    naming: Option<TextEntry<Naming>>,
    /// The file Delete button's two-click confirmation.
    delete: ConfirmDelete,
    /// Index into [`FPS_PRESETS`]: the rate "Even out" sets.
    fps_preset: i32,
    /// Commands the raygui controls produced during the draw.
    pending: Vec<Command>,
    /// A message for the tools window's toast.
    toast: Option<String>,
    /// The first row shown, when there are more than fit.
    first_row: usize,
    /// The first line of the drawer's text shown.
    text_scroll: usize,
    sheet: SheetView,
}

impl State {
    /// `project_dir` is the project root; animation files live in its
    /// `animations/` folder. `sprite_size` is the project's cell size.
    pub fn new(project_dir: Option<&Path>, sprite_size: i32) -> Self {
        let dir = project_dir.map(|d| d.join("animations"));
        Self {
            files: EditorFiles::new(AnimationKind, dir),
            scroll: 0,
            focus: -1,
            lines: Vec::new(),
            timeline: Timeline::default(),
            clock: 0.0,
            playing: true,
            speed: NORMAL_SPEED,
            flashes: Vec::new(),
            selected: 0,
            selected_frame: None,
            drag: None,
            last_press: None,
            entry: None,
            naming: None,
            delete: ConfirmDelete::default(),
            fps_preset: DEFAULT_FPS_PRESET,
            pending: Vec::new(),
            toast: None,
            first_row: 0,
            text_scroll: 0,
            // Left-drag picks a run of cells; a click is a one-cell run.
            sheet: SheetView::new(
                Rectangle::new(AREA_X, DRAWER_Y, SHEET_W, DRAWER_H),
                sprite_size,
                MouseButton::MOUSE_BUTTON_LEFT,
            ),
        }
    }

    /// Opens animation file `name`, as picking it in the list does.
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

    /// `sprites.png` was reloaded at `sheet_w`×`sheet_h`. Zoom, pan and
    /// the selected animation stay; cells the new sheet lacks simply
    /// aren't highlighted.
    pub fn sheet_reloaded(&mut self, sheet_w: i32, sheet_h: i32) {
        self.sheet.sheet_reloaded(sheet_w, sheet_h);
    }

    /// True while an animation event's or an animation's name is being
    /// typed: the tools window then leaves Escape to this tab.
    pub(super) fn is_typing(&self) -> bool {
        self.entry.is_some() || self.naming.is_some()
    }

    /// Creates an animation file under the next free `anim_<n>` name, with
    /// one empty animation, opens it and starts renaming it, the box
    /// holding its whole name: Enter on it unchanged, or Escape, keeps the
    /// name.
    fn create_file(&mut self) {
        self.toast = Some(match self.files.create() {
            Ok(name) => {
                self.sync(0.0);
                self.naming = Some(TextEntry::new(Naming::File, &name));
                format!("new animation file {name}")
            }
            Err(reason) => reason,
        });
    }

    /// The file Delete button: the first press asks for a second, which
    /// deletes the open file within [`ConfirmDelete::SECS`] and opens the
    /// next one. There is no undo.
    fn press_delete(&mut self) {
        let name = match self.files.deletable() {
            Ok(name) => name,
            Err(reason) => {
                self.toast = Some(reason);
                return;
            }
        };
        if !self.delete.press() {
            self.toast = Some(format!(
                "click Delete again to delete animations/{name}.lua"
            ));
            return;
        }
        self.toast = Some(match self.files.delete() {
            Ok(_) => {
                self.sync(0.0);
                format!("deleted animations/{name}.lua")
            }
            Err(reason) => reason,
        });
    }

    /// Renames the open file to `animations/<new>.lua`, keeping its
    /// document and undo history. Returns the toast (none when the name is
    /// unchanged), or why it can't.
    fn rename_file(&mut self, new: &str) -> Result<Option<String>, String> {
        let old = self.files.open_name().unwrap_or_default().to_string();
        if new == old {
            return Ok(None);
        }
        self.files.rename(new)?;
        Ok(Some(plain_move_toast("animations", &old, new)))
    }

    /// Why the open document refuses `command`, if it does.
    fn refusal(&self, command: &Command) -> Option<String> {
        anim_doc::refusal(self.files.doc()?, command)
    }

    /// Runs `command`, then selects the animation it added or copied. A
    /// copy's rename opens too, holding its whole name: Enter on it
    /// unchanged, or Escape, keeps the name.
    fn perform(&mut self, command: Command) {
        let rows = self.animations().len();
        let select = match &command {
            Command::AddAnimation { .. } => Some(rows),
            Command::DuplicateAnimation { animation } => Some(animation + 1),
            _ => None,
        };
        let duplicates = matches!(command, Command::DuplicateAnimation { .. });
        let deletes = matches!(command, Command::DeleteAnimation { .. });
        if self.run(command) {
            if let Some(row) = select {
                self.select_row_in_view(row);
                if duplicates {
                    self.start_animation_rename(row);
                }
            }
            if deletes {
                self.selected_frame = None;
                let rows = self.animations().len();
                self.first_row = self.first_row.min(rows.saturating_sub(Self::rows_shown()));
            }
        }
    }

    /// Opens the name box on animation `row`, holding its whole name.
    fn start_animation_rename(&mut self, row: usize) {
        if let Some(named) = self.animations().get(row) {
            self.naming = Some(TextEntry::new(Naming::Rename(row), &named.name));
        }
    }

    /// Enter in the name box for `key`, holding `typed`: renames the file,
    /// or queues the animation's add or rename. A refused name opens the
    /// box again, so it can be fixed, and says why.
    fn commit_name(&mut self, key: Naming, typed: &str) {
        let name = typed.trim().to_string();
        let command = match key {
            Naming::Add => Command::AddAnimation { name },
            Naming::Rename(animation) => Command::RenameAnimation { animation, name },
            Naming::File => {
                match self.rename_file(&name) {
                    Ok(toast) => self.toast = toast.or(self.toast.take()),
                    Err(reason) => {
                        self.toast = Some(reason);
                        self.naming = Some(TextEntry::new(key, typed));
                    }
                }
                return;
            }
        };
        match self.refusal(&command) {
            Some(reason) => {
                self.toast = Some(reason);
                self.naming = Some(TextEntry::new(key, typed));
            }
            None => self.pending.push(command),
        }
    }

    /// Runs `command` through the open file ([`EditorFiles::run`]): saved
    /// once no gesture is open. A refusal (a read-only file's reason, or
    /// the document's), a failed write or an outside change saved over is
    /// the toast. Returns whether the document changed.
    fn run(&mut self, command: Command) -> bool {
        let outcome = self.files.run(command);
        if let Some(msg) = outcome.message(self.files.open_name().unwrap_or_default()) {
            self.toast = Some(msg);
        }
        let changed = outcome.changed();
        if changed {
            self.lines = self.file_lines();
            self.clamp_selection();
        }
        changed
    }

    /// The drawer's text for the open file.
    fn file_lines(&self) -> Vec<String> {
        match self.files.opened() {
            Some(Ok(doc)) => lines(&anim_doc::save(doc.file())),
            Some(Err(read_only)) => lines(&read_only.text),
            None => Vec::new(),
        }
    }

    /// Keeps the selected row and block inside the file after an edit.
    fn clamp_selection(&mut self) {
        let rows = self.animations().len();
        self.selected = self.selected.min(rows.saturating_sub(1));
        let frames = self
            .animations()
            .get(self.selected)
            .map_or(0, |n| n.animation.frames.len());
        if self.selected_frame.is_some_and(|f| f >= frames) {
            self.selected_frame = frames.checked_sub(1);
        }
    }

    /// Inserts a frame per sprite index after the selected block, or at
    /// the end of the selected row when no block is selected, and selects
    /// the last one so the next pick follows it.
    fn pick(&mut self, sprs: Vec<i64>) {
        if self.files.doc().is_some() && self.animations().is_empty() {
            self.toast = Some("this file has no animation to add frames to".into());
            return;
        }
        let animation = self.selected;
        let len = self
            .animations()
            .get(animation)
            .map_or(0, |n| n.animation.frames.len());
        let at = self.selected_frame.map_or(len, |f| f + 1);
        let count = sprs.len();
        if self.run(Command::InsertFrames {
            animation,
            at,
            sprs,
        }) {
            self.selected_frame = Some(at + count - 1);
        }
    }

    fn animations(&self) -> &[anim_doc::NamedAnimation] {
        self.files
            .doc()
            .map_or(&[], |doc| doc.file().animations.as_slice())
    }

    /// Advances the folder's rescan clock by `dt` and opens the picked
    /// file, or re-reads it when it changed outside the editor.
    fn sync(&mut self, dt: f32) {
        let event = self.files.poll(dt);
        if event == Event::Nothing {
            return;
        }
        if event != Event::Reread {
            // An armed delete was for the file that was open.
            self.delete.disarm();
        }
        self.lines = self.file_lines();
        self.flashes.clear();
        // A new document: no gesture or text box carries over.
        self.drag = None;
        self.entry = None;
        self.naming = None;
        self.last_press = None;
        if event != Event::Reread {
            // Another file: start its preview and views from the top. A
            // re-read of the same file keeps them.
            self.clock = 0.0;
            self.selected = 0;
            self.selected_frame = None;
            self.first_row = 0;
            self.text_scroll = 0;
        }
        self.clamp_selection();
    }

    /// Advances the preview clock by `dt` at the chosen speed and lights
    /// the animation events it crossed.
    fn advance(&mut self, dt: f32) {
        for flash in &mut self.flashes {
            flash.left -= dt;
        }
        self.flashes.retain(|f| f.left > 0.0);
        if !self.playing {
            return;
        }
        let speed = SPEEDS[self.speed.clamp(0, SPEEDS.len() as i32 - 1) as usize];
        let t0 = self.clock;
        let t1 = t0 + f64::from(dt) * speed;
        self.clock = t1;
        let mut fired = Vec::new();
        for (i, named) in self.animations().iter().enumerate() {
            // A preview frame never spans the cycle limit; if a stall
            // somehow did, flashing nothing for that frame is harmless.
            let events = named.animation.events_between(t0, t1).unwrap_or_default();
            for event in events {
                fired.push(Flash {
                    animation: i,
                    event: event.to_string(),
                    left: FLASH_SECS,
                });
            }
        }
        for flash in fired {
            self.flashes.retain(|f| f.animation != flash.animation);
            self.flashes.push(flash);
        }
    }

    fn restart(&mut self) {
        self.clock = 0.0;
        self.flashes.clear();
    }

    fn rows_shown() -> usize {
        (ROWS_H / ROW_H) as usize
    }

    /// Selects row `row` where it is. Another row's block selection doesn't
    /// carry over.
    fn select_row(&mut self, row: usize) {
        if row != self.selected {
            self.selected_frame = None;
        }
        self.selected = row;
    }

    /// Selects row `row` and scrolls it into view, for a selection that
    /// doesn't come from a click on the row.
    fn select_row_in_view(&mut self, row: usize) {
        self.select_row(row);
        // The last row brings the add row after it into view too.
        let shown = Self::rows_shown();
        let bottom = if row + 1 == self.animations().len() {
            row + 1
        } else {
            row
        };
        if row < self.first_row {
            self.first_row = row;
        } else if bottom >= self.first_row + shown {
            self.first_row = bottom + 1 - shown;
        }
    }
}

fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::to_string).collect()
}

fn inside(r: Rectangle, p: Vector2) -> bool {
    p.x >= r.x && p.x < r.x + r.width && p.y >= r.y && p.y < r.y + r.height
}

pub(super) fn handle_input(
    rl: &mut RaylibHandle,
    state: &mut State,
    texture: Option<&Texture2D>,
    dt: f32,
) -> Option<String> {
    let n = state.files.names().len();
    if n > 0 {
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
    if state.drag.is_none() {
        state.sync(dt);
    }
    if state.is_typing() {
        // A text box has the keyboard; the preview keeps playing.
        state.advance(dt);
        return state.toast.take();
    }

    if rl.is_key_pressed(KeyboardKey::KEY_P) {
        state.playing = !state.playing;
    }
    if rl.is_key_pressed(KeyboardKey::KEY_HOME) {
        state.restart();
    }
    let ctrl = rl.is_key_down(KeyboardKey::KEY_LEFT_CONTROL)
        || rl.is_key_down(KeyboardKey::KEY_RIGHT_CONTROL);
    let shift =
        rl.is_key_down(KeyboardKey::KEY_LEFT_SHIFT) || rl.is_key_down(KeyboardKey::KEY_RIGHT_SHIFT);
    if ctrl && rl.is_key_pressed(KeyboardKey::KEY_Z) && state.drag.is_none() {
        state.run(Command::Undo);
    }
    if (rl.is_key_pressed(KeyboardKey::KEY_DELETE) || rl.is_key_pressed(KeyboardKey::KEY_BACKSPACE))
        && state.drag.is_none()
        && let Some(frame) = state.selected_frame
    {
        state.run(Command::DeleteFrame {
            animation: state.selected,
            frame,
        });
    }
    let rows = state.animations().len();
    if rows > 0 && state.drag.is_none() {
        if rl.is_key_pressed(KeyboardKey::KEY_UP) {
            state.select_row_in_view(state.selected.saturating_sub(1));
        }
        if rl.is_key_pressed(KeyboardKey::KEY_DOWN) {
            state.select_row_in_view((state.selected + 1).min(rows - 1));
        }
    }

    let mouse = rl.get_mouse_position();
    if rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT) {
        press_table(state, mouse, rl.get_time());
    }
    drag_input(rl, state, mouse, shift);

    let wheel = rl.get_mouse_wheel_move();
    let time_rect = Rectangle::new(TIME_X, RULER_Y, TIME_W, RULER_H + ROWS_H);
    if wheel != 0.0 && inside(time_rect, mouse) {
        let shift = rl.is_key_down(KeyboardKey::KEY_LEFT_SHIFT)
            || rl.is_key_down(KeyboardKey::KEY_RIGHT_SHIFT);
        if shift {
            state.timeline.scroll = (state.timeline.scroll - wheel * 60.0).max(0.0);
        } else {
            state.timeline.zoom_at(wheel, mouse.x - TIME_X);
        }
    }
    let text_rect = Rectangle::new(TEXT_X, DRAWER_Y, TEXT_W, DRAWER_H);
    if wheel != 0.0 && inside(text_rect, mouse) {
        let lines = state.lines.len();
        let step = (-wheel * 3.0) as isize;
        state.text_scroll = state
            .text_scroll
            .saturating_add_signed(step)
            .min(lines.saturating_sub(1));
    }

    // Clicking a cell picks it; dragging across cells picks the run, in
    // drag order. Either is one gesture, so one undo step.
    if let Some(SheetEvent::Dragged { start, end }) = state.sheet.update(rl, texture, dt)
        && let Some(tex) = texture
    {
        let cols = state.sheet.cols(tex.width);
        let sprs = sheet_view::cell_run(start, end)
            .into_iter()
            .map(|cell| i64::from(cell.index(cols)))
            .collect();
        state.pick(sprs);
    }
    state.advance(dt);
    state.toast.take()
}

/// The table slot under `mouse`: a row, the add row after the last one, or
/// an empty slot past that. The strip at the table's bottom, too short for
/// another row, belongs to none.
fn slot_under(state: &State, mouse: Vector2) -> Option<usize> {
    let height = State::rows_shown() as f32 * ROW_H;
    let slots = Rectangle::new(AREA_X, ROWS_Y, AREA_R - AREA_X, height);
    inside(slots, mouse).then(|| state.first_row + ((mouse.y - ROWS_Y) / ROW_H) as usize)
}

/// A left press at `mouse`: on a row it selects the row and presses what is
/// under the mouse there, on "+ Add" it opens the new animation's name box,
/// and outside the table it does nothing.
fn press_table(state: &mut State, mouse: Vector2, now: f64) {
    let Some(row) = slot_under(state, mouse) else {
        return;
    };
    let rows = state.animations().len();
    let y = row_y(state, row);
    if row < rows {
        // The clicked row is already in view. Scrolling here would move
        // another row under the second press of a double-click.
        state.select_row(row);
        press_row(state, row, y, mouse, now);
    } else if row == rows && inside(add_rect(y), mouse) {
        state.naming = Some(TextEntry::new(Naming::Add, ""));
    }
}

/// A left press on row `row`, drawn at `y`: on a block's right edge it
/// starts a retime, on a block it selects it and starts a move (a second
/// press soon after opens its event's text box), on the mode toggle it flips
/// loop/once, on a chip it renames, duplicates or deletes the animation, and
/// elsewhere it clears the block selection.
fn press_row(state: &mut State, row: usize, y: f32, mouse: Vector2, now: f64) {
    if let Some(chip) = RowChip::ALL
        .into_iter()
        .find(|&c| inside(chip_rect(y, c), mouse))
    {
        state.last_press = None;
        match chip {
            RowChip::Rename => state.start_animation_rename(row),
            RowChip::Duplicate => state.perform(Command::DuplicateAnimation { animation: row }),
            RowChip::Delete => state.perform(Command::DeleteAnimation { animation: row }),
        }
        return;
    }
    if inside(mode_rect(y), mouse) {
        if let Some(mode) = state.animations().get(row).map(|n| n.animation.mode) {
            let mode = match mode {
                Mode::Loop => Mode::Once,
                Mode::Once => Mode::Loop,
            };
            state.run(Command::SetMode {
                animation: row,
                mode,
            });
        }
        return;
    }
    if mouse.x < TIME_X {
        return;
    }
    let Some(frames) = state
        .animations()
        .get(row)
        .map(|n| n.animation.frames.clone())
    else {
        return;
    };
    let x = mouse.x - TIME_X + state.timeline.scroll;
    match state.timeline.hit(&frames, x) {
        Some(Hit::Edge(frame)) => {
            let start_ms = frames[frame].ms;
            state.selected_frame = Some(frame);
            state.last_press = None;
            state.run(Command::Begin);
            state.drag = Some(Drag::Edge {
                animation: row,
                frame,
                start_ms,
                press_x: mouse.x,
            });
        }
        Some(Hit::Block(frame)) => {
            state.selected_frame = Some(frame);
            let double = state.last_press.is_some_and(|p| {
                p.animation == row && p.frame == frame && now - p.at < DOUBLE_CLICK_SECS
            });
            if double {
                let event = frames[frame].event.clone().unwrap_or_default();
                state.entry = Some(TextEntry::new((row, frame), &event));
                state.last_press = None;
                state.drag = None;
            } else {
                state.last_press = Some(Press {
                    animation: row,
                    frame,
                    at: now,
                });
                state.drag = Some(Drag::Move {
                    animation: row,
                    frame,
                });
            }
        }
        None => {
            state.selected_frame = None;
            state.last_press = None;
        }
    }
}

/// The mouse cursor the tab wants: a left-right resize arrow while the
/// mouse is over a block's right edge, where a press starts a retime, and
/// for the whole of an edge drag, even once the mouse runs ahead of the
/// edge. Anything else gets the default arrow.
pub(super) fn cursor(state: &State, mouse: Vector2) -> MouseCursor {
    let dragging_edge = matches!(state.drag, Some(Drag::Edge { .. }));
    if dragging_edge || (!state.is_typing() && state.drag.is_none() && edge_under(state, mouse)) {
        MouseCursor::MOUSE_CURSOR_RESIZE_EW
    } else {
        MouseCursor::MOUSE_CURSOR_DEFAULT
    }
}

/// Whether `mouse` is on a block's right edge, as `press_row` hit-tests it.
fn edge_under(state: &State, mouse: Vector2) -> bool {
    if mouse.x < TIME_X {
        return false;
    }
    let Some(named) = slot_under(state, mouse).and_then(|row| state.animations().get(row)) else {
        return false;
    };
    let x = mouse.x - TIME_X + state.timeline.scroll;
    matches!(
        state.timeline.hit(&named.animation.frames, x),
        Some(Hit::Edge(_))
    )
}

/// The drag in progress: an edge follows the mouse (snapped, Shift for
/// 1 ms) and is saved on release; a carried block drops onto the block
/// under the mouse on release.
fn drag_input(rl: &RaylibHandle, state: &mut State, mouse: Vector2, shift: bool) {
    let Some(drag) = state.drag else { return };
    let released = !rl.is_mouse_button_down(MouseButton::MOUSE_BUTTON_LEFT);
    match drag {
        Drag::Edge {
            animation,
            frame,
            start_ms,
            press_x,
        } => {
            let ms = state
                .timeline
                .edge_drag_ms(start_ms, mouse.x - press_x, shift);
            let current = state
                .animations()
                .get(animation)
                .and_then(|n| n.animation.frames.get(frame))
                .map(|f| f.ms);
            if current.is_some_and(|c| c != ms) {
                state.run(Command::SetMs {
                    animation,
                    frame,
                    ms,
                });
            }
            if released {
                state.drag = None;
                state.run(Command::End);
            }
        }
        Drag::Move { animation, frame } => {
            if !released {
                return;
            }
            state.drag = None;
            let Some(frames) = state
                .animations()
                .get(animation)
                .map(|n| &n.animation.frames)
            else {
                return;
            };
            let x = mouse.x - TIME_X + state.timeline.scroll;
            let target = match state.timeline.hit(frames, x) {
                Some(Hit::Block(to) | Hit::Edge(to)) => Some(to),
                // Dropped past the last block: move it last.
                None if x > 0.0 => Some(frames.len() - 1),
                None => None,
            };
            if let Some(to) = target.filter(|&to| to != frame) {
                state.last_press = None;
                if state.run(Command::MoveFrame {
                    animation,
                    from: frame,
                    to,
                }) {
                    state.selected_frame = Some(to);
                }
            }
        }
    }
}

/// The "+ Add" button in the table's last slot, at `y`.
fn add_rect(y: f32) -> Rectangle {
    Rectangle::new(AREA_X + 6.0, y + 6.0, LABEL_W - 12.0, ROW_H - 14.0)
}

/// The top of table slot `slot` (a row, or the add row after the last
/// one), as scrolled.
fn row_y(state: &State, slot: usize) -> f32 {
    ROWS_Y + slot.saturating_sub(state.first_row) as f32 * ROW_H
}

/// The loop/once toggle of the row at `y`.
fn mode_rect(y: f32) -> Rectangle {
    Rectangle::new(AREA_X + 6.0, y + 4.0 + SMALL, MODE_W, TINY + 2.0)
}

/// A row's rename, duplicate or delete chip, in the row at `y`.
fn chip_rect(y: f32, chip: RowChip) -> Rectangle {
    let mode = mode_rect(y);
    let i = RowChip::ALL.iter().position(|&c| c == chip).unwrap_or(0) as f32;
    Rectangle::new(
        mode.x + mode.width + CHIP_GAP + i * (CHIP_W + CHIP_GAP),
        mode.y,
        CHIP_W,
        mode.height,
    )
}

/// Runs the commands the raygui controls produced during [`draw`], and
/// picks up a mouse selection made in the file list.
pub(super) fn after_draw(state: &mut State) {
    for command in std::mem::take(&mut state.pending) {
        state.perform(command);
    }
    if state.drag.is_none() {
        state.sync(0.0);
    }
}

pub(super) fn draw(
    d: &mut RaylibDrawHandle,
    font: &Font,
    state: &mut State,
    texture: Option<&Texture2D>,
) {
    let text = |d: &mut RaylibDrawHandle, s: &str, x: f32, y: f32, color: Color| {
        d.draw_text_ex(font, s, Vector2::new(x, y), SMALL, 0.0, color);
    };

    d.gui_panel(
        Rectangle::new(PANEL_X, PANEL_Y, PANEL_W, PANEL_H),
        "Animations",
    );
    let dir_line = match state.files.dir() {
        Some(dir) => format!("animations: {}", dir.display()),
        None => "no project. Run `nekomata tools path/to/project`.".into(),
    };
    text(d, &dir_line, 30.0, PANEL_Y + 30.0, theme::TEXT_DIM);

    let mut active = state.files.picked().map_or(-1, |i| i as i32);
    d.gui_list_view_ex(
        Rectangle::new(LIST_X, LIST_Y, LIST_W, LIST_H),
        state.files.names().iter(),
        &mut state.scroll,
        &mut active,
        &mut state.focus,
    );
    state.files.pick(usize::try_from(active).ok());
    if state.files.names().is_empty() {
        text(
            d,
            "no .lua files found",
            LIST_X + 10.0,
            LIST_Y + 20.0,
            theme::TEXT_MUTED,
        );
    }

    match state.files.opened() {
        None => text(
            d,
            "select an animation file",
            AREA_X,
            BAND_Y,
            theme::TEXT_MUTED,
        ),
        Some(Err(read_only)) => {
            let reason = read_only.reason.clone();
            text(
                d,
                "read-only: this file isn't plain animation data.",
                AREA_X,
                BAND_Y,
                theme::DANGER,
            );
            text(d, &reason, AREA_X, BAND_Y + 26.0, theme::DANGER);
            text(
                d,
                "The editor won't change it, so your code stays as written.",
                AREA_X,
                BAND_Y + 52.0,
                theme::TEXT_DIM,
            );
        }
        Some(Ok(_)) => {
            draw_band(d, font, state, texture);
            draw_actions(d, font, state);
            draw_rows(d, font, state, texture);
        }
    }
    if state.files.dir().is_none() {
        d.gui_disable();
    }
    if d.gui_button(
        Rectangle::new(LIST_X, NEW_FILE_Y, LIST_W, NEW_FILE_H),
        "New file",
    ) {
        state.create_file();
    }
    d.gui_enable();
    draw_file_buttons(d, state);
    if state.files.is_open() {
        draw_drawer(d, font, state, texture);
    }
    draw_entry(d, state);
    draw_naming(d, font, state);

    for (i, hint) in [
        "PgUp/Dn file  up/down row  P play  Home restart  wheel zoom  shift+wheel scroll  \
         click/drag sheet cells: add frames",
        "drag block edge: retime (shift: 1 ms)  drag block: move  double-click block: event  \
         Del: delete frame  click loop/once: mode  ren/dup/del: animation  ctrl+Z: undo",
    ]
    .into_iter()
    .enumerate()
    {
        d.draw_text_ex(
            font,
            hint,
            Vector2::new(30.0, HINT_Y + i as f32 * (TINY + 1.0)),
            TINY,
            0.0,
            theme::TEXT_MUTED,
        );
    }
}

/// The whole-animation actions beside the transport: undo, reverse the
/// selected animation, and even out its frames at a preset frame rate.
fn draw_actions(d: &mut RaylibDrawHandle, font: &Font, state: &mut State) {
    let Some(doc) = state.files.doc() else {
        return;
    };
    let can_undo = doc.can_undo();
    let has_row = !state.animations().is_empty();
    let row = |i: f32| BAND_Y + i * (ACTION_H + 6.0);

    if !can_undo {
        d.gui_disable();
    }
    let [undo] = action_row(&[]);
    if d.gui_button(undo.at(row(0.0)), "Undo") {
        state.pending.push(Command::Undo);
    }
    d.gui_enable();

    if !has_row {
        d.gui_disable();
    }
    // Pick a frame rate, then "Even out" gives every frame of the selected
    // animation the same duration at that rate: 8 fps is 125 ms a frame.
    let fps = fps_row();
    d.gui_toggle_group(fps.toggle.at(row(1.0)), FPS_LABELS, &mut state.fps_preset);
    d.draw_text_ex(
        font,
        "fps",
        Vector2::new(fps.caption.x, row(1.0) + (ACTION_H - SMALL) * 0.5),
        SMALL,
        0.0,
        theme::TEXT_DIM,
    );
    let [reverse, even] = action_row(&[REVERSE_W]);
    if d.gui_button(reverse.at(row(2.0)), "Reverse") {
        state.pending.push(Command::Reverse {
            animation: state.selected,
        });
    }
    if d.gui_button(even.at(row(2.0)), "Even out") {
        let preset = state.fps_preset.clamp(0, FPS_PRESETS.len() as i32 - 1) as usize;
        state.pending.push(Command::SetFps {
            animation: state.selected,
            fps: FPS_PRESETS[preset],
        });
    }
    d.gui_enable();
}

const REVERSE_W: f32 = 90.0;
/// The "fps" caption after the frame-rate toggles.
const FPS_CAPTION_W: f32 = 40.0;
const ACTION_GAP: f32 = 6.0;

/// A button's span across the actions column.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Span {
    x: f32,
    w: f32,
}

impl Span {
    fn at(self, y: f32) -> Rectangle {
        Rectangle::new(self.x, y, self.w, ACTION_H)
    }
}

/// One row of the actions column: buttons of the given widths, left to
/// right, and a last one taking what's left.
fn action_row<const N: usize>(widths: &[f32]) -> [Span; N] {
    let mut x = ACTIONS_X;
    std::array::from_fn(|i| {
        let w = widths.get(i).copied().unwrap_or(ACTIONS_X + ACTIONS_W - x);
        let span = Span { x, w };
        x += w + ACTION_GAP;
        span
    })
}

/// The frame-rate row: one toggle per preset (raygui lays them out from
/// the first one's span, 2 px apart), then the "fps" caption.
struct FpsRow {
    toggle: Span,
    caption: Span,
}

fn fps_row() -> FpsRow {
    let n = FPS_PRESETS.len() as f32;
    let toggles_w = ACTIONS_W - ACTION_GAP - FPS_CAPTION_W;
    let toggle_w = ((toggles_w - (n - 1.0) * SPEED_GAP) / n).floor();
    let caption_x = ACTIONS_X + n * (toggle_w + SPEED_GAP) - SPEED_GAP + ACTION_GAP;
    FpsRow {
        toggle: Span {
            x: ACTIONS_X,
            w: toggle_w,
        },
        caption: Span {
            x: caption_x,
            w: ACTIONS_X + ACTIONS_W - caption_x,
        },
    }
}

/// The animation-event text box over the block being edited. Enter sets
/// the event (empty clears it); Escape or a click away cancels.
fn draw_entry(d: &mut RaylibDrawHandle, state: &mut State) {
    let Some(mut entry) = state.entry.take() else {
        return;
    };
    let (animation, frame) = entry.key;
    let row = animation.saturating_sub(state.first_row) as f32;
    let x = state
        .animations()
        .get(animation)
        .and_then(|n| {
            state
                .timeline
                .blocks(&n.animation.frames)
                .get(frame)
                .copied()
        })
        .map_or(TIME_X, |b| TIME_X + b.x - state.timeline.scroll)
        .clamp(TIME_X, AREA_R - 200.0);
    let bounds = Rectangle::new(x, ROWS_Y + row * ROW_H + 4.0, 200.0, 30.0);
    match entry.draw(d, bounds) {
        None => state.entry = Some(entry),
        Some(Entry::Cancel) => {}
        Some(Entry::Commit(typed)) => {
            state.pending.push(Command::SetEvent {
                animation,
                frame,
                event: Some(typed),
            });
        }
    }
}

/// "Rename" and "Delete" under "New file", for the open file: a
/// read-only file can be renamed and deleted too. Delete reads "Delete?"
/// while it waits for the second click. Neither is there while the file's
/// name box is open: it covers them, and a click in it would press them.
fn draw_file_buttons(d: &mut RaylibDrawHandle, state: &mut State) {
    if state.naming.as_ref().is_some_and(|n| n.key == Naming::File) {
        return;
    }
    let Some(name) = state.files.open_name().map(str::to_string) else {
        d.gui_disable();
        d.gui_button(file_button(0), "Rename");
        d.gui_button(file_button(1), "Delete");
        d.gui_enable();
        return;
    };
    if d.gui_button(file_button(0), "Rename") {
        state.naming = Some(TextEntry::new(Naming::File, &name));
    }
    let label = if state.delete.is_armed() {
        "Delete?"
    } else {
        "Delete"
    };
    if d.gui_button(file_button(1), label) {
        state.press_delete();
    }
}

/// File button `i` (0 Rename, 1 Delete) in the row under "New file".
fn file_button(i: usize) -> Rectangle {
    Rectangle::new(
        LIST_X + i as f32 * (FILE_BUTTON_W + FILE_BUTTON_GAP),
        FILE_ROW_Y,
        FILE_BUTTON_W,
        NEW_FILE_H,
    )
}

/// The name text box: over the add row when adding an animation, over the
/// row's name when renaming one, and over the file buttons when renaming
/// the file. Enter commits; a refused name keeps the box open and says
/// why. Escape or a click away cancels.
fn draw_naming(d: &mut RaylibDrawHandle, font: &Font, state: &mut State) {
    let Some(mut entry) = state.naming.take() else {
        return;
    };
    let bounds = match entry.key {
        // Exactly where the "+ Add" button was, wider for a long name.
        Naming::Add => {
            let add = add_rect(row_y(state, state.animations().len()));
            Rectangle::new(add.x, add.y, add.width + 64.0, add.height)
        }
        Naming::Rename(row) => {
            let y = ROWS_Y + row.saturating_sub(state.first_row) as f32 * ROW_H;
            Rectangle::new(AREA_X + 2.0, y + 2.0, LABEL_W + 60.0, 30.0)
        }
        Naming::File => Rectangle::new(LIST_X, FILE_ROW_Y, LIST_W, NEW_FILE_H),
    };
    let closed = entry.draw(d, bounds);
    // raygui shows no label, so say what the box is for and how to leave it.
    let text_y = |size: f32| bounds.y + (bounds.height - size) * 0.5;
    if entry.is_empty() {
        d.draw_text_ex(
            font,
            if entry.key == Naming::File {
                "file name"
            } else {
                "animation name"
            },
            Vector2::new(bounds.x + 10.0, text_y(SMALL)),
            SMALL,
            0.0,
            theme::TEXT_MUTED,
        );
    }
    let hint = match entry.key {
        Naming::Add => "Enter: add  Esc: cancel",
        Naming::Rename(_) | Naming::File => "Enter: rename  Esc: cancel",
    };
    // The file box fills the list's width: its hint goes above "New
    // file", at the foot of the list.
    let hint_at = if entry.key == Naming::File {
        Vector2::new(bounds.x + 4.0, NEW_FILE_Y - TINY - 4.0)
    } else {
        Vector2::new(bounds.x + bounds.width + 8.0, text_y(TINY))
    };
    d.draw_text_ex(font, hint, hint_at, TINY, 0.0, theme::TEXT_DIM);
    match closed {
        None => state.naming = Some(entry),
        Some(Entry::Cancel) => {}
        Some(Entry::Commit(typed)) => state.commit_name(entry.key, &typed),
    }
}

/// The **sprite sheet** as drawing sees it: its texture, once loaded, and
/// the project's cell size.
#[derive(Clone, Copy)]
struct Sprites<'a> {
    texture: Option<&'a Texture2D>,
    sprite_size: i32,
}

/// The sprite `spr` from the sheet, fitted into `dest`.
fn draw_sprite<D: RaylibDraw>(d: &mut D, sprites: Sprites, spr: i64, dest: Rectangle) {
    let Sprites {
        texture,
        sprite_size,
    } = sprites;
    let Some(tex) = texture else { return };
    if sprite_size <= 0 {
        return;
    }
    let cols = tex.width / sprite_size;
    let Some(cell) = Cell::from_index(spr, cols) else {
        return;
    };
    if cell.row >= tex.height / sprite_size {
        return;
    }
    let sz = sprite_size as f32;
    d.draw_texture_pro(
        tex,
        Rectangle::new(cell.col as f32 * sz, cell.row as f32 * sz, sz, sz),
        pixel_perfect_fit(sz, dest),
        Vector2::zero(),
        0.0,
        Color::WHITE,
    );
}

/// Where a `size`-pixel sprite draws inside `dest`: at the largest whole
/// scale that fits, centered on whole pixels, so every sprite pixel comes
/// out the same size. Only a box smaller than the sprite shrinks it to fit.
fn pixel_perfect_fit(size: f32, dest: Rectangle) -> Rectangle {
    let room = dest.width.min(dest.height);
    let scale = (room / size).floor();
    let side = if scale >= 1.0 { size * scale } else { room };
    Rectangle::new(
        (dest.x + (dest.width - side) / 2.0).floor(),
        (dest.y + (dest.height - side) / 2.0).floor(),
        side,
        side,
    )
}

/// Every animation playing side by side, and the transport.
fn draw_band(
    d: &mut RaylibDrawHandle,
    font: &Font,
    state: &mut State,
    texture: Option<&Texture2D>,
) {
    let sprites = Sprites {
        texture,
        sprite_size: state.sheet.sprite_size,
    };
    let t = state.clock;
    let shown = ((ACTIONS_X - AREA_X) / PREVIEW_W) as usize;
    for (i, named) in state.animations().iter().enumerate().take(shown) {
        let x = AREA_X + i as f32 * PREVIEW_W;
        let box_ = Rectangle::new(x, BAND_Y, PREVIEW_SPRITE, PREVIEW_SPRITE);
        d.draw_rectangle_rec(box_, theme::BG);
        let border = if i == state.selected {
            theme::ACCENT
        } else {
            theme::BORDER
        };
        d.draw_rectangle_lines_ex(box_, 1.0, border);
        if let Some(frame) = named.animation.frame_at(t) {
            draw_sprite(d, sprites, frame.spr, box_);
        }
        let label = fit(font, &named.name, PREVIEW_W - 6.0, TINY);
        d.draw_text_ex(
            font,
            &label,
            Vector2::new(x, BAND_Y + PREVIEW_SPRITE + 2.0),
            TINY,
            0.0,
            theme::TEXT,
        );
        if let Some(flash) = state.flashes.iter().find(|f| f.animation == i) {
            let label = fit(font, &flash.event, PREVIEW_W - 6.0, TINY);
            d.draw_text_ex(
                font,
                &label,
                Vector2::new(x, BAND_Y + PREVIEW_SPRITE + 4.0 + TINY),
                TINY,
                0.0,
                theme::ACCENT,
            );
        }
    }

    let label = if state.playing { "Pause" } else { "Play" };
    if d.gui_button(Rectangle::new(TRANSPORT_X, BAND_Y, 110.0, 30.0), label) {
        state.playing = !state.playing;
    }
    if d.gui_button(
        Rectangle::new(TRANSPORT_X + 120.0, BAND_Y, TRANSPORT_W - 120.0, 30.0),
        "Restart",
    ) {
        state.restart();
    }
    d.gui_toggle_group(
        Rectangle::new(TRANSPORT_X, BAND_Y + 38.0, SPEED_W, 28.0),
        SPEED_LABELS,
        &mut state.speed,
    );
    d.draw_text_ex(
        font,
        &pass_label(
            state.animations().get(state.selected).map(|n| &n.animation),
            state.clock,
        ),
        Vector2::new(TRANSPORT_X, BAND_Y + 70.0),
        TINY,
        0.0,
        theme::TEXT_DIM,
    );
}

/// The transport's time readout: how far the selected animation is into
/// its current pass, out of its length. It wraps with a `loop` animation
/// and stops at the end of a `once` one, unlike the shared preview clock.
fn pass_label(animation: Option<&Animation>, clock: f64) -> String {
    match animation.and_then(|a| Some((a.pass_ms(clock)?, a.total_ms()))) {
        Some((ms, total)) => format!("{:.0} / {total} ms", ms.floor()),
        None => "no frames".to_string(),
    }
}

/// The ruler and one row per animation: blocks, event flags, playhead.
fn draw_rows(d: &mut RaylibDrawHandle, font: &Font, state: &State, texture: Option<&Texture2D>) {
    let tl = state.timeline;
    let sprites = Sprites {
        texture,
        sprite_size: state.sheet.sprite_size,
    };
    {
        let mut clip = d.begin_scissor_mode(
            TIME_X as i32,
            RULER_Y as i32,
            TIME_W as i32,
            (RULER_H + ROWS_H) as i32,
        );
        draw_ruler(&mut clip, font, tl);
    }
    let animations = state.animations();
    let end = animations.len().min(state.first_row + State::rows_shown());
    for (i, named) in animations
        .iter()
        .enumerate()
        .take(end)
        .skip(state.first_row)
    {
        let y = ROWS_Y + (i - state.first_row) as f32 * ROW_H;
        let row = Rectangle::new(AREA_X, y, AREA_R - AREA_X, ROW_H - 2.0);
        // The selected row stands out three ways: a raised fill, an accent
        // bar down its left edge, and a bright name (others are dimmed).
        let selected = i == state.selected;
        let (bg, name_color) = if selected {
            (theme::SURFACE_HIGH, theme::TEXT)
        } else {
            (theme::BG, theme::TEXT_DIM)
        };
        d.draw_rectangle_rec(row, bg);
        if selected {
            d.draw_rectangle_rec(Rectangle::new(row.x, row.y, 3.0, row.height), theme::ACCENT);
        }
        let name = fit(font, &named.name, LABEL_W - 10.0, SMALL);
        d.draw_text_ex(
            font,
            &name,
            Vector2::new(AREA_X + 6.0, y + 2.0),
            SMALL,
            0.0,
            name_color,
        );
        let mode = match named.animation.mode {
            Mode::Loop => "loop",
            Mode::Once => "once",
        };
        // The mode toggle: click to switch loop/once.
        let chip = mode_rect(y);
        d.draw_rectangle_rec(chip, theme::SURFACE);
        d.draw_rectangle_lines_ex(chip, 1.0, theme::BORDER);
        d.draw_text_ex(
            font,
            mode,
            Vector2::new(chip.x + 4.0, chip.y + 1.0),
            TINY,
            0.0,
            theme::TEXT_DIM,
        );
        for control in RowChip::ALL {
            let r = chip_rect(y, control);
            d.draw_rectangle_rec(r, theme::SURFACE);
            d.draw_rectangle_lines_ex(r, 1.0, theme::BORDER);
            let color = match control {
                RowChip::Delete if animations.len() == 1 => theme::TEXT_MUTED,
                RowChip::Delete => theme::DANGER,
                _ => theme::TEXT_DIM,
            };
            d.draw_text_ex(
                font,
                control.label(),
                Vector2::new(r.x + 4.0, r.y + 1.0),
                TINY,
                0.0,
                color,
            );
        }
        let selected_frame = if i == state.selected {
            state.selected_frame
        } else {
            None
        };
        let mut clip = d.begin_scissor_mode(TIME_X as i32, y as i32, TIME_W as i32, ROW_H as i32);
        draw_track(
            &mut clip,
            font,
            tl,
            state.clock,
            sprites,
            Track {
                animation: &named.animation,
                y,
                selected_frame,
            },
        );
    }
    // The add row after the last animation, when it's scrolled into view.
    let slot = animations.len();
    if slot >= state.first_row && slot - state.first_row < State::rows_shown() {
        let y = row_y(state, slot);
        if state.naming.as_ref().is_none_or(|n| n.key != Naming::Add) {
            d.gui_button(add_rect(y), "+ Add");
        }
        if animations.is_empty() {
            d.draw_text_ex(
                font,
                "this file has no animations",
                Vector2::new(TIME_X + 6.0, y + (ROW_H - SMALL) * 0.5),
                SMALL,
                0.0,
                theme::TEXT_MUTED,
            );
        }
    }
}

/// Ms ticks along the top of the time area, spaced at least 60 px apart.
fn draw_ruler<D: RaylibDraw>(d: &mut D, font: &Font, tl: Timeline) {
    const STEPS: [f64; 10] = [
        10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0,
    ];
    let step = STEPS
        .into_iter()
        .find(|&s| tl.ms_to_px(s) >= 60.0)
        .unwrap_or(10000.0);
    let first = (tl.px_to_ms(tl.scroll) / step).floor() as i64;
    let last = (tl.px_to_ms(tl.scroll + TIME_W) / step).ceil() as i64;
    for k in first.max(0)..=last {
        let ms = k as f64 * step;
        let x = TIME_X + tl.ms_to_px(ms) - tl.scroll;
        d.draw_line_ex(
            Vector2::new(x, RULER_Y + RULER_H - 6.0),
            Vector2::new(x, RULER_Y + RULER_H),
            1.0,
            theme::TEXT_MUTED,
        );
        d.draw_text_ex(
            font,
            &format!("{ms}"),
            Vector2::new(x + 2.0, RULER_Y),
            TINY,
            0.0,
            theme::TEXT_MUTED,
        );
    }
}

/// One row of the tracks: the animation, the row's top `y`, and the
/// selected block if the row is the selected animation.
struct Track<'a> {
    animation: &'a Animation,
    y: f32,
    selected_frame: Option<usize>,
}

/// One animation's blocks, event flags and playhead, in its row.
fn draw_track<D: RaylibDraw>(
    d: &mut D,
    font: &Font,
    tl: Timeline,
    clock: f64,
    sprites: Sprites,
    track: Track,
) {
    let Track {
        animation,
        y,
        selected_frame,
    } = track;
    let origin = TIME_X - tl.scroll;
    let block_y = y + FLAG_H;
    let block_h = ROW_H - FLAG_H - 4.0;
    let showing = animation.frame_at(clock);
    for (i, (frame, block)) in animation
        .frames
        .iter()
        .zip(tl.blocks(&animation.frames))
        .enumerate()
    {
        let r = Rectangle::new(origin + block.x, block_y, block.w - 1.0, block_h);
        let current = showing.is_some_and(|f| std::ptr::eq(f, frame));
        let (fill, ink) = if selected_frame == Some(i) {
            (theme::SELECTION, theme::ON_SELECTION)
        } else {
            (theme::SURFACE, theme::TEXT)
        };
        d.draw_rectangle_rec(r, fill);
        // The grab handle on the right edge: drag it to retime.
        d.draw_rectangle_rec(
            Rectangle::new(r.x + r.width - 3.0, block_y, 3.0, block_h),
            theme::BORDER,
        );
        let border = if current {
            theme::ACCENT
        } else {
            theme::BORDER
        };
        d.draw_rectangle_lines_ex(r, 1.0, border);
        let thumb = block_h - 4.0;
        let mut text_x = r.x + 3.0;
        if r.width >= thumb + 4.0 {
            draw_sprite(
                d,
                sprites,
                frame.spr,
                Rectangle::new(r.x + 2.0, block_y + 2.0, thumb, thumb),
            );
            text_x += thumb + 1.0;
        }
        let label = if r.width >= timeline::MIN_BLOCK_W * 3.0 {
            format!("{} {}ms", frame.spr, frame.ms)
        } else {
            frame.spr.to_string()
        };
        let room = r.x + r.width - text_x - 2.0;
        if room > 0.0 {
            d.draw_text_ex(
                font,
                &fit(font, &label, room, TINY),
                Vector2::new(text_x, block_y + (block_h - TINY) * 0.5),
                TINY,
                0.0,
                ink,
            );
        }
        if let Some(event) = &frame.event {
            let fx = r.x;
            d.draw_triangle(
                Vector2::new(fx, y + 1.0),
                Vector2::new(fx, block_y),
                Vector2::new(fx + 6.0, y + 1.0 + (FLAG_H - 1.0) * 0.5),
                theme::ACCENT,
            );
            d.draw_text_ex(
                font,
                event,
                Vector2::new(fx + 8.0, y),
                TINY,
                0.0,
                theme::ACCENT,
            );
        }
    }
    if let Some(x) = tl.playhead(animation, clock) {
        let x = origin + x;
        d.draw_line_ex(
            Vector2::new(x, y),
            Vector2::new(x, y + ROW_H - 2.0),
            2.0,
            theme::DANGER,
        );
    }
}

/// The sheet with the selected animation's cells numbered in play order,
/// and the file's text.
fn draw_drawer(d: &mut RaylibDrawHandle, font: &Font, state: &State, texture: Option<&Texture2D>) {
    let view = &state.sheet;
    let mut highlights: Vec<Highlight> = Vec::new();
    if let (Some(tex), Some(named)) = (texture, state.animations().get(state.selected)) {
        let cols = view.cols(tex.width);
        // A cell used by several frames is labelled with all their numbers.
        let mut cells: Vec<(Cell, Vec<String>)> = Vec::new();
        for (i, frame) in named.animation.frames.iter().enumerate() {
            let Some(cell) =
                Cell::from_index(frame.spr, cols).filter(|&c| view.fits(c, tex.width, tex.height))
            else {
                continue;
            };
            match cells.iter_mut().find(|(c, _)| *c == cell) {
                Some((_, labels)) => labels.push((i + 1).to_string()),
                None => cells.push((cell, vec![(i + 1).to_string()])),
            }
        }
        highlights = cells
            .into_iter()
            .map(|(cell, labels)| Highlight {
                cell,
                w: 1,
                h: 1,
                color: theme::SELECTION,
                label: Some(labels.join(",")),
            })
            .collect();
    }
    view.draw(d, font, texture, &highlights);
    if texture.is_none() {
        d.draw_text_ex(
            font,
            "no sprites.png",
            Vector2::new(AREA_X + 8.0, DRAWER_Y + 8.0),
            SMALL,
            0.0,
            theme::TEXT_MUTED,
        );
    }

    let r = Rectangle::new(TEXT_X, DRAWER_Y, TEXT_W, DRAWER_H);
    d.draw_rectangle_rec(r, theme::BG);
    d.draw_rectangle_lines_ex(r, 1.0, theme::BORDER);
    if !state.files.is_open() {
        return;
    }
    let mut clip = d.begin_scissor_mode(r.x as i32, r.y as i32, r.width as i32, r.height as i32);
    let shown = (DRAWER_H / TEXT_LINE_H) as usize;
    for (i, line) in state
        .lines
        .iter()
        .skip(state.text_scroll)
        .take(shown)
        .enumerate()
    {
        clip.draw_text_ex(
            font,
            line,
            Vector2::new(r.x + 6.0, r.y + 4.0 + i as f32 * TEXT_LINE_H),
            TINY,
            0.0,
            theme::TEXT_DIM,
        );
    }
}

/// `s`, cut with `..` to fit `width` pixels at `size`.
fn fit(font: &Font, s: &str, width: f32, size: f32) -> String {
    if font.measure_text(s, size, 0.0).x <= width {
        return s.to_string();
    }
    let mut out: String = s.to_string();
    while !out.is_empty() {
        out.pop();
        let cut = format!("{out}..");
        if font.measure_text(&cut, size, 0.0).x <= width {
            return cut;
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    const WALK: &str = "return {\n  walk = {\n    mode = \"loop\",\n    frames = {\n      { spr = 1, ms = 100 },\n      { spr = 2, ms = 100 },\n    },\n  },\n}\n";

    /// The tab with `walk` open, from a project on disk.
    fn opened(dir: &tempfile::TempDir) -> State {
        std::fs::create_dir_all(dir.path().join("animations")).unwrap();
        std::fs::write(dir.path().join("animations/walk.lua"), WALK).unwrap();
        let mut state = State::new(Some(dir.path()), 16);
        state.files.pick(Some(0));
        state.sync(0.0);
        assert_eq!(state.animations().len(), 1);
        state
    }

    /// The screen point on the first row at the right edge of `frame`.
    fn on_edge(state: &State, frame: usize) -> Vector2 {
        let b = state
            .timeline
            .blocks(&state.animations()[0].animation.frames)[frame];
        Vector2::new(
            TIME_X + b.x + b.w - state.timeline.scroll,
            ROWS_Y + ROW_H / 2.0,
        )
    }

    fn anim_file(dir: &tempfile::TempDir, name: &str) -> Option<String> {
        std::fs::read_to_string(dir.path().join(format!("animations/{name}.lua"))).ok()
    }

    /// What the open name box names, and the name it holds.
    fn name_box(state: &State) -> Option<(Naming, &str)> {
        state.naming.as_ref().map(|entry| (entry.key, entry.text()))
    }

    #[test]
    fn a_new_file_opens_with_its_rename_holding_its_whole_name() {
        let dir = tempfile::TempDir::new().unwrap();
        let mut state = opened(&dir);
        state.create_file();
        after_draw(&mut state);
        assert_eq!(state.files.open_name(), Some("anim_1"));
        assert_eq!(name_box(&state), Some((Naming::File, "anim_1")));
        assert_eq!(
            state.toast.take().as_deref(),
            Some("new animation file anim_1")
        );
    }

    #[test]
    fn a_duplicate_is_selected_and_its_rename_opens_holding_its_whole_name() {
        let dir = tempfile::TempDir::new().unwrap();
        let mut state = opened(&dir);
        state.perform(Command::AddAnimation { name: "run".into() });
        assert_eq!(name_box(&state), None, "an added animation has its name");

        state.perform(Command::DuplicateAnimation { animation: 0 });
        after_draw(&mut state);
        let names: Vec<_> = state.animations().iter().map(|n| &n.name).collect();
        assert_eq!(names, ["walk", "walk_copy", "run"]);
        assert_eq!(state.selected, 1);
        assert_eq!(name_box(&state), Some((Naming::Rename(1), "walk_copy")));
    }

    /// Adds animations to `state` until it has `rows`, without scrolling.
    fn fill_rows(state: &mut State, rows: usize) {
        for i in state.animations().len()..rows {
            state.run(Command::AddAnimation {
                name: format!("run_{i}"),
            });
        }
        assert_eq!((state.animations().len(), state.first_row), (rows, 0));
    }

    #[test]
    fn a_double_click_on_a_block_of_the_last_visible_row_opens_its_event() {
        let dir = tempfile::TempDir::new().unwrap();
        let mut state = opened(&dir);
        let shown = State::rows_shown();
        fill_rows(&mut state, shown);
        let last = shown - 1;
        state.run(Command::InsertFrames {
            animation: last,
            at: 0,
            sprs: vec![1],
        });

        let block = state
            .timeline
            .blocks(&state.animations()[last].animation.frames)[0];
        let mouse = Vector2::new(
            TIME_X + block.x + block.w / 2.0,
            row_y(&state, last) + ROW_H / 2.0,
        );
        press_table(&mut state, mouse, 0.0);
        assert_eq!((state.selected, state.selected_frame), (last, Some(0)));
        assert_eq!(state.first_row, 0, "a click doesn't scroll the table");

        press_table(&mut state, mouse, DOUBLE_CLICK_SECS / 2.0);
        assert_eq!(state.first_row, 0);
        assert_eq!(state.entry.as_ref().map(|e| e.key), Some((last, 0)));
    }

    #[test]
    fn a_press_below_the_last_visible_row_does_nothing() {
        let dir = tempfile::TempDir::new().unwrap();
        let mut state = opened(&dir);
        let shown = State::rows_shown();
        fill_rows(&mut state, shown + 1);

        let below = ROWS_Y + shown as f32 * ROW_H;
        assert!(below < ROWS_Y + ROWS_H, "the table has a strip under it");
        press_table(&mut state, Vector2::new(AREA_X + 1.0, below), 0.0);
        assert_eq!((state.selected, state.first_row), (0, 0));
    }

    #[test]
    fn a_chip_on_the_last_visible_row_works_on_the_first_press() {
        let dir = tempfile::TempDir::new().unwrap();
        let mut state = opened(&dir);
        let shown = State::rows_shown();
        fill_rows(&mut state, shown);

        let last = shown - 1;
        let dup = chip_rect(row_y(&state, last), RowChip::Duplicate);
        let mouse = Vector2::new(dup.x + dup.width / 2.0, dup.y + dup.height / 2.0);
        press_table(&mut state, mouse, 0.0);

        assert_eq!(state.animations().len(), shown + 1);
        assert_eq!(state.selected, shown, "the copy is selected");
        assert!(
            (state.first_row..state.first_row + shown).contains(&state.selected),
            "the copy is scrolled into view"
        );
        let copy = format!("run_{last}_copy");
        assert_eq!(
            name_box(&state),
            Some((Naming::Rename(shown), copy.as_str()))
        );
    }

    /// Enter in the open name box, as it stands.
    fn press_enter(state: &mut State) {
        let entry = state.naming.take().expect("a name box is open");
        state.commit_name(entry.key, entry.text());
        after_draw(state);
    }

    #[test]
    fn enter_on_a_new_name_left_unchanged_keeps_it() {
        let dir = tempfile::TempDir::new().unwrap();
        let mut state = opened(&dir);
        state.perform(Command::DuplicateAnimation { animation: 0 });
        press_enter(&mut state);
        assert_eq!(name_box(&state), None);
        assert_eq!(state.toast.take(), None);
        assert_eq!(state.animations()[1].name, "walk_copy");
        state.run(Command::Undo);
        assert_eq!(
            state.animations().len(),
            1,
            "one undo takes the copy back: the unchanged name added none"
        );

        state.create_file();
        press_enter(&mut state);
        assert_eq!(name_box(&state), None);
        assert_eq!(state.files.open_name(), Some("anim_1"));
        assert_eq!(
            state.toast.take().as_deref(),
            Some("new animation file anim_1")
        );
    }

    #[test]
    fn renaming_the_file_keeps_its_undo_and_warns_about_game_code() {
        let dir = tempfile::TempDir::new().unwrap();
        let mut state = opened(&dir);
        state.perform(Command::AddAnimation { name: "run".into() });
        let toast = state.rename_file("hero").unwrap().unwrap();
        assert!(toast.contains("animations/walk.lua to hero.lua"), "{toast}");
        assert!(toast.contains("require(\"animations.walk\")"), "{toast}");
        assert_eq!(anim_file(&dir, "walk"), None);
        assert_eq!(state.files.open_name(), Some("hero"));

        state.run(Command::Undo);
        let undone = anim_file(&dir, "hero").unwrap();
        assert!(
            !undone.contains("run"),
            "undo reaches the renamed file: {undone}"
        );
        assert_eq!(state.animations().len(), 1);
        assert_eq!(state.rename_file("hero"), Ok(None), "unchanged: no toast");
    }

    #[test]
    fn renaming_the_file_refuses_a_name_another_file_has_in_any_case() {
        let dir = tempfile::TempDir::new().unwrap();
        let mut state = opened(&dir);
        std::fs::write(dir.path().join("animations/hero.lua"), WALK).unwrap();
        let refused = state.rename_file("Hero").unwrap_err();
        assert!(refused.contains("already exists"), "{refused}");
        assert!(anim_file(&dir, "walk").is_some());
        assert!(
            state.rename_file("Walk").unwrap().is_some(),
            "only the case changes"
        );
    }

    #[test]
    fn deleting_the_file_takes_a_second_click_and_opens_the_next() {
        let dir = tempfile::TempDir::new().unwrap();
        let mut state = opened(&dir);
        std::fs::write(dir.path().join("animations/zombie.lua"), WALK).unwrap();
        state.files.rescan();

        state.press_delete();
        assert!(
            anim_file(&dir, "walk").is_some(),
            "the first click only asks"
        );
        assert!(state.toast.take().is_some_and(|t| t.contains("again")));

        state.press_delete();
        assert_eq!(anim_file(&dir, "walk"), None);
        assert_eq!(
            state.toast.take().as_deref(),
            Some("deleted animations/walk.lua")
        );
        assert_eq!(state.files.open_name(), Some("zombie"));
    }

    #[test]
    fn an_unconfirmed_file_delete_lapses() {
        let dir = tempfile::TempDir::new().unwrap();
        let mut state = opened(&dir);
        state.press_delete();
        state.delete.tick(ConfirmDelete::SECS + 0.1);
        state.press_delete();
        assert!(anim_file(&dir, "walk").is_some(), "asked again");
    }

    #[test]
    fn the_cursor_turns_into_a_resize_arrow_over_a_block_edge() {
        let dir = tempfile::TempDir::new().unwrap();
        let state = opened(&dir);
        assert_eq!(
            cursor(&state, on_edge(&state, 0)),
            MouseCursor::MOUSE_CURSOR_RESIZE_EW
        );
    }

    #[test]
    fn the_cursor_stays_an_arrow_over_a_block_body_or_empty_space() {
        let dir = tempfile::TempDir::new().unwrap();
        let state = opened(&dir);
        let edge = on_edge(&state, 0);
        let body = Vector2::new(TIME_X + 2.0 * 10.0, edge.y);
        let below = Vector2::new(edge.x, ROWS_Y + ROW_H * 5.5);
        assert_eq!(cursor(&state, body), MouseCursor::MOUSE_CURSOR_DEFAULT);
        assert_eq!(cursor(&state, below), MouseCursor::MOUSE_CURSOR_DEFAULT);
    }

    #[test]
    fn the_cursor_stays_a_resize_arrow_for_the_whole_edge_drag() {
        let dir = tempfile::TempDir::new().unwrap();
        let mut state = opened(&dir);
        let edge = on_edge(&state, 0);
        press_table(&mut state, edge, 0.0);
        let far_away = Vector2::new(edge.x + 300.0, edge.y + 200.0);
        assert_eq!(
            cursor(&state, far_away),
            MouseCursor::MOUSE_CURSOR_RESIZE_EW
        );
    }

    fn walk(mode: Mode) -> Animation {
        Animation {
            mode,
            frames: [100, 150]
                .map(|ms| crate::anim::AnimationFrame {
                    spr: 1,
                    ms,
                    event: None,
                })
                .to_vec(),
        }
    }

    #[test]
    fn the_time_readout_wraps_with_a_looping_animation() {
        let a = walk(Mode::Loop);
        assert_eq!(pass_label(Some(&a), 0.1), "100 / 250 ms");
        assert_eq!(pass_label(Some(&a), 2.6), "100 / 250 ms");
    }

    #[test]
    fn the_time_readout_stops_at_the_end_of_a_once_animation() {
        let a = walk(Mode::Once);
        assert_eq!(pass_label(Some(&a), 2.6), "250 / 250 ms");
    }

    #[test]
    fn the_time_readout_says_so_when_there_is_nothing_to_play() {
        let empty = Animation {
            mode: Mode::Loop,
            frames: Vec::new(),
        };
        assert_eq!(pass_label(Some(&empty), 1.0), "no frames");
        assert_eq!(pass_label(None, 1.0), "no frames");
    }

    #[test]
    fn every_action_label_fits_its_button() {
        let font = crate::font::bundled_for_measuring();
        let fits = |label: &str, span: Span| {
            let w = font.measure_text(label, SMALL, 0.0).x;
            assert!(w <= span.w - 2.0, "{label} is {w} px in {} px", span.w);
        };
        let [undo] = action_row(&[]);
        fits("Undo", undo);
        let add = add_rect(ROWS_Y);
        fits(
            "+ Add",
            Span {
                x: add.x,
                w: add.width,
            },
        );
        let [reverse, even] = action_row(&[REVERSE_W]);
        fits("Reverse", reverse);
        fits("Even out", even);
        let fps = fps_row();
        for label in FPS_LABELS.split(';') {
            fits(label, fps.toggle);
        }
        fits("fps", fps.caption);
        assert!(fps.caption.x + fps.caption.w <= ACTIONS_X + ACTIONS_W);
    }

    #[test]
    fn an_action_row_ends_at_the_column_edge() {
        let [_, last] = action_row(&[REVERSE_W]);
        assert_eq!(last.x + last.w, ACTIONS_X + ACTIONS_W);
    }

    #[test]
    fn every_speed_label_fits_its_toggle() {
        let font = crate::font::bundled_for_measuring();
        let size = (crate::font::MONOGRAM_SIZE * 2) as f32;
        for label in SPEED_LABELS.split(';') {
            // raygui clips a label to the toggle minus its 1 px border on
            // each side, and shows "..." when it doesn't fit.
            let w = font.measure_text(label, size, 0.0).x;
            assert!(w <= SPEED_W - 2.0, "{label} is {w} px");
        }
    }

    #[test]
    fn a_sprite_draws_at_the_largest_whole_scale_that_fits() {
        // 56 / 16 is 3.5: drawing at 3.5x makes sprite pixels alternate 3 and 4 wide.
        let r = pixel_perfect_fit(16.0, Rectangle::new(100.0, 40.0, 56.0, 56.0));
        assert_eq!((r.width, r.height), (48.0, 48.0));
        assert_eq!((r.x, r.y), (104.0, 44.0));
    }

    #[test]
    fn a_sprite_that_fits_exactly_fills_its_box() {
        let r = pixel_perfect_fit(8.0, Rectangle::new(10.0, 10.0, 56.0, 56.0));
        assert_eq!((r.x, r.y, r.width, r.height), (10.0, 10.0, 56.0, 56.0));
    }

    #[test]
    fn a_sprite_is_centered_on_whole_pixels() {
        let r = pixel_perfect_fit(16.0, Rectangle::new(0.5, 0.0, 35.0, 35.0));
        assert_eq!((r.x, r.y, r.width), (2.0, 1.0, 32.0));
    }

    #[test]
    fn a_box_smaller_than_the_sprite_shrinks_it_to_fit() {
        let r = pixel_perfect_fit(16.0, Rectangle::new(0.0, 0.0, 12.0, 12.0));
        assert_eq!((r.width, r.height), (12.0, 12.0));
    }
}
