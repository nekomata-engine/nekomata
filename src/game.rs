//! The **Game**: a **project** running in a **session**, or under a
//! **check**. It owns the
//! game's Lua state, the **lifecycle callbacks** bound from it, the
//! settings `_config` gave it at start, the engine link its APIs close
//! over, its last script error, and when its files last changed, for
//! **live reload**.
//!
//! Building a game needs no window and no audio device of its own: the
//! caller hands in the engine link (the session opens the window behind
//! it; tests and `nekomata check` use `EngineLink::headless`), so
//! everything here is tested
//! without a window.

use crate::api::engine::{
    InputBridge, register_effect_api, register_fullscreen_api, register_image_api,
    register_input_api, register_music_api, register_nekomata_measure_text, register_quit_api,
    register_save_api, register_song_api, register_sprite_batch_api, register_synth_api,
    register_tri_batch_api,
};
use crate::api::{record_err, register_data_api, register_shader_api, setup_api};
use crate::assets::{
    MusicLibrary, clear_user_modules, compile_changed_lua, install_require, load_script,
    set_chunk_dialect,
};
use crate::config::Config;
use crate::effect::Effects;
use crate::images::ImageIndex;
use crate::lua_vm::LuaVm;
use crate::shader::ShaderManager;
use crate::vfs::VirtualFs;

use mlua::prelude::*;
use sola_raylib::prelude::Font;
use std::rc::Rc;
use std::time::SystemTime;

/// Lua 5.5 GC tuning. Lua's own defaults from `lstate.c:375-377`
/// (`LUAI_GCPAUSE` 250, `LUAI_GCMUL` 200, `LUAI_GCSTEPSIZE` 200 *
/// sizeof(Table) ~= 11 KB on 64-bit). Pulled out as named constants so
/// the verbose-mode startup snapshot can echo them back; passing `0`
/// for any of these in Lua 5.5 collapses the heap-growth threshold
/// and runs the collector on every allocation. See the call site for
/// the full history.
pub(crate) const GC_PAUSE: std::os::raw::c_int = 250;
pub(crate) const GC_STEPMUL: std::os::raw::c_int = 200;
pub(crate) const GC_STEPSIZE: std::os::raw::c_int = 11200;

/// Reads project config from the live session Lua VM. Errors flow
/// into `last_error` for the on-screen overlay; missing fields fall
/// back to defaults. Thin wrapper over `Config::read_from_lua`,
/// kept here so the call site reads naturally.
fn read_config(lua: &Lua, last_error: &mut Option<String>) -> Config {
    Config::read_from_lua(lua, Some(last_error))
}

/// Engine-owned handles the Lua API closures share with the **session**.
/// Built once, from the project's `_config`, by whoever drives
/// [`Game::build`]: the session opens the window and audio device behind
/// them; tests and `nekomata check` use `EngineLink::headless`. They
/// outlive any one game Lua
/// state, so the same link can be handed to a fresh VM.
#[derive(Clone)]
pub(crate) struct EngineLink {
    /// Font behind `neko.measure_text`. `None` keeps the zero-size stub
    /// `setup_api` installs (no window means no font to measure with).
    pub(crate) user_font: Option<&'static Font>,
    pub(crate) input: InputBridge,
    pub(crate) game_id: crate::game_id::GameId,
    pub(crate) music: Rc<std::cell::RefCell<MusicLibrary<'static>>>,
    pub(crate) shader: Rc<std::cell::RefCell<ShaderManager>>,
    pub(crate) effects: Rc<std::cell::RefCell<Effects>>,
    pub(crate) menu_items: crate::menu_items::MenuItemStore,
    /// Rows `neko.debug.set` writes and the **debug overlay** draws.
    pub(crate) debug: crate::debug::DebugStore,
    pub(crate) fullscreen: Rc<std::cell::Cell<bool>>,
    pub(crate) quit_requested: Rc<std::cell::Cell<bool>>,
    /// Image names and sizes behind `gfx.img_size` / `gfx.has_img`.
    /// `Game::build` rescans it from the project; [`Game::rescan_images`]
    /// rescans it when images change.
    pub(crate) images: Rc<std::cell::RefCell<ImageIndex>>,
    /// The project's **spaces**, behind `synth.space`. [`Game::build`]
    /// starts the game in the default space.
    pub(crate) spaces: crate::spaces::SharedSpaces,
    /// The project's **samples**, which sample parts play. [`Game::build`]
    /// reads them from the project; [`Game::reload_samples`] reads the
    /// changed ones again.
    pub(crate) samples: crate::sample::bank::SharedSamples,
    /// The **connections** `net.connect` opened.
    pub(crate) net: Rc<crate::net::Connections>,
}

impl EngineLink {
    /// A link with no window, no font, no audio device and no network
    /// behind it. Every API still registers; calls that need a device are
    /// no-ops, and a **connection** fails.
    /// `nekomata check` runs games on one.
    #[cfg(desktop)]
    pub(crate) fn headless(game_id: crate::game_id::GameId) -> Self {
        Self {
            user_font: None,
            input: InputBridge::new(),
            game_id,
            music: Rc::new(std::cell::RefCell::new(MusicLibrary::empty())),
            shader: Rc::new(std::cell::RefCell::new(ShaderManager::new())),
            effects: Rc::new(std::cell::RefCell::new(Effects::new())),
            menu_items: crate::menu_items::new_store(),
            debug: crate::debug::DebugStore::default(),
            fullscreen: Rc::new(std::cell::Cell::new(false)),
            quit_requested: Rc::new(std::cell::Cell::new(false)),
            images: Rc::default(),
            spaces: crate::spaces::Spaces::headless(),
            samples: crate::sample::bank::SampleBank::headless(),
            net: Rc::new(crate::net::Connections::unreachable()),
        }
    }
}

/// A **game**, ready to run: the script is loaded, `_config` read, every
/// engine API registered, `_init` called and `_update` / `_draw` bound.
pub(crate) struct Game {
    lua: Lua,
    callbacks: Callbacks,
    /// The settings `_config` gave the game when it was built. The window
    /// and render target were sized from them, so they stay put until the
    /// game restarts.
    config: Config,
    link: EngineLink,
    /// Script errors never fail the build.
    errors: Errors,
    vfs: Rc<dyn VirtualFs>,
    /// When the project's files last changed, for **live reload**. `None`
    /// when live reload is off: outside dev mode, or on a VFS that can't
    /// reload (a **bundle**, a **web build**).
    reload: Option<ReloadClock>,
    /// Whether the game was built in **dev mode**; a reset builds the
    /// fresh game the same way.
    dev: bool,
}

/// A game's script errors.
#[derive(Default)]
struct Errors {
    /// The latest one, for the on-screen overlay.
    last: Option<String>,
    /// The first one of the last load: the build, or a **live reload**
    /// since. A failed one can break `_config` or a **lifecycle callback**
    /// too, whose error then replaces it as the last.
    #[cfg(desktop)]
    of_load: Option<String>,
}

impl Errors {
    /// Those of a load that failed with `error`.
    fn failed_load(error: String) -> Self {
        let mut errors = Self {
            last: Some(error),
            ..Self::default()
        };
        errors.after_load_step();
        errors
    }

    /// A step of a load is done: its error is the load's first one, unless
    /// an earlier step failed.
    fn after_load_step(&mut self) {
        #[cfg(desktop)]
        if self.of_load.is_none() {
            self.of_load.clone_from(&self.last);
        }
    }
}

/// The frame loop's borrow of a [`Game`], to run `_update` / `_draw` and
/// set per-frame globals such as `neko.elapsed`: the Lua state, its bound
/// callbacks and the error slot they report into. The engine link is
/// lent on its own, by [`Game::link`].
pub(crate) struct FrameBorrow<'a> {
    pub(crate) lua: &'a Lua,
    pub(crate) callbacks: &'a mut Callbacks,
    pub(crate) last_error: &'a mut Option<String>,
}

/// Follows a game's code as a build runs it: `nekomata check` limits how
/// long each phase takes. `()` lets it run.
pub(crate) trait PhaseWatch {
    /// `lua` is fresh: no code ran on it.
    fn prepare(&self, lua: &Lua) -> LuaResult<()>;

    /// The game's code runs from here on, in `phase`, named as an error's
    /// text names it. The phase before it, if any, is over.
    fn enter(&self, phase: &'static str);

    /// Only the engine's own work runs until the next phase.
    fn leave(&self);
}

impl PhaseWatch for () {
    fn prepare(&self, _lua: &Lua) -> LuaResult<()> {
        Ok(())
    }

    fn enter(&self, _phase: &'static str) {}

    fn leave(&self) {}
}

impl Game {
    /// Turns a **project** into a ready game, with no window and no audio
    /// device of its own: creates the Lua VM, installs the runtime Lua,
    /// `require` and the data readers, loads the main script through the
    /// VFS, reads `_config`, asks `link` for the engine handles that config
    /// calls for, registers every remaining engine API against them,
    /// calls `_init` and binds `_update` / `_draw`.
    ///
    /// `neko.menu_item` and the data readers are registered before the
    /// script loads, so the chunk's top level can call them.
    ///
    /// `link` runs between `_config` and `_init`. The session uses it to open
    /// the window sized from the config; it must also have seeded anything
    /// `_init` reads (input snapshot, loaded music).
    ///
    /// **Live reload** does not come through here: [`Game::poll_reload`]
    /// re-executes the chunk in the existing VM so game state survives.
    ///
    /// `lua_vm` is the **Lua VM** the game declares, decided once per process
    /// ([`crate::config::declared_lua_vm`]) and passed again on reset, so
    /// `main.lua` doesn't run extra times to find it. The config this returns
    /// carries it as `lua_vm`; a changed `lua_vm` applies on restart.
    pub(crate) fn build(
        vfs: &Rc<dyn VirtualFs>,
        dev: bool,
        lua_vm: LuaVm,
        link: impl FnOnce(&Config) -> crate::Result<EngineLink>,
    ) -> crate::Result<Self> {
        Self::build_with(vfs, dev, lua_vm, link, &())
    }

    /// [`Game::build`], with `watch` told of the fresh Lua VM, before the
    /// engine API is set up (and the portable standard library hides
    /// `jit`), and of each phase that runs the game's code.
    pub(crate) fn build_with(
        vfs: &Rc<dyn VirtualFs>,
        dev: bool,
        lua_vm: LuaVm,
        link: impl FnOnce(&Config) -> crate::Result<EngineLink>,
        watch: &impl PhaseWatch,
    ) -> crate::Result<Self> {
        // Unsafe mode opens the full standard library, including `debug`.
        // User scripts (logging, traceback rendering, third-party debuggers
        // like debugger.lua) rely on it. mlua's safe mode refuses to load
        // `debug` because its setupvalue/setlocal/sethook surface lets Lua
        // corrupt host state; Nekomata treats game scripts as trusted, so the
        // tradeoff lands on the dev-ergonomics side.
        let lua = unsafe { Lua::unsafe_new() };
        // Use incremental garbage collection. Generational let the heap grow
        // unbounded under per-frame allocation, so lua_close at exit would have
        // to sweep multi-GiB of dead objects and stalled for minutes.
        //
        // Pass Lua 5.5's own defaults explicitly (`LUAI_GCPAUSE` 250 /
        // `LUAI_GCMUL` 200 / `LUAI_GCSTEPSIZE` ~11 KB). Earlier Lua versions
        // treated `0` as "skip this param, keep the default", but Lua 5.5
        // unconditionally writes each value via `LUA_GCPARAM`, so `(0, 0, 0)`
        // collapses the pause threshold to 0% and makes the collector
        // re-scan the whole heap on every allocation, visible as a ~3x
        // framerate drop in allocation-heavy games.
        lua.gc_inc(GC_PAUSE, GC_STEPMUL, GC_STEPSIZE);
        // The environment follows the declared Lua VM from the script's first
        // line, so it was decided before this VM runs any game code.
        watch.prepare(&lua)?;
        setup_api(&lua, dev, lua_vm)?;
        install_require(&lua, vfs.clone())
            .map_err(|e| crate::Error::Cli(format!("installing require: {e}")))?;
        // Register data readers before `load_script` so the chunk's
        // top-level code can call `neko.read_json` / `neko.read_text`
        // (the recommended pattern, since top-level reads re-execute
        // on live reload). The save API registers later because it needs
        // the game_id resolved out of `_config()`, which requires the
        // script to already be loaded.
        register_data_api(&lua, vfs.clone()).map_err(|e| {
            crate::Error::Cli(format!("registering neko.read_json / neko.read_text: {e}"))
        })?;
        // `neko.menu_item` must work at the chunk's top level too, where a
        // live reload re-runs it, but the link's store only exists once
        // `_config` is read. Register against a staging store until then,
        // and move what it holds into the link's store once the link is up.
        let staged_menu_items = crate::menu_items::new_store();
        crate::menu_items::register_api(&lua, &staged_menu_items)
            .map_err(|e| crate::Error::Cli(format!("registering neko.menu_item: {e}")))?;

        // In dev, a `luajit` game's files get the **dialect check** as they
        // load (main script, every `require`, live reload). Only files the
        // game loads are checked: a flat-file game shares its folder with
        // other scripts. The export gate covers every file before shipping.
        if dev {
            set_chunk_dialect(&lua, lua_vm);
        }
        let mut errors = Errors::default();
        watch.enter("initial load");
        record_err(
            &mut errors.last,
            "initial load",
            load_script(&lua, vfs.as_ref()),
        );
        errors.after_load_step();
        watch.enter("_config");
        let parsed = read_config(&lua, &mut errors.last);
        watch.leave();
        errors.after_load_step();
        if let Some(notice) = lua_vm_change_notice(lua_vm, parsed.lua_vm) {
            crate::msg::warn!("{notice}");
        }
        // The VM this session runs on, which may differ from what `_config()`
        // now names until the game restarts (reported just above).
        let config = Config { lua_vm, ..parsed };
        let link = link(&config)?;
        // A game starts, and a reset starts again, in the default space,
        // ahead of any note `_init` plays: the mixer applies events in
        // the order they are posted.
        link.spaces.borrow_mut().select_default();
        link.images.borrow_mut().rescan(vfs);
        link.samples.borrow_mut().load(vfs.as_ref());
        link.menu_items
            .borrow_mut()
            .append(&mut staged_menu_items.borrow_mut());
        register_engine_apis(&lua, &link, &config)?;

        watch.enter("_init");
        if let Ok(init) = lua.globals().get::<LuaFunction>("_init") {
            record_err(&mut errors.last, "_init", init.call::<()>(()));
        }
        errors.after_load_step();

        let callbacks = Callbacks::bind(&lua);
        Ok(Self {
            lua,
            callbacks,
            config,
            link,
            errors,
            vfs: vfs.clone(),
            reload: (dev && vfs.supports_reload()).then(|| ReloadClock::start(vfs.as_ref())),
            dev,
        })
    }

