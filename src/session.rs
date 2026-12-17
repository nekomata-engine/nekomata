//! The interactive game session: runs the raylib event loop, drives the
//! Lua VM, handles live reload (if `dev` is true), and renders.
//!
//! State lives on a `Session` struct so we can drive frames identically on
//! native (a `while session.frame() {}` loop) and on emscripten (handing
//! the struct to `emscripten_set_main_loop_arg`, which yields to the
//! browser between frames). The web build links without ASYNCIFY, so
//! nothing on the web path may call `emscripten_sleep`.

use crate::api::{
    caught, fallible, fallible_at_caller, record_err, register_data_api, register_shader_api,
    setup_api, wrap,
};
use crate::assets::{
    MusicLibrary, SfxLibrary, SpriteSheet, clear_user_modules, compile_changed_lua,
    install_require, load_script, set_chunk_dialect,
};
use crate::camera::Camera;
#[cfg(desktop)]
use crate::capture::{Recorder, save_screenshot};
use crate::effect::Effects;
use crate::images::{ImageIndex, ImageTextures};
use crate::input;
use crate::lua_vm::LuaVm;
use crate::palette::color;
use crate::pause::{PauseAction, PauseMenu};
use crate::render::{draw_error_overlay, draw_render_target, game_view_transform};
use crate::shader::ShaderManager;
use crate::vfs::VirtualFs;

use mlua::prelude::*;
use sola_raylib::prelude::*;
use std::rc::Rc;
use std::time::SystemTime;

/// Lua 5.5 GC tuning. Lua's own defaults from `lstate.c:375-377`
/// (`LUAI_GCPAUSE` 250, `LUAI_GCMUL` 200, `LUAI_GCSTEPSIZE` 200 *
/// sizeof(Table) ~= 11 KB on 64-bit). Pulled out as named constants so
/// the verbose-mode startup snapshot can echo them back; passing `0`
/// for any of these in Lua 5.5 collapses the heap-growth threshold
/// and runs the collector on every allocation. See the call site for
/// the full history.
const GC_PAUSE: std::os::raw::c_int = 250;
const GC_STEPMUL: std::os::raw::c_int = 200;
const GC_STEPSIZE: std::os::raw::c_int = 11200;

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

/// Argument tuple for `gfx.spr_batch_ex`: `(idx, positions, flip_x,
/// flip_y, rotation_rad, tint_idx, alpha)`.
type SprBatchExArgs = (i32, LuaTable, bool, bool, f32, i32, f32);

/// Argument tuple for `gfx.img_ex`: `(name, x, y, flip_x, flip_y,
/// rotation_rad, tint_idx, alpha)`.
type ImgExArgs = (LuaString, f32, f32, bool, bool, f32, i32, f32);

/// Argument tuple for `gfx.img_sspr`: `(name, sx, sy, sw, sh, dx, dy,
/// alpha?)`.
type ImgSsprArgs = (LuaString, f32, f32, f32, f32, f32, f32, Option<f32>);

/// Multiplies the user-supplied 0..1 alpha into a palette color's alpha
/// channel, returning a tinted color ready for `draw_texture_pro`. The
/// alpha float is clamped so out-of-range values can't push the byte
/// arithmetic out of the u8 range.
fn tinted(tint_idx: i32, alpha: f32) -> Color {
    let mut c = crate::palette::color(tint_idx);
    c.a = (c.a as f32 * alpha.clamp(0.0, 1.0)) as u8;
    c
}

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

/// A source rect of a texture, in texture pixels.
#[derive(Clone, Copy)]
struct SrcRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl SrcRect {
    /// All of `tex`.
    fn whole(tex: &Texture2D) -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            w: tex.width as f32,
            h: tex.height as f32,
        }
    }

    /// The `size` x `size` sprite-sheet cell at column `col`, row `row`.
    fn cell(col: i32, row: i32, size: i32) -> Self {
        Self {
            x: (col * size) as f32,
            y: (row * size) as f32,
            w: size as f32,
            h: size as f32,
        }
    }
}

