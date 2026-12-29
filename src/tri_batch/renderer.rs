//! Drawing a **triangle batch** into the render target, with rlgl's own
//! vertex buffer and a small shader. All of rlgl's state it changes is
//! put back after each batch, so the 2D drawing around it never notices.

use super::{CORNER, Fog, Options, TRIANGLE, read_batch};
use crate::palette::{color, tinted};
use crate::render::SrcRect;
use mlua::prelude::{Lua, LuaTable};
use sola_raylib::ffi;
use sola_raylib::prelude::*;

/// The nearest distance the depth buffer holds; anything nearer is cut
/// away. A web build's buffer has only 16 bits, so a smaller value would
/// make far surfaces show through each other much sooner.
const NEAR: f32 = 1.0;

#[cfg(any(web, android, feature = "gles"))]
const VERTEX_SHADER: &std::ffi::CStr = c"#version 100
attribute vec3 vertexPosition;
attribute vec2 vertexTexCoord;
attribute vec4 vertexColor;
uniform mat4 mvp;
varying highp vec2 uv;
varying highp float viewDistance;
varying lowp vec4 tint;
void main() {
  uv = vertexTexCoord;
  viewDistance = vertexPosition.z;
  tint = vertexColor;
  gl_Position = mvp * vec4(vertexPosition, 1.0);
}";
#[cfg(not(any(web, android, feature = "gles")))]
const VERTEX_SHADER: &std::ffi::CStr = c"#version 330
in vec3 vertexPosition;
in vec2 vertexTexCoord;
in vec4 vertexColor;
uniform mat4 mvp;
out vec2 uv;
out float viewDistance;
out vec4 tint;
void main() {
  uv = vertexTexCoord;
  viewDistance = vertexPosition.z;
  tint = vertexColor;
  gl_Position = mvp * vec4(vertexPosition, 1.0);
}";

// `uv` counts pixels from the corner of `rect`, the part of the picture
// that is the texture. It repeats here, because WebGL 1 can't repeat a
// picture whose sides aren't powers of two, and nothing can repeat a part
// of one. The clamp is for `mod`, which can round to just below 0 or to the
// size itself: no pixel outside `rect` is ever read. A fully transparent
// pixel is dropped, or it would hide what is behind it. `fogRange` is where
// the fog starts, and 1 over the way to where it is full (0 for no fog).
#[cfg(any(web, android, feature = "gles"))]
const FRAGMENT_SHADER: &std::ffi::CStr = c"#version 100
precision highp float;
varying highp vec2 uv;
varying highp float viewDistance;
varying lowp vec4 tint;
uniform sampler2D texture0;
uniform vec2 textureSize0;
uniform vec4 rect;
uniform vec3 fogColor;
uniform vec2 fogRange;
void main() {
  vec2 pixel = clamp(floor(mod(uv, rect.zw)), vec2(0.0), rect.zw - 1.0);
  vec4 c = texture2D(texture0, (rect.xy + pixel + 0.5) / textureSize0);
  if (c.a < 1.0 / 512.0) discard;
  c *= tint;
  float fog = clamp((viewDistance - fogRange.x) * fogRange.y, 0.0, 1.0);
  gl_FragColor = vec4(mix(c.rgb, fogColor, fog), c.a);
}";
#[cfg(not(any(web, android, feature = "gles")))]
const FRAGMENT_SHADER: &std::ffi::CStr = c"#version 330
in vec2 uv;
in float viewDistance;
in vec4 tint;
uniform sampler2D texture0;
uniform vec2 textureSize0;
uniform vec4 rect;
uniform vec3 fogColor;
uniform vec2 fogRange;
out vec4 finalColor;
void main() {
  vec2 pixel = clamp(floor(mod(uv, rect.zw)), vec2(0.0), rect.zw - 1.0);
  vec4 c = texture(texture0, (rect.xy + pixel + 0.5) / textureSize0);
  if (c.a < 1.0 / 512.0) discard;
  c *= tint;
  float fog = clamp((viewDistance - fogRange.x) * fogRange.y, 0.0, 1.0);
  finalColor = vec4(mix(c.rgb, fogColor, fog), c.a);
}";

/// What puts the triangles on screen: the render target's size in
/// game-space pixels, and the **Camera**'s offset.
#[derive(Clone, Copy)]
pub(crate) struct Projection {
    pub(crate) size: (f32, f32),
    pub(crate) camera: (i32, i32),
}

