//! Post-process shader support.
//!
//! Games declare a fragment shader that runs as a final pass on the
//! game render target as it's blitted to the window. Lua API:
//!
//! - `gfx.shader_set("name")` activates `shaders/<name>.fs` (and an
//!   optional `<name>.vs`). On web the loader prefers `<name>_es.fs`,
//!   on desktop it prefers `<name>.fs`; whichever isn't found falls
//!   back to the other. Pass `nil` to clear.
//! - `gfx.shader_uniform(name, value)` queues a uniform write. Number
//!   maps to float; 2/3/4-length tables map to vec2/vec3/vec4.
//!
//! Lua closures only enqueue requests against this manager. The
//! session drains them once per frame (where `&mut RaylibHandle` is
//! available) so that GPU resource creation and uniform writes happen
//! on the render thread.

use crate::font::drawable;
use crate::vfs::VirtualFs;
use sola_raylib::prelude::*;
use std::collections::HashMap;
use std::time::SystemTime;

/// One uniform value. Covers the types the Lua bridge can express
/// from a number or a small numeric table.
#[derive(Clone, Copy, Debug)]
pub enum ShaderValue {
    Float(f32),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Vec4([f32; 4]),
}

impl ShaderValue {
    fn apply(self, shader: &mut Shader, loc: i32) {
        if loc < 0 {
            return;
        }
        match self {
            ShaderValue::Float(v) => shader.set_shader_value(loc, v),
            ShaderValue::Vec2(v) => shader.set_shader_value(loc, v),
            ShaderValue::Vec3(v) => shader.set_shader_value(loc, v),
            ShaderValue::Vec4(v) => shader.set_shader_value(loc, v),
        }
    }
}

/// The files a shader's source was read from, with their times when they
/// were last looked at.
struct SourceFiles {
    /// Bundle/vfs key the fragment source was read from. May be
    /// `<name>.fs` or `<name>_es.fs` depending on platform / fallback.
    fs_key: String,
    /// Same for the optional vertex source.
    vs_key: Option<String>,
    fs_mtime: Option<SystemTime>,
    vs_mtime: Option<SystemTime>,
}

impl SourceFiles {
    fn new(vfs: &dyn VirtualFs, fs_key: String, vs_key: Option<String>) -> Self {
        let mut files = Self {
            fs_key,
            vs_key,
            fs_mtime: None,
            vs_mtime: None,
        };
        files.take_change(vfs);
        files
    }

    /// Whether either file's time moved since the last look. Keeps the new
    /// times, so each save is a change once, whether or not it compiles.
    fn take_change(&mut self, vfs: &dyn VirtualFs) -> bool {
        let fs_mtime = vfs.file_mtime(&self.fs_key);
        let vs_mtime = self.vs_key.as_deref().and_then(|k| vfs.file_mtime(k));
        let changed = fs_mtime != self.fs_mtime || vs_mtime != self.vs_mtime;
        self.fs_mtime = fs_mtime;
        self.vs_mtime = vs_mtime;
        changed
    }
}

/// Resolved active shader plus the metadata needed for live reload
/// and uniform replay across reloads.
struct Active {
    name: String,
    shader: Shader,
    files: SourceFiles,
    /// Last value seen for each uniform name. Replayed on live reload
    /// so the new shader picks up where the old one left off without
    /// the user having to call `shader_uniform` again.
    last_uniforms: HashMap<String, ShaderValue>,
}

#[derive(Default)]
pub struct ShaderManager {
    /// Outer Some = a request is pending. Inner Some(name) = activate
    /// that shader; inner None = clear.
    pending_shader: Option<Option<String>>,
    pending_uniforms: Vec<(String, ShaderValue)>,
    active: Option<Active>,
}

