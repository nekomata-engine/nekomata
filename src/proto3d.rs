//! Throwaway (#735): the `g3d` table of the 3D prototype, over R3D. Plain
//! drawing calls between `g3d.begin` and `g3d.finish`; what the real table
//! looks like is in #734.
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use mlua::prelude::*;
use nekomata_proto3d::{Model, Renderer, Target};
use sola_raylib::ffi;

use crate::vfs::VirtualFs;

const SUN: [f32; 3] = [-0.55, -1.0, -0.45];

struct Loaded {
    model: Model,
    animations: Vec<String>,
}

/// What the session keeps between frames. Dropped while the window is open.
#[derive(Default)]
pub(crate) struct Scene3d {
    models: HashMap<String, Loaded>,
    renderer: Option<Renderer>,
    drawing: bool,
    /// A new size for the render target, for the session to make.
    pub(crate) pending_size: Option<(i32, i32)>,
    /// Milliseconds: starting R3D, reading and uploading the models.
    init_ms: f64,
    load_ms: f64,
    /// Milliseconds the last scene took on the processor. The graphics card
    /// works on after it.
    scene_ms: f64,
    began: f64,
    triangles: i32,
    draws: i32,
    /// For the frame time: when the last average started, and its frames.
    since: f64,
    frames: u32,
    frame_ms: f64,
}

/// Seconds since the window opened.
fn now() -> f64 {
    // SAFETY: the window is open whenever a scene is drawn.
    unsafe { ffi::GetTime() }
}

fn xyz(t: &LuaTable, keys: [&str; 3]) -> LuaResult<[f32; 3]> {
    Ok([t.get(keys[0])?, t.get(keys[1])?, t.get(keys[2])?])
}

impl Scene3d {
    /// Counts a frame. The average is over at least half a second.
    pub(crate) fn frame(&mut self) {
        self.frames += 1;
        let passed = now() - self.since;
        if passed >= 0.5 {
            self.frame_ms = passed * 1000.0 / f64::from(self.frames);
            (self.since, self.frames) = (now(), 0);
        }
    }

    fn start(&mut self, size: (i32, i32)) -> LuaResult<()> {
        if self.renderer.is_none() {
            let from = now();
            let shadows = if cfg!(desktop) { 2048 } else { 1024 };
            let renderer = Renderer::new(size, shadows, SUN)
                .ok_or_else(|| LuaError::runtime("g3d: R3D can't start here"))?;
            self.renderer = Some(renderer);
            self.init_ms = (now() - from) * 1000.0;
        }
        Ok(())
    }

    fn load(&mut self, vfs: &dyn VirtualFs, name: &str) -> LuaResult<()> {
        if self.models.contains_key(name) {
            return Ok(());
        }
        let from = now();
        // The same bytes from a folder and from an exported game's bundle.
        let bytes = vfs
            .read_file(&format!("models/{name}.glb"))
            .ok_or_else(|| LuaError::runtime(format!("g3d.model: no models/{name}.glb")))?;
        let model = self
            .renderer
            .as_ref()
            .and_then(|r| r.load(&bytes))
            .ok_or_else(|| LuaError::runtime(format!("g3d.model: can't read {name}.glb")))?;
        let animations = model.animations();
        crate::msg::info!(
            "3D model {name}: {} triangles, {} bones, animations: {}",
            model.triangles(),
            model.bones(),
            animations.join(", ")
        );
        self.models
            .insert(name.to_string(), Loaded { model, animations });
        self.load_ms += (now() - from) * 1000.0;
        Ok(())
    }

    fn drawing(&self) -> LuaResult<&Renderer> {
        self.renderer
            .as_ref()
            .filter(|_| self.drawing)
            .ok_or_else(|| LuaError::runtime("g3d: call g3d.begin first"))
    }
}

