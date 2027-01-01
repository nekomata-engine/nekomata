//! Nekomata tools window. Hosts the shell (fixed 1280x720 window, tab bar,
//! shared toast, close dialog, asset loading + live reload); individual
//! tools live in sibling modules and expose a small `State` +
//! `handle_input` + `draw` API.

mod anim_doc;
mod animations;
mod audition;
pub(crate) mod bounce;
mod close_dialog;
mod color_space;
mod editor_file;
mod encoder;
pub(crate) mod factory_presets;
pub(crate) mod factory_words;
mod instrument_doc;
mod instrument_rename;
mod instrument_roll;
mod instrument_sections;
mod instruments;
mod level_envelope;
mod master_volume;
#[cfg(test)]
pub(crate) mod measure;
pub(crate) mod migrate;
mod model_init;
mod opening;
mod palette_dials;
mod palette_doc;
mod palette_editor;
mod palette_import;
mod palette_preview;
mod piano;
mod pitch;
mod restricted_loader;
mod samples;
mod save_inspector;
mod scope;
mod sends;
mod sends_doc;
mod sheet_doc;
mod sheet_editor;
mod sheet_reload;
mod sheet_view;
mod song_doc;
mod song_time;
mod songs;
mod step_cell;
mod step_doc;
pub(super) mod theme;
mod timeline;
mod waveform;

use crate::vfs::FsBacked;
use close_dialog::CloseDialog;
pub(crate) use opening::ListedFile;
use opening::{ListTab, Opening};
use sola_raylib::prelude::*;
use std::path::Path;

/// Tools UI is drawn at fixed canvas dimensions into a render texture and
/// scaled (with letterboxing) to whatever size the user resizes the window
/// to. `.highdpi()` is intentionally off; the per-frame letterbox blit
/// handles scaling across DPIs uniformly.
pub(super) const CANVAS_W: f32 = 1280.;
pub(super) const CANVAS_H: f32 = 720.;

/// Shared panel geometry. Each tool draws into this panel.
pub(super) const PANEL_X: f32 = 20.;
pub(super) const PANEL_Y: f32 = 70.;
pub(super) const PANEL_W: f32 = CANVAS_W - 2.0 * PANEL_X;
pub(super) const PANEL_H: f32 = CANVAS_H - PANEL_Y - 20.0;
pub(super) const HINT_Y: f32 = PANEL_Y + PANEL_H - 24.0;

const TOAST_SECS: f32 = 2.5;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Tool {
    SheetEditor,
    SaveInspector,
    PaletteEditor,
    Instruments,
    Animations,
    Sends,
    Songs,
}

impl Tool {
    /// Whether the tab plays sound, so the header shows the master volume.
    fn plays_audio(self) -> bool {
        matches!(self, Tool::Instruments | Tool::Songs)
    }
}

pub(super) struct Toast {
    pub timer: f32,
    pub message: String,
}

impl Toast {
    /// A multi-line message (`\n`) stays up longer, a line's worth each.
    pub fn new(message: String) -> Self {
        Self {
            timer: TOAST_SECS * message.lines().count().max(1) as f32,
            message,
        }
    }
}

struct State {
    active: Tool,
    sheet_editor: sheet_editor::State,
    save_inspector: save_inspector::State,
    palette_editor: palette_editor::State,
    instruments: instruments::State,
    animations: animations::State,
    sends: sends::State,
    songs: songs::State,
    master_volume: master_volume::MasterVolume,
    /// The tab the mouse button went down on. A tab opens only on a click
    /// that starts and ends on it, so a knob drag released over the tab
    /// bar doesn't switch tabs.
    pressed_tab: Option<Tool>,
    toast: Option<Toast>,
    close_dialog: CloseDialog,
}

impl State {
    /// Every tab with the project at `project_path` open, its files under
    /// `project_dir`, showing the instrument editor.
    fn new(
        project_path: Option<&str>,
        project_dir: Option<&Path>,
        sprite_size: i32,
        palette: crate::palette::Palette,
        can_play: bool,
    ) -> Self {
        State {
            active: Tool::Instruments,
            sheet_editor: sheet_editor::State::new(sprite_size, project_dir, palette),
            save_inspector: save_inspector::State::new(project_path),
            palette_editor: palette_editor::State::new(project_dir, sprite_size),
            instruments: instruments::State::new(project_dir, can_play),
            animations: animations::State::new(project_dir, sprite_size),
            sends: sends::State::new(project_dir),
            songs: songs::State::new(project_dir, can_play),
            master_volume: master_volume::MasterVolume::new(),
            pressed_tab: None,
            toast: None,
            close_dialog: CloseDialog::default(),
        }
    }

    /// Shows `file` in its tab, as picked there.
    fn open(&mut self, file: &ListedFile) {
        let tool = match file.tab {
            ListTab::Instruments => {
                self.instruments.select(&file.name);
                Tool::Instruments
            }
            ListTab::Songs => {
                self.songs.select(&file.name);
                Tool::Songs
            }
            ListTab::Animations => {
                self.animations.select(&file.name);
                Tool::Animations
            }
        };
        switch_tab(self, tool);
    }