impl ShaderManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn request_set(&mut self, name: Option<String>) {
        self.pending_shader = Some(name);
    }

    pub fn queue_uniform(&mut self, name: String, value: ShaderValue) {
        self.pending_uniforms.push((drawable(name), value));
    }

    /// Drains pending requests. Call once per frame, before drawing.
    pub fn apply_pending(
        &mut self,
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        vfs: &dyn VirtualFs,
    ) {
        if let Some(req) = self.pending_shader.take() {
            match req {
                Some(name) => match load(rl, thread, vfs, &name) {
                    Ok(active) => self.active = Some(active),
                    Err(LoadError::Unreadable) => self.active = None,
                    // The shader from before stays on.
                    Err(LoadError::DoesNotCompile) => {}
                },
                None => self.active = None,
            }
        }
        if let Some(active) = self.active.as_mut() {
            for (uname, value) in self.pending_uniforms.drain(..) {
                let loc = active.shader.get_shader_location(&uname);
                value.apply(&mut active.shader, loc);
                active.last_uniforms.insert(uname, value);
            }
        } else {
            // No shader bound: drop queued writes so they don't leak
            // forward and apply to a different shader later.
            self.pending_uniforms.clear();
        }
    }

    /// Re-reads source from the vfs if either the .fs or .vs mtime
    /// has moved. Replays cached uniforms onto the rebuilt shader.
    /// Returns whether a new shader is on: when the new source doesn't
    /// load, its error is printed once and the shader from before stays.
    pub fn reload_if_changed(
        &mut self,
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        vfs: &dyn VirtualFs,
    ) -> bool {
        let Some(active) = self.active.as_mut() else {
            return false;
        };
        if !active.files.take_change(vfs) {
            return false;
        }
        let Ok(mut reloaded) = load(rl, thread, vfs, &active.name) else {
            return false;
        };
        reloaded.last_uniforms = std::mem::take(&mut active.last_uniforms);
        for (uname, value) in &reloaded.last_uniforms {
            let loc = reloaded.shader.get_shader_location(uname);
            value.apply(&mut reloaded.shader, loc);
        }
        *active = reloaded;
        true
    }

    /// Returns the currently-bound shader, if any. Used by the blit
    /// path to wrap the RT draw in `begin_shader_mode`.
    pub fn active_shader_mut(&mut self) -> Option<&mut Shader> {
        self.active.as_mut().map(|a| &mut a.shader)
    }
}

/// Why [`load`] gave no shader. It has printed the error already.
enum LoadError {
    /// No fragment source, or a source that isn't UTF-8.
    Unreadable,
    DoesNotCompile,
}

/// Reads and compiles the shader `name`, and prints what went wrong if it
/// can't.
fn load(
    rl: &mut RaylibHandle,
    thread: &RaylibThread,
    vfs: &dyn VirtualFs,
    name: &str,
) -> Result<Active, LoadError> {
    let Some((fs_key, fs_bytes)) = read_with_fallback(vfs, name, "fs") else {
        crate::msg::err!("shader '{name}': no shaders/{name}.fs (or _es.fs) found");
        return Err(LoadError::Unreadable);
    };
    let (vs_key, vs_bytes) = read_with_fallback(vfs, name, "vs").unzip();
    let fs_src = source_text(name, "fragment", fs_bytes)?;
    let vs_src = vs_bytes
        .map(|bytes| source_text(name, "vertex", bytes))
        .transpose()?;
    let default_vs = if cfg!(any(web, android, feature = "gles")) {
        vertex_shader_for(&fs_src)
    } else {
        None
    };

    let shader = rl
        .load_shader_from_memory(thread, vs_src.as_deref().or(default_vs), Some(&fs_src))
        .map_err(|e| {
            crate::msg::err!("shader '{name}': failed to load: {e}");
            LoadError::DoesNotCompile
        })?;
    if !shader.is_shader_valid() {
        crate::msg::err!("shader '{name}': compile/link failed (see GL log above)");
        return Err(LoadError::DoesNotCompile);
    }

    Ok(Active {
        name: name.to_string(),
        shader,
        files: SourceFiles::new(vfs, fs_key, vs_key),
        last_uniforms: HashMap::new(),
    })
}