/// Sets the global `g3d`, whose functions live as long as `scope`.
/// `restore` puts back what 2D needs once R3D has drawn.
pub(crate) fn bind<'scope>(
    lua: &Lua,
    scope: &'scope mlua::Scope<'scope, '_>,
    scene: &'scope RefCell<&mut Scene3d>,
    vfs: &'scope Rc<dyn VirtualFs>,
    target: Target,
    restore: impl Fn() + 'scope,
) -> LuaResult<()> {
    let g3d = lua.create_table()?;
    g3d.set(
        "begin",
        scope.create_function_mut(move |_, t: LuaTable| {
            let mut s = scene.borrow_mut();
            s.start(target.size)?;
            s.began = now();
            let eye = xyz(&t, ["x", "y", "z"])?;
            let look = xyz(&t, ["look_x", "look_y", "look_z"])?;
            let fov = t.get::<Option<f32>>("fov")?.unwrap_or(50.0);
            let aa = t.get::<Option<i32>>("aa")?.unwrap_or(0);
            let sky = t.get::<Option<bool>>("sky")?.unwrap_or(true);
            s.drawing = true;
            s.drawing()?.begin(target, eye, look, fov, aa, sky);
            Ok(())
        })?,
    )?;
    g3d.set(
        "sun",
        scope.create_function(move |_, t: LuaTable| {
            let shadows = t.get::<Option<bool>>("shadows")?.unwrap_or(false);
            let energy = t.get::<Option<f32>>("energy")?.unwrap_or(2.5);
            scene.borrow().drawing()?.sun(SUN, energy, shadows);
            Ok(())
        })?,
    )?;
    g3d.set(
        "lamp",
        scope.create_function(move |_, t: LuaTable| {
            let (pos, rgb) = (xyz(&t, ["x", "y", "z"])?, xyz(&t, ["r", "g", "b"])?);
            let shadows = t.get::<Option<bool>>("shadows")?.unwrap_or(false);
            let (range, energy) = (t.get("range")?, t.get("energy")?);
            scene
                .borrow()
                .drawing()?
                .lamp(pos, rgb, range, energy, shadows);
            Ok(())
        })?,
    )?;
    g3d.set(
        "model",
        scope.create_function_mut(
            move |_, (name, x, y, z, t): (String, f32, f32, f32, Option<LuaTable>)| {
                let mut s = scene.borrow_mut();
                s.drawing()?;
                s.load(vfs.as_ref(), &name)?;
                let m = &s.models[&name];
                let (mut turn, mut scale, mut time, mut anim) = (0.0, 1.0, 0.0, None);
                if let Some(t) = t {
                    turn = t.get::<Option<f32>>("turn")?.unwrap_or(turn);
                    scale = t.get::<Option<f32>>("scale")?.unwrap_or(scale);
                    time = t.get::<Option<f32>>("time")?.unwrap_or(time);
                    if let Some(wanted) = t.get::<Option<String>>("anim")? {
                        anim = m.animations.iter().position(|a| *a == wanted);
                        if anim.is_none() {
                            return Err(LuaError::runtime(format!(
                                "g3d.model: {name} has no animation '{wanted}'; it has {}",
                                m.animations.join(", ")
                            )));
                        }
                    }
                }
                m.model.draw([x, y, z], turn, scale, anim, time);
                Ok(())
            },
        )?,
    )?;
    g3d.set(
        "finish",
        scope.create_function_mut(move |_, ()| {
            let mut s = scene.borrow_mut();
            let models = s.models.values().map(|m| &m.model);
            let (triangles, draws) = s.drawing()?.end(models);
            s.drawing = false;
            (s.triangles, s.draws) = (triangles, draws);
            s.scene_ms = (now() - s.began) * 1000.0;
            restore();
            Ok(())
        })?,
    )?;
    g3d.set(
        "stats",
        scope.create_function(move |lua, ()| {
            let s = scene.borrow();
            let t = lua.create_table()?;
            t.set("frame_ms", s.frame_ms)?;
            t.set("scene_ms", s.scene_ms)?;
            t.set("init_ms", s.init_ms)?;
            t.set("load_ms", s.load_ms)?;
            t.set("triangles", s.triangles)?;
            t.set("models", s.draws)?;
            // SAFETY: plain reads of what raylib keeps; the strings are the
            // driver's own, for as long as the window is open.
            t.set("gpu", unsafe { gpu() })?;
            Ok(t)
        })?,
    )?;
    g3d.set(
        "resolution",
        scope.create_function_mut(move |_, (w, h): (i32, i32)| {
            scene.borrow_mut().pending_size = Some((w, h));
            Ok(())
        })?,
    )?;
    g3d.set(
        "vsync",
        scope.create_function(|_, on: bool| {
            // On web the browser paces the frames, whatever this says.
            // SAFETY: on the main thread with the window open.
            #[cfg(not(web))]
            unsafe {
                let flag = ffi::ConfigFlags::FLAG_VSYNC_HINT as u32;
                if on {
                    ffi::SetWindowState(flag);
                    ffi::SetTargetFPS(60);
                } else {
                    ffi::ClearWindowState(flag);
                    ffi::SetTargetFPS(0);
                }
            }
            let _ = on;
            Ok(())
        })?,
    )?;
    lua.globals().set("g3d", g3d)
}

/// The name of what draws, such as `llvmpipe` for Mesa's software driver.
unsafe fn gpu() -> String {
    unsafe extern "C" {
        fn p3d_gpu() -> *const std::ffi::c_char;
    }
    unsafe { std::ffi::CStr::from_ptr(p3d_gpu()) }
        .to_string_lossy()
        .into_owned()
}
