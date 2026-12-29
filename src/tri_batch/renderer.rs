//! Drawing a **triangle batch** into the render target, with rlgl's own
//! vertex buffer and a small shader. All of rlgl's state it changes is
//! put back after each batch, so the 2D drawing around it never notices.

use super::{CORNER, TRIANGLE};
use crate::palette::color;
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
varying lowp vec4 tint;
void main() {
  uv = vertexTexCoord;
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
out vec4 tint;
void main() {
  uv = vertexTexCoord;
  tint = vertexColor;
  gl_Position = mvp * vec4(vertexPosition, 1.0);
}";

// `uv` counts the texture's pixels. The texture repeats here, because
// WebGL 1 can't repeat one whose sides aren't powers of two. A fully
// transparent pixel is dropped, or it would hide what is behind it.
#[cfg(any(web, android, feature = "gles"))]
const FRAGMENT_SHADER: &std::ffi::CStr = c"#version 100
precision highp float;
varying highp vec2 uv;
varying lowp vec4 tint;
uniform sampler2D texture0;
uniform vec2 textureSize0;
void main() {
  vec2 pixel = min(floor(mod(uv, textureSize0)), textureSize0 - 1.0) + 0.5;
  vec4 c = texture2D(texture0, pixel / textureSize0);
  if (c.a < 1.0 / 512.0) discard;
  gl_FragColor = c * tint;
}";
#[cfg(not(any(web, android, feature = "gles")))]
const FRAGMENT_SHADER: &std::ffi::CStr = c"#version 330
in vec2 uv;
in vec4 tint;
uniform sampler2D texture0;
uniform vec2 textureSize0;
out vec4 finalColor;
void main() {
  vec2 pixel = min(floor(mod(uv, textureSize0)), textureSize0 - 1.0) + 0.5;
  vec4 c = texture(texture0, pixel / textureSize0);
  if (c.a < 1.0 / 512.0) discard;
  finalColor = c * tint;
}";

/// What the triangles are seen through: the render target's size in
/// game-space pixels, and the **Camera**'s offset.
#[derive(Clone, Copy)]
pub(crate) struct View {
    pub(crate) size: (f32, f32),
    pub(crate) camera: (i32, i32),
}

impl View {
    /// Takes a corner `(x * distance, y * distance, distance)` to clip
    /// space, where the graphics card divides by `distance` again. That
    /// division is what keeps a texture's perspective correct. The depth
    /// comes out as `1 - NEAR / distance`, so there is no far limit.
    ///
    /// The Camera's offset is in here, because rlgl's own translation
    /// would be added before the division.
    fn projection(self) -> ffi::Matrix {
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
            Some(Self {
                shader,
                texture_size: ffi::GetShaderLocation(shader, c"textureSize0".as_ptr()),
            })
        }
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        // SAFETY: the shader is this program's own, and the session drops
        // it before the window (see the field order of `Session`).
        unsafe { ffi::UnloadShader(self.shader) }
    }
}

/// Draws the session's triangle batches.
#[derive(Default)]
pub(crate) struct TriangleRenderer {
    /// Loaded at the first batch, so a game without one never pays for
    /// it. `Some(None)` when the driver refused it: it isn't tried again.
    program: Option<Option<Program>>,
    /// Whether this frame's depth is cleared already.
    depth_clear: bool,
    /// The buffer batches are read into, kept from frame to frame.
    pub(crate) values: Vec<f32>,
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

