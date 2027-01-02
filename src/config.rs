//! User-visible engine config returned by `_config()`. Loaded once
//! per session at startup (and once per `nekomata export` invocation),
//! and consumed by every other module that cares about
//! project-level settings (window title, save namespace, app icon,
//! pixel-perfect scaling).
//!
//! Two read paths share the same field-extraction logic:
//!
//! - **Runtime:** `Config::read_from_lua` against the live session
//!   Lua VM. Errors flow into `last_error` for the on-screen overlay.
//! - **Export:** `Config::read_for_export` spins up a throwaway VM,
//!   loads `main.lua`, calls `_config()`, and reads the same fields.
//!   Failures fall back to defaults so the export path can keep going
//!   rather than abort over a broken `_config()`.
//!
//! [`declared_lua_vm`] is the one place that decides a project's **Lua
//! VM** before a session starts (the `nekomata-jit` hand-off and the
//! session's environment); export reads the same `_config().lua_vm`.
//!
//! Centralizing here keeps the spin-up-a-VM-just-to-read-one-field
//! sprawl from creeping into `game_id`, `icon`, `macos_app`, etc.
//! `nekomata export` reads the config once and passes the resulting
//! struct down to every consumer.

use mlua::prelude::*;

use crate::bindings::DefaultBindings;
use crate::game::PhaseWatch;
use crate::lua_vm::LuaVm;
use crate::shown_actions::ShownActions;
use crate::touch_overlay::TouchSticks;

/// Game render dimensions in pixels. Travels as a unit through every
/// pipeline step (window sizing, RT creation, view transform, capture,
/// pause-menu layout) so call sites can't accidentally swap the two
/// floats.
#[derive(Debug, Clone, Copy)]
pub struct Resolution {
    pub w: f32,
    pub h: f32,
}

impl Resolution {
    /// Engine default. Mirrored into Lua as `neko.GAME_W` /
    /// `neko.GAME_H` when `_config().game_width / game_height` are
    /// not set.
    pub const DEFAULT: Self = Self { w: 320.0, h: 180.0 };
}

impl Default for Resolution {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Default cell size, in pixels, of one tile in `sprites.png` when
/// `_config().sprite_size` isn't set. Mirrored into Lua as
/// `neko.SPRITE_SIZE`. Drives `gfx.spr` indexing, the tile-picker
/// tool's grid, and the window-icon slicer.
pub const DEFAULT_SPRITE_SIZE: i32 = 16;

/// Fully-resolved project config, with defaults filled in for any
/// fields `_config()` didn't set.
#[derive(Debug, Clone)]
pub struct Config {
    /// Display name from `_config().name`. Resolved (with the project
    /// directory as fallback) by `crate::project_name::ProjectName`.
    pub name: Option<String>,
    /// When `true`, the render target upscales at integer multiples
    /// only with letterbox bars filling any leftover window space; a
    /// game larger than the window is shrunk to fit it.
    /// When `false` (default) the game fills the window while
    /// preserving aspect ratio, so bars only show on the axis with
    /// extra room.
    pub pixel_perfect: bool,
    /// Reverse-DNS id like `com.example.snake`. Optional;
    /// `GameId::resolve` falls back to a project-name-derived id
    /// when missing.
    pub game_id: Option<String>,
    /// 1-based tile index into `sprites.png` (same indexing as
    /// `gfx.spr`). `None` means "use the embedded nekomata default
    /// icon".
    pub icon: Option<u32>,
    /// Game render dimensions, defaulting to 320x180. Set via
    /// `_config().game_width` / `game_height`. The internal RT is
    /// sized to this; the window upscales to fit, preserving aspect
    /// ratio. Supported from about 320x180 up to 3840x2160, in either
    /// orientation. The engine's own interface grows with it above 640
    /// pixels a side ([`crate::ui_scale`]).
    pub resolution: Resolution,
    /// Side length, in pixels, of one cell in `sprites.png`. Defaults
    /// to 16. Set via `_config().sprite_size`. Drives `gfx.spr`
    /// indexing, the tile-picker tool's grid, and the window-icon
    /// slicer. The bundled `sprites.png` must use a multiple of this
    /// value on both axes; mismatches fall back to the default icon
    /// for the window-icon path.
    pub sprite_size: i32,
    /// When `true` (default) the engine intercepts Esc / P / Enter /
    /// gamepad Start to open its built-in pause menu. When `false` via
    /// `_config().pause_menu = false`, those keys flow through to user
    /// code so games can roll their own menu with the existing
    /// `neko.menu_item`, `neko.toggle_fullscreen`, `neko.quit`, and
    /// `input.key_*` APIs. Disabling also silences the Test / Configure
    /// Keys / Configure Gamepad screens, since they're sub-views of the
    /// same overlay.
    pub pause_menu: bool,
    /// Launch fullscreen on a player's first run. Only the default: once
    /// saved settings exist, the player's choice wins. Set via
    /// `_config().initial_fullscreen`.
    pub initial_fullscreen: bool,
    /// When `true` (default) the session stops calling `_update` while
    /// the game window is unfocused, and resumes when focus returns.
    /// `_draw` keeps running (the last frame stays on screen) and audio
    /// keeps playing. Set via `_config().pause_on_focus_lost = false` for
    /// games that should keep running in the background, e.g. idle games.
    pub pause_on_focus_lost: bool,
    /// **Network access**: whether the game may open **connections** with
    /// `net.connect`. Off by default. Set via `_config().network = true`.
    pub network: bool,
    /// Actions the **touch overlay** shows buttons for, as a bitmask in
    /// the same layout as the input snapshot's action bits (bit `i` =
    /// action `i + 1`). Set via `_config().touch_buttons = { input.LEFT,
    /// … }`. Zero (the default) means no overlay.
    pub touch_buttons: u32,
    /// The **touch sticks** on the **touch overlay**: the left one moves
    /// (`input.stick(1)` and the direction actions), the right one aims
    /// (`input.stick(2)`). None by default. Set via `_config().touch_stick
    /// = "left"`, `"right"` (or `true`) or `"both"`. A game with a stick
    /// and no `touch_buttons` still gets the overlay (and its pause button).
    pub touch_stick: TouchSticks,
    /// The keys and gamepad buttons players start with, under their own
    /// remaps and over the engine's. Set via `_config().default_keys` and
    /// `default_pad` ([`crate::default_bindings`]).
    pub default_bindings: DefaultBindings,
    /// The actions the pause menu's input screens show, and their names
    /// there. Set via `_config().action_names`.
    pub shown_actions: ShownActions,
    /// The **frame cap**: the most frames per second the session runs.
    /// Defaults to [`DEFAULT_MAX_FPS`]. Set via `_config().max_fps`, a
    /// positive whole number; there is no uncapped value. Desktop and
    /// Android apply it through raylib's target FPS; web skips
    /// `requestAnimationFrame` callbacks (`crate::frame_pacer`).
    pub max_fps: u32,
    /// Android `versionCode`: the integer Android compares to decide an
    /// install is an update. Defaults to 1. Set via
    /// `_config().android_version_code`.
    pub android_version_code: u32,
    /// Android `versionName`: the version players see. Defaults to
    /// `"1.0"`. Set via `_config().android_version_name`.
    pub android_version_name: String,
    /// Which way the screen faces on Android. Defaults to landscape. Set
    /// via `_config().orientation`.
    pub orientation: Orientation,
    /// What was wrong with the three Android fields above, one message
    /// each, naming the field and what it allows. The game runs with the
    /// defaults (the messages are logged); an Android export refuses to
    /// ship them.
    pub android_field_errors: Vec<String>,
    /// The **Lua VM** the game declares, from `_config().lua_vm`.
    /// Defaults to `lua55`. An unknown value is reported and keeps the
    /// default. See ADR 0012.
    pub lua_vm: LuaVm,
    /// The files and folders `nekomata export` leaves out of the
    /// **bundle**, as paths from the project's folder with `/` separators
    /// and no trailing one. Empty by default. Set via
    /// `_config().export_exclude`. Desktop-only, as export is.
    #[cfg(desktop)]
    pub export_exclude: Vec<String>,
}

/// The screen orientation a game runs in on a phone, from
/// `_config().orientation`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Orientation {
    /// Either landscape direction, following the sensor. The default.
    #[default]
    Landscape,
    /// Upright portrait.
    Portrait,
    /// Whichever way the device is held.
    Sensor,
}

