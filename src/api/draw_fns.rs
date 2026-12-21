//! The `gfx` functions bound only while the game draws: the drawing
//! calls, the pixel reads and `gfx.camera`. The session binds each one
//! per frame, as a closure over that frame's draw handle, so there is no
//! table of live functions to share. This is the table of their names and
//! argument checks instead: the session binds its closures through it,
//! and `nekomata check` binds headless stand-ins through it, so both
//! check the same arguments.
#[cfg(desktop)]
use std::cell::Cell;
#[cfg(desktop)]
use std::rc::Rc;

use mlua::prelude::*;

use super::engine::{
    GFX_IMG_ARGS, GFX_IMG_EX_ARGS, GFX_IMG_SSPR_ARGS, GFX_IMG_SSPR_EX_ARGS, GFX_SPR_BATCH_ARGS,
    GFX_SPR_BATCH_EX_ARGS,
};
use super::{GFX_TEXT_ARGS, GFX_TEXT_EX_ARGS, gfx_camera_binding, wrap};
#[cfg(desktop)]
use crate::camera::Camera;

/// How a draw-time function checks its arguments.
pub(crate) enum Signature {
    /// `wrap`'s argument types.
    Args(&'static [&'static str]),
    /// `gfx.camera`'s both-or-neither pair ([`gfx_camera_binding`]).
    Camera,
}

use Signature::{Args, Camera as CameraPair};

/// Every function `_draw` gets on `gfx`, with its argument check.
pub(crate) const DRAW_FNS: &[(&str, Signature)] = &[
    ("img", Args(GFX_IMG_ARGS)),
    ("img_ex", Args(GFX_IMG_EX_ARGS)),
    ("img_sspr", Args(GFX_IMG_SSPR_ARGS)),
    ("img_sspr_ex", Args(GFX_IMG_SSPR_EX_ARGS)),
    ("clear", Args(&["i32"])),
    ("text", Args(GFX_TEXT_ARGS)),
    ("text_ex", Args(GFX_TEXT_EX_ARGS)),
    (
        "rect",
        Args(&["number", "number", "number", "number", "i32", "number?"]),
    ),
    (
        "rect_fill",
        Args(&["number", "number", "number", "number", "i32", "number?"]),
    ),
    (
        "circ",
        Args(&["number", "number", "number", "i32", "number?"]),
    ),
    (
        "circ_fill",
        Args(&["number", "number", "number", "i32", "number?"]),
    ),
    (
        "line",
        Args(&["number", "number", "number", "number", "i32", "number?"]),
    ),
    (
        "rect_ex",
        Args(&[
            "number", "number", "number", "number", "number", "i32", "number?",
        ]),
    ),
    (
        "circ_ex",
        Args(&["number", "number", "number", "number", "i32", "number?"]),
    ),
    (
        "line_ex",
        Args(&[
            "number", "number", "number", "number", "number", "i32", "number?",
        ]),
    ),
    (
        "tri",
        Args(&[
            "number", "number", "number", "number", "number", "number", "i32", "number?",
        ]),
    ),
    (
        "tri_fill",
        Args(&[
            "number", "number", "number", "number", "number", "number", "i32", "number?",
        ]),
    ),
    ("px", Args(&["number", "number", "i32", "number?"])),
    ("spr", Args(&["i32", "number", "number", "number?"])),
    ("spr_batch", Args(GFX_SPR_BATCH_ARGS)),
    ("spr_batch_ex", Args(GFX_SPR_BATCH_EX_ARGS)),
    (
        "spr_ex",
        Args(&[
            "i32", "number", "number", "boolean", "boolean", "number", "i32", "number",
        ]),
    ),
    (
        "sspr",
        Args(&[
            "number", "number", "number", "number", "number", "number", "number?",
        ]),
    ),
    (
        "sspr_ex",
        Args(&[
            "number", "number", "number", "number", "number", "number", "number", "number",
            "boolean", "boolean", "number", "i32", "number",
        ]),
    ),
    ("get_px", Args(PIXEL_READ_ARGS)),
    ("get_spr_px", Args(SPRITE_READ_ARGS)),
    ("camera", CameraPair),
];

/// `gfx.get_px(x, y)`'s argument types; `_update` gets it too.
const PIXEL_READ_ARGS: &[&str] = &["number", "number"];
/// `gfx.get_spr_px(idx, x, y)`'s argument types; `_update` gets it too.
const SPRITE_READ_ARGS: &[&str] = &["i32", "number", "number"];

