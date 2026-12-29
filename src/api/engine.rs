//! The Lua engine bindings: the `input`, `music`, `synth`, `song`,
//! `effect`, save, image and other APIs whose closures share engine
//! handles (input snapshot, music library, sample bank, effects, image
//! index). They are registered once per game Lua state, outside any
//! frame, so `_init` and every callback can call them. The `_draw`-time
//! drawing closures live in the session, which re-registers them against
//! the render target each frame.

use super::{caught, fallible, fallible_at_caller, wrap};
use crate::assets::MusicLibrary;
use crate::controller::Analog;
use crate::effect::Effects;
use crate::images::ImageIndex;
use crate::input;
use crate::players::{MAX_PLAYERS, PlayerInput, Players};
use crate::tri_batch::{Options, read_options, read_triangles};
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

/// Argument tuple for `gfx.tri_batch`: `(triangles, options?)`.
pub(crate) type TriBatchArgs = (LuaTable, Option<LuaTable>);

/// The body shared by every `gfx.tri_batch` registration: reads both
/// arguments, `triangles` into `buf`, and calls `draw` once when they are
/// right and there is a triangle. Returns the error's message, or `None`:
/// the first value [`fallible_at_caller`] looks at.
pub(crate) fn tri_batch(
    lua: &Lua,
    triangles: &LuaTable,
    options: Option<&LuaTable>,
    buf: &mut Vec<f32>,
    draw: impl FnOnce(Options, &[f32]),
) -> Option<String> {
    let options = match read_options(options) {
        Ok(options) => options,
        Err(e) => return Some(e),
    };
    if let Err(e) = read_triangles(lua, triangles, buf) {
        return Some(e);
    }
    if !buf.is_empty() {
        draw(options, buf);
    }
    None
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
        move |_, (s, scale, spacing): (LuaValue, Option<f32>, Option<f32>)| {
            // `LuaValue` + `text_arg` instead of `s: String`: a
            // Lua string containing non-UTF-8 bytes (e.g. `string.char(200)`)
            // would otherwise fail mlua's FromLua conversion at the FFI
            // boundary, and that Err path crashes on Windows MSVC
            // (longjmp through Rust frames) like the wrap helper guards
            // against. Replacement chars render visibly so the issue is
            // discoverable rather than silent.
            let s = crate::api::text_arg(&s);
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
/// All are `Rc`s so they can be captured by individual closures
/// while the session also retains them for the per-frame
/// sample/apply step. `Cell` is enough for the `Copy` values because Lua
/// is single-threaded. Bundled into a struct so the session only holds
/// one field.
#[derive(Clone)]
pub(crate) struct InputBridge {
    /// Latest input snapshot. Refreshed at the top of every frame so
    /// `_update` and `_draw` see the same values.
    pub(crate) state: Rc<std::cell::Cell<input::InputState>>,
    /// The joined players and their input, refreshed with `state`.
    pub(crate) players: Rc<std::cell::RefCell<Players>>,
    /// Last visibility the user requested via `input.set_mouse_visible`.
    /// Read by `input.mouse_visible` so it reflects the latest
    /// request even before the session has applied it to raylib.
    pub(crate) cursor_visible: Rc<std::cell::Cell<bool>>,
    /// Set by `input.set_mouse_visible(v)` and consumed by the session
    /// at frame start. Deferring lets the closure stay safe (no
    /// `&mut RaylibHandle`) while still toggling actual raylib state
    /// before the first draw call sees the new visibility.
    pub(crate) pending_cursor: Rc<std::cell::Cell<Option<bool>>>,
    /// Whether the game asked for the mouse with `input.set_mouse_grabbed`.
    /// The session holds it only while the game is being played.
    pub(crate) grab_wanted: Rc<std::cell::Cell<bool>>,
    /// Whether the mouse is held this frame. Read by `input.mouse_grabbed`.
    pub(crate) grabbed: Rc<std::cell::Cell<bool>>,
}

impl InputBridge {
    pub(crate) fn new() -> Self {
        Self {
            state: Rc::new(std::cell::Cell::new(input::InputState::default())),
            players: Rc::default(),
            cursor_visible: Rc::new(std::cell::Cell::new(true)),
            pending_cursor: Rc::new(std::cell::Cell::new(None)),
            grab_wanted: Rc::default(),
            grabbed: Rc::default(),
        }
    }
}

/// The **player** a call names as its argument `index`, or `None` when it
/// left it out (or passed `nil`): anyone. Anything but a whole number in
/// `1..=MAX_PLAYERS` is a bad-argument error.
fn player_arg(name: &str, index: usize, player: Option<f64>) -> LuaResult<Option<usize>> {
    let Some(p) = player else { return Ok(None) };
    if p.fract() == 0.0 && (1.0..=MAX_PLAYERS as f64).contains(&p) {
        return Ok(Some(p as usize));
    }
    Err(LuaError::RuntimeError(format!(
        "bad argument #{index} to 'input.{name}' (player 1 to {MAX_PLAYERS} expected, got {p})"
    )))
}

/// Registers `input.<name>(action, player?)`: `anyone` reads the snapshot
/// of every device, `one` a joined player. A player who hasn't joined
/// reads `R`'s default.
fn set_action_read<R: IntoLuaMulti + Default + 'static>(
    lua: &Lua,
    input: &LuaTable,
    bridge: &InputBridge,
    name: &'static str,
    anyone: fn(&input::InputState, u32) -> R,
    one: fn(&PlayerInput, u32) -> R,
) -> LuaResult<()> {
    let s = Rc::clone(&bridge.state);
    let players = Rc::clone(&bridge.players);
    let f = lua.create_function(move |_, (action, player): (u32, Option<f64>)| {
        caught(player_arg(name, 2, player).map(|player| {
            match player {
                None => anyone(&s.get(), action),
                Some(p) => players
                    .borrow()
                    .get(p)
                    .map_or_else(R::default, |i| one(i, action)),
            }
        }))
    })?;
    let f = fallible_at_caller(lua, f)?;
    let types = &["u32", "number?"];
    input.set(name, wrap(lua, f, &format!("input.{name}"), types)?)
}

/// Registers `input.<name>(n, player?)` for a stick or trigger: `anyone`
/// and `one` pick `n` = 1 (left) or 2 (right), and any other `n` raises a
/// bad-argument error, joined player or not.
fn set_left_or_right<R: IntoLuaMulti + 'static>(
    lua: &Lua,
    input: &LuaTable,
    bridge: &InputBridge,
    name: &'static str,
    anyone: fn(&input::InputState, f64) -> Option<R>,
    one: fn(&Analog, f64) -> Option<R>,
) -> LuaResult<()> {
    let s = Rc::clone(&bridge.state);
    let players = Rc::clone(&bridge.players);
    let f = lua.create_function(move |_, (n, player): (f64, Option<f64>)| {
        let read = || {
            let value = match player_arg(name, 2, player)? {
                None => anyone(&s.get(), n),
                Some(p) => {
                    let analog = players.borrow().get(p).map(|i| i.analog);
                    one(&analog.unwrap_or_default(), n)
                }
            };
            value.ok_or_else(|| {
                LuaError::RuntimeError(format!(
                    "bad argument #1 to 'input.{name}' (1 or 2 expected, got {n})"
                ))
            })
        };
        caught(read())
    })?;
    let f = fallible_at_caller(lua, f)?;
    let types = &["number", "number?"];
    input.set(name, wrap(lua, f, &format!("input.{name}"), types)?)
}