impl Orientation {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "landscape" => Some(Self::Landscape),
            "portrait" => Some(Self::Portrait),
            "sensor" => Some(Self::Sensor),
            _ => None,
        }
    }
}

/// The **frame cap** when `_config().max_fps` isn't set.
pub const DEFAULT_MAX_FPS: u32 = 60;

/// The largest `versionCode` Google Play accepts.
pub const MAX_ANDROID_VERSION_CODE: u32 = 2_100_000_000;

impl Default for Config {
    fn default() -> Self {
        Self {
            name: None,
            pixel_perfect: false,
            game_id: None,
            icon: None,
            resolution: Resolution::DEFAULT,
            sprite_size: DEFAULT_SPRITE_SIZE,
            pause_menu: true,
            initial_fullscreen: false,
            pause_on_focus_lost: true,
            network: false,
            touch_buttons: 0,
            touch_stick: TouchSticks::default(),
            default_bindings: DefaultBindings::default(),
            shown_actions: ShownActions::default(),
            max_fps: DEFAULT_MAX_FPS,
            android_version_code: 1,
            android_version_name: "1.0".into(),
            orientation: Orientation::Landscape,
            android_field_errors: Vec::new(),
            lua_vm: LuaVm::Lua55,
            #[cfg(desktop)]
            export_exclude: Vec::new(),
        }
    }
}

impl Config {
    /// Reads `_config()` out of an already-running Lua VM. Missing
    /// `_config()` returns defaults; a `_config()` that raises or
    /// returns a non-table fills `error_sink` (when `Some`) and
    /// also returns defaults. Per-field misses silently keep the
    /// default for that field, matching the runtime overlay's
    /// "broken config doesn't tear the session down" stance.
    pub fn read_from_lua(lua: &Lua, mut error_sink: Option<&mut Option<String>>) -> Self {
        match Self::try_read_from_lua(lua, error_sink.as_deref_mut()) {
            Ok(config) => config,
            Err(e) => {
                let msg = format!("_config: {}", e);
                crate::msg::err!("{}", msg);
                if let Some(sink) = error_sink {
                    *sink = Some(msg);
                }
                Self::default()
            }
        }
    }

    /// [`Self::read_from_lua`], but a `_config()` that raises or returns
    /// a non-table is the `Err` rather than defaults.
    fn try_read_from_lua(
        lua: &Lua,
        mut error_sink: Option<&mut Option<String>>,
    ) -> LuaResult<Self> {
        let mut config = Self::default();
        let Ok(config_fn) = lua.globals().get::<LuaFunction>("_config") else {
            return Ok(config);
        };
        let tbl = config_fn.call::<LuaTable>(())?;
        // Use `Option<T>` so missing fields stay None (and the
        // Default value sticks). Reading a bool field directly
        // would coerce a missing/nil value to `false`, silently
        // overriding the default.
        if let Ok(Some(t)) = tbl.get::<Option<String>>("name") {
            config.name = Some(t);
        }
        if let Ok(Some(t)) = tbl.get::<Option<bool>>("pixel_perfect") {
            config.pixel_perfect = t;
        }
        if let Ok(Some(t)) = tbl.get::<Option<String>>("game_id") {
            config.game_id = Some(t);
        }
        if let Ok(Some(n)) = tbl.get::<Option<u32>>("icon") {
            config.icon = Some(n);
        }
        if let Ok(Some(w)) = tbl.get::<Option<f32>>("game_width")
            && w >= 1.0
        {
            config.resolution.w = w;
        }
        if let Ok(Some(h)) = tbl.get::<Option<f32>>("game_height")
            && h >= 1.0
        {
            config.resolution.h = h;
        }
        if let Ok(Some(s)) = tbl.get::<Option<i32>>("sprite_size")
            && s >= 1
        {
            config.sprite_size = s;
        }
        if let Ok(Some(b)) = tbl.get::<Option<bool>>("pause_menu") {
            config.pause_menu = b;
        }
        if let Some(b) = strict_bool(&tbl, "initial_fullscreen", error_sink.as_deref_mut()) {
            config.initial_fullscreen = b;
        }
        if let Some(b) = strict_bool(&tbl, "pause_on_focus_lost", error_sink.as_deref_mut()) {
            config.pause_on_focus_lost = b;
        }
        if let Some(b) = strict_bool(&tbl, "network", error_sink.as_deref_mut()) {
            config.network = b;
        }
        config.touch_buttons = touch_buttons(&tbl, error_sink.as_deref_mut());
        config.touch_stick = touch_sticks(&tbl, error_sink.as_deref_mut());
        let mut report = |msg: String| {
            crate::msg::err!("{}", msg);
            if let Some(sink) = error_sink.as_deref_mut() {
                *sink = Some(msg);
            }
        };
        config.default_bindings = crate::default_bindings::read(&tbl, &mut report);
        config.shown_actions = ShownActions::read(&tbl, &mut report);
        if let Some(fps) = max_fps(&tbl, error_sink.as_deref_mut()) {
            config.max_fps = fps;
        }
        read_android_fields(&tbl, &mut config, error_sink.as_deref_mut());
        #[cfg(desktop)]
        {
            config.export_exclude = export_exclude(&tbl, error_sink.as_deref_mut());
        }
        if let Some(vm) = lua_vm(&tbl, error_sink) {
            config.lua_vm = vm;
        }
        Ok(config)
    }