impl Projection {
    /// Takes a corner `(x * distance, y * distance, distance)` to clip
    /// space, where the graphics card divides by `distance` again. That
    /// division is what keeps a texture's perspective correct. The depth
    /// comes out as `1 - NEAR / distance`, so there is no far limit.
    ///
    /// The Camera's offset is in here, because rlgl's own translation
    /// would be added before the division.
    fn matrix(self) -> ffi::Matrix {
        let (w, h) = self.size;
        let (camera_x, camera_y) = (self.camera.0 as f32, self.camera.1 as f32);
        ffi::Matrix {
            m0: 2.0 / w,
            m8: -1.0 - 2.0 * camera_x / w,
            m5: -2.0 / h,
            m9: 1.0 + 2.0 * camera_y / h,
            m10: 1.0,
            m14: -2.0 * NEAR,
            m11: 1.0,
            ..ZERO
        }
    }
}

const ZERO: ffi::Matrix = ffi::Matrix {
    m0: 0.0,
    m1: 0.0,
    m2: 0.0,
    m3: 0.0,
    m4: 0.0,
    m5: 0.0,
    m6: 0.0,
    m7: 0.0,
    m8: 0.0,
    m9: 0.0,
    m10: 0.0,
    m11: 0.0,
    m12: 0.0,
    m13: 0.0,
    m14: 0.0,
    m15: 0.0,
};

const IDENTITY: ffi::Matrix = ffi::Matrix {
    m0: 1.0,
    m5: 1.0,
    m10: 1.0,
    m15: 1.0,
    ..ZERO
};

/// The batch's shader on the graphics card.
struct Program {
    shader: ffi::Shader,
    texture_size: i32,
    rect: i32,
    fog_color: i32,
    fog_range: i32,
}

impl Program {
    /// `None`, with a warning, when the driver refuses the shader.
    fn load() -> Option<Self> {
        // SAFETY: both sources end in a NUL, and a batch is only drawn on
        // the main thread with the GL context alive. raylib answers a
        // shader that doesn't compile with its default one.
        unsafe {
            let shader =
                ffi::LoadShaderFromMemory(VERTEX_SHADER.as_ptr(), FRAGMENT_SHADER.as_ptr());
            if shader.id == 0 || shader.id == ffi::rlGetShaderIdDefault() {
                crate::msg::warn!("gfx.tri_batch draws nothing: its shader didn't compile");
                return None;
            }
            let location = |name: &std::ffi::CStr| ffi::GetShaderLocation(shader, name.as_ptr());
            Some(Self {
                shader,
                texture_size: location(c"textureSize0"),
                rect: location(c"rect"),
                fog_color: location(c"fogColor"),
                fog_range: location(c"fogRange"),
            })
        }
    }

    /// Sets the uniforms of one batch: the picture's size, the part of it
    /// that repeats, and the fog.
    ///
    /// # Safety
    ///
    /// On the main thread with the GL context alive, and nothing waiting in
    /// rlgl's buffer that was drawn with this shader.
    unsafe fn set_uniforms(&self, picture: SrcRect, rect: SrcRect, fog: Option<Fog>) {
        use ffi::ShaderUniformDataType::{
            SHADER_UNIFORM_VEC2 as VEC2, SHADER_UNIFORM_VEC3 as VEC3, SHADER_UNIFORM_VEC4 as VEC4,
        };
        let (fog_color, fog_range) = match fog {
            Some(fog) => (color(fog.slot), [fog.from, 1.0 / (fog.to - fog.from)]),
            None => (Color::BLACK, [0.0, 0.0]),
        };
        let fog_color = [fog_color.r, fog_color.g, fog_color.b].map(|c| f32::from(c) / 255.0);
        let rect = [rect.x, rect.y, rect.w, rect.h];
        let set = |location, value: &[f32], kind| {
            // SAFETY: the caller's; `value` has as many floats as `kind`
            // reads, and outlives the call that copies them.
            unsafe {
                ffi::SetShaderValue(self.shader, location, value.as_ptr().cast(), kind as i32);
            }
        };
        set(self.texture_size, &[picture.w, picture.h], VEC2);
        set(self.rect, &rect, VEC4);
        set(self.fog_color, &fog_color, VEC3);
        set(self.fog_range, &fog_range, VEC2);
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        // SAFETY: the shader is this program's own, and the session drops
        // it before the window (see the field order of `Session`).
        unsafe { ffi::UnloadShader(self.shader) }
    }
}

