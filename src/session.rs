//! The interactive game session: runs the raylib event loop, calls the
//! **Game**'s `_update` / `_draw` each frame, and renders. The Game
//! ([`crate::game`]) owns the Lua state, script **live reload**, **reset**
//! and **menu items**; the session asks it to poll for a reload or reset,
//! and reloads the assets that need the GPU or audio device (sprites,
//! images, palette, sounds, music, shader) when the Game says live reload
//! is on.
//!
//! State lives on a `Session` struct so we can drive frames identically on
//! native (a `while session.frame() {}` loop) and on emscripten (handing
//! the struct to `emscripten_set_main_loop_arg`, which yields to the
//! browser between frames). The web build links without ASYNCIFY, so
//! nothing on the web path may call `emscripten_sleep`.

use crate::api::draw_fns;
use crate::api::engine::InputBridge;
use crate::api::engine::{SprBatchExArgs, TriBatchArgs, sprite_batch};
use crate::api::{fallible, fallible_at_caller, record_err};
use crate::assets::{MusicLibrary, SheetImages, SpriteSheet};
use crate::bindings::LayeredBindings;
use crate::camera::Camera;
#[cfg(desktop)]
use crate::capture::{Recorder, save_screenshot};
use crate::config::Config;
use crate::effect::Effects;
use crate::game::{Callbacks, EngineLink, FrameBorrow, GC_PAUSE, GC_STEPMUL, GC_STEPSIZE, Game};
use crate::images::{ImageIndex, ImageTextures};
use crate::input;
use crate::palette::{color, tinted};
use crate::pause::{PauseAction, PauseMenu};
use crate::render::{SrcRect, draw_error_overlay, draw_render_target, game_view_transform};
use crate::shader::ShaderManager;
use crate::tri_batch::Source;
use crate::tri_batch::renderer::{Projection, TriangleRenderer};
use crate::vfs::VirtualFs;

use mlua::prelude::*;
use sola_raylib::prelude::*;
use std::rc::Rc;

/// Argument tuple for `gfx.sspr_ex`: `(sx, sy, sw, sh, dx, dy, dw, dh,
/// flip_x, flip_y, rotation_rad, tint_idx, alpha)`. Aliased so the
/// closure signature stays readable.
type SsprExArgs = (
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    f32,
    bool,
    bool,
    f32,
    i32,
    f32,
);

/// Argument tuple for `gfx.spr_ex`: `(idx, x, y, flip_x, flip_y,
/// rotation_rad, tint_idx, alpha)`.
type SprExArgs = (i32, f32, f32, bool, bool, f32, i32, f32);

/// Argument tuple for `gfx.img_ex`: `(name, x, y, flip_x, flip_y,
/// rotation_rad, tint_idx, alpha)`.
type ImgExArgs = (LuaString, f32, f32, bool, bool, f32, i32, f32);

/// Argument tuple for `gfx.img_sspr`: `(name, sx, sy, sw, sh, dx, dy,
/// alpha?)`.
type ImgSsprArgs = (LuaString, f32, f32, f32, f32, f32, f32, Option<f32>);

/// Fraction of the monitor the default initial window aims to fill.
#[cfg(desktop)]
const INITIAL_WINDOW_FRACTION: f32 = 0.66;

/// Nudge applied before flooring in `initial_window_scale`, so a fit just
/// short of the next whole scale (3.96x) takes that scale instead of
/// opening a much smaller window.
#[cfg(desktop)]
const FIT_EPSILON: f32 = 0.05;

/// Largest integer scale of `res` that fits within `INITIAL_WINDOW_FRACTION`
/// of the monitor. Never below 1, so a game larger than the display still
/// returns 1 (the caller maximizes in that case).
#[cfg(desktop)]
fn initial_window_scale(res: crate::config::Resolution, monitor_w: i32, monitor_h: i32) -> u32 {
    let fit_w = (monitor_w as f32 * INITIAL_WINDOW_FRACTION / res.w + FIT_EPSILON).floor() as i32;
    let fit_h = (monitor_h as f32 * INITIAL_WINDOW_FRACTION / res.h + FIT_EPSILON).floor() as i32;
    fit_w.min(fit_h).max(1) as u32
}

/// Resolves a plain `gfx` draw call's optional trailing alpha (0..1,
/// `nil` = fully opaque) into a palette color. Shared by every shape,
/// text, and sprite draw so opacity is a uniform trailing param.
fn shape_color(idx: i32, alpha: Option<f32>) -> Color {
    match alpha {
        Some(a) => tinted(idx, a),
        None => color(idx),
    }
}

/// The `_ex` draw path shared by `gfx.spr_ex`, `gfx.sspr_ex`,
/// `gfx.img_ex` and `gfx.img_sspr_ex`: draws `src` of `tex` into the
/// `dw` x `dh` rect whose top-left is `(dx, dy)`, flipped, rotated
/// around the rect's centre, and tinted.
#[allow(clippy::too_many_arguments)]
fn draw_texture_ex(
    d: &mut impl RaylibDraw,
    tex: &Texture2D,
    src: SrcRect,
    (dx, dy, dw, dh): (f32, f32, f32, f32),
    flip_x: bool,
    flip_y: bool,
    rotation: f32,
    tint_idx: i32,
    alpha: f32,
) {
    // Negative source dimensions flip the texture in `draw_texture_pro`.
    let source = Rectangle {
        x: src.x,
        y: src.y,
        width: if flip_x { -src.w } else { src.w },
        height: if flip_y { -src.h } else { src.h },
    };
    // Rotate around the center of the dest rect: shift dest by half its
    // size so (dx, dy) stays the visual top-left at rotation 0, and pass
    // origin = half-size as the pivot.
    let half_w = dw / 2.0;
    let half_h = dh / 2.0;
    let dest = Rectangle {
        x: dx.round() + half_w,
        y: dy.round() + half_h,
        width: dw,
        height: dh,
    };
    d.draw_texture_pro(
        tex,
        source,
        dest,
        Vector2::new(half_w, half_h),
        rotation.to_degrees(),
        tinted(tint_idx, alpha),
    );
}

/// The plain draw path shared by `gfx.spr`, `gfx.sspr`, `gfx.img` and
/// `gfx.img_sspr`: draws `src` of `tex` at 1:1 with its top-left at
/// `(dx, dy)`, untinted, with an optional alpha.
fn draw_texture_plain(
    d: &mut impl RaylibDraw,
    tex: &Texture2D,
    src: SrcRect,
    dx: f32,
    dy: f32,
    alpha: Option<f32>,
) {
    let source = Rectangle {
        x: src.x,
        y: src.y,
        width: src.w,
        height: src.h,
    };
    d.draw_texture_rec(
        tex,
        source,
        Vector2::new(dx.round(), dy.round()),
        shape_color(0, alpha),
    );
}

/// The lookup shared by the `gfx.img*` draw calls: finds image `name`
/// and calls `draw` with its texture and `src` (the whole image when
/// None). A missing image draws nothing and is noted for the dev-mode
/// casing warning.
fn draw_image(
    textures: &ImageTextures,
    index: &std::cell::RefCell<ImageIndex>,
    name: &LuaString,
    src: Option<(f32, f32, f32, f32)>,
    draw: impl FnOnce(&Texture2D, SrcRect),
) {
    let name = name.to_string_lossy();
    let Some(tex) = textures.find(&name) else {
        index.borrow().note_miss(&name);
        return;
    };
    let src = match src {
        Some((x, y, w, h)) => SrcRect { x, y, w, h },
        None => SrcRect::whole(tex.width, tex.height),
    };
    draw(tex, src);
}

/// Draw semi-transparent things into the render target correctly.
///
/// By default raylib blends the destination alpha channel the same way
/// it blends color, so a semi-transparent draw makes the render target
/// itself partly transparent there. Blitted over the window's black
/// background, those areas then look darker than they should.
///
/// This blends color normally but keeps the render target's alpha
/// opaque. Uses FFI because sola-raylib doesn't expose these functions
/// and constants (yet).
fn begin_rt_blend() {
    use sola_raylib::ffi;
    // SAFETY: plain rlgl state calls on the main thread, inside an
    // active texture mode; paired with `end_rt_blend`.
    unsafe {
        ffi::rlSetBlendFactorsSeparate(
            ffi::RL_SRC_ALPHA as i32,
            ffi::RL_ONE_MINUS_SRC_ALPHA as i32,
            ffi::RL_ONE as i32,
            ffi::RL_ONE_MINUS_SRC_ALPHA as i32,
            ffi::RL_FUNC_ADD as i32,
            ffi::RL_FUNC_ADD as i32,
        );
        ffi::BeginBlendMode(ffi::BlendMode::BLEND_CUSTOM_SEPARATE as i32);
    }
}

/// The **Camera**'s one translation around `_draw` (ADR 0019): pushed
/// before the call, popped when dropped, so it is popped even when
/// `_draw` raises and the overlays drawn after it stay unshifted.
/// rlgl applies it to each vertex as it is submitted, so no drawing
/// function knows about it, and `gfx.clear` (a plain clear of the
/// render target) ignores it.
struct CameraTranslation;

impl CameraTranslation {
    fn push(offset: (i32, i32)) -> Self {
        // SAFETY: plain rlgl matrix calls on the main thread, inside an
        // active texture mode; `drop` pops what this pushes.
        unsafe {
            sola_raylib::ffi::rlPushMatrix();
            Self::translate(offset);
        }
        Self
    }

    /// Replaces the pushed translation with one for `offset`, so a
    /// mid-frame `gfx.camera` never grows the matrix stack.
    fn replace(&self, offset: (i32, i32)) {
        // SAFETY: as in `push`; `self` holds the one pushed matrix.
        unsafe {
            sola_raylib::ffi::rlPopMatrix();
            sola_raylib::ffi::rlPushMatrix();
            Self::translate(offset);
        }
    }

    /// Draws world point `p` at `p - offset`.
    unsafe fn translate((x, y): (i32, i32)) {
        // SAFETY: the caller has pushed a matrix for this translation.
        unsafe { sola_raylib::ffi::rlTranslatef(-(x as f32), -(y as f32), 0.0) }
    }
}

impl Drop for CameraTranslation {
    fn drop(&mut self) {
        // SAFETY: pops the matrix `push` pushed.
        unsafe { sola_raylib::ffi::rlPopMatrix() }
    }
}

/// Restores the default `BLEND_ALPHA` after [`begin_rt_blend`].
fn end_rt_blend() {
    // SAFETY: plain rlgl state call on the main thread.
    unsafe { sola_raylib::ffi::EndBlendMode() }
}

/// Installs the project's **palette** as the active palette: the
/// **source palette** (`palette.png`, or Pico-8's) with the **palette
/// edits** applied, logging the palette's warnings. A malformed file
/// logs a warning and falls back (to Pico-8's colors, or to the source
/// palette), never a hard failure at session start.
pub(crate) fn load_palette_from_vfs(vfs: &dyn VirtualFs) {
    let palettes = crate::assets::read_palettes(vfs);
    for warning in &palettes.warnings {
        crate::msg::warn!("{warning}");
    }
    let palette = palettes.into_palette();
    if palette.colors() != crate::palette::Palette::pico8().colors() {
        let n = palette.len();
        crate::msg::info!(
            "loaded the palette ({n} color{})",
            if n == 1 { "" } else { "s" }
        );
    }
    crate::palette::set_active(palette);
}

/// All long-lived session state. Constructed once, frame() called once per
/// iteration. Owning everything (rather than holding references) lets us
/// pass a stable pointer to emscripten_set_main_loop_arg.
///
/// Field order matters: structs drop fields in declaration order, so GPU
/// resources (`rt`, `sprites`, `triangles`) must come before `rl`.
/// Otherwise `rl`'s
/// `Drop` calls `CloseWindow` first, killing the GL context, and the
/// subsequent texture unloads segfault.
struct Session {
    // GPU resources: dropped first, while the GL context is still alive.
    rt: RenderTexture2D,
    sprites: SpriteSheet,
    /// Textures behind the `gfx.img*` draw calls.
    image_textures: ImageTextures,
    /// Draws `gfx.tri_batch`, with a shader it loads at the first batch.
    triangles: TriangleRenderer,
    #[cfg(feature = "proto3d")]
    scene3d: crate::proto3d::Scene3d,
    /// Holds the mouse inside the game view when the game asks.
    mouse_grab: crate::mouse_grab::MouseGrab,
    /// The **game** this session runs. Its engine link owns the active
    /// post-process `Shader` (a GPU resource), so the game must drop
    /// before `rl`, for the same reason `rt` does: its `Drop`
    /// (UnloadShader) needs the GL context alive.
    game: Game,
    /// Bundled monogram font. Used for all engine UI overlays
    /// (FPS, REC indicator, pause menu, error overlay) so layout
    /// doesn't break when the user supplies an unusually-sized custom
    /// font. Leaked to `'static` so closures can hold it; reclaimed at
    /// process exit.
    font: &'static Font,

    /// CPU snapshot of the most recently rendered frame, refreshed at
    /// the end of every `frame()` and read by `gfx.get_px(x, y)` in the
    /// next tick's `_update` and `_draw`. `None` on the first frame;
    /// `gfx.get_px` returns `nil` until the first snapshot exists.
    screen_pixels: Option<crate::pixels::Pixels>,

    /// Latched true the first time a game calls `gfx.get_px`. The
    /// per-frame screen snapshot reads the render target back from the
    /// GPU, which is slow (notably on web), so only games that use
    /// `gfx.get_px` pay for it.
    screen_px_used: std::cell::Cell<bool>,

    /// `audio` is leaked to give it a `'static` lifetime so `Sound<'static>`
    /// can be stored alongside it in the same struct without self-reference
    /// pain. The audio device lives for program lifetime anyway; this is
    /// not a real leak (process exit reclaims it).
    audio: Option<&'static RaylibAudio>,

    /// mtimes of `palette.png` and the palette edits file at the last
    /// load, for live-reload detection. Empty when the project has
    /// neither (or the backend has no mtimes, e.g. bundled games).
    palette_stamp: crate::assets::PaletteStamp,
    /// Whether the **debug overlay** is showing (toggled with backtick).
    show_debug: bool,
    /// One-shot guard for the display/scaling diagnostic, logged on an
    /// early frame (once the window size settles) rather than during setup.
    display_logged: bool,

    /// Wall-clock seconds since the session started. Mirrored into the
    /// `neko.elapsed` Lua field at the start of each frame, before
    /// `_update`. f64 to avoid f32 precision drift over hour-long runs.
    elapsed: f64,

    /// Real time (raylib's clock, unaffected by hitstop, slow-mo or
    /// pause) of the last keyboard reset; `None` until the first one.
    /// Feeds the [`crate::reset_debounce`] gate.
    last_manual_reset_at: Option<f64>,

    /// Most recent palette index passed to `gfx.clear`. Read by the
    /// blit when shake is active so the strips exposed at the edges
    /// of the shifted RT are filled with the game's bg color rather
    /// than letterbox black. Defaults to 0 (black) so a game that
    /// never calls `gfx.clear` gets the prior behavior.
    last_clear: std::cell::Cell<i32>,

    /// The **Camera** `gfx.camera` sets. `run_draw` puts it back at
    /// the origin before every `_draw`.
    camera: std::cell::Cell<Camera>,

    /// Engine-level pause overlay. While `pause.open` is true, `_update`
    /// is skipped but `_draw` still runs each frame; the pause overlay
    /// renders on top of whatever `_draw` produced. The current music track
    /// is paused on menu open and resumed on close.
    pause: PauseMenu,
    /// Logs gamepad connect / disconnect / hot-swap events so the
    /// player can see what the engine sees. Useful when face buttons
    /// feel wrong: the printed name is the only knob
    /// `GamepadFamily::detect` reads, so a name that doesn't contain
    /// any of the Nintendo / PlayStation substrings gets the Xbox
    /// fallback layout.
    gamepad_probe: input::GamepadProbe,
    /// Last frame's sticks and triggers, consumed by
    /// `controller::resolve` so menus can be navigated with the stick
    /// (edge-detected, just like the d-pad) and L2/R2 edge at the
    /// trigger threshold.
    pad_history: crate::controller::AnalogHistory,
    /// Mask of inputs the player was holding while the pause menu was
    /// open or as it closed. Suppressed from the Lua-facing
    /// `InputState` until each release, so a BTN1/BTN2 press that
    /// exits the menu doesn't fire in `_update` the same frame.
    input_swallow: input::InputSwallow,
    /// Follows fingers across frames so each touch point keeps its
    /// index until it lifts. Fed raylib's touch points once per frame.
    finger_tracker: crate::touch::FingerTracker,
    /// The **touch overlay** from `_config().touch_buttons` and
    /// `_config().touch_stick`: hit-tested every frame between the touch
    /// points and the swallow, drawn over the window from the first
    /// frame where the main pointer is a finger, elsewhere once a touch
    /// has revealed it. Lives on the session, so it stays visible across
    /// live reloads and resets.
    touch_overlay: crate::touch_overlay::TouchOverlay,
    /// In-game rolling GIF recorder: always holding the last ~5s of
    /// rendered frames in memory; F9 / Cmd+G writes the current buffer
    /// out. Dev mode only (`None` otherwise, so the hotkey does
    /// nothing). Native-only since emscripten has no real filesystem.
    #[cfg(desktop)]
    recorder: Option<Recorder>,
    /// Where the recorder and screenshot helper write their `*.gif`
    /// and `*.png` files. Defaults to the user's Downloads dir
    /// (`directories::UserDirs::download_dir()`) so shipped binaries
    /// land captures somewhere the player can find regardless of the
    /// exe's launch cwd. Captured at session creation so we don't
    /// depend on CWD changes mid-session.
    #[cfg(desktop)]
    captures_dir: std::path::PathBuf,
    /// Filename prefix for capture files. Derived from the resolved
    /// `game_id` so artifacts read as `<game>-YYYYMMDD-HHMMSS.gif`
    /// (e.g. `snake-...gif`). Stored on the session so the prefix
    /// can't drift across captures within one run.
    #[cfg(desktop)]
    capture_prefix: String,
    /// Per-game settings loaded from disk (or localStorage on web)
    /// at boot. Held on the session so the global mute hotkey can
    /// flip the volume in-place and persist the change. `fullscreen`
    /// here is the live window state.
    settings: crate::settings::Settings,
    /// The player's own fullscreen choice, which is what gets saved. Differs
    /// from `settings.fullscreen` only while `--fullscreen` holds the window
    /// fullscreen and the player hasn't toggled it.
    fullscreen_preference: bool,
    /// The player's key and gamepad remaps, written through by the pause
    /// menu's Configure Keys and Configure Gamepad flows, and what fires
    /// each action once they apply over the game's defaults.
    bindings: LayeredBindings,
    /// Set by Shift+Esc in dev to request a clean exit out of the
    /// frame loop. `frame()` checks it before doing any per-frame work.
    should_quit: bool,
    /// Mirror of the `dev` argument to `Session::new`. Stored so
    /// `frame()` can gate the Shift+Esc quit shortcut without taking
    /// `dev` as a parameter on every method.
    dev: bool,

    vfs: Rc<dyn VirtualFs>,

    /// Verbose-mode per-frame sampler. Pushes one entry per `frame()`
    /// call and flushes a summary line once a second when
    /// `NEKOMATA_VERBOSE=1`. Inert otherwise.
    diag: crate::diag::Sampler,

    // Raylib handle last: drops after every GPU resource above, so
    // `CloseWindow` runs only once textures/render targets are unloaded.
    thread: RaylibThread,
    rl: RaylibHandle,
}

impl Session {
    fn new(vfs: Rc<dyn VirtualFs>, dev: bool, force_fullscreen: bool) -> crate::Result<Self> {
        // Log the engine version once at boot so user-submitted bug
        // reports (console / terminal) carry the version stamp without
        // the user having to remember `nekomata --version`. Same string
        // shows on web (browser console) and native (terminal).
        crate::msg::info!("nekomata v{}", env!("CARGO_PKG_VERSION"));

        // The window, GPU resources and audio device open inside the link
        // callback: the window is sized from `_config`, and `_init` needs
        // them (input snapshot, `neko.measure_text` font, loaded music).
        let mut boot: Option<Boot> = None;
        let game = Game::build(&vfs, dev, crate::config::declared_lua_vm(&vfs), |config| {
            let (opened, link) = Boot::open(&vfs, config, force_fullscreen)?;
            boot = Some(opened);
            Ok(link)
        })?;
        let Boot {
            rt,
            sprites,
            image_textures,
            font,
            palette_stamp,
            audio,
            settings,
            fullscreen_preference,
            bindings,
            pad_history,
            #[cfg(desktop)]
            capture_prefix,
            thread,
            rl,
        } = boot.expect("Game::build calls the link callback before returning Ok");

        Ok(Self {
            rt,
            sprites,
            image_textures,
            triangles: TriangleRenderer::default(),
            #[cfg(feature = "proto3d")]
            scene3d: Default::default(),
            font,
            screen_pixels: None,
            screen_px_used: std::cell::Cell::new(false),
            audio,
            palette_stamp,
            show_debug: false,
            display_logged: false,
            // On a phone the player needs the buttons before the first
            // touch, so the overlay shows from the start.
            touch_overlay: {
                let config = game.config();
                let overlay = crate::touch_overlay::TouchOverlay::new(
                    config.touch_buttons,
                    config.pause_menu,
                )
                .with_sticks(config.touch_stick);
                if input::main_pointer_is_finger() {
                    overlay.shown_from_first_frame()
                } else {
                    overlay
                }
            },
            elapsed: 0.0,
            last_manual_reset_at: None,
            last_clear: std::cell::Cell::new(0),
            camera: std::cell::Cell::new(Camera::default()),
            pause: PauseMenu::new(game.config().shown_actions.clone()),
            gamepad_probe: input::GamepadProbe::new(),
            mouse_grab: crate::mouse_grab::MouseGrab::default(),
            pad_history,
            input_swallow: input::InputSwallow::new(),
            finger_tracker: crate::touch::FingerTracker::new(),
            #[cfg(desktop)]
            recorder: Recorder::for_mode(dev),
            // Captures (gifs + screenshots) land in the user's
            // Downloads dir. Print the absolute path on save so a dev
            // running from a project dir can still locate the file.
            #[cfg(desktop)]
            captures_dir: crate::capture::default_captures_dir(),
            #[cfg(desktop)]
            capture_prefix,
            settings,
            fullscreen_preference,
            bindings,
            should_quit: false,
            dev,
            game,
            vfs,
            diag: crate::diag::Sampler::new(),
            thread,
            rl,
        })
    }
}

/// What `Session::new` opens once `_config` is known: the window, its
/// GPU resources, the audio device, and the per-game settings and input
/// maps. Handed back to the session after `Game::build` returns.
struct Boot {
    rt: RenderTexture2D,
    sprites: SpriteSheet,
    image_textures: ImageTextures,
    font: &'static Font,
    palette_stamp: crate::assets::PaletteStamp,
    audio: Option<&'static RaylibAudio>,
    settings: crate::settings::Settings,
    fullscreen_preference: bool,
    bindings: LayeredBindings,
    pad_history: crate::controller::AnalogHistory,
    #[cfg(desktop)]
    capture_prefix: String,
    thread: RaylibThread,
    rl: RaylibHandle,
}

impl Boot {
    /// Opens everything the game's engine APIs close over, sized from
    /// `config`, and returns those handles as an `EngineLink`.
    fn open(
        vfs: &Rc<dyn VirtualFs>,
        config: &Config,
        force_fullscreen: bool,
    ) -> crate::Result<(Self, EngineLink)> {
        // Resolve game_id and load settings before the window opens
        // so the fullscreen state can be applied immediately after
        // `builder.build()`. Doing the toggle later (after audio /
        // font / Lua setup) leaves a visible windowed frame on
        // macOS while raylib animates the transition.
        let project_name_hint = vfs.project_name_hint();
        let resolved_game_id = crate::game_id::GameId::resolve(
            config.game_id.as_deref(),
            project_name_hint.as_deref(),
            vfs.as_bundle(),
        );
        let project_name = crate::project_name::ProjectName::resolve(
            config.name.as_deref(),
            project_name_hint.as_deref(),
        );
        #[allow(unused_mut)]
        let mut settings = crate::settings::load(&resolved_game_id);
        // Browsers can't auto-restore fullscreen at startup (requires
        // a user gesture) and raylib's emscripten
        // `ToggleBorderlessWindowed` is broken anyway: it calls
        // `Module.requestFullscreen` via EM_ASM, but that runtime
        // method isn't in our `EXPORTED_RUNTIME_METHODS` list, so the
        // EM_ASM throws and aborts the wasm during `callMain` (black
        // screen, audio still plays from the already-initialized
        // thread). Force `false` on load so the apply-persisted-
        // fullscreen branch below never runs on web, and so any stale
        // `true` left in localStorage by a prior crashing session
        // gets overwritten on the next settings write.
        // Android has no windowed mode either: the app always fills the
        // screen, and raylib's Android `ToggleFullscreen` does nothing.
        #[cfg(not(desktop))]
        let fullscreen_preference = {
            let _ = force_fullscreen;
            settings.fullscreen = false;
            false
        };
        // Native: the `--fullscreen` flag, then the player's saved choice,
        // then the game's `initial_fullscreen` on a first run. The flag only
        // drives this launch's window; the saved preference stays put.
        #[cfg(desktop)]
        let fullscreen_preference = {
            let saved = crate::settings::exists(&resolved_game_id).then_some(settings.fullscreen);
            let launch = crate::settings::launch_fullscreen(
                force_fullscreen,
                saved,
                config.initial_fullscreen,
            );
            settings.fullscreen = launch.window;
            launch.preference
        };
        let bindings = LayeredBindings::new(
            config.default_bindings.clone(),
            crate::keymap::load(&resolved_game_id),
            crate::pad_map::load(&resolved_game_id),
        );
        #[cfg(desktop)]
        let capture_prefix = resolved_game_id.short_name().to_string();

        // Resolved at this point from `_config().game_width / game_height`,
        // defaulting to 320x180 when the user doesn't override.
        let res = config.resolution;

        // Placeholder backing-store size (also what web keeps, upscaled by
        // the shell's CSS). Native re-sizes the window to a display-relative
        // integer scale once the window exists; see below.
        let win_scale = 2.0;

        // `.highdpi()` and `.resizable()` are desktop-only. `.highdpi()`
        // doubles the canvas backing-store via devicePixelRatio.
        // `.resizable()` makes raylib's emscripten resize callback set the
        // backing-store to `window.innerWidth × window.innerHeight`, which
        // stretches a custom shell's aspect-fit canvas. On web the
        // backing-store starts at res.w*win_scale × res.h*win_scale and
        // `fit_canvas_to_css_box` then follows the canvas's CSS box each
        // frame; the engine letterboxes inside it like a native window.
        let mut builder = sola_raylib::init();
        builder
            .size((res.w * win_scale) as i32, (res.h * win_scale) as i32)
            .vsync()
            .title(project_name.display());
        // raylib defaults to LOG_INFO, which prints a screenful of
        // GLFW/GL/audio init details every boot plus a TEXTURE log line
        // every frame from the per-frame RT pixel read. Drop to
        // LOG_WARNING so real signal (asset load failures, gamepad
        // anomalies, GL fallbacks) still surfaces but the routine
        // chatter doesn't. `NEKOMATA_RAYLIB_VERBOSE=1` brings the full
        // raylib log back. Kept separate from `NEKOMATA_VERBOSE` (which
        // controls our diagnostics) so users who want frame-budget /
        // heap output don't get drowned in raylib's per-frame log.
        let log_level = if std::env::var_os("NEKOMATA_RAYLIB_VERBOSE").is_some() {
            TraceLogLevel::LOG_INFO
        } else {
            TraceLogLevel::LOG_WARNING
        };
        builder.log_level(log_level);
        #[cfg(desktop)]
        {
            builder.resizable();
            builder.gamepad_mappings(crate::gamepad_mappings::EXTRA);
            // macOS needs high-DPI so sizes report as logical points; without
            // it the game renders huge. Off on Windows/Linux, where fractional
            // scaling would re-smear the integer-scaled frame.
            #[cfg(target_os = "macos")]
            builder.highdpi();
        }

        // On Android this waits for a window the app keeps: sent to the
        // background while it starts, it goes on when it is back in front.
        #[cfg(android)]
        let (mut rl, thread) = builder.try_build().ok_or(crate::Error::ActivityDestroyed)?;
        #[cfg(not(android))]
        let (mut rl, thread) = builder.build();

        // Apply window icon: configured cell of the sprite sheet (its
        // cell edits applied) if set, otherwise the embedded nekomata
        // default. macOS title bars ignore this (Cocoa limitation); the
        // bundle path in `nekomata export` is what makes the Dock icon
        // stick there.
        let icon_sheet = config
            .icon
            .and_then(|n| Some((n, SheetImages::read(vfs.as_ref(), config.sprite_size)?.0)));
        match icon_sheet {
            Some((n, sheet)) => {
                crate::icon::apply_from_sheet(&mut rl, &sheet.composed, n, config.sprite_size)
            }
            None => crate::icon::apply(&mut rl),
        }

        // Fullscreen, or size and center the window, now that it exists.
        // Fullscreen has a visible windowed-frame flash on macOS (raylib's
        // builder doesn't expose `FLAG_BORDERLESS_WINDOWED_MODE` yet).
        // Windowed picks a display-relative integer scale and maximizes
        // when the game is larger than the display.
        #[cfg(desktop)]
        if settings.fullscreen {
            rl.toggle_borderless_windowed();
        } else {
            let mon = sola_raylib::window::get_current_monitor();
            let mw = sola_raylib::window::get_monitor_width(mon);
            let mh = sola_raylib::window::get_monitor_height(mon);
            let scale = initial_window_scale(res, mw, mh) as i32;
            let w = res.w as i32 * scale;
            let h = res.h as i32 * scale;
            if w > mw || h > mh {
                rl.maximize_window();
            } else {
                rl.set_window_size(w, h);
                let pos = sola_raylib::window::get_monitor_position(mon);
                rl.set_window_position(pos.x as i32 + (mw - w) / 2, pos.y as i32 + (mh - h) / 2);
            }
        }

        // The **frame cap** (`_config().max_fps`). Desktop and Android
        // pace through raylib's target FPS, so a 120 Hz phone panel runs
        // at the cap rather than at the panel's rate. `dt` stays the
        // real frame time, so game speed doesn't depend on the cap.
        //
        // On web, the browser drives the loop through
        // `emscripten_set_main_loop_arg` at requestAnimationFrame rate,
        // and `frame_callback` reaches the cap by skipping callbacks
        // (`crate::frame_pacer`). Don't call `set_target_fps` there:
        // raylib's implementation uses `emscripten_sleep` for the pacing
        // wait, which would park the wasm inside the frame callback (the
        // same trap as `WindowShouldClose`; see `frame`). Without
        // ASYNCIFY that sleep would abort the wasm instead.
        #[cfg(not(web))]
        rl.set_target_fps(config.max_fps);
        // Don't let resizing shrink the window below the game's native
        // resolution: smaller than that and `pixel_perfect` falls below 1×.
        #[cfg(desktop)]
        rl.set_window_min_size(res.w as i32, res.h as i32);
        rl.set_exit_key(None);
        let rt: RenderTexture2D = rl
            .load_render_texture(&thread, res.w as u32, res.h as u32)
            .unwrap();
        // Pin POINT so the RT-to-window blit stays crisp instead of riding
        // on a default, matching the sprite and font atlases.
        rt.texture()
            .set_texture_filter(&thread, TextureFilter::TEXTURE_FILTER_POINT);

        // Load the font before `_init` runs so we can register
        // `neko.measure_text` against a leaked `&'static Font`. That
        // makes the function callable from any callback (including
        // `_init`), not just from inside per-frame scopes.
        let sprites = SpriteSheet::load(&mut rl, &thread, vfs.as_ref(), config.sprite_size);
        let image_textures = ImageTextures::load(&mut rl, &thread, vfs.as_ref());
        // Load the user's palette.png if present, otherwise stay on
        // the Pico-8 default. Errors fall back to default with a log;
        // we don't want a broken palette.png to refuse to start the
        // session.
        load_palette_from_vfs(vfs.as_ref());
        let palette_stamp = crate::assets::palette_stamp(vfs.as_ref());
        let font: &'static Font =
            &*Box::leak(Box::new(crate::font::load_bundled(&mut rl, &thread)));
        let user_font: &'static Font = match crate::font::load_user(&mut rl, &thread, vfs.as_ref())
        {
            Some(f) => &*Box::leak(Box::new(f)),
            None => font,
        };

        let input_bridge = InputBridge::new();
        let mut pad_history = crate::controller::AnalogHistory::new();
        // Seed the snapshot once so `_init` reads real values (mouse
        // position over the live window, etc.) instead of zeroed defaults.
        let controls = crate::controller::ControllerFrame::sample(&rl);
        input_bridge.state.set(input::InputState::sample(
            &rl,
            input::SampleConfig {
                res,
                pixel_perfect: config.pixel_perfect,
            },
            input::SampleContext {
                controls: &controls,
                bindings: bindings.resolved(),
                history: &pad_history,
                prior_source: input::InputSource::default(),
                prior_pad: None,
            },
        ));
        // Roll forward axis state so frame 1's `action_pressed` compares
        // against frame 0's stick position rather than zeros (otherwise a
        // stick already past the deadzone at boot would fire a spurious
        // press on frame 1).
        pad_history.record(&controls);

        // Save data, settings and captures all key off this one id
        // (e.g. `snake-...gif`).
        let game_id = resolved_game_id;

        // Audio and the music library load before `_init` so games can
        // call `music.play` / `music.loop` from `_init` (e.g. start a
        // title track immediately). The `music.*` Lua closures are
        // registered against an `Rc<RefCell<MusicLibrary>>` that the
        // session also holds, so user calls flow through the same
        // library that the engine drives every frame.
        let audio = audio_device();

        // Per-channel volumes are applied to the music library and the
        // mixer's buses below. Master volume stays at raylib's default
        // (1.0) so the channel settings are the source of truth.
        let mut music = match audio {
            Some(a) => MusicLibrary::load(a, vfs.as_ref()),
            None => MusicLibrary::empty(),
        };
        music.set_volume(settings.music_volume);
        let music = Rc::new(std::cell::RefCell::new(music));

        // Attach the synth mixer's master processor once the device is up
        // (on web the same callback fires on the Web-Audio backend).
        if let Some(a) = audio {
            // SAFETY: `a` is leaked to `'static`, so it outlives the
            // attachment; the device closes at process exit.
            unsafe { crate::audio_engine::attach(a) };
        }
        crate::audio_engine::engine().set_sfx_volume(settings.sfx_volume);
        crate::audio_engine::engine().set_music_volume(settings.music_volume);

        let link = EngineLink {
            user_font: Some(user_font),
            input: input_bridge,
            game_id,
            music,
            shader: Rc::new(std::cell::RefCell::new(ShaderManager::new())),
            effects: Rc::new(std::cell::RefCell::new(Effects::new())),
            menu_items: crate::menu_items::new_store(),
            debug: crate::debug::DebugStore::default(),
            fullscreen: Rc::new(std::cell::Cell::new(settings.fullscreen)),
            quit_requested: Rc::new(std::cell::Cell::new(false)),
            images: Rc::default(),
            // The mixer keeps what the spaces post until it is attached.
            spaces: crate::spaces::Spaces::shared(vfs.as_ref(), crate::audio_engine::engine()),
            // `Game::build` reads the samples; the mixer holds them until
            // it is attached.
            samples: crate::sample::bank::SampleBank::shared(crate::audio_engine::engine()),
            net: Rc::new(crate::net::Connections::new()),
        };
        Ok((
            Self {
                rt,
                sprites,
                image_textures,
                font,
                palette_stamp,
                audio,
                settings,
                fullscreen_preference,
                bindings,
                pad_history,
                #[cfg(desktop)]
                capture_prefix,
                thread,
                rl,
            },
            link,
        ))
    }
}