    /// Whether the open tab takes `Esc` itself: it cancels typed text or
    /// an instrument picker, and in the Songs tab goes up a level from the
    /// chain pane and phrase screen or drops a selection on the song grid.
    /// Any other `Esc` asks before closing the window.
    fn tab_takes_escape(&self) -> bool {
        match self.active {
            Tool::Instruments => self.instruments.is_typing(),
            Tool::Animations => self.animations.is_typing(),
            Tool::Sends => self.sends.is_typing(),
            Tool::PaletteEditor => self.palette_editor.is_typing(),
            Tool::Songs => self.songs.is_typing() || self.songs.takes_escape(),
            Tool::SheetEditor | Tool::SaveInspector => false,
        }
    }
}

/// Tells the open tab it hears no more input, since another tab or the
/// close dialog takes it: the tab ends what its held keys do.
fn leave_tab(state: &mut State) {
    match state.active {
        Tool::Instruments => instruments::leave(&mut state.instruments),
        Tool::Songs => songs::leave(&mut state.songs),
        _ => {}
    }
}

/// Opens `tool`'s tab, leaving the one that was open.
fn switch_tab(state: &mut State, tool: Tool) {
    if state.active == tool {
        return;
    }
    leave_tab(state);
    state.active = tool;
}

/// Whether any mouse button is down, so a drag may be under way.
fn mouse_held(rl: &RaylibHandle) -> bool {
    [
        MouseButton::MOUSE_BUTTON_LEFT,
        MouseButton::MOUSE_BUTTON_RIGHT,
        MouseButton::MOUSE_BUTTON_MIDDLE,
    ]
    .into_iter()
    .any(|button| rl.is_mouse_button_down(button))
}