    /// Rescans the image index behind `gfx.img_size` / `gfx.has_img`
    /// from the project, after images reload. Returns how many images
    /// the project now has.
    pub(crate) fn rescan_images(&self) -> usize {
        let mut images = self.link.images.borrow_mut();
        images.rescan(&self.vfs);
        images.len()
    }

    /// **Live reload** of the project's samples: reads again each file
    /// under `sfx/` saved since it was read, so notes played from now on
    /// play it. Returns the files that changed.
    pub(crate) fn reload_samples(&self) -> Vec<String> {
        self.link
            .samples
            .borrow_mut()
            .reload_if_changed(self.vfs.as_ref())
    }

    /// Whether **live reload** is on: the game was built in dev mode from
    /// a VFS that can reload (not a **bundle** or a **web build**). The
    /// session reloads changed assets only when it is.
    pub(crate) fn live_reload(&self) -> bool {
        self.reload.is_some()
    }

    /// The latest script error, as the error overlay shows it.
    pub(crate) fn last_error(&self) -> Option<&str> {
        self.errors.last.as_deref()
    }

    /// The text behind [`Game::first_error`].
    #[cfg(desktop)]
    pub(crate) fn first_error_text(&self) -> Option<&str> {
        self.errors.of_load.as_deref().or(self.last_error())
    }

    /// The first script error since the game was built or last reloaded,
    /// taken apart. Its file is an absolute path, or for a bundled game the
    /// name of a file in the **bundle**. Unlike [`Game::last_error`], a load
    /// that failed isn't hidden by the callback it broke.
    #[cfg(desktop)]
    pub(crate) fn first_error(&self) -> Option<crate::script_error::ScriptError> {
        let text = self.first_error_text()?;
        let mut error = crate::script_error::ScriptError::parse(
            text,
            &crate::assets::loaded_files(&self.lua),
            |module| Some(self.vfs.read_module(module)?.1.into()),
        );
        if self.vfs.as_bundle().is_none()
            && let Some(place) = &mut error.place
            && let Ok(absolute) = std::path::absolute(&place.file)
        {
            place.file = absolute;
        }
        Some(error)
    }

    /// The settings `_config` gave the game when it was built.
    pub(crate) fn config(&self) -> &Config {
        &self.config
    }

    /// Another game resolution, for the 3D prototype's key.
    #[cfg(feature = "proto3d")]
    pub(crate) fn set_resolution(&mut self, w: i32, h: i32) {
        self.config.resolution.w = w as f32;
        self.config.resolution.h = h as f32;
        let neko = self.lua.globals().get::<mlua::Table>("neko");
        if let Ok(neko) = neko {
            let _ = neko.set("GAME_W", w);
            let _ = neko.set("GAME_H", h);
        }
    }

    /// The engine handles the game's Lua APIs close over.
    pub(crate) fn link(&self) -> &EngineLink {
        &self.link
    }

    /// Lends the Lua state, callbacks and error slot to the frame loop.
    pub(crate) fn frame(&mut self) -> FrameBorrow<'_> {
        FrameBorrow {
            lua: &self.lua,
            callbacks: &mut self.callbacks,
            last_error: &mut self.errors.last,
        }
    }
}

/// What a frame does to the game ahead of `_update`, with no window: the
/// session and `nekomata check` both step a game through these.
impl Game {
    /// Mirrors the frame clock into `neko.elapsed`: `elapsed`, the
    /// seconds the caller's frames have covered (since the session or the
    /// check started), set before `_update` sees the frame. Best-effort: a
    /// game that has clobbered `neko` keeps running.
    pub(crate) fn set_elapsed(&self, elapsed: f64) {
        if let Ok(neko) = self.lua.globals().get::<LuaTable>("neko") {
            let _ = neko.set("elapsed", elapsed);
        }
    }

    /// Decays the **effects** by a frame's real `dt`, so hitstop, shake,
    /// flash and slow-mo expire on schedule even under slow-mo, and
    /// returns the `dt` this frame's `_update` gets: scaled by slow-mo,
    /// or `None` while hitstop freezes the game.
    pub(crate) fn advance_effects(&self, dt: f32) -> Option<f32> {
        let mut effects = self.link.effects.borrow_mut();
        effects.tick(dt);
        (!effects.frozen()).then(|| dt * effects.time_scale())
    }
}

/// **Reset** and pause-menu **menu items**.
impl Game {
    /// **Reset**: stops every sounding **voice** and every playing
    /// **song** (no voice id survives to stop them later), silences
    /// the **sends'** tails, closes every **connection**, clears **menu
    /// items**, running **effects** and
    /// **debug overlay** rows, then builds a fresh
    /// Lua state against the same engine link, so no global, loaded module
    /// or upvalue from the previous run survives, and runs `_init` again
    /// in the **default space**.
    /// Everything behind the link (input, save id, audio, shader) carries
    /// over, and so do the settings the game started with: the window and
    /// render target were sized from them.
    ///
    /// Returns whether the reset ran. One that fails to build keeps the
    /// old Lua state and callbacks running and records the failure as the
    /// last error. The pause menu is the caller's to close.
    pub(crate) fn reset(&mut self) -> bool {
        crate::audio_engine::engine().post(crate::audio_engine::Event::StopAll);
        crate::audio_engine::engine().post(crate::audio_engine::Event::ClearSends);
        crate::song_registry::stop_all();
        self.link.effects.borrow_mut().reset();
        self.link.debug.borrow_mut().clear();
        self.link.input.players.borrow_mut().clear();
        self.link.input.grab_wanted.set(false);
        self.link.net.close_all();
        crate::menu_items::drain_into_lua(&self.link.menu_items, &self.lua);
        let link = self.link.clone();
        let fresh = match Game::build(&self.vfs, self.dev, self.config.lua_vm, move |_| Ok(link)) {
            Ok(fresh) => fresh,
            Err(e) => {
                // A build that failed after `_config` may have registered
                // menu items whose callbacks live in the discarded state.
                self.link.menu_items.borrow_mut().clear();
                let msg = format!("reset: {e}");
                crate::msg::err!("{msg}");
                self.errors.last = Some(msg);
                return false;
            }
        };
        warn_config_changes(&self.config, &fresh.config);
        self.lua = fresh.lua;
        self.callbacks = fresh.callbacks;
        self.errors = fresh.errors;
        if self.last_error().is_none() {
            crate::msg::info!("reset");
        }
        true
    }

    /// Clears the game's **save data**, then **resets** it ([`Game::reset`]),
    /// so what it loaded before can't be saved again. Returns whether the
    /// save was cleared: a clear that fails is logged and leaves the game
    /// running as it was.
    pub(crate) fn clear_save(&mut self) -> bool {
        if let Err(e) = crate::save::clear_save(&self.link.game_id) {
            crate::msg::err!("save clear failed: {e}");
            return false;
        }
        crate::msg::info!("save data cleared");
        self.reset();
        true
    }

    /// Calls the callback of the **menu item** at `idx`, the way picking
    /// its pause-menu row does. Returns whether the pause menu stays open:
    /// the callback returned `true`. A callback error becomes the last
    /// error (and closes the menu) rather than crashing the session; an
    /// unknown index or lookup failure is logged and leaves the menu open.
    pub(crate) fn fire_menu_item(&mut self, idx: usize) -> bool {
        let callback = {
            let items = self.link.menu_items.borrow();
            let Some(item) = items.get(idx) else {
                crate::msg::warn!("menu_item: index {idx} out of range, ignoring");
                return true;
            };
            // The items borrow can't be held across the call: the callback
            // may call `neko.clear_menu_items` or register an item, both of
            // which borrow the store mutably.
            match self.lua.registry_value::<LuaFunction>(&item.callback) {
                Ok(f) => f,
                Err(e) => {
                    crate::msg::err!("menu_item callback lookup: {e}");
                    return true;
                }
            }
        };
        match callback.call::<LuaValue>(()) {
            Ok(LuaValue::Boolean(true)) => true,
            Ok(_) => false,
            Err(e) => {
                let msg = format!("menu_item callback: {e}");
                crate::msg::err!("{msg}");
                self.errors.last = Some(msg);
                false
            }
        }
    }
}

/// Warns when a reset read `_config` settings that differ from the ones
/// the game started with, naming each changed field as `_config` spells
/// it: the window, render target and the rest were set up from the
/// starting settings, so changes apply on restart.
fn warn_config_changes(started: &Config, fresh: &Config) {
    let changed = changed_config_fields(started, fresh);
    if !changed.is_empty() {
        crate::msg::warn!(
            "reset: _config changes apply on restart: {}",
            changed.join(", ")
        );
    }
}

/// What a [`Game::poll_reload`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ScriptReload {
    /// No `.lua` file or `data/` file changed since the last check, or
    /// live reload is off.
    Nothing,
    /// The main script re-ran and `_update` / `_draw` are bound afresh.
    Reloaded,
    /// A `.lua` file changed since the last successful reload doesn't
    /// compile, so nothing ran: modules, globals and callbacks are as
    /// they were. Holds the compile error.
    Skipped(String),
    /// The main script (or a module it required) raised an error while
    /// re-running. The previous callbacks stay bound; globals the script
    /// assigned before the error stay assigned.
    RuntimeError(String),
}

/// The line the log and the error overlay show for the outcome.
impl std::fmt::Display for ScriptReload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Nothing => f.write_str("nothing to reload"),
            Self::Reloaded => f.write_str("reloaded"),
            Self::Skipped(e) => write!(f, "reload skipped: {e}"),
            Self::RuntimeError(e) => write!(f, "reload: {e}"),
        }
    }
}

/// The **live reload** bookkeeping: the newest `.lua` and `data/` mtimes,
/// as last checked and as of the last successful reload.
struct ReloadClock {
    /// Newest `.lua` mtime at the last check, whatever its outcome, so a
    /// skipped save isn't retried every frame.
    lua_checked: Option<SystemTime>,
    /// Newest `.lua` mtime at the last successful reload (or the build).
    /// A reload compiles every file changed since, so a save made while
    /// another file was broken is checked again.
    lua_reloaded: Option<SystemTime>,
    /// Newest mtime under `data/` at the last check. A change re-runs the
    /// script like a `.lua` save, so top-level `neko.read_json` /
    /// `neko.read_text` calls read the new bytes.
    data_checked: Option<SystemTime>,
}

impl ReloadClock {
    /// Baselines against every project file as the game is built, so the
    /// first frame doesn't reload just because a sibling module's mtime is
    /// newer than the main script's.
    fn start(vfs: &dyn VirtualFs) -> Self {
        let lua = vfs.freshest_lua_mtime();
        Self {
            lua_checked: lua,
            lua_reloaded: lua,
            data_checked: vfs.freshest_data_mtime(),
        }
    }
}

impl Game {
    /// **Live reload**'s script step, called once a frame: when a `.lua`
    /// file or a file under `data/` changed since the last check, re-runs
    /// the main script in the existing Lua state. `State` and other
    /// globals survive and `_init` does not run; **reset** is the way to
    /// start over. Does nothing when live reload is off.
    ///
    /// Every `.lua` file changed since the last *successful* reload is
    /// compiled first, and a compile error skips the reload, so a
    /// half-typed save is never half-applied. A successful reload clears
    /// the last error and stops every playing **song**
    /// (sounding **voices** keep playing: the game still holds their ids);
    /// a skipped or failed one becomes the last error. Either way the
    /// change counts as checked, so a broken save isn't retried until the
    /// next one.
    pub(crate) fn poll_reload(&mut self) -> ScriptReload {
        let Some(clock) = &mut self.reload else {
            return ScriptReload::Nothing;
        };
        // Captured before the reload runs: a save landing during it bumps
        // the next check past these, so it reloads again.
        let lua_now = self.vfs.freshest_lua_mtime();
        let data_now = self.vfs.freshest_data_mtime();
        let lua_changed = lua_now.is_some() && lua_now != clock.lua_checked;
        let data_changed = data_now.is_some() && data_now != clock.data_checked;
        if !(lua_changed || data_changed) {
            return ScriptReload::Nothing;
        }
        clock.lua_checked = lua_now;
        clock.data_checked = data_now;

        let outcome = reload_script(
            &self.lua,
            self.vfs.as_ref(),
            clock.lua_reloaded,
            &mut self.callbacks,
        );
        match &outcome {
            ScriptReload::Reloaded => {
                let cause = if lua_changed { "" } else { " (data/)" };
                crate::msg::info!(
                    "reloaded {} & required dependents{cause}",
                    self.vfs.script_name()
                );
                clock.lua_reloaded = lua_now;
                self.errors = Errors::default();
                crate::song_registry::stop_all();
            }
            failed => {
                let msg = failed.to_string();
                crate::msg::err!("{msg}");
                self.errors = Errors::failed_load(msg);
            }
        }
        outcome
    }
}