#[cfg(feature = "proto3d")]
impl Session {
    /// Gives the render target the size the game asked for, and starts R3D
    /// again, because its own targets have a fixed size.
    fn resize_for_proto3d(&mut self) {
        let Some((w, h)) = self.scene3d.pending_size.take() else {
            return;
        };
        self.scene3d = Default::default();
        self.game.set_resolution(w, h);
        self.rt = self
            .rl
            .load_render_texture(&self.thread, w as u32, h as u32)
            .expect("a render target");
        self.rt
            .texture()
            .set_texture_filter(&self.thread, TextureFilter::TEXTURE_FILTER_POINT);
        #[cfg(desktop)]
        {
            self.rl.set_window_min_size(w, h);
            self.rl.set_window_size(w, h);
            let monitor = sola_raylib::window::get_current_monitor();
            let free_w = sola_raylib::window::get_monitor_width(monitor) - w;
            let free_h = sola_raylib::window::get_monitor_height(monitor) - h;
            self.rl
                .set_window_position(free_w.max(0) / 2, free_h.max(0) / 2);
        }
    }
}

impl Session {
    /// Runs a single frame. Returns false when the user has closed the
    /// window (only meaningful on native — browsers handle close themselves).
    fn frame(&mut self) -> bool {
        // Do NOT call `WindowShouldClose` on emscripten: raylib's web
        // backend implements it as `emscripten_sleep(12); return false;`.
        // The web build links without ASYNCIFY, so that sleep would abort
        // the wasm (and with ASYNCIFY it would park every frame for 12 ms,
        // most of a 60 Hz budget). The browser owns the window
        // lifecycle and `emscripten_set_main_loop_arg` already yields
        // between frames, so the call carries no information on web.
        // Quit requests still flow through the explicit flags below.
        #[cfg(not(web))]
        let window_closed = self.rl.window_should_close();
        #[cfg(web)]
        let window_closed = false;

        if window_closed || self.should_quit || self.game.link().quit_requested.get() {
            return false;
        }

        #[cfg(web)]
        self.fit_canvas_to_css_box();
        #[cfg(feature = "proto3d")]
        self.resize_for_proto3d();

        // Logs gamepad connect / disconnect once each, so a misdetected
        // controller (e.g. Switch Pro showing as "Wireless Gamepad" and
        // falling back to the Xbox face layout) is debuggable from the
        // CLI output alone.
        self.gamepad_probe.poll(&self.rl);

        // The game checks its own scripts and `data/`; sprites, images, the
        // palette, sounds, music and the shader reload here, when the game
        // says live reload is on.
        let _ = self.game.poll_reload();
        if self.game.live_reload() {
            self.maybe_reload_assets();
        }
        self.apply_lua_fullscreen_request();
        self.handle_global_shortcuts();

        let dt = crate::frame_dt::clamp(self.rl.get_frame_time());

        // Track fingers and hit-test the touch overlay before the pause
        // menu reads its inputs: the pause button is its toggle and the
        // overlay's d-pad and buttons navigate it.
        let touches = self
            .finger_tracker
            .update(input::RawTouches::read(&self.rl).as_slice());
        let overlay_layout = self.touch_overlay.layout(
            self.rl.get_screen_width() as f32,
            self.rl.get_screen_height() as f32,
        );
        let overlay_presses = self
            .touch_overlay
            .update(&overlay_layout, &touches, self.pause.open);
        self.game
            .link()
            .input
            .touch_overlay_visible
            .set(self.touch_overlay.visible());
        // Read the keys and pads from raylib once; the pause menu, the
        // Lua snapshot and the analog history all derive from this.
        let controls = crate::controller::ControllerFrame::sample(&self.rl);

        if self.game.config().pause_menu {
            // The labels are only read while the overlay is open (see
            // `PauseMenu::update_with`, which returns early when closed),
            // so skip the per-frame Vec + String clones during gameplay.
            // On the frame the menu opens, `draw_paused` snapshots them
            // itself.
            let menu_labels = if self.pause.open {
                crate::menu_items::snapshot_labels(&self.game.link().menu_items)
            } else {
                Vec::new()
            };
            let config = self.game.config();
            let tap_y = crate::pause::tap_y(&touches, overlay_presses.owned).map(|y| {
                let (_, y) = input::screen_to_game(
                    0.0,
                    y,
                    self.rl.get_screen_width(),
                    self.rl.get_screen_height(),
                    config.resolution,
                    config.pixel_perfect,
                );
                y as f32
            });
            let pause_action = self.pause.update(
                &mut self.rl,
                crate::pause::PauseFrame {
                    settings: &self.settings,
                    maps: crate::pause::Maps::of(&self.bindings),
                    menu_items: &menu_labels,
                },
                &controls,
                &self.pad_history,
                crate::pause::TouchPresses {
                    overlay: &overlay_presses,
                    tap_y,
                },
                dt,
            );
            if let Some(action) = pause_action {
                self.apply_pause_action(action);
            }
        }
        if self.should_quit {
            return false;
        }
        // The browser keeps the Esc that takes the mouse back from the
        // game, so the menu that press asks for opens here.
        if self.mouse_grab.take_broken()
            && self.game.config().pause_menu
            && !self.pause.open
            && !self.pause.just_closed()
        {
            self.pause.show();
        }

        let screen_w = self.rl.get_screen_width();
        let screen_h = self.rl.get_screen_height();
        let fps = self.rl.get_fps();

        // Display/scaling diagnostic for bug reports, logged once the window
        // size has settled: game res, logical window vs physical framebuffer,
        // DPI, and the resulting fit.
        if !self.display_logged && self.elapsed > 0.05 {
            self.display_logged = true;
            let res = self.game.config().resolution;
            let dpi = self.rl.get_window_scale_dpi();
            let (fit, _, _) =
                game_view_transform(screen_w, screen_h, res, self.game.config().pixel_perfect);
            crate::msg::info!(
                "display: game {}x{}, window {}x{} logical, {}x{} framebuffer, dpi {:.2}x{:.2}, pixel_perfect {}, fit {}x",
                res.w as i32,
                res.h as i32,
                screen_w,
                screen_h,
                self.rl.get_render_width(),
                self.rl.get_render_height(),
                dpi.x,
                dpi.y,
                self.game.config().pixel_perfect,
                fit,
            );
        }

        // Refresh the input snapshot once per frame so the Lua-side
        // `input.*` closures see consistent values throughout `_update`
        // and `_draw`. raylib polls input once per frame anyway, so
        // sampling here matches what live calls would return.
        let prior_state = self.game.link().input.state.get();
        let mut sampled = input::InputState::sample(
            &self.rl,
            input::SampleConfig {
                res: self.game.config().resolution,
                pixel_perfect: self.game.config().pixel_perfect,
            },
            input::SampleContext {
                controls: &controls,
                bindings: self.bindings.resolved(),
                history: &self.pad_history,
                prior_source: prior_state.last_source(),
                prior_pad: prior_state.last_pad(),
            },
        );
        self.update_mouse_grab(&mut sampled, touches.iter().any(Option::is_some));
        sampled.set_touches(
            &touches,
            self.rl.get_screen_width(),
            self.rl.get_screen_height(),
            input::SampleConfig {
                res: self.game.config().resolution,
                pixel_perfect: self.game.config().pixel_perfect,
            },
        );
        // Fingers on overlay buttons press actions and leave the
        // game's touch points (and mouse) before the swallow sees them,
        // so a held overlay button is swallowed like a pad button.
        sampled.apply_overlay(&overlay_presses);
        // Refresh the swallow mask while the menu is up or just
        // closed; otherwise drain it as the player releases each
        // suppressed input. Apply before storing so user Lua never
        // sees a BTN1/BTN2 press that was actually meant for the
        // pause menu.
        let capture_swallow = self.pause.open || self.pause.just_closed();
        self.input_swallow.update(&sampled, capture_swallow);
        self.input_swallow.apply(&mut sampled);
        self.game.link().input.state.set(sampled);
        self.game
            .link()
            .input
            .players
            .borrow_mut()
            .update(&crate::players::PlayersFrame {
                controls: &controls,
                bindings: self.bindings.resolved(),
                history: &self.pad_history,
                overlay: &overlay_presses,
                paused: capture_swallow,
            });
        // Snapshot after this frame's `action_pressed` reads, so next
        // frame compares the live stick against this frame's value.
        self.pad_history.record(&controls);

        // Apply any cursor-visibility toggle that user Lua requested
        // last frame (or during `_init`). Done here while `&mut rl` is
        // free, before `begin_texture_mode` borrows it. A grabbed mouse
        // waits: showing or hiding it would let it go.
        if !self.mouse_grab.held()
            && let Some(visible) = self.game.link().input.pending_cursor.take()
        {
            input::set_mouse_visible(&mut self.rl, visible);
        }

        self.elapsed += dt as f64;
        self.game.set_elapsed(self.elapsed);

        // Level-based, so a reset (F5 / Ctrl+R) that closes the menu
        // before its `update` still resumes audio.
        match self.pause.take_open_change() {
            Some(true) => {
                self.game.link().music.borrow_mut().pause();
                crate::audio_engine::engine().set_paused(true);
                crate::audio_engine::engine().set_sequencing_paused(true);
            }
            Some(false) => {
                self.game.link().music.borrow_mut().resume();
                crate::audio_engine::engine().set_paused(false);
                crate::audio_engine::engine().set_sequencing_paused(false);
            }
            None => {}
        }
        // Background pause: the UI thread silenced synth and sequencing
        // when the app left the screen. Back on screen, they resume here,
        // unless the pause menu is holding them.
        #[cfg(android)]
        if crate::android::background::take_returned() {
            self.reopen_audio();
            if !self.pause.open {
                crate::audio_engine::engine().set_paused(false);
                crate::audio_engine::engine().set_sequencing_paused(false);
            }
        }
        self.game.link().music.borrow_mut().update();

        // Songs keep time in the mixer (ADR 0017); this only
        // collects finished one-shots and frees what the mixer let go of.
        let _ = crate::song_registry::poll();

        // Focus pause: silent (no menu overlay), so the game freezes on
        // its last frame while the window is unfocused and picks up
        // where it left off on refocus. Audio keeps playing, and the
        // gamepad is already ignored while unfocused (`input.rs`).
        let focus_paused = self.game.config().pause_on_focus_lost && !self.rl.is_window_focused();

        if self.pause.open {
            self.run_draw(dt, fps);
            self.draw_paused();
        } else if focus_paused {
            self.run_draw(dt, fps);
        } else {
            if let Some(update_dt) = self.game.advance_effects(dt) {
                self.run_update(update_dt);
            }
            self.run_draw(dt, fps);
        }

        self.game.link().shader.borrow_mut().apply_pending(
            &mut self.rl,
            &self.thread,
            self.vfs.as_ref(),
        );

        #[cfg(desktop)]
        if let Some(recorder) = self.recorder.as_mut() {
            recorder.capture(&self.rt, dt, self.game.config().resolution);
        }

        // Snapshot the just-rendered frame for next tick's `gfx.get_px`
        // reads. Pixel reads always reflect the most recently finished
        // frame, so in-progress draws in the same `_draw` are not
        // visible to `gfx.get_px`. Skipped until a game first calls
        // `gfx.get_px`, since the GPU readback is expensive on web.
        if self.screen_px_used.get() {
            self.screen_pixels = crate::pixels::Pixels::from_render_texture(&self.rt);
        }

        self.blit_and_overlay(screen_w, screen_h);
        // Cheap when NEKOMATA_VERBOSE is off: the sampler short-circuits
        // before touching mlua's allocator. Passing the Lua state rather
        // than a pre-fetched `used_memory()` keeps the off-path at a
        // single bool check.
        self.diag.record(dt, self.game.frame().lua);
        true
    }

    /// Holds the mouse for a game that asked, and only while it is being
    /// played: the pause menu, a script error and another window each get
    /// the mouse back. Stores where the mouse is and how far it moved in
    /// `sampled`; `touched` is whether a finger is on the screen or just
    /// lifted.
    fn update_mouse_grab(&mut self, sampled: &mut input::InputState, touched: bool) {
        let config = self.game.config();
        let bridge = &self.game.link().input;
        let request = crate::mouse_grab::GrabRequest {
            asked: bridge.grab_wanted.get(),
            playing: !self.pause.open
                && self.game.last_error().is_none()
                && self.rl.is_window_focused(),
        };
        self.mouse_grab.update(
            &mut self.rl,
            request,
            crate::mouse_grab::GrabFrame {
                res: config.resolution,
                pixel_perfect: config.pixel_perfect,
                mouse: sampled.mouse_position(),
                cursor_visible: bridge.cursor_visible.get(),
                touched,
            },
        );
        sampled.set_mouse_delta(self.mouse_grab.delta());
        bridge.grabbed.set(self.mouse_grab.held());
        if let Some(at) = self.mouse_grab.position() {
            sampled.hold_mouse_at(at);
        }
    }

    /// Emits the verbose-mode startup snapshot. One-shot, called from
    /// `run()` after `Session::new` finishes (so `_init` has executed
    /// and the Lua heap reflects steady-state). No-op when
    /// `NEKOMATA_VERBOSE` isn't set.
    fn emit_startup_snapshot(&mut self) {
        if !crate::msg::dbg_enabled() {
            return;
        }
        let script_name = self.vfs.script_name();
        let snap = crate::diag::StartupSnapshot {
            build_profile: crate::diag::StartupSnapshot::build_profile(),
            platform: crate::api::current_platform(),
            gc_pause: GC_PAUSE,
            gc_stepmul: GC_STEPMUL,
            gc_stepsize: GC_STEPSIZE,
            game_w: self.game.config().resolution.w,
            game_h: self.game.config().resolution.h,
            pixel_perfect: self.game.config().pixel_perfect,
            sprite_size: self.game.config().sprite_size,
            pause_menu: self.game.config().pause_menu,
            // The stamp is only populated when a `palette.png` or palette
            // edits exist in the project; the default Pico-8 palette has
            // no mtime.
            palette_custom: self.palette_stamp.custom(),
            // The link's `user_font` aliases `font` when no `font.png` is
            // present. Compare addresses to distinguish "bundled" from "custom".
            font_custom: self
                .game
                .link()
                .user_font
                .is_some_and(|f| !std::ptr::eq(f, self.font)),
            script_name: &script_name,
            lua_heap_bytes: self.game.frame().lua.used_memory(),
        };
        snap.emit();
    }

    /// Renders the pause overlay onto the RT in place of `_draw`. Split
    /// out so the borrow-splitting destructure stays local.
    fn draw_paused(&mut self) {
        let family = self.game.link().input.state.get().gamepad_family();
        // For a finger, name the overlay's "1" / "2" as long as it can use
        // the menu with buttons.
        let hint = if self.pause.touch_pressed_last() {
            if self.touch_overlay.has_menu_buttons() {
                crate::pause::HintSource::Touch
            } else {
                crate::pause::HintSource::Tap
            }
        } else {
            crate::pause::HintSource::Device(self.game.link().input.state.get().last_source())
        };
        let res = self.game.config().resolution;
        let Self {
            rl,
            thread,
            rt,
            pause,
            font,
            settings,
            bindings,
            game,
            ..
        } = self;
        let menu_labels = crate::menu_items::snapshot_labels(&game.link().menu_items);
        let mut d_rt = rl.begin_texture_mode(thread, rt);
        let frame = crate::pause::PauseFrame {
            settings,
            maps: crate::pause::Maps::of(bindings),
            menu_items: &menu_labels,
        };
        pause.draw(&mut d_rt, font, frame, family, hint, res);
    }

    fn maybe_reload_assets(&mut self) {
        let sprite_size = self.game.config().sprite_size;
        if self.sprites.reload_if_changed(
            &mut self.rl,
            &self.thread,
            self.vfs.as_ref(),
            sprite_size,
        ) {
            crate::msg::info!("reloaded the sprite sheet");
        }

        if self
            .image_textures
            .reload_if_changed(&mut self.rl, &self.thread, self.vfs.as_ref())
        {
            let count = self.game.rescan_images();
            crate::msg::info!("reloaded images/ ({count} image(s))");
        }

        let palette_stamp = crate::assets::palette_stamp(self.vfs.as_ref());
        if palette_stamp != self.palette_stamp {
            self.palette_stamp = palette_stamp;
            load_palette_from_vfs(self.vfs.as_ref());
        }

        for file in self
            .game
            .link()
            .spaces
            .borrow_mut()
            .reload_if_changed(self.vfs.as_ref())
        {
            crate::msg::info!("reloaded {file}");
        }

        for file in self.game.reload_samples() {
            crate::msg::info!("reloaded {file}");
        }

        if let Some(a) = self.audio
            && self
                .game
                .link()
                .music
                .borrow_mut()
                .reload_if_changed(a, self.vfs.as_ref())
        {
            crate::msg::info!(
                "reloaded music ({} track(s))",
                self.game.link().music.borrow().len()
            );
        }

        if self.game.link().shader.borrow_mut().reload_if_changed(
            &mut self.rl,
            &self.thread,
            self.vfs.as_ref(),
        ) {
            crate::msg::info!("reloaded shader");
        }
    }

    /// **Reset** ([`Game::reset`]), from the F5 / Ctrl+R / Cmd+R hotkey
    /// and the pause menu's Reset Game. Engine state (window, render
    /// target, settings, input maps, save data, loaded assets) survives.
    /// The pause menu closes so the fresh run isn't paused behind it; the
    /// frame loop resumes audio on the close.
    fn reset_game(&mut self) {
        self.game.reset();
        self.pause.close();
    }

    /// Fires the pause-menu **menu item** at `idx` ([`Game::fire_menu_item`]),
    /// then closes the menu unless the callback asked it to stay open.
    fn fire_menu_item(&mut self, idx: usize) {
        if !self.game.fire_menu_item(idx) {
            self.pause.close();
        }
    }

    /// Flips fullscreen state and persists. Native uses raylib's
    /// borderless toggle; web routes through the browser's Fullscreen
    /// API since raylib's desktop fullscreen calls no-op under
    /// emscripten. The browser side requires a user-gesture call
    /// stack — both call sites (Alt+Enter, pause-menu BTN1) qualify.
    fn toggle_fullscreen(&mut self) {
        #[cfg(web)]
        unsafe {
            neko_fullscreen_toggle();
        }
        #[cfg(desktop)]
        self.rl.toggle_borderless_windowed();
        self.settings.fullscreen = !self.settings.fullscreen;
        // Keep the Lua-side mirror aligned with the source of truth so
        // a subsequent `apply_lua_fullscreen_request` doesn't double-flip
        // after Alt+Enter or the pause-menu Fullscreen row also touches it.
        self.game.link().fullscreen.set(self.settings.fullscreen);
        // A toggle is the player's choice, so it is saved even when
        // `--fullscreen` opened the window.
        self.fullscreen_preference = self.settings.fullscreen;
        self.write_settings();
    }

    /// Persists the settings with the player's fullscreen preference
    /// rather than the live window state, so a `--fullscreen` launch
    /// never rewrites the saved choice.
    fn write_settings(&self) {
        let saved = crate::settings::Settings {
            fullscreen: self.fullscreen_preference,
            ..self.settings.clone()
        };
        if let Err(e) = crate::settings::write(&self.game.link().game_id, &saved) {
            crate::msg::err!("settings write failed: {e}");
        }
    }

    /// Reconciles a Lua-side `neko.toggle_fullscreen` request with the
    /// actual window state. The Lua closure can only mutate the shared
    /// mirror cell, so we apply the real flip here at frame start where
    /// `&mut self` is available. Multiple Lua toggles within one frame
    /// cancel out automatically (the mirror reflects the final
    /// prediction).
    fn apply_lua_fullscreen_request(&mut self) {
        if self.game.link().fullscreen.get() != self.settings.fullscreen {
            self.toggle_fullscreen();
        }
    }

    fn handle_global_shortcuts(&mut self) {
        // Alt+Enter toggles borderless fullscreen and persists.
        if self.rl.is_key_pressed(KeyboardKey::KEY_ENTER)
            && (self.rl.is_key_down(KeyboardKey::KEY_LEFT_ALT)
                || self.rl.is_key_down(KeyboardKey::KEY_RIGHT_ALT))
        {
            self.toggle_fullscreen();
        }

        // ` toggles the debug overlay.
        if self.rl.is_key_pressed(KeyboardKey::KEY_GRAVE) {
            self.show_debug = !self.show_debug;
        }

        // F5 / Ctrl+R / Cmd+R run _init() to wipe game state. Always
        // available, in both `run` and `dev`, since it's a one-off action.
        // Caps Lock as a modifier: many users remap caps→ctrl at the OS
        // level, but raylib/GLFW often sees the raw scancode and misses the
        // remap. Accepting caps directly here makes those setups work.
        let ctrl_held = self.rl.is_key_down(KeyboardKey::KEY_LEFT_CONTROL)
            || self.rl.is_key_down(KeyboardKey::KEY_RIGHT_CONTROL)
            || self.rl.is_key_down(KeyboardKey::KEY_CAPS_LOCK);
        let super_held = self.rl.is_key_down(KeyboardKey::KEY_LEFT_SUPER)
            || self.rl.is_key_down(KeyboardKey::KEY_RIGHT_SUPER);
        let reset = self.rl.is_key_pressed(KeyboardKey::KEY_F5)
            || (self.rl.is_key_pressed(KeyboardKey::KEY_R) && (ctrl_held || super_held));
        if reset {
            let now = self.rl.get_time();
            if crate::reset_debounce::allows(self.last_manual_reset_at, now) {
                self.last_manual_reset_at = Some(now);
                self.reset_game();
            }
        }

        // Shift + Esc quits in dev builds
        let shift = self.rl.is_key_down(KeyboardKey::KEY_LEFT_SHIFT)
            || self.rl.is_key_down(KeyboardKey::KEY_RIGHT_SHIFT);
        if self.dev && shift && self.rl.is_key_pressed(KeyboardKey::KEY_ESCAPE) {
            self.should_quit = true;
        }

        // Shift+M mutes both channels (music + sfx); a second press
        // restores both to their respective defaults. Shift gates the
        // hotkey so games can bind plain `M` to gameplay.
        if self.rl.is_key_pressed(KeyboardKey::KEY_M) && shift && self.audio.is_some() {
            let any_audible = self.settings.music_volume > 0.0 || self.settings.sfx_volume > 0.0;
            let (m, s) = if any_audible {
                (0.0, 0.0)
            } else {
                (
                    crate::settings::DEFAULT_MUSIC_VOLUME,
                    crate::settings::DEFAULT_SFX_VOLUME,
                )
            };
            self.settings.music_volume = m;
            self.settings.sfx_volume = s;
            self.game.link().music.borrow_mut().set_volume(m);
            crate::audio_engine::engine().set_sfx_volume(s);
            crate::audio_engine::engine().set_music_volume(m);
            self.write_settings();
            crate::msg::err!("music: {m:.2}, sfx: {s:.2}");
        }

        // F9 / Cmd+G / Ctrl+G writes the rolling buffer (~5s of gameplay
        // already in memory) out to a GIF in the configured captures
        // dir (Downloads by default). No toggle: recording is always
        // on, the hotkey is the save trigger.
        #[cfg(desktop)]
        {
            let mod_just_pressed = self.rl.is_key_pressed(KeyboardKey::KEY_LEFT_SUPER)
                || self.rl.is_key_pressed(KeyboardKey::KEY_RIGHT_SUPER)
                || self.rl.is_key_pressed(KeyboardKey::KEY_LEFT_CONTROL)
                || self.rl.is_key_pressed(KeyboardKey::KEY_RIGHT_CONTROL);
            let mod_held = ctrl_held || super_held;

            let g_pressed = self.rl.is_key_pressed(KeyboardKey::KEY_G);
            let g_down = self.rl.is_key_down(KeyboardKey::KEY_G);
            let cmd_g = (g_pressed && mod_held) || (mod_just_pressed && g_down);
            let save_rec = self.rl.is_key_pressed(KeyboardKey::KEY_F9) || cmd_g;
            if let (true, Some(recorder)) = (save_rec, self.recorder.as_ref()) {
                match recorder.save(&self.captures_dir, &self.capture_prefix) {
                    Ok(Some(path)) => crate::msg::info!("recording: writing {}", path.display()),
                    Ok(None) => {}
                    Err(e) => crate::msg::err!("recorder save failed: {e}"),
                }
            }

            // F8 / Cmd+F / Ctrl+F saves a one-shot PNG screenshot.
            let f_pressed = self.rl.is_key_pressed(KeyboardKey::KEY_F);
            let f_down = self.rl.is_key_down(KeyboardKey::KEY_F);
            let cmd_f = (f_pressed && mod_held) || (mod_just_pressed && f_down);
            let take_shot = self.rl.is_key_pressed(KeyboardKey::KEY_F8) || cmd_f;
            if take_shot
                && let Err(e) = save_screenshot(
                    &self.rt,
                    &self.captures_dir,
                    &self.capture_prefix,
                    self.game.config().resolution,
                )
            {
                crate::msg::err!("screenshot failed: {e}");
            }
        }
    }