/// Opens the window on `path`: a project, a single-file game, or a
/// project's instrument, song or animation file, in its tab.
pub fn run(path: &str) -> crate::Result<()> {
    let Opening {
        project_path,
        project_dir,
        file,
    } = Opening::of(path).map_err(crate::Error::Cli)?;
    let project_path = project_path.as_deref();
    let vfs = project_dir
        .as_ref()
        .map(|d| FsBacked::from_project_dir(d.clone()));
    // Read the project's `_config()` once at startup so tools that
    // depend on its values (currently the sheet editor's grid size)
    // pick up overrides like `sprite_size`. Falls back to defaults
    // when there's no project path.
    let project_config = match project_dir.as_ref() {
        Some(dir) => crate::config::Config::read_for_export(&dir.join("main.lua")),
        None => crate::config::Config::default(),
    };
    let sprites_path_display = project_dir.as_ref().map(|d| d.join("sprites.png"));
    // The tools UI uses its own dark theme (see `theme.rs`) for chrome,
    // independent of whatever palette the project ships. The palette
    // editor reads the project's palette files itself (see
    // `palette_doc::PaletteEditor`) to show the palette in its swatches.

    // Same log-level handling as the game session: raylib defaults
    // to LOG_INFO and floods the terminal with GLFW/GL/audio init
    // chatter. Drop to LOG_WARNING so real failures still surface.
    // `NEKOMATA_RAYLIB_VERBOSE=1` brings the full raylib log back.
    let log_level = if std::env::var_os("NEKOMATA_RAYLIB_VERBOSE").is_some() {
        TraceLogLevel::LOG_INFO
    } else {
        TraceLogLevel::LOG_WARNING
    };
    let (mut rl, thread) = sola_raylib::init()
        .size(CANVAS_W as i32, CANVAS_H as i32)
        .title("Nekomata Tools")
        .log_level(log_level)
        .vsync()
        .resizable()
        .build();
    crate::icon::apply(&mut rl);
    rl.set_target_fps(60);
    // raylib closes the window on Esc by itself; here Esc asks first
    // (`close_dialog`).
    rl.set_exit_key(None);

    // Without highdpi the window opens at the literal canvas size, which
    // is tiny on a 4K display. Scale up to roughly 85% of the current
    // monitor, capped at 2x the canvas (so even huge monitors don't open
    // an oversized window). Preserves canvas aspect so the letterbox
    // bars are minimal until the user resizes.
    fit_initial_window(&mut rl);
    rl.set_window_min_size(CANVAS_W as i32 / 2, CANVAS_H as i32 / 2);

    // Render target the whole tools UI draws into. Blit-scaled to the
    // window each frame; mouse coordinates are remapped via
    // `set_mouse_offset` / `set_mouse_scale` so raygui and direct reads
    // both land in canvas space without any per-call transform.
    let mut canvas = rl
        .load_render_texture(&thread, CANVAS_W as u32, CANVAS_H as u32)
        .map_err(|e| crate::Error::Cli(format!("creating tools canvas: {e}")))?;

    // Leaked: the callback mixer attached below must never outlive the
    // device, and the window keeps it until the process exits anyway.
    let audio: Option<&'static RaylibAudio> = RaylibAudio::init_audio_device()
        .map_err(|e| crate::msg::err!("audio init failed: {}", e))
        .ok()
        .map(|a| &*Box::leak(Box::new(a)));
    if let Some(a) = audio {
        audition::attach_mixer(a);
    }

    let mut sprites = sheet_reload::LiveSheet::new(project_config.sprite_size);
    let font = crate::font::load_bundled(&mut rl, &thread);

    // Make raygui draw with monogram instead of raylib's built-in font.
    // TEXT_SIZE = 2 * baseSize keeps the pixel-art glyphs on integer
    // scale; TEXT_SPACING = 0 matches the engine's draw_text_ex calls.
    rl.gui_set_font(&font);
    rl.gui_set_style(
        GuiControl::DEFAULT,
        GuiDefaultProperty::TEXT_SIZE,
        crate::font::MONOGRAM_SIZE * 2,
    );
    rl.gui_set_style(GuiControl::DEFAULT, GuiDefaultProperty::TEXT_SPACING, 0);
    apply_theme(&mut rl);

    let mut state = State::new(
        project_path,
        project_dir.as_deref(),
        project_config.sprite_size,
        vfs.as_ref()
            .map(|v| crate::assets::project_palette(v))
            .unwrap_or_default(),
        audio.is_some(),
    );
    if let Some(file) = &file {
        state.open(file);
    }

    // Track the palette files' mtimes so the sheet editor's palette
    // live-reloads when the user edits / drops in / removes one
    // mid-session. The palette editor polls its own files.
    let mut palette_stamp = vfs.as_ref().map(|v| crate::assets::palette_stamp(v));

    let mut cursor = MouseCursor::MOUSE_CURSOR_DEFAULT;
    // Where the cursor goes back to when a drag's cursor lock ends: the
    // window point of the press that began the hold.
    let mut held_at: Option<Vector2> = None;
    let mut cursor_locked = false;
    // A press that began over the close dialog is the dialog's until the
    // button is up: raygui would fire a button on its release.
    let mut dialog_press = false;
    while !rl.window_should_close() {
        let dt = rl.get_frame_time();

        // Remap mouse coords into canvas space so raygui and every
        // get_mouse_position() call sees canvas pixels regardless of
        // window size. Recompute every frame; cheap and avoids a
        // stale-on-resize bug.
        let dst = letterbox_rect(rl.get_screen_width(), rl.get_screen_height());
        rl.set_mouse_offset(Vector2::new(-dst.x, -dst.y));
        rl.set_mouse_scale(CANVAS_W / dst.width, CANVAS_H / dst.height);
        let mouse = rl.get_mouse_position();

        // The frame the dialog closes on still belongs to it, so the tab
        // never hears the answer. A drag holds off the question: the tab
        // must hear the button come up.
        let asking = state.close_dialog.is_open();
        let escape_blocked = state.tab_takes_escape() || mouse_held(&rl);
        let answer = state
            .close_dialog
            .update(close_dialog::Keys::read(&rl), escape_blocked);
        if answer == close_dialog::Outcome::Close {
            break;
        }
        let mouse_hidden = asking || dialog_press;
        dialog_press = mouse_hidden && mouse_held(&rl);
        if mouse_hidden {
            rl.set_mouse_offset(POINTER_NOWHERE);
        }

        // A drag that ends this frame still holds the mouse for its draw:
        // raygui fires a button on the release over it.
        let held_before = grip(&state).holds;
        if rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT) {
            let widths = TABS.map(|(_, label)| tab_label_width(&font, label));
            state.pressed_tab = tab_at(rl.get_mouse_position(), tab_rects(widths));
        }

        if let Some(toast) = &mut state.toast {
            toast.timer -= dt;
            if toast.timer <= 0.0 {
                state.toast = None;
            }
        }

        // The instrument and song editors play sample parts, so their files
        // reload whichever tab shows.
        let changed = state.instruments.poll_samples();
        if !changed.is_empty() {
            crate::msg::info!("tools reloaded {}", changed.join(", "));
        }

        // Every tab that shows the sheet hears its new size, so a
        // selection the new sheet lacks is dropped.
        // An edit the Sheet tab saved shows at once, even within one
        // mtime tick.
        // The two share the cell edits file (a slot move renumbers it), so
        // each reopens the other's save without a toast.
        if state.sheet_editor.take_changed() {
            sprites.reload_now();
            let _ = state.palette_editor.poll();
        }
        // A palette the palette editor saved recolors the sheet at once.
        if state.palette_editor.take_changed() {
            sprites.reload_now();
            let _ = state.sheet_editor.poll();
            state
                .sheet_editor
                .palette_reloaded(state.palette_editor.palette());
        }
        if let Some(v) = vfs.as_ref()
            && let Some((w, h)) = sprites.poll(&mut rl, &thread, v)
        {
            state.sheet_editor.sheet_reloaded(w, h);
            state.animations.sheet_reloaded(w, h);
            state.palette_editor.sheet_reloaded(v);
            crate::msg::info!("tools loaded the sprite sheet ({w}x{h})");
        }

        if let Some(v) = vfs.as_ref() {
            let cur = Some(crate::assets::palette_stamp(v));
            if cur != palette_stamp {
                palette_stamp = cur;
                state
                    .sheet_editor
                    .palette_reloaded(crate::assets::project_palette(v));
                crate::msg::info!("tools reloaded the palette");
            }
        }
        // Every tab plays through the space open in the Sends tab, which
        // also re-reads the project's changed space files.
        state.sends.poll();
        if let Some(msg) = state.sheet_editor.poll() {
            state.toast = Some(Toast::new(msg));
        }
        if let Some(msg) = state.palette_editor.poll() {
            state.toast = Some(Toast::new(msg));
        }

        if state.active.plays_audio() && !asking {
            state.master_volume.update(&rl, audio);
        }
        // The header's encoder holds the mouse: the tab hears none of it.
        if master_grip(&state).holds {
            rl.set_mouse_offset(POINTER_NOWHERE);
        }

        let tex = sprites.texture();
        match state.active {
            // The dialog takes the input.
            _ if asking => {}
            Tool::SheetEditor => {
                if let Some(msg) =
                    sheet_editor::handle_input(&mut rl, &mut state.sheet_editor, tex, dt)
                {
                    state.toast = Some(Toast::new(msg));
                }
            }
            Tool::SaveInspector => {
                if let Some(msg) = save_inspector::handle_input(&rl, &mut state.save_inspector) {
                    state.toast = Some(Toast::new(msg));
                }
            }
            Tool::PaletteEditor => {
                if let Some(msg) = palette_editor::handle_input(&mut rl, &mut state.palette_editor)
                {
                    state.toast = Some(Toast::new(msg));
                }
            }
            Tool::Instruments => {
                if let Some(msg) = instruments::handle_input(&mut rl, &mut state.instruments, dt) {
                    state.toast = Some(Toast::new(msg));
                }
            }
            Tool::Animations => {
                if let Some(msg) = animations::handle_input(&mut rl, &mut state.animations, tex, dt)
                {
                    state.toast = Some(Toast::new(msg));
                }
            }
            Tool::Sends => {
                if let Some(msg) = sends::handle_input(&mut rl, &mut state.sends) {
                    state.toast = Some(Toast::new(msg));
                }
            }
            Tool::Songs => {
                // The header's SPACE field opens the Sends tab.
                let opens_sends = songs::clicks_space(&rl, &state.songs);
                if let Some(msg) = songs::handle_input(&mut rl, &mut state.songs, dt) {
                    state.toast = Some(Toast::new(msg));
                }
                if opens_sends {
                    switch_tab(&mut state, Tool::Sends);
                }
            }
        }
        // The tab heard this frame's keys; it hears no more until the
        // dialog closes.
        if answer == close_dialog::Outcome::Opened {
            leave_tab(&mut state);
        }
        // Only the animation editor asks for a cursor other than the arrow.
        let want = match state.active {
            Tool::Animations => animations::cursor(&state.animations, rl.get_mouse_position()),
            _ => MouseCursor::MOUSE_CURSOR_DEFAULT,
        };
        if want != cursor {
            rl.set_mouse_cursor(want);
            cursor = want;
        }
        songs::tick(&mut state.songs);

        let grip = grip(&state);
        if grip.holds && !held_before {
            held_at = Some(window_point(mouse, dst));
        }
        if grip.locks_cursor && !cursor_locked {
            // raylib's DisableCursor moves the cursor to the window's
            // middle; putting it back keeps the drag's next frame from
            // reading that jump as a turn.
            rl.disable_cursor();
            rl.set_mouse_position(window_point(mouse, dst));
            cursor_locked = true;
        } else if !grip.locks_cursor && cursor_locked {
            // EnableCursor moves it to the middle too: back to the press.
            rl.enable_cursor();
            if let Some(at) = held_at {
                rl.set_mouse_position(at);
            }
            cursor_locked = false;
        }
        if !grip.holds {
            held_at = None;
        }
        // While a drag holds the mouse, through the frame it ends on, the
        // draw sees the pointer nowhere: no control looks hovered or
        // pressed, and none fires on the release. The same under the close
        // dialog.
        if grip.holds || held_before || mouse_hidden || state.close_dialog.is_open() {
            rl.set_mouse_offset(POINTER_NOWHERE);
        }

        {
            let mut d = rl.begin_drawing(&thread);
            // Same color as the canvas BG so the letterbox bars blend
            // seamlessly with the tool area at non-16:9 window shapes.
            d.clear_background(theme::BG);

            {
                let mut d_rt = d.begin_texture_mode(&thread, &mut canvas);
                d_rt.clear_background(theme::BG);

                let widths = TABS.map(|(_, label)| tab_label_width(&font, label));
                for ((tool, label), rect) in TABS.iter().zip(tab_rects(widths)) {
                    if tab_button(&mut d_rt, rect, label, state.active == *tool)
                        && state.pressed_tab == Some(*tool)
                    {
                        switch_tab(&mut state, *tool);
                    }
                }

                if state.active.plays_audio() {
                    state.master_volume.draw(&mut d_rt, &font);
                }

                match state.active {
                    Tool::SheetEditor => sheet_editor::draw(
                        &mut d_rt,
                        &font,
                        &state.sheet_editor,
                        tex,
                        sprites.source(),
                        sprites_path_display.as_deref(),
                    ),
                    Tool::SaveInspector => {
                        if let Some(msg) = save_inspector::draw(
                            &mut d_rt,
                            &font,
                            &mut state.save_inspector,
                            project_path,
                        ) {
                            state.toast = Some(Toast::new(msg));
                        }
                    }
                    Tool::PaletteEditor => {
                        if let Some(msg) =
                            palette_editor::draw(&mut d_rt, &font, &mut state.palette_editor)
                        {
                            state.toast = Some(Toast::new(msg));
                        }
                    }
                    Tool::Instruments => {
                        instruments::draw(&mut d_rt, &font, &mut state.instruments)
                    }
                    Tool::Animations => {
                        animations::draw(&mut d_rt, &font, &mut state.animations, tex);
                    }
                    Tool::Sends => {
                        if let Some(msg) = sends::draw(&mut d_rt, &font, &mut state.sends) {
                            state.toast = Some(Toast::new(msg));
                        }
                    }
                    Tool::Songs => {
                        songs::draw(&mut d_rt, &font, &mut state.songs, state.sends.space())
                    }
                }

                if let Some(toast) = &state.toast {
                    draw_toast(&mut d_rt, &font, &toast.message);
                }
                state.close_dialog.draw(&mut d_rt, &font);
            }
            // d_rt drops here, EndTextureMode called.
            // Now blit the canvas to the window with letterboxing.
            // Source rect has negative height because raylib render
            // textures are y-flipped (OpenGL convention).
            d.draw_texture_pro(
                canvas.texture(),
                Rectangle::new(0., 0., CANVAS_W, -CANVAS_H),
                dst,
                Vector2::zero(),
                0.0,
                Color::WHITE,
            );
        }

        if state.active == Tool::Instruments {
            instruments::after_draw(&mut state.instruments);
        }
        if state.active == Tool::Animations {
            animations::after_draw(&mut state.animations);
        }
    }

    Ok(())
}

