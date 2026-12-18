//! Nekomata tools window. Hosts the shell (fixed 1280x720 window, tab bar,
//! shared toast, asset loading + live reload); individual tools live in
//! sibling modules and expose a small `State` + `handle_input` + `draw`
//! API.

mod anim_doc;
mod animations;
mod audition;
mod color_palette;
mod editor_file;
mod encoder;
pub(crate) mod factory_presets;
mod instrument_banks;
mod instrument_doc;
mod instruments;
mod jukebox;
mod master_volume;
#[cfg(test)]
pub(crate) mod measure;
pub(crate) mod migrate;
mod model_init;
mod patch_rename;
mod pattern_doc;
pub(crate) use pattern_doc::MAX_TRACKS;
mod patterns;
mod piano;
mod pitch;
mod restricted_loader;
mod save_inspector;
mod scope;
mod sends;
mod sends_doc;
mod sheet_reload;
mod sheet_view;
mod song_doc;
mod song_time;
mod songs;
mod step_cell;
pub(super) mod theme;
mod tilepicker;
mod timeline;

use crate::assets::{MusicLibrary, SfxLibrary};
use crate::vfs::{FsBacked, VirtualFs};
use sola_raylib::prelude::*;
use std::path::{Path, PathBuf};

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
    Jukebox,
    TilePicker,
    SaveInspector,
    ColorPalette,
    Instruments,
    Animations,
    Patterns,
    Sends,
    Songs,
}

impl Tool {
    /// Whether the tab plays sound, so the header shows the master volume.
    fn plays_audio(self) -> bool {
        matches!(
            self,
            Tool::Jukebox | Tool::Instruments | Tool::Patterns | Tool::Songs
        )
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
    jukebox: jukebox::State,
    tilepicker: tilepicker::State,
    save_inspector: save_inspector::State,
    color_palette: color_palette::State,
    instruments: instruments::State,
    animations: animations::State,
    patterns: patterns::State,
    sends: sends::State,
    songs: songs::State,
    master_volume: master_volume::MasterVolume,
    /// The tab the mouse button went down on. A tab opens only on a click
    /// that starts and ends on it, so a knob drag released over the tab
    /// bar doesn't switch tabs.
    pressed_tab: Option<Tool>,
    toast: Option<Toast>,
}

pub fn run(project_path: Option<&str>) -> crate::Result<()> {
    let project_dir = project_path.and_then(resolve_project_dir);
    let vfs = project_dir
        .as_ref()
        .map(|d| FsBacked::from_project_dir(d.clone()));
    // Read the project's `_config()` once at startup so tools that
    // depend on its values (currently the tilepicker's grid size)
    // pick up overrides like `sprite_size`. Falls back to defaults
    // when there's no project path.
    let project_config = match project_dir.as_ref() {
        Some(dir) => crate::config::Config::read_for_export(&dir.join("main.lua")),
        None => crate::config::Config::default(),
    };
    let sfx_dir_display = project_dir.as_ref().map(|d| d.join("sfx"));
    let music_dir_display = project_dir.as_ref().map(|d| d.join("music"));
    let sprites_path_display = project_dir.as_ref().map(|d| d.join("sprites.png"));
    // The tools UI uses its own dark theme (see `theme.rs`) for chrome,
    // independent of whatever palette the project ships. The
    // ColorPalette tool still reads `palette.png` itself (see
    // `color_palette::State::new`) to show the user's custom palette
    // in its swatches.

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
    // The preview plays through the project's sends, as the game does.
    let mut sends = vfs
        .as_ref()
        .map(|v| crate::sends::SendsFile::load(v, crate::audio_engine::engine()));

    let mut sfx = match (&audio, &vfs) {
        (Some(a), Some(v)) => SfxLibrary::load(a, v),
        _ => SfxLibrary::empty(),
    };
    let mut music_lib: MusicLibrary<'_> = match (&audio, &vfs) {
        (Some(a), Some(v)) => MusicLibrary::load(a, v),
        _ => MusicLibrary::empty(),
    };