    /// Applies a pause-menu transition. The menu only mutates its own
    /// state; everything that touches settings, audio, the window, or
    /// disk lands here so the side effects sit alongside the matching
    /// hotkey handlers.
    fn apply_pause_action(&mut self, action: PauseAction) {
        match action {
            PauseAction::Resume => {}
            PauseAction::SetMusicVolume(v) => {
                let v = v.clamp(0.0, 1.0);
                self.settings.music_volume = v;
                self.game.link().music.borrow_mut().set_volume(v);
                crate::audio_engine::engine().set_music_volume(v);
                self.write_settings();
            }
            PauseAction::SetSfxVolume(v) => {
                let v = v.clamp(0.0, 1.0);
                self.settings.sfx_volume = v;
                crate::audio_engine::engine().set_sfx_volume(v);
                self.write_settings();
            }
            PauseAction::ToggleFullscreen => {
                self.toggle_fullscreen();
            }
            PauseAction::ResetGame => {
                self.reset_game();
            }
            PauseAction::ClearSave => {
                // The fresh run isn't paused behind the menu, as in
                // `reset_game`.
                if self.game.clear_save() {
                    self.pause.close();
                }
            }
            PauseAction::SetKeymap(km) => {
                self.bindings.set_keymap(km);
                if let Err(e) =
                    crate::keymap::write(&self.game.link().game_id, self.bindings.keymap())
                {
                    crate::msg::err!("keymap write failed: {e}");
                }
            }
            PauseAction::SetGamepadMap(pm) => {
                self.bindings.set_pad_map(pm);
                if let Err(e) =
                    crate::pad_map::write(&self.game.link().game_id, self.bindings.pad_map())
                {
                    crate::msg::err!("pad_map write failed: {e}");
                }
            }
            PauseAction::FireMenuItem(idx) => {
                self.fire_menu_item(idx);
            }
            PauseAction::Quit => {
                self.should_quit = true;
            }
        }
    }

    /// Opens the audio device again when it didn't start with the game.
    /// Android can refuse it to a game paused while it starts, which then
    /// had no sound until the next launch.
    #[cfg(android)]
    fn reopen_audio(&mut self) {
        let Some(audio) = self.audio.filter(|a| !a.is_audio_device_ready()) else {
            return;
        };
        // raylib has one device, and `audio` stands for it already: dropping
        // a second handle would close it.
        if let Ok(second) = start_audio_device() {
            std::mem::forget(second);
        }
        if !audio.is_audio_device_ready() {
            return;
        }
        crate::msg::info!("audio: device started back in front");
        let mut music = self.game.link().music.borrow_mut();
        music.reopen(audio, self.vfs.as_ref());
        if self.pause.open {
            music.pause();
        }
    }

    fn run_update(&mut self, dt: f32) {
        let sprite_size = self.game.config().sprite_size;
        let Self {
            game,
            screen_pixels,
            screen_px_used,
            sprites,
            rt,
            ..
        } = self;
        let FrameBorrow {
            lua,
            callbacks: Callbacks { update, .. },
            last_error,
            ..
        } = game.frame();
        let Some(update_fn) = update.as_ref() else {
            return;
        };
        // The very first `gfx.get_px` call has no snapshot yet (capture
        // only starts once a game uses it). During `_update` the render
        // target still holds the previous frame, so read it back once,
        // lazily, so that first call sees the previous frame too.
        let rt_ref: &RenderTexture2D = rt;
        let first_snapshot: std::cell::OnceCell<Option<crate::pixels::Pixels>> =
            std::cell::OnceCell::new();
        let screen_pixels_ref: Option<&crate::pixels::Pixels> = screen_pixels.as_ref();
        let screen_px_used_ref: &std::cell::Cell<bool> = screen_px_used;
        let sprite_pixels_ref: Option<&crate::pixels::Pixels> = sprites.pixels();
        record_err(
            last_error,
            "_update",
            lua.scope(|scope| {
                let gfx_tbl: LuaTable = lua.globals().get("gfx")?;
                let get_px = scope.create_function(|_, (x, y): (f32, f32)| {
                    // Latch the readback on for subsequent frames.
                    screen_px_used_ref.set(true);
                    let snapshot = screen_pixels_ref.or_else(|| {
                        first_snapshot
                            .get_or_init(|| crate::pixels::Pixels::from_render_texture(rt_ref))
                            .as_ref()
                    });
                    Ok(crate::pixels::read_screen(snapshot, x, y))
                })?;
                gfx_tbl.set("get_px", draw_fns::bind(lua, "get_px", get_px)?)?;
                let get_spr_px = scope.create_function(|_, (idx, x, y): (i32, f32, f32)| {
                    Ok(crate::pixels::read_sprite(
                        sprite_pixels_ref,
                        sprite_size,
                        idx,
                        x,
                        y,
                    ))
                })?;
                gfx_tbl.set("get_spr_px", draw_fns::bind(lua, "get_spr_px", get_spr_px)?)?;

                update_fn.call::<()>(dt)?;
                Ok(())
            }),
        );
        if let Some(Some(pixels)) = first_snapshot.into_inner() {
            *screen_pixels = Some(pixels);
        }
    }

    fn run_draw(&mut self, dt: f32, fps: u32) {
        let flash_overlay = self.game.link().effects.borrow().flash_overlay();
        let res = self.game.config().resolution;
        let sprite_size = self.game.config().sprite_size;
        let Self {
            game,
            rl,
            thread,
            rt,
            sprites,
            image_textures,
            triangles,
            #[cfg(feature = "proto3d")]
            scene3d,
            #[cfg(feature = "proto3d")]
            vfs,
            screen_pixels,
            font,
            show_debug,
            dev,
            last_clear,
            camera,
            screen_px_used,
            ..
        } = self;
        // The frame borrow below holds the game mutably, so the link
        // handles `_draw` needs are taken first: the font is `'static`,
        // and the image index and debug rows are cloned `Rc`s.
        let EngineLink {
            user_font,
            images,
            debug,
            ..
        } = game.link();
        // The user's `font.png`, else the bundled font, so Lua text renders.
        let user_font: &Font = user_font.unwrap_or(*font);
        let images = images.clone();
        let debug = debug.clone();
        let FrameBorrow {
            lua,
            callbacks: Callbacks { draw, .. },
            last_error,
        } = game.frame();
        camera.set(Camera::default());
        #[cfg(feature = "proto3d")]
        let scene3d_target = nekomata_proto3d::Target {
            fbo: rt.id,
            texture: rt.texture.id,
            size: (res.w as i32, res.h as i32),
        };
        #[cfg(feature = "proto3d")]
        scene3d.frame();
        #[cfg(feature = "proto3d")]
        let scene3d = std::cell::RefCell::new(scene3d);
        let mut d_rt = rl.begin_texture_mode(thread, rt);
        // Keep the RT's alpha opaque while drawing into it so alpha
        // values blend the way they do in an art tool.
        begin_rt_blend();
        if let Some(draw_fn) = draw.as_ref() {
            let d_rt_cell = std::cell::RefCell::new(&mut d_rt);
            let sprites_ref = sprites.texture();
            let image_textures_ref: &ImageTextures = image_textures;
            let images_ref: &std::cell::RefCell<ImageIndex> = &images;
            let sprite_pixels_ref: Option<&crate::pixels::Pixels> = sprites.pixels();
            let screen_pixels_ref: Option<&crate::pixels::Pixels> = screen_pixels.as_ref();
            let screen_px_used_ref: &std::cell::Cell<bool> = screen_px_used;
            let font_ref: &Font = user_font;
            // `gfx.spr_batch`'s copy of its positions table, reused by
            // every batch this frame.
            let batch_buf: std::cell::RefCell<Vec<LuaValue>> = Default::default();
            triangles.start_frame();
            let triangles = std::cell::RefCell::new(triangles);
            // Popped when this block ends, however `lua.scope` returns.
            let translation = CameraTranslation::push(camera.get().offset());
            let translation = &translation;
            record_err(
                last_error,
                "_draw",
                lua.scope(|scope| {
                    let gfx_tbl: LuaTable = lua.globals().get("gfx")?;
                    let clear = scope.create_function(|_, c: i32| {
                        last_clear.set(c);
                        d_rt_cell.borrow_mut().clear_background(color(c));
                        // Clears the depth along with the color.
                        triangles.borrow_mut().depth_is_clear();
                        Ok(())
                    })?;
                    let text = scope.create_function(
                        |_, (s, x, y, c, a): (LuaValue, f32, f32, i32, Option<f32>)| {
                            let s = crate::api::text_arg(&s);
                            d_rt_cell.borrow_mut().draw_text_ex(
                                font_ref,
                                &s,
                                Vector2::new(x.round(), y.round()),
                                font_ref.base_size() as f32,
                                0.0,
                                shape_color(c, a),
                            );
                            Ok(())
                        },
                    )?;
                    let text_ex = scope.create_function(
                        |_,
                         (s, x, y, scale, rotation, c, alpha, spacing): (
                            LuaValue,
                            f32,
                            f32,
                            f32,
                            f32,
                            i32,
                            f32,
                            f32,
                        )| {
                            let s = crate::api::text_arg(&s);
                            let size =
                                crate::font::text_size(font_ref.base_size(), scale, spacing);
                            // Bounds drive the pivot. We center rotation
                            // on the text's unrotated, spaced bounding box, so
                            // shift `position` by half-bounds and pass
                            // `origin = half-bounds`. At rotation = 0
                            // this lands the text's top-left at (x, y).
                            let bounds =
                                font_ref.measure_text(&s, size.font_size, size.spacing);
                            let half = Vector2::new(bounds.x / 2.0, bounds.y / 2.0);
                            let position = Vector2::new(x.round() + half.x, y.round() + half.y);
                            d_rt_cell.borrow_mut().draw_text_pro(
                                font_ref,
                                &s,
                                position,
                                half,
                                rotation.to_degrees(),
                                size.font_size,
                                size.spacing,
                                tinted(c, alpha),
                            );
                            Ok(())
                        },
                    )?;
                    let rect = scope.create_function(
                        |_, (x, y, w, h, c, a): (f32, f32, f32, f32, i32, Option<f32>)| {
                            // thickness=1 routes through filled rects,
                            // avoiding the GL_LINES corner rule that
                            // drops the top-right pixel on some Linux
                            // fractional-scaling setups. See
                            // https://github.com/raysan5/raylib/issues/4756
                            d_rt_cell.borrow_mut().draw_rectangle_lines_ex(
                                Rectangle {
                                    x: x.round(),
                                    y: y.round(),
                                    width: w.round(),
                                    height: h.round(),
                                },
                                1.0,
                                shape_color(c, a),
                            );
                            Ok(())
                        },
                    )?;
                    let rect_fill = scope.create_function(
                        |_, (x, y, w, h, c, a): (f32, f32, f32, f32, i32, Option<f32>)| {
                            d_rt_cell.borrow_mut().draw_rectangle(
                                x.round() as i32,
                                y.round() as i32,
                                w.round() as i32,
                                h.round() as i32,
                                shape_color(c, a),
                            );
                            Ok(())
                        },
                    )?;
                    let circ = scope.create_function(
                        |_, (x, y, r, c, a): (f32, f32, f32, i32, Option<f32>)| {
                            d_rt_cell.borrow_mut().draw_circle_lines(
                                x.round() as i32,
                                y.round() as i32,
                                r,
                                shape_color(c, a),
                            );
                            Ok(())
                        },
                    )?;
                    let circ_fill = scope.create_function(
                        |_, (x, y, r, c, a): (f32, f32, f32, i32, Option<f32>)| {
                            d_rt_cell.borrow_mut().draw_circle(
                                x.round() as i32,
                                y.round() as i32,
                                r,
                                shape_color(c, a),
                            );
                            Ok(())
                        },
                    )?;
                    let line = scope.create_function(
                        |_, (x1, y1, x2, y2, c, a): (f32, f32, f32, f32, i32, Option<f32>)| {
                            d_rt_cell.borrow_mut().draw_line(
                                x1.round() as i32,
                                y1.round() as i32,
                                x2.round() as i32,
                                y2.round() as i32,
                                shape_color(c, a),
                            );
                            Ok(())
                        },
                    )?;
                    let rect_ex = scope.create_function(
                        |_,
                         (x, y, w, h, thickness, c, a): (
                            f32,
                            f32,
                            f32,
                            f32,
                            f32,
                            i32,
                            Option<f32>,
                        )| {
                            d_rt_cell.borrow_mut().draw_rectangle_lines_ex(
                                Rectangle {
                                    x: x.round(),
                                    y: y.round(),
                                    width: w.round(),
                                    height: h.round(),
                                },
                                thickness,
                                shape_color(c, a),
                            );
                            Ok(())
                        },
                    )?;
                    let circ_ex = scope.create_function(
                        |_, (x, y, r, thickness, c, a): (f32, f32, f32, f32, i32, Option<f32>)| {
                            // Centered stroke: thickness/2 on either
                            // side of the nominal radius. Inner clamped
                            // to 0 so a fat stroke on a tiny circle
                            // doesn't produce a negative inner radius.
                            let inner = (r - thickness / 2.0).max(0.0);
                            let outer = r + thickness / 2.0;
                            d_rt_cell.borrow_mut().draw_ring(
                                Vector2::new(x.round(), y.round()),
                                inner,
                                outer,
                                0.0,
                                360.0,
                                36,
                                shape_color(c, a),
                            );
                            Ok(())
                        },
                    )?;
                    let line_ex = scope.create_function(
                        |_,
                         (x1, y1, x2, y2, thickness, c, a): (
                            f32,
                            f32,
                            f32,
                            f32,
                            f32,
                            i32,
                            Option<f32>,
                        )| {
                            d_rt_cell.borrow_mut().draw_line_ex(
                                Vector2::new(x1.round(), y1.round()),
                                Vector2::new(x2.round(), y2.round()),
                                thickness,
                                shape_color(c, a),
                            );
                            Ok(())
                        },
                    )?;
                    let tri = scope.create_function(
                        |_,
                         (x1, y1, x2, y2, x3, y3, c, a): (
                            f32,
                            f32,
                            f32,
                            f32,
                            f32,
                            f32,
                            i32,
                            Option<f32>,
                        )| {
                            d_rt_cell.borrow_mut().draw_triangle_lines(
                                Vector2::new(x1.round(), y1.round()),
                                Vector2::new(x2.round(), y2.round()),
                                Vector2::new(x3.round(), y3.round()),
                                shape_color(c, a),
                            );
                            Ok(())
                        },
                    )?;
                    let tri_fill = scope.create_function(
                        |_,
                         (x1, y1, x2, y2, x3, y3, c, alpha): (
                            f32,
                            f32,
                            f32,
                            f32,
                            f32,
                            f32,
                            i32,
                            Option<f32>,
                        )| {
                            // raylib's backface culling (front = GL_CCW
                            // in clip space, post Y-flip ortho) means a
                            // user-space triangle has to be CCW *as you
                            // see it on screen* to render, which is a
                            // negative 2D cross product in Y-down user
                            // coords. Positive cross = CW-on-screen =
                            // back-face = invisible. Swap two verts so
                            // callers can pass points in any order.
                            let x1r = x1.round();
                            let y1r = y1.round();
                            let x2r = x2.round();
                            let y2r = y2.round();
                            let x3r = x3.round();
                            let y3r = y3.round();
                            let cross = (x2r - x1r) * (y3r - y1r) - (x3r - x1r) * (y2r - y1r);
                            let (a, b, cc) = if cross > 0.0 {
                                (
                                    Vector2::new(x1r, y1r),
                                    Vector2::new(x3r, y3r),
                                    Vector2::new(x2r, y2r),
                                )
                            } else {
                                (
                                    Vector2::new(x1r, y1r),
                                    Vector2::new(x2r, y2r),
                                    Vector2::new(x3r, y3r),
                                )
                            };
                            d_rt_cell
                                .borrow_mut()
                                .draw_triangle(a, b, cc, shape_color(c, alpha));
                            Ok(())
                        },
                    )?;
                    let px = scope.create_function(
                        |_, (x, y, c, a): (f32, f32, i32, Option<f32>)| {
                            d_rt_cell.borrow_mut().draw_pixel(
                                x.round() as i32,
                                y.round() as i32,
                                shape_color(c, a),
                            );
                            Ok(())
                        },
                    )?;
                    // Resolves a 1-based sprite index into a (col, row,
                    // cell) tuple on the loaded sheet, or None for
                    // out-of-range / no-sheet. Shared between `spr`
                    // and `spr_ex` so the bookkeeping stays in one
                    // place. `cell` is the configured `sprite_size`
                    // captured from the session before the scope.
                    fn cell_for(tex: &Texture2D, idx: i32, cell: i32) -> Option<(i32, i32, i32)> {
                        if idx < 1 || cell < 1 {
                            return None;
                        }
                        let cols = tex.width / cell;
                        if cols <= 0 {
                            return None;
                        }
                        let idx0 = idx - 1;
                        let col = idx0 % cols;
                        let row = idx0 / cols;
                        if row * cell >= tex.height {
                            return None;
                        }
                        Some((col, row, cell))
                    }
                    let spr = scope.create_function(
                        |_, (idx, x, y, a): (i32, f32, f32, Option<f32>)| {
                            if let Some(tex) = sprites_ref
                                && let Some((col, row, cell)) = cell_for(tex, idx, sprite_size)
                            {
                                let src = SrcRect::cell(col, row, cell);
                                draw_texture_plain(*d_rt_cell.borrow_mut(), tex, src, x, y, a);
                            }
                            Ok(())
                        },
                    )?;
                    let spr_ex = scope.create_function(
                        |_, (idx, x, y, flip_x, flip_y, rotation, tint_idx, alpha): SprExArgs| {
                            if let Some(tex) = sprites_ref
                                && let Some((col, row, cell)) = cell_for(tex, idx, sprite_size)
                            {
                                let size = cell as f32;
                                let src = SrcRect::cell(col, row, cell);
                                draw_texture_ex(
                                    *d_rt_cell.borrow_mut(),
                                    tex,
                                    src,
                                    (x, y, size, size),
                                    flip_x,
                                    flip_y,
                                    rotation,
                                    tint_idx,
                                    alpha,
                                );
                            }
                            Ok(())
                        },
                    )?;
                    // The sheet texture and cell `idx` draws, or None
                    // when nothing draws (no sheet, out of range). A
                    // batch checks its positions either way.
                    fn batch_sprite(
                        tex: Option<&Texture2D>,
                        idx: i32,
                        cell: i32,
                    ) -> Option<(&Texture2D, SrcRect)> {
                        let tex = tex?;
                        let (col, row, cell) = cell_for(tex, idx, cell)?;
                        Some((tex, SrcRect::cell(col, row, cell)))
                    }
                    let spr_batch =
                        scope.create_function(|_, (idx, positions): (i32, LuaTable)| {
                            let sprite = batch_sprite(sprites_ref, idx, sprite_size);
                            let mut d = d_rt_cell.borrow_mut();
                            let mut buf = batch_buf.borrow_mut();
                            sprite_batch("gfx.spr_batch", &positions, &mut buf, |x, y| {
                                if let Some((tex, src)) = sprite {
                                    draw_texture_plain(*d, tex, src, x, y, None);
                                }
                            })
                        })?;
                    let spr_batch = fallible(lua, spr_batch)?;
                    let spr_batch_ex = scope.create_function(
                        |_,
                         (idx, positions, flip_x, flip_y, rotation, tint_idx, alpha): SprBatchExArgs| {
                            let sprite = batch_sprite(sprites_ref, idx, sprite_size);
                            let mut d = d_rt_cell.borrow_mut();
                            let mut buf = batch_buf.borrow_mut();
                            sprite_batch("gfx.spr_batch_ex", &positions, &mut buf, |x, y| {
                                if let Some((tex, src)) = sprite {
                                    draw_texture_ex(
                                        *d,
                                        tex,
                                        src,
                                        (x, y, src.w, src.h),
                                        flip_x,
                                        flip_y,
                                        rotation,
                                        tint_idx,
                                        alpha,
                                    );
                                }
                            })
                        },
                    )?;
                    let spr_batch_ex = fallible(lua, spr_batch_ex)?;
                    let tri_batch_fn =
                        scope.create_function(|lua, (values, options): TriBatchArgs| {
                            let mut renderer = triangles.borrow_mut();
                            let options = match renderer.read(lua, &values, options.as_ref()) {
                                Ok(options) => options,
                                Err(e) => return Ok(Some(e)),
                            };
                            let projection = Projection {
                                size: (res.w, res.h),
                                camera: camera.get().offset(),
                            };
                            let mut draw = |tex: Option<&Texture2D>| {
                                renderer.draw(tex, &options, projection);
                            };
                            match &options.source {
                                Source::Flat => draw(None),
                                Source::Sheet => {
                                    if let Some(tex) = sprites_ref {
                                        draw(Some(tex));
                                    }
                                }
                                Source::Image(name) => draw_image(
                                    image_textures_ref,
                                    images_ref,
                                    name,
                                    None,
                                    |tex, _| draw(Some(tex)),
                                ),
                            }
                            Ok(None)
                        })?;
                    let tri_batch_fn = fallible_at_caller(lua, tri_batch_fn)?;
                    let sspr = scope.create_function(
                        |_,
                         (sx, sy, sw, sh, dx, dy, a): (
                            f32,
                            f32,
                            f32,
                            f32,
                            f32,
                            f32,
                            Option<f32>,
                        )| {
                            if let Some(tex) = sprites_ref {
                                let src = SrcRect {
                                    x: sx,
                                    y: sy,
                                    w: sw,
                                    h: sh,
                                };
                                draw_texture_plain(*d_rt_cell.borrow_mut(), tex, src, dx, dy, a);
                            }
                            Ok(())
                        },
                    )?;
                    // Source-rect draw with full power: arbitrary
                    // source rect, arbitrary dest size, plus flips.
                    // All 10 args required — if you want a quick 1:1
                    // draw use `gfx.sspr`, and write your own thin
                    // wrapper if a particular flag combination shows
                    // up often in your code.
                    let sspr_ex = scope.create_function(
                        |_,
                         (
                            sx,
                            sy,
                            sw,
                            sh,
                            dx,
                            dy,
                            dw,
                            dh,
                            flip_x,
                            flip_y,
                            rotation,
                            tint_idx,
                            alpha,
                        ): SsprExArgs| {
                            if let Some(tex) = sprites_ref {
                                let src = SrcRect {
                                    x: sx,
                                    y: sy,
                                    w: sw,
                                    h: sh,
                                };
                                draw_texture_ex(
                                    *d_rt_cell.borrow_mut(),
                                    tex,
                                    src,
                                    (dx, dy, dw, dh),
                                    flip_x,
                                    flip_y,
                                    rotation,
                                    tint_idx,
                                    alpha,
                                );
                            }
                            Ok(())
                        },
                    )?;
                    // **Images**: the same two draw paths as the sprite
                    // sheet, with the texture looked up by name. A
                    // missing image draws nothing.
                    let img = scope.create_function(
                        |_, (name, x, y, a): (LuaString, f32, f32, Option<f32>)| {
                            draw_image(image_textures_ref, images_ref, &name, None, |tex, src| {
                                draw_texture_plain(*d_rt_cell.borrow_mut(), tex, src, x, y, a);
                            });
                            Ok(())
                        },
                    )?;
                    let img_ex = scope.create_function(
                        |_, (name, x, y, flip_x, flip_y, rotation, tint_idx, alpha): ImgExArgs| {
                            draw_image(image_textures_ref, images_ref, &name, None, |tex, src| {
                                draw_texture_ex(
                                    *d_rt_cell.borrow_mut(),
                                    tex,
                                    src,
                                    (x, y, src.w, src.h),
                                    flip_x,
                                    flip_y,
                                    rotation,
                                    tint_idx,
                                    alpha,
                                );
                            });
                            Ok(())
                        },
                    )?;
                    let img_sspr = scope.create_function(
                        |_, (name, sx, sy, sw, sh, dx, dy, a): ImgSsprArgs| {
                            let src = Some((sx, sy, sw, sh));
                            draw_image(image_textures_ref, images_ref, &name, src, |tex, src| {
                                draw_texture_plain(*d_rt_cell.borrow_mut(), tex, src, dx, dy, a);
                            });
                            Ok(())
                        },
                    )?;
                    let img_sspr_ex = scope.create_function(
                        |_,
                         (
                            name,
                            (
                                sx,
                                sy,
                                sw,
                                sh,
                                dx,
                                dy,
                                dw,
                                dh,
                                flip_x,
                                flip_y,
                                rotation,
                                tint_idx,
                                alpha,
                            ),
                        ): (LuaString, SsprExArgs)| {
                            let src = Some((sx, sy, sw, sh));
                            draw_image(image_textures_ref, images_ref, &name, src, |tex, src| {
                                draw_texture_ex(
                                    *d_rt_cell.borrow_mut(),
                                    tex,
                                    src,
                                    (dx, dy, dw, dh),
                                    flip_x,
                                    flip_y,
                                    rotation,
                                    tint_idx,
                                    alpha,
                                );
                            });
                            Ok(())
                        },
                    )?;

                    let get_px = scope.create_function(|_, (x, y): (f32, f32)| {
                        screen_px_used_ref.set(true);
                        Ok(crate::pixels::read_screen(screen_pixels_ref, x, y))
                    })?;
                    let get_spr_px = scope.create_function(|_, (idx, x, y): (i32, f32, f32)| {
                        Ok(crate::pixels::read_sprite(
                            sprite_pixels_ref,
                            sprite_size,
                            idx,
                            x,
                            y,
                        ))
                    })?;

                    let set_camera =
                        scope.create_function(|_, (x, y): (Option<f64>, Option<f64>)| {
                            let mut cam = camera.get();
                            let prev = cam.apply(x, y);
                            camera.set(cam);
                            translation.replace(cam.offset());
                            Ok(prev)
                        })?;

                    draw_fns::install(
                        lua,
                        &gfx_tbl,
                        vec![
                            ("img", img),
                            ("img_ex", img_ex),
                            ("img_sspr", img_sspr),
                            ("img_sspr_ex", img_sspr_ex),
                            ("clear", clear),
                            ("text", text),
                            ("text_ex", text_ex),
                            ("rect", rect),
                            ("rect_fill", rect_fill),
                            ("circ", circ),
                            ("circ_fill", circ_fill),
                            ("line", line),
                            ("rect_ex", rect_ex),
                            ("circ_ex", circ_ex),
                            ("line_ex", line_ex),
                            ("tri", tri),
                            ("tri_fill", tri_fill),
                            ("px", px),
                            ("spr", spr),
                            ("spr_batch", spr_batch),
                            ("spr_batch_ex", spr_batch_ex),
                            ("tri_batch", tri_batch_fn),
                            ("spr_ex", spr_ex),
                            ("sspr", sspr),
                            ("sspr_ex", sspr_ex),
                            ("get_px", get_px),
                            ("get_spr_px", get_spr_px),
                            ("camera", set_camera),
                        ],
                    )?;

                    // R3D leaves plain alpha blending, and its own depth in
                    // the render target, which would hide a batch after it.
                    #[cfg(feature = "proto3d")]
                    crate::proto3d::bind(lua, scope, &scene3d, vfs, scene3d_target, || {
                        begin_rt_blend();
                        triangles.borrow_mut().start_frame();
                    })?;

                    draw_fn.call::<()>(dt)?;
                    Ok(())
                }),
            );
        }
        if let Some((idx, alpha)) = flash_overlay {
            let mut c = color(idx);
            c.a = alpha;
            d_rt.draw_rectangle(0, 0, res.w as i32, res.h as i32, c);
        }
        if *show_debug {
            // Always the engine font, so a custom font can't break the layout.
            let font: &Font = font;
            let size = crate::font::MONOGRAM_SIZE as f32;
            for (i, line) in debug.borrow().overlay_lines(fps, *dev).iter().enumerate() {
                d_rt.draw_text_ex(
                    font,
                    line,
                    Vector2::new(0.0, i as f32 * size),
                    size,
                    0.0,
                    Color::GREEN,
                );
            }
        }
        end_rt_blend();
    }