/// Computes the largest canvas-aspect rectangle that fits inside the
/// given window dimensions, centered. Used for both the per-frame blit
/// and the mouse-coordinate remap.
fn letterbox_rect(win_w: i32, win_h: i32) -> Rectangle {
    let win_w = win_w.max(1) as f32;
    let win_h = win_h.max(1) as f32;
    let aspect = CANVAS_W / CANVAS_H;
    let (dw, dh) = if win_w / win_h > aspect {
        (win_h * aspect, win_h)
    } else {
        (win_w, win_w / aspect)
    };
    Rectangle::new((win_w - dw) * 0.5, (win_h - dh) * 0.5, dw, dh)
}

/// Resizes the launch window to the largest integer multiple of the
/// canvas that fits ~85% of the current monitor, then centers it.
/// Integer scaling matters: the canvas is blit-scaled to the window
/// each frame, and a fractional ratio bilinear-bleeds high-contrast
/// edges (visible under color-palette swatches against their labels).
/// At 1x / 2x / 3x the bleed disappears. Resizing after launch is
/// allowed to land on a fractional scale; that's the user's choice.
/// No-op if the monitor query returns garbage.
fn fit_initial_window(rl: &mut RaylibHandle) {
    let monitor = sola_raylib::window::get_current_monitor();
    let mw = sola_raylib::window::get_monitor_width(monitor);
    let mh = sola_raylib::window::get_monitor_height(monitor);
    if mw <= 0 || mh <= 0 {
        return;
    }
    let max_w = (mw as f32 * 0.85) as i32;
    let max_h = (mh as f32 * 0.85) as i32;
    let scale_w = max_w / CANVAS_W as i32;
    let scale_h = max_h / CANVAS_H as i32;
    let scale = scale_w.min(scale_h).max(1);
    let w = CANVAS_W as i32 * scale;
    let h = CANVAS_H as i32 * scale;
    rl.set_window_size(w, h);

    // Center on the current monitor. `get_monitor_position` returns the
    // monitor's top-left in the virtual desktop; offset by half of
    // (monitor - window) to center.
    let pos = sola_raylib::window::get_monitor_position(monitor);
    let cx = pos.x as i32 + (mw - w) / 2;
    let cy = pos.y as i32 + (mh - h) / 2;
    rl.set_window_position(cx, cy);
}