/// Re-runs the main script in `lua` unless a `.lua` file changed since
/// `since` doesn't compile; clears the user **modules** first so they
/// load again, and rebinds `callbacks` on success.
fn reload_script(
    lua: &Lua,
    vfs: &dyn VirtualFs,
    since: Option<SystemTime>,
    callbacks: &mut Callbacks,
) -> ScriptReload {
    if let Err(e) = compile_changed_lua(lua, vfs, since) {
        return ScriptReload::Skipped(e.to_string());
    }
    // Drop cached require results so dependencies re-execute when the
    // main script re-runs. Built-in libs are untouched.
    if let Err(e) = clear_user_modules(lua, vfs) {
        crate::msg::err!("clear_user_modules: {e}");
    }
    match load_script(lua, vfs) {
        Ok(()) => {
            *callbacks = Callbacks::bind(lua);
            ScriptReload::Reloaded
        }
        Err(e) => ScriptReload::RuntimeError(e.to_string()),
    }
}

/// The `_config` fields that differ between `started` and `fresh`, in
/// declaration order. The destructure has no `..`, so a field added to
/// [`Config`] doesn't compile until it is compared here.
fn changed_config_fields(started: &Config, fresh: &Config) -> Vec<&'static str> {
    let Config {
        name,
        pixel_perfect,
        game_id,
        icon,
        resolution,
        sprite_size,
        pause_menu,
        initial_fullscreen,
        pause_on_focus_lost,
        network,
        touch_buttons,
        touch_stick,
        default_bindings,
        shown_actions,
        max_fps,
        android_version_code,
        android_version_name,
        orientation,
        // Messages about the Android fields above, logged as `_config` is
        // read; a changed field is already named.
        android_field_errors: _,
        // The session's Lua VM, not what `_config` names: a changed
        // `lua_vm` has its own notice ([`lua_vm_change_notice`]).
        lua_vm: _,
        // Only `nekomata export` uses it, and it reads `_config` itself.
        #[cfg(desktop)]
            export_exclude: _,
    } = started;
    [
        ("name", *name != fresh.name),
        ("pixel_perfect", *pixel_perfect != fresh.pixel_perfect),
        ("game_id", *game_id != fresh.game_id),
        ("icon", *icon != fresh.icon),
        ("game_width", resolution.w != fresh.resolution.w),
        ("game_height", resolution.h != fresh.resolution.h),
        ("sprite_size", *sprite_size != fresh.sprite_size),
        ("pause_menu", *pause_menu != fresh.pause_menu),
        (
            "initial_fullscreen",
            *initial_fullscreen != fresh.initial_fullscreen,
        ),
        (
            "pause_on_focus_lost",
            *pause_on_focus_lost != fresh.pause_on_focus_lost,
        ),
        ("network", *network != fresh.network),
        ("touch_buttons", *touch_buttons != fresh.touch_buttons),
        ("touch_stick", *touch_stick != fresh.touch_stick),
        (
            "default_keys",
            default_bindings.keys != fresh.default_bindings.keys,
        ),
        (
            "default_pad",
            default_bindings.buttons != fresh.default_bindings.buttons,
        ),
        ("action_names", *shown_actions != fresh.shown_actions),
        ("max_fps", *max_fps != fresh.max_fps),
        (
            "android_version_code",
            *android_version_code != fresh.android_version_code,
        ),
        (
            "android_version_name",
            *android_version_name != fresh.android_version_name,
        ),
        ("orientation", *orientation != fresh.orientation),
    ]
    .into_iter()
    .filter_map(|(field, changed)| changed.then_some(field))
    .collect()
}

/// What to tell the developer when `_config()` names `parsed` but the
/// session started as a `started` game: the Lua VM is decided once per process, so
/// the change applies on restart.
fn lua_vm_change_notice(started: LuaVm, parsed: LuaVm) -> Option<String> {
    (started != parsed).then(|| {
        format!(
            "_config names lua_vm = \"{}\" but this session runs as \"{}\"; \
             restart to switch Lua VM",
            parsed.name(),
            started.name()
        )
    })
}

/// The game's `_update` and `_draw`, as bound when the script last
/// loaded or reloaded cleanly. The session calls these each frame, not
/// the globals, so a reload that fails partway keeps the previous pair
/// running even if the script reassigned the globals before failing.
#[derive(Default)]
pub(crate) struct Callbacks {
    pub(crate) update: Option<LuaFunction>,
    pub(crate) draw: Option<LuaFunction>,
}

impl Callbacks {
    /// Reads `_update` and `_draw` from the globals. A missing (or
    /// non-function) global binds `None`.
    pub(crate) fn bind(lua: &Lua) -> Self {
        Self {
            update: lua.globals().get("_update").ok(),
            draw: lua.globals().get("_draw").ok(),
        }
    }
}