/// raylib's vertex shader for OpenGL ES 2, whose names a fragment shader of
/// `#version 100` reads.
const VERTEX_SHADER_100: &str = "#version 100
precision highp float;
attribute vec3 vertexPosition;
attribute vec2 vertexTexCoord;
attribute vec4 vertexColor;
uniform mat4 mvp;
varying vec2 fragTexCoord;
varying vec4 fragColor;
void main() {
  fragTexCoord = vertexTexCoord;
  fragColor = vertexColor;
  gl_Position = mvp * vec4(vertexPosition, 1.0);
}
";

/// The vertex shader for a game's `fragment` shader that comes without one,
/// on OpenGL ES 3. GLSL ES reads a shader that names no version as 100.
/// `None` is raylib's own, which is `#version 300 es` there,
/// and both halves of a shader have to be of one version.
fn vertex_shader_for(fragment: &str) -> Option<&'static str> {
    let version = fragment
        .lines()
        .find_map(|line| line.trim_start().strip_prefix("#version"))
        .and_then(|rest| rest.split_whitespace().next())
        .unwrap_or("100");
    (version == "100").then_some(VERTEX_SHADER_100)
}

fn source_text(name: &str, stage: &str, bytes: Vec<u8>) -> Result<String, LoadError> {
    String::from_utf8(bytes).map(drawable).map_err(|e| {
        crate::msg::err!("shader '{name}': {stage} source not valid utf-8: {e}");
        LoadError::Unreadable
    })
}

#[cfg(test)]
impl ShaderManager {
    /// Test-only: what the game last asked for and no window has applied
    /// yet: the name of a shader, or `Some(None)` to turn it off.
    pub(crate) fn requested_for_test(&self) -> Option<Option<&str>> {
        self.pending_shader.as_ref().map(Option::as_deref)
    }

    /// Test-only: the value the game last gave the uniform `name` that no
    /// window has applied yet.
    pub(crate) fn uniform_for_test(&self, name: &str) -> Option<ShaderValue> {
        let mut writes = self.pending_uniforms.iter().rev();
        writes.find(|(n, _)| n == name).map(|&(_, value)| value)
    }
}

/// Reads `shaders/<name>.<ext>` with the platform-preferred filename
/// first and the alt as fallback. Returns the key that hit and its
/// bytes so callers can stat / reload against the same file.
fn read_with_fallback(vfs: &dyn VirtualFs, name: &str, ext: &str) -> Option<(String, Vec<u8>)> {
    let primary = primary_key(name, ext);
    let alt = alt_key(name, ext);
    if let Some(bytes) = vfs.read_file(&primary) {
        return Some((primary, bytes));
    }
    if let Some(bytes) = vfs.read_file(&alt) {
        return Some((alt, bytes));
    }
    None
}