    /// Reads the project's config off-thread of any running session,
    /// for export-time consumers (`game_id::resolve_for_export`,
    /// `icon::resolve_icns_for_export`, the export gate, template choice
    /// and [`crate::left_out::LeftOut`]). Runs `main.lua` in a quiet
    /// throwaway VM ([`throwaway_vm`]) and pulls the `_config()` table. Any failure
    /// (script load error, `_config()` raising, etc.) returns defaults so
    /// the export keeps moving rather than aborting over a broken project
    /// file; `lua_vm` then reads `lua55`, as [`declared_lua_vm`] decides.
    #[cfg(desktop)]
    pub fn read_for_export(script_path: &std::path::Path) -> Self {
        Self::read_for_export_inner(script_path).1
    }

    /// [`Self::read_for_export`] for `nekomata export` itself, which picks
    /// the template and runs the export gate from `lua_vm`: a failed read
    /// of a game that names `lua_vm` is the `Err`, since its Lua VM can't
    /// be known (ADR 0008 allows no other source to guess it from).
    #[cfg(desktop)]
    pub fn read_for_export_declaring(script_path: &std::path::Path) -> crate::Result<Self> {
        match Self::read_for_export_inner(script_path) {
            (Some(e), _) => Err(crate::Error::Cli(format!(
                "can't read _config().lua_vm, so the Lua VM to export for is unknown: {e}"
            ))),
            (None, config) => Ok(config),
        }
    }

    /// The config to export with, plus the read error when the read
    /// failed for a game that names `lua_vm`.
    #[cfg(desktop)]
    fn read_for_export_inner(script_path: &std::path::Path) -> (Option<LuaError>, Self) {
        use crate::vfs::{FsBacked, VirtualFs};
        use std::rc::Rc;

        let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(script_path));
        match read_in_throwaway_vm(&vfs) {
            Ok(config) => (None, config),
            Err(e) => {
                crate::msg::err!("_config: {e}");
                (names_lua_vm(vfs.as_ref()).then_some(e), Self::default())
            }
        }
    }
}

/// The **Lua VM** the project in `vfs` declares: the one place that
/// decides it (ADR 0012), for the `nekomata-jit` hand-off and the
/// session's environment; [`Config::read_for_export`] reads the same
/// `_config().lua_vm` for the export gate and template choice. Read
/// before the session creates its VM, so the environment matches it from
/// the script's first line ([`crate::portable_stdlib`]).
///
/// `_config()` is the only source (ADR 0008): `main.lua` runs in a quiet
/// throwaway VM ([`throwaway_vm`]) and `_config().lua_vm` decides. When
/// that read fails (the game doesn't compile on this VM, or `_config()`
/// raises), the game is `lua55` and the session shows the real error.
///
/// Running `main.lua` an extra time is skipped when no `.lua` file of the
/// game names `lua_vm` in code ([`crate::preprocess::names_in_code`]), so
/// a `lua55` game's `main.lua` runs once at startup, as it always has.
pub fn declared_lua_vm(vfs: &std::rc::Rc<dyn crate::vfs::VirtualFs>) -> LuaVm {
    declared_lua_vm_with(vfs, &()).unwrap_or_default()
}

/// [`declared_lua_vm`], with `watch` told of the throwaway VM and of each
/// phase that runs the game's code: a `nekomata check` of a game that hangs
/// mustn't hang here. A failed read is the `Err`.
pub(crate) fn declared_lua_vm_with(
    vfs: &std::rc::Rc<dyn crate::vfs::VirtualFs>,
    watch: &impl PhaseWatch,
) -> Result<LuaVm, LuaError> {
    if !names_lua_vm(vfs.as_ref()) {
        return Ok(LuaVm::Lua55);
    }
    let lua = throwaway_vm(vfs, watch)?;
    watch.enter("_config");
    Ok(Config::try_read_from_lua(&lua, None)?.lua_vm)
}

/// Whether any `.lua` file of the game names `lua_vm` in code.
fn names_lua_vm(vfs: &dyn crate::vfs::VirtualFs) -> bool {
    vfs.lua_files()
        .iter()
        .any(|file| crate::preprocess::names_in_code(&file.bytes, "lua_vm"))
}

/// Runs the project's `main.lua` in a [`throwaway_vm`] and reads its
/// `_config()`. Loading the script or calling `_config()` failing is the
/// `Err`.
fn read_in_throwaway_vm(vfs: &std::rc::Rc<dyn crate::vfs::VirtualFs>) -> LuaResult<Config> {
    Config::try_read_from_lua(&throwaway_vm(vfs, &())?, None)
}

