//! The Lua engine bindings: the `input`, `sfx`, `music`, `synth`,
//! `pattern`, `effect`, save, image and other APIs whose closures share
//! engine handles (input snapshot, audio libraries, effects, image
//! index). They are registered once per game Lua state, outside any
//! frame, so `_init` and every callback can call them. The `_draw`-time
//! drawing closures live in the session, which re-registers them against
//! the render target each frame.

use super::{caught, fallible, fallible_at_caller, wrap};
use crate::assets::{MusicLibrary, SfxLibrary};
use crate::effect::Effects;
use crate::images::ImageIndex;
use crate::input;
use mlua::prelude::*;
use sola_raylib::prelude::*;
use std::rc::Rc;

/// Argument tuple for `gfx.spr_batch_ex`: `(idx, positions, flip_x,
/// flip_y, rotation_rad, tint_idx, alpha)`.
pub(crate) type SprBatchExArgs = (i32, LuaTable, bool, bool, f32, i32, f32);

/// The body shared by every `gfx.spr_batch` / `gfx.spr_batch_ex`
/// registration: copies `positions` into `buf`, calls `draw` for each
/// point when the table is valid, and leaves `buf` empty. Returns the
/// `(nil, err)` pair [`fallible`] expects, `err` naming the call `name`.
pub(crate) fn sprite_batch(
    name: &str,
    positions: &LuaTable,
    buf: &mut Vec<LuaValue>,
    mut draw: impl FnMut(f32, f32),
) -> LuaResult<(LuaValue, Option<String>)> {
    crate::sprite_batch::read_positions(positions, buf)?;
    let err = match crate::sprite_batch::points(name, buf) {
        Err(e) => Some(e),
        Ok(points) => {
            points.for_each(|(x, y)| draw(x, y));
            None
        }
    };
    buf.clear();
    Ok((LuaValue::Nil, err))
}

/// Installs `neko.measure_text(text, scale?, spacing?)` once at
/// session creation. `scale` defaults to 1 and `spacing` (the **letter
/// spacing**) to 0; it measures exactly what `gfx.text_ex` draws. The
/// closure captures a `&'static Font` so it's not tied to a per-frame
/// `lua.scope`; user Lua can call it from `_init` for layout-time
/// pre-measurement, or from `_update` / `_draw` for dynamic strings.
/// Returns two values: width and height in pixels.
pub(crate) fn register_nekomata_measure_text(lua: &Lua, font: &'static Font) -> LuaResult<()> {
    let neko: LuaTable = lua.globals().get("neko")?;
    let measure = lua.create_function(
        move |_, (s, scale, spacing): (LuaString, Option<f32>, Option<f32>)| {
            // `LuaString` + `to_string_lossy` instead of `s: String`: a
            // Lua string containing non-UTF-8 bytes (e.g. `string.char(200)`)
            // would otherwise fail mlua's FromLua conversion at the FFI
            // boundary, and that Err path crashes on Windows MSVC
            // (longjmp through Rust frames) like the wrap helper guards
            // against. Replacement chars render visibly so the issue is
            // discoverable rather than silent.
            let s = s.to_string_lossy();
            let size = crate::font::text_size(
                font.base_size(),
                scale.unwrap_or(1.0),
                spacing.unwrap_or(0.0),
            );
            let m = font.measure_text(&s, size.font_size, size.spacing);
            Ok((m.x as i32, m.y as i32))
        },
    )?;
    neko.set(
        "measure_text",
        wrap(
            lua,
            measure,
            "neko.measure_text",
            &["string", "number?", "number?"],
        )?,
    )?;
    Ok(())
}

/// Shared cells that bridge the Lua `input.*` closures to raylib state.
/// All four are `Rc`s so they can be captured by individual closures
/// while the session also retains them for the per-frame
/// sample/apply step. `Cell` is enough because Lua is single-threaded
/// and the values are `Copy`. Bundled into a struct so the session
/// only holds one field instead of four.
#[derive(Clone)]
pub(crate) struct InputBridge {
    /// Latest input snapshot. Refreshed at the top of every frame so
    /// `_update` and `_draw` see the same values.
    pub(crate) state: Rc<std::cell::Cell<input::InputState>>,
    /// Last visibility the user requested via `input.set_mouse_visible`.
    /// Read by `input.mouse_visible` so it reflects the latest
    /// request even before the session has applied it to raylib.
    pub(crate) cursor_visible: Rc<std::cell::Cell<bool>>,
    /// Set by `input.set_mouse_visible(v)` and consumed by the session
    /// at frame start. Deferring lets the closure stay safe (no
    /// `&mut RaylibHandle`) while still toggling actual raylib state
    /// before the first draw call sees the new visibility.
    pub(crate) pending_cursor: Rc<std::cell::Cell<Option<bool>>>,
}

impl InputBridge {
    pub(crate) fn new() -> Self {
        Self {
            state: Rc::new(std::cell::Cell::new(input::InputState::default())),
            cursor_visible: Rc::new(std::cell::Cell::new(true)),
            pending_cursor: Rc::new(std::cell::Cell::new(None)),
        }
    }
}

/// Installs the full `input.*` Lua surface (queries plus cursor
/// toggles) once at session startup. Closures read from / write to the
/// shared cells in `InputBridge`, so they're callable from `_init`,
/// `_update`, and `_draw` without per-frame `lua.scope` rewiring.
/// Registers `input.<name>(n)` for a stick or trigger: `read` picks
/// `n` = 1 (left) or 2 (right) from the snapshot, and any other `n`
/// raises a bad-argument error.
fn set_left_or_right<R: IntoLuaMulti + 'static>(
    lua: &Lua,
    input: &LuaTable,
    bridge: &InputBridge,
    name: &'static str,
    read: fn(&input::InputState, f64) -> Option<R>,
) -> LuaResult<()> {
    let s = Rc::clone(&bridge.state);
    let f = lua.create_function(move |_, n: f64| {
        caught(read(&s.get(), n).ok_or_else(|| {
            LuaError::RuntimeError(format!(
                "bad argument #1 to 'input.{name}' (1 or 2 expected, got {n})"
            ))
        }))
    })?;
    let f = fallible_at_caller(lua, f)?;
    input.set(name, wrap(lua, f, &format!("input.{name}"), &["number"])?)
}