/// Registers the engine APIs that close over `link`'s handles, and
/// mirrors the configured game size into `neko.GAME_W` / `GAME_H` /
/// `SPRITE_SIZE` (the api setup seeded defaults). Per-frame `gfx.*`
/// closures aren't here; they re-register via `lua.scope`. `music.*`
/// and `synth.*` are here so `_init` and every callback can call them.
fn register_engine_apis(lua: &Lua, link: &EngineLink, config: &Config) -> crate::Result<()> {
    fn ctx(what: &'static str) -> impl FnOnce(LuaError) -> crate::Error {
        move |e| crate::Error::Cli(format!("registering {what}: {e}"))
    }
    if let Some(font) = link.user_font {
        register_nekomata_measure_text(lua, font).map_err(ctx("neko.measure_text"))?;
    }
    register_input_api(lua, &link.input).map_err(ctx("input.* API"))?;
    register_save_api(lua, link.game_id.clone()).map_err(ctx("neko.save / neko.load"))?;
    register_music_api(lua, &link.music).map_err(ctx("music.* API"))?;
    register_synth_api(lua, &link.samples).map_err(ctx("synth.* API"))?;
    register_song_api(lua, &link.samples).map_err(ctx("song API"))?;
    register_shader_api(lua, &link.shader).map_err(ctx("gfx.shader_* API"))?;
    register_effect_api(lua, &link.effects).map_err(ctx("effect.* API"))?;
    crate::menu_items::register_api(lua, &link.menu_items).map_err(ctx("neko.menu_item"))?;
    crate::debug::register_api(lua, &link.debug).map_err(ctx("neko.debug"))?;
    register_fullscreen_api(lua, &link.fullscreen).map_err(ctx("neko.toggle_fullscreen"))?;
    register_quit_api(lua, &link.quit_requested).map_err(ctx("neko.quit"))?;
    register_image_api(lua, &link.images).map_err(ctx("gfx.img* API"))?;
    crate::spaces::register_api(lua, &link.spaces).map_err(ctx("synth.space"))?;
    link.net.declare_access(config.network);
    crate::net::register_api(lua, &link.net).map_err(ctx("net.* API"))?;
    register_sprite_batch_api(lua).map_err(ctx("gfx.spr_batch*"))?;
    register_tri_batch_api(lua).map_err(ctx("gfx.tri_batch"))?;

    let neko: LuaTable = lua.globals().get("neko")?;
    neko.set("GAME_W", config.resolution.w)?;
    neko.set("GAME_H", config.resolution.h)?;
    neko.set("SPRITE_SIZE", config.sprite_size)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input;

    /// A link with no window and no audio device behind it.
    fn headless_link(_config: &Config) -> crate::Result<EngineLink> {
        Ok(EngineLink::headless(crate::game_id::GameId::resolve(
            Some("com.nekomata.test"),
            None,
            None,
        )))
    }

    fn build(vfs: &Rc<dyn VirtualFs>) -> Game {
        Game::build(
            vfs,
            true,
            crate::config::declared_lua_vm(vfs),
            headless_link,
        )
        .unwrap()
    }

    fn project(files: &[(&str, &str)]) -> Rc<dyn VirtualFs> {
        let mut bundle = crate::bundle::Bundle::new();
        for (path, src) in files {
            bundle.insert(*path, src.as_bytes().to_vec());
        }
        Rc::new(crate::vfs::BundleBacked::new(bundle))
    }

    #[test]
    fn config_returns_title_field() {
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        lua.load(
            r#"
            function _config()
              return { name = "Hello, Nekomata!" }
            end
            "#,
        )
        .exec()
        .unwrap();
        let mut err = None;
        let config = read_config(&lua, &mut err);
        assert_eq!(config.name.as_deref(), Some("Hello, Nekomata!"));
        assert!(err.is_none());
    }

    #[test]
    fn config_returns_pixel_perfect_field() {
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        lua.load("function _config() return { pixel_perfect = false } end")
            .exec()
            .unwrap();
        let mut err = None;
        let config = read_config(&lua, &mut err);
        assert!(!config.pixel_perfect);
        assert!(err.is_none());
    }

    #[test]
    fn config_pause_menu_field_round_trips() {
        // Default: pause_menu is on. Setting to false flips it. Setting
        // to true is redundant but should still parse.
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        let mut err = None;
        assert!(read_config(&lua, &mut err).pause_menu);

        lua.load("function _config() return { pause_menu = false } end")
            .exec()
            .unwrap();
        assert!(!read_config(&lua, &mut err).pause_menu);
    }

    #[test]
    fn config_initial_fullscreen_defaults_off_and_reads_true() {
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        let mut err = None;
        assert!(!read_config(&lua, &mut err).initial_fullscreen);

        lua.load("function _config() return { initial_fullscreen = true } end")
            .exec()
            .unwrap();
        assert!(read_config(&lua, &mut err).initial_fullscreen);
    }

    #[test]
    fn config_initial_fullscreen_bad_type_is_an_error() {
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        lua.load(r#"function _config() return { initial_fullscreen = "yes" } end"#)
            .exec()
            .unwrap();
        let mut err = None;
        let config = read_config(&lua, &mut err);
        assert!(!config.initial_fullscreen, "bad type keeps the default");
        let msg = err.expect("bad type should be recorded");
        assert!(msg.contains("initial_fullscreen"), "{msg}");
    }

    #[test]
    fn config_pause_on_focus_lost_defaults_on_and_round_trips() {
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        let mut err = None;
        assert!(read_config(&lua, &mut err).pause_on_focus_lost);

        lua.load("function _config() return { pause_on_focus_lost = false } end")
            .exec()
            .unwrap();
        assert!(!read_config(&lua, &mut err).pause_on_focus_lost);

        lua.load("function _config() return { pause_on_focus_lost = true } end")
            .exec()
            .unwrap();
        assert!(read_config(&lua, &mut err).pause_on_focus_lost);
        assert!(err.is_none());
    }

    #[test]
    fn config_network_defaults_off_and_reads_true() {
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        let mut err = None;
        assert!(!read_config(&lua, &mut err).network);

        lua.load("function _config() return { network = true } end")
            .exec()
            .unwrap();
        assert!(read_config(&lua, &mut err).network);
        assert!(err.is_none());
    }

    #[test]
    fn config_network_bad_type_is_an_error() {
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        lua.load(r#"function _config() return { network = "yes" } end"#)
            .exec()
            .unwrap();
        let mut err = None;
        let config = read_config(&lua, &mut err);
        assert!(!config.network, "bad type keeps the default");
        let msg = err.expect("bad type should be recorded");
        assert!(msg.contains("network must be a boolean"), "{msg}");
    }

    fn touch_buttons_of(src: &str) -> (u32, Option<String>) {
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        lua.load(src).exec().unwrap();
        let mut err = None;
        let buttons = read_config(&lua, &mut err).touch_buttons;
        (buttons, err)
    }

    #[test]
    fn config_touch_buttons_reads_a_list_of_actions() {
        let (buttons, err) = touch_buttons_of(
            "function _config() return { touch_buttons = { input.LEFT, input.RIGHT, input.BTN1 } } end",
        );
        assert_eq!(
            buttons,
            input::action_bit(input::ACTION_LEFT)
                | input::action_bit(input::ACTION_RIGHT)
                | input::action_bit(input::ACTION_BTN1)
        );
        assert!(err.is_none());

        let (all, _) = touch_buttons_of(
            "function _config() return { touch_buttons = { input.LEFT, input.RIGHT, input.UP, \
             input.DOWN, input.BTN1, input.BTN2, input.BTN3 } } end",
        );
        assert_eq!(all, 0b111_1111);
    }

    #[test]
    fn config_touch_buttons_accepts_the_new_actions() {
        let (buttons, err) = touch_buttons_of(
            "function _config() return { touch_buttons = { input.BTN4, input.L1, input.L2, \
             input.R1, input.R2, input.SELECT } } end",
        );
        assert_eq!(
            buttons,
            input::action_bit(input::ACTION_BTN4)
                | input::action_bit(input::ACTION_L1)
                | input::action_bit(input::ACTION_L2)
                | input::action_bit(input::ACTION_R1)
                | input::action_bit(input::ACTION_R2)
                | input::action_bit(input::ACTION_SELECT)
        );
        assert!(err.is_none(), "{err:?}");
    }

    #[test]
    fn config_touch_buttons_missing_or_empty_means_no_overlay() {
        let (missing, err) = touch_buttons_of("function _config() return {} end");
        assert_eq!(missing, 0);
        assert!(err.is_none());
        let (empty, err) = touch_buttons_of("function _config() return { touch_buttons = {} } end");
        assert_eq!(empty, 0);
        assert!(err.is_none());
    }

    #[test]
    fn config_touch_buttons_ignores_duplicates() {
        let (buttons, err) = touch_buttons_of(
            "function _config() return { touch_buttons = { input.BTN2, input.BTN2, input.UP } } end",
        );
        assert_eq!(
            buttons,
            input::action_bit(input::ACTION_BTN2) | input::action_bit(input::ACTION_UP)
        );
        assert!(err.is_none());
    }

    #[test]
    fn config_touch_buttons_reports_and_skips_a_bad_entry() {
        for bad in ["0", "14", "1.5", "'BTN1'", "input.MOUSE_LEFT + 100"] {
            let (buttons, err) = touch_buttons_of(&format!(
                "function _config() return {{ touch_buttons = {{ input.BTN1, {bad}, input.DOWN }} }} end"
            ));
            assert_eq!(
                buttons,
                input::action_bit(input::ACTION_BTN1) | input::action_bit(input::ACTION_DOWN),
                "entry {bad}"
            );
            let msg = err.unwrap_or_else(|| panic!("entry {bad} should be reported"));
            assert!(msg.contains("touch_buttons"), "{msg}");
        }
    }

    #[test]
    fn config_touch_buttons_that_is_not_a_list_is_reported() {
        let (buttons, err) =
            touch_buttons_of("function _config() return { touch_buttons = input.BTN1 } end");
        assert_eq!(buttons, 0);
        assert!(err.expect("should be reported").contains("touch_buttons"));
    }

    #[test]
    fn config_pause_on_focus_lost_bad_type_is_an_error() {
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        lua.load(r#"function _config() return { pause_on_focus_lost = "no" } end"#)
            .exec()
            .unwrap();
        let mut err = None;
        let config = read_config(&lua, &mut err);
        assert!(config.pause_on_focus_lost, "bad type keeps the default");
        let msg = err.expect("bad type should be recorded");
        assert!(msg.contains("pause_on_focus_lost"), "{msg}");
    }

    #[test]
    fn missing_config_pixel_perfect_defaults_to_false() {
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        let mut err = None;
        let config = read_config(&lua, &mut err);
        assert!(
            !config.pixel_perfect,
            "default should be pixel-perfect off (fill the window)"
        );
    }

    /// Regression: `_config()` returning a table without `pixel_perfect`
    /// must keep the default value. mlua coerces missing/nil to
    /// `Ok(false)` for `bool` fields, so the read path has to use
    /// `Option<bool>` to preserve "field absent → keep default".
    #[test]
    fn config_without_pixel_perfect_field_keeps_default() {
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        lua.load(r#"function _config() return { name = "Game" } end"#)
            .exec()
            .unwrap();
        let mut err = None;
        let config = read_config(&lua, &mut err);
        assert_eq!(
            config.pixel_perfect,
            Config::default().pixel_perfect,
            "missing pixel_perfect field must not override the default"
        );
        assert_eq!(config.name.as_deref(), Some("Game"));
        assert!(err.is_none());
    }

    #[test]
    fn missing_config_returns_defaults() {
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        let mut err = None;
        let config = read_config(&lua, &mut err);
        assert!(config.name.is_none());
        assert!(err.is_none());
    }

    #[test]
    fn config_with_no_name_field_leaves_name_unset() {
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        lua.load("function _config() return {} end").exec().unwrap();
        let mut err = None;
        let config = read_config(&lua, &mut err);
        assert!(config.name.is_none());
        assert!(err.is_none());
    }

    #[test]
    fn config_runtime_error_is_recorded() {
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        lua.load(r#"function _config() error("bad config") end"#)
            .exec()
            .unwrap();
        let mut err = None;
        let _ = read_config(&lua, &mut err);
        let stored = err.expect("error should have been recorded");
        assert!(stored.starts_with("_config: "), "got: {stored}");
        assert!(stored.contains("bad config"), "got: {stored}");
    }

    #[test]
    fn config_returning_non_table_is_recorded() {
        let lua = Lua::new();
        crate::api::setup_api_lua55(&lua);
        lua.load(r#"function _config() return 42 end"#)
            .exec()
            .unwrap();
        let mut err = None;
        let _ = read_config(&lua, &mut err);
        assert!(err.is_some());
    }

    /// The session keeps the Lua VM it started with (it can't switch
    /// mid-process), and says so when `_config()` now names another.
    #[test]
    fn a_changed_lua_vm_is_reported_and_applies_on_restart() {
        let vfs = project(&[(
            "main.lua",
            "function _config() return { lua_vm = \"luajit\" } end\n",
        )]);
        let game = Game::build(&vfs, false, LuaVm::Lua55, headless_link).unwrap();
        assert_eq!(game.config().lua_vm, LuaVm::Lua55);
        assert_eq!(
            lua_vm_change_notice(LuaVm::Lua55, LuaVm::Luajit).as_deref(),
            Some(
                "_config names lua_vm = \"luajit\" but this session runs as \"lua55\"; \
                 restart to switch Lua VM"
            )
        );
        assert_eq!(lua_vm_change_notice(LuaVm::Luajit, LuaVm::Luajit), None);
    }

    #[test]
    fn a_script_error_while_building_is_the_last_error() {
        let vfs = project(&[("main.lua", r#"function _init() error("boom") end"#)]);
        let game = build(&vfs);
        let err = game.last_error().expect("the _init error is recorded");
        assert!(err.contains("boom"), "{err}");
    }

    /// A **bundle** whose `.lua` and `data/` files read as changed at
    /// every check, as a project being saved over and over would. It
    /// still can't reload.
    struct ChangingBundle {
        bundle: crate::vfs::BundleBacked,
        /// Seconds past the epoch the next mtime read reports.
        clock: std::cell::Cell<u64>,
    }

    impl ChangingBundle {
        fn tick(&self) -> Option<SystemTime> {
            self.clock.set(self.clock.get() + 1);
            Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(self.clock.get()))
        }
    }

    impl VirtualFs for ChangingBundle {
        fn script_name(&self) -> String {
            self.bundle.script_name()
        }
        fn read_script(&self) -> Option<Vec<u8>> {
            self.bundle.read_script()
        }
        fn space_names(&self) -> Vec<String> {
            self.bundle.space_names()
        }
        fn read_sprites(&self) -> Option<Vec<u8>> {
            self.bundle.read_sprites()
        }
        fn sprites_mtime(&self) -> Option<SystemTime> {
            self.bundle.sprites_mtime()
        }
        fn read_palette(&self) -> Option<Vec<u8>> {
            self.bundle.read_palette()
        }
        fn palette_mtime(&self) -> Option<SystemTime> {
            self.bundle.palette_mtime()
        }
        fn sfx_stems(&self) -> Vec<String> {
            self.bundle.sfx_stems()
        }
        fn read_sfx(&self, stem: &str) -> Option<Vec<u8>> {
            self.bundle.read_sfx(stem)
        }
        fn sfx_manifest(&self) -> std::collections::HashMap<String, SystemTime> {
            self.bundle.sfx_manifest()
        }
        fn music_entries(&self) -> Vec<(String, String)> {
            self.bundle.music_entries()
        }
        fn read_music(&self, stem: &str, ext: &str) -> Option<Vec<u8>> {
            self.bundle.read_music(stem, ext)
        }
        fn music_manifest(&self) -> std::collections::HashMap<String, SystemTime> {
            self.bundle.music_manifest()
        }
        fn image_names(&self) -> Vec<String> {
            self.bundle.image_names()
        }
        fn read_image(&self, name: &str) -> Option<Vec<u8>> {
            self.bundle.read_image(name)
        }
        fn image_manifest(&self) -> std::collections::HashMap<String, SystemTime> {
            self.bundle.image_manifest()
        }
        fn read_module(&self, mod_name: &str) -> Option<(Vec<u8>, String)> {
            self.bundle.read_module(mod_name)
        }
        fn read_file(&self, rel: &str) -> Option<Vec<u8>> {
            self.bundle.read_file(rel)
        }
        fn freshest_lua_mtime(&self) -> Option<SystemTime> {
            self.tick()
        }
        fn freshest_data_mtime(&self) -> Option<SystemTime> {
            self.tick()
        }
        fn lua_files(&self) -> Vec<crate::vfs::LuaSource> {
            self.bundle.lua_files()
        }
        fn supports_reload(&self) -> bool {
            self.bundle.supports_reload()
        }
        fn as_bundle(&self) -> Option<&crate::bundle::Bundle> {
            self.bundle.as_bundle()
        }
    }

    /// A shipped game runs from a **bundle**, even one built in dev
    /// mode: its script never re-runs, however its files' mtimes move.
    #[test]
    fn a_game_built_from_a_bundle_never_reloads() {
        let mut bundle = crate::bundle::Bundle::new();
        bundle.insert("main.lua", b"Runs = (Runs or 0) + 1".to_vec());
        let vfs: Rc<dyn VirtualFs> = Rc::new(ChangingBundle {
            bundle: crate::vfs::BundleBacked::new(bundle),
            clock: std::cell::Cell::new(0),
        });
        let mut game = build(&vfs);
        for _ in 0..3 {
            assert_eq!(game.poll_reload(), ScriptReload::Nothing);
        }
        let runs: i32 = game.frame().lua.load("return Runs").eval().unwrap();
        assert_eq!(runs, 1);
    }

    /// The session reloads assets only when the game says live reload is
    /// on: in dev mode, from files on disk.
    #[cfg(desktop)]
    #[test]
    fn live_reload_is_on_only_in_dev_mode_from_files_on_disk() {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::write(dir.path().join("main.lua"), "").unwrap();
        let on_disk: Rc<dyn VirtualFs> = Rc::new(crate::vfs::FsBacked::from_script_path(
            &dir.path().join("main.lua"),
        ));
        let bundle = project(&[("main.lua", "")]);
        let built = |vfs: &Rc<dyn VirtualFs>, dev| {
            Game::build(vfs, dev, LuaVm::Lua55, headless_link)
                .unwrap()
                .live_reload()
        };
        assert!(built(&on_disk, true));
        assert!(!built(&on_disk, false), "outside dev mode");
        assert!(!built(&bundle, true), "from a bundle");
    }

    #[test]
    fn a_clean_build_has_no_last_error() {
        let vfs = project(&[("main.lua", "function _init() end")]);
        assert_eq!(build(&vfs).last_error(), None);
    }

    /// Adding an image in dev mode: the session reloads the textures and
    /// rescans, after which the game's image queries see the new image.
    #[cfg(desktop)]
    #[test]
    fn an_image_added_after_the_build_is_seen_after_a_rescan() {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::write(dir.path().join("main.lua"), "").unwrap();
        let vfs: Rc<dyn VirtualFs> = Rc::new(crate::vfs::FsBacked::from_script_path(
            &dir.path().join("main.lua"),
        ));
        let mut game = build(&vfs);
        let has: bool = game
            .frame()
            .lua
            .load(r#"return gfx.has_img("hero")"#)
            .eval()
            .unwrap();
        assert!(!has, "no images yet");

        std::fs::create_dir(dir.path().join("images")).unwrap();
        std::fs::write(dir.path().join("images/hero.png"), png(24, 16)).unwrap();
        assert_eq!(game.rescan_images(), 1);

        let (has, w, h): (bool, i32, i32) = game
            .frame()
            .lua
            .load(r#"return gfx.has_img("hero"), gfx.img_size("hero")"#)
            .eval()
            .unwrap();
        assert_eq!((has, w, h), (true, 24, 16));
    }

    /// A part naming a sample the project lacks, or a file that can't be
    /// a sample, fails where the instrument is played or compiled, naming
    /// the file.
    #[test]
    fn a_sample_part_naming_a_missing_or_unplayable_file_fails_naming_it() {
        use crate::sample::test_support::wav16;
        let mut bundle = crate::bundle::Bundle::new();
        bundle.insert("main.lua", b"".to_vec());
        bundle.insert("sfx/six.wav", wav16(48_000, 6, &[0; 6]));
        let vfs: Rc<dyn VirtualFs> = Rc::new(crate::vfs::BundleBacked::new(bundle));
        let mut game = build(&vfs);
        let mut err = |src: &str| {
            game.frame()
                .lua
                .load(src)
                .set_name("=main.lua")
                .exec()
                .unwrap_err()
                .to_string()
        };
        let missing = err("synth.sfx({ sample = 'kick' })");
        assert!(
            missing.contains("main.lua:1:") && missing.contains("there is no sfx/kick.wav"),
            "{missing}"
        );
        let music = err("synth.music({ parts = { { model = synth.VA }, { sample = 'kick' } } })");
        assert!(music.contains("sfx/kick.wav"), "{music}");
        let six = err("synth.sfx({ sample = 'six' })");
        assert!(
            six.contains("sfx/six.wav") && six.contains("6 channels"),
            "{six}"
        );
        let song = err("song.compile({ instruments = { kit = { sample = 'kick' } },
               phrases = { p = { instrument = 'kit', steps = 'C4' } },
               chains = { c = { 'p' } }, rows = { { 'c' } } })");
        assert!(
            song.contains("instrument 'kit'") && song.contains("sfx/kick.wav"),
            "{song}"
        );
        let both = err("synth.sfx({ sample = 'six', model = synth.VA })");
        assert!(both.contains("`model` or a `sample`"), "{both}");
    }

    /// **Live reload** reads a changed sample again and hands it to the
    /// mixer, so a note played after it plays the new file.
    #[cfg(desktop)]
    #[test]
    fn a_changed_sample_reaches_notes_played_after_a_reload() {
        use crate::audio_engine::{Bus, Event, InstrumentOpts};
        use crate::sample::test_support::wav16;
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::write(dir.path().join("main.lua"), "").unwrap();
        std::fs::create_dir(dir.path().join("sfx")).unwrap();
        let file = dir.path().join("sfx/hit.wav");
        std::fs::write(&file, wav16(48_000, 1, &[8192; 4800])).unwrap();
        crate::vfs::touch(&file, SystemTime::UNIX_EPOCH);
        let vfs: Rc<dyn VirtualFs> = Rc::new(crate::vfs::FsBacked::from_script_path(
            &dir.path().join("main.lua"),
        ));
        let mixer = crate::spaces::test_support::test_mixer();
        let link = EngineLink {
            samples: crate::sample::bank::SampleBank::shared(mixer),
            ..headless_link(&Config::default()).unwrap()
        };
        let mut game = Game::build(
            &vfs,
            true,
            crate::config::declared_lua_vm(&vfs),
            move |_| Ok(link),
        )
        .unwrap();
        let heard = |game: &mut Game, id: u32| {
            let table: mlua::Table = game
                .frame()
                .lua
                .load("return { sample = 'hit', freq = 261.6256 }")
                .eval()
                .unwrap();
            let opts = InstrumentOpts::from_lua_table(&table).unwrap();
            mixer.post(Event::NoteOn(opts.resolve(id, Bus::Sfx)));
            let level = mixer.render_for_test(10)[18].atanh();
            mixer.post(Event::Kill { id });
            mixer.render_for_test(4800);
            level
        };
        let before = heard(&mut game, 1);
        assert!((before - 0.25).abs() < 1e-3, "{before}");
        assert_eq!(
            game.reload_samples(),
            Vec::<String>::new(),
            "nothing changed"
        );

        std::fs::write(&file, wav16(48_000, 1, &[16384; 4800])).unwrap();
        crate::vfs::touch(
            &file,
            SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(60),
        );
        assert_eq!(game.reload_samples(), vec!["sfx/hit.wav".to_string()]);
        let after = heard(&mut game, 2);
        assert!((after - 0.5).abs() < 1e-3, "the new file plays: {after}");

        std::fs::remove_file(&file).unwrap();
        assert_eq!(game.reload_samples(), vec!["sfx/hit.wav".to_string()]);
        assert_eq!(heard(&mut game, 3), 0.0, "a removed file plays nothing");
    }

    /// A valid `w`x`h` PNG, all transparent.
    #[cfg(desktop)]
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

    /// `synth.is_playing`: whether a voice the game started still sounds.
    mod is_playing {
        use super::*;
        use crate::audio_engine::{Event, engine, lock_engine_for_test};

        /// A game, on an engine whose voices have all fallen silent: an
        /// earlier test's release tail would take a slot.
        fn game() -> Game {
            crate::song_registry::stop_all();
            engine().post(Event::StopAll);
            for _ in 0..100 {
                if engine().active_owners().is_empty() {
                    break;
                }
                let _ = engine().render_for_test(4_800);
            }
            assert_eq!(
                engine().active_owners(),
                Vec::<u64>::new(),
                "voices still ring"
            );
            build(&project(&[("main.lua", "function _init() end")]))
        }

        fn start(game: &mut Game, call: &str) -> u32 {
            game.frame()
                .lua
                .load(format!("return {call}"))
                .eval()
                .unwrap()
        }

        fn is_playing(game: &mut Game, id: u32) -> bool {
            game.frame()
                .lua
                .load(format!("return synth.is_playing({id})"))
                .eval()
                .unwrap()
        }

        #[test]
        fn a_one_shot_plays_from_the_call_until_it_runs_out() {
            let _guard = lock_engine_for_test();
            let mut game = game();
            let id = start(
                &mut game,
                "synth.sfx({ attack = 0, hold = 10, decay = 10 })",
            );
            assert!(is_playing(&mut game, id), "before the mixer has it");
            let _ = engine().render_for_test(240);
            assert!(is_playing(&mut game, id), "5 ms in");
            let _ = engine().render_for_test(4_800);
            assert!(!is_playing(&mut game, id), "100 ms in, it has run out");
        }

        #[test]
        fn a_held_voice_plays_until_its_stop_has_released_it() {
            let _guard = lock_engine_for_test();
            let mut game = game();
            let id = start(
                &mut game,
                "synth.music({ shape = synth.ADSR, sustain = 1, release = 10 })",
            );
            let _ = engine().render_for_test(48_000);
            assert!(is_playing(&mut game, id), "held for a second");
            game.frame()
                .lua
                .load(format!("synth.stop({id})"))
                .exec()
                .unwrap();
            let _ = engine().render_for_test(4_800);
            assert!(!is_playing(&mut game, id), "stopped and released");
        }

        #[test]
        fn a_stolen_voice_no_longer_plays() {
            let _guard = lock_engine_for_test();
            let mut game = game();
            let held = "synth.sfx({ shape = synth.ADSR, attack = 0, sustain = 1 })";
            let first = start(&mut game, held);
            for _ in 1..crate::audio_engine::MAX_VOICES {
                start(&mut game, held);
            }
            // Every voice at its sustain level: the next note steals the oldest.
            let _ = engine().render_for_test(4_800);
            assert!(is_playing(&mut game, first), "every slot plays");
            let last = start(&mut game, held);
            let _ = engine().render_for_test(64);
            assert!(!is_playing(&mut game, first), "the oldest was stolen");
            assert!(is_playing(&mut game, last));
            engine().post(Event::StopAll);
            let _ = engine().render_for_test(4_800);
        }

        #[test]
        fn an_unknown_id_is_not_playing() {
            let _guard = lock_engine_for_test();
            let mut game = game();
            assert!(!is_playing(&mut game, 4_000_000_000));
            assert!(!is_playing(&mut game, 0));
        }
    }

    /// The `song` namespace as a game sees it (ADR 0028).
    mod songs {
        use super::*;
        use crate::audio_engine::{Event, engine, lock_engine_for_test};

        /// A song's data, with `edit` run on it first (Lua statements on
        /// `D`), compiled: the handle or the error.
        fn compile(game: &mut Game, edit: &str) -> Result<u64, String> {
            let src = format!(
                r#"
                D = {{
                  bpm = 60,
                  instruments = {{ lead = {{ shape = synth.ADSR }} }},
                  phrases = {{
                    ["01"] = {{ steps = {{ "C4", "E4" }}, steps_per_beat = 2, instrument = "lead" }},
                    ["02"] = {{ steps = "G4, -, -", steps_per_beat = 1, instrument = "lead" }},
                  }},
                  chains = {{ ["01"] = {{ "01" }}, ["02"] = {{ {{ phrase = "02" }} }} }},
                  rows = {{ {{ "01", false, "02" }} }},
                }}
                {edit}
                return song.compile(D)
                "#
            );
            game.frame()
                .lua
                .load(src)
                .eval::<u64>()
                .map_err(|e| e.to_string())
        }

        fn game() -> Game {
            build(&project(&[("main.lua", "function _init() end")]))
        }

        /// Plays song `tune` through `song.play`.
        fn play(game: &mut Game, tune: u64) {
            game.frame()
                .lua
                .load(format!("song.play({tune})"))
                .exec()
                .unwrap();
        }

        /// What `song.position` returns for `track` of song `tune`.
        fn position(game: &mut Game, tune: u64, track: u32) -> Vec<u64> {
            game.frame()
                .lua
                .load(format!("return {{ song.position({tune}, {track}) }}"))
                .eval()
                .unwrap()
        }

        fn error_of(edit: &str) -> String {
            let _guard = lock_engine_for_test();
            let err = compile(&mut game(), edit).expect_err(edit);
            crate::song_registry::stop_all();
            err
        }

        #[test]
        fn each_compile_error_names_what_is_wrong_and_where() {
            for (edit, want) in [
                (
                    r#"D.phrases["01"].steps[2] = "H4""#,
                    "song.compile: phrase '01': step 2: Invalid note: 'H4'",
                ),
                (
                    r#"D.phrases["01"].steps[2] = { note = "C4", cmd = "ZZZ01" }"#,
                    "song.compile: phrase '01': step 2: ",
                ),
                (
                    r#"D.phrases["02"].instrument = "bass""#,
                    "song.compile: phrase '02': unknown instrument 'bass'",
                ),
                (
                    r#"D.phrases["01"].steps[2] = { note = "E4", instrument = "bass" }"#,
                    "song.compile: phrase '01': step 2: unknown instrument 'bass'",
                ),
                (
                    r#"D.phrases["01"].steps[2] = { note = "E4", instrument = 2 }"#,
                    "song.compile: phrase '01': step 2: `instrument` must be an instrument's name, got a number",
                ),
                (
                    r#"D.chains["01"][2] = "03""#,
                    "song.compile: chain '01': entry 2: unknown phrase '03'",
                ),
                (
                    r#"D.chains["01"][2] = { phrase = "01", transpose = "up" }"#,
                    "song.compile: chain '01': entry 2: `transpose` must be a number",
                ),
                (
                    r#"D.rows[2] = { "01", "04" }"#,
                    "song.compile: row 2, track 2: unknown chain '04'",
                ),
                (
                    r#"D.rows[1][9] = "01""#,
                    "song.compile: row 1 has 9 tracks; a song has at most 8",
                ),
                (
                    r#"D.rows[1][2] = 5"#,
                    "song.compile: row 1, track 2: a cell is a chain's name or empty, got a number",
                ),
                (
                    r#"D.rows[2] = { "01", loop_back = "yes" }"#,
                    "song.compile: row 1: `loop_back` must be true or false, got a string",
                ),
                (
                    r#"D.rows[2] = { "01", loop_end = true }"#,
                    "song.compile: row 1: unknown key `loop_end`",
                ),
                (
                    r#"D.rows[2] = { loop_start = true }; D.rows[3] = { loop_back = true }"#,
                    "song.compile: row 2: the loop back to row 1 plays no chain",
                ),
                (
                    r#"D.loop = true"#,
                    "song.compile: `loop` is gone (ADR 0036): a row's `loop_back = true` loops \
                     the song; run `nekomata migrate` in the project to move its song files",
                ),
                (
                    r#"D.loop = false"#,
                    "song.compile: `loop` is gone (ADR 0036)",
                ),
            ] {
                let err = error_of(edit);
                assert!(err.contains(want), "{edit}: {err}");
            }
        }

        #[test]
        fn a_step_can_name_one_of_the_songs_instruments() {
            let _guard = lock_engine_for_test();
            let tune = compile(
                &mut game(),
                r#"
                D.instruments.bass = { shape = synth.ADSR }
                D.phrases["01"].steps[2] = { note = "E4", instrument = "bass" }
                "#,
            );
            crate::song_registry::stop_all();
            assert!(tune.is_ok(), "{tune:?}");
        }

        #[test]
        fn position_reports_each_tracks_row_entry_and_step() {
            let _guard = lock_engine_for_test();
            engine().install_part_renderers_for_test();
            crate::song_registry::stop_all();
            let mut game = game();
            let tune = compile(&mut game, "").unwrap();
            play(&mut game, tune);
            // A beat and a half: track 0 steps twice a beat, track 2 once.
            let _ = engine().render_for_test(48_000 + 24_000 + 100);
            assert_eq!(
                position(&mut game, tune, 0),
                [0, 0, 1],
                "the fourth step of two: wrapped"
            );
            assert_eq!(
                position(&mut game, tune, 1),
                [0],
                "an empty cell: the row alone"
            );
            assert_eq!(position(&mut game, tune, 2), [0, 0, 1]);
            crate::song_registry::stop_all();
            let _ = engine().render_for_test(512);
        }

        #[test]
        fn every_track_plays_the_same_row_and_a_shorter_chain_repeats_in_it() {
            let _guard = lock_engine_for_test();
            engine().install_part_renderers_for_test();
            crate::song_registry::stop_all();
            let mut game = game();
            // Track 0: a beat a phrase, two to a chain, on two rows. Track
            // 2: three beats a row, so every row lasts three.
            let tune = compile(
                &mut game,
                r#"
                D.chains["01"][2] = { phrase = "01", transpose = 12 }
                D.rows[2] = { "01", false, "02", loop_back = true }
                "#,
            )
            .unwrap();
            play(&mut game, tune);
            let _ = engine().render_for_test(2 * 48_000 + 24_000 + 100);
            assert_eq!(position(&mut game, tune, 0), [0, 0, 1], "row 1 again");
            assert_eq!(position(&mut game, tune, 2), [0, 0, 2]);
            let _ = engine().render_for_test(48_000);
            assert_eq!(position(&mut game, tune, 0), [1, 0, 1], "row 2 together");
            assert_eq!(position(&mut game, tune, 2), [1, 0, 0]);
            let _ = engine().render_for_test(3 * 48_000);
            assert_eq!(position(&mut game, tune, 0), [0, 0, 1], "back to row 1");
            crate::song_registry::stop_all();
            let _ = engine().render_for_test(512);
        }

        #[test]
        fn row_markers_are_accepted_on_a_rows_table() {
            let _guard = lock_engine_for_test();
            let tune = compile(
                &mut game(),
                r#"
                D.rows[1].loop_start = true
                D.rows[1].loop_back = false
                D.rows[2] = { "01", stop = true, loop_back = true }
                "#,
            );
            crate::song_registry::stop_all();
            assert!(tune.is_ok(), "{tune:?}");
        }

        #[test]
        fn a_song_is_on_its_start_row_from_play_before_the_mixer_has_it() {
            let _guard = lock_engine_for_test();
            crate::song_registry::stop_all();
            let mut game = game();
            let tune = compile(&mut game, r#"D.rows[2] = { "01", false, "02" }"#).unwrap();
            game.frame()
                .lua
                .load(format!("song.play({tune}, 1)"))
                .exec()
                .unwrap();
            let row: Option<u64> = game
                .frame()
                .lua
                .load(format!("return song.row({tune})"))
                .eval()
                .unwrap();
            assert_eq!(row, Some(1));
            assert_eq!(position(&mut game, tune, 0), [1, 0, 0]);
            crate::song_registry::stop_all();
            let _ = engine().render_for_test(512);
        }

        #[test]
        fn a_song_stops_after_its_last_row() {
            assert_eq!(
                rows_seen(&[r#""a""#, r#""a""#], "song.play(S)", &[], 3),
                [Some(0), Some(1), None]
            );
        }

        #[test]
        fn a_loop_back_goes_to_the_nearest_loop_start_above_it() {
            assert_eq!(
                rows_seen(
                    &[
                        r#""a""#,
                        r#""a", loop_start = true"#,
                        r#""a", loop_back = true"#
                    ],
                    "song.play(S)",
                    &[],
                    6
                ),
                [Some(0), Some(1), Some(2), Some(1), Some(2), Some(1)]
            );
        }

        #[test]
        fn a_loop_back_without_a_loop_start_goes_to_row_0() {
            assert_eq!(
                rows_seen(
                    &[r#""a""#, r#""a", loop_back = true"#, r#""a""#],
                    "song.play(S)",
                    &[],
                    5
                ),
                [Some(0), Some(1), Some(0), Some(1), Some(0)]
            );
        }

        #[test]
        fn a_stop_ends_the_song_at_its_rows_end() {
            assert_eq!(
                rows_seen(
                    &[r#""a""#, r#""a", stop = true"#, r#""a""#],
                    "song.play(S)",
                    &[],
                    4
                ),
                [Some(0), Some(1), None, None]
            );
        }

        #[test]
        fn several_loops_divide_a_song_into_sections() {
            // An intro, a loop of rows 1 and 2, then a loop of row 4 the
            // first never reaches.
            let rows = [
                r#""a""#,
                r#""a", loop_start = true"#,
                r#""a", loop_back = true"#,
                r#""a", loop_start = true, loop_back = true"#,
            ];
            assert_eq!(
                rows_seen(&rows, "song.play(S)", &[], 5),
                [Some(0), Some(1), Some(2), Some(1), Some(2)]
            );
        }

        #[test]
        fn position_on_an_empty_song_cell_gives_the_row_and_nothing_once_stopped() {
            let _guard = lock_engine_for_test();
            engine().install_part_renderers_for_test();
            crate::song_registry::stop_all();
            let mut game = game();
            // Row 1 lasts three beats; row 2 leaves track 2 empty.
            let tune = compile(&mut game, r#"D.rows[2] = { "01" }"#).unwrap();
            play(&mut game, tune);
            let _ = crate::song_registry::tests::run(3 * 48_000 + 100);
            assert_eq!(position(&mut game, tune, 0), [1, 0, 0]);
            assert_eq!(position(&mut game, tune, 2), [1], "row, nil, nil");
            let none: Vec<u64> = game
                .frame()
                .lua
                .load(format!(
                    "local r, e, s = song.position({tune}, 2) return {{ r, e == nil, s == nil }}"
                ))
                .eval::<Vec<LuaValue>>()
                .unwrap()
                .into_iter()
                .map(|v| match v {
                    LuaValue::Boolean(b) => u64::from(b),
                    LuaValue::Integer(i) => i as u64,
                    _ => 99,
                })
                .collect();
            assert_eq!(none, [1, 1, 1]);
            let _ = crate::song_registry::tests::run(48_000);
            assert_eq!(position(&mut game, tune, 0), Vec::<u64>::new(), "ended");
            assert_eq!(position(&mut game, tune, 2), Vec::<u64>::new());
            crate::song_registry::stop_all();
            let _ = engine().render_for_test(512);
        }

        /// What `song.row` gives in the middle of each of the first
        /// `beats` beats of a song of `rows` (each a Lua row table's
        /// insides; `"a"` is a chain of one beat, `"b"` of two), compiled
        /// as `S` and started by the Lua `start`. Each of `calls` is a beat
        /// and Lua run right after that beat's `song.row`.
        fn rows_seen(
            rows: &[&str],
            start: &str,
            calls: &[(usize, &str)],
            beats: usize,
        ) -> Vec<Option<u64>> {
            let _guard = lock_engine_for_test();
            engine().install_part_renderers_for_test();
            crate::song_registry::stop_all();
            let mut game = game();
            let rows: Vec<String> = rows.iter().map(|r| format!("{{ {r} }}")).collect();
            let lua = &game.frame().lua;
            lua.load(format!(
                r#"
                local rows = {{ {} }}
                S = song.compile({{
                  bpm = 60,
                  instruments = {{ lead = {{ shape = synth.ADSR }} }},
                  phrases = {{
                    a = {{ steps = "C4", steps_per_beat = 1, instrument = "lead" }},
                    b = {{ steps = "C4, -", steps_per_beat = 1, instrument = "lead" }},
                  }},
                  chains = {{ a = {{ "a" }}, b = {{ "b" }} }},
                  rows = rows,
                }})
                {start}
                "#,
                rows.join(", ")
            ))
            .exec()
            .unwrap();
            let mut seen = Vec::new();
            for beat in 0..beats {
                let _ = crate::song_registry::tests::run(24_000);
                let lua = &game.frame().lua;
                seen.push(lua.load("return song.row(S)").eval().unwrap());
                for (_, call) in calls.iter().filter(|(b, _)| *b == beat) {
                    lua.load(*call).exec().unwrap();
                }
                let _ = crate::song_registry::tests::run(24_000);
            }
            crate::song_registry::stop_all();
            let _ = engine().render_for_test(512);
            seen
        }

        const FOUR_ROWS: [&str; 4] = [r#""a""#, r#""a""#, r#""a""#, r#""a""#];

        #[test]
        fn play_starts_a_song_from_a_row_or_from_row_0() {
            assert_eq!(
                rows_seen(&FOUR_ROWS, "song.play(S, 2)", &[], 3),
                [Some(2), Some(3), None]
            );
            assert_eq!(
                rows_seen(&FOUR_ROWS, "song.play(S)", &[], 2),
                [Some(0), Some(1)]
            );
        }

        #[test]
        fn row_gives_the_songs_row_and_nothing_before_it_plays_or_once_it_has_stopped() {
            assert_eq!(
                rows_seen(&FOUR_ROWS, "", &[], 2),
                [None, None],
                "compiled, never played"
            );
            assert_eq!(
                rows_seen(&[r#""a""#, r#""a""#], "song.play(S)", &[], 3),
                [Some(0), Some(1), None]
            );
            assert_eq!(
                rows_seen(&FOUR_ROWS, "song.play(S)", &[(0, "song.stop(S)")], 2),
                [Some(0), None]
            );
        }

        #[test]
        fn jump_moves_play_to_its_row_at_the_rows_end() {
            let rows = [r#""b""#, r#""a""#, r#""a""#, r#""a""#];
            assert_eq!(
                rows_seen(&rows, "song.play(S)", &[(0, "song.jump(S, 3)")], 4),
                [Some(0), Some(0), Some(3), None]
            );
        }

        #[test]
        fn the_last_jump_before_the_rows_end_wins() {
            let rows = [r#""b""#, r#""a""#, r#""a""#, r#""a""#];
            let calls = [(0, "song.jump(S, 3)"), (1, "song.jump(S, 2)")];
            assert_eq!(
                rows_seen(&rows, "song.play(S)", &calls, 4),
                [Some(0), Some(0), Some(2), Some(3)]
            );
        }

        #[test]
        fn a_jump_wins_over_its_rows_loop_back_and_stop() {
            let rows = [r#""a""#, r#""a", loop_back = true, stop = true"#, r#""a""#];
            assert_eq!(
                rows_seen(&rows, "song.play(S, 1)", &[(0, "song.jump(S, 2)")], 3),
                [Some(1), Some(2), None]
            );
        }

        #[test]
        fn the_jumped_to_rows_markers_apply_after_it() {
            let rows = [
                r#""a""#,
                r#""a", loop_start = true"#,
                r#""a", loop_back = true"#,
                r#""a""#,
            ];
            assert_eq!(
                rows_seen(&rows, "song.play(S, 3)", &[(0, "song.jump(S, 2)")], 4),
                [Some(3), Some(2), Some(1), Some(2)]
            );
        }

        #[test]
        fn jump_does_nothing_on_a_song_that_is_not_playing() {
            // Before it plays, and after it has ended.
            let calls = [(0, "song.jump(S, 1)"), (2, "song.jump(S, 0)")];
            assert_eq!(
                rows_seen(
                    &[r#""a""#, r#""a""#],
                    "song.jump(S, 1) song.play(S)",
                    &calls,
                    4
                ),
                [Some(0), Some(1), None, None]
            );
        }

        #[test]
        fn a_row_the_song_does_not_have_is_an_error_naming_its_row_count() {
            let _guard = lock_engine_for_test();
            let mut game = game();
            for call in [
                "song.jump(S, 2)",
                "song.play(S) song.jump(S, 2)",
                "song.play(S, 2)",
            ] {
                let tune = compile(&mut game, r#"D.rows[2] = { "01" }"#).unwrap();
                let err = game
                    .frame()
                    .lua
                    .load(format!(
                        "S = {tune} local ok, err = pcall(function() {call} end) return err"
                    ))
                    .eval::<String>()
                    .unwrap();
                let name = if call.contains("jump") {
                    "jump"
                } else {
                    "play"
                };
                let want = format!("song.{name}: row 2 is past the song's 2 rows (0 to 1)");
                assert!(err.ends_with(&want), "{call}: {err}");
                assert!(err.contains(":1:"), "raised at the game's line: {err}");
                crate::song_registry::stop_all();
            }
            crate::song_registry::stop_all();
            let _ = engine().render_for_test(512);
        }

        #[test]
        fn a_reset_stops_every_song() {
            let _guard = lock_engine_for_test();
            engine().install_part_renderers_for_test();
            crate::song_registry::stop_all();
            let mut game = game();
            let tune = compile(&mut game, "").unwrap();
            play(&mut game, tune);
            let _ = engine().render_for_test(512);
            let sounding = || {
                engine()
                    .held_voices()
                    .iter()
                    .any(|(owner, _)| *owner == tune)
            };
            assert!(sounding(), "the song plays");

            assert!(game.reset());

            let _ = engine().render_for_test(512);
            assert!(!sounding(), "the song survives a reset");
            assert_eq!(
                crate::song_registry::position(crate::song::SongHandle::new(tune), 0),
                None
            );
            engine().post(Event::StopAll);
        }
    }

    /// **Reset** and pause-menu **menu items**, driven through the Game.
    mod reset_and_menu_items {
        use super::*;
        use crate::audio_engine::{Event, engine, lock_engine_for_test};

        #[test]
        fn a_reset_stops_every_voice() {
            let _guard = lock_engine_for_test();
            engine().post(Event::StopAll);
            let _ = engine().active_owners();

            let vfs = project(&[("main.lua", "function _init() end")]);
            let mut game = build(&vfs);
            game.frame()
                .lua
                .load("synth.sfx({ shape = synth.ADSR, sustain = 0.8 })")
                .exec()
                .unwrap();
            let _ = engine().active_owners();
            assert!(!engine().held_voices().is_empty(), "a voice is sounding");

            assert!(game.reset());

            let _ = engine().active_owners();
            assert_eq!(engine().held_voices(), vec![], "voices survive a reset");
        }

        #[test]
        fn a_reset_clears_a_ringing_reverb_tail() {
            let _guard = lock_engine_for_test();
            engine().install_part_renderers_for_test();
            engine().post(Event::StopAll);
            crate::song_registry::stop_all();
            let vfs = project(&[("main.lua", "function _init() end")]);
            let mut game = build(&vfs);
            let id: u32 = game
                .frame()
                .lua
                .load("return synth.sfx({ model = synth.VA, reverb = 1 })")
                .eval()
                .unwrap();
            engine().render_for_test(4_800);
            engine().post(Event::Stop { id });
            // The note has ended; its tail rings on.
            engine().render_for_test(2_400);
            let tail = engine().render_for_test(2_400);
            assert!(tail.iter().any(|s| *s != 0.0), "the reverb rings");

            assert!(game.reset());

            let after = engine().render_for_test(2_400);
            assert!(after.iter().all(|s| *s == 0.0), "the tail survives a reset");
        }

        #[test]
        fn a_reset_clears_the_delays_echoes() {
            let _guard = lock_engine_for_test();
            engine().install_part_renderers_for_test();
            engine().post(Event::StopAll);
            engine().post(Event::ClearSends);
            crate::song_registry::stop_all();
            let vfs = project(&[("main.lua", "function _init() end")]);
            let mut game = build(&vfs);
            let id: u32 = game
                .frame()
                .lua
                .load("return synth.sfx({ model = synth.VA, delay_send = 1 })")
                .eval()
                .unwrap();
            engine().render_for_test(4_800);
            engine().post(Event::Stop { id });
            // The note has ended; its first echo comes back 300 ms (the
            // default time) after it began.
            engine().render_for_test(9_600);
            let echo = engine().render_for_test(4_800);
            assert!(echo.iter().any(|s| *s != 0.0), "the delay echoes");

            assert!(game.reset());

            let after = engine().render_for_test(48_000);
            assert!(after.iter().all(|s| *s == 0.0), "an echo survives a reset");
        }

        #[test]
        fn an_exported_game_switches_spaces_from_lua() {
            use crate::spaces::test_support::{CAVE, cave, heard, project, test_mixer};
            let _guard = lock_engine_for_test();
            let dir = project(&[("sends/cave.lua", CAVE)]);
            let bundle = crate::bundle::Bundle::from_project(
                &dir.path().join("main.lua"),
                &mut crate::left_out::LeftOut::default(),
            )
            .unwrap();
            let mut bytes = Vec::new();
            bundle.serialize(&mut bytes).unwrap();
            let shipped =
                crate::bundle::Bundle::deserialize(&mut std::io::Cursor::new(bytes)).unwrap();
            let vfs: Rc<dyn VirtualFs> = Rc::new(crate::vfs::BundleBacked::new(shipped));

            let mixer = test_mixer();
            let link = EngineLink {
                spaces: crate::spaces::Spaces::shared(vfs.as_ref(), mixer),
                ..EngineLink::headless(crate::game_id::GameId::resolve(
                    Some("com.nekomata.test"),
                    None,
                    None,
                ))
            };
            let lua_vm = crate::config::declared_lua_vm(&vfs);
            let mut game = Game::build(&vfs, true, lua_vm, move |_| Ok(link)).unwrap();
            game.frame()
                .lua
                .load(r#"synth.space("cave")"#)
                .exec()
                .unwrap();
            assert_eq!(heard(mixer), cave());
        }

        #[test]
        fn synth_space_switches_the_projects_spaces_and_a_reset_goes_back_to_the_default() {
            use crate::sends::Sends;
            let _guard = lock_engine_for_test();
            let vfs = project(&[
                ("main.lua", "function _init() end"),
                ("sends/cave.lua", "return { delay = { time = 900 } }"),
            ]);
            let mixer: &'static crate::audio_engine::AudioEngine =
                Box::leak(crate::audio_engine::AudioEngine::new_for_test());
            let heard = || {
                mixer.render_for_test(1);
                mixer.sends_for_test()
            };
            let spaces = crate::spaces::Spaces::shared(vfs.as_ref(), mixer);
            let link = EngineLink {
                spaces,
                ..EngineLink::headless(crate::game_id::GameId::resolve(
                    Some("com.nekomata.test"),
                    None,
                    None,
                ))
            };
            let mut game = Game::build(
                &vfs,
                true,
                crate::config::declared_lua_vm(&vfs),
                move |_| Ok(link),
            )
            .unwrap();
            let run = |game: &mut Game, code: &str| game.frame().lua.load(code).exec();

            run(&mut game, r#"synth.space("cave")"#).unwrap();
            assert_eq!(heard().delay.time_ms, 900.0);

            let err = run(&mut game, r#"synth.space("nope")"#).unwrap_err();
            assert!(
                err.to_string()
                    .contains("synth.space: no space `nope`: there is no sends/nope.lua"),
                "{err}"
            );
            assert!(
                run(&mut game, "synth.space(3)").is_err(),
                "a space is named, not given as values"
            );
            assert!(
                run(&mut game, "synth.space({ delay = { time = 5 } })").is_err(),
                "Lua can't set raw values"
            );
            assert_eq!(
                heard().delay.time_ms,
                900.0,
                "a failed switch changes nothing"
            );

            run(&mut game, "synth.space()").unwrap();
            assert_eq!(heard(), Sends::default());

            run(&mut game, r#"synth.space("cave")"#).unwrap();
            assert!(game.reset());
            assert_eq!(
                heard(),
                Sends::default(),
                "a reset goes back to the default"
            );
        }

        /// A reset whose fresh build fails (here, the saved script now
        /// clobbers the `input` table the engine registers into) leaves the
        /// running game as it was and says why.
        #[cfg(desktop)]
        #[test]
        fn a_reset_that_fails_to_build_keeps_the_old_game_running() {
            let _audio = crate::audio_engine::lock_engine_for_test();
            let dir = tempfile::TempDir::new().unwrap();
            let main = dir.path().join("main.lua");
            std::fs::write(
                &main,
                "function _init() Score = 5 end\nfunction _update() Score = Score + 1 end",
            )
            .unwrap();
            let vfs: Rc<dyn VirtualFs> = Rc::new(crate::vfs::FsBacked::from_script_path(&main));
            let mut game = build(&vfs);
            game.frame().lua.load("Score = 7").exec().unwrap();

            std::fs::write(&main, "input = nil").unwrap();
            assert!(!game.reset(), "the reset reports it didn't run");

            let err = game.last_error().expect("the failure is the last error");
            assert!(err.starts_with("reset: "), "{err}");
            let score: i32 = game.frame().lua.load("return Score").eval().unwrap();
            assert_eq!(score, 7, "the old Lua state keeps running");
            let update = game
                .frame()
                .callbacks
                .update
                .clone()
                .expect("_update bound");
            update.call::<()>(()).unwrap();
            let score: i32 = game.frame().lua.load("return Score").eval().unwrap();
            assert_eq!(score, 8, "the old _update stays bound");
        }

        /// The discarded build registered a menu item before failing; its
        /// callback lives in a Lua state that is gone, so the item must
        /// not stay in the pause menu.
        #[cfg(desktop)]
        #[test]
        fn a_reset_that_fails_to_build_leaves_no_menu_items_behind() {
            let _audio = crate::audio_engine::lock_engine_for_test();
            let dir = tempfile::TempDir::new().unwrap();
            let main = dir.path().join("main.lua");
            std::fs::write(
                &main,
                r#"function _init() neko.menu_item("Old", function() end) end"#,
            )
            .unwrap();
            let vfs: Rc<dyn VirtualFs> = Rc::new(crate::vfs::FsBacked::from_script_path(&main));
            let mut game = build(&vfs);

            std::fs::write(
                &main,
                r#"neko.menu_item("New", function() end); input = nil"#,
            )
            .unwrap();
            assert!(!game.reset(), "the reset reports it didn't run");

            assert_eq!(
                crate::menu_items::snapshot_labels(&game.link().menu_items),
                Vec::<String>::new()
            );
        }

        #[test]
        fn a_reset_reruns_init_in_a_fresh_lua_state() {
            let _audio = crate::audio_engine::lock_engine_for_test();
            let vfs = project(&[("main.lua", "function _init() Inits = (Inits or 0) + 1 end")]);
            let mut game = build(&vfs);
            game.frame().lua.load("Leftover = true").exec().unwrap();

            assert!(game.reset());

            assert_eq!(game.last_error(), None);
            let (leftover, inits): (LuaValue, i32) = game
                .frame()
                .lua
                .load("return Leftover, Inits")
                .eval()
                .unwrap();
            assert!(leftover.is_nil(), "globals from the old run survive");
            assert_eq!(inits, 1);
        }

        /// A game whose player 1 joined from the keyboard with BTN1.
        fn game_with_player_one(vfs: &Rc<dyn VirtualFs>) -> Game {
            use sola_raylib::prelude::KeyboardKey::KEY_J;
            let game = build(vfs);
            let mut controls = crate::controller::ControllerFrame::default();
            controls.keys_down.insert(KEY_J);
            controls.keys_pressed.insert(KEY_J);
            game.link()
                .input
                .players
                .borrow_mut()
                .update(&crate::players::PlayersFrame {
                    controls: &controls,
                    bindings: &Default::default(),
                    history: &Default::default(),
                    overlay: &Default::default(),
                    paused: false,
                });
            game
        }

        #[test]
        fn reset_frees_the_player_numbers() {
            let _audio = crate::audio_engine::lock_engine_for_test();
            let vfs = project(&[("main.lua", "function _init() end")]);
            let mut game = game_with_player_one(&vfs);
            let joined = |game: &mut Game| -> bool {
                game.frame()
                    .lua
                    .load("return input.joined(1)")
                    .eval()
                    .unwrap()
            };
            assert!(joined(&mut game));
            assert!(game.reset());
            assert!(!joined(&mut game));
        }

        #[test]
        fn input_calls_read_one_player_or_anyone() {
            let vfs = project(&[("main.lua", "function _init() end")]);
            let mut game = game_with_player_one(&vfs);
            game.frame()
                .lua
                .load(
                    r#"
                    local B = input.BTN1
                    assert(input.pressed(B, 1) and input.held(B, 1))
                    assert(not input.released(B, 1))
                    assert(input.mapping_for(B, 1) == "J")
                    assert(input.last_source(1) == input.SOURCE_KEYBOARD)

                    -- Player 2 hasn't joined, and nil is anyone (the
                    -- snapshot, idle here).
                    assert(not input.joined(2))
                    assert(input.held(B, 2) == false)
                    assert(input.mapping_for(B, 2) == nil)
                    assert(input.last_source(2) == nil)
                    assert(input.trigger(1, 2) == 0)
                    local x, y = input.stick(1, 2)
                    assert(x == 0 and y == 0)
                    assert(input.held(B, nil) == false)

                    input.clear_players()
                    assert(not input.joined(1) and not input.held(B, 1))
                    "#,
                )
                .exec()
                .unwrap();
        }

        /// The manual's pattern for a game that runs in fixed steps: a
        /// press is kept until a step has used it, so one press is one
        /// jump, whether its frame runs no step or several.
        #[test]
        fn a_press_kept_for_the_next_step_is_one_jump_however_many_steps_its_frame_runs() {
            let vfs = project(&[(
                "main.lua",
                r#"
                function _init()
                  State = { clock = util.stepper(60), jump = false, steps = 0, jumps = 0 }
                end

                local function step()
                  State.steps = State.steps + 1
                  if State.jump then
                    State.jumps = State.jumps + 1
                    State.jump = false
                  end
                end

                function _update(dt)
                  if input.pressed(input.BTN1) then State.jump = true end
                  for _ = 1, State.clock:update(dt) do step() end
                end
                "#,
            )]);
            let mut game = build(&vfs);
            // Runs one frame and returns the steps and jumps so far.
            let mut frame = |dt: f64, pressed: bool| -> (i32, i32) {
                let btn1 = u32::from(pressed) << (input::ACTION_BTN1 - 1);
                game.link().input.state.set(input::InputState::for_test(
                    btn1,
                    btn1,
                    0,
                    input::InputSource::Keyboard,
                    input::GamepadFamily::Xbox,
                ));
                let frame = game.frame();
                let update = frame.callbacks.update.as_ref().unwrap();
                update.call::<()>(dt).unwrap();
                frame
                    .lua
                    .load("return State.steps, State.jumps")
                    .eval()
                    .unwrap()
            };

            assert_eq!(frame(0.005, true), (0, 0), "no step yet: the press waits");
            assert_eq!(frame(0.015, false), (1, 1), "the next step uses it");
            assert_eq!(frame(0.055, true), (4, 2), "three steps, one jump");
            assert_eq!(frame(0.05, false), (7, 2), "and it is used up");
        }

        #[test]
        fn a_bad_player_number_is_an_error_at_the_games_line() {
            let vfs = project(&[("main.lua", "function _init() end")]);
            let mut game = build(&vfs);
            for (call, says) in [
                (
                    "held(input.BTN1, 5)",
                    "#2 to 'input.held' (player 1 to 4 expected, got 5)",
                ),
                ("pressed(input.BTN1, 0)", "#2 to 'input.pressed'"),
                ("released(input.BTN1, 1.5)", "#2 to 'input.released'"),
                ("mapping_for(input.BTN1, -1)", "#2 to 'input.mapping_for'"),
                ("stick(1, 5)", "#2 to 'input.stick'"),
                ("stick(3, 1)", "#1 to 'input.stick' (1 or 2 expected"),
                ("trigger(1, 0/0)", "#2 to 'input.trigger'"),
                ("last_source(9)", "#1 to 'input.last_source'"),
                ("joined(0)", "#1 to 'input.joined'"),
                ("joined()", "#1 to 'input.joined' (number expected"),
            ] {
                let chunk = format!(
                    "local ok, e = pcall(function() local r = input.{call} return r end) return ok, e"
                );
                let (ok, err): (bool, String) = game
                    .frame()
                    .lua
                    .load(chunk)
                    .set_name("=game.lua")
                    .eval()
                    .unwrap();
                assert!(
                    !ok && err.contains(says) && err.starts_with("game.lua:1:"),
                    "{call}: {err}"
                );
            }
        }

        #[test]
        fn reset_clears_debug_rows_and_keeps_neko_debug() {
            let _audio = crate::audio_engine::lock_engine_for_test();
            let vfs = project(&[(
                "main.lua",
                r#"
                function _init()
                  HasDebug = neko.debug ~= nil
                  Leftover = neko.debug.get("x")
                  neko.debug.set("y", 2)
                end
                "#,
            )]);
            let mut game = build(&vfs);
            game.frame()
                .lua
                .load(r#"neko.debug.set("x", 1)"#)
                .exec()
                .unwrap();

            assert!(game.reset(), "the reset ran");
            assert!(game.last_error().is_none(), "{:?}", game.last_error());
            let (at_load, leftover): (bool, LuaValue) = game
                .frame()
                .lua
                .load("return HasDebug, Leftover")
                .eval()
                .unwrap();
            assert!(at_load, "neko.debug is there for _init after reset");
            assert!(leftover.is_nil(), "rows from the old run survive");
            assert_eq!(
                game.link().debug.borrow().overlay_lines(60, true),
                vec!["FPS: 60", "y: 2"],
                "only rows the new run set are drawn"
            );
        }

        /// A game that leaves a trace of every kind of script state a reset
        /// must wipe: a module global set at load, a global set in `_init`,
        /// a required module, a menu item and a running effect.
        fn stateful_project() -> Rc<dyn VirtualFs> {
            project(&[
                (
                    "main.lua",
                    r#"
                    Loads = (Loads or 0) + 1
                    Player = require("player")
                    function _init()
                      Inits = (Inits or 0) + 1
                      neko.menu_item("Title", function() end)
                    end
                    "#,
                ),
                ("player.lua", "return { hp = 3 }"),
            ])
        }

        #[test]
        fn reset_rebuilds_script_state_from_scratch() {
            let _audio = crate::audio_engine::lock_engine_for_test();
            let vfs = stateful_project();
            let mut game = build(&vfs);
            game.frame()
                .lua
                .load(r#"Leftover = true; package.loaded["stale"] = {}"#)
                .exec()
                .unwrap();

            assert!(game.reset(), "the reset ran");
            assert!(game.last_error().is_none(), "{:?}", game.last_error());
            let (leftover, stale, loads, inits, hp): (LuaValue, LuaValue, i32, i32, i32) = game
                .frame()
                .lua
                .load(r#"return Leftover, package.loaded["stale"], Loads, Inits, Player.hp"#)
                .eval()
                .unwrap();
            assert!(leftover.is_nil(), "globals from the old run survive");
            assert!(stale.is_nil(), "loaded modules from the old run survive");
            assert_eq!((loads, inits), (1, 1), "the chunk and _init run once");
            assert_eq!(hp, 3, "required modules load again");
        }

        /// A game that keeps its best score in memory, as most do: loaded in
        /// `_init`, written back by a later save. Each caller names its own
        /// save, since tests run side by side.
        #[cfg(desktop)]
        fn game_with_a_save(game_id: &'static str) -> Game {
            let vfs = project(&[(
                "main.lua",
                r#"
                function _init() State = neko.load() or { best = 0 } end
                function Save() neko.save(State) end
                "#,
            )]);
            let id = crate::game_id::GameId::resolve(Some(game_id), None, None);
            crate::save::write_save(&id, r#"{"best":900}"#).unwrap();
            let game = Game::build(
                &vfs,
                true,
                crate::config::declared_lua_vm(&vfs),
                move |_| Ok(EngineLink::headless(id)),
            )
            .unwrap();
            assert_eq!(best(&game), 900, "the game starts from its save");
            game
        }

        #[cfg(desktop)]
        fn best(game: &Game) -> i32 {
            game.lua.load("return State.best").eval().unwrap()
        }

        #[cfg(desktop)]
        #[test]
        fn clearing_the_save_resets_the_game_so_old_data_stays_gone() {
            let _audio = crate::audio_engine::lock_engine_for_test();
            let mut game = game_with_a_save("com.nekomata.test-clear-save");

            assert!(game.clear_save(), "the save was cleared");

            assert!(game.last_error().is_none(), "{:?}", game.last_error());
            assert_eq!(best(&game), 0, "the game starts as on its first run");
            game.lua.load("Save()").exec().unwrap();
            let saved: i32 = game.lua.load("return neko.load().best").eval().unwrap();
            assert_eq!(saved, 0, "a later save doesn't bring the old data back");

            crate::save::clear_save(&game.link().game_id).unwrap();
        }

        #[cfg(desktop)]
        #[test]
        fn a_clear_that_fails_leaves_the_game_running() {
            let mut game = game_with_a_save("com.nekomata.test-clear-save-fails");
            game.lua.load("State.best = 950").exec().unwrap();
            // A folder where the save file was: removing it as a file fails,
            // for root too.
            let path = crate::save::save_path(&game.link().game_id).unwrap();
            std::fs::remove_file(&path).unwrap();
            std::fs::create_dir(&path).unwrap();

            assert!(!game.clear_save(), "the clear reports it failed");
            assert_eq!(best(&game), 950, "the run goes on");

            std::fs::remove_dir(&path).unwrap();
        }

        #[test]
        fn reset_clears_menu_items_and_effects() {
            let _audio = crate::audio_engine::lock_engine_for_test();
            let vfs = stateful_project();
            let mut game = build(&vfs);
            game.frame().lua.load("effect.hitstop(10)").exec().unwrap();
            assert!(game.link().effects.borrow().frozen());

            assert!(game.reset(), "the reset ran");
            assert!(!game.link().effects.borrow().frozen(), "effects cleared");
            assert_eq!(
                crate::menu_items::snapshot_labels(&game.link().menu_items),
                vec!["Title"],
                "only the new _init's menu item is registered"
            );
        }

        #[test]
        fn a_game_asks_for_the_mouse_until_it_lets_go_or_resets() {
            let _audio = crate::audio_engine::lock_engine_for_test();
            let vfs = stateful_project();
            let mut game = build(&vfs);
            let grab = |game: &mut Game, lua: &str| {
                game.frame().lua.load(lua).exec().unwrap();
                game.link().input.grab_wanted.get()
            };
            assert!(grab(&mut game, "input.set_mouse_grabbed(true)"));
            // Nothing holds the mouse without a window.
            assert!(grab(&mut game, "assert(input.mouse_grabbed() == false)"));
            assert!(!grab(&mut game, "input.set_mouse_grabbed(false)"));

            assert!(grab(&mut game, "input.set_mouse_grabbed(true)"));
            assert!(game.reset(), "the reset ran");
            assert!(!game.link().input.grab_wanted.get(), "reset lets go");
        }

        #[test]
        fn a_game_reads_how_far_the_mouse_moved() {
            let vfs = stateful_project();
            let mut game = build(&vfs);
            let run = |game: &mut Game, lua: &str| game.frame().lua.load(lua).exec().unwrap();
            // Nothing moves without a window.
            run(
                &mut game,
                "local x, y = input.mouse_delta() assert(x == 0 and y == 0)",
            );

            let mut moved = game.link().input.state.get();
            moved.set_mouse_delta((0.25, -60.0));
            game.link().input.state.set(moved);
            run(
                &mut game,
                "local x, y = input.mouse_delta() assert(x == 0.25 and y == -60)",
            );
        }

        #[test]
        fn a_game_reads_whether_the_touch_overlay_is_visible() {
            let vfs = stateful_project();
            let mut game = build(&vfs);
            let is_visible = |game: &mut Game| -> bool {
                let lua = "return input.touch_overlay_visible()";
                game.frame().lua.load(lua).eval().unwrap()
            };
            assert!(!is_visible(&mut game), "no frame has shown it yet");

            game.link().input.touch_overlay_visible.set(true);
            assert!(is_visible(&mut game));
        }

        #[test]
        fn menu_item_with_an_existing_label_replaces_its_callback() {
            let vfs = project(&[(
                "main.lua",
                r#"
                function _init()
                  neko.menu_item("Mute", function() Picked = "old" end)
                  neko.menu_item("Mute", function() Picked = "new" end)
                end
                "#,
            )]);
            let mut game = build(&vfs);
            assert!(game.last_error().is_none(), "{:?}", game.last_error());
            assert_eq!(
                crate::menu_items::snapshot_labels(&game.link().menu_items),
                vec!["Mute"]
            );
            assert!(!game.fire_menu_item(0));
            let picked: String = game.frame().lua.load("return Picked").eval().unwrap();
            assert_eq!(picked, "new");
        }

        #[test]
        fn replaced_menu_item_keeps_its_position_and_new_labels_append() {
            let vfs = project(&[(
                "main.lua",
                r#"
                function _init()
                  neko.menu_item("Title", function() end)
                  neko.menu_item("Mute", function() end)
                  neko.menu_item("Title", function() end)
                  neko.menu_item("Retry", function() end)
                end
                "#,
            )]);
            let game = build(&vfs);
            assert!(game.last_error().is_none(), "{:?}", game.last_error());
            assert_eq!(
                crate::menu_items::snapshot_labels(&game.link().menu_items),
                vec!["Title", "Mute", "Retry"]
            );
        }

        /// Live reload re-runs every registration, so a game already at the
        /// cap must be able to register the same labels again.
        #[test]
        fn menu_item_replacement_is_allowed_at_the_cap() {
            let vfs = project(&[(
                "main.lua",
                r#"
                function _init()
                  for _ = 1, 2 do
                    neko.menu_item("A", function() end)
                    neko.menu_item("B", function() end)
                    neko.menu_item("C", function() end)
                  end
                end
                "#,
            )]);
            let game = build(&vfs);
            assert!(game.last_error().is_none(), "{:?}", game.last_error());
            assert_eq!(
                crate::menu_items::snapshot_labels(&game.link().menu_items),
                vec!["A", "B", "C"]
            );
        }

        #[test]
        fn reset_registers_every_api_again() {
            let _audio = crate::audio_engine::lock_engine_for_test();
            let vfs = project(&[(
                "main.lua",
                r#"
                function _init()
                  Apis = {}
                  for _, t in ipairs({
                    "gfx", "input", "sfx", "music", "synth", "song", "effect",
                    "neko", "util", "anim", "net",
                  }) do
                    if type(_G[t]) == "table" then table.insert(Apis, t) end
                  end
                end
                "#,
            )]);
            let mut game = build(&vfs);
            assert!(game.reset(), "the reset ran");
            assert!(game.last_error().is_none(), "{:?}", game.last_error());
            let apis: Vec<String> = game.frame().lua.load("return Apis").eval().unwrap();
            assert_eq!(apis.len(), 11, "missing after reset: {apis:?}");
        }

        const MENU: &str = r#"
            function _init()
              neko.menu_item("Stay", function() Picked = "stay"; return true end)
              neko.menu_item("Close", function() Picked = "close" end)
              neko.menu_item("Broken", function() error("menu boom") end)
            end
        "#;

        #[test]
        fn a_menu_callback_returning_true_keeps_the_menu_open() {
            let mut game = build(&project(&[("main.lua", MENU)]));
            assert!(game.fire_menu_item(0), "returning true keeps it open");
            let picked: String = game.frame().lua.load("return Picked").eval().unwrap();
            assert_eq!(picked, "stay");

            assert!(!game.fire_menu_item(1), "returning nothing closes it");
            let picked: String = game.frame().lua.load("return Picked").eval().unwrap();
            assert_eq!(picked, "close");
            assert_eq!(game.last_error(), None);
        }

        #[test]
        fn a_menu_callback_error_becomes_the_last_error_and_closes_the_menu() {
            let mut game = build(&project(&[("main.lua", MENU)]));
            assert!(!game.fire_menu_item(2), "a broken callback closes the menu");
            let err = game.last_error().expect("the callback error is recorded");
            assert!(err.starts_with("menu_item callback: "), "{err}");
            assert!(err.contains("menu boom"), "{err}");
        }

        /// A project on disk whose `main.lua` returns `config` from
        /// `_config`, so a test can edit it between build and reset.
        #[cfg(desktop)]
        fn config_project(dir: &tempfile::TempDir, config: &str) -> Rc<dyn VirtualFs> {
            let main = dir.path().join("main.lua");
            write_config(dir, config);
            Rc::new(crate::vfs::FsBacked::from_script_path(&main))
        }

        #[cfg(desktop)]
        fn write_config(dir: &tempfile::TempDir, config: &str) {
            let src =
                format!("function _config() return {{ {config} }} end\nfunction _init() end\n");
            std::fs::write(dir.path().join("main.lua"), src).unwrap();
        }

        /// Builds a game from `before`, saves `after`, resets, and returns
        /// the warnings the reset logged.
        #[cfg(desktop)]
        fn reset_warnings(before: &str, after: &str) -> Vec<String> {
            let _audio = lock_engine_for_test();
            let dir = tempfile::TempDir::new().unwrap();
            let mut game = build(&config_project(&dir, before));
            write_config(&dir, after);
            crate::msg::take_warnings();
            assert!(game.reset());
            crate::msg::take_warnings()
        }

        #[cfg(desktop)]
        #[test]
        fn a_reset_names_a_changed_config_field() {
            assert_eq!(
                reset_warnings("max_fps = 60", "max_fps = 30"),
                vec!["reset: _config changes apply on restart: max_fps"]
            );
        }

        #[cfg(desktop)]
        #[test]
        fn a_reset_names_changed_network_access() {
            assert_eq!(
                reset_warnings("", "network = true"),
                vec!["reset: _config changes apply on restart: network"]
            );
        }

        #[cfg(desktop)]
        #[test]
        fn a_reset_names_changed_default_bindings() {
            assert_eq!(
                reset_warnings(
                    r#"default_keys = { BTN1 = "I" }"#,
                    r#"default_keys = { BTN1 = "Z" }, default_pad = { L2 = "R2", R2 = "L2" }"#,
                ),
                vec!["reset: _config changes apply on restart: default_keys, default_pad"]
            );
        }

        #[cfg(desktop)]
        #[test]
        fn a_reset_names_changed_action_names() {
            assert_eq!(
                reset_warnings("", r#"action_names = { BTN1 = "Jump" }"#),
                vec!["reset: _config changes apply on restart: action_names"]
            );
        }

        #[cfg(desktop)]
        #[test]
        fn a_reset_names_every_changed_config_field_in_one_warning() {
            assert_eq!(
                reset_warnings(
                    r#"name = "Old", game_width = 320, max_fps = 60"#,
                    r#"name = "New", game_width = 256, max_fps = 60,
                       touch_buttons = { input.LEFT }, orientation = "portrait""#,
                ),
                vec![
                    "reset: _config changes apply on restart: \
                     name, game_width, touch_buttons, orientation"
                ]
            );
        }

        #[cfg(desktop)]
        #[test]
        fn a_reset_with_unchanged_config_warns_nothing() {
            assert_eq!(
                reset_warnings("max_fps = 30", "max_fps = 30"),
                Vec::<String>::new()
            );
        }

        #[cfg(desktop)]
        #[test]
        fn a_changed_lua_vm_has_only_its_own_notice() {
            assert_eq!(
                reset_warnings("", r#"lua_vm = "luajit""#),
                vec![
                    "_config names lua_vm = \"luajit\" but this session runs as \"lua55\"; \
                     restart to switch Lua VM"
                ]
            );
        }
    }
}