/// The [`Program`], loaded at the first batch, so a game without one never
/// pays for it.
#[derive(Default)]
enum LazyProgram {
    #[default]
    NotLoaded,
    Loaded(Program),
    /// The driver refused it. It isn't tried again.
    Refused,
}

impl LazyProgram {
    fn get(&mut self) -> Option<&Program> {
        if let Self::NotLoaded = self {
            *self = Program::load().map_or(Self::Refused, Self::Loaded);
        }
        match self {
            Self::Loaded(program) => Some(program),
            Self::NotLoaded | Self::Refused => None,
        }
    }
}

/// Draws the session's triangle batches.
#[derive(Default)]
pub(crate) struct TriangleRenderer {
    program: LazyProgram,
    /// Whether this frame's depth is cleared already.
    depth_clear: bool,
    /// The triangles of the last batch read, in a buffer kept from frame to
    /// frame.
    values: Vec<f32>,
}

impl TriangleRenderer {
    /// Each `_draw` starts with nothing in front of anything. The depth
    /// is only cleared once a batch needs it.
    pub(crate) fn start_frame(&mut self) {
        self.depth_clear = false;
    }

    /// `gfx.clear` has just cleared the depth.
    pub(crate) fn depth_is_clear(&mut self) {
        self.depth_clear = true;
    }

    /// Reads the arguments of `gfx.tri_batch` and keeps the triangles for
    /// [`Self::draw`]. The error is the message the game sees.
    pub(crate) fn read(
        &mut self,
        lua: &Lua,
        triangles: &LuaTable,
        options: Option<&LuaTable>,
    ) -> Result<Options, String> {
        read_batch(lua, triangles, options, &mut self.values)
    }

    /// Draws the triangles [`Self::read`] kept with `texture`, or flat
    /// without one, and the rectangle, alpha and fog of `options`. A
    /// rectangle that leaves the texture draws nothing: like a sprite index
    /// past the sheet's end. Call it inside the render target's texture mode.
    pub(crate) fn draw(
        &mut self,
        texture: Option<&Texture2D>,
        options: &Options,
        projection: Projection,
    ) {
        if self.values.is_empty() {
            return;
        }
        // One white pixel without a texture, which the slot's color tints.
        let (width, height) = texture.map_or((1, 1), |t| (t.width, t.height));
        let picture = SrcRect::whole(width, height);
        let rect = options.rect.unwrap_or(picture);
        if !rect.is_inside(picture) {
            return;
        }
        let Some(program) = self.program.get() else {
            return;
        };
        // SAFETY: rlgl state and vertex calls on the main thread, inside
        // an active texture mode. The flush before keeps the 2D drawing
        // so far out of the new state, the flush after draws the
        // triangles while it holds, and everything changed is put back.
        unsafe {
            ffi::rlDrawRenderBatchActive();
            if !self.depth_clear {
                clear_depth();
                self.depth_clear = true;
            }
            let texture_id = texture.map_or_else(|| ffi::rlGetTextureIdDefault(), |t| t.id);
            ffi::BeginShaderMode(program.shader);
            program.set_uniforms(picture, rect, options.fog);
            let old_projection = ffi::rlGetMatrixProjection();
            let old_modelview = ffi::rlGetMatrixModelview();
            ffi::rlSetMatrixProjection(projection.matrix());
            ffi::rlSetMatrixModelview(IDENTITY);
            // Takes the Camera's own translation out for the batch.
            ffi::rlPushMatrix();
            ffi::rlLoadIdentity();
            // Both sides of a triangle show.
            ffi::rlDisableBackfaceCulling();
            ffi::rlEnableDepthTest();
            // What can be seen through hides nothing.
            if options.alpha < 1.0 {
                ffi::rlDisableDepthMask();
            }

            // Before `rlBegin`, which takes the texture for its draw.
            ffi::rlSetTexture(texture_id);
            ffi::rlBegin(ffi::RL_TRIANGLES as i32);
            submit(&self.values, rect, options.alpha);
            ffi::rlEnd();
            ffi::rlSetTexture(0);
            ffi::rlDrawRenderBatchActive();

            // Always on outside a batch: a clear of the depth needs it.
            ffi::rlEnableDepthMask();
            ffi::rlDisableDepthTest();
            ffi::rlEnableBackfaceCulling();
            ffi::rlPopMatrix();
            ffi::rlSetMatrixProjection(old_projection);
            ffi::rlSetMatrixModelview(old_modelview);
            ffi::EndShaderMode();
        }
    }
}