    /// draw the renter target to the screen, on top of a true black bg
    /// Resizes the window (the canvas backing store) to the box CSS lays
    /// the canvas out in, at device pixels (see
    /// `render::canvas_backing_size`). The default shell lays it out over the whole
    /// viewport, so the engine letterboxes the game and the touch overlay
    /// sizes itself from the screen the player holds. Custom shells that
    /// still aspect-fit the canvas get a matching backing store and render
    /// as before. Polled each frame because raylib's own web resize hook
    /// (`.resizable()`) sizes to `window.innerWidth/innerHeight`, which
    /// would stretch an aspect-fit canvas.
    #[cfg(web)]
    fn fit_canvas_to_css_box(&mut self) {
        let (mut css_w, mut css_h) = (0.0, 0.0);
        // SAFETY: a NUL-terminated selector and two valid out-pointers.
        let res =
            unsafe { emscripten_get_element_css_size(c"#canvas".as_ptr(), &mut css_w, &mut css_h) };
        if res != 0 {
            return;
        }
        // SAFETY: no arguments; reads `window.devicePixelRatio`.
        let dpr = unsafe { emscripten_get_device_pixel_ratio() };
        let current = (self.rl.get_screen_width(), self.rl.get_screen_height());
        if let Some((w, h)) = crate::render::canvas_backing_size(
            css_w,
            css_h,
            dpr,
            self.game.config().resolution,
            current,
        ) {
            self.rl.set_window_size(w, h);
        }
    }

    fn blit_and_overlay(&mut self, screen_w: i32, screen_h: i32) {
        // Shake offset is sampled here (post-update, post-draw) so the
        // RT itself stays unshaken; only the blit's dest rect moves.
        // That keeps overlays drawn outside this function (error
        // overlay) stable while the world dances. Suppressed under the
        // pause overlay so the world doesn't keep shaking under
        // "PAUSED".
        let shake = if self.pause.open {
            (0.0, 0.0)
        } else {
            self.game.link().effects.borrow_mut().shake_offset()
        };
        let mut d = self.rl.begin_drawing(&self.thread);
        d.clear_background(Color::BLACK);
        // Fill the unshaken game viewport with the most recent
        // `gfx.clear` color so the strips exposed at the shifted
        // RT's edges read as the game's bg, not letterbox black.
        // Letterbox bars stay black (window clear above). Skipped
        // when no shake is active, since the RT blit covers the
        // full viewport in that case.
        let res = self.game.config().resolution;
        if shake != (0.0, 0.0) {
            let (scale, top_left_x, top_left_y) =
                game_view_transform(screen_w, screen_h, res, self.game.config().pixel_perfect);
            d.draw_rectangle(
                top_left_x as i32,
                top_left_y as i32,
                (res.w * scale) as i32,
                (res.h * scale) as i32,
                color(self.last_clear.get()),
            );
        }
        // Wrap the RT-to-window blit in `begin_shader_mode` when a
        // shader is active so the post-process runs at window
        // resolution (smoother than game-res). The error overlay draws
        // outside this scope so they're not warped by the effect.
        {
            let mut sm = self.game.link().shader.borrow_mut();
            if let Some(shader) = sm.active_shader_mut() {
                let mut s = d.begin_shader_mode(shader);
                draw_render_target(
                    &mut s,
                    &mut self.rt,
                    screen_w,
                    screen_h,
                    res,
                    self.game.config().pixel_perfect,
                    shake,
                );
            } else {
                draw_render_target(
                    &mut d,
                    &mut self.rt,
                    screen_w,
                    screen_h,
                    res,
                    self.game.config().pixel_perfect,
                    shake,
                );
            }
        }
        // Window pixels, over everything the game and pause menu drew,
        // letterbox included.
        self.touch_overlay.draw(
            &mut d,
            screen_w as f32,
            screen_h as f32,
            &self.image_textures,
        );
        if let Some(err) = self.game.last_error() {
            draw_error_overlay(&mut d, self.font, err, screen_w, screen_h);
        }
    }
}

/// The process's audio device, opened by the first session and kept open
/// for the rest of the process. raylib allows one device per process, and
/// a second session in the same process is normal on Android: when the
/// system relaunches the activity, raylib's glue calls `main` again.
fn audio_device() -> Option<&'static RaylibAudio> {
    static AUDIO: std::sync::OnceLock<RaylibAudio> = std::sync::OnceLock::new();
    if let Some(audio) = AUDIO.get() {
        return Some(audio);
    }
    match start_audio_device() {
        Ok(audio) => Some(AUDIO.get_or_init(|| audio)),
        Err(e) => {
            crate::msg::err!("audio init failed: {}", e);
            None
        }
    }
}

/// How many times to try starting the audio device. On Android the
/// system can take a new app's low-latency stream back while it starts
/// (AAudio's "stream was probably stolen"), seen on the first launch
/// after an install; a fresh try a moment later gets one. The web build
/// can't sleep on its main thread, so it tries once.
const AUDIO_START_ATTEMPTS: u32 = if cfg!(web) { 1 } else { 3 };
const AUDIO_START_RETRY_DELAY: std::time::Duration = std::time::Duration::from_millis(100);

/// Opens raylib's audio device, retrying when it opens but doesn't start.
/// After the last attempt the device is returned started or not: the
/// game then runs silent rather than not at all. On Android it tries again
/// when it comes back in front (`Session::reopen_audio`).
fn start_audio_device() -> Result<RaylibAudio, sola_raylib::core::audio::RaylibAudioInitError> {
    let mut attempt = 1;
    loop {
        let audio = RaylibAudio::init_audio_device()?;
        if audio.is_audio_device_ready() {
            if attempt > 1 {
                crate::msg::info!("audio: device started on attempt {attempt}");
            }
            return Ok(audio);
        }
        if attempt == AUDIO_START_ATTEMPTS {
            crate::msg::err!(
                "audio: device didn't start after {attempt} attempt(s); the game runs without sound"
            );
            return Ok(audio);
        }
        crate::msg::warn!(
            "audio: device didn't start (attempt {attempt} of {AUDIO_START_ATTEMPTS}); retrying"
        );
        // raylib already closed the device that failed to start; dropping
        // the handle would only log a close of nothing.
        std::mem::forget(audio);
        std::thread::sleep(AUDIO_START_RETRY_DELAY);
        attempt += 1;
    }
}

/// Runs a Nekomata game session. The `vfs` supplies the script, sprites, and
/// sfx (either from disk or a fused bundle). When `dev` is true AND the
/// vfs supports reload, files are re-read on mtime change. F5 always
/// resets state via `_init()`.
pub fn run(vfs: Rc<dyn VirtualFs>, dev: bool, force_fullscreen: bool) -> crate::Result<()> {
    let mut session = Session::new(vfs, dev, force_fullscreen)?;
    // The last boot breadcrumb on Android: the window is up and `_init`
    // has run. Release smoke tests wait for this line in logcat.
    #[cfg(android)]
    crate::msg::info!("boot: session ready, entering frame loop");
    // Pinned env summary under NEKOMATA_VERBOSE=1. After `Session::new`
    // returns so `_init` has run and the heap-after-init reading is
    // steady-state.
    session.emit_startup_snapshot();

    #[cfg(web)]
    {
        run_emscripten(Box::new(session));
        // emscripten unwinds the call stack via the JS event loop, so we
        // never get past set_main_loop_arg in practice. Satisfy the type.
        return Ok(());
    }

    #[cfg(not(web))]
    {
        let mut session = session;
        #[cfg(desktop)]
        let mut record = dev.then(|| start_record(&session)).flatten();
        while session.frame() {
            #[cfg(desktop)]
            if let Some(record) = &mut record {
                record.update(&session.game, std::time::Instant::now());
            }
        }
        session.game.link().net.quit();
        Ok(())
    }
}

/// Starts the **game record** of a `nekomata dev`, which a code editor marks
/// script errors from. `None` where the cache folder can't hold one: the
/// game runs all the same.
#[cfg(desktop)]
fn start_record(session: &Session) -> Option<crate::game_record::GameRecord> {
    let script = session.vfs.script_file()?;
    let records = crate::game_record::records_dir().ok()?;
    crate::game_record::GameRecord::start(&records, &script)
        .inspect_err(|e| crate::msg::dbg!("no script errors for a code editor: {e}"))
        .ok()
}

#[cfg(web)]
unsafe extern "C" {
    fn emscripten_set_main_loop_arg(
        func: extern "C" fn(*mut std::ffi::c_void),
        arg: *mut std::ffi::c_void,
        fps: i32,
        simulate_infinite_loop: i32,
    );
    /// Defined by `web/neko_fullscreen.js` and linked via
    /// `--js-library`. Routes the toggle through the browser's
    /// Fullscreen API since raylib's desktop fullscreen calls don't
    /// work on emscripten.
    fn neko_fullscreen_toggle();
    /// Emscripten's HTML5 API: the size, in CSS pixels, of the box the
    /// page lays the element matching `target` out in.
    fn emscripten_get_element_css_size(
        target: *const std::ffi::c_char,
        width: *mut f64,
        height: *mut f64,
    ) -> i32;
    /// Emscripten's HTML5 API: `window.devicePixelRatio`.
    fn emscripten_get_device_pixel_ratio() -> f64;
    /// `performance.now()`, in milliseconds.
    fn emscripten_get_now() -> f64;
}

/// What the browser's main loop owns: the session and the **frame cap**
/// pacer that decides which requestAnimationFrame callbacks run it.
#[cfg(web)]
struct WebLoop {
    session: Box<Session>,
    pacer: crate::frame_pacer::FramePacer,
}

#[cfg(web)]
extern "C" fn frame_callback(arg: *mut std::ffi::c_void) {
    // SAFETY: `arg` was set in `run_emscripten` from `Box::into_raw(Box<WebLoop>)`
    // and is exclusively owned by the loop. No other code touches it.
    let web_loop: &mut WebLoop = unsafe { &mut *(arg as *mut WebLoop) };
    // Skipped callbacks don't touch raylib, so the next frame's `dt` is
    // the real time since the last frame that ran.
    let now = unsafe { emscripten_get_now() } / 1000.0;
    // The loop goes on after the game quits, so nothing drops the session.
    if web_loop.pacer.tick(now) && !web_loop.session.frame() {
        web_loop.session.game.link().net.quit();
    }
}