pub(crate) fn register_input_api(lua: &Lua, bridge: &InputBridge) -> LuaResult<()> {
    let input: LuaTable = lua.globals().get("input")?;

    let s = Rc::clone(&bridge.state);
    let pressed = lua.create_function(move |_, action: u32| Ok(s.get().action_pressed(action)))?;
    input.set("pressed", wrap(lua, pressed, "input.pressed", &["u32"])?)?;

    let s = Rc::clone(&bridge.state);
    let held = lua.create_function(move |_, action: u32| Ok(s.get().action_down(action)))?;
    input.set("held", wrap(lua, held, "input.held", &["u32"])?)?;

    let s = Rc::clone(&bridge.state);
    let released =
        lua.create_function(move |_, action: u32| Ok(s.get().action_released(action)))?;
    input.set("released", wrap(lua, released, "input.released", &["u32"])?)?;

    let s = Rc::clone(&bridge.state);
    let mapping_for = lua.create_function(move |_, action: u32| {
        Ok(s.get().mapping_for(action).map(str::to_string))
    })?;
    input.set(
        "mapping_for",
        wrap(lua, mapping_for, "input.mapping_for", &["u32"])?,
    )?;

    let s = Rc::clone(&bridge.state);
    let last_source = lua.create_function(move |_, ()| Ok(s.get().last_source().as_str()))?;
    input.set(
        "last_source",
        wrap(lua, last_source, "input.last_source", &[])?,
    )?;

    set_left_or_right(lua, &input, bridge, "stick", input::InputState::stick)?;
    set_left_or_right(lua, &input, bridge, "trigger", input::InputState::trigger)?;

    let s = Rc::clone(&bridge.state);
    let mouse = lua.create_function(move |_, ()| Ok(s.get().mouse_position()))?;
    input.set("mouse", wrap(lua, mouse, "input.mouse", &[])?)?;

    let s = Rc::clone(&bridge.state);
    let mouse_over = lua.create_function(move |_, (x, y, w, h): (f32, f32, f32, f32)| {
        Ok(s.get().mouse_over(x, y, w, h))
    })?;
    input.set(
        "mouse_over",
        wrap(
            lua,
            mouse_over,
            "input.mouse_over",
            &["number", "number", "number", "number"],
        )?,
    )?;

    let s = Rc::clone(&bridge.state);
    let mouse_held =
        lua.create_function(move |_, button: u32| Ok(s.get().mouse_button_down(button)))?;
    input.set(
        "mouse_held",
        wrap(lua, mouse_held, "input.mouse_held", &["u32"])?,
    )?;

    let s = Rc::clone(&bridge.state);
    let mouse_pressed =
        lua.create_function(move |_, button: u32| Ok(s.get().mouse_button_pressed(button)))?;
    input.set(
        "mouse_pressed",
        wrap(lua, mouse_pressed, "input.mouse_pressed", &["u32"])?,
    )?;

    let s = Rc::clone(&bridge.state);
    let mouse_released =
        lua.create_function(move |_, button: u32| Ok(s.get().mouse_button_released(button)))?;
    input.set(
        "mouse_released",
        wrap(lua, mouse_released, "input.mouse_released", &["u32"])?,
    )?;

    let s = Rc::clone(&bridge.state);
    let mouse_scroll = lua.create_function(move |_, ()| Ok(s.get().mouse_scroll()))?;
    input.set(
        "mouse_scroll",
        wrap(lua, mouse_scroll, "input.mouse_scroll", &[])?,
    )?;

    let s = Rc::clone(&bridge.state);
    let key_held = lua.create_function(move |_, key: u32| Ok(s.get().key_held(key)))?;
    input.set("key_held", wrap(lua, key_held, "input.key_held", &["u32"])?)?;

    let s = Rc::clone(&bridge.state);
    let key_pressed = lua.create_function(move |_, key: u32| Ok(s.get().key_pressed(key)))?;
    input.set(
        "key_pressed",
        wrap(lua, key_pressed, "input.key_pressed", &["u32"])?,
    )?;

    let s = Rc::clone(&bridge.state);
    let key_released = lua.create_function(move |_, key: u32| Ok(s.get().key_released(key)))?;
    input.set(
        "key_released",
        wrap(lua, key_released, "input.key_released", &["u32"])?,
    )?;

    // Touch indices are plain numbers rather than `u32`, so an index
    // outside 1..MAX_TOUCHES (negative included) reads as no touch
    // instead of raising.
    let s = Rc::clone(&bridge.state);
    let touch = lua.create_function(move |lua, i: f64| match s.get().touch(i) {
        Some(pos) => pos.into_lua_multi(lua),
        None => Ok(LuaMultiValue::from_iter([LuaValue::Nil])),
    })?;
    input.set("touch", wrap(lua, touch, "input.touch", &["number"])?)?;

    let s = Rc::clone(&bridge.state);
    let touch_held = lua.create_function(move |_, i: f64| Ok(s.get().touch_held(i)))?;
    input.set(
        "touch_held",
        wrap(lua, touch_held, "input.touch_held", &["number"])?,
    )?;

    let s = Rc::clone(&bridge.state);
    let touch_pressed = lua.create_function(move |_, i: f64| Ok(s.get().touch_pressed(i)))?;
    input.set(
        "touch_pressed",
        wrap(lua, touch_pressed, "input.touch_pressed", &["number"])?,
    )?;

    let s = Rc::clone(&bridge.state);
    let touch_released = lua.create_function(move |_, i: f64| Ok(s.get().touch_released(i)))?;
    input.set(
        "touch_released",
        wrap(lua, touch_released, "input.touch_released", &["number"])?,
    )?;

    let cv = Rc::clone(&bridge.cursor_visible);
    let pc = Rc::clone(&bridge.pending_cursor);
    let set_visible = lua.create_function(move |_, visible: bool| {
        cv.set(visible);
        pc.set(Some(visible));
        Ok(())
    })?;
    input.set(
        "set_mouse_visible",
        wrap(lua, set_visible, "input.set_mouse_visible", &["boolean"])?,
    )?;

    let cv = Rc::clone(&bridge.cursor_visible);
    let is_visible = lua.create_function(move |_, ()| Ok(cv.get()))?;
    input.set(
        "mouse_visible",
        wrap(lua, is_visible, "input.mouse_visible", &[])?,
    )?;

    Ok(())
}

/// Installs `neko.toggle_fullscreen` and `neko.is_fullscreen`. The
/// shared `Rc<Cell<bool>>` mirrors `settings.fullscreen` so Lua reads
/// stay cheap and so a Lua-triggered toggle can defer the real flip
/// until the next frame start (the Lua closure has no `&mut`
/// RaylibHandle). The session compares the mirror against
/// `settings.fullscreen` once per frame and calls
/// `toggle_fullscreen()` on divergence.
pub(crate) fn register_fullscreen_api(
    lua: &Lua,
    state: &Rc<std::cell::Cell<bool>>,
) -> LuaResult<()> {
    let neko: LuaTable = lua.globals().get("neko")?;

    let s = Rc::clone(state);
    let toggle = lua.create_function(move |_, ()| {
        let next = !s.get();
        s.set(next);
        Ok(next)
    })?;
    neko.set(
        "toggle_fullscreen",
        wrap(lua, toggle, "neko.toggle_fullscreen", &[])?,
    )?;

    let s = Rc::clone(state);
    let is_fullscreen = lua.create_function(move |_, ()| Ok(s.get()))?;
    neko.set(
        "is_fullscreen",
        wrap(lua, is_fullscreen, "neko.is_fullscreen", &[])?,
    )?;

    Ok(())
}

