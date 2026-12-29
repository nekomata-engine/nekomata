//! THROWAWAY (#626): the 3D prototype. Never merged. Adds `gfx.p3d_*`,
//! enough to compare plain tables, number blocks and meshes on the
//! graphics card, and the depth buffer with triangles sorted here.
//!
//! A triangle is 16 numbers, from a table or a block:
//! `x, y, dist, u, v` for each of its three corners, then a palette slot.
//! `x, y` are game-space pixels, `u, v` pixels of the texture.

use mlua::prelude::*;
use sola_raylib::ffi;
use std::cell::{Cell, RefCell};

const TRI: usize = 16;

#[cfg(any(web, android, feature = "gles"))]
const VS: &std::ffi::CStr = c"#version 100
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
#[cfg(any(web, android, feature = "gles"))]
const FS: &std::ffi::CStr = c"#version 100
precision highp float;
varying highp vec2 uv;
varying lowp vec4 tint;
uniform sampler2D texture0;
uniform vec4 rect;
uniform vec2 texSize;
void main() {
  vec2 t = min(floor(mod(uv, rect.zw)), rect.zw - 1.0) + 0.5;
  vec4 c = texture2D(texture0, (rect.xy + t) / texSize);
  if (c.a < 0.5) discard;
  gl_FragColor = c * tint;
}";
#[cfg(not(any(web, android, feature = "gles")))]
const VS: &std::ffi::CStr = c"#version 330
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
#[cfg(not(any(web, android, feature = "gles")))]
const FS: &std::ffi::CStr = c"#version 330
in vec2 uv;
in vec4 tint;
uniform sampler2D texture0;
uniform vec4 rect;
uniform vec2 texSize;
out vec4 finalColor;
void main() {
  vec2 t = min(floor(mod(uv, rect.zw)), rect.zw - 1.0) + 0.5;
  vec4 c = texture(texture0, (rect.xy + t) / texSize);
  if (c.a < 0.5) discard;
  finalColor = c * tint;
}";

#[derive(Clone, Copy)]
struct Program {
    shader: ffi::Shader,
    rect: i32,
    tex_size: i32,
}

thread_local! {
    static PROGRAM: Cell<Option<Program>> = const { Cell::new(None) };
    /// The sprite sheet's texture id and size, set before every `_draw`.
    static SHEET: Cell<(u32, f32, f32)> = const { Cell::new((0, 1.0, 1.0)) };
    static SCREEN: Cell<(f32, f32)> = const { Cell::new((320.0, 180.0)) };
    /// The nearest distance the depth buffer can hold.
    static NEAR: Cell<f32> = const { Cell::new(1.0) };
    static VALUES: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
    static ORDER: RefCell<Vec<(f32, u32)>> = const { RefCell::new(Vec::new()) };
}

pub fn begin_draw(sheet: Option<&sola_raylib::prelude::Texture2D>, w: f32, h: f32) {
    SHEET.set(sheet.map_or((0, 1.0, 1.0), |t| (t.id, t.width as f32, t.height as f32)));
    SCREEN.set((w, h));
}

fn program() -> Program {
    if let Some(p) = PROGRAM.get() {
        return p;
    }
    // SAFETY: NUL-terminated sources, on the main thread with a GL context.
    let p = unsafe {
        let shader = ffi::LoadShaderFromMemory(VS.as_ptr(), FS.as_ptr());
        Program {
            shader,
            rect: ffi::GetShaderLocation(shader, c"rect".as_ptr()),
            tex_size: ffi::GetShaderLocation(shader, c"texSize".as_ptr()),
        }
    };
    PROGRAM.set(Some(p));
    p
}

/// Takes a corner `(x * dist, y * dist, dist)` to clip space, where the
/// graphics card divides by `dist` again. That division is what makes the
/// textures' perspective correct. There is no far limit.
fn projection() -> ffi::Matrix {
    let (w, h) = SCREEN.get();
    // SAFETY: a struct of floats.
    let mut m: ffi::Matrix = unsafe { std::mem::zeroed() };
    m.m0 = 2.0 / w;
    m.m8 = -1.0;
    m.m5 = -2.0 / h;
    m.m9 = 1.0;
    m.m10 = 1.0;
    m.m14 = -2.0 * NEAR.get();
    m.m11 = 1.0;
    m
}