/// Dark theme for the tools window. Reads colors from `theme.rs` so
/// the per-tool draw code (text labels, hint lines, selection boxes)
/// stays visually aligned with the raygui styling done here.
///
/// `DEFAULT` props (indices 0..=14) propagate to every control
/// automatically. Extended props like `LINE_COLOR` / `BACKGROUND_COLOR`
/// only affect controls that look them up explicitly (e.g. `GuiPanel`
/// uses `LINE_COLOR` for its border and `BACKGROUND_COLOR` for its
/// body).
fn apply_theme(rl: &mut RaylibHandle) {
    use GuiControlProperty as P;
    use GuiDefaultProperty as D;

    let c = |color: Color| color.color_to_int();

    // Normal: surface base with the primary text color.
    rl.gui_set_style(
        GuiControl::DEFAULT,
        P::BORDER_COLOR_NORMAL,
        c(theme::BORDER),
    );
    rl.gui_set_style(GuiControl::DEFAULT, P::BASE_COLOR_NORMAL, c(theme::SURFACE));
    rl.gui_set_style(GuiControl::DEFAULT, P::TEXT_COLOR_NORMAL, c(theme::TEXT));
    // Focused: accent border highlights the hovered control while the
    // base stays subdued so the focus reads at a glance.
    rl.gui_set_style(
        GuiControl::DEFAULT,
        P::BORDER_COLOR_FOCUSED,
        c(theme::ACCENT),
    );
    rl.gui_set_style(
        GuiControl::DEFAULT,
        P::BASE_COLOR_FOCUSED,
        c(theme::SURFACE),
    );
    rl.gui_set_style(GuiControl::DEFAULT, P::TEXT_COLOR_FOCUSED, c(theme::TEXT));
    // Pressed: full accent fill so a depressed button is unmistakable.
    rl.gui_set_style(
        GuiControl::DEFAULT,
        P::BORDER_COLOR_PRESSED,
        c(theme::ACCENT),
    );
    rl.gui_set_style(GuiControl::DEFAULT, P::BASE_COLOR_PRESSED, c(theme::ACCENT));
    rl.gui_set_style(
        GuiControl::DEFAULT,
        P::TEXT_COLOR_PRESSED,
        c(theme::ON_ACCENT),
    );
    // Disabled: muted text on the same surface.
    rl.gui_set_style(
        GuiControl::DEFAULT,
        P::BORDER_COLOR_DISABLED,
        c(theme::BORDER),
    );
    rl.gui_set_style(
        GuiControl::DEFAULT,
        P::BASE_COLOR_DISABLED,
        c(theme::SURFACE),
    );
    rl.gui_set_style(
        GuiControl::DEFAULT,
        P::TEXT_COLOR_DISABLED,
        c(theme::TEXT_MUTED),
    );
    rl.gui_set_style(GuiControl::DEFAULT, P::BORDER_WIDTH, 1);

    // A text box being typed in: a dark field with an accent border. raygui
    // draws the text cursor in BORDER_COLOR_PRESSED, so the DEFAULT accent
    // fill above would hide it and leave a blank blue block.
    rl.gui_set_style(GuiControl::TEXTBOX, P::BASE_COLOR_PRESSED, c(theme::BG));
    rl.gui_set_style(GuiControl::TEXTBOX, P::TEXT_COLOR_PRESSED, c(theme::TEXT));

    // Tool panels (gui_panel) read BACKGROUND_COLOR for their body and
    // LINE_COLOR for their border.
    rl.gui_set_style(GuiControl::DEFAULT, D::BACKGROUND_COLOR, c(theme::SURFACE));
    rl.gui_set_style(GuiControl::DEFAULT, D::LINE_COLOR, c(theme::BORDER));

    // Panel header strip (raygui draws it as a STATUSBAR). SURFACE_HIGH
    // is just one notch lighter than the panel body so the header reads
    // as a title bar without needing a different hue.
    rl.gui_set_style(
        GuiControl::STATUSBAR,
        P::BORDER_COLOR_NORMAL,
        c(theme::BORDER),
    );
    rl.gui_set_style(
        GuiControl::STATUSBAR,
        P::BASE_COLOR_NORMAL,
        c(theme::SURFACE_HIGH),
    );
    rl.gui_set_style(GuiControl::STATUSBAR, P::TEXT_COLOR_NORMAL, c(theme::TEXT));
}