/// Installs `neko.quit`. The Lua closure flips a shared
/// `Rc<Cell<bool>>` that the frame guard ORs with `should_quit` on the
/// next iteration, breaking out of the main loop the same way the
/// pause-menu Quit row and Shift+Esc do. On web the flag still flips
/// but the emscripten main loop owns lifetime, so the canvas freezes
/// on the last frame rather than tearing down the page; games that
/// need different behavior on web should gate with `neko.PLATFORM`.
pub(crate) fn register_quit_api(lua: &Lua, flag: &Rc<std::cell::Cell<bool>>) -> LuaResult<()> {
    let neko: LuaTable = lua.globals().get("neko")?;
    let f = Rc::clone(flag);
    let quit = lua.create_function(move |_, ()| {
        f.set(true);
        Ok(())
    })?;
    neko.set("quit", wrap(lua, quit, "neko.quit", &[])?)?;
    Ok(())
}

/// Installs `effect.hitstop` / `screen_shake` / `flash` / `slow_mo`
/// / `stop` once at session startup. Closures share an
/// `Rc<RefCell<Effects>>` with the session so writes from any
/// callback (`_init`, `_update`, `_draw`) land in the same per-frame
/// state.
pub(crate) fn register_effect_api(
    lua: &Lua,
    effects: &Rc<std::cell::RefCell<Effects>>,
) -> LuaResult<()> {
    let effect = lua.create_table()?;

    let e = Rc::clone(effects);
    let hitstop = lua.create_function(move |_, time: f32| {
        e.borrow_mut().hitstop(time);
        Ok(())
    })?;
    effect.set(
        "hitstop",
        wrap(lua, hitstop, "effect.hitstop", &["number"])?,
    )?;

    let e = Rc::clone(effects);
    let screen_shake = lua.create_function(move |_, (time, intensity): (f32, f32)| {
        e.borrow_mut().screen_shake(time, intensity);
        Ok(())
    })?;
    effect.set(
        "screen_shake",
        wrap(
            lua,
            screen_shake,
            "effect.screen_shake",
            &["number", "number"],
        )?,
    )?;

    let e = Rc::clone(effects);
    let flash = lua.create_function(move |_, (time, color_index): (f32, i32)| {
        e.borrow_mut().flash(time, color_index);
        Ok(())
    })?;
    effect.set(
        "flash",
        wrap(lua, flash, "effect.flash", &["number", "i32"])?,
    )?;

    let e = Rc::clone(effects);
    let slow_mo = lua.create_function(move |_, (time, scale): (f32, f32)| {
        e.borrow_mut().slow_mo(time, scale);
        Ok(())
    })?;
    effect.set(
        "slow_mo",
        wrap(lua, slow_mo, "effect.slow_mo", &["number", "number"])?,
    )?;

    let e = Rc::clone(effects);
    let stop = lua.create_function(move |_, ()| {
        e.borrow_mut().reset();
        Ok(())
    })?;
    effect.set("stop", wrap(lua, stop, "effect.stop", &[])?)?;

    lua.globals().set("effect", effect)?;
    Ok(())
}

/// Installs `sfx.play` / `play_ex` / `stop` / `stop_all` / `is_playing`
/// against a shared `SfxLibrary`.
/// The closures borrow the library on each call, so they work from
/// `_init`, `_update`, `_draw` or any other callback, and see the sounds
/// a live reload swaps in.
pub(crate) fn register_sfx_api(
    lua: &Lua,
    sfx: &Rc<std::cell::RefCell<SfxLibrary<'static>>>,
) -> LuaResult<()> {
    let sfx_tbl: LuaTable = lua.globals().get("sfx")?;

    let s = Rc::clone(sfx);
    let play = lua.create_function(move |_, name: LuaString| {
        s.borrow().play(&name.to_string_lossy());
        Ok(())
    })?;
    sfx_tbl.set("play", wrap(lua, play, "sfx.play", &["string"])?)?;

    let s = Rc::clone(sfx);
    let play_ex = lua.create_function(
        move |_, (name, volume, pitch, pan): (LuaString, f32, f32, f32)| {
            s.borrow()
                .play_with(&name.to_string_lossy(), volume, pitch, pan);
            Ok(())
        },
    )?;
    sfx_tbl.set(
        "play_ex",
        wrap(
            lua,
            play_ex,
            "sfx.play_ex",
            &["string", "number", "number", "number"],
        )?,
    )?;

    let s = Rc::clone(sfx);
    let stop = lua.create_function(move |_, name: LuaString| {
        s.borrow().stop(&name.to_string_lossy());
        Ok(())
    })?;
    sfx_tbl.set("stop", wrap(lua, stop, "sfx.stop", &["string"])?)?;

    let s = Rc::clone(sfx);
    let stop_all = lua.create_function(move |_, ()| {
        s.borrow().stop_all();
        Ok(())
    })?;
    sfx_tbl.set("stop_all", wrap(lua, stop_all, "sfx.stop_all", &[])?)?;

    let s = Rc::clone(sfx);
    let is_playing = lua.create_function(move |_, name: LuaString| {
        Ok(s.borrow().is_playing(&name.to_string_lossy()))
    })?;
    sfx_tbl.set(
        "is_playing",
        wrap(lua, is_playing, "sfx.is_playing", &["string"])?,
    )?;
    Ok(())
}

