//! Animations tab (the **animation editor**): lists the project's
//! animation files (`animations/*.lua`), opens the selected one as an
//! animation [`Document`] and shows it in the tracks layout
//! (`docs/research/animation-editor-ui.md`):
//!
//! - **Top band:** every animation in the file playing side by side from
//!   one preview clock, its animation events flashing as they fire, beside
//!   the transport (play/pause, restart, speed).
//! - **Rows:** one per animation, name and mode on the left, its frames as
//!   blocks on a shared ms ruler on the right ([`timeline`]), events as
//!   flags above their blocks, and a playhead. The wheel zooms the time
//!   axis; Shift+wheel scrolls it.
//! - **Drawer:** the sheet, with the selected animation's cells numbered
//!   in play order, and the file's text.
//!
//! The preview calls the animation core ([`crate::anim`]) directly, so it
//! plays exactly as the game does. Files open without being changed: a
//! file that isn't plain animation data shows why it would open
//! read-only.

use super::anim_doc::{self, Document, ReadOnly};
use super::patch_rename;
use super::sheet_view::{Cell, Highlight, SheetView};
use super::timeline::{self, Timeline};
use super::{HINT_Y, PANEL_H, PANEL_W, PANEL_X, PANEL_Y};
use crate::anim::{Animation, Mode};
use crate::tools::theme;
use sola_raylib::prelude::*;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// How often the file list is re-read, so files added or removed outside
/// the tools window show up.
const RESCAN_SECS: f32 = 1.0;
/// How long an animation event's name stays lit after it fires.
const FLASH_SECS: f32 = 0.4;
/// Preview speeds, as the transport's toggle group labels them.
const SPEEDS: [f64; 4] = [0.25, 0.5, 1.0, 2.0];
const SPEED_LABELS: &str = "0.25x;0.5x;1x;2x";
/// Index of 1x in [`SPEEDS`].
const NORMAL_SPEED: i32 = 2;

const SMALL: f32 = (crate::font::MONOGRAM_SIZE * 2) as f32;
const TINY: f32 = crate::font::MONOGRAM_SIZE as f32;

const LIST_X: f32 = 30.0;
const LIST_Y: f32 = PANEL_Y + 60.0;
const LIST_W: f32 = 190.0;
/// The area right of the file list.
const AREA_X: f32 = LIST_X + LIST_W + 15.0;
const AREA_R: f32 = PANEL_X + PANEL_W - 10.0;

const BAND_Y: f32 = LIST_Y;
const PREVIEW_W: f32 = 90.0;
const PREVIEW_SPRITE: f32 = 56.0;
const TRANSPORT_W: f32 = 250.0;
const TRANSPORT_X: f32 = AREA_R - TRANSPORT_W;

const RULER_Y: f32 = BAND_Y + 92.0;
const RULER_H: f32 = 18.0;
const ROWS_Y: f32 = RULER_Y + RULER_H;
const ROW_H: f32 = 44.0;
/// Room above a block for its event flag.
const FLAG_H: f32 = 12.0;
const LABEL_W: f32 = 150.0;
const TIME_X: f32 = AREA_X + LABEL_W;
const TIME_W: f32 = AREA_R - TIME_X;

const DRAWER_Y: f32 = 470.0;
const DRAWER_H: f32 = HINT_Y - 8.0 - DRAWER_Y;
const ROWS_H: f32 = DRAWER_Y - 8.0 - ROWS_Y;
const SHEET_W: f32 = 500.0;
const TEXT_X: f32 = AREA_X + SHEET_W + 10.0;
const TEXT_W: f32 = AREA_R - TEXT_X;
const TEXT_LINE_H: f32 = TINY + 2.0;

/// The selected animation file as last read from disk.
struct Opened {
    name: String,
    mtime: Option<SystemTime>,
    doc: Result<Document, ReadOnly>,
    /// The drawer's text: the Lua the editor writes for a document, or the
    /// file as it is when it opens read-only.
    lines: Vec<String>,
}

/// An animation event lit in the top band after it fired.
struct Flash {
    animation: usize,
    event: String,
    left: f32,
}