/// The body shared by every `gfx.spr_batch` / `gfx.spr_batch_ex`
/// registration: copies `positions` into `buf`, calls `draw` for each
/// point when the table is valid, and leaves `buf` empty. Returns the
/// `(nil, err)` pair [`fallible`] expects, `err` naming the call `name`.
fn sprite_batch(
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
        None => SrcRect::whole(tex),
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

/// Reads the project's optional `palette.png` and installs it as the
/// active palette. Missing file keeps the Pico-8 default. A malformed
/// or oversized image (e.g. anything taller than 1px) logs a warning
/// and the default stays active — never a hard failure at session
/// start.
pub(crate) fn load_palette_from_vfs(vfs: &dyn VirtualFs) {
    let Some(bytes) = vfs.read_palette() else {
        return;
    };
    match crate::palette::Palette::from_image_bytes(&bytes) {
        Ok(p) => {
            let n = p.len();
            crate::palette::set_active(p);
            crate::msg::info!(
                "loaded palette.png ({n} color{})",
                if n == 1 { "" } else { "s" }
            );
        }
        Err(e) => {
            crate::msg::warn!("palette.png: {e}; using default Pico-8 palette");
        }
    }
}

/// Installs `neko.measure_text(text, scale?, spacing?)` once at
/// session creation. `scale` defaults to 1 and `spacing` (the **letter
/// spacing**) to 0; it measures exactly what `gfx.text_ex` draws. The
/// closure captures a `&'static Font` so it's not tied to a per-frame
/// `lua.scope`; user Lua can call it from `_init` for layout-time
/// pre-measurement, or from `_update` / `_draw` for dynamic strings.
/// Returns two values: width and height in pixels.
fn register_nekomata_measure_text(lua: &Lua, font: &'static Font) -> LuaResult<()> {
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
struct InputBridge {
    /// Latest input snapshot. Refreshed at the top of every frame so
    /// `_update` and `_draw` see the same values.
    state: Rc<std::cell::Cell<input::InputState>>,
    /// Last visibility the user requested via `input.set_mouse_visible`.
    /// Read by `input.mouse_visible` so it reflects the latest
    /// request even before the session has applied it to raylib.
    cursor_visible: Rc<std::cell::Cell<bool>>,
    /// Set by `input.set_mouse_visible(v)` and consumed by the session
    /// at frame start. Deferring lets the closure stay safe (no
    /// `&mut RaylibHandle`) while still toggling actual raylib state
    /// before the first draw call sees the new visibility.
    pending_cursor: Rc<std::cell::Cell<Option<bool>>>,
}

impl InputBridge {
    fn new() -> Self {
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

fn register_input_api(lua: &Lua, bridge: &InputBridge) -> LuaResult<()> {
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
fn register_fullscreen_api(lua: &Lua, state: &Rc<std::cell::Cell<bool>>) -> LuaResult<()> {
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
fn register_quit_api(lua: &Lua, flag: &Rc<std::cell::Cell<bool>>) -> LuaResult<()> {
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
fn register_effect_api(lua: &Lua, effects: &Rc<std::cell::RefCell<Effects>>) -> LuaResult<()> {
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
fn register_sfx_api(lua: &Lua, sfx: &Rc<std::cell::RefCell<SfxLibrary<'static>>>) -> LuaResult<()> {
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
fn register_music_api(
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
fn register_synth_api(lua: &Lua) -> LuaResult<()> {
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
fn parse_token_table(
    token_tbl: &LuaTable,
    track_name: &str,
) -> LuaResult<Vec<crate::pattern::Step>> {
    use crate::pattern::{Step, StepParams, parse_note_token};

    let mut steps = Vec::new();
    for pair in token_tbl.pairs::<LuaValue, LuaValue>() {
        let (_idx, val) = pair?;
        let step = match val {
            LuaValue::String(s) => {
                let token = s.to_string_lossy();
                parse_note_token(&token).map_err(|e| {
                    LuaError::RuntimeError(format!(
                        "pattern.compile: track '{}': {}",
                        track_name, e
                    ))
                })?
            }
            LuaValue::Table(override_tbl) => {
                let note_token: String = override_tbl.get("note").map_err(|e| {
                    LuaError::RuntimeError(format!(
                        "pattern.compile: track '{}': token-override table missing 'note' field: {}",
                        track_name, e
                    ))
                })?;
                let base_step = parse_note_token(&note_token).map_err(|e| {
                    LuaError::RuntimeError(format!(
                        "pattern.compile: track '{}': {}",
                        track_name, e
                    ))
                })?;

                // A step volume scales the patch volume, so only 0..=1 is
                // meaningful (ADR 0020).
                let step_no = steps.len() + 1;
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
                            "pattern.compile: track '{}': step {}: volume must be a number from 0 to 1, got {}",
                            track_name, step_no, got
                        )));
                    }
                };
                // Strict: mlua reads any non-nil value as `true`, so
                // `slide = 0` would silently turn the slide on (ADR 0016).
                let slide = match override_tbl.get::<LuaValue>("slide")? {
                    LuaValue::Nil => None,
                    LuaValue::Boolean(b) => Some(b),
                    other => {
                        return Err(LuaError::RuntimeError(format!(
                            "pattern.compile: track '{}': slide must be true or false, got {}",
                            track_name,
                            other.type_name()
                        )));
                    }
                };

                match base_step {
                    Step::Pitch(freq, _) => Step::Pitch(freq, StepParams { volume, slide }),
                    Step::Rest if slide == Some(true) => {
                        return Err(LuaError::RuntimeError(format!(
                            "pattern.compile: track '{}': a rest can't slide",
                            track_name
                        )));
                    }
                    Step::Rest => Step::Rest,
                    Step::Tie { .. } => Step::Tie {
                        slide: slide == Some(true),
                        volume,
                    },
                }
            }
            _ => {
                return Err(LuaError::RuntimeError(format!(
                    "pattern.compile: track '{}': token must be a string or override table",
                    track_name
                )));
            }
        };
        steps.push(step);
    }

    if steps.is_empty() {
        return Err(LuaError::RuntimeError(format!(
            "pattern.compile: track '{}' token table is empty",
            track_name
        )));
    }

    Ok(steps)
}

// pub(crate) so the pattern editor's tests can compile saved files in the engine.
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

                if step_tracks.is_empty() {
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
                }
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

/// Installs `neko.save(t)` and `neko.load()` against the resolved
/// `game_id`. Resolution happens once at session creation via
/// `GameId::resolve` (preferring `_config().game_id`, falling back to
/// the project name, then a bundle-hash sentinel), so games that don't
/// set `game_id` still get stable per-game persistence instead of an
/// error. The closures each take their own `GameId` clone because
/// mlua requires `'static` captures.
fn register_save_api(lua: &Lua, game_id: crate::game_id::GameId) -> LuaResult<()> {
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

use crate::config::Config;

/// Reads project config from the live session Lua VM. Errors flow
/// into `last_error` for the on-screen overlay; missing fields fall
/// back to defaults. Thin wrapper over `Config::read_from_lua`,
/// kept here so the call site reads naturally.
fn read_config(lua: &Lua, last_error: &mut Option<String>) -> Config {
    Config::read_from_lua(lua, Some(last_error))
}

/// Engine-owned handles the Lua API closures share with the **session**.
/// Built once, from the project's `_config`, by whoever drives
/// `build_game`: the session opens the window and audio device behind
/// them; tests use `EngineLink::headless`. They outlive any one game Lua
/// state, so the same link can be handed to a fresh VM.
#[derive(Clone)]
struct EngineLink {
    /// Font behind `neko.measure_text`. `None` keeps the zero-size stub
    /// `setup_api` installs (no window means no font to measure with).
    user_font: Option<&'static Font>,
    input: InputBridge,
    game_id: crate::game_id::GameId,
    sfx: Rc<std::cell::RefCell<SfxLibrary<'static>>>,
    music: Rc<std::cell::RefCell<MusicLibrary<'static>>>,
    shader: Rc<std::cell::RefCell<ShaderManager>>,
    effects: Rc<std::cell::RefCell<Effects>>,
    menu_items: crate::menu_items::MenuItemStore,
    /// Rows `neko.debug.set` writes and the **debug overlay** draws.
    debug: crate::debug::DebugStore,
    fullscreen: Rc<std::cell::Cell<bool>>,
    quit_requested: Rc<std::cell::Cell<bool>>,
    /// Image names and sizes behind `gfx.img_size` / `gfx.has_img`.
    /// `build_game` rescans it from the project; live reload rescans it
    /// when images change.
    images: Rc<std::cell::RefCell<ImageIndex>>,
}

impl EngineLink {
    /// A link with no window, no font and no audio device behind it.
    /// Every API still registers; calls that need a device are no-ops.
    #[cfg(test)]
    fn headless(game_id: crate::game_id::GameId) -> Self {
        Self {
            user_font: None,
            input: InputBridge::new(),
            game_id,
            sfx: Rc::new(std::cell::RefCell::new(SfxLibrary::empty())),
            music: Rc::new(std::cell::RefCell::new(MusicLibrary::empty())),
            shader: Rc::new(std::cell::RefCell::new(ShaderManager::new())),
            effects: Rc::new(std::cell::RefCell::new(Effects::new())),
            menu_items: crate::menu_items::new_store(),
            debug: crate::debug::DebugStore::default(),
            fullscreen: Rc::new(std::cell::Cell::new(false)),
            quit_requested: Rc::new(std::cell::Cell::new(false)),
            images: Rc::default(),
        }
    }
}

/// A game's Lua state, ready to run: the script is loaded, `_config`
/// read, every engine API registered, and `_init` called.
struct GameLua {
    lua: Lua,
    config: Config,
    link: EngineLink,
    /// First script error from loading, `_config` or `_init`, for the
    /// on-screen overlay. Script errors never fail the build.
    last_error: Option<String>,
}

/// Turns a **project** into a ready game, with no window and no audio
/// device of its own: creates the Lua VM, installs the runtime Lua,
/// `require` and the data readers, loads the main script through the
/// VFS, reads `_config`, asks `link` for the engine handles that config
/// calls for, registers every remaining engine API against them, and
/// calls `_init`.
///
/// `neko.menu_item` and the data readers are registered before the
/// script loads, so the chunk's top level can call them.
///
/// `link` runs between `_config` and `_init`. The session uses it to open
/// the window sized from the config; it must also have seeded anything
/// `_init` reads (input snapshot, loaded music).
///
/// **Live reload** does not come through here: `reload_script`
/// re-executes the chunk in the existing VM so game state survives.
///
/// `lua_vm` is the **Lua VM** the game declares, decided once per process
/// ([`crate::config::declared_lua_vm`]) and passed again on reset, so
/// `main.lua` doesn't run extra times to find it. The config this returns
/// carries it as `lua_vm`; a changed `lua_vm` applies on restart.
fn build_game(
    vfs: &Rc<dyn VirtualFs>,
    dev: bool,
    lua_vm: LuaVm,
    link: impl FnOnce(&Config) -> crate::Result<EngineLink>,
) -> crate::Result<GameLua> {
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
    let mut last_error: Option<String> = None;
    record_err(
        &mut last_error,
        "initial load",
        load_script(&lua, vfs.as_ref()),
    );
    let parsed = read_config(&lua, &mut last_error);
    if let Some(notice) = lua_vm_change_notice(lua_vm, parsed.lua_vm) {
        crate::msg::warn!("{notice}");
    }
    // The VM this session runs on, which may differ from what `_config()`
    // now names until the game restarts (reported just above).
    let config = Config { lua_vm, ..parsed };
    let link = link(&config)?;
    link.images.borrow_mut().rescan(vfs);
    link.menu_items
        .borrow_mut()
        .append(&mut staged_menu_items.borrow_mut());
    register_engine_apis(&lua, &link, &config)?;

    if let Ok(init) = lua.globals().get::<LuaFunction>("_init") {
        record_err(&mut last_error, "_init", init.call::<()>(()));
    }

    Ok(GameLua {
        lua,
        config,
        link,
        last_error,
    })
}

/// **Reset**: throws away the game's Lua state and builds a fresh one
/// through `build_game` against the same engine `link`, so no global,
/// loaded module or upvalue from the previous run survives. Menu items
/// registered on `old`, running effects and **debug overlay** rows are
/// cleared first, so the new `_init` starts from a clean slate (and can
/// start its own effects), and the pause menu is closed so the fresh run
/// isn't paused behind it.
/// Everything behind `link` (input, save id, audio, shader) carries over.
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

fn reset_game_lua(
    pause: &mut PauseMenu,
    old: &Lua,
    vfs: &Rc<dyn VirtualFs>,
    dev: bool,
    lua_vm: LuaVm,
    link: EngineLink,
) -> crate::Result<GameLua> {
    pause.close();
    link.effects.borrow_mut().reset();
    link.debug.borrow_mut().clear();
    crate::menu_items::drain_into_lua(&link.menu_items, old);
    build_game(vfs, dev, lua_vm, move |_| Ok(link))
}

/// The game's `_update` and `_draw`, as bound when the script last
/// loaded or reloaded cleanly. The session calls these each frame, not
/// the globals, so a reload that fails partway keeps the previous pair
/// running even if the script reassigned the globals before failing.
#[derive(Default)]
struct Callbacks {
    update: Option<LuaFunction>,
    draw: Option<LuaFunction>,
}

impl Callbacks {
    /// Reads `_update` and `_draw` from the globals. A missing (or
    /// non-function) global binds `None`.
    fn bind(lua: &Lua) -> Self {
        Self {
            update: lua.globals().get("_update").ok(),
            draw: lua.globals().get("_draw").ok(),
        }
    }
}

/// What the **live reload** script step did.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
enum ScriptReload {
    /// The main script re-ran and `callbacks` now holds the new pair.
    Reloaded,
    /// A `.lua` file changed since the last successful reload doesn't
    /// compile, so nothing ran: modules, globals and `callbacks` are as
    /// they were. Holds the compile error.
    Skipped(String),
    /// The main script (or a module it required) raised an error while
    /// re-running. `callbacks` keeps the previous pair; globals the
    /// script assigned before the error stay assigned.
    RuntimeError(String),
}

/// The line the log and the error overlay show for the outcome.
impl std::fmt::Display for ScriptReload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Reloaded => f.write_str("reloaded"),
            Self::Skipped(e) => write!(f, "reload skipped: {e}"),
            Self::RuntimeError(e) => write!(f, "reload: {e}"),
        }
    }
}

/// The script part of **live reload**, with no window: compiles every
/// `.lua` file changed since `since` (the last successful reload) and
/// skips the reload if one doesn't compile; otherwise clears the user
/// **modules** so they load again, re-runs the main script in the
/// existing VM, and rebinds `callbacks` on success. `State` and other
/// globals survive and `_init` does not run; **reset** is the way to
/// start over.
///
/// The caller owns when to reload (mtime bookkeeping), asset reloads,
/// logging, the error overlay and stopping patterns.
fn reload_script(
    lua: &Lua,
    vfs: &dyn VirtualFs,
    since: Option<SystemTime>,
    callbacks: &mut Callbacks,
) -> ScriptReload {
    // A half-typed save must not leave the game half-applied: check that
    // every file changed since the last successful reload compiles
    // before clearing or running anything.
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

/// Registers the engine APIs that close over `link`'s handles, and
/// mirrors the configured game size into `neko.GAME_W` / `GAME_H` /
/// `SPRITE_SIZE` (the api setup seeded defaults). Per-frame `gfx.*`
/// closures aren't here; they re-register via `lua.scope`. `sfx.*` and
/// `music.*` are here so `_init` and every callback can call them.
fn register_engine_apis(lua: &Lua, link: &EngineLink, config: &Config) -> crate::Result<()> {
    fn ctx(what: &'static str) -> impl FnOnce(LuaError) -> crate::Error {
        move |e| crate::Error::Cli(format!("registering {what}: {e}"))
    }
    if let Some(font) = link.user_font {
        register_nekomata_measure_text(lua, font).map_err(ctx("neko.measure_text"))?;
    }
    register_input_api(lua, &link.input).map_err(ctx("input.* API"))?;
    register_save_api(lua, link.game_id.clone()).map_err(ctx("neko.save / neko.load"))?;
    register_sfx_api(lua, &link.sfx).map_err(ctx("sfx.* API"))?;
    register_music_api(lua, &link.music).map_err(ctx("music.* API"))?;
    register_synth_api(lua).map_err(ctx("synth.* API"))?;
    register_pattern_api(lua).map_err(ctx("pattern API"))?;
    register_shader_api(lua, &link.shader).map_err(ctx("gfx.shader_* API"))?;
    register_effect_api(lua, &link.effects).map_err(ctx("effect.* API"))?;
    crate::menu_items::register_api(lua, &link.menu_items).map_err(ctx("neko.menu_item"))?;
    crate::debug::register_api(lua, &link.debug).map_err(ctx("neko.debug"))?;
    register_fullscreen_api(lua, &link.fullscreen).map_err(ctx("neko.toggle_fullscreen"))?;
    register_quit_api(lua, &link.quit_requested).map_err(ctx("neko.quit"))?;
    register_image_api(lua, &link.images).map_err(ctx("gfx.img* API"))?;
    register_sprite_batch_api(lua).map_err(ctx("gfx.spr_batch*"))?;

    let neko: LuaTable = lua.globals().get("neko")?;
    neko.set("GAME_W", config.resolution.w)?;
    neko.set("GAME_H", config.resolution.h)?;
    neko.set("SPRITE_SIZE", config.sprite_size)?;
    Ok(())
}

/// Registers `gfx.img_size` / `gfx.has_img`, which answer from the
/// image index, plus the four `gfx.img*` draw calls as no-ops. The draw
/// calls only draw inside `_draw`, which re-registers them against the
/// render target each frame; elsewhere (`_init`, the game builder) they
/// do nothing, like drawing a missing image.
fn register_image_api(lua: &Lua, images: &Rc<std::cell::RefCell<ImageIndex>>) -> LuaResult<()> {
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
fn register_sprite_batch_api(lua: &Lua) -> LuaResult<()> {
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
const GFX_SPR_BATCH_ARGS: &[&str] = &["i32", "table"];
/// `wrap` argument types for `gfx.spr_batch_ex(index, positions, flip_x,
/// flip_y, rotation, tint, alpha)`: all seven required, per the `_ex`
/// convention.
const GFX_SPR_BATCH_EX_ARGS: &[&str] = &[
    "i32", "table", "boolean", "boolean", "number", "i32", "number",
];
/// `wrap` argument types for `gfx.img_size(name)` / `gfx.has_img(name)`.
const GFX_IMG_SIZE_ARGS: &[&str] = &["string"];
/// `wrap` argument types for `gfx.img(name, x, y, alpha?)`.
const GFX_IMG_ARGS: &[&str] = &["string", "number", "number", "number?"];
/// `wrap` argument types for `gfx.img_ex(name, x, y, flip_x, flip_y,
/// rotation, tint, alpha)`.
const GFX_IMG_EX_ARGS: &[&str] = &[
    "string", "number", "number", "boolean", "boolean", "number", "i32", "number",
];
/// `wrap` argument types for `gfx.img_sspr(name, sx, sy, sw, sh, dx, dy,
/// alpha?)`.
const GFX_IMG_SSPR_ARGS: &[&str] = &[
    "string", "number", "number", "number", "number", "number", "number", "number?",
];
/// `wrap` argument types for `gfx.img_sspr_ex(name, sx, sy, sw, sh, dx,
/// dy, dw, dh, flip_x, flip_y, rotation, tint, alpha)`.
const GFX_IMG_SSPR_EX_ARGS: &[&str] = &[
    "string", "number", "number", "number", "number", "number", "number", "number", "number",
    "boolean", "boolean", "number", "i32", "number",
];

/// All long-lived session state. Constructed once, frame() called once per
/// iteration. Owning everything (rather than holding references) lets us
/// pass a stable pointer to emscripten_set_main_loop_arg.
///
/// Field order matters: structs drop fields in declaration order, so GPU
/// resources (`rt`, `sprites`) must come before `rl`. Otherwise `rl`'s
/// `Drop` calls `CloseWindow` first, killing the GL context, and the
/// subsequent texture unloads segfault.
struct Session {
    // GPU resources: dropped first, while the GL context is still alive.
    rt: RenderTexture2D,
    sprites: SpriteSheet,
    /// Textures behind the `gfx.img*` draw calls.
    image_textures: ImageTextures,
    /// Owns the active post-process `Shader` (a GPU resource) so its
    /// `Drop` (UnloadShader) runs while the GL context is still alive.
    /// Must come before `rl` for the same reason `rt` does.
    shader: Rc<std::cell::RefCell<ShaderManager>>,
    /// Bundled monogram font. Used for all engine UI overlays
    /// (FPS, REC indicator, pause menu, error overlay) so layout
    /// doesn't break when the user supplies an unusually-sized custom
    /// font. Leaked to `'static` so closures can hold it; reclaimed at
    /// process exit.
    font: &'static Font,
    /// Font used by the Lua-facing text APIs (`gfx.text`,
    /// `gfx.text_ex`, `neko.measure_text`). Points at the user's
    /// `font.png` if present at project root; otherwise aliases
    /// `font` so Lua code still renders.
    user_font: &'static Font,

    lua: Lua,
    callbacks: Callbacks,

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
    /// Shared with the `sfx.*` closures, which are registered once at
    /// startup (callable from `_init`) like `music`.
    sfx: Rc<std::cell::RefCell<SfxLibrary<'static>>>,
    /// `MusicLibrary` mutates on play/loop/stop/pause/update, so it
    /// lives behind an `Rc<RefCell>`. The session and the Lua-side
    /// `music.*` closures both hold an `Rc`, which lets the closures
    /// be registered once at startup (callable from `_init`) instead
    /// of being scoped per-frame like draw closures.
    music: Rc<std::cell::RefCell<MusicLibrary<'static>>>,

    last_error: Option<String>,
    /// Newest `.lua` mtime at the last reload check, whatever its
    /// outcome, so a skipped save isn't retried every frame.
    last_modified: Option<SystemTime>,
    /// Newest `.lua` mtime at the last successful **live reload** (or
    /// at startup). The reload compiles every file changed since, so a
    /// save made while another file was broken is checked again.
    last_reload_mtime: Option<SystemTime>,
    /// Newest mtime across `data/` at the last reload check. A change
    /// pokes the same script-reload path as a `.lua` save, so top-level
    /// `neko.read_json` / `neko.read_text` calls re-execute with
    /// fresh bytes. None on bundle-backed vfs or when the project has
    /// no `data/` dir.
    last_data_mtime: Option<SystemTime>,
    /// mtime of `palette.png` at the last load, for live-reload
    /// detection. None when the project has no palette.png (or the
    /// backend has no mtimes, e.g. bundled games).
    palette_mtime: Option<SystemTime>,
    /// Whether the **debug overlay** is showing (toggled with backtick).
    show_debug: bool,
    /// Rows for the **debug overlay**, shared with `neko.debug`. Cleared
    /// on **reset**, kept across **live reload**.
    debug: crate::debug::DebugStore,
    /// One-shot guard for the display/scaling diagnostic, logged on an
    /// early frame (once the window size settles) rather than during setup.
    display_logged: bool,
    config: Config,

    /// Wall-clock seconds since the session started. Mirrored into the
    /// `neko.elapsed` Lua field at the start of each frame, before
    /// `_update`. f64 to avoid f32 precision drift over hour-long runs.
    elapsed: f64,

    /// Real time (raylib's clock, unaffected by hitstop, slow-mo or
    /// pause) of the last keyboard reset; `None` until the first one.
    /// Feeds the [`crate::reset_debounce`] gate.
    last_manual_reset_at: Option<f64>,

    /// Engine-level juice state (hitstop, screen shake, flash, slow_mo)
    /// driven by the `effect.*` Lua API. Decayed once per frame in
    /// `frame()` (gated on the pause overlay being closed), then read
    /// from the update gate, dt scaler, blit, and post-draw overlay.
    effects: Rc<std::cell::RefCell<Effects>>,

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
    /// Shared cells backing the Lua `input.*` API: the latest input
    /// snapshot, current cursor visibility, and any pending visibility
    /// toggle that the frame loop needs to apply via `&mut rl`.
    input_bridge: InputBridge,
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
    /// points and the swallow, drawn over the window once a touch has
    /// revealed it. Lives on the session, so
    /// it stays visible across live reloads and resets.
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
    /// Per-game keyboard overrides. Read by `input::action_*`; the
    /// pause menu's Configure Keys flow writes through here.
    keymap: crate::keymap::Keymap,
    /// Per-game gamepad overrides for every action. Sibling to
    /// `keymap`; the pause menu's Configure Gamepad flow writes
    /// through here.
    pad_map: crate::pad_map::PadMap,
    /// Custom pause-menu items registered from Lua via
    /// `neko.menu_item`. Cleared automatically before each `_init`
    /// re-run so the script's registrations always land on a fresh
    /// slate. Shared with the Lua side via `Rc<RefCell>`.
    menu_items: crate::menu_items::MenuItemStore,
    /// Mirror of `settings.fullscreen` that Lua reads / flips via
    /// `neko.is_fullscreen` / `neko.toggle_fullscreen`. The actual
    /// raylib toggle and settings.json write happen at the next frame
    /// start (see `apply_lua_fullscreen_request`), since the Lua
    /// closures don't carry a `&mut RaylibHandle`.
    fullscreen_state: Rc<std::cell::Cell<bool>>,
    /// Set to true by `neko.quit()`. ORed with `should_quit` at the
    /// top of each `frame()` so the loop terminates on the next
    /// iteration, matching the existing pause-menu Quit and Shift+Esc
    /// paths.
    lua_quit_requested: Rc<std::cell::Cell<bool>>,
    /// Image names and sizes behind `gfx.img_size` / `gfx.has_img`,
    /// shared with those closures. Rescanned when images live-reload.
    images: Rc<std::cell::RefCell<ImageIndex>>,
    /// Resolved game id, kept on the session so settings writes
    /// (mute toggles) can address the same per-game storage as save
    /// data. Cloned out of the resolver since `register_save_api`
    /// consumes the original.
    game_id: crate::game_id::GameId,
    /// Set by Shift+Esc in dev to request a clean exit out of the
    /// frame loop. `frame()` checks it before doing any per-frame work.
    should_quit: bool,
    /// Mirror of the `dev` argument to `Session::new`. Stored so
    /// `frame()` can gate the Shift+Esc quit shortcut without taking
    /// `dev` as a parameter on every method.
    dev: bool,

    vfs: Rc<dyn VirtualFs>,
    reload: bool,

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

        let reload = dev && vfs.supports_reload();

        // The window, GPU resources and audio device open inside the link
        // callback: the window is sized from `_config`, and `_init` needs
        // them (input snapshot, `neko.measure_text` font, loaded music).
        let mut boot: Option<Boot> = None;
        let GameLua {
            lua,
            config,
            link,
            last_error,
        } = build_game(&vfs, dev, crate::config::declared_lua_vm(&vfs), |config| {
            let (opened, link) = Boot::open(&vfs, config, force_fullscreen)?;
            boot = Some(opened);
            Ok(link)
        })?;
        let Boot {
            rt,
            sprites,
            image_textures,
            font,
            palette_mtime,
            audio,
            settings,
            fullscreen_preference,
            keymap,
            pad_map,
            pad_history,
            #[cfg(desktop)]
            capture_prefix,
            thread,
            rl,
        } = boot.expect("build_game calls the link callback before returning Ok");
        let EngineLink {
            user_font,
            input: input_bridge,
            game_id,
            sfx,
            music,
            shader,
            effects,
            menu_items,
            debug,
            fullscreen: fullscreen_state,
            quit_requested: lua_quit_requested,
            images,
        } = link;

        let callbacks = Callbacks::bind(&lua);
        // Baseline against every project .lua file so the first frame
        // doesn't spuriously reload just because a sibling module's mtime
        // is newer than main.lua's.
        let last_modified = vfs.freshest_lua_mtime();
        let last_data_mtime = vfs.freshest_data_mtime();

        Ok(Self {
            rt,
            sprites,
            image_textures,
            font,
            user_font: user_font.unwrap_or(font),
            lua,
            callbacks,
            screen_pixels: None,
            screen_px_used: std::cell::Cell::new(false),
            audio,
            sfx,
            music,
            last_error,
            last_modified,
            last_reload_mtime: last_modified,
            last_data_mtime,
            palette_mtime,
            show_debug: false,
            debug,
            display_logged: false,
            // Read before `config` moves into the struct. Android always
            // has a touch screen, so its overlay shows from the start.
            touch_overlay: {
                let overlay = crate::touch_overlay::TouchOverlay::new(
                    config.touch_buttons,
                    config.pause_menu,
                );
                let overlay = if config.touch_stick {
                    overlay.with_stick()
                } else {
                    overlay
                };
                if cfg!(android) {
                    overlay.shown_from_first_frame()
                } else {
                    overlay
                }
            },
            config,
            elapsed: 0.0,
            last_manual_reset_at: None,
            effects,
            last_clear: std::cell::Cell::new(0),
            camera: std::cell::Cell::new(Camera::default()),
            pause: PauseMenu::new(),
            input_bridge,
            gamepad_probe: input::GamepadProbe::new(),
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
            keymap,
            pad_map,
            menu_items,
            fullscreen_state,
            lua_quit_requested,
            images,
            game_id,
            should_quit: false,
            dev,
            shader,
            vfs,
            reload,
            diag: crate::diag::Sampler::new(),
            thread,
            rl,
        })
    }
}

/// What `Session::new` opens once `_config` is known: the window, its
/// GPU resources, the audio device, and the per-game settings and input
/// maps. Handed back to the session after `build_game` returns.
struct Boot {
    rt: RenderTexture2D,
    sprites: SpriteSheet,
    image_textures: ImageTextures,
    font: &'static Font,
    palette_mtime: Option<SystemTime>,
    audio: Option<&'static RaylibAudio>,
    settings: crate::settings::Settings,
    fullscreen_preference: bool,
    keymap: crate::keymap::Keymap,
    pad_map: crate::pad_map::PadMap,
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
        let keymap = crate::keymap::load(&resolved_game_id);
        let pad_map = crate::pad_map::load(&resolved_game_id);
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
            // macOS needs high-DPI so sizes report as logical points; without
            // it the game renders huge. Off on Windows/Linux, where fractional
            // scaling would re-smear the integer-scaled frame.
            #[cfg(target_os = "macos")]
            builder.highdpi();
        }

        let (mut rl, thread) = builder.build();

        // Apply window icon: configured tile from sprites.png if set,
        // otherwise the embedded nekomata default. macOS title bars
        // ignore this (Cocoa limitation); the bundle path in
        // `nekomata export` is what makes the Dock icon stick there.
        match (config.icon, vfs.read_sprites()) {
            (Some(n), Some(bytes)) => {
                crate::icon::apply_from_sprites(&mut rl, &bytes, n, config.sprite_size)
            }
            _ => crate::icon::apply(&mut rl),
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
        let sprites = SpriteSheet::load(&mut rl, &thread, vfs.as_ref());
        let image_textures = ImageTextures::load(&mut rl, &thread, vfs.as_ref());
        // Load the user's palette.png if present, otherwise stay on
        // the Pico-8 default. Errors fall back to default with a log;
        // we don't want a broken palette.png to refuse to start the
        // session.
        load_palette_from_vfs(vfs.as_ref());
        let palette_mtime = vfs.palette_mtime();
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
                keymap: &keymap,
                pad_map: &pad_map,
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

        // Per-channel volumes are applied to the libraries below.
        // Master volume stays at raylib's default (1.0) so the channel
        // settings are the source of truth.
        let (mut sfx, mut music) = match audio {
            Some(a) => (
                SfxLibrary::load(a, vfs.as_ref()),
                MusicLibrary::load(a, vfs.as_ref()),
            ),
            None => (SfxLibrary::empty(), MusicLibrary::empty()),
        };
        sfx.set_volume(settings.sfx_volume);
        music.set_volume(settings.music_volume);
        let sfx = Rc::new(std::cell::RefCell::new(sfx));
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
            sfx,
            music,
            shader: Rc::new(std::cell::RefCell::new(ShaderManager::new())),
            effects: Rc::new(std::cell::RefCell::new(Effects::new())),
            menu_items: crate::menu_items::new_store(),
            debug: crate::debug::DebugStore::default(),
            fullscreen: Rc::new(std::cell::Cell::new(settings.fullscreen)),
            quit_requested: Rc::new(std::cell::Cell::new(false)),
            images: Rc::default(),
        };
        Ok((
            Self {
                rt,
                sprites,
                image_textures,
                font,
                palette_mtime,
                audio,
                settings,
                fullscreen_preference,
                keymap,
                pad_map,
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

        if window_closed || self.should_quit || self.lua_quit_requested.get() {
            return false;
        }

        #[cfg(web)]
        self.fit_canvas_to_css_box();

        // Logs gamepad connect / disconnect once each, so a misdetected
        // controller (e.g. Switch Pro showing as "Wireless Gamepad" and
        // falling back to the Xbox face layout) is debuggable from the
        // CLI output alone.
        self.gamepad_probe.poll(&self.rl);

        if self.reload {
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
        // Read the keys and pads from raylib once; the pause menu, the
        // Lua snapshot and the analog history all derive from this.
        let controls = crate::controller::ControllerFrame::sample(&self.rl);

        if self.config.pause_menu {
            // The labels are only read while the overlay is open (see
            // `PauseMenu::update_with`, which returns early when closed),
            // so skip the per-frame Vec + String clones during gameplay.
            // On the frame the menu opens, `draw_paused` snapshots them
            // itself.
            let menu_labels = if self.pause.open {
                crate::menu_items::snapshot_labels(&self.menu_items)
            } else {
                Vec::new()
            };
            let pause_action = self.pause.update(
                &mut self.rl,
                crate::pause::PauseFrame {
                    settings: &self.settings,
                    maps: crate::pause::Maps {
                        keymap: &self.keymap,
                        pad_map: &self.pad_map,
                    },
                    menu_items: &menu_labels,
                },
                &controls,
                &self.pad_history,
                &overlay_presses,
                dt,
            );
            if let Some(action) = pause_action {
                self.apply_pause_action(action);
            }
        }
        if self.should_quit {
            return false;
        }

        let screen_w = self.rl.get_screen_width();
        let screen_h = self.rl.get_screen_height();
        let fps = self.rl.get_fps();

        // Display/scaling diagnostic for bug reports, logged once the window
        // size has settled: game res, logical window vs physical framebuffer,
        // DPI, and the resulting fit.
        if !self.display_logged && self.elapsed > 0.05 {
            self.display_logged = true;
            let res = self.config.resolution;
            let dpi = self.rl.get_window_scale_dpi();
            let (fit, _, _) =
                game_view_transform(screen_w, screen_h, res, self.config.pixel_perfect);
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
                self.config.pixel_perfect,
                fit,
            );
        }

        // Refresh the input snapshot once per frame so the Lua-side
        // `input.*` closures see consistent values throughout `_update`
        // and `_draw`. raylib polls input once per frame anyway, so
        // sampling here matches what live calls would return.
        let prior_state = self.input_bridge.state.get();
        let mut sampled = input::InputState::sample(
            &self.rl,
            input::SampleConfig {
                res: self.config.resolution,
                pixel_perfect: self.config.pixel_perfect,
            },
            input::SampleContext {
                controls: &controls,
                keymap: &self.keymap,
                pad_map: &self.pad_map,
                history: &self.pad_history,
                prior_source: prior_state.last_source(),
                prior_pad: prior_state.last_pad(),
            },
        );
        sampled.set_touches(
            &touches,
            self.rl.get_screen_width(),
            self.rl.get_screen_height(),
            input::SampleConfig {
                res: self.config.resolution,
                pixel_perfect: self.config.pixel_perfect,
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
        self.input_bridge.state.set(sampled);
        // Snapshot after this frame's `action_pressed` reads, so next
        // frame compares the live stick against this frame's value.
        self.pad_history.record(&controls);

        // Apply any cursor-visibility toggle that user Lua requested
        // last frame (or during `_init`). Done here while `&mut rl` is
        // free, before `begin_texture_mode` borrows it.
        if let Some(visible) = self.input_bridge.pending_cursor.take() {
            input::set_mouse_visible(&mut self.rl, visible);
        }

        // Bump elapsed and mirror it into Lua before _update sees the
        // frame. Best-effort: if the Lua side has clobbered `neko`
        // somehow, don't tear down the session over it.
        self.elapsed += dt as f64;
        if let Ok(neko) = self.lua.globals().get::<LuaTable>("neko") {
            let _ = neko.set("elapsed", self.elapsed);
        }

        // Level-based, so a reset (F5 / Ctrl+R) that closes the menu
        // before its `update` still resumes audio.
        match self.pause.take_open_change() {
            Some(true) => {
                self.music.borrow_mut().pause();
                crate::audio_engine::engine().set_paused(true);
                crate::pattern_registry::set_paused_all(true);
            }
            Some(false) => {
                self.music.borrow_mut().resume();
                crate::audio_engine::engine().set_paused(false);
                crate::pattern_registry::set_paused_all(false);
            }
            None => {}
        }
        // Background pause: the UI thread silenced synth and patterns
        // when the app left the screen. Back on screen, they resume here,
        // unless the pause menu is holding them.
        #[cfg(android)]
        if crate::android::background::take_returned() && !self.pause.open {
            crate::audio_engine::engine().set_paused(false);
            crate::pattern_registry::set_paused_all(false);
        }
        self.music.borrow_mut().update();

        // Patterns keep time in the mixer (ADR 0017); this only collects
        // finished one-shots and frees what the mixer let go of.
        let _ = crate::pattern_registry::poll();

        // Focus pause: silent (no menu overlay), so the game freezes on
        // its last frame while the window is unfocused and picks up
        // where it left off on refocus. Audio keeps playing, and the
        // gamepad is already ignored while unfocused (`input.rs`).
        let focus_paused = self.config.pause_on_focus_lost && !self.rl.is_window_focused();

        if self.pause.open {
            self.run_draw(dt, fps);
            self.draw_paused();
        } else if focus_paused {
            self.run_draw(dt, fps);
        } else {
            // Decay juice timers with real wall-clock dt before
            // anything reads them, so hitstop/shake/flash/slow_mo
            // expire on schedule even when slow_mo is active.
            self.effects.borrow_mut().tick(dt);
            let frozen = self.effects.borrow().frozen();
            let scaled_dt = dt * self.effects.borrow().time_scale();
            if !frozen {
                self.run_update(scaled_dt);
            }
            self.run_draw(dt, fps);
        }

        self.shader
            .borrow_mut()
            .apply_pending(&mut self.rl, &self.thread, self.vfs.as_ref());

        #[cfg(desktop)]
        if let Some(recorder) = self.recorder.as_mut() {
            recorder.capture(&self.rt, dt, self.config.resolution);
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
        // before touching mlua's allocator. Passing `&self.lua` rather
        // than a pre-fetched `used_memory()` keeps the off-path at a
        // single bool check.
        self.diag.record(dt, &self.lua);
        true
    }

    /// Emits the verbose-mode startup snapshot. One-shot, called from
    /// `run()` after `Session::new` finishes (so `_init` has executed
    /// and the Lua heap reflects steady-state). No-op when
    /// `NEKOMATA_VERBOSE` isn't set.
    fn emit_startup_snapshot(&self) {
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
            game_w: self.config.resolution.w,
            game_h: self.config.resolution.h,
            pixel_perfect: self.config.pixel_perfect,
            sprite_size: self.config.sprite_size,
            pause_menu: self.config.pause_menu,
            // `palette_mtime` is only populated when a `palette.png`
            // exists in the project; the default Pico-8 palette has no
            // mtime.
            palette_custom: self.palette_mtime.is_some(),
            // `user_font` aliases `font` when no `font.png` is present.
            // Compare addresses to distinguish "bundled" from "custom".
            font_custom: !std::ptr::eq(self.user_font as *const _, self.font as *const _),
            script_name: &script_name,
            lua_heap_bytes: self.lua.used_memory(),
        };
        snap.emit();
    }

    /// Renders the pause overlay onto the RT in place of `_draw`. Split
    /// out so the borrow-splitting destructure stays local.
    fn draw_paused(&mut self) {
        let family = self.input_bridge.state.get().gamepad_family();
        // Name the overlay's "1" / "2" when the player is pressing it,
        // as long as it has both buttons to confirm and back out with.
        let hint = if self.pause.touch_pressed_last()
            && self.touch_overlay.has_button(input::ACTION_BTN1)
            && self.touch_overlay.has_button(input::ACTION_BTN2)
        {
            crate::pause::HintSource::Touch
        } else {
            crate::pause::HintSource::Device(self.input_bridge.state.get().last_source())
        };
        let res = self.config.resolution;
        let Self {
            rl,
            thread,
            rt,
            pause,
            font,
            settings,
            keymap,
            pad_map,
            menu_items,
            ..
        } = self;
        let menu_labels = crate::menu_items::snapshot_labels(menu_items);
        let mut d_rt = rl.begin_texture_mode(thread, rt);
        let frame = crate::pause::PauseFrame {
            settings,
            maps: crate::pause::Maps { keymap, pad_map },
            menu_items: &menu_labels,
        };
        pause.draw(&mut d_rt, font, frame, family, hint, res);
    }

    fn maybe_reload_assets(&mut self) {
        // Script reload: re-exec on mtime change to either any `.lua`
        // file or any file under `data/`. The latter so editing a
        // level JSON re-runs the chunk and any top-level
        // `neko.read_json` calls pick up the new bytes. Errors are
        // logged and the previous callbacks keep running so a half-
        // saved file can't kill the session.
        let new_mtime = self.vfs.freshest_lua_mtime();
        let new_data_mtime = self.vfs.freshest_data_mtime();
        let lua_changed = new_mtime.is_some() && new_mtime != self.last_modified;
        let data_changed = new_data_mtime.is_some() && new_data_mtime != self.last_data_mtime;
        if lua_changed || data_changed {
            match reload_script(
                &self.lua,
                self.vfs.as_ref(),
                self.last_reload_mtime,
                &mut self.callbacks,
            ) {
                ScriptReload::Reloaded => {
                    let cause = if lua_changed { "" } else { " (data/)" };
                    crate::msg::info!(
                        "reloaded {} & required dependents{cause}",
                        self.vfs.script_name()
                    );
                    self.last_error = None;
                    self.last_reload_mtime = new_mtime;
                    crate::pattern_registry::stop_all();
                }
                failed @ (ScriptReload::Skipped(_) | ScriptReload::RuntimeError(_)) => {
                    let msg = failed.to_string();
                    crate::msg::err!("{}", msg);
                    self.last_error = Some(msg);
                }
            }
            // Cache the pre-reload values rather than re-stat'ing after
            // the reload: any save that landed during load_script will
            // bump the next freshest_*_mtime past these captured values
            // and re-trigger reload. The old re-stat approach silently
            // swallowed mid-reload saves.
            self.last_modified = new_mtime;
            self.last_data_mtime = new_data_mtime;
        }

        if self
            .sprites
            .reload_if_changed(&mut self.rl, &self.thread, self.vfs.as_ref())
        {
            crate::msg::info!("reloaded sprites.png");
        }

        if self
            .image_textures
            .reload_if_changed(&mut self.rl, &self.thread, self.vfs.as_ref())
        {
            let mut images = self.images.borrow_mut();
            images.rescan(&self.vfs);
            crate::msg::info!("reloaded images/ ({} image(s))", images.len());
        }

        let new_palette_mtime = self.vfs.palette_mtime();
        if new_palette_mtime != self.palette_mtime {
            self.palette_mtime = new_palette_mtime;
            if new_palette_mtime.is_some() {
                load_palette_from_vfs(self.vfs.as_ref());
            } else {
                // File deleted: fall back to the engine default.
                crate::palette::set_active(crate::palette::Palette::pico8());
                crate::msg::info!("palette.png removed, restoring default palette");
            }
        }

        if let Some(a) = self.audio
            && self
                .sfx
                .borrow_mut()
                .reload_if_changed(a, self.vfs.as_ref())
        {
            crate::msg::info!("reloaded sfx ({} sound(s))", self.sfx.borrow().len());
        }

        if let Some(a) = self.audio
            && self
                .music
                .borrow_mut()
                .reload_if_changed(a, self.vfs.as_ref())
        {
            crate::msg::info!("reloaded music ({} track(s))", self.music.borrow().len());
        }

        if self
            .shader
            .borrow_mut()
            .reload_if_changed(&mut self.rl, &self.thread, self.vfs.as_ref())
        {
            crate::msg::info!("reloaded shader");
        }
    }

    /// The engine handles this session's Lua APIs close over, for
    /// handing to a fresh game Lua state on **reset**.
    fn engine_link(&self) -> EngineLink {
        EngineLink {
            user_font: Some(self.user_font),
            input: self.input_bridge.clone(),
            game_id: self.game_id.clone(),
            sfx: Rc::clone(&self.sfx),
            music: Rc::clone(&self.music),
            shader: Rc::clone(&self.shader),
            effects: Rc::clone(&self.effects),
            menu_items: Rc::clone(&self.menu_items),
            debug: Rc::clone(&self.debug),
            fullscreen: Rc::clone(&self.fullscreen_state),
            quit_requested: Rc::clone(&self.lua_quit_requested),
            images: Rc::clone(&self.images),
        }
    }

    /// **Reset**: rebuilds the game's Lua state from scratch
    /// (`reset_game_lua`) and runs `_init` again. Used by the F5 /
    /// Ctrl+R / Cmd+R hotkey and the pause-menu Reset Game item. Engine
    /// state (window, render target, settings, input maps, save data,
    /// loaded assets) survives; the session keeps its config, since the
    /// window and render target were sized from it.
    fn reset_game(&mut self) {
        // Release held synth voices so a sustained tone doesn't survive the wipe.
        crate::audio_engine::engine().post(crate::audio_engine::Event::StopAll);
        crate::pattern_registry::stop_all();
        let link = self.engine_link();
        let game = match reset_game_lua(
            &mut self.pause,
            &self.lua,
            &self.vfs,
            self.dev,
            self.config.lua_vm,
            link,
        ) {
            Ok(game) => game,
            Err(e) => {
                let msg = format!("reset: {e}");
                crate::msg::err!("{msg}");
                self.last_error = Some(msg);
                return;
            }
        };
        let (old, new) = (&self.config, &game.config);
        if old.resolution.w != new.resolution.w
            || old.resolution.h != new.resolution.h
            || old.sprite_size != new.sprite_size
        {
            crate::msg::warn!("reset: game size changes in _config apply on restart");
        }
        self.lua = game.lua;
        self.callbacks = Callbacks::bind(&self.lua);
        self.last_error = game.last_error;
        if self.last_error.is_none() {
            crate::msg::info!("reset");
        }
    }

    /// Invokes a Lua-registered pause menu callback by index, then
    /// closes the menu unless the callback returned Lua `true`.
    /// Lookup failures and callback errors are logged via the same
    /// pattern as `_update` / `_draw` errors so a broken callback
    /// doesn't crash the engine.
    fn fire_menu_item(&mut self, idx: usize) {
        let key = {
            let items = self.menu_items.borrow();
            let Some(item) = items.get(idx) else {
                crate::msg::warn!("menu_item: index {idx} out of range, ignoring");
                return;
            };
            // We can't hold the items borrow across the Lua call
            // because the callback might call `neko.clear_menu_items`
            // or register a fresh item, both of which need a mutable
            // borrow. Clone the key out, drop the borrow, then call.
            match self.lua.registry_value::<LuaFunction>(&item.callback) {
                Ok(f) => f,
                Err(e) => {
                    crate::msg::err!("menu_item callback lookup: {e}");
                    return;
                }
            }
        };
        let stay_open = match key.call::<LuaValue>(()) {
            Ok(LuaValue::Boolean(true)) => true,
            Ok(_) => false,
            Err(e) => {
                let msg = format!("menu_item callback: {e}");
                crate::msg::err!("{msg}");
                self.last_error = Some(msg);
                false
            }
        };
        if !stay_open {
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
        self.fullscreen_state.set(self.settings.fullscreen);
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
        if let Err(e) = crate::settings::write(&self.game_id, &saved) {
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
        if self.fullscreen_state.get() != self.settings.fullscreen {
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
            self.music.borrow_mut().set_volume(m);
            self.sfx.borrow_mut().set_volume(s);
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
                    self.config.resolution,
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
                self.music.borrow_mut().set_volume(v);
                crate::audio_engine::engine().set_music_volume(v);
                self.write_settings();
            }
            PauseAction::SetSfxVolume(v) => {
                let v = v.clamp(0.0, 1.0);
                self.settings.sfx_volume = v;
                self.sfx.borrow_mut().set_volume(v);
                crate::audio_engine::engine().set_sfx_volume(v);
                self.write_settings();
            }
            PauseAction::ToggleFullscreen => {
                self.toggle_fullscreen();
            }
            PauseAction::ResetGame => {
                self.reset_game();
            }
            PauseAction::ClearSave => match crate::save::clear_save(&self.game_id) {
                Ok(()) => crate::msg::info!("save data cleared"),
                Err(e) => crate::msg::err!("save clear failed: {e}"),
            },
            PauseAction::SetKeymap(km) => {
                self.keymap = km;
                if let Err(e) = crate::keymap::write(&self.game_id, &self.keymap) {
                    crate::msg::err!("keymap write failed: {e}");
                }
            }
            PauseAction::SetGamepadMap(pm) => {
                self.pad_map = pm;
                if let Err(e) = crate::pad_map::write(&self.game_id, &self.pad_map) {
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

    fn run_update(&mut self, dt: f32) {
        let sprite_size = self.config.sprite_size;
        let Self {
            lua,
            callbacks: Callbacks { update, .. },
            last_error,
            screen_pixels,
            screen_px_used,
            sprites,
            rt,
            ..
        } = self;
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
                gfx_tbl.set(
                    "get_px",
                    wrap(lua, get_px, "gfx.get_px", &["number", "number"])?,
                )?;
                let get_spr_px = scope.create_function(|_, (idx, x, y): (i32, f32, f32)| {
                    Ok(crate::pixels::read_sprite(
                        sprite_pixels_ref,
                        sprite_size,
                        idx,
                        x,
                        y,
                    ))
                })?;
                gfx_tbl.set(
                    "get_spr_px",
                    wrap(
                        lua,
                        get_spr_px,
                        "gfx.get_spr_px",
                        &["i32", "number", "number"],
                    )?,
                )?;

                update_fn.call::<()>(dt)?;
                Ok(())
            }),
        );
        if let Some(Some(pixels)) = first_snapshot.into_inner() {
            *screen_pixels = Some(pixels);
        }
    }

    fn run_draw(&mut self, dt: f32, fps: u32) {
        let flash_overlay = self.effects.borrow().flash_overlay();
        let res = self.config.resolution;
        let sprite_size = self.config.sprite_size;
        let Self {
            lua,
            rl,
            thread,
            rt,
            sprites,
            image_textures,
            images,
            screen_pixels,
            font,
            user_font,
            callbacks: Callbacks { draw, .. },
            last_error,
            show_debug,
            debug,
            dev,
            last_clear,
            camera,
            screen_px_used,
            ..
        } = self;
        camera.set(Camera::default());
        let mut d_rt = rl.begin_texture_mode(thread, rt);
        // Keep the RT's alpha opaque while drawing into it so alpha
        // values blend the way they do in an art tool.
        begin_rt_blend();
        if let Some(draw_fn) = draw.as_ref() {
            let d_rt_cell = std::cell::RefCell::new(&mut d_rt);
            let sprites_ref = sprites.texture();
            let image_textures_ref: &ImageTextures = image_textures;
            let images_ref: &std::cell::RefCell<ImageIndex> = images;
            let sprite_pixels_ref: Option<&crate::pixels::Pixels> = sprites.pixels();
            let screen_pixels_ref: Option<&crate::pixels::Pixels> = screen_pixels.as_ref();
            let screen_px_used_ref: &std::cell::Cell<bool> = screen_px_used;
            let font_ref: &Font = user_font;
            // `gfx.spr_batch`'s copy of its positions table, reused by
            // every batch this frame.
            let batch_buf: std::cell::RefCell<Vec<LuaValue>> = Default::default();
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
                    gfx_tbl.set("img", wrap(lua, img, "gfx.img", GFX_IMG_ARGS)?)?;
                    gfx_tbl.set("img_ex", wrap(lua, img_ex, "gfx.img_ex", GFX_IMG_EX_ARGS)?)?;
                    gfx_tbl.set(
                        "img_sspr",
                        wrap(lua, img_sspr, "gfx.img_sspr", GFX_IMG_SSPR_ARGS)?,
                    )?;
                    gfx_tbl.set(
                        "img_sspr_ex",
                        wrap(lua, img_sspr_ex, "gfx.img_sspr_ex", GFX_IMG_SSPR_EX_ARGS)?,
                    )?;
                    gfx_tbl.set("clear", wrap(lua, clear, "gfx.clear", &["i32"])?)?;
                    gfx_tbl.set(
                        "text",
                        wrap(lua, text, "gfx.text", crate::api::GFX_TEXT_ARGS)?,
                    )?;
                    gfx_tbl.set(
                        "text_ex",
                        wrap(lua, text_ex, "gfx.text_ex", crate::api::GFX_TEXT_EX_ARGS)?,
                    )?;
                    gfx_tbl.set(
                        "rect",
                        wrap(
                            lua,
                            rect,
                            "gfx.rect",
                            &["number", "number", "number", "number", "i32", "number?"],
                        )?,
                    )?;
                    gfx_tbl.set(
                        "rect_fill",
                        wrap(
                            lua,
                            rect_fill,
                            "gfx.rect_fill",
                            &["number", "number", "number", "number", "i32", "number?"],
                        )?,
                    )?;
                    gfx_tbl.set(
                        "circ",
                        wrap(
                            lua,
                            circ,
                            "gfx.circ",
                            &["number", "number", "number", "i32", "number?"],
                        )?,
                    )?;
                    gfx_tbl.set(
                        "circ_fill",
                        wrap(
                            lua,
                            circ_fill,
                            "gfx.circ_fill",
                            &["number", "number", "number", "i32", "number?"],
                        )?,
                    )?;
                    gfx_tbl.set(
                        "line",
                        wrap(
                            lua,
                            line,
                            "gfx.line",
                            &["number", "number", "number", "number", "i32", "number?"],
                        )?,
                    )?;
                    gfx_tbl.set(
                        "rect_ex",
                        wrap(
                            lua,
                            rect_ex,
                            "gfx.rect_ex",
                            &[
                                "number", "number", "number", "number", "number", "i32",
                                "number?",
                            ],
                        )?,
                    )?;
                    gfx_tbl.set(
                        "circ_ex",
                        wrap(
                            lua,
                            circ_ex,
                            "gfx.circ_ex",
                            &["number", "number", "number", "number", "i32", "number?"],
                        )?,
                    )?;
                    gfx_tbl.set(
                        "line_ex",
                        wrap(
                            lua,
                            line_ex,
                            "gfx.line_ex",
                            &[
                                "number", "number", "number", "number", "number", "i32",
                                "number?",
                            ],
                        )?,
                    )?;
                    gfx_tbl.set(
                        "tri",
                        wrap(
                            lua,
                            tri,
                            "gfx.tri",
                            &[
                                "number", "number", "number", "number", "number", "number",
                                "i32", "number?",
                            ],
                        )?,
                    )?;
                    gfx_tbl.set(
                        "tri_fill",
                        wrap(
                            lua,
                            tri_fill,
                            "gfx.tri_fill",
                            &[
                                "number", "number", "number", "number", "number", "number",
                                "i32", "number?",
                            ],
                        )?,
                    )?;
                    gfx_tbl.set(
                        "px",
                        wrap(
                            lua,
                            px,
                            "gfx.px",
                            &["number", "number", "i32", "number?"],
                        )?,
                    )?;
                    gfx_tbl.set(
                        "spr",
                        wrap(
                            lua,
                            spr,
                            "gfx.spr",
                            &["i32", "number", "number", "number?"],
                        )?,
                    )?;
                    gfx_tbl.set(
                        "spr_batch",
                        wrap(
                            lua,
                            spr_batch,
                            "gfx.spr_batch",
                            GFX_SPR_BATCH_ARGS,
                        )?,
                    )?;
                    gfx_tbl.set(
                        "spr_batch_ex",
                        wrap(
                            lua,
                            spr_batch_ex,
                            "gfx.spr_batch_ex",
                            GFX_SPR_BATCH_EX_ARGS,
                        )?,
                    )?;
                    gfx_tbl.set(
                        "spr_ex",
                        wrap(
                            lua,
                            spr_ex,
                            "gfx.spr_ex",
                            &[
                                "i32", "number", "number", "boolean", "boolean", "number",
                                "i32", "number",
                            ],
                        )?,
                    )?;
                    gfx_tbl.set(
                        "sspr",
                        wrap(
                            lua,
                            sspr,
                            "gfx.sspr",
                            &[
                                "number", "number", "number", "number", "number", "number",
                                "number?",
                            ],
                        )?,
                    )?;
                    gfx_tbl.set(
                        "sspr_ex",
                        wrap(
                            lua,
                            sspr_ex,
                            "gfx.sspr_ex",
                            &[
                                "number", "number", "number", "number", "number", "number",
                                "number", "number", "boolean", "boolean", "number", "i32",
                                "number",
                            ],
                        )?,
                    )?;

                    let get_px = scope.create_function(|_, (x, y): (f32, f32)| {
                        screen_px_used_ref.set(true);
                        Ok(crate::pixels::read_screen(screen_pixels_ref, x, y))
                    })?;
                    gfx_tbl.set(
                        "get_px",
                        wrap(lua, get_px, "gfx.get_px", &["number", "number"])?,
                    )?;
                    let get_spr_px = scope.create_function(|_, (idx, x, y): (i32, f32, f32)| {
                        Ok(crate::pixels::read_sprite(
                            sprite_pixels_ref,
                            sprite_size,
                            idx,
                            x,
                            y,
                        ))
                    })?;
                    gfx_tbl.set(
                        "get_spr_px",
                        wrap(
                            lua,
                            get_spr_px,
                            "gfx.get_spr_px",
                            &["i32", "number", "number"],
                        )?,
                    )?;

                    let set_camera =
                        scope.create_function(|_, (x, y): (Option<f64>, Option<f64>)| {
                            let mut cam = camera.get();
                            let prev = match (x, y) {
                                (Some(x), Some(y)) => cam.set(x, y),
                                // `gfx_camera_binding` lets only both or
                                // neither through.
                                _ => cam.reset(),
                            };
                            camera.set(cam);
                            translation.replace(cam.offset());
                            Ok(prev)
                        })?;
                    gfx_tbl.set(
                        "camera",
                        crate::api::gfx_camera_binding(lua, set_camera)?,
                    )?;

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
        if let Some((w, h)) =
            crate::render::canvas_backing_size(css_w, css_h, dpr, self.config.resolution, current)
        {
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
            self.effects.borrow_mut().shake_offset()
        };
        let mut d = self.rl.begin_drawing(&self.thread);
        d.clear_background(Color::BLACK);
        // Fill the unshaken game viewport with the most recent
        // `gfx.clear` color so the strips exposed at the shifted
        // RT's edges read as the game's bg, not letterbox black.
        // Letterbox bars stay black (window clear above). Skipped
        // when no shake is active, since the RT blit covers the
        // full viewport in that case.
        let res = self.config.resolution;
        if shake != (0.0, 0.0) {
            let (scale, top_left_x, top_left_y) =
                game_view_transform(screen_w, screen_h, res, self.config.pixel_perfect);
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
            let mut sm = self.shader.borrow_mut();
            if let Some(shader) = sm.active_shader_mut() {
                let mut s = d.begin_shader_mode(shader);
                draw_render_target(
                    &mut s,
                    &mut self.rt,
                    screen_w,
                    screen_h,
                    res,
                    self.config.pixel_perfect,
                    shake,
                );
            } else {
                draw_render_target(
                    &mut d,
                    &mut self.rt,
                    screen_w,
                    screen_h,
                    res,
                    self.config.pixel_perfect,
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
        if let Some(ref err) = self.last_error {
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
/// game then runs silent rather than not at all.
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
    let session = Session::new(vfs, dev, force_fullscreen)?;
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
        while session.frame() {}
        Ok(())
    }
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
    if web_loop.pacer.tick(now) {
        web_loop.session.frame();
    }
}

#[cfg(web)]
fn run_emscripten(session: Box<Session>) {
    // `Box::into_raw` gives us a stable pointer; the browser owns the
    // pointer for the rest of the program (the tab being closed reclaims
    // it). simulate_infinite_loop=1 tells emscripten to throw a JS
    // unwinding exception so control never returns to us.
    let pacer = crate::frame_pacer::FramePacer::new(session.config.max_fps);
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

    /// An in-memory **project**: each `(path, source)` pair becomes a
    /// bundle file, served through the same VFS a shipped game uses.
    /// [`build_game`] with the Lua VM decided as `Session::new` decides it.
    fn build_game_for(
        vfs: &Rc<dyn VirtualFs>,
        dev: bool,
        link: impl FnOnce(&Config) -> crate::Result<EngineLink>,
    ) -> crate::Result<GameLua> {
        build_game(vfs, dev, crate::config::declared_lua_vm(vfs), link)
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
    fn load_example(script: &str) -> GameLua {
        let vfs: Rc<dyn VirtualFs> = Rc::new(crate::vfs::FsBacked::from_script_path(
            std::path::Path::new(script),
        ));
        let game = build_game_for(&vfs, true, headless_link).unwrap();
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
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
        let game = build_game_for(&project(&[("main.lua", main)]), false, headless_link).unwrap();
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
        for (global, line) in [("Sfx", 3), ("Music", 8)] {
            let (ok, err): (bool, String) = game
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
        let game = build_game_for(&vfs, false, |c: &Config| {
            let mut link = headless_link(c)?;
            link.user_font = Some(crate::font::bundled_for_measuring());
            Ok(link)
        })
        .unwrap();
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
        game.lua.load("return W, H").eval().unwrap()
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
            Ok(g) => g.last_error.expect("a string scale must error"),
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
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
        let calls: Vec<String> = game.lua.load("return Calls").eval().unwrap();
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
        let game = build_game_for(&vfs, false, |config| {
            linked_width = Some(config.resolution.w);
            headless_link(config)
        })
        .unwrap();
        assert_eq!(linked_width, Some(200.0));
        assert_eq!(game.config.resolution.w, 200.0);
        let seen: Vec<f32> = game.lua.load("return Seen").eval().unwrap();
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
                "gfx", "input", "sfx", "music", "synth", "pattern", "effect",
                "neko", "util", "anim",
                "input.pressed", "music.play", "synth.sfx", "pattern.play",
                "effect.flash", "neko.menu_item", "neko.save", "neko.load",
                "neko.read_json", "neko.measure_text", "neko.toggle_fullscreen",
                "neko.quit", "neko.debug.set", "neko.debug.get", "util.clamp",
                "gfx.spr_batch", "gfx.spr_batch_ex", "anim.frame", "anim.events",
              }) do has(p) end
            end
            "#,
        )]);
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
        let present: Vec<String> = game.lua.load("return Present").eval().unwrap();
        assert_eq!(present.len(), 29, "missing from _init: {present:?}");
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
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
        let (w, h, has, mw, mh, has_miss): (i32, i32, bool, LuaValue, LuaValue, bool) = game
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
        let check = |game: &GameLua, when: &str| {
            assert!(game.last_error.is_none(), "{when}: {:?}", game.last_error);
            let fns: Vec<String> = game.lua.load("return ImgFns").eval().unwrap();
            assert_eq!(fns.len(), 6, "{when}, missing from _init: {fns:?}");
            let w: i32 = game.lua.load("return HeroW").eval().unwrap();
            assert_eq!(w, 24, "{when}");
        };
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        check(&game, "first build");
        let game = reset_game_lua(
            &mut PauseMenu::new(),
            &game.lua,
            &vfs,
            false,
            game.config.lua_vm,
            game.link.clone(),
        )
        .unwrap();
        check(&game, "after reset");
    }

    /// Every `gfx` function a built game sees, the image functions
    /// included, is declared in the LSP stubs so it autocompletes.
    #[test]
    fn every_gfx_function_the_builder_registers_is_in_the_api_stubs() {
        let meta = include_str!("../meta/nekomata.lua");
        let vfs = project(&[("main.lua", "")]);
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        let gfx: LuaTable = game.lua.globals().get("gfx").unwrap();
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
        names.extend(draw_time_gfx_functions());
        for name in &names {
            assert!(
                meta.contains(&format!("function gfx.{name}(")),
                "meta/nekomata.lua is missing `function gfx.{name}(...)`"
            );
        }
    }

    /// The `gfx` functions `run_draw` registers for `_draw` only, read
    /// from its source text rather than from the `gfx` table `_draw`
    /// sees: running `_draw` needs a window (there is no headless
    /// display), and each name is set next to its own scoped closure
    /// over the frame's draw handle, so there is no list to share. Some
    /// of these (`gfx.camera`) exist nowhere else, so this is what keeps
    /// their meta stubs checked. It guards against a draw-time function
    /// missing from `meta/nekomata.lua`; it can't catch a `gfx_tbl.set`
    /// with a non-literal name, which `expect` below rejects.
    fn draw_time_gfx_functions() -> Vec<String> {
        let src = include_str!("session.rs");
        let start = src
            .find("    fn run_draw(")
            .expect("run_draw in session.rs");
        let body = &src[start..];
        let body = &body[..body[1..].find("\n    fn ").map_or(body.len(), |i| i + 1)];
        let mut names = Vec::new();
        for (at, _) in body.match_indices("gfx_tbl.set(") {
            let rest = body[at + "gfx_tbl.set(".len()..].trim_start();
            let name = rest
                .strip_prefix('"')
                .and_then(|r| r.split_once('"'))
                .map(|(name, _)| name)
                .expect("gfx_tbl.set takes a string literal name");
            names.push(name.to_string());
        }
        names
    }

    #[test]
    fn draw_registers_the_camera_with_the_other_drawing_functions() {
        let names = draw_time_gfx_functions();
        for name in ["clear", "px", "spr", "get_px", "camera"] {
            assert!(
                names.iter().any(|n| n == name),
                "_draw doesn't register gfx.{name}: {names:?}"
            );
        }
    }

    #[test]
    fn build_game_loads_main_and_its_modules_through_the_vfs() {
        let vfs = project(&[
            ("main.lua", r#"Player = require("player")"#),
            ("player.lua", "return { hp = 3 }"),
        ]);
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
        let hp: i32 = game.lua.load("return Player.hp").eval().unwrap();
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
        let game = build_game_for(&vfs, true, headless_link).unwrap();
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
        let has_state: bool = game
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
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
        let count: i64 = game
            .lua
            .load("for _ = 1, 10 do _update(1/60) end return State.count")
            .eval()
            .unwrap();
        assert!(count > 0, "_init spawns the first batch of cats");
        // The on-screen hints name each control's binding.
        let labels: Vec<Option<String>> = game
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
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
        let lua = &game.lua;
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
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
        let (start, after_step, still_on, after_stop, stopped): (i64, i64, bool, i64, bool) = game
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
        let game = load_example("examples/luajit/main.lua");
        assert_eq!(game.config.lua_vm, LuaVm::Luajit);
        let failed: Vec<String> = game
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
        let reloads: i64 = game.lua.load("return Reloads").eval().unwrap();
        assert_eq!(reloads, 0, "a fresh VM has not reloaded yet");
    }

    /// The animation example loads its animation file and plays it: idle
    /// with no input, and a bonk that reports its event and then ends.
    #[test]
    fn the_animation_example_plays_its_animation_file() {
        let game = load_example("examples/animation/main.lua");
        let (name, spr, bonk_events, done): (String, i64, String, bool) = game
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
        let game = load_example("examples/util.lua");
        let counts: Vec<i64> = game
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
        let game = load_example("examples/scrolling/main.lua");
        let cams: Vec<f64> = game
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

    /// The Pico-8 shim's `camera` persists as in Pico-8: every shim
    /// drawing call re-applies it through `gfx.camera`, frame after
    /// frame, until `camera()` puts it back at the origin. `camera`
    /// returns the previous position.
    #[test]
    fn the_pico8_shim_camera_persists_across_draw_calls() {
        let game = load_example("examples/pico8/main.lua");
        let log: Vec<String> = game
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
        let game = load_example("examples/pico8/main.lua");
        let cams: Vec<f64> = game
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
        let game = load_example("examples/scene_switching/main.lua");
        let (launch, fade_out, fade_in, after, back): (
            Vec<f64>,
            Vec<f64>,
            Vec<f64>,
            String,
            String,
        ) = game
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
                         if State.current_scene == from then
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
                     local after = State.current_scene .. ' ' .. overlay()
                     run_fade('gameplay')
                     return launch, fade_out, fade_in, after, State.current_scene",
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

    /// The band example loads its pattern and patch files and plays the
    /// verse, then switches to the chorus.
    #[test]
    fn the_band_example_plays_its_pattern_files() {
        let _guard = crate::audio_engine::ENGINE_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let game = load_example("examples/band/main.lua");
        let (verse, chorus): (bool, bool) = game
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
        let _ = crate::pattern_registry::stop_all();
    }

    /// The examples that play synth sounds play instruments: each starts
    /// its song or drone headless, and jumper's sound effects (the land
    /// thud and coin jingle one instrument of two parts each) and the
    /// synth example's models all play.
    #[test]
    fn the_synth_examples_play_instruments() {
        let _guard = crate::audio_engine::ENGINE_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for script in ["examples/jumper.lua", "examples/glide.lua"] {
            let game = load_example(script);
            let started: bool = game
                .lua
                .load("_update(1 / 60) return Song ~= nil and not SongStale")
                .eval()
                .unwrap_or_else(|e| panic!("{script}: {e}"));
            assert!(started, "{script} starts its song");
            let _ = crate::pattern_registry::stop_all();
        }
        let sound = load_example("examples/sound/main.lua");
        let drone: Option<u32> = sound.lua.load("return State.drone").eval().unwrap();
        assert!(drone.is_some(), "the sound example's drone plays");

        // Each example's top-level locals are in scope at the end of its
        // chunk: play them from there.
        let play = |script: &str, tail: &str| {
            let game = load_example(script);
            let src = std::fs::read_to_string(script).unwrap();
            // The examples use compound operators, which the engine's
            // preprocessor expands before loading.
            let src = crate::preprocess::preprocess(
                format!("{src}\n{tail}").as_bytes(),
                crate::lua_vm::LuaVm::Lua55,
            )
            .unwrap();
            game.lua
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
        play(
            "examples/synth.lua",
            "for _, m in ipairs(MODELS) do synth.sfx({ model = m }) end",
        );
        crate::audio_engine::engine().post(crate::audio_engine::Event::StopAll);
    }

    /// A pattern names its tracks' sounds `instruments`; the key patches
    /// had is an error that says how to move on.
    #[test]
    fn pattern_compile_refuses_the_retired_patches_key_and_says_how_to_migrate() {
        let _guard = crate::audio_engine::ENGINE_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let vfs = project(&[("main.lua", "")]);
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        let compile = |key: &str| {
            game.lua
                .load(format!(
                    "return pattern.compile({{ lead = 'C4' }}, {{ {key} = {{ lead = {{}} }} }})"
                ))
                .eval::<mlua::Value>()
        };
        assert!(compile("instruments").is_ok());
        let err = compile("patches").unwrap_err().to_string();
        assert!(
            err.contains("`opts.patches` is now `opts.instruments`")
                && err.contains("nekomata migrate"),
            "{err}"
        );
        let _ = crate::pattern_registry::stop_all();
    }

    /// The waveform constants are gone; reading one says how to move on,
    /// and the other `synth` names still read as they did.
    #[test]
    fn a_retired_waveform_constant_is_an_error_that_says_how_to_migrate() {
        let vfs = project(&[("main.lua", "")]);
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        for name in ["SINE", "SAW", "SQUARE", "NOISE", "TRIANGLE"] {
            let err = game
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
        let _guard = crate::audio_engine::ENGINE_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        engine().install_part_renderers_for_test();
        // Let voices other tests left finish.
        engine().post(Event::StopAll);
        engine().render_for_test(48_000);
        assert!(engine().active_owners().is_empty());

        let vfs = project(&[("main.lua", "")]);
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        let id: u32 = game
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

        game.lua.load(format!("synth.stop({id})")).exec().unwrap();
        engine().render_for_test(4_800);
        assert!(engine().active_owners().is_empty(), "its id stopped it");

        let err = game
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
        let _guard = crate::audio_engine::ENGINE_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        engine().install_part_renderers_for_test();
        // Let voices other tests left finish.
        engine().post(Event::StopAll);
        engine().render_for_test(48_000);
        assert!(engine().active_owners().is_empty());

        let vfs = project(&[("main.lua", "")]);
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        let id: u32 = game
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

        game.lua.load(format!("synth.stop({id})")).exec().unwrap();
        engine().render_for_test(4_800);
        assert!(
            engine().active_owners().is_empty(),
            "its id stopped both parts"
        );

        let err = game
            .lua
            .load("synth.sfx({ parts = { {}, {}, {} } })")
            .exec()
            .unwrap_err()
            .to_string();
        assert!(err.contains("at most two parts"), "{err}");
    }

    /// A pattern file links a two-part instrument file, one of whose parts
    /// links a word file, and `pattern.compile` plays it.
    #[test]
    fn pattern_compile_plays_the_instrument_files_a_pattern_file_links() {
        let _guard = crate::audio_engine::ENGINE_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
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
                "patterns/song.lua",
                "return {
  tracks = { duo = { \"C4\", \"E4\" } },
  opts = { bpm = 120, instruments = { duo = require(\"instruments.duo\") } },
}
",
            ),
        ]);
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        let handle: u64 = game
            .lua
            .load(
                "local song = require('patterns.song')
                 return pattern.compile(song.tracks, song.opts)",
            )
            .eval()
            .unwrap();
        let song = crate::pattern_registry::compiled(crate::pattern::PatternHandle::new(handle))
            .expect("compiled");
        let duo = song.tracks[0].patch;
        assert_eq!((duo.freq_hz, duo.volume), (Some(220.0), Some(0.5)));
        let [speech, hat] = duo.parts.map(Option::unwrap);
        assert!(speech.words.is_some(), "the word file's word");
        assert_eq!(
            (hat.pin_hz, hat.delay_ms, hat.amp),
            (Some(8000.0), Some(15.0), Some(0.4))
        );
        assert!(hat.mods.is_some());
    }

    /// `pattern.compile` takes an instrument for each track, and a flat
    /// patch table as an instrument of one part.
    #[test]
    fn pattern_compile_plays_an_instrument_on_each_track() {
        let _guard = crate::audio_engine::ENGINE_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let vfs = project(&[("main.lua", "")]);
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        let (multi, single): (u64, u64) = game
            .lua
            .load(
                "local lead = { volume = 0.5, slide_ms = 30, parts = {
                     { model = synth.VA, transpose = 12 },
                     { model = synth.PARTICLE, pin = 2000, delay = 10 } } }
                 local bass = { model = synth.CHIPTUNE, volume = 0.7 }
                 local multi = pattern.compile({ lead = 'C4, E4', bass = 'C2' },
                     { instruments = { lead = lead, bass = bass } })
                 local single = pattern.compile('C4', { instrument = lead })
                 return multi, single",
            )
            .eval()
            .unwrap();
        let multi = crate::pattern_registry::compiled(crate::pattern::PatternHandle::new(multi))
            .expect("compiled");
        let single = crate::pattern_registry::compiled(crate::pattern::PatternHandle::new(single))
            .expect("compiled");
        let track = |p: &crate::pattern::Pattern, name: &str| {
            p.tracks.iter().find(|t| t.name == name).unwrap().patch
        };
        for lead in [track(&multi, "lead"), single.tracks[0].patch] {
            let [first, second] = lead.parts.map(Option::unwrap);
            assert_eq!(first.transpose, Some(12.0));
            assert_eq!((second.pin_hz, second.delay_ms), (Some(2000.0), Some(10.0)));
            assert_eq!(lead.volume, Some(0.5));
            assert_eq!(lead.slide_ms, Some(30.0), "the instrument's slide time");
        }
        let bass = track(&multi, "bass");
        assert_eq!(bass.volume, Some(0.7));
        assert_eq!(bass.parts[0].unwrap().model, Some(21), "one part");
        assert!(bass.parts[1].is_none());
        let _ = crate::pattern_registry::stop_all();
    }

    #[test]
    fn build_game_records_script_errors_instead_of_failing() {
        let vfs = project(&[("main.lua", r#"function _init() error("boom") end"#)]);
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        let err = game.last_error.expect("_init error recorded");
        assert!(err.starts_with("_init: "), "got: {err}");
        assert!(err.contains("boom"), "got: {err}");
    }

    #[test]
    fn build_game_without_main_records_the_load_error() {
        let vfs = project(&[]);
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        let err = game.last_error.expect("load error recorded");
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
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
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
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
        assert_eq!(game.config.lua_vm, LuaVm::Luajit);
        let (mask, unpack_nil, jit_nil): (i64, bool, bool) = game
            .lua
            .load("return Seen.mask, Seen.unpack == nil, Seen.jit == nil")
            .eval()
            .unwrap();
        assert_eq!((mask, unpack_nil, jit_nil), (15, true, true));
    }

    /// The session keeps the Lua VM it started with (it can't switch
    /// mid-process), and says so when `_config()` now names another.
    #[test]
    fn a_changed_lua_vm_is_reported_and_applies_on_restart() {
        let vfs = project(&[(
            "main.lua",
            "function _config() return { lua_vm = \"luajit\" } end\n",
        )]);
        let game = build_game(&vfs, false, LuaVm::Lua55, headless_link).unwrap();
        assert_eq!(game.config.lua_vm, LuaVm::Lua55);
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
    fn build_game_gives_a_lua55_game_the_stock_library() {
        let vfs = project(&[(
            "main.lua",
            r#"
            function _init() HasBit = bit ~= nil; HasJit = jit ~= nil end
            "#,
        )]);
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
        let (has_bit, has_jit): (bool, bool) =
            game.lua.load("return HasBit, HasJit").eval().unwrap();
        assert_eq!((has_bit, has_jit), (cfg!(luajit), cfg!(luajit)));
    }

    #[test]
    fn build_game_passes_dev_mode_to_the_api() {
        let vfs = project(&[("main.lua", "")]);
        let game = build_game_for(&vfs, true, headless_link).unwrap();
        let dev: bool = game.lua.load("return neko.IS_DEV").eval().unwrap();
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
        let game = build_game_for(&vfs, true, headless_link).unwrap();
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
        let got: Vec<String> = game.lua.load("return Got").eval().unwrap();
        assert_eq!(got, vec!["hi", "42", "1.5", "false", "nil"]);
        let unknown: LuaValue = game.lua.load("return Unknown").eval().unwrap();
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
        let game = build_game_for(&vfs, true, headless_link).unwrap();
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
        type Got = (bool, bool, bool, String, bool, String, bool, String);
        let (empty_ok, pairs_ok, odd_ok, odd_err, nan_ok, nan_err, arg_ok, arg_err): Got = game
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
        let game = build_game_for(&vfs, true, headless_link).unwrap();
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
        type Got = (bool, bool, bool, String, bool, String, bool, String);
        let (empty_ok, pairs_ok, odd_ok, odd_err, type_ok, type_err, miss_ok, miss_err): Got = game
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
        let game = build_game_for(&vfs, true, headless_link).unwrap();
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
        let (set_ok, set_err, get_ok, get_err, bare): (bool, String, bool, String, String) = game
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

    #[test]
    fn reset_clears_debug_rows_and_keeps_neko_debug() {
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
        let game = build_game_for(&vfs, true, headless_link).unwrap();
        game.lua.load(r#"neko.debug.set("x", 1)"#).exec().unwrap();

        let game = reset_game_lua(
            &mut PauseMenu::new(),
            &game.lua,
            &vfs,
            true,
            game.config.lua_vm,
            game.link.clone(),
        )
        .unwrap();
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
        let (at_load, leftover): (bool, LuaValue) =
            game.lua.load("return HasDebug, Leftover").eval().unwrap();
        assert!(at_load, "neko.debug is there for _init after reset");
        assert!(leftover.is_nil(), "rows from the old run survive");
        assert_eq!(
            game.link.debug.borrow().overlay_lines(60, true),
            vec!["FPS: 60", "y: 2"],
            "only rows the new run set are drawn"
        );
    }

    #[test]
    fn sfx_is_callable_inside_init() {
        let vfs = project(&[(
            "main.lua",
            r#"
            function _init()
              sfx.play("jump")
              sfx.play_ex("jump", 0.5, 1.0, 0.0)
              Playing = sfx.is_playing("jump")
              sfx.stop("jump")
              sfx.stop_all()
            end
            "#,
        )]);
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
        let playing: bool = game.lua.load("return Playing").eval().unwrap();
        assert!(!playing, "nothing plays without an audio device");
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
        let vfs = stateful_project();
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        game.lua
            .load(r#"Leftover = true; package.loaded["stale"] = {}"#)
            .exec()
            .unwrap();

        let game = reset_game_lua(
            &mut PauseMenu::new(),
            &game.lua,
            &vfs,
            false,
            game.config.lua_vm,
            game.link.clone(),
        )
        .unwrap();
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
        let (leftover, stale, loads, inits, hp): (LuaValue, LuaValue, i32, i32, i32) = game
            .lua
            .load(r#"return Leftover, package.loaded["stale"], Loads, Inits, Player.hp"#)
            .eval()
            .unwrap();
        assert!(leftover.is_nil(), "globals from the old run survive");
        assert!(stale.is_nil(), "loaded modules from the old run survive");
        assert_eq!((loads, inits), (1, 1), "the chunk and _init run once");
        assert_eq!(hp, 3, "required modules load again");
    }

    /// F5 / Ctrl+R and the pause menu's Reset Game both reset through
    /// `reset_game_lua`, so the open menu must come down with it.
    #[test]
    fn reset_closes_the_pause_menu() {
        let vfs = stateful_project();
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        let mut pause = PauseMenu::new();
        pause.open = true;

        reset_game_lua(
            &mut pause,
            &game.lua,
            &vfs,
            false,
            game.config.lua_vm,
            game.link.clone(),
        )
        .unwrap();
        assert!(!pause.open, "reset leaves the pause menu open");
    }

    #[test]
    fn reset_clears_menu_items_and_effects() {
        let vfs = stateful_project();
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        game.lua.load("effect.hitstop(10)").exec().unwrap();
        assert!(game.link.effects.borrow().frozen());

        let game = reset_game_lua(
            &mut PauseMenu::new(),
            &game.lua,
            &vfs,
            false,
            game.config.lua_vm,
            game.link.clone(),
        )
        .unwrap();
        assert!(!game.link.effects.borrow().frozen(), "effects cleared");
        assert_eq!(
            crate::menu_items::snapshot_labels(&game.link.menu_items),
            vec!["Title"],
            "only the new _init's menu item is registered"
        );
    }

    /// Calls the callback registered for the pause-menu row at `idx`,
    /// the way picking the row does.
    fn choose_menu_item(game: &GameLua, idx: usize) {
        let items = game.link.menu_items.borrow();
        let f: LuaFunction = game.lua.registry_value(&items[idx].callback).unwrap();
        drop(items);
        f.call::<()>(()).unwrap();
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
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
        assert_eq!(
            crate::menu_items::snapshot_labels(&game.link.menu_items),
            vec!["Mute"]
        );
        choose_menu_item(&game, 0);
        let picked: String = game.lua.load("return Picked").eval().unwrap();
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
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
        assert_eq!(
            crate::menu_items::snapshot_labels(&game.link.menu_items),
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
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
        assert_eq!(
            crate::menu_items::snapshot_labels(&game.link.menu_items),
            vec!["A", "B", "C"]
        );
    }

    #[test]
    fn reset_registers_every_api_again() {
        let vfs = project(&[(
            "main.lua",
            r#"
            function _init()
              sfx.play("jump")
              Apis = {}
              for _, t in ipairs({
                "gfx", "input", "sfx", "music", "synth", "pattern", "effect",
                "neko", "util", "anim",
              }) do
                if type(_G[t]) == "table" then table.insert(Apis, t) end
              end
            end
            "#,
        )]);
        let game = build_game_for(&vfs, false, headless_link).unwrap();
        let game = reset_game_lua(
            &mut PauseMenu::new(),
            &game.lua,
            &vfs,
            false,
            game.config.lua_vm,
            game.link.clone(),
        )
        .unwrap();
        assert!(game.last_error.is_none(), "{:?}", game.last_error);
        let apis: Vec<String> = game.lua.load("return Apis").eval().unwrap();
        assert_eq!(apis.len(), 10, "missing after reset: {apis:?}");
    }
    /// **Live reload**'s script step, against an on-disk **project**:
    /// the in-memory bundle VFS has no mtimes, so it can't stand in for
    /// a developer saving files in `nekomata dev`.
    #[cfg(desktop)]
    mod script_reload {
        use super::*;
        use std::fs;
        use tempfile::TempDir;

        /// A game built from an on-disk project, with the bookkeeping the
        /// session keeps between live reloads.
        struct Dev {
            /// Kept alive for as long as the game runs.
            dir: TempDir,
            vfs: Rc<dyn VirtualFs>,
            game: GameLua,
            callbacks: Callbacks,
            /// mtime of the last successful reload, as the session tracks it.
            since: Option<SystemTime>,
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
                let vfs: Rc<dyn VirtualFs> = Rc::new(crate::vfs::FsBacked::from_script_path(
                    &dir.path().join("main.lua"),
                ));
                let game = build_game_for(&vfs, true, headless_link).unwrap();
                assert!(game.last_error.is_none(), "{:?}", game.last_error);
                let callbacks = Callbacks::bind(&game.lua);
                let since = vfs.freshest_lua_mtime();
                Self {
                    dir,
                    vfs,
                    game,
                    callbacks,
                    since,
                }
            }

            /// Writes `src` to `path` in the project, as a developer's save.
            fn save(&self, path: &str, src: &str) {
                write(&self.dir, path, src);
            }

            /// Runs the script step of a live reload. Like the session,
            /// `since` moves on only after a successful reload.
            fn reload(&mut self) -> ScriptReload {
                let since = self.vfs.freshest_lua_mtime();
                let outcome = reload_script(
                    &self.game.lua,
                    self.vfs.as_ref(),
                    self.since,
                    &mut self.callbacks,
                );
                if outcome == ScriptReload::Reloaded {
                    self.since = since;
                }
                outcome
            }

            /// Evaluates `code` in the game's Lua state.
            fn eval<T: FromLuaMulti>(&self, code: &str) -> T {
                self.game.lua.load(code).eval().unwrap()
            }

            fn update(&self) {
                let update = self.callbacks.update.as_ref().unwrap();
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

            let msg = game.last_error.expect("a dialect error in the overlay");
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

            assert_eq!(game.last_error, None);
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

            let msg = game.last_error.expect("an error in the overlay");
            assert!(msg.contains("main.lua:1:"), "got: {msg}");
            if cfg!(luajit) {
                assert_eq!(game.config.lua_vm, LuaVm::Luajit);
                assert!(msg.contains("LuaJIT-only"), "got: {msg}");
            } else {
                assert_eq!(game.config.lua_vm, LuaVm::Lua55);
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
            fs::File::options()
                .write(true)
                .open(dir.path().join("scratch.lua"))
                .unwrap()
                .set_modified(long_ago)
                .unwrap();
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
                crate::menu_items::snapshot_labels(&dev.game.link.menu_items),
                vec!["Mute"]
            );

            dev.save("main.lua", &main.replace("old", "new"));

            assert_eq!(dev.reload(), ScriptReload::Reloaded);
            assert_eq!(
                crate::menu_items::snapshot_labels(&dev.game.link.menu_items),
                vec!["Mute"]
            );
            choose_menu_item(&dev.game, 0);
            assert_eq!(dev.eval::<String>("return Picked"), "new");
        }

        #[test]
        fn a_field_removed_from_a_module_is_nil_after_a_reload() {
            let mut dev = Dev::start(&[
                ("main.lua", r#"Tune = require("tune")"#),
                ("tune.lua", "return { gravity = 9, drag = 1 }"),
            ]);
            dev.game.lua.load("Held = Tune").exec().unwrap();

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
            dev.game.lua.load("Held = Make").exec().unwrap();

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
            dev.game.lua.load("OldJump = Tune.jump").exec().unwrap();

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
            let mut dev = Dev::start(&[("main.lua", ENEMY_MAIN), ("enemy.lua", ENEMY)]);
            for n in 2..4 {
                dev.save("enemy.lua", &enemy_with_speed(n));
                assert_eq!(dev.reload(), ScriptReload::Reloaded);
            }
            let game = reset_game_lua(
                &mut PauseMenu::new(),
                &dev.game.lua,
                &dev.vfs,
                true,
                dev.game.config.lua_vm,
                dev.game.link.clone(),
            )
            .unwrap();

            assert!(game.last_error.is_none(), "{:?}", game.last_error);
            let speed: i32 = game.lua.load("return State.e:speed()").eval().unwrap();
            assert_eq!(speed, 3);
        }
    }

    /// `pattern.compile`'s per-step `slide` flag (ADR 0016).
    mod step_slide_compile {
        use super::super::register_pattern_api;
        use crate::audio_engine::ENGINE_TEST_LOCK;
        use mlua::Lua;

        fn compile(track: &str) -> mlua::Result<mlua::Value> {
            let lua = Lua::new();
            lua.globals()
                .set("pattern", lua.create_table().unwrap())
                .unwrap();
            register_pattern_api(&lua).unwrap();
            let src = format!(
                "return pattern.compile({{ lead = {track} }}, {{ bpm = 120, instruments = {{ lead = {{}} }} }})"
            );
            let result = lua.load(src).eval::<mlua::Value>();
            let _ = crate::pattern_registry::stop_all();
            result
        }

        fn error_of(track: &str) -> String {
            let _guard = ENGINE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            match compile(track) {
                Ok(v) => panic!("expected {track} to fail, compiled to {v:?}"),
                Err(e) => e.to_string(),
            }
        }

        fn compiles(track: &str) {
            let _guard = ENGINE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            if let Err(e) = compile(track) {
                panic!("expected {track} to compile, got {e}");
            }
        }

        #[test]
        fn slide_accepts_booleans_and_nil_on_notes_and_ties() {
            compiles(r#"{ "C4", { note = "E4", slide = true } }"#);
            compiles(r#"{ "C4", { note = "E4", slide = false } }"#);
            compiles(r#"{ "C4", { note = "E4" } }"#);
            compiles(r#"{ "C4", { note = "&", slide = true }, "E4" }"#);
            compiles(r#"{ "C4", { note = "&", slide = false }, "E4" }"#);
        }

        #[test]
        fn a_non_boolean_slide_is_a_compile_error() {
            for bad in ["0", "1", r#""yes""#, "{}"] {
                let err = error_of(&format!(r#"{{ {{ note = "E4", slide = {bad} }} }}"#));
                assert!(
                    err.contains("track 'lead'") && err.contains("slide"),
                    "slide = {bad}: {err}"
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
                    err.contains("track 'lead'")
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
            super::super::parse_token_table(&tbl, "lead").unwrap()
        }

        #[test]
        fn a_tie_keeps_its_step_volume_and_a_bare_tie_has_none() {
            use crate::pattern::Step;
            let steps = steps_of(
                r#"{ "C4", { note = "&", volume = 0.5 }, "&", { note = "&", slide = true, volume = 0.25 }, "E4" }"#,
            );
            assert_eq!(
                steps[1..4],
                [
                    Step::Tie {
                        slide: false,
                        volume: Some(0.5)
                    },
                    Step::Tie {
                        slide: false,
                        volume: None
                    },
                    Step::Tie {
                        slide: true,
                        volume: Some(0.25)
                    },
                ]
            );
        }

        #[test]
        fn slide_on_a_rest_is_a_compile_error() {
            let err = error_of(r#"{ "C4", { note = "-", slide = true } }"#);
            assert!(
                err.contains("track 'lead'") && err.contains("rest"),
                "{err}"
            );
        }
    }
}