/// Installs `music.play` / `music.loop` / `music.stop` once at session
/// startup against a shared `MusicLibrary`. The closures `borrow_mut`
/// the library on each call, so they can be invoked from `_init` (e.g.
/// to start a title track before the first frame), `_update`, or any
/// other callback. Lua is single-threaded and no Lua callback recurses
/// into another, so the runtime borrow check stays satisfied.
pub(crate) fn register_music_api(
    lua: &Lua,
    music: &Rc<std::cell::RefCell<MusicLibrary<'static>>>,
) -> LuaResult<()> {
    let music_tbl: LuaTable = lua.globals().get("music")?;

    let m = Rc::clone(music);
    let play = lua.create_function(move |_, name: LuaString| {
        let name = name.to_string_lossy();
        m.borrow_mut().play(&name);
        Ok(())
    })?;
    music_tbl.set("play", wrap(lua, play, "music.play", &["string"])?)?;

    let m = Rc::clone(music);
    let loop_ = lua.create_function(move |_, name: LuaString| {
        let name = name.to_string_lossy();
        m.borrow_mut().loop_(&name);
        Ok(())
    })?;
    music_tbl.set("loop", wrap(lua, loop_, "music.loop", &["string"])?)?;

    let m = Rc::clone(music);
    let stop = lua.create_function(move |_, ()| {
        m.borrow_mut().stop();
        Ok(())
    })?;
    music_tbl.set("stop", wrap(lua, stop, "music.stop", &[])?)?;

    let m = Rc::clone(music);
    let play_ex = lua.create_function(
        move |_, (name, volume, pitch, pan, looping): (LuaString, f32, f32, f32, bool)| {
            let name = name.to_string_lossy();
            m.borrow_mut().play_with(&name, volume, pitch, pan, looping);
            Ok(())
        },
    )?;
    music_tbl.set(
        "play_ex",
        wrap(
            lua,
            play_ex,
            "music.play_ex",
            &["string", "number", "number", "number", "boolean"],
        )?,
    )?;

    let m = Rc::clone(music);
    let mutate = lua.create_function(move |_, (v, p, pan): (f32, f32, f32)| {
        m.borrow_mut().mutate(v, p, pan);
        Ok(())
    })?;
    music_tbl.set(
        "mutate",
        wrap(lua, mutate, "music.mutate", &["number", "number", "number"])?,
    )?;

    Ok(())
}

/// Installs the synthesized-sound API at session startup. The closures post
/// events to the `'static` `audio_engine`, so they're callable from any of
/// `_init`/`_update`/`_draw` with no per-frame borrow to scope. A voice is
/// started on one of two volume buses by the entry point used:
/// `synth.sfx(opts) -> id` (rides the Sfx slider) or `synth.music(opts) -> id`
/// (rides the Music slider); both take the same options and return a voice id
/// (AHD/DRUM one-shot, ADSR sustains until stop). The id-based controls are
/// bus-agnostic: `synth.stop(id)`, `synth.stop_all()`, `synth.set_freq`,
/// `synth.set_volume`.
pub(crate) fn register_synth_api(lua: &Lua) -> LuaResult<()> {
    use crate::audio_engine::{Bus, Event, engine};

    let synth_tbl: LuaTable = lua.globals().get("synth")?;

    let sfx = lua.create_function(|_, opts: LuaTable| {
        caught(
            crate::audio_engine::InstrumentOpts::from_lua_table(&opts).map(|opts| {
                let id = engine().next_id();
                engine().post(Event::NoteOn(opts.resolve(id, Bus::Sfx)));
                id
            }),
        )
    })?;
    let sfx = fallible_at_caller(lua, sfx)?;
    synth_tbl.set("sfx", wrap(lua, sfx, "synth.sfx", &["table"])?)?;

    let music = lua.create_function(|_, opts: LuaTable| {
        caught(
            crate::audio_engine::InstrumentOpts::from_lua_table(&opts).map(|opts| {
                let id = engine().next_id();
                engine().post(Event::NoteOn(opts.resolve(id, Bus::Music)));
                id
            }),
        )
    })?;
    let music = fallible_at_caller(lua, music)?;
    synth_tbl.set("music", wrap(lua, music, "synth.music", &["table"])?)?;

    let stop = lua.create_function(|_, id: u32| {
        engine().post(Event::Stop { id });
        Ok(())
    })?;
    synth_tbl.set("stop", wrap(lua, stop, "synth.stop", &["u32"])?)?;

    let stop_all = lua.create_function(|_, ()| {
        engine().post(Event::StopAll);
        Ok(())
    })?;
    synth_tbl.set("stop_all", wrap(lua, stop_all, "synth.stop_all", &[])?)?;

    // Live-update a sounding voice. freq glides click-free; volume swells.
    let set_freq = lua.create_function(|_, (id, freq_hz): (u32, f32)| {
        engine().post(Event::SetParam {
            id,
            freq_hz: Some(freq_hz),
            volume: None,
        });
        Ok(())
    })?;
    synth_tbl.set(
        "set_freq",
        wrap(lua, set_freq, "synth.set_freq", &["u32", "number"])?,
    )?;

    let set_volume = lua.create_function(|_, (id, volume): (u32, f32)| {
        engine().post(Event::SetParam {
            id,
            freq_hz: None,
            volume: Some(volume),
        });
        Ok(())
    })?;
    synth_tbl.set(
        "set_volume",
        wrap(lua, set_volume, "synth.set_volume", &["u32", "number"])?,
    )?;

    Ok(())
}

/// Installs the `pattern` namespace API for pattern-based sequencing.
///
/// - `pattern.compile(pattern, opts) -> handle` parses a single step string or
///   a table of named track step strings and returns a handle for playback.
///   Raises on invalid input.
/// - `pattern.play(handle)` starts playback of a compiled pattern.
/// - `pattern.stop(handle)` stops one pattern and releases its voices.
/// - `pattern.stop_all()` stops every pattern and releases their voices.
/// - `pattern.step(handle) -> n` returns the current shared step index for a
///   playing pattern, safe to poll every frame.
pub(crate) fn parse_token_table(
    token_tbl: &LuaTable,
    track_name: &str,
) -> LuaResult<Vec<crate::pattern::Step>> {
    parse_steps(token_tbl, &format!("pattern.compile: track '{track_name}'"))
}