fn identity() -> ffi::Matrix {
    // SAFETY: a struct of floats.
    let mut m: ffi::Matrix = unsafe { std::mem::zeroed() };
    (m.m0, m.m5, m.m10, m.m15) = (1.0, 1.0, 1.0, 1.0);
    m
}

unsafe fn set_uniforms(p: Program, rect: [f32; 4]) {
    let (_, w, h) = SHEET.get();
    let size = [w, h];
    let vec4 = ffi::ShaderUniformDataType::SHADER_UNIFORM_VEC4 as i32;
    let vec2 = ffi::ShaderUniformDataType::SHADER_UNIFORM_VEC2 as i32;
    unsafe {
        ffi::SetShaderValue(p.shader, p.rect, rect.as_ptr().cast(), vec4);
        ffi::SetShaderValue(p.shader, p.tex_size, size.as_ptr().cast(), vec2);
    }
}

unsafe fn depth_state(depth: bool) {
    unsafe {
        ffi::rlDisableBackfaceCulling();
        if depth {
            ffi::rlEnableDepthTest();
        }
    }
}

unsafe fn restore_state() {
    unsafe {
        ffi::rlDisableDepthTest();
        ffi::rlEnableBackfaceCulling();
    }
}

fn draw_triangles(values: &[f32], sort: bool, rect: [f32; 4]) {
    let p = program();
    let one = |t: &[f32]| {
        let c = crate::palette::color(t[15] as i32);
        // SAFETY: rlgl vertex calls between rlBegin and rlEnd below.
        unsafe {
            ffi::rlColor4ub(c.r, c.g, c.b, 255);
            for v in t[..15].as_chunks::<5>().0 {
                ffi::rlTexCoord2f(v[3], v[4]);
                ffi::rlVertex3f(v[0] * v[2], v[1] * v[2], v[2]);
            }
        }
    };
    // SAFETY: plain rlgl state calls on the main thread, inside an active
    // texture mode. Everything changed is put back.
    unsafe {
        ffi::rlDrawRenderBatchActive();
        ffi::BeginShaderMode(p.shader);
        set_uniforms(p, rect);
        let (proj, view) = (ffi::rlGetMatrixProjection(), ffi::rlGetMatrixModelview());
        ffi::rlSetMatrixProjection(projection());
        ffi::rlSetMatrixModelview(identity());
        ffi::rlPushMatrix();
        ffi::rlLoadIdentity();
        depth_state(!sort);
        ffi::rlSetTexture(SHEET.get().0);
        ffi::rlBegin(ffi::RL_TRIANGLES as i32);
        ffi::rlSetTexture(SHEET.get().0);
        if sort {
            ORDER.with_borrow_mut(|order| {
                order.clear();
                order.extend(
                    values
                        .chunks_exact(TRI)
                        .enumerate()
                        .map(|(i, t)| (t[2] + t[7] + t[12], i as u32)),
                );
                order.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
                for &(_, i) in order.iter() {
                    one(&values[i as usize * TRI..][..TRI]);
                }
            });
        } else {
            values.chunks_exact(TRI).for_each(one);
        }
        ffi::rlEnd();
        ffi::rlSetTexture(0);
        ffi::rlDrawRenderBatchActive();
        restore_state();
        ffi::rlPopMatrix();
        ffi::rlSetMatrixProjection(proj);
        ffi::rlSetMatrixModelview(view);
        ffi::EndShaderMode();
    }
}

/// Reads the first `n` values of a flat table in one protected call, so
/// the tables aren't measured through a slow reader.
fn read_table(lua: &Lua, table: &LuaTable, n: usize, out: &mut Vec<f32>) -> LuaResult<()> {
    if table.raw_len() < n {
        return Err(LuaError::runtime("p3d: the table is too short"));
    }
    out.clear();
    out.reserve(n);
    let mut bad = false;
    // SAFETY: the table is at index 1; each read is popped, so the stack
    // never grows by more than one slot.
    unsafe {
        lua.exec_raw::<()>(table, |state| {
            for i in 1..=n {
                mlua::ffi::lua_rawgeti(state, 1, i as _);
                bad |= mlua::ffi::lua_type(state, -1) != mlua::ffi::LUA_TNUMBER;
                out.push(mlua::ffi::lua_tonumber(state, -1) as f32);
                mlua::ffi::lua_pop(state, 1);
            }
            mlua::ffi::lua_settop(state, 0);
        })?;
    }
    if bad {
        return Err(LuaError::runtime("p3d: number expected in the table"));
    }
    Ok(())
}