pub(super) struct State {
    dir: Option<PathBuf>,
    names: Vec<String>,
    scroll: i32,
    active: i32,
    focus: i32,
    opened: Option<Opened>,
    rescan_timer: f32,
    timeline: Timeline,
    /// The preview clock, in seconds, shared by every animation.
    clock: f64,
    playing: bool,
    /// Index into [`SPEEDS`].
    speed: i32,
    flashes: Vec<Flash>,
    /// The selected row: its cells are numbered on the sheet.
    selected: usize,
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
        let names = dir.as_deref().map(animation_names).unwrap_or_default();
        Self {
            dir,
            names,
            scroll: 0,
            active: -1,
            focus: -1,
            opened: None,
            rescan_timer: RESCAN_SECS,
            timeline: Timeline::default(),
            clock: 0.0,
            playing: true,
            speed: NORMAL_SPEED,
            flashes: Vec::new(),
            selected: 0,
            first_row: 0,
            text_scroll: 0,
            sheet: SheetView::new(
                Rectangle::new(AREA_X, DRAWER_Y, SHEET_W, DRAWER_H),
                sprite_size,
                MouseButton::MOUSE_BUTTON_RIGHT,
            ),
        }
    }

    /// `sprites.png` was reloaded at `sheet_w`×`sheet_h`. Zoom, pan and
    /// the selected animation stay; cells the new sheet lacks simply
    /// aren't highlighted.
    pub fn sheet_reloaded(&mut self, sheet_w: i32, sheet_h: i32) {
        self.sheet.sheet_reloaded(sheet_w, sheet_h);
    }

    fn animations(&self) -> &[anim_doc::Named] {
        match self.opened.as_ref().map(|o| &o.doc) {
            Some(Ok(doc)) => &doc.file().animations,
            _ => &[],
        }
    }

    fn selected_name(&self) -> Option<&str> {
        usize::try_from(self.active)
            .ok()
            .and_then(|i| self.names.get(i))
            .map(String::as_str)
    }

    /// Opens the selected file when the selection changed, or re-reads it
    /// when it changed on disk.
    fn sync_selection(&mut self) {
        let (Some(dir), Some(name)) = (self.dir.clone(), self.selected_name()) else {
            self.opened = None;
            return;
        };
        let path = dir.join(format!("{name}.lua"));
        let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        let same_file = self.opened.as_ref().is_some_and(|o| o.name == name);
        if same_file && self.opened.as_ref().is_some_and(|o| o.mtime == mtime) {
            return;
        }
        let text = std::fs::read_to_string(&path);
        let doc = match &text {
            Ok(text) => anim_doc::load(text).map(Document::new),
            Err(e) => Err(ReadOnly(format!("can't read it: {e}"))),
        };
        let lines = match &doc {
            Ok(doc) => anim_doc::save(doc.file()),
            Err(_) => text.unwrap_or_default(),
        }
        .lines()
        .map(str::to_string)
        .collect();
        self.opened = Some(Opened {
            name: name.to_string(),
            mtime,
            doc,
            lines,
        });
        self.flashes.clear();
        if !same_file {
            // Another file: start its preview and views from the top. A
            // re-read of the same file keeps them.
            self.clock = 0.0;
            self.selected = 0;
            self.first_row = 0;
            self.text_scroll = 0;
        }
        self.selected = self.selected.min(self.animations().len().saturating_sub(1));
    }

    fn rescan(&mut self) {
        let Some(dir) = &self.dir else { return };
        let selected = self.selected_name().map(str::to_string);
        self.names = animation_names(dir);
        self.active = selected
            .and_then(|s| self.names.iter().position(|n| *n == s))
            .map_or(-1, |i| i as i32);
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
            for event in named.animation.events_between(t0, t1) {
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

    /// Selects row `row` and scrolls it into view.
    fn select_row(&mut self, row: usize) {
        self.selected = row;
        let shown = Self::rows_shown();
        if row < self.first_row {
            self.first_row = row;
        } else if row >= self.first_row + shown {
            self.first_row = row + 1 - shown;
        }
    }
}

/// The animation file names (file stems) of every `*.lua` file in `dir`,
/// sorted. A missing folder has none.
fn animation_names(dir: &Path) -> Vec<String> {
    patch_rename::lua_files(dir)
        .into_iter()
        .map(|(stem, _)| stem)
        .collect()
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
    state.rescan_timer -= dt;
    if state.rescan_timer <= 0.0 {
        state.rescan_timer = RESCAN_SECS;
        state.rescan();
    }

    let n = state.names.len() as i32;
    if n > 0 {
        if rl.is_key_pressed(KeyboardKey::KEY_PAGE_UP) {
            state.active = if state.active <= 0 {
                n - 1
            } else {
                state.active - 1
            };
        }
        if rl.is_key_pressed(KeyboardKey::KEY_PAGE_DOWN) {
            state.active = if state.active < 0 || state.active >= n - 1 {
                0
            } else {
                state.active + 1
            };
        }
    }
    state.sync_selection();

    if rl.is_key_pressed(KeyboardKey::KEY_P) {
        state.playing = !state.playing;
    }
    if rl.is_key_pressed(KeyboardKey::KEY_HOME) {
        state.restart();
    }
    let rows = state.animations().len();
    if rows > 0 {
        if rl.is_key_pressed(KeyboardKey::KEY_UP) {
            state.select_row(state.selected.saturating_sub(1));
        }
        if rl.is_key_pressed(KeyboardKey::KEY_DOWN) {
            state.select_row((state.selected + 1).min(rows - 1));
        }
    }

    let mouse = rl.get_mouse_position();
    let rows_rect = Rectangle::new(AREA_X, ROWS_Y, AREA_R - AREA_X, ROWS_H);
    if rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT) && inside(rows_rect, mouse) {
        let row = state.first_row + ((mouse.y - ROWS_Y) / ROW_H) as usize;
        if row < rows {
            state.select_row(row);
        }
    }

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
        let lines = state.opened.as_ref().map_or(0, |o| o.lines.len());
        let step = (-wheel * 3.0) as isize;
        state.text_scroll = state
            .text_scroll
            .saturating_add_signed(step)
            .min(lines.saturating_sub(1));
    }

    // The sheet is for looking until editing lands: its picks do nothing.
    let _ = state.sheet.update(rl, texture, dt);
    state.advance(dt);
    None
}