/// Parses a token array of steps (a pattern track's or a phrase's), each
/// error starting with `place`, such as `pattern.compile: track 'lead'`.
pub(crate) fn parse_steps(
    token_tbl: &LuaTable,
    place: &str,
) -> LuaResult<Vec<crate::pattern::Step>> {
    use crate::pattern::{Step, StepParams, parse_note_token};
    use crate::step_command::StepCommand;

    let mut steps = Vec::new();
    for pair in token_tbl.pairs::<LuaValue, LuaValue>() {
        let (_idx, val) = pair?;
        let step_no = steps.len() + 1;
        let step = match val {
            LuaValue::String(s) => {
                let token = s.to_string_lossy();
                parse_note_token(&token)
                    .map_err(|e| LuaError::RuntimeError(format!("{place}: step {step_no}: {e}")))?
            }
            LuaValue::Table(override_tbl) => {
                let note_token: String = override_tbl.get("note").map_err(|e| {
                    LuaError::RuntimeError(format!(
                        "{place}: token-override table missing 'note' field: {e}"
                    ))
                })?;
                let base_step = parse_note_token(&note_token)
                    .map_err(|e| LuaError::RuntimeError(format!("{place}: step {step_no}: {e}")))?;

                // A step volume scales the patch volume, so only 0..=1 is
                // meaningful (ADR 0020).
                let volume = match override_tbl.get::<LuaValue>("volume")? {
                    LuaValue::Nil => None,
                    LuaValue::Integer(n) if (0..=1).contains(&n) => Some(n as f32),
                    LuaValue::Number(n) if (0.0..=1.0).contains(&n) => Some(n as f32),
                    other => {
                        let got = match other {
                            LuaValue::Integer(n) => n.to_string(),
                            LuaValue::Number(n) => n.to_string(),
                            _ => format!("a {}", other.type_name()),
                        };
                        return Err(LuaError::RuntimeError(format!(
                            "{place}: step {step_no}: volume must be a number from 0 to 1, got {got}"
                        )));
                    }
                };
                // The step slide is retired (ADR 0025): `PSL` glides now.
                if !matches!(override_tbl.get::<LuaValue>("slide")?, LuaValue::Nil) {
                    return Err(LuaError::RuntimeError(format!(
                        "{place}: step {step_no}: {}",
                        crate::pattern::SLIDE_RETIRED
                    )));
                }

                // A step command, checked against the kind of step it's on
                // (ADR 0023).
                let cmd = match override_tbl.get::<LuaValue>("cmd")? {
                    LuaValue::Nil => None,
                    LuaValue::String(text) => Some(
                        StepCommand::parse(&text.to_string_lossy(), base_step.kind()).map_err(
                            |e| LuaError::RuntimeError(format!("{place}: step {step_no}: {e}")),
                        )?,
                    ),
                    other => {
                        return Err(LuaError::RuntimeError(format!(
                            "{place}: step {step_no}: {}",
                            crate::step_command::non_string_error(match other {
                                LuaValue::Integer(_) | LuaValue::Number(_) => "number",
                                _ => other.type_name(),
                            })
                        )));
                    }
                };

                match base_step {
                    Step::Pitch(freq, _) => Step::Pitch(freq, StepParams { volume, cmd }),
                    Step::Rest { .. } => Step::Rest { cmd },
                    Step::Tie { .. } => Step::Tie { volume, cmd },
                }
            }
            _ => {
                return Err(LuaError::RuntimeError(format!(
                    "{place}: token must be a string or override table"
                )));
            }
        };
        steps.push(step);
    }

    if steps.is_empty() {
        return Err(LuaError::RuntimeError(format!(
            "{place} token table is empty"
        )));
    }

    Ok(steps)
}

/// The error for an `opts.order` that isn't a list of track names.
fn order_not_names() -> LuaError {
    LuaError::RuntimeError(format!(
        "pattern.compile: {}",
        crate::pattern::ORDER_NOT_NAMES
    ))
}