/// The tab bar, left to right: each tool and its label. The longest
/// names are cut (`Instr`, `Anim`), so all seven end before the header's
/// volume knob. Only a click switches tabs. The music tabs come first:
/// the instruments and the songs that play them.
const TABS: [(Tool, &str); 7] = [
    (Tool::Instruments, "Instr"),
    (Tool::Songs, "Song"),
    (Tool::PaletteEditor, "Palette"),
    (Tool::SheetEditor, "Sheet"),
    (Tool::Animations, "Anim"),
    (Tool::SaveInspector, "Saves"),
    (Tool::Sends, "Sends"),
];

/// A mouse offset that puts the pointer far off the canvas, where no
/// control is.
const POINTER_NOWHERE: Vector2 = Vector2 {
    x: -1.0e6,
    y: -1.0e6,
};

/// What the open tab's encoders and the header's ask of the window.
fn grip(state: &State) -> encoder::Grip {
    let tab = match state.active {
        Tool::Instruments => state.instruments.grip(),
        Tool::Songs => state.songs.grip(),
        Tool::Sends => state.sends.grip(),
        Tool::PaletteEditor => state.palette_editor.grip(),
        _ => encoder::Grip::default(),
    };
    tab.or(master_grip(state))
}

/// What the header's master volume encoder asks: nothing on a tab that
/// doesn't show it, where it isn't read, so a drag left on it when the
/// tab changed holds nothing.
fn master_grip(state: &State) -> encoder::Grip {
    if state.active.plays_audio() {
        state.master_volume.grip()
    } else {
        encoder::Grip::default()
    }
}

/// The window point (what raylib's `SetMousePosition` takes) of canvas
/// point `p`, with the canvas letterboxed into `dst`.
fn window_point(p: Vector2, dst: Rectangle) -> Vector2 {
    Vector2::new(
        dst.x + p.x * dst.width / CANVAS_W,
        dst.y + p.y * dst.height / CANVAS_H,
    )
}

const TAB_X: f32 = 20.0;
const TAB_Y: f32 = 20.0;
const TAB_H: f32 = 36.0;
const TAB_GAP: f32 = 4.0;
/// Room around a label inside its button, so raygui never clips it.
const TAB_PADDING: f32 = 20.0;

/// How wide a tab label draws at raygui's text size.
fn tab_label_width(font: &Font, label: &str) -> f32 {
    font.measure_text(label, (crate::font::MONOGRAM_SIZE * 2) as f32, 0.0)
        .x
}

/// The tab whose button holds `mouse`.
fn tab_at(mouse: Vector2, rects: [Rectangle; TABS.len()]) -> Option<Tool> {
    TABS.iter()
        .zip(rects)
        .find(|(_, r)| r.check_collision_point_rec(mouse))
        .map(|((tool, _), _)| *tool)
}

/// Each tab's button, packed left to right, sized to its label.
fn tab_rects<const N: usize>(label_widths: [f32; N]) -> [Rectangle; N] {
    let mut x = TAB_X;
    label_widths.map(|label_w| {
        let w = label_w + TAB_PADDING;
        let rect = Rectangle::new(x, TAB_Y, w, TAB_H);
        x += w + TAB_GAP;
        rect
    })
}