/// Registers what is about the players themselves: `input.joined`,
/// `input.clear_players` and `input.last_source`.
fn register_player_api(lua: &Lua, input: &LuaTable, bridge: &InputBridge) -> LuaResult<()> {
    let s = Rc::clone(&bridge.state);
    let players = Rc::clone(&bridge.players);
    let last_source = lua.create_function(move |_, player: Option<f64>| {
        caught(
            player_arg("last_source", 1, player).map(|player| match player {
                None => Some(s.get().last_source().as_str()),
                Some(p) => players.borrow().get(p).map(|i| i.source.as_str()),
            }),
        )
    })?;
    let last_source = fallible_at_caller(lua, last_source)?;
    input.set(
        "last_source",
        wrap(lua, last_source, "input.last_source", &["number?"])?,
    )?;

    let players = Rc::clone(&bridge.players);
    let joined = lua.create_function(move |_, player: f64| {
        caught(
            player_arg("joined", 1, Some(player))
                .map(|p| p.is_some_and(|p| players.borrow().get(p).is_some())),
        )
    })?;
    let joined = fallible_at_caller(lua, joined)?;
    input.set("joined", wrap(lua, joined, "input.joined", &["number"])?)?;

    let players = Rc::clone(&bridge.players);
    let clear = lua.create_function(move |_, ()| {
        players.borrow_mut().clear();
        Ok(())
    })?;
    input.set(
        "clear_players",
        wrap(lua, clear, "input.clear_players", &[])?,
    )
}