pub(crate) fn register_pattern_api(lua: &Lua) -> LuaResult<()> {
    use std::collections::BTreeMap;

    use crate::audio_engine::Bus;
    use crate::pattern::{
        compile_multi_track_pattern, compile_multi_track_pattern_with_steps, compile_pattern,
    };

    let pattern_tbl: LuaTable = lua.globals().get("pattern")?;

    fn compile_pattern_call(pattern: LuaValue, opts: LuaTable) -> LuaResult<u64> {
        let bpm: f32 = opts.get::<Option<f32>>("bpm")?.unwrap_or(120.0);
        let steps_per_beat: f32 = opts.get::<Option<f32>>("steps_per_beat")?.unwrap_or(4.0);
        let looping: bool = opts.get::<Option<bool>>("loop")?.unwrap_or(true);

        // Sequences always ride the music bus. For sfx-style event sounds, use
        // direct synth.sfx() calls instead of sequences.
        let bus = Bus::Music;

        let parse_patch =
            |patch_tbl_opt: Option<LuaTable>| -> LuaResult<crate::audio_engine::InstrumentOpts> {
                match patch_tbl_opt {
                    Some(t) => crate::audio_engine::InstrumentOpts::from_lua_table(&t),
                    None => Ok(crate::audio_engine::InstrumentOpts {
                        volume: Some(0.5),
                        // A sine: two-operator FM without modulation.
                        ..crate::audio_engine::PartOpts {
                            model: Some(crate::plaits::Model::Fm2 as i32),
                            timbre: Some(0.0),
                            attack_ms: Some(4.0),
                            hold_ms: Some(0.0),
                            decay_ms: Some(100.0),
                            sustain: Some(0.0),
                            release_ms: Some(10.0),
                            ..Default::default()
                        }
                        .into()
                    }),
                }
            };

        let compiled = match pattern {
            LuaValue::String(s) => {
                let pattern_string = s.to_string_lossy();
                if opts.contains_key("patch")? {
                    return Err(LuaError::RuntimeError(format!(
                        "pattern.compile: `opts.patch` is now `opts.instrument`; {}",
                        crate::audio_engine::MIGRATE_HINT
                    )));
                }
                let patch_tbl_opt: Option<LuaTable> = opts.get("instrument")?;
                let patch = parse_patch(patch_tbl_opt)?;
                compile_pattern(&pattern_string, bpm, steps_per_beat, patch, looping, bus)
            }
            LuaValue::Table(track_tbl) => {
                let mut string_tracks = BTreeMap::new();
                let mut step_tracks = BTreeMap::new();
                for pair in track_tbl.pairs::<LuaValue, LuaValue>() {
                    let (k, v) = pair?;
                    let key = match k {
                        LuaValue::String(s) => s.to_string_lossy().to_string(),
                        _ => {
                            return Err(LuaError::RuntimeError(
                                "pattern.compile: track names must be strings".to_string(),
                            ));
                        }
                    };
                    match v {
                        LuaValue::String(s) => {
                            string_tracks.insert(key, s.to_string_lossy().to_string());
                        }
                        LuaValue::Table(token_tbl) => {
                            let steps = parse_token_table(&token_tbl, &key)?;
                            step_tracks.insert(key, steps);
                        }
                        _ => {
                            return Err(LuaError::RuntimeError(format!(
                                "pattern.compile: track '{}' must be a step string or token table",
                                key
                            )));
                        }
                    }
                }

                if opts.contains_key("patches")? {
                    return Err(LuaError::RuntimeError(format!(
                        "pattern.compile: `opts.patches` is now `opts.instruments`; {}",
                        crate::audio_engine::MIGRATE_HINT
                    )));
                }
                let patches_tbl: Option<LuaTable> = opts.get("instruments")?;
                let patches_tbl = patches_tbl.ok_or_else(|| {
                    LuaError::RuntimeError(
                        "pattern.compile: multi-track patterns require opts.instruments"
                            .to_string(),
                    )
                })?;

                let mut patches = BTreeMap::new();
                for pair in patches_tbl.pairs::<LuaValue, LuaValue>() {
                    let (k, v) = pair?;
                    let key = match k {
                        LuaValue::String(s) => s.to_string_lossy().to_string(),
                        _ => {
                            return Err(LuaError::RuntimeError(
                                "pattern.compile: instrument names must be strings".to_string(),
                            ));
                        }
                    };
                    let patch_tbl = match v {
                        LuaValue::Table(t) => t,
                        _ => {
                            return Err(LuaError::RuntimeError(format!(
                                "pattern.compile: instrument '{}' must be a table",
                                key
                            )));
                        }
                    };
                    patches.insert(key, parse_patch(Some(patch_tbl))?);
                }

                let order = match opts.get::<LuaValue>("order")? {
                    LuaValue::Nil => None,
                    LuaValue::Table(list) => Some(
                        list.sequence_values::<LuaValue>()
                            .map(|name| match name? {
                                LuaValue::String(s) => Ok(s.to_string_lossy().to_string()),
                                _ => Err(order_not_names()),
                            })
                            .collect::<LuaResult<Vec<String>>>()?,
                    ),
                    _ => return Err(order_not_names()),
                };

                let compiled = if step_tracks.is_empty() {
                    compile_multi_track_pattern(
                        &string_tracks,
                        bpm,
                        steps_per_beat,
                        &patches,
                        looping,
                        bus,
                    )
                } else if string_tracks.is_empty() {
                    compile_multi_track_pattern_with_steps(
                        &step_tracks,
                        bpm,
                        steps_per_beat,
                        &patches,
                        looping,
                        bus,
                    )
                } else {
                    return Err(LuaError::RuntimeError(
                        "pattern.compile: cannot mix step strings and token tables in a single pattern"
                            .to_string(),
                    ));
                };
                compiled.and_then(|mut pattern| {
                    if let Some(order) = &order {
                        pattern.put_in_order(order)?;
                    }
                    Ok(pattern)
                })
            }
            _ => Err(crate::pattern::ParseError {
                message: "pattern.compile: pattern must be a string or table".to_string(),
            }),
        };

        match compiled {
            Ok(pattern) => {
                let handle = crate::pattern_registry::compile_and_add(pattern);
                Ok(handle.id())
            }
            Err(e) => Err(LuaError::RuntimeError(e.to_string())),
        }
    }
    let compile = lua.create_function(|_, (pattern, opts): (LuaValue, LuaTable)| {
        caught(compile_pattern_call(pattern, opts))
    })?;
    let compile = fallible_at_caller(lua, compile)?;
    pattern_tbl.set(
        "compile",
        wrap(lua, compile, "pattern.compile", &["any", "table"])?,
    )?;

    let play = lua.create_function(|_, id: u64| {
        let handle = crate::pattern::PatternHandle::new(id);
        crate::pattern_registry::play(handle);
        Ok(())
    })?;
    pattern_tbl.set("play", wrap(lua, play, "pattern.play", &["u64"])?)?;

    let stop = lua.create_function(|_, id: u64| {
        let handle = crate::pattern::PatternHandle::new(id);
        // The mixer releases its voices (ADR 0017).
        let _ = crate::pattern_registry::stop(handle);
        Ok(())
    })?;
    pattern_tbl.set("stop", wrap(lua, stop, "pattern.stop", &["u64"])?)?;

    let stop_all = lua.create_function(|_, ()| {
        let _ = crate::pattern_registry::stop_all();
        Ok(())
    })?;
    pattern_tbl.set("stop_all", wrap(lua, stop_all, "pattern.stop_all", &[])?)?;

    let step = lua.create_function(|_, id: u64| {
        let handle = crate::pattern::PatternHandle::new(id);
        Ok(crate::pattern_registry::current_step(handle) as u64)
    })?;
    pattern_tbl.set("step", wrap(lua, step, "pattern.step", &["u64"])?)?;

    Ok(())
}