/// Tab-bar button. When `active`, swaps the NORMAL/FOCUSED color slots
/// to the PRESSED palette for the duration of this draw so the active
/// tab consistently reads as depressed regardless of mouse hover.
fn tab_button(d: &mut RaylibDrawHandle, rect: Rectangle, label: &str, active: bool) -> bool {
    use GuiControlProperty as P;

    if !active {
        return d.gui_button(rect, label);
    }

    let stash = [
        P::BASE_COLOR_NORMAL,
        P::BORDER_COLOR_NORMAL,
        P::TEXT_COLOR_NORMAL,
        P::BASE_COLOR_FOCUSED,
        P::BORDER_COLOR_FOCUSED,
        P::TEXT_COLOR_FOCUSED,
    ]
    .map(|p| (p, d.gui_get_style(GuiControl::BUTTON, p)));
    let pressed_base = d.gui_get_style(GuiControl::BUTTON, P::BASE_COLOR_PRESSED);
    let pressed_border = d.gui_get_style(GuiControl::BUTTON, P::BORDER_COLOR_PRESSED);
    let pressed_text = d.gui_get_style(GuiControl::BUTTON, P::TEXT_COLOR_PRESSED);
    for p in [P::BASE_COLOR_NORMAL, P::BASE_COLOR_FOCUSED] {
        d.gui_set_style(GuiControl::BUTTON, p, pressed_base);
    }
    for p in [P::BORDER_COLOR_NORMAL, P::BORDER_COLOR_FOCUSED] {
        d.gui_set_style(GuiControl::BUTTON, p, pressed_border);
    }
    for p in [P::TEXT_COLOR_NORMAL, P::TEXT_COLOR_FOCUSED] {
        d.gui_set_style(GuiControl::BUTTON, p, pressed_text);
    }

    let clicked = d.gui_button(rect, label);

    for (p, v) in stash {
        d.gui_set_style(GuiControl::BUTTON, p, v);
    }
    clicked
}

fn draw_toast(d: &mut RaylibDrawHandle, font: &Font, message: &str) {
    // Match the body text size used by the rest of the tools (raygui's
    // TEXT_SIZE = 2 * MONOGRAM_SIZE). The original 1x size came out way
    // smaller than the surrounding labels, which made the toast read as
    // a tooltip rather than a confirmation.
    let text_size = (crate::font::MONOGRAM_SIZE * 2) as f32;
    // One line per `\n`; the panel grows to fit the widest line.
    let line_h = text_size + 4.0;
    let lines: Vec<&str> = message.lines().collect();
    let widest = lines
        .iter()
        .map(|l| font.measure_text(l, text_size, 0.0).x)
        .fold(0.0, f32::max);
    let w = (widest + 28.0).max(420.0);
    let h = (56.0 - line_h) + line_h * lines.len().max(1) as f32;
    let x = CANVAS_W - w - 20.0;
    let y = CANVAS_H - h - 20.0;
    d.gui_panel(Rectangle::new(x, y, w, h), "");
    let top = y + (h - line_h * lines.len() as f32) * 0.5 + 2.0;
    for (i, line) in lines.iter().enumerate() {
        d.draw_text_ex(
            font,
            line,
            Vector2::new(x + 14.0, top + line_h * i as f32),
            text_size,
            0.0,
            theme::TEXT,
        );
    }
}

#[cfg(test)]
mod escape_tests {
    use super::*;

    fn state(project_dir: Option<&Path>) -> State {
        let palette = crate::palette::Palette::pico8();
        State::new(None, project_dir, 16, palette, false)
    }

    #[test]
    fn esc_asks_in_every_tab_with_nothing_to_cancel() {
        let mut state = state(None);
        for (tool, label) in TABS {
            switch_tab(&mut state, tool);
            assert!(!state.tab_takes_escape(), "{label}");
        }
    }

    #[test]
    fn esc_while_typing_a_name_is_the_tab_s_own() {
        let _engine = crate::audio_engine::lock_engine_for_test();
        let dir = tempfile::tempdir().unwrap();
        let mut state = state(Some(dir.path()));
        state.instruments.create_instrument(0);
        // Typing in a tab that isn't open takes nothing.
        switch_tab(&mut state, Tool::Sends);
        assert!(!state.tab_takes_escape());
        switch_tab(&mut state, Tool::Instruments);
        assert!(state.tab_takes_escape());
    }
}

#[cfg(test)]
mod tab_bar_tests {
    use super::*;

    fn rects() -> [Rectangle; TABS.len()] {
        let font = crate::font::bundled_for_measuring();
        tab_rects(TABS.map(|(_, label)| tab_label_width(font, label)))
    }

    #[test]
    fn a_press_is_on_a_tab_only_inside_its_button() {
        let rects = rects();
        let inside = |r: Rectangle| Vector2::new(r.x + 4.0, r.y + 4.0);
        assert_eq!(tab_at(inside(rects[0]), rects), Some(TABS[0].0));
        assert_eq!(tab_at(inside(rects[2]), rects), Some(TABS[2].0));
        // Below the tab bar, as a knob drag would start.
        assert_eq!(tab_at(Vector2::new(rects[0].x + 4.0, 200.0), rects), None);
    }