/// Installs the full `input.*` Lua surface (queries plus cursor
/// toggles) once at session startup. Closures read from / write to the
/// shared cells in `InputBridge`, so they're callable from `_init`,
/// `_update`, and `_draw` without per-frame `lua.scope` rewiring.
pub(crate) fn register_input_api(lua: &Lua, bridge: &InputBridge) -> LuaResult<()> {
    use input::InputState;
    let input: LuaTable = lua.globals().get("input")?;

    set_action_read(
        lua,
        &input,
        bridge,
        "pressed",
        InputState::action_pressed,
        |i, action| i.actions.pressed(action),
    )?;
    set_action_read(
        lua,
        &input,
        bridge,
        "held",
        InputState::action_down,
        |i, action| i.actions.down(action),
    )?;
    set_action_read(
        lua,
        &input,
        bridge,
        "released",
        InputState::action_released,
        |i, action| i.actions.released(action),
    )?;
    set_action_read(
        lua,
        &input,
        bridge,
        "mapping_for",
        InputState::mapping_for,
        PlayerInput::mapping_for,
    )?;
    set_left_or_right(
        lua,
        &input,
        bridge,
        "stick",
        InputState::stick,
        Analog::stick,
    )?;
    set_left_or_right(
        lua,
        &input,
        bridge,
        "trigger",
        InputState::trigger,
        Analog::trigger,
    )?;
    register_player_api(lua, &input, bridge)?;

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

    let wanted = Rc::clone(&bridge.grab_wanted);
    let set_grabbed = lua.create_function(move |_, grabbed: bool| {
        wanted.set(grabbed);
        Ok(())
    })?;
    input.set(
        "set_mouse_grabbed",
        wrap(lua, set_grabbed, "input.set_mouse_grabbed", &["boolean"])?,
    )?;

    let grabbed = Rc::clone(&bridge.grabbed);
    let is_grabbed = lua.create_function(move |_, ()| Ok(grabbed.get()))?;
    input.set(
        "mouse_grabbed",
        wrap(lua, is_grabbed, "input.mouse_grabbed", &[])?,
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
/// `synth.set_volume`, `synth.set_pan`, `synth.is_playing(id)`. An
/// instrument's sample parts are checked against `samples` before it
/// plays.
pub(crate) fn register_synth_api(
    lua: &Lua,
    samples: &crate::sample::bank::SharedSamples,
) -> LuaResult<()> {
    use crate::audio_engine::{Bus, Event, InstrumentOpts, engine};

    let synth_tbl: LuaTable = lua.globals().get("synth")?;
    let starts = Rc::new(std::cell::RefCell::new(Starts::default()));

    // The instrument `opts` describes, its samples checked.
    let read = {
        let samples = samples.clone();
        move |opts: &LuaTable| {
            let opts = InstrumentOpts::from_lua_table(opts)?;
            samples.borrow().check(&opts).map_err(LuaError::runtime)?;
            Ok::<_, LuaError>(opts)
        }
    };

    let s = Rc::clone(&starts);
    let read_sfx = read.clone();
    let sfx = lua.create_function(move |_, opts: LuaTable| {
        caught(read_sfx(&opts).map(|opts| s.borrow_mut().start(opts, Bus::Sfx)))
    })?;
    let sfx = fallible_at_caller(lua, sfx)?;
    synth_tbl.set("sfx", wrap(lua, sfx, "synth.sfx", &["table"])?)?;

    let s = Rc::clone(&starts);
    let music = lua.create_function(move |_, opts: LuaTable| {
        caught(read(&opts).map(|opts| s.borrow_mut().start(opts, Bus::Music)))
    })?;
    let music = fallible_at_caller(lua, music)?;
    synth_tbl.set("music", wrap(lua, music, "synth.music", &["table"])?)?;

    let stop = lua.create_function(|_, id: u32| {
        engine().post(Event::Stop { id });
        Ok(())
    })?;
    synth_tbl.set("stop", wrap(lua, stop, "synth.stop", &["u32"])?)?;

    let is_playing =
        lua.create_function(move |_, id: u32| Ok(starts.borrow_mut().is_playing(id)))?;
    synth_tbl.set(
        "is_playing",
        wrap(lua, is_playing, "synth.is_playing", &["u32"])?,
    )?;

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

    // Offset a voice from its instrument's pan (ADR 0031); it glides.
    let set_pan = lua.create_function(|_, (id, pan): (u32, f32)| {
        engine().post(Event::SetSound {
            id,
            control: crate::audio_engine::SoundControl::Pan,
            value: Some(pan),
        });
        Ok(())
    })?;
    synth_tbl.set(
        "set_pan",
        wrap(lua, set_pan, "synth.set_pan", &["u32", "number"])?,
    )?;

    Ok(())
}

/// The voices a game started with `synth.sfx` / `synth.music` whose
/// note-on the mixer hasn't applied yet, oldest first: each id with its
/// event's sequence number. Until the mixer has a note-on its voice
/// doesn't show in [`AudioEngine::is_sounding`], yet it plays from the
/// call.
///
/// [`AudioEngine::is_sounding`]: crate::audio_engine::AudioEngine::is_sounding
#[derive(Default)]
struct Starts(std::collections::VecDeque<(u32, usize)>);

impl Starts {
    /// Starts `opts` on `bus` and returns its voice id. A note-on the full
    /// ring dropped never plays, so it isn't kept.
    fn start(
        &mut self,
        opts: crate::audio_engine::InstrumentOpts,
        bus: crate::audio_engine::Bus,
    ) -> u32 {
        use crate::audio_engine::{Event, engine};
        let id = engine().next_id();
        self.forget_applied();
        if let Some(seq) = engine().post_counted(Event::NoteOn(opts.resolve(id, bus))) {
            self.0.push_back((id, seq));
        }
        id
    }

    /// Whether voice `id` sounds: waiting for the mixer, or in a voice slot.
    fn is_playing(&mut self, id: u32) -> bool {
        self.forget_applied();
        self.0.iter().any(|&(waiting, _)| waiting == id)
            || crate::audio_engine::engine().is_sounding(id)
    }

    /// Drops the note-ons the mixer has applied: their voices show in the
    /// voice slots now. Sequence numbers rise, so they leave from the front.
    fn forget_applied(&mut self) {
        let engine = crate::audio_engine::engine();
        while self
            .0
            .front()
            .is_some_and(|&(_, seq)| engine.has_applied(seq))
        {
            self.0.pop_front();
        }
    }
}

/// Parses a phrase's token array of steps, each error starting with
/// `place`, such as `song.compile: phrase 'a'`.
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

                // Up to three step commands, one per command column, each
                // checked against the kind of step it's on (ADR 0023, ADR
                // 0030).
                let mut cmds = crate::step_command::StepCommands::NONE;
                for (column, key) in crate::step_command::COLUMN_KEYS.iter().enumerate() {
                    let cmd = match override_tbl.get::<LuaValue>(*key)? {
                        LuaValue::Nil => None,
                        LuaValue::String(text) => Some(
                            StepCommand::parse_in(
                                &text.to_string_lossy(),
                                base_step.kind(),
                                column,
                            )
                            .map_err(|e| {
                                LuaError::RuntimeError(format!("{place}: step {step_no}: {e}"))
                            })?,
                        ),
                        other => {
                            return Err(LuaError::RuntimeError(format!(
                                "{place}: step {step_no}: {}",
                                crate::step_command::non_string_error(
                                    key,
                                    match other {
                                        LuaValue::Integer(_) | LuaValue::Number(_) => "number",
                                        _ => other.type_name(),
                                    }
                                )
                            )));
                        }
                    };
                    cmds = cmds.with_column(column, cmd);
                }

                match base_step {
                    Step::Pitch(freq, _) => Step::Pitch(freq, StepParams { volume, cmds }),
                    Step::Rest { .. } => Step::Rest { cmds },
                    Step::Tie { .. } => Step::Tie { volume, cmds },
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

/// Reads `song.compile`'s data table into a [`crate::song::SongSpec`]:
/// steps and instruments parse here, each instrument's samples checked
/// against `samples`, and names resolve in [`crate::song::compile`]. Each
/// error names its place.
fn read_song(
    data: &LuaTable,
    samples: &crate::sample::bank::SampleBank,
) -> LuaResult<crate::song::SongSpec> {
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
    // `loop` went with ADR 0036: a loop back marker on a row says it now.
    if !data.get::<LuaValue>("loop")?.is_nil() {
        return Err(fail(crate::song::LOOP_IS_GONE.into()));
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
        samples
            .check(&opts)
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
    let mut markers = Vec::new();
    if let Some(rows_tbl) = data.get::<Option<LuaTable>>("rows")? {
        for (r, row) in rows_tbl.sequence_values::<LuaValue>().enumerate() {
            let not_a_list = || fail(format!("row {} must be a list of chain names", r + 1));
            let LuaValue::Table(row) = row? else {
                return Err(not_a_list());
            };
            // A song cell can be nil, so count to the last one written. The
            // row markers are keys beside the song cells (ADR 0036).
            let mut width = 0;
            let mut marks = crate::song::RowMarkers::default();
            for pair in row.pairs::<LuaValue, LuaValue>() {
                let (key, value) = pair?;
                let key = match key {
                    LuaValue::Integer(i) if i >= 1 => {
                        width = width.max(i as usize);
                        continue;
                    }
                    LuaValue::String(key) => key.to_string_lossy().to_string(),
                    _ => return Err(not_a_list()),
                };
                let Some(marker) = crate::song::Marker::of_key(&key) else {
                    return Err(fail(crate::song::unknown_row_key(r, &key)));
                };
                let LuaValue::Boolean(on) = value else {
                    return Err(fail(crate::song::marker_not_a_bool(
                        r,
                        &key,
                        value.type_name(),
                    )));
                };
                *marker.of(&mut marks) = on;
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
            markers.push(marks);
        }
    }
    Ok(SongSpec {
        bpm: data.get::<Option<f32>>("bpm")?.unwrap_or(120.0),
        instruments,
        phrases,
        chains,
        rows,
        markers,
    })
}

/// Installs the `song` namespace (ADR 0028):
///
/// - `song.compile(data) -> handle` checks a song's data, its
///   instruments' samples against `samples`, and returns a handle for
///   playback. Raises on anything that can't play, naming it.
/// - `song.play(handle, row?)` starts a compiled song at `row` (from 0,
///   default 0); a playing song plays on.
/// - `song.jump(handle, row)` moves a playing song to `row` at its
///   playing row's end, in place of that row's loop back and stop.
/// - `song.row(handle) -> row` the row a song is on, nothing before it
///   plays and once it has ended.
/// - `song.stop(handle)` stops one song and releases its voices.
/// - `song.stop_all()` stops every song and releases their voices.
/// - `song.position(handle, track) -> row, entry, step` where one track
///   is, safe to poll every frame: `row, nil, nil` for a track silent on
///   the song's row, nothing before the song plays and once it has ended.
pub(crate) fn register_song_api(
    lua: &Lua,
    samples: &crate::sample::bank::SharedSamples,
) -> LuaResult<()> {
    let song_tbl: LuaTable = lua.globals().get("song")?;

    let samples = samples.clone();
    let compile = lua.create_function(move |_, data: LuaTable| {
        caught(read_song(&data, &samples.borrow()).and_then(|spec| {
            crate::song::compile(spec)
                .map(|song| crate::song_registry::add(song).id())
                .map_err(|e| LuaError::RuntimeError(format!("song.compile: {e}")))
        }))
    })?;
    let compile = fallible_at_caller(lua, compile)?;
    song_tbl.set("compile", wrap(lua, compile, "song.compile", &["table"])?)?;

    let play = lua.create_function(|_, (id, row): (u64, Option<u64>)| {
        let handle = crate::song::SongHandle::new(id);
        caught(
            crate::song_registry::play_row(handle, row.unwrap_or(0) as usize)
                .map(|_| ())
                .map_err(|e| LuaError::RuntimeError(format!("song.play: {e}"))),
        )
    })?;
    let play = fallible_at_caller(lua, play)?;
    song_tbl.set("play", wrap(lua, play, "song.play", &["u64", "u64?"])?)?;

    let jump = lua.create_function(|_, (id, row): (u64, u64)| {
        let handle = crate::song::SongHandle::new(id);
        caught(
            crate::song_registry::jump(handle, row as usize)
                .map_err(|e| LuaError::RuntimeError(format!("song.jump: {e}"))),
        )
    })?;
    let jump = fallible_at_caller(lua, jump)?;
    song_tbl.set("jump", wrap(lua, jump, "song.jump", &["u64", "u64"])?)?;

    // Nothing unless the song plays, so `if song.row(s)` reads.
    let row = lua.create_function(|_, id: u64| {
        Ok(crate::song_registry::row(crate::song::SongHandle::new(id)))
    })?;
    song_tbl.set("row", wrap(lua, row, "song.row", &["u64"])?)?;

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

    // The song's row alone for a track silent on it, and nothing at all
    // unless the song plays, so `if song.position(s, t)` reads.
    let position = lua.create_function(|lua, (id, track): (u64, u64)| {
        let handle = crate::song::SongHandle::new(id);
        if track as usize >= crate::song::MAX_TRACKS {
            return Ok(LuaMultiValue::new());
        }
        Ok(
            match crate::song_registry::position(handle, track as usize) {
                Some(at) => (at.row, at.entry, at.step).into_lua_multi(lua)?,
                None => match crate::song_registry::row(handle) {
                    Some(row) => (row, LuaNil, LuaNil).into_lua_multi(lua)?,
                    None => LuaMultiValue::new(),
                },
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

/// Registers `gfx.tri_batch` for outside `_draw`, where it draws nothing
/// and still checks its arguments, as the sprite batches do.
pub(crate) fn register_tri_batch_api(lua: &Lua) -> LuaResult<()> {
    let gfx: LuaTable = lua.globals().get("gfx")?;
    let tri_batch = wrap(
        lua,
        tri_batch_check(lua)?,
        "gfx.tri_batch",
        GFX_TRI_BATCH_ARGS,
    )?;
    gfx.set("tri_batch", tri_batch)
}

/// A `gfx.tri_batch` that checks its triangles and options and draws
/// nothing. It goes straight to [`wrap`].
pub(crate) fn tri_batch_check(lua: &Lua) -> LuaResult<LuaFunction> {
    let raw = lua.create_function(|lua, (triangles, options): TriBatchArgs| {
        Ok(tri_batch(
            lua,
            &triangles,
            options.as_ref(),
            &mut Vec::new(),
            |_, _| {},
        ))
    })?;
    fallible_at_caller(lua, raw)
}

/// `wrap` argument types for `gfx.spr_batch(index, positions)`.
pub(crate) const GFX_SPR_BATCH_ARGS: &[&str] = &["i32", "table"];
/// `wrap` argument types for `gfx.tri_batch(triangles, options?)`.
pub(crate) const GFX_TRI_BATCH_ARGS: &[&str] = &["table", "table?"];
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
