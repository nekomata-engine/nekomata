//! Throwaway (#735): R3D behind a few calls of plain numbers. Everything of
//! R3D's stays in `shim.c`, so step 2 can change R3D without touching the
//! engine or the scene.
use std::ffi::{CStr, c_char, c_int, c_void};

// Links raylib after R3D.
extern crate sola_raylib_sys as _;

#[repr(C)]
struct RawModel(u8);
#[repr(C)]
struct RawData(u8);

unsafe extern "C" {
    fn p3d_init(width: c_int, height: c_int, shadow_size: c_int) -> bool;
    fn p3d_close();
    fn p3d_sky(sun: *const f32);
    fn p3d_model_load(bytes: *const c_void, size: c_int) -> *mut RawModel;
    fn p3d_model_triangles(m: *const RawModel) -> c_int;
    fn p3d_model_anims(m: *const RawModel) -> c_int;
    fn p3d_model_anim_name(m: *const RawModel, i: c_int) -> *const c_char;
    fn p3d_model_bones(m: *const RawModel) -> c_int;
    fn p3d_begin(
        fbo: u32,
        texture: u32,
        width: c_int,
        height: c_int,
        eye: *const f32,
        look: *const f32,
        fov: f32,
        aa: c_int,
        sky: bool,
    );
    fn p3d_sun(dir: *const f32, energy: f32, shadows: bool);
    fn p3d_lamp(pos: *const f32, rgb: *const f32, range: f32, energy: f32, shadows: bool);
    fn p3d_model_draw(
        m: *mut RawModel,
        pos: *const f32,
        turn: f32,
        scale: f32,
        anim: c_int,
        time: f32,
    );
    fn p3d_model_frame_over(m: *mut RawModel);
    fn p3d_end();
    fn p3d_triangles() -> c_int;
    fn p3d_draws() -> c_int;
    fn p3d_data_load(bytes: *const c_void, size: c_int) -> *mut RawData;
    fn p3d_data_unload(d: *mut RawData);
    fn p3d_data_triangles(d: *const RawData) -> c_int;
    fn p3d_data_anims(d: *const RawData) -> c_int;
    fn p3d_data_bones(d: *const RawData) -> c_int;
    fn p3d_data_sweep(
        d: *const RawData,
        feet: *const f32,
        radius: f32,
        height: f32,
        step: *const f32,
        normal: *mut f32,
    ) -> f32;
    fn p3d_data_ray(d: *const RawData, from: *const f32, dir: *const f32) -> f32;
}

/// A render texture: its framebuffer, its color texture and its size.
#[derive(Clone, Copy)]
pub struct Target {
    pub fbo: u32,
    pub texture: u32,
    pub size: (i32, i32),
}

/// R3D itself. One at a time, on the main thread, while the window is open.
pub struct Renderer(());

/// A model on the graphics card. Never unloaded: the prototype needs them all.
pub struct Model(*mut RawModel);

// SAFETY, for every block below: plain C calls on the main thread with the
// window open, which `Renderer::new` asks for; pointers outlive the call.
impl Renderer {
    /// Call it with the window open. `None` when R3D says it can't start.
    pub fn new(size: (i32, i32), shadow_size: i32, sun: [f32; 3]) -> Option<Self> {
        unsafe {
            if !p3d_init(size.0, size.1, shadow_size) {
                return None;
            }
            p3d_sky(sun.as_ptr());
        }
        Some(Self(()))
    }

    pub fn load(&self, glb: &[u8]) -> Option<Model> {
        let model = unsafe { p3d_model_load(glb.as_ptr().cast(), glb.len() as c_int) };
        (!model.is_null()).then_some(Model(model))
    }

    /// `sky`: with none, what 2D drew before shows where the scene has nothing.
    pub fn begin(
        &self,
        target: Target,
        eye: [f32; 3],
        look: [f32; 3],
        fov: f32,
        aa: i32,
        sky: bool,
    ) {
        let Target { fbo, texture, size } = target;
        unsafe {
            p3d_begin(
                fbo,
                texture,
                size.0,
                size.1,
                eye.as_ptr(),
                look.as_ptr(),
                fov,
                aa,
                sky,
            );
        }
    }

    pub fn sun(&self, dir: [f32; 3], energy: f32, shadows: bool) {
        unsafe { p3d_sun(dir.as_ptr(), energy, shadows) }
    }

    pub fn lamp(&self, pos: [f32; 3], rgb: [f32; 3], range: f32, energy: f32, shadows: bool) {
        unsafe { p3d_lamp(pos.as_ptr(), rgb.as_ptr(), range, energy, shadows) }
    }

    /// Draws everything since `begin`. Returns the triangles and the models.
    pub fn end<'a>(&self, models: impl Iterator<Item = &'a Model>) -> (i32, i32) {
        unsafe {
            p3d_end();
            models.for_each(|m| p3d_model_frame_over(m.0));
            (p3d_triangles(), p3d_draws())
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        unsafe { p3d_close() }
    }
}

impl Model {
    pub fn triangles(&self) -> i32 {
        unsafe { p3d_model_triangles(self.0) }
    }

    pub fn bones(&self) -> i32 {
        unsafe { p3d_model_bones(self.0) }
    }

    pub fn animations(&self) -> Vec<String> {
        unsafe {
            (0..p3d_model_anims(self.0))
                .map(|i| CStr::from_ptr(p3d_model_anim_name(self.0, i)))
                .map(|name| name.to_string_lossy().into_owned())
                .collect()
        }
    }

    pub fn draw(&self, pos: [f32; 3], turn: f32, scale: f32, anim: Option<usize>, time: f32) {
        let anim = anim.map_or(-1, |i| i as c_int);
        unsafe { p3d_model_draw(self.0, pos.as_ptr(), turn, scale, anim, time) }
    }
}

/// A model read as plain data: no window, no graphics card.
pub struct ModelData(*mut RawData);

impl ModelData {
    pub fn load(glb: &[u8]) -> Option<Self> {
        let data = unsafe { p3d_data_load(glb.as_ptr().cast(), glb.len() as c_int) };
        (!data.is_null()).then_some(Self(data))
    }

    pub fn triangles(&self) -> i32 {
        unsafe { p3d_data_triangles(self.0) }
    }

    pub fn animations(&self) -> i32 {
        unsafe { p3d_data_anims(self.0) }
    }

    pub fn bones(&self) -> i32 {
        unsafe { p3d_data_bones(self.0) }
    }

    /// Moves a standing capsule from `feet` by `step`. The share of the way
    /// it gets (1 when nothing is in the way), and the normal of what it hit.
    pub fn sweep(
        &self,
        feet: [f32; 3],
        radius: f32,
        height: f32,
        step: [f32; 3],
    ) -> (f32, [f32; 3]) {
        let mut normal = [0.0; 3];
        let time = unsafe {
            p3d_data_sweep(
                self.0,
                feet.as_ptr(),
                radius,
                height,
                step.as_ptr(),
                normal.as_mut_ptr(),
            )
        };
        (time, normal)
    }

    /// How far a ray goes until it hits.
    pub fn ray(&self, from: [f32; 3], dir: [f32; 3]) -> Option<f32> {
        let distance = unsafe { p3d_data_ray(self.0, from.as_ptr(), dir.as_ptr()) };
        (distance >= 0.0).then_some(distance)
    }
}

impl Drop for ModelData {
    fn drop(&mut self) {
        unsafe { p3d_data_unload(self.0) }
    }
}