#[cfg(web)]
fn run_emscripten(session: Box<Session>) {
    // `Box::into_raw` gives us a stable pointer; the browser owns the
    // pointer for the rest of the program (the tab being closed reclaims
    // it). simulate_infinite_loop=1 tells emscripten to throw a JS
    // unwinding exception so control never returns to us.
    let pacer = crate::frame_pacer::FramePacer::new(session.game.config().max_fps);
    let web_loop = Box::new(WebLoop { session, pacer });
    let loop_ptr = Box::into_raw(web_loop) as *mut std::ffi::c_void;
    unsafe {
        emscripten_set_main_loop_arg(
            frame_callback,
            loop_ptr,
            0, // fps; 0 = drive at requestAnimationFrame rate (matches refresh)
            1, // simulate_infinite_loop
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::engine::{register_input_api, register_quit_api};
    use crate::api::wrap;
    use crate::lua_vm::LuaVm;

    /// `initial_window_scale` is native-only, like its caller.
    #[cfg(desktop)]
    mod initial_window_scale {
        use super::super::initial_window_scale;
        use crate::config::Resolution;

        #[test]
        fn initial_scale_fits_two_thirds_of_display() {
            // 0.66 * 1080 / 180 = 3.96, nudged past 4 -> 4 (1280x720).
            let res = Resolution { w: 320.0, h: 180.0 };
            assert_eq!(initial_window_scale(res, 1920, 1080), 4);
            // 0.66 * 1440 / 180 = 5.28 -> 5 on a 2560x1440 display.
            assert_eq!(initial_window_scale(res, 2560, 1440), 5);
            // 0.66 * 768 / 180 = 2.82 -> 2 on a 1366x768 laptop.
            assert_eq!(initial_window_scale(res, 1366, 768), 2);
        }

        #[test]
        fn initial_scale_does_not_undershoot_on_exact_multiples() {
            // A doubled-resolution game opens at the same window size as the
            // default one, not at half of it.
            let default_res = Resolution { w: 320.0, h: 180.0 };
            let doubled_res = Resolution { w: 640.0, h: 360.0 };
            assert_eq!(initial_window_scale(default_res, 1920, 1080), 4);
            assert_eq!(initial_window_scale(doubled_res, 1920, 1080), 2);
        }

        #[test]
        fn initial_scale_grows_low_res_games() {
            // 0.66 * 1080 / 64 = 11.1 -> 11: a tiny game opens large.
            let res = Resolution { w: 64.0, h: 64.0 };
            assert_eq!(initial_window_scale(res, 1920, 1080), 11);
        }

        #[test]
        fn initial_scale_is_bound_by_the_tighter_axis() {
            // Portrait game on a landscape display: height decides.
            // 0.66 * 1080 / 320 = 2.23 -> 2.
            let res = Resolution { w: 180.0, h: 320.0 };
            assert_eq!(initial_window_scale(res, 1920, 1080), 2);
        }

        #[test]
        fn initial_scale_never_below_one() {
            // A game larger than the display still returns 1 (the caller
            // maximizes instead).
            let res = Resolution {
                w: 1920.0,
                h: 1080.0,
            };
            assert_eq!(initial_window_scale(res, 1280, 720), 1);
        }
    }

    /// Encoded form of `0` for any GC param in Lua 5.5. Lua's
    /// `luaO_codeparam` maps `0% → 0`, and that byte makes
    /// `luaO_applyparam` return `0` for any input — which is what
    /// drives the over-collection / framerate regression. None of our
    /// constants should ever encode to this.
    const GC_PARAM_ZERO_ENCODED: i32 = 0;

    #[test]
    fn gc_constants_never_encode_to_zero() {
        // The Lua 5.5 GC params are sticky: a `0` from us turns into a
        // `0%` heap-growth threshold (PAUSE), zero step work
        // (STEPMUL), or a single-byte step (STEPSIZE). All three
        // cripple the collector. This test is a code-level guard so a
        // future "just zero them out" refactor fails at `cargo test`
        // rather than as a perf regression in someone's published game.
        assert_ne!(
            GC_PAUSE, GC_PARAM_ZERO_ENCODED,
            "GC_PAUSE = 0 causes per-allocation full collection"
        );
        assert_ne!(
            GC_STEPMUL, GC_PARAM_ZERO_ENCODED,
            "GC_STEPMUL = 0 stalls incremental progress"
        );
        assert_ne!(
            GC_STEPSIZE, GC_PARAM_ZERO_ENCODED,
            "GC_STEPSIZE = 0 reduces each step to a single byte"
        );
    }

    // LuaJIT's JIT sinks the loop's table allocations, so there is no
    // collector work for the params to change and the timing is noise.
    #[cfg(not(luajit))]
    #[test]
    fn gc_params_are_meaningfully_faster_than_zero_zero_zero() {
        // Behavioral check that complements `gc_constants_never_encode_to_zero`:
        // run an allocation-heavy Lua workload under our params and under the
        // broken `(0, 0, 0)` settings, and assert ours finishes at least 1.5x
        // faster. In practice the ratio is 3-5x; the threshold is loose to
        // tolerate CI jitter. Headless: no window, no raylib, just the Lua VM.
        fn alloc_loop_time(lua: &Lua) -> std::time::Duration {
            // Short-lived tables in a tight loop: `_` is reassigned each
            // iteration so the previous table is immediately unreachable. With
            // PAUSE=0 the collector chases every allocation; with the engine's
            // tuned params the loop runs to completion before the GC kicks in.
            let start = std::time::Instant::now();
            lua.load(
                r#"
                for i = 1, 20000 do
                    local _ = { x = i, y = -i, label = "row" }
                end
                "#,
            )
            .exec()
            .unwrap();
            start.elapsed()
        }

        let lua_ours = Lua::new();
        lua_ours.gc_inc(GC_PAUSE, GC_STEPMUL, GC_STEPSIZE);
        let lua_broken = Lua::new();
        lua_broken.gc_inc(0, 0, 0);

        // Warm-up: load the JIT-less interpreter caches so the first measured
        // run isn't penalized vs the second.
        let _ = alloc_loop_time(&lua_ours);
        let _ = alloc_loop_time(&lua_broken);

        let ours = alloc_loop_time(&lua_ours);
        let broken = alloc_loop_time(&lua_broken);

        assert!(
            broken > ours.mul_f32(1.5),
            "with the engine's tuned GC params the workload should be at least 1.5x faster than gc_inc(0,0,0); got ours={ours:?}, broken={broken:?}"
        );
    }

    #[test]
    fn nekomata_quit_flips_the_shared_flag() {
        // The Lua closure must reach the same flag the frame guard
        // reads, so a one-line `neko.quit()` from script is enough to
        // terminate the loop next frame.
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        let flag = Rc::new(std::cell::Cell::new(false));
        register_quit_api(&lua, &flag).unwrap();
        assert!(!flag.get());
        lua.load("neko.quit()").exec().unwrap();
        assert!(flag.get());
    }

    /// `input.mouse_over(x, y, w, h)` checks a game-space rectangle
    /// against the sampled mouse position: the left/top edges are
    /// inside, the right/bottom edges (`x + w`, `y + h`) are outside.
    #[test]
    fn input_mouse_over_checks_rect_against_mouse() {
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        let bridge = InputBridge::new();
        bridge
            .state
            .set(input::InputState::with_mouse_for_test(50, 40, true));
        register_input_api(&lua, &bridge).unwrap();
        lua.load(
            r#"
            -- inside
            assert(input.mouse_over(40, 30, 20, 20) == true)
            assert(input.mouse_over(0, 0, 320, 180) == true)
            -- outside
            assert(input.mouse_over(0, 0, 10, 10) == false)
            assert(input.mouse_over(60, 30, 20, 20) == false)
            -- on the edges: top-left inclusive, bottom-right exclusive
            assert(input.mouse_over(50, 40, 1, 1) == true)
            assert(input.mouse_over(30, 20, 20, 20) == false)
            assert(input.mouse_over(30, 20, 21, 21) == true)
            -- zero-size rect contains nothing
            assert(input.mouse_over(50, 40, 0, 0) == false)
            -- non-number arguments are a Lua error, not a crash
            assert(not pcall(input.mouse_over, "a", 0, 1, 1))
            assert(not pcall(input.mouse_over, 0, 0, 1))
            "#,
        )
        .exec()
        .unwrap();
    }

    /// `input.touch*` read the snapshot's touch points by 1-based index.
    /// Indices out of range read as no touch; a non-number index is the
    /// usual argument error.
    #[test]
    fn input_touch_api_reads_touch_points_by_index() {
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        let bridge = InputBridge::new();
        let mut frame: crate::touch::TouchFrame = [None; crate::touch::MAX_TOUCHES];
        frame[1] = Some(crate::touch::TouchPoint {
            held: true,
            pressed: true,
            released: false,
            pos: (640.0, 360.0),
        });
        let mut state = input::InputState::default();
        state.set_touches(
            &frame,
            1280,
            720,
            input::SampleConfig {
                res: crate::config::Resolution::DEFAULT,
                pixel_perfect: false,
            },
        );
        bridge.state.set(state);
        register_input_api(&lua, &bridge).unwrap();
        lua.load(
            r#"
            assert(input.MAX_TOUCHES == 8)
            assert(input.touch(1) == nil)
            assert(select('#', input.touch(1)) == 1)
            local x, y = input.touch(2)
            assert(x == 160 and y == 90)
            assert(input.touch_held(2) == true)
            assert(input.touch_pressed(2) == true)
            assert(input.touch_released(2) == false)
            assert(input.touch_held(1) == false)
            for _, i in ipairs({ 0, -1, 9, 2.5, 1e300 }) do
              assert(input.touch(i) == nil)
              assert(input.touch_held(i) == false)
              assert(input.touch_pressed(i) == false)
              assert(input.touch_released(i) == false)
            end
            for _, f in ipairs({ input.touch, input.touch_held, input.touch_pressed, input.touch_released }) do
              local ok, err = pcall(f, "1")
              assert(not ok and err:find("number expected"), err)
            end
            "#,
        )
        .exec()
        .unwrap();
    }

    /// The 13 action constants keep ids 1–7 for the original actions and
    /// put the new ones after them, in the glossary's order.
    #[test]
    fn input_exposes_the_thirteen_action_constants() {
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        lua.load(
            r#"
            local expected = {
              LEFT = 1, RIGHT = 2, UP = 3, DOWN = 4, BTN1 = 5, BTN2 = 6, BTN3 = 7,
              BTN4 = 8, L1 = 9, L2 = 10, R1 = 11, R2 = 12, SELECT = 13,
            }
            for name, id in pairs(expected) do
              assert(input[name] == id, name .. " = " .. tostring(input[name]))
            end
            assert(input.START == nil, "Start is not an action")
            "#,
        )
        .exec()
        .unwrap();
    }

    /// `pressed` / `held` / `released` read the new actions from the
    /// snapshot like the original ones.
    #[test]
    fn input_edges_read_the_new_actions() {
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        let bridge = InputBridge::new();
        let bit = input::action_bit;
        bridge.state.set(input::InputState::for_test(
            bit(input::ACTION_BTN4) | bit(input::ACTION_R2),
            bit(input::ACTION_L1),
            bit(input::ACTION_SELECT),
            input::InputSource::Keyboard,
            input::GamepadFamily::Xbox,
        ));
        register_input_api(&lua, &bridge).unwrap();
        lua.load(
            r#"
            assert(input.held(input.BTN4) and input.held(input.R2))
            assert(not input.held(input.L1) and not input.held(input.BTN3))
            assert(input.pressed(input.L1) and not input.pressed(input.BTN4))
            assert(input.released(input.SELECT) and not input.released(input.L2))
            assert(not input.held(14) and not input.pressed(14))
            "#,
        )
        .exec()
        .unwrap();
    }

    /// `input.stick(n)` returns the snapshot's stick `n` as `x, y`; an
    /// `n` other than 1 or 2 is an argument error.
    #[test]
    fn input_stick_reads_the_snapshot_sticks() {
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        let bridge = InputBridge::new();
        bridge.state.set(input::InputState::with_sticks_for_test([
            (0.5, -0.25),
            (-1.0, 0.0),
        ]));
        register_input_api(&lua, &bridge).unwrap();
        lua.load(
            r#"
            local x, y = input.stick(1)
            assert(x == 0.5 and y == -0.25, x .. "," .. y)
            assert(select('#', input.stick(1)) == 2)
            x, y = input.stick(2)
            assert(x == -1 and y == 0, x .. "," .. y)
            for _, n in ipairs({ 0, 3, -1, 1.5 }) do
              local ok, err = pcall(input.stick, n)
              assert(not ok and tostring(err):find("bad argument #1 to 'input.stick'", 1, true), tostring(err))
            end
            for _, n in ipairs({ "1", true, {} }) do
              local ok, err = pcall(input.stick, n)
              assert(not ok and tostring(err):find("number expected", 1, true), tostring(err))
            end
            assert(not pcall(input.stick))
            "#,
        )
        .exec()
        .unwrap();
    }

    /// `input.trigger(n)` returns the snapshot's trigger `n` in `0..1`;
    /// an `n` other than 1 or 2 is an argument error.
    #[test]
    fn input_trigger_reads_the_snapshot_triggers() {
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        let bridge = InputBridge::new();
        bridge
            .state
            .set(input::InputState::with_triggers_for_test([0.25, 1.0]));
        register_input_api(&lua, &bridge).unwrap();
        lua.load(
            r#"
            assert(input.trigger(1) == 0.25, tostring(input.trigger(1)))
            assert(input.trigger(2) == 1, tostring(input.trigger(2)))
            assert(select('#', input.trigger(1)) == 1)
            for _, n in ipairs({ 0, 3, -1, 1.5 }) do
              local ok, err = pcall(input.trigger, n)
              assert(not ok and tostring(err):find("bad argument #1 to 'input.trigger'", 1, true), tostring(err))
            end
            for _, n in ipairs({ "1", true, {} }) do
              local ok, err = pcall(input.trigger, n)
              assert(not ok and tostring(err):find("number expected", 1, true), tostring(err))
            end
            assert(not pcall(input.trigger))
            "#,
        )
        .exec()
        .unwrap();
    }

    /// `input.mapping_for` names every action's default binding on the
    /// keyboard and in each controller family's own glyphs.
    #[test]
    fn input_mapping_for_labels_every_action_per_family() {
        use input::{GamepadFamily, InputSource};
        let cases = [
            (
                InputSource::Keyboard,
                GamepadFamily::Xbox,
                [
                    "A", "D", "W", "S", "J", "K", "L", ";", "U", "7", "O", "9", "Tab",
                ],
            ),
            (
                InputSource::Gamepad,
                GamepadFamily::Xbox,
                [
                    "Left", "Right", "Up", "Down", "A", "B", "Y", "X", "LB", "LT", "RB", "RT",
                    "View",
                ],
            ),
            (
                InputSource::Gamepad,
                GamepadFamily::PlayStation,
                [
                    "Left", "Right", "Up", "Down", "Cross", "Circle", "Triangle", "Square", "L1",
                    "L2", "R1", "R2", "Share",
                ],
            ),
            (
                InputSource::Gamepad,
                GamepadFamily::Nintendo,
                [
                    "Left", "Right", "Up", "Down", "A", "B", "X", "Y", "L", "ZL", "R", "ZR", "-",
                ],
            ),
        ];
        for (source, family, labels) in cases {
            let lua = Lua::new();
            crate::api::setup_api_lua55(&lua);
            let bridge = InputBridge::new();
            bridge
                .state
                .set(input::InputState::for_test(0, 0, 0, source, family));
            register_input_api(&lua, &bridge).unwrap();
            let names = [
                "LEFT", "RIGHT", "UP", "DOWN", "BTN1", "BTN2", "BTN3", "BTN4", "L1", "L2", "R1",
                "R2", "SELECT",
            ];
            for (name, label) in names.iter().zip(labels) {
                let got: Option<String> = lua
                    .load(format!("return input.mapping_for(input.{name})"))
                    .eval()
                    .unwrap();
                assert_eq!(got.as_deref(), Some(label), "{source:?} {family:?} {name}");
            }
        }
    }

    /// With the cursor outside the window raylib keeps reporting the
    /// last in-window position, so `mouse_over` must say false there.
    #[test]
    fn input_mouse_over_is_false_when_cursor_off_window() {
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        let bridge = InputBridge::new();
        bridge
            .state
            .set(input::InputState::with_mouse_for_test(50, 40, false));
        register_input_api(&lua, &bridge).unwrap();
        lua.load("assert(input.mouse_over(0, 0, 320, 180) == false)")
            .exec()
            .unwrap();
    }

    /// An in-memory **project**: each `(path, source)` pair becomes a
    /// bundle file, served through the same VFS a shipped game uses.
    /// [`Game::build`] with the Lua VM decided as `Session::new` decides it.
    fn build_game_for(
        vfs: &Rc<dyn VirtualFs>,
        dev: bool,
        link: impl FnOnce(&Config) -> crate::Result<EngineLink>,
    ) -> crate::Result<Game> {
        Game::build(vfs, dev, crate::config::declared_lua_vm(vfs), link)
    }

    fn project(files: &[(&str, &str)]) -> Rc<dyn VirtualFs> {
        let mut bundle = crate::bundle::Bundle::new();
        for (path, src) in files {
            bundle.insert(*path, src.as_bytes().to_vec());
        }
        Rc::new(crate::vfs::BundleBacked::new(bundle))
    }

    /// A valid `w`x`h` PNG, all transparent.
    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().unwrap();
        writer
            .write_image_data(&vec![0; (w * h * 4) as usize])
            .unwrap();
        writer.finish().unwrap();
        out
    }

    /// `project` plus binary files, such as images.
    fn project_with(files: &[(&str, &str)], blobs: &[(&str, Vec<u8>)]) -> Rc<dyn VirtualFs> {
        let mut bundle = crate::bundle::Bundle::new();
        for (path, src) in files {
            bundle.insert(*path, src.as_bytes().to_vec());
        }
        for (path, bytes) in blobs {
            bundle.insert(*path, bytes.clone());
        }
        Rc::new(crate::vfs::BundleBacked::new(bundle))
    }

    /// A link with no window and no audio device behind it.
    fn headless_link(_config: &Config) -> crate::Result<EngineLink> {
        Ok(EngineLink::headless(crate::game_id::GameId::resolve(
            Some("com.nekomata.test"),
            None,
            None,
        )))
    }

    /// Builds the example at `script` (a repo-relative path) in dev mode
    /// with a headless link, asserting it loaded without an error.
    fn load_example(script: &str) -> Game {
        let vfs: Rc<dyn VirtualFs> = Rc::new(crate::vfs::FsBacked::from_script_path(
            std::path::Path::new(script),
        ));
        let game = build_game_for(&vfs, true, headless_link).unwrap();
        assert!(game.last_error().is_none(), "{:?}", game.last_error());
        game
    }

    /// A bad `synth.sfx` / `synth.music` table is a Lua error the game
    /// can catch, naming the game's line, not a Rust `Err` (which aborts
    /// on Windows MSVC, #103).
    #[test]
    fn a_bad_synth_table_is_a_catchable_error_at_the_games_line() {
        let main = "function _init()\n\
                    \x20 local ok, err = pcall(function()\n\
                    \x20   local id = synth.sfx({ volume = {} })\n\
                    \x20   return id\n\
                    \x20 end)\n\
                    \x20 Sfx = { ok, tostring(err) }\n\
                    \x20 ok, err = pcall(function()\n\
                    \x20   local id = synth.music({ freq = {} })\n\
                    \x20   return id\n\
                    \x20 end)\n\
                    \x20 Music = { ok, tostring(err) }\n\
                    end\n";
        let mut game =
            build_game_for(&project(&[("main.lua", main)]), false, headless_link).unwrap();
        assert!(game.last_error().is_none(), "{:?}", game.last_error());
        for (global, line) in [("Sfx", 3), ("Music", 8)] {
            let (ok, err): (bool, String) = game
                .frame()
                .lua
                .load(format!("return {global}[1], {global}[2]"))
                .eval()
                .unwrap();
            assert!(!ok, "{global} succeeded");
            assert!(
                err.starts_with(&format!("main.lua:{line}: ")),
                "{global}: {err}"
            );
            assert!(err.contains("error converting Lua"), "{global}: {err}");
        }
    }

    /// A game measuring "hello" in the engine font (monogram: 6 px
    /// advance per glyph, 12 px line height), from `_init`.
    fn measure_hello(call: &str) -> (i32, i32) {
        let vfs = project(&[("main.lua", &format!("function _init() W, H = {call} end"))]);
        let mut game = build_game_for(&vfs, false, |c: &Config| {
            let mut link = headless_link(c)?;
            link.user_font = Some(crate::font::bundled_for_measuring());
            Ok(link)
        })
        .unwrap();
        assert!(game.last_error().is_none(), "{:?}", game.last_error());
        game.frame().lua.load("return W, H").eval().unwrap()
    }

    #[test]
    fn measure_text_without_scale_or_spacing_measures_the_plain_text() {
        assert_eq!(measure_hello(r#"neko.measure_text("hello")"#), (30, 12));
        assert_eq!(
            measure_hello(r#"neko.measure_text("hello", 1, 0)"#),
            (30, 12)
        );
    }

    #[test]
    fn measure_text_measures_scaled_and_spaced_text_as_drawn() {
        // 5 glyphs, 4 gaps: the spacing (in font pixels) scales with the text.
        assert_eq!(measure_hello(r#"neko.measure_text("hello", 2)"#), (60, 24));
        assert_eq!(
            measure_hello(r#"neko.measure_text("hello", 1, 2)"#),
            (38, 12)
        );
        assert_eq!(
            measure_hello(r#"neko.measure_text("hello", 2, 2)"#),
            (76, 24)
        );
        assert_eq!(
            measure_hello(r#"neko.measure_text("hello", 1, -1)"#),
            (26, 12)
        );
    }

    /// raylib takes C strings, which end at a zero byte. It is drawn as one
    /// replacement character, as other bytes that aren't text are.
    #[test]
    fn measure_text_measures_a_zero_byte_as_one_character() {
        assert_eq!(measure_hello(r#"neko.measure_text("hi\0bye")"#), (36, 12));
        assert_eq!(measure_hello(r#"neko.measure_text("hi\xffbye")"#), (36, 12));
    }

    #[test]
    fn measure_text_rejects_a_non_number_scale() {
        let vfs = project(&[(
            "main.lua",
            r#"function _init() neko.measure_text("hello", "big") end"#,
        )]);
        let game = build_game_for(&vfs, false, |c: &Config| {
            let mut link = headless_link(c)?;
            link.user_font = Some(crate::font::bundled_for_measuring());
            Ok(link)
        });
        let err = match game {
            Ok(g) => g
                .last_error()
                .expect("a string scale must error")
                .to_owned(),
            Err(e) => e.to_string(),
        };
        assert!(
            err.contains("neko.measure_text") && err.contains("argument #2"),
            "{err}"
        );
    }

    #[test]
    fn build_game_runs_config_then_init() {
        let vfs = project(&[(
            "main.lua",
            r#"
            Calls = {}
            function _config()
              table.insert(Calls, "config")
              return { game_width = 200, game_height = 100 }
            end
            function _init()
              table.insert(Calls, "init")
            end
            "#,
        )]);
        let mut game = build_game_for(&vfs, false, headless_link).unwrap();
        assert!(game.last_error().is_none(), "{:?}", game.last_error());
        let calls: Vec<String> = game.frame().lua.load("return Calls").eval().unwrap();
        assert_eq!(calls, vec!["config", "init"]);
    }

    #[test]
    fn build_game_hands_the_config_to_the_link_before_init() {
        let vfs = project(&[(
            "main.lua",
            r#"
            function _config() return { game_width = 200, game_height = 100 } end
            function _init() Seen = { neko.GAME_W, neko.GAME_H } end
            "#,
        )]);
        let mut linked_width = None;
        let mut game = build_game_for(&vfs, false, |config| {
            linked_width = Some(config.resolution.w);
            headless_link(config)
        })
        .unwrap();
        assert_eq!(linked_width, Some(200.0));
        assert_eq!(game.config().resolution.w, 200.0);
        let seen: Vec<f32> = game.frame().lua.load("return Seen").eval().unwrap();
        assert_eq!(seen, vec![200.0, 100.0], "_init reads the configured size");
    }

    #[test]
    fn build_game_registers_every_api_before_init() {
        let vfs = project(&[(
            "main.lua",
            r#"
            function _init()
              Present = {}
              local function has(path)
                local v = _G
                for part in path:gmatch("[^.]+") do
                  v = v and v[part]
                end
                if v ~= nil then table.insert(Present, path) end
              end
              for _, p in ipairs({
                "gfx", "input", "sfx", "music", "synth", "song", "effect",
                "neko", "util", "anim",
                "input.pressed", "music.play", "synth.sfx", "song.play",
                "effect.flash", "neko.menu_item", "neko.save", "neko.load",
                "neko.read_json", "neko.measure_text", "neko.toggle_fullscreen",
                "neko.quit", "neko.debug.set", "neko.debug.get", "util.clamp",
                "gfx.spr_batch", "gfx.spr_batch_ex", "gfx.tri_batch", "anim.frame", "anim.events",
                "net", "net.connect",
              }) do has(p) end
            end
            "#,
        )]);
        let mut game = build_game_for(&vfs, false, headless_link).unwrap();
        assert!(game.last_error().is_none(), "{:?}", game.last_error());
        let present: Vec<String> = game.frame().lua.load("return Present").eval().unwrap();
        assert_eq!(present.len(), 32, "missing from _init: {present:?}");
    }

    #[test]
    fn image_queries_answer_from_the_images_folder() {
        let vfs = project_with(
            &[(
                "main.lua",
                r#"
                function _init()
                  HeroW, HeroH = gfx.img_size("hero")
                  HasHero = gfx.has_img("hero")
                  MissW, MissH = gfx.img_size("villain")
                  HasMiss = gfx.has_img("villain")
                end
                "#,
            )],
            &[("images/hero.png", png(24, 16))],
        );
        let mut game = build_game_for(&vfs, false, headless_link).unwrap();
        assert!(game.last_error().is_none(), "{:?}", game.last_error());
        let (w, h, has, mw, mh, has_miss): (i32, i32, bool, LuaValue, LuaValue, bool) = game
            .frame()
            .lua
            .load("return HeroW, HeroH, HasHero, MissW, MissH, HasMiss")
            .eval()
            .unwrap();
        assert_eq!((w, h, has), (24, 16, true));
        assert!(mw.is_nil() && mh.is_nil(), "missing image size is nil, nil");
        assert!(!has_miss);
    }

    #[test]
    fn image_functions_are_present_before_init_and_after_reset() {
        let _audio = crate::audio_engine::lock_engine_for_test();
        let vfs = project_with(
            &[(
                "main.lua",
                r#"
                function _init()
                  ImgFns = {}
                  for _, f in ipairs({
                    "img", "img_ex", "img_sspr", "img_sspr_ex", "img_size", "has_img",
                  }) do
                    if type(gfx[f]) == "function" then table.insert(ImgFns, f) end
                  end
                  -- Outside _draw the draw calls draw nothing, without erroring.
                  gfx.img("hero", 0, 0)
                  gfx.img_ex("hero", 0, 0, true, false, 1, gfx.COLOR_TRUE_WHITE, 0.5)
                  gfx.img_sspr("hero", 0, 0, 8, 8, 0, 0)
                  gfx.img_sspr_ex("hero", 0, 0, 8, 8, 0, 0, 16, 16, false, true, 0, 0, 1)
                  HeroW = gfx.img_size("hero")
                end
                "#,
            )],
            &[("images/hero.png", png(24, 16))],
        );
        let check = |game: &mut Game, when: &str| {
            assert!(
                game.last_error().is_none(),
                "{when}: {:?}",
                game.last_error()
            );
            let fns: Vec<String> = game.frame().lua.load("return ImgFns").eval().unwrap();
            assert_eq!(fns.len(), 6, "{when}, missing from _init: {fns:?}");
            let w: i32 = game.frame().lua.load("return HeroW").eval().unwrap();
            assert_eq!(w, 24, "{when}");
        };
        let mut game = build_game_for(&vfs, false, headless_link).unwrap();
        check(&mut game, "first build");
        assert!(game.reset(), "the reset ran");
        check(&mut game, "after reset");
    }

    /// Every `gfx` function a built game sees, the image functions
    /// included, is declared in the LSP stubs so it autocompletes.
    #[test]
    fn every_gfx_function_the_builder_registers_is_in_the_api_stubs() {
        let meta = include_str!("../meta/nekomata.lua");
        let vfs = project(&[("main.lua", "")]);
        let mut game = build_game_for(&vfs, false, headless_link).unwrap();
        let gfx: LuaTable = game.frame().lua.globals().get("gfx").unwrap();
        let mut names = Vec::new();
        for pair in gfx.pairs::<String, LuaValue>() {
            let (name, value) = pair.unwrap();
            if value.is_function() {
                names.push(name);
            }
        }
        for name in [
            "img",
            "img_ex",
            "img_sspr",
            "img_sspr_ex",
            "img_size",
            "has_img",
        ] {
            assert!(names.iter().any(|n| n == name), "gfx.{name} not registered");
        }
        names.extend(draw_fns::DRAW_FNS.iter().map(|(n, _)| n.to_string()));
        for name in &names {
            assert!(
                meta.contains(&format!("function gfx.{name}(")),
                "meta/nekomata.lua is missing `function gfx.{name}(...)`"
            );
        }
    }

    /// The names `run_draw` hands [`draw_fns::install`], read from its
    /// source text: running `_draw` needs a window (there is no headless
    /// display), so this is what catches a binding missing from
    /// `run_draw` before a game draws. `install` refuses such a set at run
    /// time too.
    fn run_draw_installs() -> Vec<String> {
        let src = include_str!("session.rs");
        let start = src
            .find("    fn run_draw(")
            .expect("run_draw in session.rs");
        let body = &src[start..];
        let body = &body[..body[1..].find("\n    fn ").map_or(body.len(), |i| i + 1)];
        let list = &body[body.find("draw_fns::install(").expect("run_draw installs")..];
        let list = &list[list.find("vec![").expect("a vec! of bindings")..];
        let list = &list[..list.find(']').expect("the vec! closes")];
        list.match_indices("(\"")
            .map(|(at, _)| {
                let rest = &list[at + 2..];
                rest[..rest.find('"').expect("a closing quote")].to_string()
            })
            .collect()
    }

    #[test]
    fn every_draw_time_function_is_bound_for_draw() {
        let mut names = run_draw_installs();
        names.sort();
        let mut expected: Vec<String> = draw_fns::DRAW_FNS
            .iter()
            .map(|(n, _)| n.to_string())
            .collect();
        expected.sort();
        assert_eq!(names, expected);
    }

    #[test]
    fn build_game_loads_main_and_its_modules_through_the_vfs() {
        let vfs = project(&[
            ("main.lua", r#"Player = require("player")"#),
            ("player.lua", "return { hp = 3 }"),
        ]);
        let mut game = build_game_for(&vfs, false, headless_link).unwrap();
        assert!(game.last_error().is_none(), "{:?}", game.last_error());
        let hp: i32 = game.frame().lua.load("return Player.hp").eval().unwrap();
        assert_eq!(hp, 3);
    }

    /// The `nekomata init` template is the first game a new developer
    /// runs; its comments change with the reload rules, its code must
    /// keep working.
    #[cfg(desktop)]
    #[test]
    fn init_template_builds_and_runs_a_frame() {
        let files = crate::init::template_files();
        let main = files
            .iter()
            .find(|f| f.rel == "main.lua")
            .expect("init writes main.lua");
        let vfs = project(&[("main.lua", &main.contents)]);
        let mut game = build_game_for(&vfs, true, headless_link).unwrap();
        assert!(game.last_error().is_none(), "{:?}", game.last_error());
        let has_state: bool = game
            .frame()
            .lua
            .load("_update(1/60) return type(State) == 'table'")
            .eval()
            .unwrap();
        assert!(has_state, "_init should set up State");
    }

    /// catmark is the benchmark run on both Lua VMs (ADR 0012), so it has
    /// to load, init and step on whichever one this build links.
    #[test]
    fn catmark_builds_and_steps_frames_on_this_lua_vm() {
        let main = std::fs::read_to_string("examples/catmark.lua").unwrap();
        let vfs = project(&[("main.lua", &main)]);
        let mut game = build_game_for(&vfs, false, headless_link).unwrap();
        assert!(game.last_error().is_none(), "{:?}", game.last_error());
        let count: i64 = game
            .frame()
            .lua
            .load("for _ = 1, 10 do _update(1/60) end return State.count")
            .eval()
            .unwrap();
        assert!(count > 0, "_init spawns the first batch of cats");
        // The on-screen hints name each control's binding.
        let labels: Vec<Option<String>> = game
            .frame()
            .lua
            .load("return { input.mapping_for(input.BTN1), input.mapping_for(input.BTN2), input.mapping_for(input.BTN3), input.mapping_for(input.BTN4), input.mapping_for(input.DOWN) }")
            .eval()
            .unwrap();
        assert!(labels.iter().all(Option::is_some), "{labels:?}");
    }

    /// Headless catmark benchmark (`just bench-catmark`): the Lua side of
    /// a frame at fixed cat counts on the Lua VM this build links, for
    /// comparing `lua55` and `luajit` (ADR 0012). `_update` is catmark's
    /// physics loop. `_draw` runs against no-op draw functions; plain
    /// mode's `gfx.spr` stub sits behind the same argument validator as
    /// the real one, so each call still pays the Lua-to-engine crossing.
    /// Rendering and vsync are left out. Ignored by default; run with
    /// `--ignored --nocapture` on a release build.
    #[test]
    #[ignore]
    fn bench_catmark() {
        const COUNTS: [i64; 4] = [50_000, 100_000, 200_000, 500_000];
        const WARMUP: usize = 10;
        const FRAMES: usize = 60;

        let main = std::fs::read_to_string("examples/catmark.lua").unwrap();
        let vfs = project(&[("main.lua", &main)]);
        let mut game = build_game_for(&vfs, false, headless_link).unwrap();
        assert!(game.last_error().is_none(), "{:?}", game.last_error());
        let lua = game.frame().lua;
        let gfx: LuaTable = lua.globals().get("gfx").unwrap();
        let spr = lua
            .create_function(|_, _: (i32, f32, f32, Option<f32>)| Ok(()))
            .unwrap();
        gfx.set(
            "spr",
            wrap(lua, spr, "gfx.spr", &["i32", "number", "number", "number?"]).unwrap(),
        )
        .unwrap();
        let noop = lua.create_function(|_, _: LuaMultiValue| Ok(())).unwrap();
        for name in ["clear", "line", "rect_fill", "text"] {
            gfx.set(name, noop.clone()).unwrap();
        }
        let fill: LuaFunction = lua
            .load(
                "local n, batched = ...
                 math.randomseed(1)
                 _init()
                 local cats = State.cats
                 for i = State.count + 1, n do
                   cats[i] = {
                     x = math.random() * 300, y = math.random() * 160,
                     vx = (math.random() - 0.5) * 600, vy = (math.random() - 0.8) * 600,
                   }
                 end
                 State.count = n
                 State.batched = batched
                 collectgarbage()",
            )
            .into_function()
            .unwrap();
        let update: LuaFunction = lua.globals().get("_update").unwrap();
        let draw: LuaFunction = lua.globals().get("_draw").unwrap();

        println!(
            "catmark headless, {_VERSION}, ms per frame (mean of {FRAMES})",
            _VERSION = lua.globals().get::<String>("_VERSION").unwrap()
        );
        println!(
            "{:>8} {:>8} {:>9} {:>9} {:>9}",
            "mode", "cats", "update", "draw", "total"
        );
        for batched in [false, true] {
            for n in COUNTS {
                fill.call::<()>((n, batched)).unwrap();
                let (mut up, mut dr) = (std::time::Duration::ZERO, std::time::Duration::ZERO);
                for frame in 0..WARMUP + FRAMES {
                    let t = std::time::Instant::now();
                    update.call::<()>(1.0 / 60.0).unwrap();
                    let u = t.elapsed();
                    let t = std::time::Instant::now();
                    draw.call::<()>(1.0 / 60.0).unwrap();
                    let d = t.elapsed();
                    if frame >= WARMUP {
                        up += u;
                        dr += d;
                    }
                }
                let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0 / FRAMES as f64;
                println!(
                    "{:>8} {:>8} {:>9.2} {:>9.2} {:>9.2}",
                    if batched { "batched" } else { "plain" },
                    n,
                    ms(up),
                    ms(dr),
                    ms(up + dr)
                );
            }
        }
    }

    /// catmark's benchmark ramp (btn4) adds 10,000 cats every 3 seconds and
    /// stops at 500,000 cats or once frames average four times the 60 Hz
    /// budget, the same steps on both Lua VMs.
    #[test]
    fn catmark_ramp_steps_and_stops_on_this_lua_vm() {
        let main = std::fs::read_to_string("examples/catmark.lua").unwrap();
        let vfs = project(&[("main.lua", &main)]);
        let mut game = build_game_for(&vfs, false, headless_link).unwrap();
        assert!(game.last_error().is_none(), "{:?}", game.last_error());
        let (start, after_step, still_on, after_stop, stopped): (i64, i64, bool, i64, bool) = game
            .frame()
            .lua
            .load(
                "print = function() end
                 local start = State.count
                 State.ramp = true
                 State.ramp_timer = 3
                 for _ = 1, 181 do _update(1/60) end
                 local after_step, still_on = State.count, State.ramp
                 State.frame_ms = 80
                 State.ramp_timer = 0
                 _update(0)
                 return start, after_step, still_on, State.count, State.ramp",
            )
            .eval()
            .unwrap();
        assert_eq!(after_step, start + 10_000, "one step after 3 seconds");
        assert!(still_on);
        assert_eq!(after_stop, after_step, "no cats added once frames are over");
        assert!(!stopped, "the ramp ends itself");
    }

    /// The luajit example lists the portable standard library as on-screen
    /// checks (examples/luajit/checks.lua); every one has to pass on
    /// whichever Lua VM this build links, in dev, where live reload counts.
    #[test]
    fn the_luajit_example_passes_its_checks_on_this_lua_vm() {
        let mut game = load_example("examples/luajit/main.lua");
        assert_eq!(game.config().lua_vm, LuaVm::Luajit);
        let failed: Vec<String> = game
            .frame()
            .lua
            .load(
                "local failed = {}
                 for _, c in ipairs(Checks) do
                   if not c[2] then failed[#failed + 1] = c[1] end
                 end
                 return failed",
            )
            .eval()
            .unwrap();
        assert!(failed.is_empty(), "failing checks: {failed:?}");
        let reloads: i64 = game.frame().lua.load("return Reloads").eval().unwrap();
        assert_eq!(reloads, 0, "a fresh VM has not reloaded yet");
    }

    /// The animation example loads its animation file and plays it: idle
    /// with no input, and a bonk that reports its event and then ends.
    #[test]
    fn the_animation_example_plays_its_animation_file() {
        let mut game = load_example("examples/animation/main.lua");
        let (name, spr, bonk_events, done): (String, i64, String, bool) = game
            .frame()
            .lua
            .load(
                "_update(1 / 60)
                 local name, spr = State.cat.name, State.cat:spr()
                 State.cat:play('bonk')
                 local events = table.concat(State.cat:update(1), ',')
                 return name, spr, events, State.cat:done()",
            )
            .eval()
            .unwrap();
        assert_eq!((name.as_str(), spr), ("idle", 1));
        assert_eq!((bonk_events.as_str(), done), ("bonk", true));
    }

    /// The util example's enemy lunges each time its 3 s timer runs out,
    /// and the HUD tally counts every lunge.
    #[test]
    fn the_util_example_lunges_every_three_seconds_and_counts_it() {
        let mut game = load_example("examples/util.lua");
        let counts: Vec<i64> = game
            .frame()
            .lua
            .load(
                "local out = {}
                 for _ = 1, 179 do _update(1 / 60) end
                 out[#out + 1] = State.lunges
                 _update(1 / 60)
                 out[#out + 1] = State.lunges
                 for _ = 1, 180 do _update(1 / 60) end
                 out[#out + 1] = State.lunges
                 return out",
            )
            .eval()
            .unwrap();
        assert_eq!(counts, vec![0, 1, 2]);
    }

    /// The scrolling example starts its camera follow centred on the
    /// player, and the follow settles inside the level, so the view never
    /// shows past an edge.
    #[test]
    fn the_scrolling_example_keeps_its_camera_inside_the_level() {
        let mut game = load_example("examples/scrolling/main.lua");
        let cams: Vec<f64> = game
            .frame()
            .lua
            .load(
                "local out = {}
                 local function record()
                   out[#out + 1] = util.round(State.cam.x)
                   out[#out + 1] = util.round(State.cam.y)
                 end
                 -- Teleports the player and lets the camera settle.
                 local function at(x, y)
                   State.player.x, State.player.y = x, y
                   for _ = 1, 600 do _update(1 / 60) end
                   record()
                 end
                 record()
                 at(5, 5)
                 at(950, 566)
                 return out",
            )
            .eval()
            .unwrap();
        // 320x180 view on a 960x576 level, the 8 px player at its centre.
        assert_eq!(cams, vec![324.0, 202.0, 0.0, 0.0, 640.0, 396.0]);
    }

    /// The cube example turns, and hands the batch six textured sides of two
    /// triangles each, all in front of the viewer and on screen.
    #[test]
    fn the_cube_example_draws_six_textured_sides_that_turn() {
        let mut game = load_example("examples/cube/main.lua");
        type Seen = (usize, usize, bool, bool, f64, f64);
        let (values, corners, on_sheet, on_screen, near, moved): Seen = game
            .frame()
            .lua
            .load(
                "local triangles, options
                 gfx.tri_batch = function(t, o)
                   triangles, options = {}, o
                   for i, v in ipairs(t) do triangles[i] = v end
                 end
                 for _, f in ipairs({ 'clear', 'text', 'rect_fill', 'circ_fill' }) do
                   gfx[f] = function() end
                 end
                 _draw(0)
                 local first = triangles
                 for _ = 1, 30 do _update(1 / 60) end
                 _draw(0)
                 local places, count, on_screen, near = {}, 0, true, math.huge
                 for i = 1, #triangles, 16 do
                   for c = i, i + 10, 5 do
                     local x, y, distance = triangles[c], triangles[c + 1], triangles[c + 2]
                     local place = string.format('%.3f %.3f', x, y)
                     if not places[place] then places[place], count = true, count + 1 end
                     on_screen = on_screen and x > 0 and x < neko.GAME_W and y > 0 and y < neko.GAME_H
                     near = math.min(near, distance)
                   end
                 end
                 return #triangles, count, options.sheet, on_screen, near,
                   math.abs(triangles[1] - first[1])",
            )
            .eval()
            .unwrap();
        assert_eq!(values, 6 * 2 * 16);
        assert_eq!(corners, 8, "the sides meet at the cube's corners");
        assert!(on_sheet && on_screen);
        assert!(near > 1.0, "nothing is cut away: {near}");
        assert!(moved > 1.0, "the cube turned: {moved}");
    }

    /// The demoscene example looks the same after one loop, has boxes behind
    /// and in front of its cube, and never leaves a triangle of a fuller
    /// frame in the batch.
    #[test]
    fn the_demoscene_example_loops_with_boxes_behind_and_in_front_of_the_cube() {
        let mut game = load_example("examples/demoscene.lua");
        type Seen = (bool, bool, f64, f64, bool, bool);
        let (whole, moved, near, far, fewer, loops): Seen = game
            .frame()
            .lua
            .load(
                "local batch
                 gfx.tri_batch = function(t) batch = t end
                 for _, f in ipairs({ 'clear', 'line', 'rect_fill' }) do
                   gfx[f] = function() end
                 end
                 local function picture()
                   _draw(0)
                   return table.move(batch, 1, #batch, 1, {})
                 end
                 local function same(a, b)
                   if #a ~= #b then return false end
                   for i = 1, #a do
                     if math.abs(a[i] - b[i]) > 0.001 then return false end
                   end
                   return true
                 end
                 local whole, near, far, fewer = true, math.huge, 0, false
                 _update(1 / 64)
                 local first = picture()
                 local last, moved = first, true
                 for _ = 1, 5 * 64 do
                   _update(1 / 64)
                   local now = picture()
                   whole = whole and #now % 16 == 0
                   moved = moved and not same(now, last)
                   fewer = fewer or #now < #last
                   for i = 1, #now, 16 do
                     for c = i + 2, i + 12, 5 do
                       near, far = math.min(near, now[c]), math.max(far, now[c])
                     end
                   end
                   last = now
                 end
                 return whole, moved, near, far, fewer, same(first, last)",
            )
            .eval()
            .unwrap();
        assert!(whole && moved);
        assert!(fewer, "some frame has fewer triangles than the one before");
        assert!(near > 1.0, "nothing is cut away: {near}");
        // The cube's corners are at most 1.1 * sqrt(3) from its middle, at 5.
        assert!(near < 5.0 - 1.91, "something passes in front: {near}");
        assert!(far > 5.0 + 1.91, "something passes behind: {far}");
        assert!(loops, "the picture is the same after 5 seconds");
    }

    /// Two pads join as players 1 and 2, move their own paddles, and the
    /// match waits while one is unplugged.
    #[test]
    fn the_versus_example_gives_each_pad_its_own_paddle() {
        use sola_raylib::prelude::GamepadButton::*;
        let mut game = load_example("examples/versus.lua");
        let mut controls = crate::controller::ControllerFrame::default();
        controls.pads[0].available = true;
        controls.pads[1].available = true;
        // Feeds the players one frame, then runs the game's `_update`.
        let step = |game: &mut Game, controls: &crate::controller::ControllerFrame| {
            game.link()
                .input
                .players
                .borrow_mut()
                .update(&crate::players::PlayersFrame {
                    controls,
                    bindings: &Default::default(),
                    history: &Default::default(),
                    overlay: &Default::default(),
                    paused: false,
                });
            game.frame().lua.load("_update(1 / 60)").exec().unwrap();
        };
        let eval =
            |game: &mut Game, code: &str| -> String { game.frame().lua.load(code).eval().unwrap() };

        // The pad in slot 1 presses first, so it is player 1.
        for slot in [1, 0] {
            assert_eq!(eval(&mut game, "return State.scene"), "join");
            let mut frame = controls;
            frame.pads[slot]
                .buttons_pressed
                .insert(GAMEPAD_BUTTON_RIGHT_FACE_DOWN);
            step(&mut game, &frame);
        }
        assert_eq!(eval(&mut game, "return State.scene"), "play");

        let mut moving = controls;
        moving.pads[1]
            .buttons_down
            .insert(GAMEPAD_BUTTON_LEFT_FACE_UP);
        moving.pads[0]
            .buttons_down
            .insert(GAMEPAD_BUTTON_LEFT_FACE_DOWN);
        step(&mut game, &moving);
        let paddles = "local a, b = State.paddles[1].y, State.paddles[2].y
                       return (a < b and math.abs(a + b - (neko.GAME_H - 28)) < 0.01) and 'apart' or 'wrong'";
        assert_eq!(eval(&mut game, paddles), "apart");

        moving.pads[0].available = false;
        let ball = "return tostring(State.ball.x)";
        let before = eval(&mut game, ball);
        step(&mut game, &moving);
        assert_eq!(eval(&mut game, ball), before, "the match waits");
    }

    /// The Pico-8 shim's `camera` persists as in Pico-8: every shim
    /// drawing call re-applies it through `gfx.camera`, frame after
    /// frame, until `camera()` puts it back at the origin. `camera`
    /// returns the previous position.
    #[test]
    fn the_pico8_shim_camera_persists_across_draw_calls() {
        let mut game = load_example("examples/pico8/main.lua");
        let log: Vec<String> = game
            .frame()
            .lua
            .load(
                "local log = {}
                 -- Record every gfx call the shim makes, by name and args.
                 gfx = setmetatable({}, { __index = function(_, k)
                   return function(...)
                     log[#log + 1] = k .. '(' .. table.concat({ ... }, ',') .. ')'
                   end
                 end })
                 local function mark(s) log[#log + 1] = s end
                 mark('ret ' .. table.concat({ camera(10, 20) }, ','))
                 rectfill(0, 0, 3, 3, 8)
                 mark('next frame')
                 pset(1, 2, 7)
                 mark('ret ' .. table.concat({ camera(5) }, ','))
                 circ(1, 1, 2, 0)
                 mark('ret ' .. table.concat({ camera() }, ','))
                 spr(0, 4, 4)
                 cls(1)
                 return log",
            )
            .eval()
            .unwrap();
        assert_eq!(
            log,
            vec![
                "ret 0,0",
                "camera(10,20)",
                "rect_fill(0,0,4,4,9)",
                "next frame",
                "camera(10,20)",
                "px(1,2,8)",
                "ret 10,20",
                "camera(5,0)",
                "circ(1,1,2,1)",
                "ret 5,0",
                "camera(0,0)",
                "spr(1,4,4)",
                "clear(2)",
            ]
        );
    }

    /// The pico8 example scrolls a world wider than the screen: its
    /// camera centres the ship and stops at the world's edges.
    #[test]
    fn the_pico8_example_scrolls_with_the_ship() {
        let mut game = load_example("examples/pico8/main.lua");
        let cams: Vec<f64> = game
            .frame()
            .lua
            .load(
                "local out = {}
                 for _, x in ipairs({ 312, 0, 10000 }) do
                   State.p.x = x
                   _update(0)
                   out[#out + 1] = State.cam_x
                 end
                 return out",
            )
            .eval()
            .unwrap();
        // 320-wide screen on a 960-wide world; the ship is 16 wide.
        assert_eq!(cams, vec![160.0, 0.0, 640.0]);
        // Its _draw scrolls the world, then draws the HUD unshifted.
        let (first, last): (String, String) = game
            .frame()
            .lua
            .load(
                "local cams = {}
                 gfx = setmetatable({ camera = function(x, y)
                   cams[#cams + 1] = string.format('%d,%d', x, y)
                 end }, { __index = function() return function() end end })
                 _draw(0)
                 return cams[1], cams[#cams]",
            )
            .eval()
            .unwrap();
        assert_eq!((first.as_str(), last.as_str()), ("640,0", "0,0"));
    }

    /// The scene_switching example fades to black, swaps the scene at
    /// full black, then fades back in, and ignores input until the fade
    /// is over: with the switch button pressed every frame, the fade still
    /// makes exactly one switch.
    #[test]
    fn the_scene_switching_example_fades_between_scenes() {
        let mut game = load_example("examples/scene_switching/main.lua");
        let (launch, fade_out, fade_in, after, back): (
            Vec<f64>,
            Vec<f64>,
            Vec<f64>,
            String,
            String,
        ) = game
            .frame()
            .lua
            .load(
                "Pressing = false
                     input.pressed = function() return Pressing end
                     input.mapping_for = function() return 'X' end
                     -- The alpha of the full-screen black overlay _draw
                     -- puts on top, 0 when there is none.
                     local real_gfx = gfx
                     local function overlay()
                       local alpha = 0
                       gfx = setmetatable({ rect_fill = function(x, y, w, h, c, a)
                         if x == 0 and y == 0 and w == neko.GAME_W and h == neko.GAME_H
                           and c == real_gfx.COLOR_BLACK then
                           alpha = a or 1
                         end
                       end }, { __index = function(_, k)
                         local v = real_gfx[k]
                         if type(v) == 'number' then return v end
                         return function() end
                       end })
                       _draw()
                       gfx = real_gfx
                       return alpha
                     end
                     -- Steps one frame at a time until the fade ends,
                     -- recording the overlay per scene shown.
                     local function run_fade(from)
                       local outs, ins = {}, {}
                       for _ = 1, 600 do
                         _update(1 / 60)
                         if not State.fade then break end
                         local a = overlay()
                         if State.scene == from then
                           outs[#outs + 1] = a
                         else
                           ins[#ins + 1] = a
                         end
                       end
                       return outs, ins
                     end
                     local _, launch = run_fade(nil)
                     Pressing = true
                     local fade_out, fade_in = run_fade('main_menu')
                     local after = State.scene .. ' ' .. overlay()
                     run_fade('gameplay')
                     return launch, fade_out, fade_in, after, State.scene",
            )
            .eval()
            .unwrap();
        let rising = |v: &[f64]| v.windows(2).all(|w| w[0] < w[1]);
        let falling = |v: &[f64]| v.windows(2).all(|w| w[0] > w[1]);
        assert!(
            launch.len() > 1 && falling(&launch),
            "launch fades in: {launch:?}"
        );
        assert!(
            fade_out.len() > 1 && rising(&fade_out),
            "fades out: {fade_out:?}"
        );
        assert_eq!(
            fade_in.first(),
            Some(&1.0),
            "the new scene starts at full black"
        );
        assert!(
            fade_in.len() > 1 && falling(&fade_in),
            "fades in: {fade_in:?}"
        );
        assert_eq!(after, "gameplay 0", "one switch, overlay gone");
        assert_eq!(back, "main_menu", "the press after the fade switches back");
    }

    /// The state_machine example runs one player on two machines: walking
    /// right into the spikes switches `move` to run and `life` to hurt;
    /// the last hit goes straight on to dying (hurt's enter returns it),
    /// and the player respawns alive with full health.
    #[test]
    fn the_state_machine_example_hurts_kills_and_respawns_its_player() {
        let mut game = load_example("examples/state_machine/main.lua");
        let (first_hit, hp, last_hit, respawned): (String, i32, String, String) = game
            .frame()
            .lua
            .load(
                "Right = false
                 input.held = function(b) return Right and b == input.RIGHT end
                 input.pressed = function() return false end
                 local p = State.player
                 local function states() local m, l = p:state_names(); return m .. ' ' .. l end
                 -- Steps until `life` leaves `from`; returns the states then.
                 local function until_life_leaves(from)
                   for _ = 1, 1200 do
                     _update(1 / 60)
                     local _, l = p:state_names()
                     if l ~= from then return states() end
                   end
                   error('life stayed ' .. from .. ': ' .. states() .. ' at x ' .. p.x)
                 end
                 Right = true
                 local first_hit = until_life_leaves('alive')
                 local hp = p.hp
                 Right = false
                 until_life_leaves('hurt')
                 -- Wait out the invulnerability, then take the last hit.
                 for _ = 1, 120 do _update(1 / 60) end
                 p.hp = 1
                 Right = true
                 local last_hit = until_life_leaves('alive')
                 Right = false
                 until_life_leaves('dying')
                 until_life_leaves('respawning')
                 for _ = 1, 120 do _update(1 / 60) end
                 return first_hit, hp, last_hit, states() .. ' ' .. p.hp",
            )
            .eval()
            .unwrap();
        assert_eq!(first_hit, "run hurt");
        assert_eq!(hp, 2);
        assert!(last_hit.ends_with(" dying"), "{last_hit}");
        assert_eq!(respawned, "idle alive 3");
    }

    /// The band example loads its song and instrument files and plays the
    /// verse, then switches to the chorus.
    #[test]
    fn the_band_example_plays_its_song_files() {
        let _guard = crate::audio_engine::lock_engine_for_test();
        let mut game = load_example("examples/band/main.lua");
        let (verse, chorus): (bool, bool) = game
            .frame()
            .lua
            .load(
                "_update()
                 local verse = Song ~= nil and not SongStale
                 State.part = 2
                 SongStale = true
                 _update()
                 return verse, Song ~= nil and not SongStale",
            )
            .eval()
            .unwrap();
        assert!(verse && chorus);
        crate::song_registry::stop_all();
    }

    /// The sections example plays its intro once, loops the calm row, and
    /// moves to combat and then the outro only when the playing row ends;
    /// the outro stops the song, and calm starts it again.
    #[test]
    fn the_sections_example_switches_sections_when_the_row_ends() {
        use crate::audio_engine::engine;
        let _guard = crate::audio_engine::lock_engine_for_test();
        engine().install_part_renderers_for_test();
        crate::song_registry::stop_all();
        let mut game = load_example("examples/sections/main.lua");
        // One bar at the song's 120 bpm, in samples.
        const BAR: usize = 2 * crate::synth::SAMPLE_RATE as usize;
        let mut seen = Vec::new();
        // Renders `bars` bars, then presses `button` (if any) in one
        // `_update` and notes the section and what's pending.
        let mut step = |game: &mut Game, bars: f64, button: &str| {
            let _ = crate::song_registry::tests::run((bars * BAR as f64) as usize);
            let lua = &game.frame().lua;
            let note: String = lua
                .load(format!(
                    "input.pressed = function(b) return b == {button} end
                     _update()
                     input.pressed = function() return false end
                     local row = song.row(Song)
                     return tostring(row) .. ' ' .. tostring(State.pending)"
                ))
                .eval()
                .unwrap();
            seen.push(note);
        };
        game.frame().lua.load("_update()").exec().unwrap(); // starts the intro
        step(&mut game, 0.0, "nil");
        step(&mut game, 1.25, "nil"); // the intro has played once
        step(&mut game, 2.0, "input.BTN2"); // still calm: combat waits
        step(&mut game, 2.0, "nil"); // calm's two bars are up
        step(&mut game, 1.0, "nil"); // the combat loop's second row
        step(&mut game, 1.0, "input.BTN3"); // back on its first: end waits
        step(&mut game, 1.0, "nil"); // the outro
        step(&mut game, 1.0, "nil"); // it has stopped the song
        step(&mut game, 0.0, "input.BTN1"); // calm starts it again
        assert_eq!(
            seen,
            [
                "0 nil", "1 nil", "1 combat", "2 nil", "3 nil", "2 outro", "4 nil", "nil nil",
                "1 nil",
            ]
        );
        crate::song_registry::stop_all();
        let _ = engine().render_for_test(512);
    }

    /// The band example's three spaces read without a warning, and each
    /// BTN3 press switches to the next: cave, hall, then the default again.
    #[test]
    fn the_band_example_steps_through_its_spaces() {
        use crate::spaces::test_support::{heard, test_mixer};
        let _guard = crate::audio_engine::lock_engine_for_test();
        let vfs: Rc<dyn VirtualFs> = Rc::new(crate::vfs::FsBacked::from_script_path(
            std::path::Path::new("examples/band/main.lua"),
        ));
        let mixer = test_mixer();
        crate::msg::take_warnings();
        let link = EngineLink {
            spaces: crate::spaces::Spaces::shared(vfs.as_ref(), mixer),
            ..headless_link(&Config::default()).unwrap()
        };
        let mut game = build_game_for(&vfs, true, move |_| Ok(link)).unwrap();
        assert!(game.last_error().is_none(), "{:?}", game.last_error());
        assert_eq!(crate::msg::take_warnings(), Vec::<String>::new());
        let file = |name: &str| {
            let text = std::fs::read_to_string(format!("examples/band/{name}")).unwrap();
            crate::sends::read(&text).0
        };
        let default = file("sends.lua");
        assert_eq!(
            heard(mixer),
            default,
            "the game starts in the default space"
        );
        let lua = &game.frame().lua;
        lua.load("input.pressed = function(b) return b == input.BTN3 end")
            .exec()
            .unwrap();
        for expected in [file("sends/cave.lua"), file("sends/hall.lua"), default] {
            lua.load("_update()").exec().unwrap();
            assert_eq!(heard(mixer), expected);
        }
        crate::song_registry::stop_all();
    }

    /// The presets example lists every factory preset by its file name, in
    /// the library's order, plays each, and stops everything on one button.
    #[cfg(desktop)]
    #[test]
    fn the_presets_example_lists_and_plays_every_factory_preset() {
        let _guard = crate::audio_engine::lock_engine_for_test();
        let mut game = load_example("examples/presets/main.lua");
        let lua = &game.frame().lua;
        let listed: Vec<String> = lua.load("return Presets").eval().unwrap();
        let library: Vec<&str> = crate::tools::factory_presets::library()
            .iter()
            .map(|p| p.name)
            .collect();
        assert_eq!(listed, library);
        let played: usize = lua
            .load(
                "_update()
                 local played = 0
                 for i = 1, #Presets do
                   if Play(i) then played = played + 1 end
                 end
                 return played",
            )
            .eval()
            .unwrap();
        assert_eq!(played, library.len(), "every preset plays");
        let (stopped, next_demo): (bool, usize) = lua
            .load(
                "PlayDemo(1)
                 StopAll()
                 return State.playing == nil, State.demo % (#Demos + 1) + 1",
            )
            .eval()
            .unwrap();
        assert!(stopped, "StopAll stops the demo");
        assert_eq!(
            next_demo, 1,
            "after StopAll, the demo button starts from the first"
        );
        crate::audio_engine::engine().post(crate::audio_engine::Event::StopAll);
    }

    /// The presets example's words page lists every factory word and speaks
    /// each one in both voices.
    #[cfg(desktop)]
    #[test]
    fn the_presets_example_lists_and_speaks_every_factory_word() {
        use crate::audio_engine::engine;
        let _guard = crate::audio_engine::lock_engine_for_test();
        engine().install_part_renderers_for_test();
        let mut game = load_example("examples/presets/main.lua");
        let lua = &game.frame().lua;
        let mut listed: Vec<String> = lua
            .load(
                "local files = {}
                 for _, word in ipairs(Words) do
                   for _, voice in ipairs({ 'm', 'f' }) do
                     files[#files + 1] = word .. '_' .. voice
                   end
                 end
                 return files",
            )
            .eval()
            .unwrap();
        listed.sort();
        let shipped: Vec<&str> = crate::tools::factory_words::WORDS
            .iter()
            .map(|(name, _)| *name)
            .collect();
        assert_eq!(listed, shipped);
        let words: Vec<String> = lua.load("return Words").eval().unwrap();
        for (i, name) in words.iter().enumerate() {
            for voice in ["m", "f"] {
                lua.load(format!("StopAll() Say({}, '{voice}')", i + 1))
                    .exec()
                    .unwrap();
                let mix = engine().render_for_test(24_000);
                let peak = mix.iter().fold(0.0f32, |m, s| m.max(s.abs()));
                assert!(peak > 0.05, "{name}_{voice} sounds: peak {peak}");
            }
        }
        lua.load("StopAll()").exec().unwrap();
    }

    /// The words page says "all your base are belong to us" with one part,
    /// a note per word, each once the word before it ends.
    #[cfg(desktop)]
    #[test]
    fn the_presets_example_says_all_your_base_a_note_per_word() {
        use crate::audio_engine::engine;
        let _guard = crate::audio_engine::lock_engine_for_test();
        engine().install_part_renderers_for_test();
        let mut game = load_example("examples/presets/main.lua");
        let lua = &game.frame().lua;
        lua.load("StopAll() SaySentence()").exec().unwrap();
        let mut said: Vec<String> = Vec::new();
        for _ in 0..600 {
            let word: Option<String> = lua
                .load("_update() return State.sentence and Sentence[State.sentence]")
                .eval()
                .unwrap();
            let Some(word) = word else { break };
            if said.last() != Some(&word) {
                said.push(word);
            }
            engine().render_for_test(800);
        }
        assert_eq!(said.join(" "), "all your base are belong to us");
        let over: bool = lua.load("return State.sentence == nil").eval().unwrap();
        assert!(over, "the sentence ends");
        let cut: bool = lua
            .load("SaySentence() PlayDemo(1) return State.sentence == nil")
            .eval()
            .unwrap();
        assert!(cut, "a demo stops the sentence");
        lua.load("StopAll()").exec().unwrap();
    }

    /// The presets example plays a demo per genre: each compiles headless
    /// and plays only factory presets.
    #[cfg(desktop)]
    #[test]
    fn the_presets_example_plays_a_demo_for_each_genre() {
        let _guard = crate::audio_engine::lock_engine_for_test();
        let mut game = load_example("examples/presets/main.lua");
        let lua = &game.frame().lua;
        let demos: Vec<String> = lua
            .load(
                "local names = {} for i, d in ipairs(Demos) do names[i] = d.name end return names",
            )
            .eval()
            .unwrap();
        for genre in ["rock", "symphonic", "electro", "ambient"] {
            assert!(demos.iter().any(|d| d == genre), "{genre}: {demos:?}");
        }
        // Each demo replaces the one before it, and the screen's demo line
        // reads which one plays from `State`.
        for (i, name) in demos.iter().enumerate() {
            let (playing, replaced, shown): (bool, bool, bool) = lua
                .load(format!(
                    "local before = State.playing
                     local handle = PlayDemo({0})
                     return handle ~= nil, handle ~= before,
                       State.demo == {0} and State.playing == handle",
                    i + 1
                ))
                .eval()
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(playing, "{name} plays");
            assert!(replaced, "{name} replaces the demo before it");
            assert!(shown, "{name} is the demo shown as playing");
        }
        // Each demo's instruments are factory presets: the same tables
        // `Presets` loads, never an instrument of its own.
        let foreign: Vec<String> = lua
            .load(
                "local factory = {}
                 for _, name in ipairs(Presets) do
                   factory[require('instruments.' .. name)] = true
                 end
                 local foreign = {}
                 for _, d in ipairs(Demos) do
                   for track, inst in pairs(d.song.instruments) do
                     if not factory[inst] then foreign[#foreign + 1] = d.name .. '.' .. track end
                   end
                 end
                 return foreign",
            )
            .eval()
            .unwrap();
        assert!(foreign.is_empty(), "not factory presets: {foreign:?}");
        crate::song_registry::stop_all();
    }

    /// Both of the glide example's lines compile and glide with `PSL`:
    /// the plucked line over one tick, the held line over a step from its
    /// ties (ADR 0025).
    #[test]
    fn the_glide_example_glides_each_line_with_psl() {
        use crate::step_command::CommandType;
        let _guard = crate::audio_engine::lock_engine_for_test();
        let mut game = load_example("examples/glide.lua");
        for (line, want) in [(1, vec![1, 1, 1]), (2, vec![6, 6])] {
            let id: u64 = game
                .frame()
                .lua
                .load(format!(
                    "State.line = {line} SongStale = true _update(1 / 60) return Song"
                ))
                .eval()
                .unwrap_or_else(|e| panic!("line {line}: {e}"));
            let song =
                crate::song_registry::compiled(crate::song::SongHandle::new(id)).expect("compiled");
            let glides: Vec<u8> = song.phrases[0].pattern.tracks[0]
                .steps
                .iter()
                .filter_map(|s| s.cmds().get(CommandType::Psl))
                .map(|c| c.value)
                .collect();
            assert_eq!(glides, want, "line {line}");
        }
        crate::song_registry::stop_all();
    }

    /// The examples that glide with `PSL` (glide's two lines, the band's
    /// verse and chorus, the presets' electro demo) compile, and each
    /// sounds when played through a mixer of its own.
    #[cfg(desktop)]
    #[test]
    fn the_psl_examples_compile_and_sound_through_the_mixer() {
        use crate::audio_engine::{AudioEngine, Event};
        use crate::song_player::SongPlayer;
        use crate::step_command::CommandType;
        let _guard = crate::audio_engine::lock_engine_for_test();
        // Each song as compiled, taken before the next stops it.
        let compiled = |name: &str, id: u64| {
            crate::song_registry::compiled(crate::song::SongHandle::new(id))
                .unwrap_or_else(|| panic!("{name} compiled"))
        };
        let mut songs = Vec::new();
        let mut glide = load_example("examples/glide.lua");
        for (name, line) in [("glide 1", 1), ("glide 2", 2)] {
            let code = format!("State.line = {line} SongStale = true _update(1 / 60) return Song");
            let id = glide.frame().lua.load(code).eval().unwrap();
            songs.push((name, compiled(name, id)));
        }
        let mut band = load_example("examples/band/main.lua");
        for (name, part) in [("verse", 1), ("chorus", 2)] {
            let code = format!("State.part = {part} SongStale = true _update() return Song");
            let id = band.frame().lua.load(code).eval().unwrap();
            songs.push((name, compiled(name, id)));
        }
        let mut presets = load_example("examples/presets/main.lua");
        let electro: u64 = presets
            .frame()
            .lua
            .load(
                "for i, d in ipairs(Demos) do
                   if d.name == 'electro' then return PlayDemo(i) end
                 end",
            )
            .eval()
            .unwrap();
        songs.push(("electro", compiled("electro", electro)));
        crate::song_registry::stop_all();

        for (name, song) in songs {
            assert!(
                song.phrases
                    .iter()
                    .flat_map(|p| &p.pattern.tracks[0].steps)
                    .any(|s| s.cmds().get(CommandType::Psl).is_some()),
                "{name} glides with PSL"
            );
            let e = AudioEngine::new_for_test();
            let song = Box::into_raw(Box::new(song));
            let player = Box::into_raw(Box::new(SongPlayer::new(1, unsafe { &*song })));
            e.post(Event::SongStart {
                slot: 0,
                player,
                song,
            });
            // Two seconds: past the first glides of each.
            let peak = e
                .render_for_test(96_000)
                .iter()
                .fold(0.0f32, |m, s| m.max(s.abs()));
            assert!(peak > 0.01, "{name} sounds: peak {peak}");
            // The test leaks the song: the registry is what frees it.
        }
    }

    /// The examples that play synth sounds play instruments: each starts
    /// its song or drone headless, and jumper's sound effects (the land
    /// thud and coin jingle one instrument of two parts each) play.
    #[test]
    fn the_synth_examples_play_instruments() {
        let _guard = crate::audio_engine::lock_engine_for_test();
        for script in ["examples/jumper.lua", "examples/glide.lua"] {
            let mut game = load_example(script);
            let started: bool = game
                .frame()
                .lua
                .load("_update(1 / 60) return Song ~= nil and not SongStale")
                .eval()
                .unwrap_or_else(|e| panic!("{script}: {e}"));
            assert!(started, "{script} starts its song");
            crate::song_registry::stop_all();
        }
        let mut sound = load_example("examples/sound/main.lua");
        let drone: Option<u32> = sound.frame().lua.load("return State.drone").eval().unwrap();
        assert!(drone.is_some(), "the sound example's drone plays");

        // Each example's top-level locals are in scope at the end of its
        // chunk: play them from there.
        let play = |script: &str, tail: &str| {
            let mut game = load_example(script);
            let src = std::fs::read_to_string(script).unwrap();
            // The examples use compound operators, which the engine's
            // preprocessor expands before loading.
            let src = crate::preprocess::preprocess(
                format!("{src}\n{tail}").as_bytes(),
                crate::lua_vm::LuaVm::Lua55,
            )
            .unwrap();
            game.frame()
                .lua
                .load(src.as_slice())
                .exec()
                .unwrap_or_else(|e| panic!("{script}: {e}"));
        };
        play(
            "examples/jumper.lua",
            "assert(#LAND.parts == 2 and #COIN.parts == 2)
             -- The coin's second blip starts late by its part delay.
             assert(COIN.parts[2].delay and COIN.parts[2].delay > 0)
             assert((COIN.parts[2].attack or 0) < 20)
             synth.sfx(JUMP) synth.sfx(LAND) synth.sfx(COIN)",
        );
        crate::audio_engine::engine().post(crate::audio_engine::Event::StopAll);
    }

    /// The examples that played `.wav` files with `sfx` play them as sample
    /// instruments (ADR 0033): each of their instrument files plays its
    /// file, and the sound example keeps the ids it stops and checks.
    #[test]
    fn the_sound_effect_examples_play_their_wav_files_as_sample_instruments() {
        let _guard = crate::audio_engine::lock_engine_for_test();
        for (dir, stems) in [
            ("dialog", &["click"][..]),
            (
                "notetris",
                &[
                    "clear", "drop", "gameover", "hold", "levelup", "lock", "rotate", "tetris",
                ][..],
            ),
            ("snake", &["eat", "explosion"][..]),
            ("sound", &["explosion", "jump"][..]),
        ] {
            let mut game = load_example(&format!("examples/{dir}/main.lua"));
            for stem in stems {
                let plays: bool = game
                    .frame()
                    .lua
                    .load(format!(
                        "local i = require('instruments.{stem}')\n\
                         return i.sample == '{stem}' and synth.is_playing(synth.sfx(i))"
                    ))
                    .eval()
                    .unwrap_or_else(|e| panic!("{dir}/{stem}: {e}"));
                assert!(plays, "{dir}'s {stem} plays sfx/{stem}.wav");
            }
        }

        let mut sound = load_example("examples/sound/main.lua");
        let press = |game: &mut Game, button: &str| -> (u32, bool, u32) {
            game.frame()
                .lua
                .load(format!(
                    "input.pressed = function(b) return b == input.{button} end\n\
                     input.held = function() return false end\n\
                     _update(1 / 60)\n\
                     return #State.voices, State.explosion ~= nil \
                       and synth.is_playing(State.explosion), State.explosion or 0"
                ))
                .eval()
                .unwrap_or_else(|e| panic!("{button}: {e}"))
        };
        let (voices, playing, explosion) = press(&mut sound, "BTN2");
        assert_eq!(voices, 1, "the explosion's id is kept");
        assert!(playing && explosion != 0, "the explosion plays");
        let (voices, _, _) = press(&mut sound, "LEFT");
        assert_eq!(voices, 7, "a burst of six jumps at random pitches");
        // RIGHT and DOWN stop kept ids with synth.stop, and run cleanly.
        press(&mut sound, "RIGHT");
        press(&mut sound, "DOWN");
        crate::audio_engine::engine().post(crate::audio_engine::Event::StopAll);
        crate::song_registry::stop_all();
    }

    /// Songs replaced patterns (ADR 0028): calling any `pattern` function
    /// raises at the game's line, naming `song` and `nekomata migrate`.
    #[test]
    fn calling_any_pattern_function_says_to_use_song_and_migrate() {
        let vfs = project(&[("main.lua", "")]);
        let mut game = build_game_for(&vfs, false, headless_link).unwrap();
        for call in [
            "pattern.compile({ lead = 'C4' }, {})",
            "pattern.play(1)",
            "pattern.stop(1)",
            "pattern.stop_all()",
            "pattern.step(1)",
        ] {
            let err = game
                .frame()
                .lua
                .load(format!("local _ = 0\nreturn {call}"))
                .set_name("=main.lua")
                .eval::<mlua::Value>()
                .unwrap_err()
                .to_string();
            assert!(
                err.contains("main.lua:2:")
                    && err.contains("`song`")
                    && err.contains("nekomata migrate"),
                "{call}: {err}"
            );
        }
    }

    /// File sound effects are sample instruments (ADR 0033): calling any
    /// `sfx` function raises at the game's line, naming `synth.sfx` and
    /// `nekomata migrate`.
    #[test]
    fn calling_any_sfx_function_says_to_use_synth_sfx_and_migrate() {
        let vfs = project(&[("main.lua", "")]);
        let mut game = build_game_for(&vfs, false, headless_link).unwrap();
        for call in [
            "sfx.play('jump')",
            "sfx.play_ex('jump', 1, 1, 0)",
            "sfx.stop('jump')",
            "sfx.stop_all()",
            "sfx.is_playing('jump')",
        ] {
            let err = game
                .frame()
                .lua
                .load(format!("local _ = 0\nreturn {call}"))
                .set_name("=main.lua")
                .eval::<mlua::Value>()
                .unwrap_err()
                .to_string();
            assert!(
                err.contains("main.lua:2:")
                    && err.contains("synth.sfx")
                    && err.contains("nekomata migrate"),
                "{call}: {err}"
            );
        }
    }

    /// Setting a field of the retired `sfx` table (a game patching
    /// `sfx.play`) raises the same message as reading one, instead of
    /// passing silently.
    #[test]
    fn setting_an_sfx_field_says_to_use_synth_sfx_and_migrate() {
        let vfs = project(&[("main.lua", "")]);
        let mut game = build_game_for(&vfs, false, headless_link).unwrap();
        let err = game
            .frame()
            .lua
            .load("local _ = 0\nsfx.play = function() end")
            .set_name("=main.lua")
            .exec()
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("main.lua:2:")
                && err.contains("sfx.play is gone")
                && err.contains("synth.sfx")
                && err.contains("nekomata migrate"),
            "{err}"
        );
    }

    /// The waveform constants are gone; reading one says how to move on,
    /// and the other `synth` names still read as they did.
    #[test]
    fn a_retired_waveform_constant_is_an_error_that_says_how_to_migrate() {
        let vfs = project(&[("main.lua", "")]);
        let mut game = build_game_for(&vfs, false, headless_link).unwrap();
        for name in ["SINE", "SAW", "SQUARE", "NOISE", "TRIANGLE"] {
            let err = game
                .frame()
                .lua
                .load(format!("return synth.{name}"))
                .eval::<mlua::Value>()
                .unwrap_err()
                .to_string();
            assert!(
                err.contains(&format!("synth.{name}")) && err.contains("nekomata migrate"),
                "{err}"
            );
        }
        let (va, missing): (i32, mlua::Value) = game
            .frame()
            .lua
            .load("return synth.VA, synth.NOT_A_THING")
            .eval()
            .unwrap();
        assert_eq!((va, missing), (0, mlua::Value::Nil));
    }

    /// `synth.sfx` plays a Plaits model from a flat table, as one voice
    /// that its id stops.
    #[test]
    fn synth_sfx_plays_a_model_as_one_voice() {
        use crate::audio_engine::{Event, engine};
        let _guard = crate::audio_engine::lock_engine_for_test();
        engine().install_part_renderers_for_test();
        // Let voices other tests left finish.
        engine().post(Event::StopAll);
        engine().render_for_test(48_000);
        assert!(engine().active_owners().is_empty());

        let vfs = project(&[("main.lua", "")]);
        let mut game = build_game_for(&vfs, false, headless_link).unwrap();
        let id: u32 = game
            .frame()
            .lua
            .load(
                "assert(synth.VA, 'synth.VA is defined')
                 assert(synth.LOWPASS == 0 and synth.HIGHPASS == 1 and synth.BANDPASS == 2
                        and synth.NOTCH == 3, 'filter types are defined')
                 return synth.sfx({ model = synth.VA, harmonics = 0.2, timbre = 0.7,
                                    morph = 0.3, freq = 220, shape = synth.ADSR })",
            )
            .eval()
            .unwrap();
        let mix = engine().render_for_test(4_800);
        let peak = mix.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.1, "the model sounds: peak {peak}");
        assert_eq!(engine().active_owners().len(), 1, "one voice");

        game.frame()
            .lua
            .load(format!("synth.stop({id})"))
            .exec()
            .unwrap();
        engine().render_for_test(4_800);
        assert!(engine().active_owners().is_empty(), "its id stopped it");

        let err = game
            .frame()
            .lua
            .load("synth.sfx({ model = 99 })")
            .exec()
            .unwrap_err()
            .to_string();
        assert!(err.contains("unknown synth model 99"), "{err}");
    }

    #[test]
    fn synth_sfx_plays_a_two_part_instrument_as_one_voice() {
        use crate::audio_engine::{Event, engine};
        let _guard = crate::audio_engine::lock_engine_for_test();
        engine().install_part_renderers_for_test();
        // Let voices other tests left finish.
        engine().post(Event::StopAll);
        engine().render_for_test(48_000);
        assert!(engine().active_owners().is_empty());

        let vfs = project(&[("main.lua", "")]);
        let mut game = build_game_for(&vfs, false, headless_link).unwrap();
        let id: u32 = game
            .frame()
            .lua
            .load(
                "return synth.sfx({ freq = 220, parts = {
                    { model = synth.VA, shape = synth.ADSR },
                    { model = synth.PARTICLE, shape = synth.ADSR, pin = 2000, delay = 30 } } })",
            )
            .eval()
            .unwrap();
        let mix = engine().render_for_test(4_800);
        let peak = mix.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.1, "it sounds: peak {peak}");
        assert_eq!(engine().active_owners().len(), 1, "one voice");

        game.frame()
            .lua
            .load(format!("synth.stop({id})"))
            .exec()
            .unwrap();
        engine().render_for_test(4_800);
        assert!(
            engine().active_owners().is_empty(),
            "its id stopped both parts"
        );

        let err = game
            .frame()
            .lua
            .load("synth.sfx({ parts = { {}, {}, {} } })")
            .exec()
            .unwrap_err()
            .to_string();
        assert!(err.contains("at most two parts"), "{err}");
    }

    /// A song file links a two-part instrument file, one of whose parts
    /// links a word file, and `song.compile` plays it.
    #[test]
    fn song_compile_plays_the_instrument_files_a_song_file_links() {
        let _guard = crate::audio_engine::lock_engine_for_test();
        let vfs = project(&[
            ("main.lua", ""),
            ("words/hello.lua", "return \"a7e832cccd6cdffce6378707\"\n"),
            (
                "instruments/duo.lua",
                "return {
  freq = 220,
  volume = 0.5,
  parts = {
    {
      model = synth.SPEECH,
      harmonics = 0.5,
      timbre = 0.5,
      morph = 0.5,
      words = { require(\"words.hello\") },
      amp = 1,
      aux = 0,
      shape = synth.AHD,
      attack = 4,
      hold = 0,
      decay = 120,
    },
    {
      model = synth.HI_HAT,
      harmonics = 0.5,
      timbre = 0.5,
      morph = 0.5,
      pin = 8000,
      delay = 15,
      amp = 0.4,
      aux = 0,
      mods = {
        { lfo = synth.LFO_SINE, sync = synth.SYNC_1_8, dest = synth.CUTOFF, amount = 0.5 },
      },
    },
  },
}
",
            ),
            (
                "songs/tune.lua",
                "return {
  bpm = 120,
  instruments = { duo = require(\"instruments.duo\") },
  phrases = { [\"01\"] = { instrument = \"duo\", steps = { \"C4\", \"E4\" } } },
  chains = { [\"01\"] = { \"01\" } },
  rows = { { \"01\" } },
}
",
            ),
        ]);
        let mut game = build_game_for(&vfs, false, headless_link).unwrap();
        let handle: u64 = game
            .frame()
            .lua
            .load("return song.compile(require('songs.tune'))")
            .eval()
            .unwrap();
        let tune =
            crate::song_registry::compiled(crate::song::SongHandle::new(handle)).expect("compiled");
        let duo = tune.phrases[0].pattern.tracks[0].patch;
        assert_eq!((duo.freq_hz, duo.volume), (Some(220.0), Some(0.5)));
        let [speech, hat] = duo.parts.map(Option::unwrap);
        assert!(speech.words.is_some(), "the word file's word");
        assert_eq!(
            (hat.pin_hz, hat.delay_ms, hat.amp),
            (Some(8000.0), Some(15.0), Some(0.4))
        );
        assert!(hat.mods.is_some());
    }

    /// `song.compile` takes instruments of up to two parts, and a flat
    /// patch table as an instrument of one part.
    #[test]
    fn song_compile_plays_an_instrument_of_parts_or_a_flat_one() {
        let _guard = crate::audio_engine::lock_engine_for_test();
        let vfs = project(&[("main.lua", "")]);
        let mut game = build_game_for(&vfs, false, headless_link).unwrap();
        let handle: u64 = game
            .frame()
            .lua
            .load(
                "local lead = { volume = 0.5, parts = {
                     { model = synth.VA, transpose = 12 },
                     { model = synth.PARTICLE, pin = 2000, delay = 10 } } }
                 local bass = { model = synth.CHIPTUNE, volume = 0.7 }
                 return song.compile({
                   instruments = { lead = lead, bass = bass },
                   phrases = {
                     a = { instrument = 'lead', steps = 'C4, E4' },
                     b = { instrument = 'bass', steps = 'C2' },
                   },
                   chains = { a = { 'a' }, b = { 'b' } },
                   rows = { { 'a', 'b' } },
                 })",
            )
            .eval()
            .unwrap();
        let tune =
            crate::song_registry::compiled(crate::song::SongHandle::new(handle)).expect("compiled");
        // Phrases come in name order.
        let lead = tune.phrases[0].pattern.tracks[0].patch;
        let [first, second] = lead.parts.map(Option::unwrap);
        assert_eq!(first.transpose, Some(12.0));
        assert_eq!((second.pin_hz, second.delay_ms), (Some(2000.0), Some(10.0)));
        assert_eq!(lead.volume, Some(0.5));
        let bass = tune.phrases[1].pattern.tracks[0].patch;
        assert_eq!(bass.volume, Some(0.7));
        assert_eq!(bass.parts[0].unwrap().model, Some(21), "one part");
        assert!(bass.parts[1].is_none());
    }

    #[test]
    fn build_game_records_script_errors_instead_of_failing() {
        let vfs = project(&[("main.lua", r#"function _init() error("boom") end"#)]);
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        let err = game.last_error().expect("_init error recorded");
        assert!(err.starts_with("_init: "), "got: {err}");
        assert!(err.contains("boom"), "got: {err}");
    }

    #[test]
    fn build_game_without_main_records_the_load_error() {
        let vfs = project(&[]);
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        let err = game.last_error().expect("load error recorded");
        assert!(err.starts_with("initial load: "), "got: {err}");
    }

    /// Before the Lua VM choice existed, `main.lua` ran once at startup; a
    /// `lua55` game (one that never names `lua_vm`) still does.
    #[test]
    fn a_lua55_game_runs_main_lua_once_at_startup() {
        let dir = tempfile::TempDir::new().unwrap();
        let log = dir.path().join("runs");
        let main = format!(
            "local f = io.open({:?}, \"a\") f:write(\"x\") f:close()\n\
             function _config() return {{}} end\n",
            log.display().to_string()
        );
        let vfs = project(&[("main.lua", &main)]);
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        assert!(game.last_error().is_none(), "{:?}", game.last_error());
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "x");
    }

    /// The environment follows the declared Lua VM from the chunk's first
    /// line, so a `luajit` game can use `bit` at file scope.
    #[test]
    fn build_game_sets_up_the_declared_lua_vm_before_the_script_runs() {
        let vfs = project(&[(
            "main.lua",
            r#"
            local MASK = bit.band(0xFF, 0x0F)
            function _config() return { lua_vm = "luajit" } end
            function _init() Seen = { mask = MASK, unpack = unpack, jit = jit } end
            "#,
        )]);
        let mut game = build_game_for(&vfs, false, headless_link).unwrap();
        assert!(game.last_error().is_none(), "{:?}", game.last_error());
        assert_eq!(game.config().lua_vm, LuaVm::Luajit);
        let (mask, unpack_nil, jit_nil): (i64, bool, bool) = game
            .frame()
            .lua
            .load("return Seen.mask, Seen.unpack == nil, Seen.jit == nil")
            .eval()
            .unwrap();
        assert_eq!((mask, unpack_nil, jit_nil), (15, true, true));
    }

    #[test]
    fn build_game_gives_a_lua55_game_the_stock_library() {
        let vfs = project(&[(
            "main.lua",
            r#"
            function _init() HasBit = bit ~= nil; HasJit = jit ~= nil end
            "#,
        )]);
        let mut game = build_game_for(&vfs, false, headless_link).unwrap();
        assert!(game.last_error().is_none(), "{:?}", game.last_error());
        let (has_bit, has_jit): (bool, bool) = game
            .frame()
            .lua
            .load("return HasBit, HasJit")
            .eval()
            .unwrap();
        assert_eq!((has_bit, has_jit), (cfg!(luajit), cfg!(luajit)));
    }

    #[test]
    fn build_game_passes_dev_mode_to_the_api() {
        let vfs = project(&[("main.lua", "")]);
        let mut game = build_game_for(&vfs, true, headless_link).unwrap();
        let dev: bool = game.frame().lua.load("return neko.IS_DEV").eval().unwrap();
        assert!(dev);
    }

    #[test]
    fn debug_set_and_get_turn_any_value_into_text_like_gfx_text() {
        let vfs = project(&[(
            "main.lua",
            r#"
            function _init()
              neko.debug.set("s", "hi")
              neko.debug.set("i", 42)
              neko.debug.set("f", 1.5)
              neko.debug.set("b", false)
              neko.debug.set("n", nil)
              Got = {
                neko.debug.get("s"), neko.debug.get("i"), neko.debug.get("f"),
                neko.debug.get("b"), neko.debug.get("n"),
              }
              Unknown = neko.debug.get("missing")
            end
            "#,
        )]);
        let mut game = build_game_for(&vfs, true, headless_link).unwrap();
        assert!(game.last_error().is_none(), "{:?}", game.last_error());
        let got: Vec<String> = game.frame().lua.load("return Got").eval().unwrap();
        assert_eq!(got, vec!["hi", "42", "1.5", "false", "nil"]);
        let unknown: LuaValue = game.frame().lua.load("return Unknown").eval().unwrap();
        assert!(
            unknown.is_nil(),
            "unknown key reads as nil, got {unknown:?}"
        );
    }

    #[test]
    fn sprite_batch_rejects_bad_positions_with_a_catchable_lua_error() {
        let vfs = project(&[(
            "main.lua",
            r#"
            function _init()
              EmptyOk = pcall(gfx.spr_batch, 1, {})
              PairsOk = pcall(gfx.spr_batch, 99, {1, 2, 3.5, 4})
              OddOk, OddErr = pcall(gfx.spr_batch, 1, {1, 2, 3})
              NanOk, NanErr = pcall(gfx.spr_batch, 1, {1, "2"})
              ArgOk, ArgErr = pcall(gfx.spr_batch, 1, 2)
            end
            "#,
        )]);
        let mut game = build_game_for(&vfs, true, headless_link).unwrap();
        assert!(game.last_error().is_none(), "{:?}", game.last_error());
        type Got = (bool, bool, bool, String, bool, String, bool, String);
        let (empty_ok, pairs_ok, odd_ok, odd_err, nan_ok, nan_err, arg_ok, arg_err): Got = game
            .frame()
            .lua
            .load("return EmptyOk, PairsOk, OddOk, OddErr, NanOk, NanErr, ArgOk, ArgErr")
            .eval()
            .unwrap();
        assert!(
            empty_ok && pairs_ok,
            "valid batches draw (nothing, headless)"
        );
        assert!(!odd_ok && !nan_ok && !arg_ok);
        assert_eq!(
            odd_err,
            "gfx.spr_batch: positions has 3 values; expected x, y pairs"
        );
        assert_eq!(
            nan_err,
            "bad positions[2] to 'gfx.spr_batch' (number expected, got string)"
        );
        assert!(
            arg_err.contains("bad argument #2 to 'gfx.spr_batch' (table expected, got number)"),
            "got: {arg_err}"
        );
    }

    /// A **triangle batch** checks its triangles and options wherever it is
    /// called, and its errors name the game's line.
    #[test]
    fn a_bad_triangle_batch_is_a_catchable_error_at_the_games_line() {
        let main = "local function flat(count)\n\
                    \x20 local t = {}\n\
                    \x20 for i = 1, count do t[i] = 1 end\n\
                    \x20 return t\n\
                    end\n\
                    local function try(triangles, options)\n\
                    \x20 local ok, err = pcall(function()\n\
                    \x20   gfx.tri_batch(triangles, options)\n\
                    \x20 end)\n\
                    \x20 return ok and 'ok' or err\n\
                    end\n\
                    function _init()\n\
                    \x20 local behind = flat(16)\n\
                    \x20 behind[8] = 0\n\
                    \x20 local text = flat(16)\n\
                    \x20 text[2] = 'x'\n\
                    \x20 Got = {\n\
                    \x20   try({}), try(flat(32)), try(flat(16), { sheet = true }),\n\
                    \x20   try(flat(16), { image = 'missing' }),\n\
                    \x20   try(flat(15)), try(text), try(behind),\n\
                    \x20   try(flat(16), { shet = true }), try(3), try({}, 3),\n\
                    \x20   try(flat(16), {\n\
                    \x20     sheet = true, rect = { x = 16, y = 0, w = 16, h = 16 }, alpha = 0.5,\n\
                    \x20     fog = { color = gfx.COLOR_BLUE, from = 10, to = 40 },\n\
                    \x20   }),\n\
                    \x20   try(flat(16), { sheet = true, rect = { x = 16, y = 0, w = 16 } }),\n\
                    \x20   try(flat(16), { alpha = 'half' }),\n\
                    \x20   try(flat(16), { fog = { color = 1, from = 40, to = 10 } }),\n\
                    \x20 }\n\
                    end\n";
        let mut game =
            build_game_for(&project(&[("main.lua", main)]), false, headless_link).unwrap();
        assert!(game.last_error().is_none(), "{:?}", game.last_error());
        let got: Vec<String> = game.frame().lua.load("return Got").eval().unwrap();
        let line = |message: &str| format!("main.lua:8: {message}");
        assert_eq!(
            got,
            [
                "ok".into(),
                "ok".into(),
                "ok".into(),
                "ok".into(),
                line("gfx.tri_batch: triangles has 15 values; expected 16 for each triangle"),
                line("bad triangles[2] to 'gfx.tri_batch' (number expected, got string)"),
                line("bad triangles[8] to 'gfx.tri_batch' (distance above 0 expected, got 0)"),
                line(
                    "gfx.tri_batch: unknown option 'shet'; expected sheet, image, rect, alpha or fog"
                ),
                line("bad argument #1 to 'gfx.tri_batch' (table expected, got number)"),
                line("bad argument #2 to 'gfx.tri_batch' (table expected, got number)"),
                "ok".into(),
                line("bad options.rect.h to 'gfx.tri_batch' (number expected, got nil)"),
                line("bad options.alpha to 'gfx.tri_batch' (number expected, got string)"),
                line("bad options.fog.to to 'gfx.tri_batch' (more than from expected, got 10)"),
            ]
        );
    }

    #[test]
    fn sprite_batch_ex_checks_all_seven_arguments_and_its_positions() {
        let vfs = project(&[(
            "main.lua",
            r#"
            local W = gfx.COLOR_TRUE_WHITE
            function _init()
              EmptyOk = pcall(gfx.spr_batch_ex, 1, {}, true, false, 1.5, W, 0.5)
              PairsOk = pcall(gfx.spr_batch_ex, 99, {1, 2, 3.5, 4}, false, true, 0, 8, 1)
              OddOk, OddErr = pcall(gfx.spr_batch_ex, 1, {1, 2, 3}, false, false, 0, W, 1)
              TypeOk, TypeErr = pcall(gfx.spr_batch_ex, 1, {1, 2}, "no", false, 0, W, 1)
              MissOk, MissErr = pcall(gfx.spr_batch_ex, 1, {1, 2}, false, false, 0, W)
            end
            "#,
        )]);
        let mut game = build_game_for(&vfs, true, headless_link).unwrap();
        assert!(game.last_error().is_none(), "{:?}", game.last_error());
        type Got = (bool, bool, bool, String, bool, String, bool, String);
        let (empty_ok, pairs_ok, odd_ok, odd_err, type_ok, type_err, miss_ok, miss_err): Got = game
            .frame()
            .lua
            .load("return EmptyOk, PairsOk, OddOk, OddErr, TypeOk, TypeErr, MissOk, MissErr")
            .eval()
            .unwrap();
        assert!(
            empty_ok && pairs_ok,
            "valid batches draw (nothing, headless)"
        );
        assert!(!odd_ok && !type_ok && !miss_ok);
        assert_eq!(
            odd_err,
            "gfx.spr_batch_ex: positions has 3 values; expected x, y pairs"
        );
        assert!(
            type_err
                .contains("bad argument #3 to 'gfx.spr_batch_ex' (boolean expected, got string)"),
            "got: {type_err}"
        );
        assert!(
            miss_err.contains("bad argument #7 to 'gfx.spr_batch_ex' (number expected, got nil)"),
            "got: {miss_err}"
        );
    }

    #[test]
    fn debug_rejects_a_non_string_key_with_a_catchable_lua_error() {
        let vfs = project(&[(
            "main.lua",
            r#"
            function _init()
              SetOk, SetErr = pcall(neko.debug.set, nil, 1)
              GetOk, GetErr = pcall(neko.debug.get, 5)
              neko.debug.set("bare")
              Bare = neko.debug.get("bare")
            end
            "#,
        )]);
        let mut game = build_game_for(&vfs, true, headless_link).unwrap();
        assert!(game.last_error().is_none(), "{:?}", game.last_error());
        let (set_ok, set_err, get_ok, get_err, bare): (bool, String, bool, String, String) = game
            .frame()
            .lua
            .load("return SetOk, SetErr, GetOk, GetErr, Bare")
            .eval()
            .unwrap();
        assert!(!set_ok && !get_ok);
        assert!(
            set_err.contains("bad argument #1 to 'neko.debug.set' (string expected, got nil)"),
            "got: {set_err}"
        );
        assert!(
            get_err.contains("bad argument #1 to 'neko.debug.get' (string expected, got number)"),
            "got: {get_err}"
        );
        assert_eq!(bare, "nil", "a missing value still sets the row to nil");
    }

    /// **Live reload**'s script step, against an on-disk **project**:
    /// the in-memory bundle VFS has no mtimes, so it can't stand in for
    /// a developer saving files in `nekomata dev`.
    #[cfg(desktop)]
    mod script_reload {
        use super::*;
        use crate::game::ScriptReload;
        use std::fs;
        use std::time::SystemTime;
        use tempfile::TempDir;

        /// A game built in dev mode from an on-disk project, with a clock
        /// for its saves: each save lands one second after the last, so
        /// live reload sees it however coarse the filesystem's mtimes are.
        struct Dev {
            /// A successful reload stops every song in the process, so
            /// a game that reloads holds the audio test lock.
            _audio: std::sync::MutexGuard<'static, ()>,
            /// Kept alive for as long as the game runs.
            dir: TempDir,
            game: Game,
            /// Saves are dated from here: an hour after the game was
            /// built, past every file the project was written with.
            epoch: SystemTime,
            /// Seconds past `epoch` the last save was dated.
            clock: std::cell::Cell<u64>,
        }

        impl Dev {
            /// Writes `files` to a temp directory and builds the game in
            /// dev mode, which must load without a script error.
            fn start(files: &[(&str, &str)]) -> Self {
                let dir = TempDir::new().unwrap();
                for (path, src) in files {
                    write(&dir, path, src);
                }
                Self::start_in(dir)
            }

            /// Builds the game from a project already written to `dir`.
            fn start_in(dir: TempDir) -> Self {
                let audio = crate::audio_engine::lock_engine_for_test();
                // Starts from silence, whatever an earlier test left.
                crate::song_registry::stop_all();
                crate::audio_engine::engine().post(crate::audio_engine::Event::StopAll);
                let vfs: Rc<dyn VirtualFs> = Rc::new(crate::vfs::FsBacked::from_script_path(
                    &dir.path().join("main.lua"),
                ));
                let game = build_game_for(&vfs, true, headless_link).unwrap();
                assert!(game.last_error().is_none(), "{:?}", game.last_error());
                Self {
                    _audio: audio,
                    dir,
                    game,
                    epoch: SystemTime::now() + std::time::Duration::from_secs(3600),
                    clock: std::cell::Cell::new(0),
                }
            }

            /// Writes `src` to `path` in the project, as a developer's save.
            fn save(&self, path: &str, src: &str) {
                self.clock.set(self.clock.get() + 1);
                self.save_at(path, src, self.clock.get());
            }

            /// [`Dev::save`], dated `secs` past the epoch whatever
            /// the clock says.
            fn save_at(&self, path: &str, src: &str, secs: u64) {
                write(&self.dir, path, src);
                crate::vfs::touch(
                    &self.dir.path().join(path),
                    self.epoch + std::time::Duration::from_secs(secs),
                );
            }

            /// One frame's live reload check.
            fn reload(&mut self) -> ScriptReload {
                self.game.poll_reload()
            }

            /// Evaluates `code` in the game's Lua state.
            fn eval<T: FromLuaMulti>(&mut self, code: &str) -> T {
                self.game.frame().lua.load(code).eval().unwrap()
            }

            fn update(&mut self) {
                let update = self.game.frame().callbacks.update.clone().unwrap();
                update.call::<()>(()).unwrap();
            }
        }

        fn write(dir: &TempDir, path: &str, src: &str) {
            let full = dir.path().join(path);
            if let Some(parent) = full.parent() {
                fs::create_dir_all(parent).unwrap();
            }
            fs::write(full, src).unwrap();
        }

        #[test]
        fn a_stepper_in_state_goes_on_across_a_live_reload() {
            let game = "function _init() State = { clock = util.stepper(10) } end";
            let mut dev = Dev::start(&[("main.lua", game)]);
            assert_eq!(dev.eval::<i32>("return State.clock:update(0.07)"), 0);

            dev.save("main.lua", &format!("{game}\nEdited = true"));
            assert_eq!(dev.reload(), ScriptReload::Reloaded);

            assert!(dev.eval::<bool>("return Edited"));
            assert_eq!(dev.eval::<i32>("return State.clock:update(0.07)"), 1);
            let progress: f64 = dev.eval("return State.clock.progress");
            assert!((progress - 0.4).abs() < 1e-6, "{progress}");
        }

        #[test]
        fn nothing_reloads_until_a_file_is_saved() {
            let mut dev = Dev::start(&[("main.lua", "Runs = (Runs or 0) + 1")]);

            assert_eq!(dev.reload(), ScriptReload::Nothing);
            assert_eq!(dev.eval::<i32>("return Runs"), 1);
        }

        /// A shipped game's files don't change, and `nekomata run` doesn't
        /// watch them: outside dev mode a save never re-runs the script.
        #[test]
        fn outside_dev_mode_a_save_never_reloads() {
            let dir = TempDir::new().unwrap();
            write(&dir, "main.lua", "Runs = (Runs or 0) + 1");
            let vfs: Rc<dyn VirtualFs> = Rc::new(crate::vfs::FsBacked::from_script_path(
                &dir.path().join("main.lua"),
            ));
            let mut game = build_game_for(&vfs, false, headless_link).unwrap();

            write(&dir, "main.lua", "Runs = (Runs or 0) + 10");
            let later = SystemTime::now() + std::time::Duration::from_secs(3600);
            crate::vfs::touch(&dir.path().join("main.lua"), later);

            assert_eq!(game.poll_reload(), ScriptReload::Nothing);
            let runs: i32 = game.frame().lua.load("return Runs").eval().unwrap();
            assert_eq!(runs, 1);
        }

        #[test]
        fn a_failed_reload_is_the_last_error_and_waits_for_the_next_save() {
            let mut dev = Dev::start(&[("main.lua", "Hp = 3")]);

            dev.save("main.lua", "Hp = = 5");
            assert!(matches!(dev.reload(), ScriptReload::Skipped(_)));
            let err = dev.game.last_error().expect("the skip is the last error");
            assert!(err.starts_with("reload skipped: "), "{err}");

            assert_eq!(dev.reload(), ScriptReload::Nothing, "not retried");
            assert!(dev.game.last_error().is_some(), "still shown");

            dev.save("main.lua", "Hp = 5");
            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            assert_eq!(dev.game.last_error(), None);
            assert_eq!(dev.eval::<i32>("return Hp"), 5);
        }

        #[test]
        fn a_runtime_error_on_reload_is_the_last_error() {
            let mut dev = Dev::start(&[("main.lua", "Hp = 3")]);

            dev.save("main.lua", "error('kaboom')");

            assert!(matches!(dev.reload(), ScriptReload::RuntimeError(_)));
            let err = dev.game.last_error().expect("the error is the last error");
            assert!(
                err.starts_with("reload: ") && err.contains("kaboom"),
                "{err}"
            );
        }

        /// The `data/` change is newer than the `.lua` save that follows it,
        /// but that save is still compiled, so the reload is skipped rather
        /// than running the broken module.
        #[test]
        fn a_data_only_change_re_runs_the_script_without_moving_where_reloads_compile_from() {
            let mut dev = Dev::start(&[
                (
                    "main.lua",
                    r#"Player = require("player") Level = neko.read_json("level.json")"#,
                ),
                ("player.lua", "return { hp = 3 }"),
                ("data/level.json", r#"{ "w": 3 }"#),
            ]);

            dev.save_at("data/level.json", r#"{ "w": 7 }"#, 10);
            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            assert_eq!(dev.eval::<i32>("return Level.w"), 7);

            dev.save_at("player.lua", "return { hp = }", 5);
            let outcome = dev.reload();
            let ScriptReload::Skipped(msg) = outcome else {
                panic!("expected a skipped reload, got {outcome:?}");
            };
            assert!(msg.contains("player.lua"), "{msg}");
        }

        #[test]
        fn a_save_made_while_another_file_was_broken_is_compiled_on_the_next_reload() {
            let mut dev = Dev::start(&[
                (
                    "main.lua",
                    r#"Player = require("player") Enemy = require("enemy")"#,
                ),
                ("player.lua", "return { hp = 3 }"),
                ("enemy.lua", "return { hp = 1 }"),
            ]);
            dev.save("player.lua", "return { hp = }");
            assert!(matches!(dev.reload(), ScriptReload::Skipped(_)));
            dev.save("enemy.lua", "return { hp = = 2 }");
            assert!(matches!(dev.reload(), ScriptReload::Skipped(_)));

            dev.save("player.lua", "return { hp = 5 }");

            let outcome = dev.reload();
            let ScriptReload::Skipped(msg) = outcome else {
                panic!("expected a skipped reload, got {outcome:?}");
            };
            assert!(msg.contains("enemy.lua"), "{msg}");
            assert_eq!(dev.eval::<i32>("return Player.hp"), 3);
        }

        /// A reload stops every **song**, whose handles the re-run script
        /// compiles afresh, but not a **voice** the game still holds the
        /// id of.
        #[test]
        fn a_reload_stops_songs_and_keeps_voices_sounding() {
            use crate::audio_engine::{Event, engine};
            use crate::song_registry::tests::run;
            let main = r#"
                function _init()
                  Voice = synth.sfx({ shape = synth.ADSR, freq = 440 })
                  Tune = song.compile({
                    bpm = 60,
                    instruments = { lead = { shape = synth.ADSR } },
                    phrases = { ["01"] = { steps = { "C4" }, instrument = "lead" } },
                    chains = { ["01"] = { "01" } },
                    rows = { { "01" } },
                  })
                  song.play(Tune)
                end
            "#;
            let mut dev = Dev::start(&[("main.lua", main)]);
            let tune: u64 = dev.eval("return Tune");
            let sounding = || {
                let _ = run(512);
                let held = engine().held_voices();
                (
                    held.iter().any(|(owner, _)| *owner == tune),
                    held.iter().any(|(_, freq)| *freq == 440.0),
                )
            };
            assert_eq!(sounding(), (true, true), "song and voice before");

            dev.save("main.lua", &format!("{main}\n-- edited"));
            assert_eq!(dev.reload(), ScriptReload::Reloaded);

            assert_eq!(sounding(), (false, true), "song and voice after");
            assert!(
                !dev.eval::<bool>("return song.position(Tune, 0) ~= nil"),
                "its handle is gone"
            );
            engine().post(Event::StopAll);
            let _ = run(4_410);
        }

        #[test]
        fn an_edited_module_is_seen_after_a_reload() {
            let mut dev = Dev::start(&[
                ("main.lua", r#"Player = require("player")"#),
                ("player.lua", "return { hp = 3 }"),
            ]);

            dev.save("player.lua", "return { hp = 5 }");

            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            assert_eq!(dev.eval::<i32>("return Player.hp"), 5);
        }

        #[test]
        fn state_survives_a_reload_and_init_does_not_run() {
            let main = r#"
                function _init()
                  Inits = (Inits or 0) + 1
                  State = { score = 0 }
                end
                function _update() State.score = State.score + 1 end
            "#;
            let mut dev = Dev::start(&[("main.lua", main)]);
            dev.update();
            dev.update();

            dev.save("main.lua", &format!("{main}\n-- edited"));

            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            assert_eq!(dev.eval::<(i32, i32)>("return State.score, Inits"), (2, 1));
        }

        const ANIM_MAIN: &str = r#"
            local Anims = require("animations.hero")
            function _init()
              State = { anim = anim.player(Anims) }
              State.anim:play("walk")
            end
            function _update() State.anim:update(0.1) end
        "#;

        /// A 200 ms `walk` of sprites `a` then `b`, 100 ms each.
        fn hero(a: i32, b: i32) -> String {
            format!(
                "return {{ walk = {{ mode = \"loop\", frames = {{ \
                 {{ spr = {a}, ms = 100 }}, {{ spr = {b}, ms = 100 }} }} }} }}"
            )
        }

        #[test]
        fn an_animation_player_in_state_keeps_its_clock_across_a_reload() {
            let mut dev = Dev::start(&[
                ("main.lua", ANIM_MAIN),
                ("animations/hero.lua", &hero(1, 2)),
            ]);
            dev.update();
            assert_eq!(dev.eval::<i32>("return State.anim:spr()"), 2);

            dev.save("main.lua", &format!("{ANIM_MAIN}\n-- edited"));

            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            assert_eq!(dev.eval::<i32>("return State.anim:spr()"), 2);
            dev.update();
            assert_eq!(dev.eval::<i32>("return State.anim:spr()"), 1);
        }

        #[test]
        fn a_camera_follow_in_state_keeps_following_across_a_reload() {
            let main = r#"
                function _init()
                  State = { cam = util.camera_follow{ w = 100, h = 100 }, px = 50 }
                  State.cam:snap(State.px, 50)
                end
                function _update()
                  State.px = State.px + 10
                  State.cam:update(State.px, 50, 1 / 60)
                end
            "#;
            let mut dev = Dev::start(&[("main.lua", main)]);
            dev.update();
            assert_eq!(dev.eval::<f64>("return State.cam.x"), 10.0);

            dev.save("main.lua", &format!("{main}\n-- edited"));

            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            assert_eq!(dev.eval::<f64>("return State.cam.x"), 10.0);
            dev.update();
            assert_eq!(dev.eval::<f64>("return State.cam.x"), 20.0);
        }

        #[test]
        fn a_timer_and_cooldown_in_state_keep_counting_across_a_reload() {
            let main = r#"
                function _init()
                  State = { t = util.timer(0.3), cd = util.cooldown(0.3), fires = 0 }
                  State.cd:reset()
                end
                function _update()
                  if State.t:update(0.1) then State.fires = State.fires + 1 end
                  State.cd:update(0.1)
                end
            "#;
            let mut dev = Dev::start(&[("main.lua", main)]);
            dev.update();
            dev.update();

            dev.save("main.lua", &format!("{main}\n-- edited"));

            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            assert_eq!(
                dev.eval::<(i32, bool)>("return State.fires, State.cd:ready()"),
                (0, false)
            );
            dev.update();
            assert_eq!(
                dev.eval::<(i32, bool)>("return State.fires, State.cd:ready()"),
                (1, true)
            );
            dev.update();
            assert_eq!(dev.eval::<i32>("return State.fires"), 1);
        }

        /// A player class whose module builds a state machine of one
        /// state, named `state`, whose update adds `step` to the player's
        /// count.
        fn walker(step: i32, state: &str) -> String {
            format!(
                r#"
                local machine = util.state_machine({{
                  {state} = {{ update = function(p) p.steps = p.steps + {step} end }},
                }})
                local Player = {{}}
                Player.__index = Player
                function Player.new()
                  local p = setmetatable({{ steps = 0 }}, Player)
                  machine:change(p, "{state}")
                  return p
                end
                function Player:update() machine:update(self) end
                return Player
                "#
            )
        }

        const WALKER_MAIN: &str = r#"
            local Player = require("player")
            function _init() State = { p = Player.new() } end
            function _update() State.p:update() end
        "#;

        /// The player in `State` keeps its state's name, and the machine
        /// the saved module rebuilt runs the edited update on the next
        /// frame, without a reset.
        #[test]
        fn a_state_machine_runs_its_edited_state_after_a_reload() {
            let mut dev = Dev::start(&[
                ("main.lua", WALKER_MAIN),
                ("player.lua", &walker(1, "walk")),
            ]);
            dev.update();

            dev.save("player.lua", &walker(10, "walk"));

            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            assert_eq!(
                dev.eval::<(i32, String)>("return State.p.steps, State.p.state"),
                (1, "walk".into())
            );
            dev.update();
            assert_eq!(dev.eval::<i32>("return State.p.steps"), 11);
        }

        /// Renaming the state the player is in raises on the next frame,
        /// naming the old state and the ones the machine has now.
        #[test]
        fn a_state_renamed_by_a_reload_raises_on_the_next_update() {
            let mut dev = Dev::start(&[
                ("main.lua", WALKER_MAIN),
                ("player.lua", &walker(1, "walk")),
            ]);
            dev.update();

            dev.save("player.lua", &walker(1, "stroll"));

            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            let err: String = dev.eval(
                "local ok, err = pcall(function() State.p:update() end)
                 assert(not ok, 'expected an error')
                 return tostring(err)",
            );
            assert!(
                err.contains(r#"util.state_machine:update: no state named "walk" (have: stroll)"#),
                "{err}"
            );
        }

        #[test]
        fn a_re_saved_animation_file_changes_the_playing_sprite_without_a_reset() {
            let mut dev = Dev::start(&[
                ("main.lua", ANIM_MAIN),
                ("animations/hero.lua", &hero(1, 2)),
            ]);
            dev.update();

            dev.save("animations/hero.lua", &hero(7, 8));

            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            assert_eq!(dev.eval::<i32>("return State.anim:spr()"), 8);
        }

        #[test]
        fn an_animation_removed_from_a_re_saved_file_raises_on_the_next_call() {
            let mut dev = Dev::start(&[
                ("main.lua", ANIM_MAIN),
                ("animations/hero.lua", &hero(1, 2)),
            ]);
            dev.update();

            dev.save(
                "animations/hero.lua",
                "return { idle = { mode = \"loop\", frames = { { spr = 9, ms = 100 } } } }",
            );

            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            let err: String = dev.eval(
                "local ok, err = pcall(function() return State.anim:spr() end)
                 assert(not ok, 'expected an error')
                 return tostring(err)",
            );
            assert!(err.contains(r#"no animation named "walk""#), "{err}");
            assert!(err.contains("(have: idle)"), "{err}");
        }

        #[test]
        fn a_reload_binds_the_edited_callbacks() {
            let mut dev = Dev::start(&[("main.lua", "function _update() Ran = 'old' end")]);

            dev.save("main.lua", "function _update() Ran = 'new' end");

            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            dev.update();
            assert_eq!(dev.eval::<String>("return Ran"), "new");
        }

        #[test]
        fn a_runtime_error_keeps_the_previous_callbacks_bound() {
            let mut dev = Dev::start(&[("main.lua", "function _update() Ran = 'old' end")]);

            dev.save(
                "main.lua",
                "function _update() Ran = 'new' end\nerror('kaboom')",
            );
            let outcome = dev.reload();

            let ScriptReload::RuntimeError(msg) = outcome else {
                panic!("expected a runtime error, got {outcome:?}");
            };
            assert!(msg.contains("kaboom"), "got: {msg}");
            dev.update();
            assert_eq!(dev.eval::<String>("return Ran"), "old");
        }

        #[test]
        fn a_data_file_change_re_runs_top_level_reads() {
            let mut dev = Dev::start(&[
                ("main.lua", r#"Level = neko.read_json("level.json")"#),
                ("data/level.json", r#"{ "w": 3 }"#),
            ]);

            dev.save("data/level.json", r#"{ "w": 7 }"#);

            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            assert_eq!(dev.eval::<i32>("return Level.w"), 7);
        }

        #[test]
        fn a_module_that_does_not_compile_skips_the_reload() {
            let main = r#"
                Player = require("player")
                Saves = (Saves or 0) + 1
                function _update() Ran = 'old' end
            "#;
            let mut dev = Dev::start(&[("main.lua", main), ("player.lua", "return { hp = 3 }")]);

            dev.save("main.lua", &main.replace("'old'", "'new'"));
            dev.save("player.lua", "return { hp = = 5 }");
            let outcome = dev.reload();

            let ScriptReload::Skipped(msg) = outcome else {
                panic!("expected a skipped reload, got {outcome:?}");
            };
            assert!(
                msg.contains("player.lua") && msg.contains(":1:"),
                "got: {msg}"
            );
            dev.update();
            let (ran, saves, hp, cached): (String, i32, i32, bool) =
                dev.eval(r#"return Ran, Saves, Player.hp, package.loaded.player == Player"#);
            assert_eq!((ran.as_str(), saves, hp, cached), ("old", 1, 3, true));
        }

        const LUAJIT_MAIN: &str = r#"
            function _config() return { lua_vm = "luajit" } end
            Player = require("player")
        "#;

        /// `player.lua` is required from `_init`, so `_config` reads on
        /// both VMs and the game is `luajit`. (Required at file scope, the
        /// failing `require` would keep `_config` from being read on
        /// `lua55`, and Lua's own error would name the line instead.)
        #[test]
        fn a_luajit_game_reports_luajit_only_syntax_with_file_and_line_on_load() {
            let dir = TempDir::new().unwrap();
            write(
                &dir,
                "main.lua",
                "function _config() return { lua_vm = 'luajit' } end\n\
                 function _init() Player = require('player') end\n",
            );
            write(&dir, "player.lua", "return {\n  hp = 0b11,\n}");
            let vfs: Rc<dyn VirtualFs> = Rc::new(crate::vfs::FsBacked::from_script_path(
                &dir.path().join("main.lua"),
            ));

            let game = build_game_for(&vfs, true, headless_link).unwrap();

            let msg = game.last_error().expect("a dialect error in the overlay");
            assert!(
                msg.contains("player.lua:2:")
                    && msg.contains("0b11")
                    && msg.contains("LuaJIT-only"),
                "got: {msg}"
            );
        }

        /// A flat-file game's folder is shared with other scripts (like
        /// `examples/`): only the files the game loads get the dialect
        /// check, not every `.lua` file beside it.
        #[test]
        fn a_luajit_game_ignores_files_it_never_loads() {
            let dir = TempDir::new().unwrap();
            write(
                &dir,
                "jit_game.lua",
                "function _config() return { lua_vm = 'luajit' } end\n",
            );
            write(&dir, "other_game.lua", "local half = 7 // 2\n");
            let vfs: Rc<dyn VirtualFs> = Rc::new(crate::vfs::FsBacked::from_script_path(
                &dir.path().join("jit_game.lua"),
            ));

            let game = build_game_for(&vfs, true, headless_link).unwrap();

            assert_eq!(game.last_error(), None);
        }

        /// Saving a script the game never loads (another game in a shared
        /// folder) doesn't hold back the next reload.
        #[test]
        fn a_luajit_game_reloads_past_a_file_it_never_loads() {
            let main = "function _config() return { lua_vm = 'luajit' } end\n\
                        function _update() Ran = 'old' end\n";
            let mut dev = Dev::start(&[("main.lua", main)]);

            dev.save("other_game.lua", "local half = 7 // 2\n");
            dev.save("main.lua", &main.replace("'old'", "'new'"));

            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            dev.update();
            assert_eq!(dev.eval::<String>("return Ran"), "new");
        }

        /// On `lua55` that line keeps `main.lua` (and so `_config`) from
        /// loading at all, so the game is `lua55` and Lua's own error
        /// names the line; on LuaJIT the dialect check says why.
        #[test]
        fn a_luajit_game_reports_luajit_only_syntax_in_main_lua() {
            let dir = TempDir::new().unwrap();
            write(
                &dir,
                "main.lua",
                "local MASK = 0b101\nfunction _config() return { lua_vm = \"luajit\" } end\n",
            );
            let vfs: Rc<dyn VirtualFs> = Rc::new(crate::vfs::FsBacked::from_script_path(
                &dir.path().join("main.lua"),
            ));

            let game = build_game_for(&vfs, true, headless_link).unwrap();

            let msg = game.last_error().expect("an error in the overlay");
            assert!(msg.contains("main.lua:1:"), "got: {msg}");
            if cfg!(luajit) {
                assert_eq!(game.config().lua_vm, LuaVm::Luajit);
                assert!(msg.contains("LuaJIT-only"), "got: {msg}");
            } else {
                assert_eq!(game.config().lua_vm, LuaVm::Lua55);
                assert!(msg.contains("0b101"), "got: {msg}");
            }
        }

        #[test]
        fn luajit_only_syntax_skips_the_reload_until_the_line_is_fixed() {
            let mut dev = Dev::start(&[
                ("main.lua", LUAJIT_MAIN),
                ("player.lua", "return { hp = 3 }"),
            ]);

            dev.save("player.lua", "return {\n  hp = 5LL,\n}");
            let outcome = dev.reload();
            let ScriptReload::Skipped(msg) = outcome else {
                panic!("expected a skipped reload, got {outcome:?}");
            };
            assert!(
                msg.contains("player.lua:2:") && msg.contains("5LL") && msg.contains("LuaJIT-only"),
                "got: {msg}"
            );

            dev.save("player.lua", "return {\n  hp = 5,\n}");
            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            assert_eq!(dev.eval::<i32>("return Player.hp"), 5);
        }

        #[test]
        fn fixing_the_file_applies_every_edit_since_the_last_good_reload() {
            let mut dev = Dev::start(&[
                (
                    "main.lua",
                    r#"Player = require("player") Enemy = require("enemy")"#,
                ),
                ("player.lua", "return { hp = 3 }"),
                ("enemy.lua", "return { hp = 1 }"),
            ]);

            dev.save("player.lua", "return { hp = }");
            let outcome = dev.reload();
            assert!(matches!(outcome, ScriptReload::Skipped(_)), "{outcome:?}");
            dev.save("enemy.lua", "return { hp = 2 }");
            let outcome = dev.reload();
            assert!(matches!(outcome, ScriptReload::Skipped(_)), "{outcome:?}");

            dev.save("player.lua", "return { hp = 5 }");

            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            assert_eq!(dev.eval::<(i32, i32)>("return Player.hp, Enemy.hp"), (5, 2));
        }

        #[test]
        fn an_untouched_broken_file_nothing_requires_does_not_block_a_reload() {
            let dir = TempDir::new().unwrap();
            write(&dir, "main.lua", "Hp = 3");
            write(&dir, "scratch.lua", "this is not lua");
            let long_ago = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1);
            crate::vfs::touch(&dir.path().join("scratch.lua"), long_ago);
            let mut dev = Dev::start_in(dir);

            dev.save("main.lua", "Hp = 5");

            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            assert_eq!(dev.eval::<i32>("return Hp"), 5);
        }

        /// A class **module** in the usual Lua style.
        const ENEMY: &str = r#"
            local Enemy = {}
            Enemy.__index = Enemy
            function Enemy.new() return setmetatable({}, Enemy) end
            function Enemy:speed() return 1 end
            return Enemy
        "#;

        /// A main script holding one `Enemy` in `State`.
        const ENEMY_MAIN: &str = r#"
            Enemy = require("enemy")
            function _init() State = { e = Enemy.new() } end
        "#;

        /// `ENEMY` with `speed` edited to return `n`.
        fn enemy_with_speed(n: i32) -> String {
            ENEMY.replace("return 1", &format!("return {n}"))
        }

        #[test]
        fn an_existing_object_calls_the_edited_method() {
            let mut dev = Dev::start(&[("main.lua", ENEMY_MAIN), ("enemy.lua", ENEMY)]);

            dev.save("enemy.lua", &enemy_with_speed(2));

            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            assert_eq!(dev.eval::<i32>("return State.e:speed()"), 2);
        }

        /// Objects spawned after a reload get the reloaded module's own
        /// table as their metatable, so they must pick up later edits too.
        #[test]
        fn an_object_spawned_between_reloads_calls_later_edits() {
            let mut dev = Dev::start(&[("main.lua", ENEMY_MAIN), ("enemy.lua", ENEMY)]);
            let mut spawned = Vec::new();
            for n in 2..5 {
                dev.save("enemy.lua", &enemy_with_speed(n));
                assert_eq!(dev.reload(), ScriptReload::Reloaded);
                dev.game
                    .frame()
                    .lua
                    .load(format!("Spawned{n} = Enemy.new()"))
                    .exec()
                    .unwrap();
                spawned.push(format!("Spawned{n}:speed()"));

                let speeds: Vec<i32> = dev.eval(&format!(
                    "return {{ State.e:speed(), {} }}",
                    spawned.join(", ")
                ));
                assert!(speeds.iter().all(|&s| s == n), "reload {n}: {speeds:?}");
            }
        }

        #[test]
        fn a_top_level_menu_item_registers_on_first_load_and_once_after_a_reload() {
            let main = r#"neko.menu_item("Mute", function() Picked = "old" end)"#;
            let mut dev = Dev::start(&[("main.lua", main)]);
            assert_eq!(
                crate::menu_items::snapshot_labels(&dev.game.link().menu_items),
                vec!["Mute"]
            );

            dev.save("main.lua", &main.replace("old", "new"));

            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            assert_eq!(
                crate::menu_items::snapshot_labels(&dev.game.link().menu_items),
                vec!["Mute"]
            );
            assert!(!dev.game.fire_menu_item(0));
            assert_eq!(dev.eval::<String>("return Picked"), "new");
        }

        #[test]
        fn a_field_removed_from_a_module_is_nil_after_a_reload() {
            let mut dev = Dev::start(&[
                ("main.lua", r#"Tune = require("tune")"#),
                ("tune.lua", "return { gravity = 9, drag = 1 }"),
            ]);
            dev.game.frame().lua.load("Held = Tune").exec().unwrap();

            dev.save("tune.lua", "return { gravity = 9 }");

            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            let (same, drag): (bool, Option<i32>) =
                dev.eval("return rawequal(Held, Tune), Held.drag");
            assert_eq!((same, drag), (true, None));
        }

        #[test]
        fn an_edited_metatable_on_a_module_takes_effect() {
            let callable = |n: u8| {
                format!(
                    "return setmetatable({{}}, {{ \
                       __call = function() return {n} end, \
                       __index = {{ base = {n} }} }})"
                )
            };
            let mut dev = Dev::start(&[
                ("main.lua", r#"Make = require("make")"#),
                ("make.lua", &callable(1)),
            ]);
            dev.game.frame().lua.load("Held = Make").exec().unwrap();

            dev.save("make.lua", &callable(2));

            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            assert_eq!(dev.eval::<(i32, i32)>("return Held(), Held.base"), (2, 2));
        }

        #[test]
        fn a_nested_table_in_a_module_is_replaced_not_merged() {
            let mut dev = Dev::start(&[
                ("main.lua", r#"Tune = require("tune")"#),
                ("tune.lua", "return { jump = { height = 3, hang = 1 } }"),
            ]);
            dev.game
                .frame()
                .lua
                .load("OldJump = Tune.jump")
                .exec()
                .unwrap();

            dev.save("tune.lua", "return { jump = { height = 4 } }");

            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            let (replaced, height, hang): (bool, i32, Option<i32>) = dev
                .eval("return not rawequal(OldJump, Tune.jump), Tune.jump.height, Tune.jump.hang");
            assert_eq!((replaced, height, hang), (true, 4, None));
        }

        #[test]
        fn a_module_that_becomes_a_function_is_replaced() {
            let mut dev = Dev::start(&[
                ("main.lua", r#"Greet = require("greet")"#),
                ("greet.lua", "return { hi = 'table' }"),
            ]);

            dev.save("greet.lua", "return function() return 'function' end");

            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            assert_eq!(dev.eval::<String>("return Greet()"), "function");
        }

        #[test]
        fn a_module_that_returns_a_function_keeps_reloading() {
            let mut dev = Dev::start(&[
                ("main.lua", r#"Greet = require("greet")"#),
                ("greet.lua", "return function() return 'old' end"),
            ]);

            dev.save("greet.lua", "return function() return 'new' end");

            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            assert_eq!(dev.eval::<String>("return Greet()"), "new");
        }

        #[test]
        fn a_reset_after_reloads_rebuilds_modules_from_scratch() {
            // A reset stops the global synth and song registry; `Dev`
            // holds the audio test lock.
            let mut dev = Dev::start(&[("main.lua", ENEMY_MAIN), ("enemy.lua", ENEMY)]);
            for n in 2..4 {
                dev.save("enemy.lua", &enemy_with_speed(n));
                assert_eq!(dev.reload(), ScriptReload::Reloaded);
            }
            assert!(dev.game.reset(), "the reset ran");

            let game = &mut dev.game;
            assert!(game.last_error().is_none(), "{:?}", game.last_error());
            let speed: i32 = game
                .frame()
                .lua
                .load("return State.e:speed()")
                .eval()
                .unwrap();
            assert_eq!(speed, 3);
        }
    }

    /// `song.compile`'s step volume, and its refusal of the retired step
    /// slide (ADR 0025).
    mod step_params_compile {
        use crate::api::engine::register_song_api;
        use crate::audio_engine::lock_engine_for_test;
        use mlua::Lua;

        fn compile(steps: &str) -> mlua::Result<mlua::Value> {
            let lua = Lua::new();
            lua.globals()
                .set("song", lua.create_table().unwrap())
                .unwrap();
            register_song_api(&lua, &crate::sample::bank::SampleBank::headless()).unwrap();
            let src = format!(
                "return song.compile({{ instruments = {{ lead = {{}} }},
                   phrases = {{ lead = {{ instrument = 'lead', steps = {steps} }} }},
                   chains = {{ a = {{ 'lead' }} }}, rows = {{ {{ 'a' }} }} }})"
            );
            lua.load(src).eval::<mlua::Value>()
        }

        fn error_of(track: &str) -> String {
            let _guard = lock_engine_for_test();
            match compile(track) {
                Ok(v) => panic!("expected {track} to fail, compiled to {v:?}"),
                Err(e) => e.to_string(),
            }
        }

        fn compiles(track: &str) {
            let _guard = lock_engine_for_test();
            if let Err(e) = compile(track) {
                panic!("expected {track} to compile, got {e}");
            }
        }

        #[test]
        fn a_step_slide_is_a_compile_error_that_names_nekomata_migrate() {
            for track in [
                r#"{ "C4", { note = "E4", slide = true } }"#,
                r#"{ "C4", { note = "E4", slide = false } }"#,
                r#"{ "C4", { note = "&", slide = true }, "E4" }"#,
                r#"{ "C4", { note = "-", slide = true } }"#,
                r#"{ "C4", { note = "E4", slide = 1 } }"#,
            ] {
                let err = error_of(track);
                assert!(
                    err.contains("phrase 'lead'")
                        && err.contains("step 2")
                        && err.contains("PSL")
                        && err.contains("nekomata migrate"),
                    "{track}: {err}"
                );
            }
        }

        #[test]
        fn a_step_volume_outside_0_to_1_is_a_compile_error_naming_the_step() {
            for bad in ["1.5", "-0.1", r#""loud""#, "{}"] {
                let err = error_of(&format!(
                    r#"{{ "C4", "-", {{ note = "E4", volume = {bad} }} }}"#
                ));
                assert!(
                    err.contains("phrase 'lead'")
                        && err.contains("step 3")
                        && err.contains("volume"),
                    "volume = {bad}: {err}"
                );
            }
            let err = error_of(r#"{ "C4", { note = "&", volume = 2 } }"#);
            assert!(err.contains("step 2") && err.contains("volume"), "{err}");
        }

        #[test]
        fn a_step_volume_from_0_to_1_compiles() {
            compiles(r#"{ { note = "C4", volume = 0 }, { note = "&", volume = 1 } }"#);
            compiles(r#"{ { note = "C4", volume = 0.5 } }"#);
        }

        /// The steps a Lua token table compiles to.
        fn steps_of(track: &str) -> Vec<crate::pattern::Step> {
            let lua = Lua::new();
            let tbl: mlua::Table = lua.load(format!("return {track}")).eval().unwrap();
            crate::api::engine::parse_steps(&tbl, "phrase 'lead'").unwrap()
        }

        #[test]
        fn a_tie_keeps_its_step_volume_and_a_bare_tie_has_none() {
            use crate::pattern::Step;
            let steps = steps_of(
                r#"{ "C4", { note = "&", volume = 0.5 }, "&", { note = "&", volume = 0.25 }, "E4" }"#,
            );
            assert_eq!(
                steps[1..4],
                [
                    Step::Tie {
                        volume: Some(0.5),
                        cmds: crate::step_command::StepCommands::NONE
                    },
                    Step::TIE,
                    Step::Tie {
                        volume: Some(0.25),
                        cmds: crate::step_command::StepCommands::NONE
                    },
                ]
            );
        }
    }

    /// `song.compile`'s per-step `cmd`, `cmd2` and `cmd3`: step commands
    /// (ADR 0023, ADR 0030).
    mod step_command_compile {
        use crate::api::engine::register_song_api;
        use crate::audio_engine::lock_engine_for_test;
        use crate::step_command::{COMMANDS, CommandType, StepCommand, StepCommands};
        use mlua::Lua;

        fn compile(steps: &str) -> mlua::Result<mlua::Value> {
            let lua = Lua::new();
            lua.globals()
                .set("song", lua.create_table().unwrap())
                .unwrap();
            register_song_api(&lua, &crate::sample::bank::SampleBank::headless()).unwrap();
            let src = format!(
                "return song.compile({{ instruments = {{ lead = {{}} }},
                   phrases = {{ lead = {{ instrument = 'lead', steps = {steps} }} }},
                   chains = {{ a = {{ 'lead' }} }}, rows = {{ {{ 'a' }} }} }})"
            );
            lua.load(src).eval::<mlua::Value>()
        }

        fn error_of(track: &str) -> String {
            let _guard = lock_engine_for_test();
            match compile(track) {
                Ok(v) => panic!("expected {track} to fail, compiled to {v:?}"),
                Err(e) => e.to_string(),
            }
        }

        fn compiles(track: &str) {
            let _guard = lock_engine_for_test();
            if let Err(e) = compile(track) {
                panic!("expected {track} to compile, got {e}");
            }
        }

        /// The steps a Lua token table compiles to.
        fn steps_of(track: &str) -> Vec<crate::pattern::Step> {
            let lua = Lua::new();
            let tbl: mlua::Table = lua.load(format!("return {track}")).eval().unwrap();
            crate::api::engine::parse_steps(&tbl, "phrase 'lead'").unwrap()
        }

        /// Whether ADR 0023's table (with ADR 0030's, ADR 0031's and ADR
        /// 0033's rows) allows `name` on a note, a tie and a rest, written
        /// out by hand from the ADRs.
        fn allowed(name: &str) -> [bool; 3] {
            match name {
                "ARP" | "ARC" => [true, true, false],
                "RET" => [true, false, false],
                "DEL" | "KIL" | "HOP" | "TPO" => [true, true, true],
                "OFF" => [true, true, false],
                "CHA" | "PIT" | "PSL" => [true, false, false],
                "PBN" | "PVB" | "PVX" => [true, true, false],
                "HAR" | "TBR" | "MOR" | "CUT" | "RES" | "AUX" | "PAN" | "SRV" | "SDL" => {
                    [true, true, true]
                }
                "STA" | "LOP" | "LEN" | "DEG" | "SLI" | "PLY" => [true, true, true],
                other => panic!("{other} isn't in ADR 0023's, 0030's, 0031's or 0033's table"),
            }
        }

        #[test]
        fn every_command_compiles_on_the_kinds_of_step_that_allow_it() {
            assert_eq!(
                COMMANDS.len(),
                29,
                "ADR 0023 lists 20 types, ADR 0030 two more, ADR 0031 one, ADR 0033 six"
            );
            for info in COMMANDS {
                let [note, tie, rest] = allowed(info.name);
                for (token, ok) in [("E4", note), ("&", tie), ("-", rest)] {
                    for key in ["cmd", "cmd2", "cmd3"] {
                        // PLY's highest value is its last play mode, 05.
                        let value = 0xA0.min(info.kind.max_value());
                        let track = format!(
                            r#"{{ "C4", {{ note = "{token}", {key} = "{}{value:02X}" }} }}"#,
                            info.name
                        );
                        if ok {
                            compiles(&track);
                        } else {
                            let err = error_of(&track);
                            assert!(
                                err.contains("phrase 'lead'")
                                    && err.contains("step 2")
                                    && err.contains(&format!("{key} "))
                                    && err.contains(info.name),
                                "{track}: {err}"
                            );
                        }
                    }
                }
            }
        }

        #[test]
        fn a_malformed_cmd_is_a_compile_error_naming_the_phrase_and_step() {
            for bad in [
                r#""XYZ03""#,
                r#""KIL3""#,
                r#""KIL003""#,
                r#""kil03""#,
                r#""KIL0g""#,
                r#""KIL0a""#,
                r#""""#,
                "3",
                "true",
            ] {
                for key in ["cmd", "cmd2", "cmd3"] {
                    let err = error_of(&format!(
                        r#"{{ "C4", "-", {{ note = "E4", {key} = {bad} }} }}"#
                    ));
                    assert!(
                        err.contains("phrase 'lead'")
                            && err.contains("step 3")
                            && err.contains(&format!("{key} ")),
                        "{key} = {bad}: {err}"
                    );
                }
            }
        }

        #[test]
        fn a_cmd_that_does_nothing_compiles() {
            compiles(r#"{ { note = "C4", cmd = "DEL00" }, { note = "E4", cmd = "PSL00" } }"#);
            compiles(r#"{ { note = "-", cmd = "TPO00" }, { note = "&", cmd = "HOP7F" } }"#);
        }

        #[test]
        fn each_kind_of_step_keeps_its_command() {
            use crate::pattern::Step;
            let kil = |value| {
                Some(StepCommand {
                    kind: CommandType::Kil,
                    value,
                })
            };
            let steps = steps_of(
                r#"{ { note = "C4", cmd = "KIL01" }, { note = "&", cmd = "KIL02", volume = 0.5 }, { note = "-", cmd = "KILFF" }, "E4" }"#,
            );
            assert!(matches!(steps[0], Step::Pitch(_, p) if p.cmds == StepCommands::one(kil(1))));
            assert_eq!(
                steps[1],
                Step::Tie {
                    volume: Some(0.5),
                    cmds: StepCommands::one(kil(2))
                }
            );
            assert_eq!(
                steps[2],
                Step::Rest {
                    cmds: StepCommands::one(kil(0xFF))
                }
            );
            assert!(matches!(steps[3], Step::Pitch(_, p) if p.cmds.is_empty()));
        }

        #[test]
        fn each_column_keeps_its_command_with_gaps() {
            let steps = steps_of(
                r#"{ { note = "C4", cmd3 = "ARC12" }, { note = "&", cmd = "TBR20", cmd2 = "PVX42", cmd3 = "TBR80" } }"#,
            );
            let texts = |i: usize| steps[i].cmds().0.map(|c| c.map(|c| c.to_string()));
            assert_eq!(texts(0), [None, None, Some("ARC12".into())]);
            assert_eq!(
                texts(1),
                [
                    Some("TBR20".into()),
                    Some("PVX42".into()),
                    Some("TBR80".into())
                ],
                "a same-type duplicate compiles"
            );
        }
    }
}