/// How far [`place`] moves a corner towards the triangle's middle, in
/// pixels of the texture.
const HAIR: f32 = 1.0 / 1024.0;

/// The hair of a corner far from the texture's start, as a part of how far
/// it is: 8 to 16 times the step between two floats there. The graphics
/// card's rounding between the corners is a few such steps.
const HAIR_PART: f32 = 1.0 / (1 << 20) as f32;

/// The `u` or the `v` of a triangle's three corners as the graphics card
/// gets them, for a texture that repeats every `size` pixels.
///
/// They come out as near to the texture's start as they can, which shows the
/// same: 1,000,000 pixels away, a float has only sixteenths of a pixel left,
/// and the texture would get ragged edges.
///
/// Then each goes a hair nearer to their middle. An edge of the triangle can
/// run right through the middle of a screen pixel. With `u` exactly at the
/// end of the texture there, that pixel would already show its other side.
///
/// Corners at one and the same place have no middle to go to. They get the
/// middle of the texture's pixel there, so that all of the triangle shows it.
fn place(corners: [f32; 3], size: f32) -> [f32; 3] {
    let size = f64::from(size);
    let lowest = f64::from(corners[0].min(corners[1]).min(corners[2]));
    let start = (lowest / size).floor() * size;
    let corners = corners.map(|c| (f64::from(c) - start) as f32);
    let middle = corners.iter().sum::<f32>() / 3.0;
    if corners.iter().all(|c| (c - middle).abs() < HAIR) {
        return [middle.floor() + 0.5; 3];
    }
    let highest = corners[0].max(corners[1]).max(corners[2]);
    // Never as much as a whole pixel.
    let hair = (highest * HAIR_PART).clamp(HAIR, 0.5);
    corners.map(|c| c + (middle - c).clamp(-hair, hair))
}

/// Hands every triangle's corners to rlgl, for a texture of `rect`'s size and
/// with the batch's `alpha`. rlgl draws by itself when its buffer is full.
///
/// # Safety
///
/// Between `rlBegin(RL_TRIANGLES)` and `rlEnd`.
unsafe fn submit(values: &[f32], rect: SrcRect, alpha: f32) {
    for triangle in values.as_chunks::<TRIANGLE>().0 {
        let (corners, slot) = triangle.split_at(3 * CORNER);
        let tint = tinted(slot[0] as i32, alpha);
        let corners = corners.as_chunks::<CORNER>().0;
        let us = place([corners[0][3], corners[1][3], corners[2][3]], rect.w);
        let vs = place([corners[0][4], corners[1][4], corners[2][4]], rect.h);
        // SAFETY: the caller has begun the triangles.
        unsafe {
            ffi::rlColor4ub(tint.r, tint.g, tint.b, tint.a);
            for (i, &[x, y, distance, ..]) in corners.iter().enumerate() {
                ffi::rlTexCoord2f(us[i], vs[i]);
                ffi::rlVertex3f(x * distance, y * distance, distance);
            }
        }
    }
}