/// Reads `song.compile`'s data table into a [`crate::song::SongSpec`]:
/// steps and instruments parse here, names resolve in
/// [`crate::song::compile`]. Each error names its place.
fn read_song(data: &LuaTable) -> LuaResult<crate::song::SongSpec> {
    use crate::song::{PhraseSpec, SongSpec};
    use std::collections::BTreeMap;

    fn fail(message: String) -> LuaError {
        LuaError::RuntimeError(format!("song.compile: {message}"))
    }
    /// The named entries of `data[field]`, a table keyed by name.
    fn named(data: &LuaTable, field: &str, what: &str) -> LuaResult<Vec<(String, LuaValue)>> {
        let tbl = match data.get::<LuaValue>(field)? {
            LuaValue::Nil => return Ok(Vec::new()),
            LuaValue::Table(t) => t,
            other => {
                return Err(fail(format!(
                    "`{field}` must be a table, got a {}",
                    other.type_name()
                )));
            }
        };
        tbl.pairs::<LuaValue, LuaValue>()
            .map(|pair| {
                let (k, v) = pair?;
                match k {
                    LuaValue::String(name) => Ok((name.to_string_lossy().to_string(), v)),
                    _ => Err(fail(format!("{what} names must be strings"))),
                }
            })
            .collect()
    }
    /// A step string or a token array of steps.
    fn steps(value: LuaValue, place: &str) -> LuaResult<Vec<crate::pattern::Step>> {
        match value {
            LuaValue::String(s) => crate::pattern::parse_step_string(&s.to_string_lossy())
                .map_err(|e| LuaError::RuntimeError(format!("{place}: {e}"))),
            LuaValue::Table(t) => parse_steps(&t, place),
            other => Err(LuaError::RuntimeError(format!(
                "{place}: `steps` must be a step string or token array, got a {}",
                other.type_name()
            ))),
        }
    }
    /// A Lua string, or `None` for nil, false and "".
    fn name_or_empty(value: LuaValue) -> Result<Option<String>, &'static str> {
        match value {
            LuaValue::Nil | LuaValue::Boolean(false) => Ok(None),
            LuaValue::String(s) if s.as_bytes().is_empty() => Ok(None),
            LuaValue::String(s) => Ok(Some(s.to_string_lossy().to_string())),
            LuaValue::Integer(_) | LuaValue::Number(_) => Err("number"),
            other => Err(other.type_name()),
        }
    }

    let mut instruments = BTreeMap::new();
    for (name, value) in named(data, "instruments", "instrument")? {
        let LuaValue::Table(t) = value else {
            return Err(fail(format!("instrument '{name}' must be a table")));
        };
        let opts = crate::audio_engine::InstrumentOpts::from_lua_table(&t)
            .map_err(|e| fail(format!("instrument '{name}': {e}")))?;
        instruments.insert(name, opts);
    }

    let mut phrases = BTreeMap::new();
    for (name, value) in named(data, "phrases", "phrase")? {
        let LuaValue::Table(t) = value else {
            return Err(fail(format!("phrase '{name}' must be a table")));
        };
        let place = format!("song.compile: phrase '{name}'");
        let instrument = name_or_empty(t.get("instrument")?).map_err(|got| {
            fail(format!(
                "phrase '{name}': `instrument` must be an instrument's name, got a {got}"
            ))
        })?;
        let steps_value: LuaValue = t.get("steps")?;
        // The steps written as tables can name an instrument (ADR 0028).
        let mut step_instruments = Vec::new();
        if let LuaValue::Table(steps_tbl) = &steps_value {
            for (i, pair) in steps_tbl.pairs::<LuaValue, LuaValue>().enumerate() {
                let LuaValue::Table(step) = pair?.1 else {
                    continue;
                };
                let named = name_or_empty(step.get("instrument")?).map_err(|got| {
                    fail(format!(
                        "phrase '{name}': step {}: `instrument` must be an instrument's name, got a {got}",
                        i + 1
                    ))
                })?;
                if let Some(instrument) = named {
                    step_instruments.push((i, instrument));
                }
            }
        }
        let spec = PhraseSpec {
            steps: steps(steps_value, &place)?,
            steps_per_beat: t.get::<Option<f32>>("steps_per_beat")?.unwrap_or(4.0),
            instrument,
            step_instruments,
        };
        phrases.insert(name, spec);
    }

    let mut chains = BTreeMap::new();
    for (name, value) in named(data, "chains", "chain")? {
        let LuaValue::Table(t) = value else {
            return Err(fail(format!("chain '{name}' must be a list of phrases")));
        };
        let mut entries = Vec::new();
        for (i, entry) in t.sequence_values::<LuaValue>().enumerate() {
            let place = || format!("chain '{name}': entry {}", i + 1);
            let (phrase, transpose) = match entry? {
                LuaValue::String(s) => (Some(s.to_string_lossy().to_string()), None),
                LuaValue::Table(e) => (
                    e.get::<Option<String>>("phrase")?,
                    e.get::<Option<f32>>("transpose")
                        .map_err(|_| fail(format!("{}: `transpose` must be a number", place())))?,
                ),
                _ => (None, None),
            };
            let Some(phrase) = phrase else {
                return Err(fail(format!(
                    "{}: an entry is a phrase's name or {{ phrase = name, transpose = n }}",
                    place()
                )));
            };
            entries.push(crate::song::EntrySpec {
                phrase,
                transpose: transpose.unwrap_or(0.0),
            });
        }
        chains.insert(name, entries);
    }

    let mut rows = Vec::new();
    if let Some(rows_tbl) = data.get::<Option<LuaTable>>("rows")? {
        for (r, row) in rows_tbl.sequence_values::<LuaValue>().enumerate() {
            let not_a_list = || fail(format!("row {} must be a list of chain names", r + 1));
            let LuaValue::Table(row) = row? else {
                return Err(not_a_list());
            };
            // A cell can be nil, so count to the last one written.
            let mut width = 0;
            for pair in row.pairs::<LuaValue, LuaValue>() {
                match pair?.0 {
                    LuaValue::Integer(i) if i >= 1 => width = width.max(i as usize),
                    _ => return Err(not_a_list()),
                }
            }
            let mut cells = Vec::with_capacity(width);
            for t in 1..=width {
                cells.push(name_or_empty(row.get(t)?).map_err(|got| {
                    fail(format!(
                        "row {}, track {t}: a cell is a chain's name or empty, got a {got}",
                        r + 1
                    ))
                })?);
            }
            rows.push(cells);
        }
    }

    Ok(SongSpec {
        bpm: data.get::<Option<f32>>("bpm")?.unwrap_or(120.0),
        looping: data.get::<Option<bool>>("loop")?.unwrap_or(true),
        instruments,
        phrases,
        chains,
        rows,
    })
}

/// Installs the `song` namespace (ADR 0028):
///
/// - `song.compile(data) -> handle` checks a song's data and returns a
///   handle for playback. Raises on anything that can't play, naming it.
/// - `song.play(handle)` starts a compiled song.
/// - `song.stop(handle)` stops one song and releases its voices.
/// - `song.stop_all()` stops every song and releases their voices.
/// - `song.position(handle, track) -> row, entry, step` where one track
///   is, safe to poll every frame; nothing for a silent track.
pub(crate) fn register_song_api(lua: &Lua) -> LuaResult<()> {
    let song_tbl: LuaTable = lua.globals().get("song")?;

    let compile = lua.create_function(|_, data: LuaTable| {
        caught(read_song(&data).and_then(|spec| {
            crate::song::compile(spec)
                .map(|song| crate::song_registry::add(song).id())
                .map_err(|e| LuaError::RuntimeError(format!("song.compile: {e}")))
        }))
    })?;
    let compile = fallible_at_caller(lua, compile)?;
    song_tbl.set("compile", wrap(lua, compile, "song.compile", &["table"])?)?;

    let play = lua.create_function(|_, id: u64| {
        crate::song_registry::play(crate::song::SongHandle::new(id));
        Ok(())
    })?;
    song_tbl.set("play", wrap(lua, play, "song.play", &["u64"])?)?;

    let stop = lua.create_function(|_, id: u64| {
        // The mixer releases its voices.
        crate::song_registry::stop(crate::song::SongHandle::new(id));
        Ok(())
    })?;
    song_tbl.set("stop", wrap(lua, stop, "song.stop", &["u64"])?)?;

    let stop_all = lua.create_function(|_, ()| {
        crate::song_registry::stop_all();
        Ok(())
    })?;
    song_tbl.set("stop_all", wrap(lua, stop_all, "song.stop_all", &[])?)?;

    // Nothing at all for a silent track, so `if song.position(s, t)` reads.
    let position = lua.create_function(|lua, (id, track): (u64, u64)| {
        Ok(
            match crate::song_registry::position(crate::song::SongHandle::new(id), track as usize) {
                Some(at) => (at.row, at.entry, at.step).into_lua_multi(lua)?,
                None => LuaMultiValue::new(),
            },
        )
    })?;
    song_tbl.set(
        "position",
        wrap(lua, position, "song.position", &["u64", "u64"])?,
    )?;

    Ok(())
}