// GLES contexts (web, Android, and the `gles` feature for Linux ARM
// builds) want the v100 `_es` shaders; desktop GL 3.3 wants the v330
// `.fs`. Prefer the matching variant, fall back to the other.
#[cfg(any(web, android, feature = "gles"))]
fn primary_key(name: &str, ext: &str) -> String {
    format!("shaders/{name}_es.{ext}")
}
#[cfg(any(web, android, feature = "gles"))]
fn alt_key(name: &str, ext: &str) -> String {
    format!("shaders/{name}.{ext}")
}
#[cfg(not(any(web, android, feature = "gles")))]
fn primary_key(name: &str, ext: &str) -> String {
    format!("shaders/{name}.{ext}")
}
#[cfg(not(any(web, android, feature = "gles")))]
fn alt_key(name: &str, ext: &str) -> String {
    format!("shaders/{name}_es.{ext}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn primary_then_alt_keys_pair_by_platform() {
        let p = primary_key("crt", "fs");
        let a = alt_key("crt", "fs");
        assert!(p == "shaders/crt.fs" || p == "shaders/crt_es.fs");
        assert!(a == "shaders/crt.fs" || a == "shaders/crt_es.fs");
        assert_ne!(p, a);
    }

    fn project_with_both_crt_variants() -> crate::vfs::BundleBacked {
        let mut b = crate::bundle::Bundle::new();
        b.insert("shaders/crt.fs", b"desktop".to_vec());
        b.insert("shaders/crt_es.fs", b"gles".to_vec());
        crate::vfs::BundleBacked::new(b)
    }

    #[test]
    #[cfg(not(any(web, android, feature = "gles")))]
    fn desktop_gl_build_prefers_the_330_variant() {
        let vfs = project_with_both_crt_variants();
        let (key, bytes) = read_with_fallback(&vfs, "crt", "fs").unwrap();
        assert_eq!(key, "shaders/crt.fs");
        assert_eq!(bytes, b"desktop");
    }

    #[test]
    #[cfg(any(web, android, feature = "gles"))]
    fn gles_build_prefers_the_es_variant() {
        let vfs = project_with_both_crt_variants();
        let (key, bytes) = read_with_fallback(&vfs, "crt", "fs").unwrap();
        assert_eq!(key, "shaders/crt_es.fs");
        assert_eq!(bytes, b"gles");
    }

    #[test]
    fn falls_back_to_the_only_variant_shipped() {
        let mut b = crate::bundle::Bundle::new();
        b.insert("shaders/gb_es.fs", b"only".to_vec());
        let vfs = crate::vfs::BundleBacked::new(b);
        let (key, _) = read_with_fallback(&vfs, "gb", "fs").unwrap();
        assert_eq!(key, "shaders/gb_es.fs");
    }

    #[test]
    fn each_save_of_a_shader_file_is_a_change_once() {
        let dir = tempfile::TempDir::new().unwrap();
        let shaders = dir.path().join("shaders");
        std::fs::create_dir(&shaders).unwrap();
        let save = |file: &str, secs| {
            let path = shaders.join(file);
            std::fs::write(&path, "void main() {}").unwrap();
            crate::vfs::touch(&path, SystemTime::UNIX_EPOCH + Duration::from_secs(secs));
        };
        save("crt.fs", 1);
        save("crt.vs", 1);
        let vfs = crate::vfs::FsBacked::from_script_path(&dir.path().join("main.lua"));
        let mut files =
            SourceFiles::new(&vfs, "shaders/crt.fs".into(), Some("shaders/crt.vs".into()));
        assert!(!files.take_change(&vfs));

        for (file, secs) in [("crt.fs", 2), ("crt.vs", 2), ("crt.fs", 3)] {
            save(file, secs);
            assert!(files.take_change(&vfs), "{file} saved at {secs}");
            assert!(!files.take_change(&vfs), "{file} not saved again");
        }
    }

    #[test]
    fn a_version_100_fragment_shader_gets_a_vertex_shader_of_its_version() {
        for source in [
            "// CRT\n#version 100\nprecision mediump float;",
            "#version 100 // for the web",
            "void main() {} // no version is 100",
        ] {
            let vertex = vertex_shader_for(source).expect("raylib's own is of another version");
            assert!(vertex.starts_with("#version 100\n"), "{source}");
        }
    }

    #[test]
    fn other_fragment_shaders_get_raylibs_own_vertex_shader() {
        for source in ["#version 300 es\n", "#version 330\n"] {
            assert_eq!(vertex_shader_for(source), None, "{source}");
        }
    }

    #[test]
    fn empty_manager_starts_inactive() {
        let m = ShaderManager::new();
        assert!(m.active.is_none());
    }

    #[test]
    fn clearing_request_drops_active_on_apply() {
        let mut m = ShaderManager::new();
        m.request_set(None);
        assert!(matches!(m.pending_shader, Some(None)));
    }

    #[test]
    fn a_uniform_name_never_holds_a_zero_byte() {
        let mut m = ShaderManager::new();
        m.queue_uniform("u_\0x".into(), ShaderValue::Float(1.0));
        assert_eq!(m.pending_uniforms[0].0, "u_\u{fffd}x");
    }
}