/// Picks up a mouse selection made in the file list during the draw.
pub(super) fn after_draw(state: &mut State) {
    state.sync_selection();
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
    let dir_line = match &state.dir {
        Some(dir) => format!("animations: {}", dir.display()),
        None => "no project. Run `nekomata tools path/to/project`.".into(),
    };
    text(d, &dir_line, 30.0, PANEL_Y + 30.0, theme::TEXT_DIM);

    d.gui_list_view_ex(
        Rectangle::new(LIST_X, LIST_Y, LIST_W, HINT_Y - 10.0 - LIST_Y),
        state.names.iter(),
        &mut state.scroll,
        &mut state.active,
        &mut state.focus,
    );
    if state.names.is_empty() {
        text(
            d,
            "no .lua files found",
            LIST_X + 10.0,
            LIST_Y + 20.0,
            theme::TEXT_MUTED,
        );
    }

    match state.opened.as_ref().map(|o| &o.doc) {
        None => text(
            d,
            "select an animation file",
            AREA_X,
            BAND_Y,
            theme::TEXT_MUTED,
        ),
        Some(Err(reason)) => {
            let reason = reason.0.clone();
            text(
                d,
                "read-only: this file isn't plain animation data.",
                AREA_X,
                BAND_Y,
                theme::DANGER,
            );
            text(d, &reason, AREA_X, BAND_Y + 26.0, theme::DANGER);
        }
        Some(Ok(_)) => {
            draw_band(d, font, state, texture);
            draw_rows(d, font, state, texture);
        }
    }
    if state.opened.is_some() {
        draw_drawer(d, font, state, texture);
    }

    text(
        d,
        "PgUp/Dn file  up/down row  P play  Home restart  wheel zoom  shift+wheel scroll",
        30.0,
        HINT_Y,
        theme::TEXT_MUTED,
    );
}

/// The sprite `spr` from the sheet, fitted into `dest`.
fn draw_sprite<D: RaylibDraw>(
    d: &mut D,
    texture: Option<&Texture2D>,
    sprite_size: i32,
    spr: i64,
    dest: Rectangle,
) {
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
        dest,
        Vector2::zero(),
        0.0,
        Color::WHITE,
    );
}