/// A VM that has run the project's `main.lua`, for reading `_config()`
/// outside a session (ADR 0008). It is opened like the session's
/// (`unsafe_new`, so file-scope `debug.*` works) with the `luajit`
/// environment, so a `luajit` game that uses `bit` at file scope loads on
/// `lua55` too. `print` goes nowhere: the session's own load prints.
/// `watch` is told of it and of the load.
fn throwaway_vm(
    vfs: &std::rc::Rc<dyn crate::vfs::VirtualFs>,
    watch: &impl PhaseWatch,
) -> LuaResult<Lua> {
    use crate::api::{register_data_api, setup_api};
    use crate::assets::{install_require, load_script};

    let lua = unsafe { Lua::unsafe_new() };
    watch.prepare(&lua)?;
    setup_api(&lua, false, LuaVm::Luajit)?;
    let quiet = lua.create_function(|_, _: LuaMultiValue| Ok(()))?;
    lua.globals().set("print", quiet)?;
    install_require(&lua, vfs.clone())?;
    register_data_api(&lua, vfs.clone())?;
    watch.enter("initial load");
    load_script(&lua, vfs.as_ref())?;
    Ok(lua)
}

/// Reads `_config().touch_stick`: `"left"`, `"right"` or `"both"`, with
/// `true` for the right one, which was once the only one. Anything else
/// is reported, and adds no stick.
fn touch_sticks(tbl: &LuaTable, error_sink: Option<&mut Option<String>>) -> TouchSticks {
    let value = tbl.get::<LuaValue>("touch_stick").unwrap_or(LuaValue::Nil);
    let name = match &value {
        LuaValue::Nil | LuaValue::Boolean(false) => return TouchSticks::default(),
        LuaValue::Boolean(true) => "right".to_string(),
        LuaValue::String(s) => s.to_string_lossy(),
        other => other.type_name().to_string(),
    };
    let (left, right) = match name.as_str() {
        "left" => (true, false),
        "right" => (false, true),
        "both" => (true, true),
        _ => {
            let msg = format!(
                "_config: touch_stick must be \"left\", \"right\", \"both\", true or false, got {name}"
            );
            crate::msg::err!("{}", msg);
            if let Some(sink) = error_sink {
                *sink = Some(msg);
            }
            (false, false)
        }
    };
    TouchSticks { left, right }
}

/// Reads `_config().touch_buttons`, a list of action constants, into
/// an action bitmask. An entry that isn't one of the input actions is
/// reported through `error_sink` and skipped; duplicates are ignored. A
/// missing field reads as no buttons; a field that isn't a list is
/// reported and also reads as no buttons.
fn touch_buttons(tbl: &LuaTable, mut error_sink: Option<&mut Option<String>>) -> u32 {
    let mut report = |msg: String| {
        crate::msg::err!("{}", msg);
        if let Some(sink) = error_sink.as_deref_mut() {
            *sink = Some(msg);
        }
    };
    let list = match tbl.get::<LuaValue>("touch_buttons") {
        Ok(LuaValue::Table(list)) => list,
        Ok(LuaValue::Nil) | Err(_) => return 0,
        Ok(other) => {
            report(format!(
                "_config: touch_buttons must be a list of input actions, got {}",
                other.type_name()
            ));
            return 0;
        }
    };
    let action_count = crate::input::ACTION_COUNT as i64;
    let mut buttons = 0;
    for (i, entry) in list.sequence_values::<LuaValue>().enumerate() {
        let action = match entry {
            Ok(LuaValue::Integer(n)) => Some(n),
            Ok(LuaValue::Number(n)) if n.fract() == 0.0 => Some(n as i64),
            _ => None,
        }
        .filter(|n| (1..=action_count).contains(n));
        match action {
            Some(n) => buttons |= crate::input::action_bit(n as u32),
            None => report(format!(
                "_config: touch_buttons[{}] is not an input action (input.LEFT … input.SELECT), skipped",
                i + 1
            )),
        }
    }
    buttons
}

/// Reads `_config().export_exclude`, a list of paths from the project's
/// folder; a trailing `/` is dropped. An entry that can't be such a path
/// is reported through `error_sink` and skipped. A missing field reads as
/// an empty list; a field that isn't a list is reported and also reads as
/// one. Whether an entry names the main script is for
/// [`crate::left_out::LeftOut`], which knows the script.
#[cfg(desktop)]
fn export_exclude(tbl: &LuaTable, mut error_sink: Option<&mut Option<String>>) -> Vec<String> {
    let mut report = |msg: String| {
        crate::msg::err!("{}", msg);
        if let Some(sink) = error_sink.as_deref_mut() {
            *sink = Some(msg);
        }
    };
    let list = match tbl.get::<LuaValue>("export_exclude") {
        Ok(LuaValue::Table(list)) => list,
        Ok(LuaValue::Nil) | Err(_) => return Vec::new(),
        Ok(other) => {
            report(format!(
                "_config: export_exclude must be a list of paths, got {}",
                other.type_name()
            ));
            return Vec::new();
        }
    };
    let mut paths = Vec::new();
    for (i, entry) in list.sequence_values::<LuaValue>().enumerate() {
        let entry = entry.unwrap_or(LuaValue::Nil);
        let path = match &entry {
            LuaValue::String(s) => s.to_str().ok().and_then(|s| project_path(&s)),
            _ => None,
        };
        match path {
            Some(path) => paths.push(path),
            None => report(format!(
                "_config: export_exclude[{}] must be a path from the project's folder, \
                 like \"tests\" or \"sfx/draft.wav\", got {}, skipped",
                i + 1,
                describe(&entry)
            )),
        }
    }
    paths
}

/// `text` without its trailing `/`, or `None` when it is empty, absolute
/// (on any platform) or has `..` in it.
#[cfg(desktop)]
fn project_path(text: &str) -> Option<String> {
    let absolute = text.starts_with(['/', '\\']) || text.as_bytes().get(1) == Some(&b':');
    let escapes = text.split(['/', '\\']).any(|part| part == "..");
    let path = text.trim_end_matches('/');
    (!path.is_empty() && !absolute && !escapes).then(|| path.to_string())
}