/// The draw-time functions `_update` gets as well: the pixel reads.
#[cfg(desktop)]
pub(crate) const UPDATE_FNS: &[&str] = &["get_px", "get_spr_px"];

/// `raw` behind `name`'s argument check, ready to set on `gfx`.
///
/// # Panics
///
/// When `name` isn't in [`DRAW_FNS`]: a binding the table doesn't know.
pub(crate) fn bind(lua: &Lua, name: &str, raw: LuaFunction) -> LuaResult<LuaFunction> {
    let (_, signature) = DRAW_FNS
        .iter()
        .find(|(n, _)| *n == name)
        .unwrap_or_else(|| panic!("gfx.{name} is not in DRAW_FNS"));
    match signature {
        Args(types) => wrap(lua, raw, &format!("gfx.{name}"), types),
        CameraPair => gfx_camera_binding(lua, raw),
    }
}

/// Sets every [`DRAW_FNS`] function on `gfx` from `raw`, each behind its
/// argument check. Errors unless `raw` names each of them exactly once,
/// so a binding can't be left out of `_draw` or bound twice.
pub(crate) fn install(lua: &Lua, gfx: &LuaTable, raw: Vec<(&str, LuaFunction)>) -> LuaResult<()> {
    let mut names: Vec<&str> = raw.iter().map(|(n, _)| *n).collect();
    names.sort_unstable();
    let mut expected: Vec<&str> = DRAW_FNS.iter().map(|(n, _)| *n).collect();
    expected.sort_unstable();
    if names != expected {
        return Err(LuaError::runtime(format!(
            "draw functions {names:?} don't match DRAW_FNS {expected:?}"
        )));
    }
    for (name, f) in raw {
        gfx.set(name, bind(lua, name, f)?)?;
    }
    Ok(())
}

/// Headless stand-ins for the [`DRAW_FNS`] functions, already behind
/// their argument checks: drawing calls draw nothing, pixel reads read
/// an empty screen (four nils), and `gfx.camera` keeps a **Camera** that
/// [`Headless::reset_camera`] puts back at the origin, as each `_draw`
/// starts.
#[cfg(desktop)]
pub(crate) struct Headless {
    fns: Vec<(&'static str, LuaFunction)>,
    camera: Rc<Cell<Camera>>,
}

#[cfg(desktop)]
impl Headless {
    pub(crate) fn new(lua: &Lua) -> LuaResult<Self> {
        let camera = Rc::new(Cell::new(Camera::default()));
        let nothing = lua.create_function(|_, _: LuaMultiValue| Ok(()))?;
        let empty_pixel =
            lua.create_function(|_, _: LuaMultiValue| Ok(crate::pixels::NIL_PIXEL))?;
        let cam = camera.clone();
        let set_camera = lua.create_function(move |_, (x, y): (Option<f64>, Option<f64>)| {
            let mut c = cam.get();
            let prev = match (x, y) {
                (Some(x), Some(y)) => c.set(x, y),
                _ => c.reset(),
            };
            cam.set(c);
            Ok(prev)
        })?;
        let fns = DRAW_FNS
            .iter()
            .map(|(name, signature)| {
                let raw = match (name, signature) {
                    (_, CameraPair) => set_camera.clone(),
                    (n, _) if UPDATE_FNS.contains(n) => empty_pixel.clone(),
                    _ => nothing.clone(),
                };
                Ok((*name, bind(lua, name, raw)?))
            })
            .collect::<LuaResult<_>>()?;
        Ok(Self { fns, camera })
    }

    /// The stand-ins `names` picks, or every one with `None`.
    pub(crate) fn fns(
        &self,
        names: Option<&[&str]>,
    ) -> impl Iterator<Item = &(&'static str, LuaFunction)> {
        self.fns
            .iter()
            .filter(move |(n, _)| names.is_none_or(|names| names.contains(n)))
    }

    /// Puts the Camera back at the origin, as each `_draw` starts.
    pub(crate) fn reset_camera(&self) {
        self.camera.set(Camera::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_refuses_a_set_that_leaves_a_function_out() {
        let lua = Lua::new();
        let gfx = lua.create_table().unwrap();
        let f = lua.create_function(|_, ()| Ok(())).unwrap();
        let mut raw: Vec<(&str, LuaFunction)> =
            DRAW_FNS.iter().map(|(n, _)| (*n, f.clone())).collect();
        install(&lua, &gfx, raw.clone()).unwrap();
        raw.retain(|(n, _)| *n != "spr");
        let err = install(&lua, &gfx, raw).unwrap_err().to_string();
        assert!(err.contains("don't match DRAW_FNS"), "{err}");
    }
}