    let mut sprites = sheet_reload::LiveSheet::new();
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

    let mut state = State {
        active: Tool::Jukebox,
        jukebox: jukebox::State::new(&sfx, music_lib.track_names()),
        tilepicker: tilepicker::State::new(project_config.sprite_size),
        save_inspector: save_inspector::State::new(project_path),
        color_palette: color_palette::State::new(
            vfs.as_ref().map(|v| v as &dyn crate::vfs::VirtualFs),
        ),
        instruments: instruments::State::new(project_dir.as_deref(), audio.is_some()),
        animations: animations::State::new(project_dir.as_deref(), project_config.sprite_size),
        patterns: patterns::State::new(project_dir.as_deref(), audio.is_some()),
        sends: sends::State::new(project_dir.as_deref()),
        songs: songs::State::new(project_dir.as_deref(), audio.is_some()),
        master_volume: master_volume::MasterVolume::new(),
        pressed_tab: None,
        toast: None,
    };

    // Track palette.png mtime so the ColorPalette tool live-reloads
    // when the user edits / drops in / removes the file mid-session.
    let mut palette_mtime = vfs.as_ref().and_then(|v| v.palette_mtime());

    let mut cursor = MouseCursor::MOUSE_CURSOR_DEFAULT;
    while !rl.window_should_close() {
        let dt = rl.get_frame_time();

        // Remap mouse coords into canvas space so raygui and every
        // get_mouse_position() call sees canvas pixels regardless of
        // window size. Recompute every frame; cheap and avoids a
        // stale-on-resize bug.
        let dst = letterbox_rect(rl.get_screen_width(), rl.get_screen_height());
        rl.set_mouse_offset(Vector2::new(-dst.x, -dst.y));
        rl.set_mouse_scale(CANVAS_W / dst.width, CANVAS_H / dst.height);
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

        if let (Some(a), Some(v)) = (&audio, &vfs)
            && sfx.reload_if_changed(a, v)
        {
            state.jukebox.refresh_names(&sfx);
            crate::msg::info!("jukebox reloaded sfx ({} sound(s))", sfx.len());
        }

        if let (Some(a), Some(v)) = (&audio, &vfs)
            && music_lib.reload_if_changed(a, v)
        {
            state.jukebox.refresh_music_names(music_lib.track_names());
            crate::msg::info!("jukebox reloaded music ({} track(s))", music_lib.len());
        }
        // raylib's music streams need an update each frame to refill the
        // audio buffer, even when the jukebox tab isn't active.
        music_lib.update();

        // Every tab that shows the sheet hears its new size, so a
        // selection the new sheet lacks is dropped.
        if let Some(v) = vfs.as_ref()
            && let Some((w, h)) = sprites.poll(&mut rl, &thread, v)
        {
            state.tilepicker.sheet_reloaded(w, h);
            state.animations.sheet_reloaded(w, h);
            crate::msg::info!("tools loaded sprites.png ({w}x{h})");
        }

        if let Some(v) = vfs.as_ref() {
            let cur = v.palette_mtime();
            if cur != palette_mtime {
                palette_mtime = cur;
                state.color_palette.reload(Some(v));
                crate::msg::info!("tools reloaded palette.png");
            }
        }
        if let (Some(v), Some(sends)) = (vfs.as_ref(), sends.as_mut())
            && sends.reload_if_changed(v, crate::audio_engine::engine())
        {
            crate::msg::info!("tools reloaded {}", crate::sends::FILE);
        }
        state.sends.poll();

        // While a tab takes typed text, its keys are its own: no tab
        // shortcuts, and Escape cancels the typing instead of quitting.
        // The Patterns tab takes Escape for its edit mode, and the Songs
        // tab to go up a level from its chain pane and phrase screen.
        let typing = (state.active == Tool::Instruments && state.instruments.is_typing())
            || (state.active == Tool::Animations && state.animations.is_typing())
            || (state.active == Tool::Sends && state.sends.is_typing())
            || (state.active == Tool::Songs && state.songs.is_typing());
        let quits = !typing
            && state.active != Tool::Patterns
            && !(state.active == Tool::Songs && state.songs.takes_escape());
        rl.set_exit_key(quits.then_some(KeyboardKey::KEY_ESCAPE));

        // Global tab shortcuts. Applied before per-tool input so switching
        // takes effect on the same frame. The Instruments tab keeps the number
        // keys: they are its piano's sharps, as they are the Patterns and
        // Songs tabs'.
        if !typing
            && !matches!(
                state.active,
                Tool::Instruments | Tool::Patterns | Tool::Songs
            )
        {
            // Number key N opens the Nth tab.
            for (key, (tool, _)) in TAB_KEYS.into_iter().zip(TABS) {
                if rl.is_key_pressed(key) {
                    state.active = tool;
                }
            }
        }

        if state.active.plays_audio() {
            state.master_volume.update(&rl, audio);
        }

        let tex = sprites.texture();
        match state.active {
            Tool::Jukebox => jukebox::handle_input(&rl, &mut state.jukebox, &sfx, &mut music_lib),
            Tool::TilePicker => {
                if let Some(msg) = tilepicker::handle_input(&mut rl, &mut state.tilepicker, tex, dt)
                {
                    state.toast = Some(Toast::new(msg));
                }
            }
            Tool::SaveInspector => {
                if let Some(msg) = save_inspector::handle_input(&rl, &mut state.save_inspector) {
                    state.toast = Some(Toast::new(msg));
                }
            }
            Tool::ColorPalette => {
                if let Some(msg) = color_palette::handle_input(&mut rl, &mut state.color_palette) {
                    state.toast = Some(Toast::new(msg));
                }
            }
            Tool::Instruments => {
                if let Some(msg) = instruments::handle_input(&mut rl, &mut state.instruments, dt) {
                    state.toast = Some(Toast::new(msg));
                }
                // The rename rewrote the pattern files' links: the open
                // pattern follows, keeping its undo.
                if let Some((old, new, rewritten)) = state.instruments.take_renamed() {
                    state.patterns.patch_renamed(&old, &new, &rewritten);
                }
            }
            Tool::Patterns => {
                if let Some(msg) = patterns::handle_input(&mut rl, &mut state.patterns, dt) {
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
                if let Some(msg) = songs::handle_input(&mut rl, &mut state.songs, dt) {
                    state.toast = Some(Toast::new(msg));
                }
            }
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
        // The pattern preview keeps time whichever tab shows.
        patterns::tick(&mut state.patterns);
        songs::tick(&mut state.songs);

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
                        state.active = *tool;
                    }
                }

                if state.active.plays_audio() {
                    state.master_volume.draw(&mut d_rt, &font);
                }

                match state.active {
                    Tool::Jukebox => jukebox::draw(
                        &mut d_rt,
                        &font,
                        &mut state.jukebox,
                        &sfx,
                        &mut music_lib,
                        project_path,
                        sfx_dir_display.as_deref(),
                        music_dir_display.as_deref(),
                    ),
                    Tool::TilePicker => tilepicker::draw(
                        &mut d_rt,
                        &font,
                        &state.tilepicker,
                        tex,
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
                    Tool::ColorPalette => {
                        color_palette::draw(&mut d_rt, &font, &state.color_palette);
                    }
                    Tool::Instruments => {
                        instruments::draw(&mut d_rt, &font, &mut state.instruments)
                    }
                    Tool::Animations => {
                        animations::draw(&mut d_rt, &font, &mut state.animations, tex);
                    }
                    Tool::Patterns => patterns::draw(&mut d_rt, &font, &mut state.patterns),
                    Tool::Sends => {
                        if let Some(msg) = sends::draw(&mut d_rt, &font, &mut state.sends) {
                            state.toast = Some(Toast::new(msg));
                        }
                    }
                    Tool::Songs => songs::draw(&mut d_rt, &font, &mut state.songs),
                }

                if let Some(toast) = &state.toast {
                    draw_toast(&mut d_rt, &font, &toast.message);
                }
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

        // Auto-play on selection change (covers mouse click into the
        // list_view which we can't intercept until after the draw returns).
        if state.active == Tool::Jukebox {
            jukebox::auto_play(&mut state.jukebox, &sfx);
        }
        if state.active == Tool::Instruments {
            instruments::after_draw(&mut state.instruments);
        }
        if state.active == Tool::Animations {
            animations::after_draw(&mut state.animations);
        }
        if state.active == Tool::Patterns {
            patterns::after_draw(&mut state.patterns);
            // "Open in Instrument editor" on a track header.
            if let Some(patch) = state.patterns.take_open_patch() {
                state.instruments.select(&patch);
                state.active = Tool::Instruments;
            }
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

/// Resolves the `nekomata tools <path>` arg to a project directory:
///   - a directory is used directly
///   - anything that resolves via `cli::resolve_script_path` uses its parent dir
///   - otherwise None (tools open with no project loaded)
fn resolve_project_dir(path: &str) -> Option<PathBuf> {
    let p = Path::new(path);
    if p.is_dir() {
        return Some(p.to_path_buf());
    }
    let script = crate::cli::resolve_script_path(path).ok()?;
    Path::new(&script)
        .parent()
        .map(|parent| parent.to_path_buf())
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

/// The tab bar, left to right: each tool and its label, with the number
/// key that switches to it. The labels go without a space before the key,
/// and the longest names are cut (`Instr`, `Anim`), so all nine end
/// before the header's volume knob.
const TABS: [(Tool, &str); 9] = [
    (Tool::Jukebox, "Jukebox[1]"),
    (Tool::Instruments, "Instr[2]"),
    (Tool::Patterns, "Patterns[3]"),
    (Tool::ColorPalette, "Palette[4]"),
    (Tool::TilePicker, "Tiles[5]"),
    (Tool::Animations, "Anim[6]"),
    (Tool::SaveInspector, "Saves[7]"),
    (Tool::Sends, "Sends[8]"),
    (Tool::Songs, "Song[9]"),
];

/// The number keys that open the tabs, in [`TABS`] order.
const TAB_KEYS: [KeyboardKey; 9] = [
    KeyboardKey::KEY_ONE,
    KeyboardKey::KEY_TWO,
    KeyboardKey::KEY_THREE,
    KeyboardKey::KEY_FOUR,
    KeyboardKey::KEY_FIVE,
    KeyboardKey::KEY_SIX,
    KeyboardKey::KEY_SEVEN,
    KeyboardKey::KEY_EIGHT,
    KeyboardKey::KEY_NINE,
];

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
    fn each_tab_label_names_the_number_key_that_opens_it() {
        assert_eq!(TAB_KEYS.len(), TABS.len());
        for (i, (_, label)) in TABS.iter().enumerate() {
            assert!(label.ends_with(&format!("[{}]", i + 1)), "{label}");
        }
    }

    #[test]
    fn the_sends_tab_opens_with_the_eight_key() {
        let at = TABS.iter().position(|(tool, _)| *tool == Tool::Sends);
        assert_eq!(at, Some(7));
        assert_eq!(TABS[7].1, "Sends[8]");
        assert_eq!(TAB_KEYS[7], KeyboardKey::KEY_EIGHT);
        assert!(!Tool::Sends.plays_audio());
    }

    #[test]
    fn the_songs_tab_opens_with_the_nine_key_and_plays_audio() {
        let at = TABS.iter().position(|(tool, _)| *tool == Tool::Songs);
        assert_eq!(at, Some(8));
        assert_eq!(TAB_KEYS[8], KeyboardKey::KEY_NINE);
        assert!(Tool::Songs.plays_audio());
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