/// A **number block**: rows and columns of numbers outside Lua's tables.
struct Block {
    cols: usize,
    data: Vec<f64>,
}

impl LuaUserData for Block {
    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        // Fills the block from a flat table.
        methods.add_method_mut("load", |_, b, t: LuaTable| {
            for (i, v) in b.data.iter_mut().enumerate() {
                *v = t.raw_get(i + 1)?;
            }
            Ok(())
        });
        // Applies a 3x4 matrix to the points in `src`, a block of three
        // columns like this one, into the rows from `row` (0-based) on.
        methods.add_method_mut(
            "apply",
            |_, b, (src, m, row): (LuaUserDataRef<Block>, LuaTable, usize)| {
                let mut k = [0f64; 12];
                for (i, v) in k.iter_mut().enumerate() {
                    *v = m.raw_get(i + 1)?;
                }
                let at = row * 3;
                if src.cols != 3 || b.cols != 3 || at + src.data.len() > b.data.len() {
                    return Err(LuaError::runtime("p3d: blocks don't match"));
                }
                let from = src.data.as_chunks::<3>().0;
                let to = b.data[at..].as_chunks_mut::<3>().0;
                for ([x, y, z], d) in from.iter().zip(to) {
                    d[0] = k[0] * x + k[1] * y + k[2] * z + k[3];
                    d[1] = k[4] * x + k[5] * y + k[6] * z + k[7];
                    d[2] = k[8] * x + k[9] * y + k[10] * z + k[11];
                }
                Ok(())
            },
        );
        // Divides column `a` by column `by` in every row.
        methods.add_method_mut("div", |_, b, (a, by): (usize, usize)| {
            let cols = b.cols;
            if a >= cols || by >= cols {
                return Err(LuaError::runtime("p3d: no such column"));
            }
            for r in b.data.chunks_exact_mut(cols) {
                r[a] /= r[by];
            }
            Ok(())
        });
        // Writes a mesh's triangles from `row` on: a copy of `tris`, with
        // each corner's place taken from the row of `points` that
        // `corners` names, counted from `first`.
        type Take<'a> = (
            LuaUserDataRef<Block>,
            LuaUserDataRef<Block>,
            LuaUserDataRef<Block>,
            usize,
            usize,
        );
        methods.add_method_mut("take", |_, b, args: Take| {
            let (tris, corners, points, first, row) = args;
            let points = points
                .data
                .get(first * 3..)
                .ok_or_else(|| LuaError::runtime("p3d: no such point"))?
                .as_chunks::<3>()
                .0;
            let to = b
                .data
                .get_mut(row * TRI..row * TRI + tris.data.len())
                .ok_or_else(|| LuaError::runtime("p3d: block too small"))?
                .as_chunks_mut::<TRI>()
                .0;
            let from = tris.data.as_chunks::<TRI>().0;
            for ((d, s), c) in to.iter_mut().zip(from).zip(corners.data.as_chunks::<3>().0) {
                *d = *s;
                for (i, &p) in c.iter().enumerate() {
                    d[i * 5..i * 5 + 3].copy_from_slice(&points[p as usize]);
                }
            }
            Ok(())
        });
    }
}

/// Triangles in the graphics card's memory.
struct Mesh {
    vao: u32,
    vbo: u32,
    corners: i32,
}

const STRIDE: usize = 9;

impl Drop for Mesh {
    fn drop(&mut self) {
        // SAFETY: ids this mesh owns. At exit the window may be gone,
        // together with the buffers.
        unsafe {
            if ffi::IsWindowReady() {
                ffi::rlUnloadVertexArray(self.vao);
                ffi::rlUnloadVertexBuffer(self.vbo);
            }
        }
    }
}

impl LuaUserData for Mesh {}