/// Reads `_config().max_fps`, the **frame cap**. `None` (keep the
/// default) when the field is missing; a value that isn't a positive
/// whole number is logged, recorded in `error_sink`, and also reads as
/// `None`. Capped at `i32::MAX` so it always fits raylib's target FPS.
fn max_fps(tbl: &LuaTable, error_sink: Option<&mut Option<String>>) -> Option<u32> {
    let value = tbl.get::<LuaValue>("max_fps").unwrap_or(LuaValue::Nil);
    if value.is_nil() {
        return None;
    }
    let n = match value {
        LuaValue::Integer(n) => Some(n),
        LuaValue::Number(n) if n.fract() == 0.0 => Some(n as i64),
        _ => None,
    };
    match n {
        Some(n) if (1..=i64::from(i32::MAX)).contains(&n) => Some(n as u32),
        _ => {
            let msg = format!(
                "_config: max_fps must be a positive whole number, got {}",
                describe(&value)
            );
            crate::msg::err!("{}", msg);
            if let Some(sink) = error_sink {
                *sink = Some(msg);
            }
            None
        }
    }
}

/// Reads `_config().lua_vm`. `None` (keep the default) when the field is
/// missing; a value that names no **Lua VM** is logged, recorded in
/// `error_sink`, and also reads as `None`.
fn lua_vm(tbl: &LuaTable, error_sink: Option<&mut Option<String>>) -> Option<LuaVm> {
    let value = tbl.get::<LuaValue>("lua_vm").unwrap_or(LuaValue::Nil);
    if value.is_nil() {
        return None;
    }
    let vm = match &value {
        LuaValue::String(s) => LuaVm::from_name(&s.to_string_lossy()),
        _ => None,
    };
    if vm.is_none() {
        let msg = format!(
            "_config: lua_vm must be \"lua55\" or \"luajit\", got {}",
            describe(&value)
        );
        crate::msg::err!("{}", msg);
        if let Some(sink) = error_sink {
            *sink = Some(msg);
        }
    }
    vm
}

/// Reads the Android app identity and display fields into `config`. A
/// field of the wrong type or out of range is logged, recorded in
/// `error_sink` and `config.android_field_errors`, and keeps its default.
fn read_android_fields(
    tbl: &LuaTable,
    config: &mut Config,
    mut error_sink: Option<&mut Option<String>>,
) {
    let mut errors = Vec::new();
    let mut report = |msg: String| {
        crate::msg::err!("{}", msg);
        if let Some(sink) = error_sink.as_deref_mut() {
            *sink = Some(msg.clone());
        }
        errors.push(msg);
    };
    let field = |key: &str| tbl.get::<LuaValue>(key).unwrap_or(LuaValue::Nil);

    let code = field("android_version_code");
    if !code.is_nil() {
        let n = match code {
            LuaValue::Integer(n) => Some(n),
            LuaValue::Number(n) if n.fract() == 0.0 => Some(n as i64),
            _ => None,
        };
        match n {
            Some(n) if (1..=i64::from(MAX_ANDROID_VERSION_CODE)).contains(&n) => {
                config.android_version_code = n as u32;
            }
            _ => report(format!(
                "_config: android_version_code must be a whole number from 1 to \
                 {MAX_ANDROID_VERSION_CODE}, got {}",
                describe(&code)
            )),
        }
    }

    let name = field("android_version_name");
    if !name.is_nil() {
        match &name {
            LuaValue::String(s) if !s.to_string_lossy().trim().is_empty() => {
                config.android_version_name = s.to_string_lossy();
            }
            _ => report(format!(
                "_config: android_version_name must be a non-empty string, got {}",
                describe(&name)
            )),
        }
    }

    let orientation = field("orientation");
    if !orientation.is_nil() {
        let parsed = match &orientation {
            LuaValue::String(s) => Orientation::from_name(&s.to_string_lossy()),
            _ => None,
        };
        match parsed {
            Some(o) => config.orientation = o,
            None => report(format!(
                "_config: orientation must be \"landscape\", \"portrait\" or \"sensor\", got {}",
                describe(&orientation)
            )),
        }
    }
    config.android_field_errors = errors;
}

/// A short description of a bad `_config()` value for an error message:
/// numbers and strings by value, anything else by type.
pub(crate) fn describe(value: &LuaValue) -> String {
    match value {
        LuaValue::Integer(n) => n.to_string(),
        LuaValue::Number(n) => n.to_string(),
        LuaValue::String(s) => format!("{:?}", s.to_string_lossy()),
        other => other.type_name().to_owned(),
    }
}