/// Empties the depth buffer and leaves the picture. rlgl only clears both
/// together, so the colors are masked meanwhile.
///
/// # Safety
///
/// With the GL context alive, on the main thread, and nothing waiting in
/// rlgl's buffer.
unsafe fn clear_depth() {
    // SAFETY: plain GL state calls; the mask is put back.
    unsafe {
        ffi::rlColorMask(false, false, false, false);
        ffi::rlClearScreenBuffers();
        ffi::rlColorMask(true, true, true, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A triangle that shows a 16-pixel texture from edge to edge, one way
    /// round and the other.
    #[test]
    fn a_corner_on_the_textures_edge_is_handed_over_a_hair_inside_it() {
        let end = 16.0 - HAIR;
        assert_eq!(place([0.0, 16.0, 16.0], 16.0), [HAIR, end, end]);
        assert_eq!(place([16.0, 0.0, 0.0], 16.0), [end, HAIR, HAIR]);
    }

    /// Between two pixels of the texture, rounding would pick one or the
    /// other for each pixel on screen.
    #[test]
    fn corners_that_share_a_place_are_handed_over_in_the_middle_of_its_pixel() {
        for (shared, middle) in [
            (0.0, 0.5),
            (5.0, 5.5),
            (5.75, 5.5),
            (16.0, 0.5),
            (-1.0, 15.5),
            (1_000_005.0, 5.5),
        ] {
            assert_eq!(place([shared; 3], 16.0), [middle; 3], "{shared}");
        }
        // As near to each other as the maths of a game may leave them.
        assert_eq!(place([5.0, 5.0, 5.0001], 16.0), [5.5; 3]);
    }

    /// The graphics card keeps 24 bits of a number, and loses a few of
    /// them between the corners.
    #[test]
    fn a_corner_stays_inside_the_edge_however_often_the_texture_repeats() {
        for span in [1024.0_f32, 16_000.0, 16_384.0, 65_536.0, 1_000_000.0] {
            let [start, end, _] = place([0.0, span, span], 16.0);
            let rounding = span.next_up() - span;
            assert!(span - end >= 4.0 * rounding, "{span}: {end}");
            assert!(start > 0.0 && span - end < 1.0, "{span}: {start}, {end}");
        }
    }

    #[test]
    fn a_triangle_far_from_the_textures_start_is_handed_over_near_it() {
        let end = 16.0 - HAIR;
        // 62,500 textures of 16 pixels further on, and as many before.
        for start in [1_000_000.0, -1_000_000.0] {
            let far = [start, start + 16.0, start + 16.0];
            assert_eq!(place(far, 16.0), [HAIR, end, end], "{start}");
        }
        // 1,000,000 is 41,666 textures of 24 pixels, and 16 pixels.
        let far = [1_000_000.0, 1_000_024.0, 1_000_024.0];
        assert_eq!(place(far, 24.0), [16.0 + HAIR, 40.0 - HAIR, 40.0 - HAIR]);
    }

    /// Where the graphics card puts a corner: game-space pixels, and a
    /// depth from -1 (nearest) to 1.
    fn on_screen(projection: Projection, x: f32, y: f32, distance: f32) -> (f32, f32, f32) {
        let m = projection.matrix();
        let (px, py, pz) = (x * distance, y * distance, distance);
        let clip = |a: f32, b: f32, c: f32, d: f32| a * px + b * py + c * pz + d;
        let w = clip(m.m3, m.m7, m.m11, m.m15);
        let (cx, cy, cz) = (
            clip(m.m0, m.m4, m.m8, m.m12) / w,
            clip(m.m1, m.m5, m.m9, m.m13) / w,
            clip(m.m2, m.m6, m.m10, m.m14) / w,
        );
        let (width, height) = projection.size;
        ((cx + 1.0) / 2.0 * width, (1.0 - cy) / 2.0 * height, cz)
    }

    const UNMOVED: Projection = Projection {
        size: (320.0, 180.0),
        camera: (0, 0),
    };

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.001
    }

    #[test]
    fn a_corner_lands_on_its_pixel_at_any_distance() {
        for distance in [1.0, 3.5, 400.0] {
            let (x, y, _) = on_screen(UNMOVED, 40.25, 150.0, distance);
            assert!(close(x, 40.25) && close(y, 150.0), "{distance}: {x}, {y}");
        }
    }

    #[test]
    fn the_camera_moves_every_corner_by_its_offset_at_any_distance() {
        let moved = Projection {
            camera: (30, -12),
            ..UNMOVED
        };
        for distance in [1.0, 3.5, 400.0] {
            let (x, y, _) = on_screen(moved, 40.0, 150.0, distance);
            assert!(close(x, 10.0) && close(y, 162.0), "{distance}: {x}, {y}");
        }
    }

    #[test]
    fn depth_grows_with_distance_from_one_on_and_never_reaches_the_far_end() {
        let depth = |distance| on_screen(UNMOVED, 0.0, 0.0, distance).2;
        assert!(close(depth(1.0), -1.0));
        assert!(depth(0.5) < -1.0, "nearer than 1 is cut away");
        assert!(depth(2.0) < depth(2.1));
        assert!(depth(100.0) < depth(200.0) && depth(1000.0) < 1.0);
    }
}