/// Binds the mesh's corners to the shader's inputs. A driver without
/// vertex arrays needs it before every draw.
unsafe fn bind_corners(p: Program, vbo: u32) {
    let float = ffi::RL_FLOAT as i32;
    let stride = (STRIDE * 4) as i32;
    unsafe {
        ffi::rlEnableVertexBuffer(vbo);
        for (loc, size, offset) in [
            (ffi::ShaderLocationIndex::SHADER_LOC_VERTEX_POSITION, 3, 0),
            (
                ffi::ShaderLocationIndex::SHADER_LOC_VERTEX_TEXCOORD01,
                2,
                12,
            ),
            (ffi::ShaderLocationIndex::SHADER_LOC_VERTEX_COLOR, 4, 20),
        ] {
            let index = *p.shader.locs.add(loc as usize) as u32;
            ffi::rlSetVertexAttribute(index, size, float, false, stride, offset);
            ffi::rlEnableVertexAttribute(index);
        }
    }
}

fn new_mesh(lua: &Lua, (table, tris): (LuaTable, usize)) -> LuaResult<Mesh> {
    let p = program();
    let mut v = Vec::new();
    read_table(lua, &table, tris * TRI, &mut v)?;
    let mut data: Vec<f32> = Vec::with_capacity(tris * 3 * STRIDE);
    for t in v.chunks_exact(TRI) {
        let c = crate::palette::color(t[15] as i32);
        for corner in t[..15].as_chunks::<5>().0 {
            data.extend_from_slice(corner);
            data.extend([c.r, c.g, c.b, 255].map(|b| b as f32 / 255.0));
        }
    }
    // SAFETY: uploads `data`, which outlives the call.
    unsafe {
        ffi::rlDrawRenderBatchActive();
        let vao = ffi::rlLoadVertexArray();
        ffi::rlEnableVertexArray(vao);
        let vbo = ffi::rlLoadVertexBuffer(data.as_ptr().cast(), (data.len() * 4) as i32, false);
        bind_corners(p, vbo);
        ffi::rlDisableVertexArray();
        ffi::rlDisableVertexBuffer();
        Ok(Mesh {
            vao,
            vbo,
            corners: (tris * 3) as i32,
        })
    }
}

/// `gfx.p3d_meshes(list, n, depth, x, y, w, h)`: draws `n` objects
/// `{ mesh = , m = }`, one draw call each, the graphics card doing the
/// maths.
fn draw_meshes(
    (list, n, depth, x, y, w, h): (LuaTable, usize, bool, f32, f32, f32, f32),
) -> LuaResult<()> {
    let p = program();
    let mvp = projection();
    // SAFETY: as in `draw_triangles`.
    unsafe {
        ffi::rlDrawRenderBatchActive();
        set_uniforms(p, [x, y, w, h]);
        ffi::rlEnableShader(p.shader.id);
        let locs = p.shader.locs;
        let at = |i: ffi::ShaderLocationIndex| *locs.add(i as usize);
        let white = [1.0f32; 4];
        ffi::rlSetUniform(
            at(ffi::ShaderLocationIndex::SHADER_LOC_COLOR_DIFFUSE),
            white.as_ptr().cast(),
            ffi::ShaderUniformDataType::SHADER_UNIFORM_VEC4 as i32,
            1,
        );
        let mvp_loc = at(ffi::ShaderLocationIndex::SHADER_LOC_MATRIX_MVP);
        ffi::rlActiveTextureSlot(0);
        ffi::rlEnableTexture(SHEET.get().0);
        depth_state(depth);
        let mut result = Ok(());
        for i in 1..=n {
            result = draw_one(&list, i, p, &mvp, mvp_loc);
            if result.is_err() {
                break;
            }
        }
        ffi::rlDisableVertexArray();
        ffi::rlDisableVertexBuffer();
        ffi::rlDisableTexture();
        ffi::rlDisableShader();
        restore_state();
        result
    }
}