    /// Draws `values`, as [`super::read_triangles`] left them, with
    /// `texture`, or flat without one. Call it inside the render target's
    /// texture mode.
    pub(crate) fn draw(&mut self, values: &[f32], texture: Option<&Texture2D>, view: View) {
        let Some(program) = self.program.get_or_insert_with(Program::load) else {
            return;
        };
        // SAFETY: rlgl state and vertex calls on the main thread, inside
        // an active texture mode. The flush before keeps the 2D drawing
        // so far out of the new state, the flush after draws the
        // triangles while it holds, and everything changed is put back.
        // `size` outlives the call that copies it.
        unsafe {
            ffi::rlDrawRenderBatchActive();
            if !self.depth_clear {
                clear_depth();
                self.depth_clear = true;
            }
            let (texture_id, size) = match texture {
                Some(t) => (t.id, [t.width as f32, t.height as f32]),
                // One white pixel, which the palette slot's color tints.
                None => (ffi::rlGetTextureIdDefault(), [1.0, 1.0]),
            };
            ffi::BeginShaderMode(program.shader);
            ffi::SetShaderValue(
                program.shader,
                program.texture_size,
                size.as_ptr().cast(),
                ffi::ShaderUniformDataType::SHADER_UNIFORM_VEC2 as i32,
            );
            let projection = ffi::rlGetMatrixProjection();
            let modelview = ffi::rlGetMatrixModelview();
            ffi::rlSetMatrixProjection(view.projection());
            ffi::rlSetMatrixModelview(IDENTITY);
            // Takes the Camera's own translation out for the batch.
            ffi::rlPushMatrix();
            ffi::rlLoadIdentity();
            // Both sides of a triangle show.
            ffi::rlDisableBackfaceCulling();
            ffi::rlEnableDepthTest();

            // Before `rlBegin`, which takes the texture for its draw.
            ffi::rlSetTexture(texture_id);
            ffi::rlBegin(ffi::RL_TRIANGLES as i32);
            submit(values);
            ffi::rlEnd();
            ffi::rlSetTexture(0);
            ffi::rlDrawRenderBatchActive();

            ffi::rlDisableDepthTest();
            ffi::rlEnableBackfaceCulling();
            ffi::rlPopMatrix();
            ffi::rlSetMatrixProjection(projection);
            ffi::rlSetMatrixModelview(modelview);
            ffi::EndShaderMode();
        }
    }
}

/// Hands every triangle's corners to rlgl, which draws by itself when its
/// buffer is full.
///
/// # Safety
///
/// Between `rlBegin(RL_TRIANGLES)` and `rlEnd`.
unsafe fn submit(values: &[f32]) {
    for triangle in values.as_chunks::<TRIANGLE>().0 {
        let (corners, slot) = triangle.split_at(3 * CORNER);
        let tint = color(slot[0] as i32);
        // SAFETY: the caller has begun the triangles.
        unsafe {
            ffi::rlColor4ub(tint.r, tint.g, tint.b, tint.a);
            for &[x, y, distance, u, v] in corners.as_chunks::<CORNER>().0 {
                ffi::rlTexCoord2f(u, v);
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

    /// Where the graphics card puts a corner: game-space pixels, and a
    /// depth from -1 (nearest) to 1.
    fn on_screen(view: View, x: f32, y: f32, distance: f32) -> (f32, f32, f32) {
        let m = view.projection();
        let (px, py, pz) = (x * distance, y * distance, distance);
        let clip = |a: f32, b: f32, c: f32, d: f32| a * px + b * py + c * pz + d;
        let w = clip(m.m3, m.m7, m.m11, m.m15);
        let (cx, cy, cz) = (
            clip(m.m0, m.m4, m.m8, m.m12) / w,
            clip(m.m1, m.m5, m.m9, m.m13) / w,
            clip(m.m2, m.m6, m.m10, m.m14) / w,
        );
        let (width, height) = view.size;
        ((cx + 1.0) / 2.0 * width, (1.0 - cy) / 2.0 * height, cz)
    }

    const VIEW: View = View {
        size: (320.0, 180.0),
        camera: (0, 0),
    };

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.001
    }

    #[test]
    fn a_corner_lands_on_its_pixel_at_any_distance() {
        for distance in [1.0, 3.5, 400.0] {
            let (x, y, _) = on_screen(VIEW, 40.25, 150.0, distance);
            assert!(close(x, 40.25) && close(y, 150.0), "{distance}: {x}, {y}");
        }
    }

    #[test]
    fn the_camera_moves_every_corner_by_its_offset_at_any_distance() {
        let view = View {
            camera: (30, -12),
            ..VIEW
        };
        for distance in [1.0, 3.5, 400.0] {
            let (x, y, _) = on_screen(view, 40.0, 150.0, distance);
            assert!(close(x, 10.0) && close(y, 162.0), "{distance}: {x}, {y}");
        }
    }

    #[test]
    fn depth_grows_with_distance_from_one_on_and_never_reaches_the_far_end() {
        let depth = |distance| on_screen(VIEW, 0.0, 0.0, distance).2;
        assert!(close(depth(1.0), -1.0));
        assert!(depth(0.5) < -1.0, "nearer than 1 is cut away");
        assert!(depth(2.0) < depth(2.1));
        assert!(depth(100.0) < depth(200.0) && depth(1000.0) < 1.0);
    }
}