/// Every animation playing side by side, and the transport.
fn draw_band(
    d: &mut RaylibDrawHandle,
    font: &Font,
    state: &mut State,
    texture: Option<&Texture2D>,
) {
    let sprite_size = state.sheet.sprite_size;
    let t = state.clock;
    let shown = ((TRANSPORT_X - AREA_X) / PREVIEW_W) as usize;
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
            draw_sprite(d, texture, sprite_size, frame.spr, box_);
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
        Rectangle::new(TRANSPORT_X + 120.0, BAND_Y, 130.0, 30.0),
        "Restart",
    ) {
        state.restart();
    }
    d.gui_toggle_group(
        Rectangle::new(TRANSPORT_X, BAND_Y + 38.0, 60.0, 28.0),
        SPEED_LABELS,
        &mut state.speed,
    );
    d.draw_text_ex(
        font,
        &format!("{:.0} ms", state.clock * 1000.0),
        Vector2::new(TRANSPORT_X, BAND_Y + 70.0),
        TINY,
        0.0,
        theme::TEXT_DIM,
    );
}

/// The ruler and one row per animation: blocks, event flags, playhead.
fn draw_rows(d: &mut RaylibDrawHandle, font: &Font, state: &State, texture: Option<&Texture2D>) {
    let tl = state.timeline;
    let sprite_size = state.sheet.sprite_size;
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
        let bg = if i == state.selected {
            theme::SURFACE_HIGH
        } else {
            theme::BG
        };
        d.draw_rectangle_rec(row, bg);
        let name = fit(font, &named.name, LABEL_W - 10.0, SMALL);
        d.draw_text_ex(
            font,
            &name,
            Vector2::new(AREA_X + 6.0, y + 2.0),
            SMALL,
            0.0,
            theme::TEXT,
        );
        let mode = match named.animation.mode {
            Mode::Loop => "loop",
            Mode::Once => "once",
        };
        d.draw_text_ex(
            font,
            mode,
            Vector2::new(AREA_X + 6.0, y + 4.0 + SMALL),
            TINY,
            0.0,
            theme::TEXT_DIM,
        );
        let mut clip = d.begin_scissor_mode(TIME_X as i32, y as i32, TIME_W as i32, ROW_H as i32);
        draw_track(
            &mut clip,
            font,
            tl,
            &named.animation,
            state.clock,
            texture,
            sprite_size,
            y,
        );
    }
    if animations.is_empty() {
        d.draw_text_ex(
            font,
            "this file has no animations",
            Vector2::new(AREA_X, ROWS_Y + 8.0),
            SMALL,
            0.0,
            theme::TEXT_MUTED,
        );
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

/// One animation's blocks, event flags and playhead, in the row at `y`.
#[allow(clippy::too_many_arguments)]
fn draw_track<D: RaylibDraw>(
    d: &mut D,
    font: &Font,
    tl: Timeline,
    animation: &Animation,
    clock: f64,
    texture: Option<&Texture2D>,
    sprite_size: i32,
    y: f32,
) {
    let origin = TIME_X - tl.scroll;
    let block_y = y + FLAG_H;
    let block_h = ROW_H - FLAG_H - 4.0;
    let showing = animation.frame_at(clock);
    for (frame, block) in animation.frames.iter().zip(tl.blocks(&animation.frames)) {
        let r = Rectangle::new(origin + block.x, block_y, block.w - 1.0, block_h);
        let current = showing.is_some_and(|f| std::ptr::eq(f, frame));
        d.draw_rectangle_rec(r, theme::SURFACE);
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
                texture,
                sprite_size,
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
                theme::TEXT,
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
    let Some(opened) = &state.opened else { return };
    let mut clip = d.begin_scissor_mode(r.x as i32, r.y as i32, r.width as i32, r.height as i32);
    let shown = (DRAWER_H / TEXT_LINE_H) as usize;
    for (i, line) in opened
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

    #[test]
    fn a_missing_animations_folder_lists_nothing() {
        assert!(animation_names(Path::new("/nonexistent/nekomata/animations")).is_empty());
    }
}