unsafe fn draw_one(
    list: &LuaTable,
    i: usize,
    p: Program,
    proj: &ffi::Matrix,
    mvp_loc: i32,
) -> LuaResult<()> {
    let object: LuaTable = list.raw_get(i)?;
    let mesh: LuaUserDataRef<Mesh> = object.raw_get("gpu")?;
    let m: LuaTable = object.raw_get("m")?;
    let mut k = [0f32; 12];
    for (i, v) in k.iter_mut().enumerate() {
        *v = m.raw_get(i + 1)?;
    }
    let [x, y, d] = [&k[0..4], &k[4..8], &k[8..12]];
    let row_x = |c: usize| proj.m0 * x[c] + proj.m8 * d[c];
    let row_y = |c: usize| proj.m5 * y[c] + proj.m9 * d[c];
    let mvp = ffi::Matrix {
        m0: row_x(0),
        m4: row_x(1),
        m8: row_x(2),
        m12: row_x(3),
        m1: row_y(0),
        m5: row_y(1),
        m9: row_y(2),
        m13: row_y(3),
        m2: d[0],
        m6: d[1],
        m10: d[2],
        m14: d[3] + proj.m14,
        m3: d[0],
        m7: d[1],
        m11: d[2],
        m15: d[3],
    };
    // SAFETY: called from `draw_meshes`, with its shader enabled.
    unsafe {
        ffi::rlSetUniformMatrix(mvp_loc, mvp);
        if !ffi::rlEnableVertexArray(mesh.vao) {
            bind_corners(p, mesh.vbo);
        }
        ffi::rlDrawVertexArray(0, mesh.corners);
    }
    Ok(())
}

/// The bits of the depth buffer that is really there.
fn depth_bits() -> i32 {
    let mut bits = 0i32;
    #[cfg(any(web, android))]
    {
        #[cfg_attr(android, link(name = "GLESv2"))]
        unsafe extern "C" {
            fn glGetIntegerv(name: u32, out: *mut i32);
        }
        // SAFETY: GL_DEPTH_BITS writes one integer.
        unsafe { glGetIntegerv(0x0D56, &mut bits) };
    }
    #[cfg(desktop)]
    // SAFETY: the function has this signature in every OpenGL 3 driver.
    // It asks for the depth size (0x8216) of the depth attachment (0x8D00)
    // of the bound framebuffer (0x8D40).
    unsafe {
        let f = ffi::rlGetProcAddress(c"glGetFramebufferAttachmentParameteriv".as_ptr());
        if !f.is_null() {
            type Get = unsafe extern "system" fn(u32, u32, u32, *mut i32);
            let f = std::mem::transmute::<*mut std::ffi::c_void, Get>(f);
            f(0x8D40, 0x8D00, 0x8216, &mut bits);
        }
    }
    bits
}

pub fn register(lua: &Lua) -> LuaResult<()> {
    let gfx: LuaTable = lua.globals().get("gfx")?;
    let start = std::time::Instant::now();
    gfx.set(
        "p3d_now",
        lua.create_function(move |_, ()| Ok(start.elapsed().as_secs_f64() * 1000.0))?,
    )?;
    gfx.set(
        "p3d_depth_bits",
        lua.create_function(|_, ()| Ok(depth_bits()))?,
    )?;
    gfx.set(
        "p3d_near",
        lua.create_function(|_, near: f32| {
            NEAR.set(near);
            Ok(())
        })?,
    )?;
    gfx.set(
        "p3d_block",
        lua.create_function(|_, (rows, cols): (usize, usize)| {
            Ok(Block {
                cols,
                data: vec![0.0; rows * cols],
            })
        })?,
    )?;
    gfx.set("p3d_mesh", lua.create_function(new_mesh)?)?;
    gfx.set(
        "p3d_meshes",
        lua.create_function(|_, args| draw_meshes(args))?,
    )?;
    type BatchArgs = (LuaValue, usize, bool, f32, f32, f32, f32);
    gfx.set(
        "p3d_tri_batch",
        lua.create_function(|lua, (values, tris, sort, x, y, w, h): BatchArgs| {
            VALUES.with_borrow_mut(|buf| {
                match &values {
                    LuaValue::Table(t) => read_table(lua, t, tris * TRI, buf)?,
                    LuaValue::UserData(u) => {
                        let b = u.borrow::<Block>()?;
                        let src = b
                            .data
                            .get(..tris * TRI)
                            .ok_or_else(|| LuaError::runtime("p3d: the block is too short"))?;
                        buf.clear();
                        buf.extend(src.iter().map(|&v| v as f32));
                    }
                    _ => return Err(LuaError::runtime("p3d: table or block expected")),
                }
                draw_triangles(buf, sort, [x, y, w, h]);
                Ok(())
            })
        })?,
    )?;
    Ok(())
}