/// Installs `neko.save(t)` and `neko.load()` against the resolved
/// `game_id`. Resolution happens once at session creation via
/// `GameId::resolve` (preferring `_config().game_id`, falling back to
/// the project name, then a bundle-hash sentinel), so games that don't
/// set `game_id` still get stable per-game persistence instead of an
/// error. The closures each take their own `GameId` clone because
/// mlua requires `'static` captures.
pub(crate) fn register_save_api(lua: &Lua, game_id: crate::game_id::GameId) -> LuaResult<()> {
    let neko: LuaTable = lua.globals().get("neko")?;

    let id_for_save = game_id.clone();
    let save = lua.create_function(move |lua, value: mlua::Value| {
        caught(crate::save::lua_to_json(lua, value).and_then(|json| {
            crate::save::write_save(&id_for_save, &json)
                .map_err(|e| mlua::Error::external(format!("neko.save: write: {e}")))
        }))
    })?;
    let save = fallible_at_caller(lua, save)?;
    neko.set("save", wrap(lua, save, "neko.save", &["table"])?)?;

    let id_for_load = game_id;
    let load = lua.create_function(move |lua, ()| {
        caught(match crate::save::read_save(&id_for_load) {
            Ok(None) => Ok(mlua::Value::Nil),
            Ok(Some(s)) => crate::save::json_to_lua(lua, &s),
            Err(e) => Err(mlua::Error::external(format!("neko.load: read: {e}"))),
        })
    })?;
    let load = fallible_at_caller(lua, load)?;
    neko.set("load", wrap(lua, load, "neko.load", &[])?)?;

    Ok(())
}

/// Registers `gfx.img_size` / `gfx.has_img`, which answer from the
/// image index, plus the four `gfx.img*` draw calls as no-ops. The draw
/// calls only draw inside `_draw`, which re-registers them against the
/// render target each frame; elsewhere (`_init`, the game builder) they
/// do nothing, like drawing a missing image.
pub(crate) fn register_image_api(
    lua: &Lua,
    images: &Rc<std::cell::RefCell<ImageIndex>>,
) -> LuaResult<()> {
    let gfx: LuaTable = lua.globals().get("gfx")?;
    let index = images.clone();
    let img_size = lua.create_function(move |_, name: LuaString| {
        Ok(match index.borrow().size(&name.to_string_lossy()) {
            Some((w, h)) => (Some(w), Some(h)),
            None => (None, None),
        })
    })?;
    gfx.set(
        "img_size",
        wrap(lua, img_size, "gfx.img_size", GFX_IMG_SIZE_ARGS)?,
    )?;
    let index = images.clone();
    let has_img = lua.create_function(move |_, name: LuaString| {
        Ok(index.borrow().size(&name.to_string_lossy()).is_some())
    })?;
    gfx.set(
        "has_img",
        wrap(lua, has_img, "gfx.has_img", GFX_IMG_SIZE_ARGS)?,
    )?;
    let noop = lua.create_function(|_, _: LuaMultiValue| Ok(()))?;
    gfx.set("img", wrap(lua, noop.clone(), "gfx.img", GFX_IMG_ARGS)?)?;
    gfx.set(
        "img_ex",
        wrap(lua, noop.clone(), "gfx.img_ex", GFX_IMG_EX_ARGS)?,
    )?;
    gfx.set(
        "img_sspr",
        wrap(lua, noop.clone(), "gfx.img_sspr", GFX_IMG_SSPR_ARGS)?,
    )?;
    gfx.set(
        "img_sspr_ex",
        wrap(lua, noop, "gfx.img_sspr_ex", GFX_IMG_SSPR_EX_ARGS)?,
    )?;
    Ok(())
}

/// Registers `gfx.spr_batch` and `gfx.spr_batch_ex` for outside
/// `_draw`, where they draw nothing (`_draw` re-registers them against
/// the render target each frame). It still checks `positions`, so a
/// bad table raises the same error wherever it is called.
pub(crate) fn register_sprite_batch_api(lua: &Lua) -> LuaResult<()> {
    let gfx: LuaTable = lua.globals().get("gfx")?;
    let spr_batch = lua.create_function(|_, (_idx, positions): (i32, LuaTable)| {
        sprite_batch("gfx.spr_batch", &positions, &mut Vec::new(), |_, _| {})
    })?;
    let spr_batch = fallible(lua, spr_batch)?;
    gfx.set(
        "spr_batch",
        wrap(lua, spr_batch, "gfx.spr_batch", GFX_SPR_BATCH_ARGS)?,
    )?;
    let spr_batch_ex = lua.create_function(|_, args: SprBatchExArgs| {
        sprite_batch("gfx.spr_batch_ex", &args.1, &mut Vec::new(), |_, _| {})
    })?;
    let spr_batch_ex = fallible(lua, spr_batch_ex)?;
    gfx.set(
        "spr_batch_ex",
        wrap(lua, spr_batch_ex, "gfx.spr_batch_ex", GFX_SPR_BATCH_EX_ARGS)?,
    )
}

/// `wrap` argument types for `gfx.spr_batch(index, positions)`.
pub(crate) const GFX_SPR_BATCH_ARGS: &[&str] = &["i32", "table"];
/// `wrap` argument types for `gfx.spr_batch_ex(index, positions, flip_x,
/// flip_y, rotation, tint, alpha)`: all seven required, per the `_ex`
/// convention.
pub(crate) const GFX_SPR_BATCH_EX_ARGS: &[&str] = &[
    "i32", "table", "boolean", "boolean", "number", "i32", "number",
];
/// `wrap` argument types for `gfx.img_size(name)` / `gfx.has_img(name)`.
pub(crate) const GFX_IMG_SIZE_ARGS: &[&str] = &["string"];
/// `wrap` argument types for `gfx.img(name, x, y, alpha?)`.
pub(crate) const GFX_IMG_ARGS: &[&str] = &["string", "number", "number", "number?"];
/// `wrap` argument types for `gfx.img_ex(name, x, y, flip_x, flip_y,
/// rotation, tint, alpha)`.
pub(crate) const GFX_IMG_EX_ARGS: &[&str] = &[
    "string", "number", "number", "boolean", "boolean", "number", "i32", "number",
];
/// `wrap` argument types for `gfx.img_sspr(name, sx, sy, sw, sh, dx, dy,
/// alpha?)`.
pub(crate) const GFX_IMG_SSPR_ARGS: &[&str] = &[
    "string", "number", "number", "number", "number", "number", "number", "number?",
];
/// `wrap` argument types for `gfx.img_sspr_ex(name, sx, sy, sw, sh, dx,
/// dy, dw, dh, flip_x, flip_y, rotation, tint, alpha)`.
pub(crate) const GFX_IMG_SSPR_EX_ARGS: &[&str] = &[
    "string", "number", "number", "number", "number", "number", "number", "number", "number",
    "boolean", "boolean", "number", "i32", "number",
];