    #[test]
    fn the_sends_tab_is_last_and_plays_no_audio() {
        assert_eq!(TABS.last(), Some(&(Tool::Sends, "Sends")));
        assert!(!Tool::Sends.plays_audio());
    }

    #[test]
    fn the_instruments_tab_is_first_and_open_at_the_start() {
        let _engine = crate::audio_engine::lock_engine_for_test();
        assert_eq!(TABS[0], (Tool::Instruments, "Instr"));
        let palette = crate::palette::Palette::pico8();
        let dir = tempfile::tempdir().unwrap();
        for project in [None, Some(dir.path())] {
            let state = State::new(None, project, 16, palette.clone(), false);
            assert_eq!(state.active, Tool::Instruments);
        }
    }

    #[test]
    fn the_songs_tab_is_second_and_plays_audio() {
        let at = TABS.iter().position(|(tool, _)| *tool == Tool::Songs);
        assert_eq!(at, Some(1));
        assert_eq!(TABS[1].1, "Song");
        assert!(Tool::Songs.plays_audio());
    }

    #[test]
    fn every_tool_has_one_tab() {
        let tools = [
            Tool::SheetEditor,
            Tool::SaveInspector,
            Tool::PaletteEditor,
            Tool::Instruments,
            Tool::Animations,
            Tool::Sends,
            Tool::Songs,
        ];
        for tool in tools {
            let tabs = TABS.iter().filter(|(t, _)| *t == tool).count();
            assert_eq!(tabs, 1, "{tool:?}");
        }
        assert_eq!(TABS.len(), tools.len());
    }

    #[test]
    fn no_tab_label_names_a_key() {
        for (_, label) in TABS {
            assert!(!label.contains('['), "{label}");
        }
    }

    #[test]
    fn every_tab_label_fits_inside_its_button() {
        let font = crate::font::bundled_for_measuring();
        for ((_, label), rect) in TABS.iter().zip(rects()) {
            assert!(tab_label_width(font, label) + 16.0 <= rect.width, "{label}");
        }
    }

    #[test]
    fn tabs_do_not_overlap_each_other() {
        let rects = rects();
        for pair in rects.windows(2) {
            assert!(pair[0].x + pair[0].width < pair[1].x);
        }
    }

    #[test]
    fn the_last_tab_ends_before_the_volume_label() {
        let font = crate::font::bundled_for_measuring();
        let last = rects()[TABS.len() - 1];
        assert!(
            last.x + last.width + 8.0 <= master_volume::left_edge(font),
            "tabs end at {}, volume label starts at {}",
            last.x + last.width,
            master_volume::left_edge(font)
        );
    }
}

#[cfg(test)]
mod open_file_tests {
    use super::*;

    /// A project whose folders each hold `a.lua`, which a tab opens by
    /// itself, and `b.lua` with `text`; and the window opened on
    /// `<folder>/b.lua`. Opening a project loads its samples into the global
    /// engine, so the test holds its lock.
    fn opened_on(folder: &str, text: &str) -> (tempfile::TempDir, State) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("main.lua"), "").unwrap();
        for f in ["instruments", "songs", "animations"] {
            std::fs::create_dir(dir.path().join(f)).unwrap();
            std::fs::write(dir.path().join(f).join("a.lua"), "return {}").unwrap();
        }
        let path = dir.path().join(folder).join("b.lua");
        std::fs::write(&path, text).unwrap();
        let opening = Opening::of(path.to_str().unwrap()).unwrap();
        let palette = crate::palette::Palette::pico8();
        let project = opening.project_dir.as_deref();
        let mut state = State::new(opening.project_path.as_deref(), project, 16, palette, false);
        state.open(&opening.file.unwrap());
        (dir, state)
    }

    #[test]
    fn an_instrument_file_opens_in_the_instr_tab() {
        let _engine = crate::audio_engine::lock_engine_for_test();
        let text = include_str!("../../examples/band/instruments/bass.lua");
        let (_dir, state) = opened_on("instruments", text);
        assert_eq!(state.active, Tool::Instruments);
        assert_eq!(state.instruments.open_file(), Some(("b", false)));
    }

    #[test]
    fn a_song_file_opens_in_the_song_tab() {
        let _engine = crate::audio_engine::lock_engine_for_test();
        let text = song_doc::save(&song_doc::new_song());
        let (_dir, state) = opened_on("songs", &text);
        assert_eq!(state.active, Tool::Songs);
        assert_eq!(state.songs.open_file(), Some(("b", false)));
    }

    #[test]
    fn an_animation_file_opens_in_the_anim_tab() {
        let _engine = crate::audio_engine::lock_engine_for_test();
        let text = include_str!("../../examples/animation/animations/cat.lua");
        let (_dir, state) = opened_on("animations", text);
        assert_eq!(state.active, Tool::Animations);
        assert_eq!(state.animations.open_file(), Some(("b", false)));
    }

    #[test]
    fn a_file_that_is_not_plain_data_opens_read_only() {
        let _engine = crate::audio_engine::lock_engine_for_test();
        let text = "local x = math.random()\nreturn { x }\n";
        let (_dir, state) = opened_on("instruments", text);
        assert_eq!(state.instruments.open_file(), Some(("b", true)));
        let (_dir, state) = opened_on("songs", text);
        assert_eq!(state.songs.open_file(), Some(("b", true)));
        let (_dir, state) = opened_on("animations", text);
        assert_eq!(state.animations.open_file(), Some(("b", true)));
    }
}