/// Reads `_config().<key>` as a strict boolean. mlua's `bool` conversion
/// takes any value by truthiness, so a string would silently read as
/// `true`; instead a non-boolean is logged and recorded in `error_sink`,
/// and `None` (keep the default) is returned, as for a missing key.
fn strict_bool(tbl: &LuaTable, key: &str, error_sink: Option<&mut Option<String>>) -> Option<bool> {
    match tbl.get::<LuaValue>(key) {
        Ok(LuaValue::Boolean(b)) => Some(b),
        Ok(LuaValue::Nil) | Err(_) => None,
        Ok(other) => {
            let msg = format!(
                "_config: {key} must be a boolean, got {}",
                other.type_name()
            );
            crate::msg::err!("{}", msg);
            if let Some(sink) = error_sink {
                *sink = Some(msg);
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads `_config()` from `src`, returning the config and the last
    /// error it reported.
    fn read(src: &str) -> (Config, Option<String>) {
        let lua = Lua::new();
        lua.load(src).exec().unwrap();
        let mut err = None;
        let config = Config::read_from_lua(&lua, Some(&mut err));
        (config, err)
    }

    #[cfg(desktop)]
    #[test]
    fn read_for_export_reads_a_file_with_a_bom_and_a_hash_first_line() {
        let dir = tempfile::TempDir::new().unwrap();
        let script = dir.path().join("main.lua");
        std::fs::write(
            &script,
            "\u{feff}#!/usr/bin/env lua\nfunction _config() return { max_fps = 30 } end\n",
        )
        .unwrap();
        assert_eq!(Config::read_for_export(&script).max_fps, 30);
    }

    #[test]
    fn lua_vm_defaults_to_lua55() {
        let (config, err) = read("function _config() return {} end");
        assert_eq!(config.lua_vm, LuaVm::Lua55);
        assert_eq!(err, None);
    }

    #[test]
    fn lua_vm_reads_each_value() {
        for (name, want) in [("lua55", LuaVm::Lua55), ("luajit", LuaVm::Luajit)] {
            let (config, err) = read(&format!(
                r#"function _config() return {{ lua_vm = "{name}" }} end"#
            ));
            assert_eq!(config.lua_vm, want, "{name}");
            assert_eq!(err, None, "{name}");
        }
    }

    #[test]
    fn lua_vm_rejects_an_unknown_value_naming_the_allowed_ones() {
        for bad in [r#""LuaJIT""#, r#""lua54""#, "true", "5.5"] {
            let (config, err) = read(&format!(
                "function _config() return {{ lua_vm = {bad} }} end"
            ));
            assert_eq!(config.lua_vm, LuaVm::Lua55, "{bad} keeps the default");
            let msg = err.unwrap_or_else(|| panic!("lua_vm = {bad} reported no error"));
            assert!(msg.contains("lua_vm"), "{msg}");
            assert!(msg.contains(r#""lua55" or "luajit""#), "{msg}");
        }
    }

    /// The `nekomata` -> `nekomata-jit` hand-off and export read `lua_vm`
    /// on `lua55`, so a game that uses `bit` at file scope must still load.
    #[cfg(desktop)]
    #[test]
    fn read_for_export_reads_a_luajit_game_that_uses_bit_at_file_scope() {
        let dir = tempfile::TempDir::new().unwrap();
        let script = dir.path().join("main.lua");
        std::fs::write(
            &script,
            "local MASK = bit.band(0xFF, 0x0F)\n\
             function _config() return { lua_vm = \"luajit\" } end\n",
        )
        .unwrap();
        assert_eq!(Config::read_for_export(&script).lua_vm, LuaVm::Luajit);
    }

    #[cfg(desktop)]
    #[test]
    fn read_for_export_reads_lua_vm() {
        let dir = tempfile::TempDir::new().unwrap();
        let script = dir.path().join("main.lua");
        std::fs::write(
            &script,
            "function _config() return { lua_vm = \"luajit\" } end\n",
        )
        .unwrap();
        assert_eq!(Config::read_for_export(&script).lua_vm, LuaVm::Luajit);
    }

    #[cfg(desktop)]
    #[test]
    fn export_exclude_lists_paths_and_defaults_to_none() {
        let (config, err) = read("function _config() return {} end");
        assert!(config.export_exclude.is_empty());
        assert_eq!(err, None);
        let (config, err) = read(
            r#"function _config()
                 return { export_exclude = { "tests", "tools/", "sfx/a..b.wav" } }
               end"#,
        );
        assert_eq!(config.export_exclude, ["tests", "tools", "sfx/a..b.wav"]);
        assert_eq!(err, None);
    }

    #[cfg(desktop)]
    #[test]
    fn export_exclude_reports_a_bad_entry_and_keeps_the_rest() {
        for bad in [
            "1",
            "true",
            r#""""#,
            r#""/tests""#,
            r#""C:/tests""#,
            r#""\\\\server\\tests""#,
            r#""../tests""#,
            r#""tests/../main.lua""#,
            r#""tests\\..\\main.lua""#,
        ] {
            let (config, err) = read(&format!(
                r#"function _config() return {{ export_exclude = {{ "a", {bad}, "b" }} }} end"#
            ));
            assert_eq!(config.export_exclude, ["a", "b"], "entry {bad}");
            let msg = err.unwrap_or_else(|| panic!("entry {bad} should be reported"));
            assert!(msg.contains("export_exclude[2]"), "{msg}");
        }
    }

    #[cfg(desktop)]
    #[test]
    fn export_exclude_that_is_not_a_list_is_reported() {
        let (config, err) = read(r#"function _config() return { export_exclude = "tests" } end"#);
        assert!(config.export_exclude.is_empty());
        let msg = err.expect("should be reported");
        assert!(msg.contains("export_exclude must be a list"), "{msg}");
    }

    fn bundle_vfs(main: &str) -> std::rc::Rc<dyn crate::vfs::VirtualFs> {
        let mut bundle = crate::bundle::Bundle::new();
        bundle.insert("main.lua", main.as_bytes().to_vec());
        std::rc::Rc::new(crate::vfs::BundleBacked::new(bundle))
    }

    /// A `main.lua` that appends one `x` to `log` each time it runs.
    fn logs_each_run(log: &std::path::Path, rest: &str) -> String {
        format!(
            "local f = io.open({:?}, \"a\") f:write(\"x\") f:close()\n{rest}",
            log.display().to_string()
        )
    }

    /// A `lua55` game that never names `lua_vm` isn't run to find out.
    #[test]
    fn a_game_that_never_names_lua_vm_is_lua55_without_running() {
        let dir = tempfile::TempDir::new().unwrap();
        let log = dir.path().join("runs");
        let vfs = bundle_vfs(&logs_each_run(&log, "function _config() return {} end"));
        assert_eq!(declared_lua_vm(&vfs), LuaVm::Lua55);
        assert!(!log.exists(), "main.lua ran");
    }

    #[test]
    fn declared_lua_vm_reads_config() {
        let vfs = bundle_vfs("function _config() return { lua_vm = \"luajit\" } end");
        assert_eq!(declared_lua_vm(&vfs), LuaVm::Luajit);
        let vfs = bundle_vfs("function _config() return { lua_vm = \"lua55\" } end");
        assert_eq!(declared_lua_vm(&vfs), LuaVm::Lua55);
    }

    fn bundle_vfs_with(files: &[(&str, &str)]) -> std::rc::Rc<dyn crate::vfs::VirtualFs> {
        let mut bundle = crate::bundle::Bundle::new();
        for (name, src) in files {
            bundle.insert(*name, src.as_bytes().to_vec());
        }
        std::rc::Rc::new(crate::vfs::BundleBacked::new(bundle))
    }

    /// Export can't choose a template or run the gate for a game whose
    /// `lua_vm` it can't read, so it refuses rather than guess `lua55`.
    #[cfg(desktop)]
    #[test]
    fn export_refuses_a_game_naming_lua_vm_whose_config_cant_be_read() {
        let dir = tempfile::TempDir::new().unwrap();
        let script = dir.path().join("main.lua");
        std::fs::write(
            &script,
            "local = 1\nfunction _config() return { lua_vm = 'luajit' } end\n",
        )
        .unwrap();
        let err = Config::read_for_export_declaring(&script)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("lua_vm") && err.contains("main.lua:1:"),
            "{err}"
        );
    }

    /// A game that never names `lua_vm` exports on defaults, as before.
    #[cfg(desktop)]
    #[test]
    fn export_reads_defaults_for_a_broken_game_that_never_names_lua_vm() {
        let dir = tempfile::TempDir::new().unwrap();
        let script = dir.path().join("main.lua");
        std::fs::write(&script, "local = 1\nfunction _config() return {} end\n").unwrap();
        let config = Config::read_for_export_declaring(&script).unwrap();
        assert_eq!(config.lua_vm, LuaVm::Lua55);
    }

    /// `_config()` is the only source of `lua_vm` (ADR 0008): when it
    /// can't be read, the game is `lua55` and the session shows the real
    /// error, rather than a text match on the source deciding.
    #[test]
    fn a_config_that_cant_be_read_declares_lua55() {
        for main in [
            "local = 1\nfunction _config() return { lua_vm = 'luajit' } end\n",
            "function _config()\n  error('boom')\n  return { lua_vm = \"luajit\" }\nend\n",
        ] {
            assert_eq!(declared_lua_vm(&bundle_vfs(main)), LuaVm::Lua55, "{main}");
        }
    }

    /// LuaJIT-only syntax doesn't compile on Lua 5.5, so there the read
    /// fails and the game is `lua55`, with Lua's own error at the line.
    #[cfg(not(luajit))]
    #[test]
    fn a_luajit_game_that_doesnt_compile_on_lua55_declares_lua55() {
        for code in [
            "local big = 1LL",
            "local mask = 0b101",
            "for i = 1, 3 do i = 2 end",
        ] {
            let vfs = bundle_vfs(&format!(
                "{code}\nfunction _config()\n  return {{ lua_vm = 'luajit' }}\nend\n"
            ));
            assert_eq!(declared_lua_vm(&vfs), LuaVm::Lua55, "{code}");
        }
    }

    /// A `_config()` built in a `require`d module still declares.
    #[test]
    fn a_lua_vm_named_only_in_a_required_module_is_read() {
        let vfs = bundle_vfs_with(&[
            (
                "main.lua",
                "function _config() return require('conf') end\n",
            ),
            ("conf.lua", "return { lua_vm = \"luajit\" }\n"),
        ]);
        assert_eq!(declared_lua_vm(&vfs), LuaVm::Luajit);
    }

    #[test]
    fn a_lua_vm_string_key_is_read() {
        let vfs = bundle_vfs("function _config() return { [\"lua_vm\"] = 'luajit' } end\n");
        assert_eq!(declared_lua_vm(&vfs), LuaVm::Luajit);
    }

    /// `lua_vm` in a comment or inside a longer string isn't code, so
    /// the game isn't run to find out.
    #[test]
    fn lua_vm_in_comments_and_strings_is_lua55_without_running() {
        let dir = tempfile::TempDir::new().unwrap();
        let log = dir.path().join("runs");
        let rest = "-- lua_vm = 'luajit'\n\
                    --[[\n  lua_vm = 'luajit'\n]]\n\
                    --[==[ lua_vm ]==]\n\
                    local s = \"set lua_vm in _config\" .. [[lua_vm]]\n\
                    function _config() return {} end\n";
        let vfs = bundle_vfs_with(&[
            ("main.lua", &logs_each_run(&log, rest)),
            ("notes.lua", "--[[ lua_vm = 'luajit' ]]\nreturn {}\n"),
        ]);
        assert_eq!(declared_lua_vm(&vfs), LuaVm::Lua55);
        assert!(!log.exists(), "main.lua ran");
    }

    /// `just example luajit` loads on whichever VM this build links and
    /// declares `luajit`, so `nekomata` hands it off.
    #[cfg(desktop)]
    #[test]
    fn the_luajit_example_declares_luajit() {
        let script =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/luajit/main.lua");
        assert_eq!(Config::read_for_export(&script).lua_vm, LuaVm::Luajit);
    }

    #[test]
    fn max_fps_defaults_to_60() {
        let (config, err) = read("function _config() return {} end");
        assert_eq!(config.max_fps, 60);
        assert_eq!(err, None);
    }

    #[test]
    fn max_fps_reads_a_positive_whole_number() {
        for (src, want) in [("30", 30), ("120", 120), ("1", 1), ("60.0", 60)] {
            let (config, err) = read(&format!(
                "function _config() return {{ max_fps = {src} }} end"
            ));
            assert_eq!(config.max_fps, want, "{src}");
            assert_eq!(err, None, "{src}");
        }
    }

    /// Every integer `_config()` field reads a whole-number float (what
    /// every number is under LuaJIT) exactly as it reads the integer.
    #[test]
    fn integer_fields_accept_whole_number_floats() {
        let fields = |n: &str, m: &str| {
            format!(
                "function _config() return {{ icon = {n}, sprite_size = {m}, max_fps = {n}, \
                 android_version_code = {n}, touch_buttons = {{ {m}, {n} }} }} end"
            )
        };
        let (ints, err) = read(&fields("3", "8"));
        assert_eq!(err, None);
        let (floats, err) = read(&fields("3.0", "8.0"));
        assert_eq!(err, None);
        for (name, int, float) in [
            ("icon", ints.icon, floats.icon),
            (
                "sprite_size",
                Some(ints.sprite_size as u32),
                Some(floats.sprite_size as u32),
            ),
            ("max_fps", Some(ints.max_fps), Some(floats.max_fps)),
            (
                "android_version_code",
                Some(ints.android_version_code),
                Some(floats.android_version_code),
            ),
            (
                "touch_buttons",
                Some(ints.touch_buttons),
                Some(floats.touch_buttons),
            ),
        ] {
            assert_eq!(int, float, "{name}");
        }
        assert_eq!(floats.icon, Some(3));
        assert_eq!(floats.sprite_size, 8);
        assert_eq!(floats.max_fps, 3);
        assert_eq!(floats.android_version_code, 3);
        assert_eq!(
            floats.touch_buttons,
            crate::input::action_bit(3) | crate::input::action_bit(8)
        );
    }

    #[test]
    fn touch_stick_names_the_sticks_and_true_is_the_right_one() {
        for (value, left, right) in [
            ("nil", false, false),
            ("false", false, false),
            ("true", false, true),
            ("'right'", false, true),
            ("'left'", true, false),
            ("'both'", true, true),
        ] {
            let (config, err) = read(&format!(
                "function _config() return {{ touch_stick = {value} }} end"
            ));
            assert_eq!(config.touch_stick, TouchSticks { left, right }, "{value}");
            assert_eq!(err, None, "{value}");
        }
    }

    #[test]
    fn a_touch_stick_that_names_no_stick_is_reported_and_adds_none() {
        for value in ["'middle'", "1", "{}"] {
            let (config, err) = read(&format!(
                "function _config() return {{ touch_stick = {value} }} end"
            ));
            assert_eq!(config.touch_stick, TouchSticks::default(), "{value}");
            let msg = err.expect("should be reported");
            assert!(
                msg.contains("touch_stick") && msg.contains("\"both\""),
                "{msg}"
            );
        }
    }

    #[test]
    fn touch_buttons_reject_a_fractional_entry() {
        let (config, err) = read("function _config() return { touch_buttons = { 1.5, 2.0 } } end");
        assert_eq!(config.touch_buttons, crate::input::action_bit(2));
        let msg = err.expect("1.5 should be reported");
        assert!(msg.contains("touch_buttons[1]"), "{msg}");
    }

    #[test]
    fn max_fps_must_be_a_positive_whole_number() {
        for bad in ["0", "-30", "1.5", r#""60""#, "true"] {
            let (config, err) = read(&format!(
                "function _config() return {{ max_fps = {bad} }} end"
            ));
            assert_eq!(config.max_fps, 60, "{bad} keeps the default");
            let msg = err.unwrap_or_else(|| panic!("max_fps = {bad} reported no error"));
            assert!(msg.contains("max_fps"), "{msg}");
            assert!(msg.contains("positive whole number"), "{msg}");
        }
    }

    #[test]
    fn android_version_defaults_to_1_and_1_0() {
        let (config, err) = read("function _config() return {} end");
        assert_eq!(config.android_version_code, 1);
        assert_eq!(config.android_version_name, "1.0");
        assert_eq!(err, None);
    }

    #[test]
    fn android_version_reads_code_and_name() {
        let (config, err) = read(
            r#"function _config() return { android_version_code = 42, android_version_name = "2.1.0" } end"#,
        );
        assert_eq!(config.android_version_code, 42);
        assert_eq!(config.android_version_name, "2.1.0");
        assert_eq!(err, None);
    }

    /// The error a bad `_config()` entry `field = value` reports, after
    /// checking the field keeps its default.
    fn error_for(field_and_value: &str) -> String {
        let (config, err) = read(&format!(
            "function _config() return {{ {field_and_value} }} end"
        ));
        let defaults = Config::default();
        assert_eq!(config.android_version_code, defaults.android_version_code);
        assert_eq!(config.android_version_name, defaults.android_version_name);
        assert_eq!(config.orientation, defaults.orientation);
        err.unwrap_or_else(|| panic!("{field_and_value} reported no error"))
    }

    #[test]
    fn android_version_code_must_be_a_whole_number_in_range() {
        for bad in ["0", "-3", "1.5", "2100000001", r#""7""#] {
            let msg = error_for(&format!("android_version_code = {bad}"));
            assert!(msg.contains("android_version_code"), "{msg}");
            assert!(msg.contains("2100000000"), "{msg}");
        }
        let (config, err) =
            read("function _config() return { android_version_code = 2100000000 } end");
        assert_eq!(config.android_version_code, 2_100_000_000);
        assert_eq!(err, None);
    }

    #[test]
    fn android_version_name_must_be_a_non_empty_string() {
        for bad in ["3", r#""""#, r#""   ""#, "{}"] {
            let msg = error_for(&format!("android_version_name = {bad}"));
            assert!(msg.contains("android_version_name"), "{msg}");
            assert!(msg.contains("non-empty string"), "{msg}");
        }
    }

    #[test]
    fn orientation_defaults_to_landscape() {
        let (config, _) = read("function _config() return {} end");
        assert_eq!(config.orientation, Orientation::Landscape);
    }

    #[test]
    fn orientation_reads_each_value() {
        for (name, want) in [
            ("landscape", Orientation::Landscape),
            ("portrait", Orientation::Portrait),
            ("sensor", Orientation::Sensor),
        ] {
            let (config, err) = read(&format!(
                r#"function _config() return {{ orientation = "{name}" }} end"#
            ));
            assert_eq!(config.orientation, want, "{name}");
            assert_eq!(err, None);
        }
    }

    #[test]
    fn bad_android_fields_are_kept_for_export_to_refuse() {
        let (config, _) = read(
            r#"function _config() return { orientation = "sideways", android_version_code = 0 } end"#,
        );
        assert_eq!(config.android_field_errors.len(), 2);
        assert!(
            config.android_field_errors[0].contains("android_version_code"),
            "{:?}",
            config.android_field_errors
        );
        assert!(
            config.android_field_errors[1].contains("orientation"),
            "{:?}",
            config.android_field_errors
        );
        let (config, _) = read(r#"function _config() return { orientation = "portrait" } end"#);
        assert!(config.android_field_errors.is_empty());
    }

    #[test]
    fn orientation_rejects_an_unknown_value_naming_the_allowed_ones() {
        for bad in [r#""upside_down""#, r#""Landscape""#, "1"] {
            let msg = error_for(&format!("orientation = {bad}"));
            assert!(msg.contains("orientation"), "{msg}");
            assert!(
                msg.contains(r#""landscape", "portrait" or "sensor""#),
                "{msg}"
            );
        }
    }
}
