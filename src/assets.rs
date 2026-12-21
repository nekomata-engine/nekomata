//! Asset loading: Lua script, sprite sheet, and SFX. All loaders work
//! through the `VirtualFs` trait so they don't know or care whether the
//! bytes came from disk or from a compiled bundle.

use crate::lua_vm::LuaVm;
use crate::preprocess::preprocess;
use crate::vfs::VirtualFs;
use mlua::prelude::*;
use sola_raylib::prelude::*;
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

/// Lua chunk name for a file path. The `@` prefix makes Lua treat the
/// name as a file: errors read `path:line:` and, when the path is longer
/// than Lua's chunk-id limit, keep its tail (`...game/player.lua:1:`)
/// instead of cutting the file name off as `[string "/long/pre..."]`.
pub fn file_chunk_name(path: &str) -> String {
    format!("@{path}")
}

/// The Lua VM whose dialect the files a Lua state loads are prepared
/// for, kept in its app data. See [`set_chunk_dialect`].
#[derive(Clone, Copy)]
struct ChunkDialect(LuaVm);

/// Makes every Lua file `lua` loads from now on (`load_script`,
/// `require`, `compile_changed_lua`) go through the chunk preparation
/// for `vm`, so a `luajit` game's files get the **dialect check**. A
/// state that never had this called prepares files as `lua55`.
pub fn set_chunk_dialect(lua: &Lua, vm: LuaVm) {
    lua.set_app_data(ChunkDialect(vm));
}

/// Chunk names of the files the game has loaded (main script and every
/// `require`d module), kept in the Lua state's app data. The live-reload
/// pre-check compiles only these: a flat-file game shares its folder with
/// other scripts it never loads. Compared as paths, so `/` and `\` match
/// on Windows.
#[derive(Default)]
struct LoadedFiles(std::collections::HashSet<std::path::PathBuf>);

/// Records that the game loads the file behind `chunk_name`, before it is
/// prepared, so a file that fails to load is still re-checked once saved.
fn note_loaded(lua: &Lua, chunk_name: &str) {
    if lua.app_data_ref::<LoadedFiles>().is_none() {
        lua.set_app_data(LoadedFiles::default());
    }
    if let Some(mut loaded) = lua.app_data_mut::<LoadedFiles>() {
        loaded.0.insert(chunk_name.into());
    }
}

fn is_loaded(lua: &Lua, chunk_name: &str) -> bool {
    lua.app_data_ref::<LoadedFiles>()
        .is_some_and(|loaded| loaded.0.contains(std::path::Path::new(chunk_name)))
}

/// Prepares `bytes`, the file behind chunk `chunk_name`, for loading
/// into `lua` (see [`preprocess`]). A dialect-check failure becomes a
/// syntax error that reads like Lua's own: `path:line: message`.
fn prepare_chunk(lua: &Lua, bytes: &[u8], chunk_name: &str) -> LuaResult<Vec<u8>> {
    let vm = lua
        .app_data_ref::<ChunkDialect>()
        .map_or(LuaVm::Lua55, |d| d.0);
    preprocess(bytes, vm).map_err(|e| LuaError::SyntaxError {
        message: format!("{chunk_name}:{}: {}", e.line, e.message),
        incomplete_input: false,
    })
}

/// Per-sfx voice pool size. Overflow steals round-robin.
const SFX_VOICES_PER_SOUND: usize = 8;

/// Executes the VFS's script on the given Lua VM. Redefines the
/// `_init` / `_update` / `_draw` globals each call; used for both initial
/// load and live reload.
pub fn load_script(lua: &Lua, vfs: &dyn VirtualFs) -> LuaResult<()> {
    let bytes = vfs
        .read_script()
        .ok_or_else(|| LuaError::RuntimeError("script not found".to_string()))?;
    let name = vfs.script_name();
    note_loaded(lua, &name);
    let prepared = prepare_chunk(lua, &bytes, &name)?;
    lua.load(&prepared).set_name(file_chunk_name(&name)).exec()
}

/// Compiles, without running, every `.lua` file the game has loaded that
/// changed since `since` (see `VirtualFs::lua_files_changed_since`); a
/// file it hasn't loaded yet is checked when it is `require`d. Uses the same
/// preprocessing `require` and `load_script` apply, so an error names the
/// same chunk and line. Returns the first compile error.
pub fn compile_changed_lua(
    lua: &Lua,
    vfs: &dyn VirtualFs,
    since: Option<SystemTime>,
) -> LuaResult<()> {
    for source in vfs.lua_files_changed_since(since) {
        if !is_loaded(lua, &source.chunk_name) {
            continue;
        }
        let prepared = prepare_chunk(lua, &source.bytes, &source.chunk_name)?;
        lua.load(prepared.as_slice())
            .set_name(file_chunk_name(&source.chunk_name))
            .into_function()?;
    }
    Ok(())
}

/// The `package` field holding `require`'s searchers: `searchers` since
/// Lua 5.2, `loaders` on LuaJIT (Lua 5.1).
const SEARCHERS: &str = if cfg!(luajit) { "loaders" } else { "searchers" };

/// Replaces `package.searchers` with `[preload, vfs]`. Stock Lua ships
/// four searchers — preload, the Lua loader (uses `package.path`), the C
/// loader, and an all-in-one — and we want only the first. Keeping the
/// preload searcher lets users inject test doubles via `package.preload`,
/// which is a Lua idiom worth preserving for free. Dropping the path-
/// based searchers means a running game can't read arbitrary `.lua` files
/// off cwd, which would silently work in `nekomata dev` but fail in a fused
/// exe — better to fail the same way in both modes.
///
/// Called once at session init. Survives across live reloads (the Lua VM
/// is preserved; only the script is re-exec'd).
pub fn install_require(lua: &Lua, vfs: Rc<dyn VirtualFs>) -> LuaResult<()> {
    let package: LuaTable = lua.globals().get("package")?;
    let stock_searchers: LuaTable = package.get(SEARCHERS)?;
    // searchers[1] is the preload searcher in every Lua 5.2+ build, and
    // loaders[1] in LuaJIT.
    let preload_searcher: LuaValue = stock_searchers.get(1)?;

    let vfs_for_searcher = vfs.clone();
    let searcher =
        lua.create_function(move |lua, name: LuaString| -> LuaResult<LuaMultiValue> {
            // `LuaString` not `String`: a non-UTF-8 module name (rare but
            // possible) must not error at the FFI boundary, since that path
            // crashes on Windows MSVC (see the loader-via-thunk note below).
            let name = name.to_string_lossy();
            match vfs_for_searcher.read_module(&name) {
                Some((bytes, chunk_name)) => {
                    // Preprocess and compile here, in the searcher, rather than
                    // wrapping the load in a Rust loader callback. The loader
                    // returned to `require` is then a precompiled Lua function
                    // (or a tiny Lua thunk that calls `error(...)` if compile
                    // failed), never a Rust closure.
                    //
                    // Why: Lua reports errors via `lua_error`, which longjmps to
                    // the nearest `lua_pcall`. When the loader is a Rust callback
                    // and it returns `Err`, mlua re-raises via `lua_error`, and
                    // the longjmp has to unwind across Rust frames. On Windows
                    // MSVC that trips the GS stack-cookie check and aborts the
                    // process with STATUS_STACK_BUFFER_OVERRUN. Keeping the loader
                    // Lua-only confines the longjmp to Lua/C frames back to the
                    // require pcall which is fine on every platform.
                    note_loaded(lua, &chunk_name);
                    let compiled = prepare_chunk(lua, &bytes, &chunk_name).and_then(|prepared| {
                        lua.load(prepared.as_slice())
                            .set_name(file_chunk_name(&chunk_name))
                            .into_function()
                    });
                    let loader: LuaFunction = match compiled {
                        Ok(f) => f,
                        Err(e) => {
                            // Build a Lua closure that throws when called. error()
                            // is a Lua builtin, so its longjmp originates inside
                            // Lua's C, which means no Rust frames to unwind through.
                            let msg = format!("error loading module '{name}':\n  {e}");
                            let msg_str = lua.create_string(&msg)?;
                            lua.load("local msg = ...; return function() error(msg, 0) end")
                                .set_name("=nekomata require error thunk")
                                .call::<LuaFunction>(msg_str)?
                        }
                    };
                    let loader = keep_identity(lua, &name, loader)?;
                    // No loader data: Lua 5.4's `require` returns it as a
                    // second result, which a list ending in a `require`
                    // (`words = { require("words.a") }`) would keep.
                    Ok(LuaMultiValue::from_vec(vec![LuaValue::Function(loader)]))
                }
                None => {
                    let msg = format!("\n\tno module '{name}' in nekomata vfs");
                    Ok(LuaMultiValue::from_vec(vec![LuaValue::String(
                        lua.create_string(&msg)?,
                    )]))
                }
            }
        })?;
    let new_searchers = lua.create_table()?;
    new_searchers.raw_push(preload_searcher)?;
    new_searchers.raw_push(searcher)?;
    package.set(SEARCHERS, new_searchers)?;

    Ok(())
}

/// Named registry slot holding, per **module** name, the table that
/// module returned the last time it loaded. `clear_user_modules` fills
/// it; the `require` searcher reads it. A **reset** builds a new Lua
/// state, so the slot starts empty again.
const PREVIOUS_MODULES: &str = "nekomata.previous_modules";

/// Named registry slot holding, per **module** name, a weak-keyed set of
/// the module's retired incarnations: every table a reload of it built
/// and then merged away. Code inside a module refers to the table it
/// just built (`Enemy.__index = Enemy`, `setmetatable({}, Enemy)` in
/// `Enemy.new`), so objects spawned after a reload have that incarnation
/// as their metatable. Each reload merges into all of them, so those
/// objects see later edits too. Weak keys let an incarnation nothing
/// uses any more be collected.
const MODULE_INCARNATIONS: &str = "nekomata.module_incarnations";

/// Merges a reloaded module's new table into `old` and into every
/// retired incarnation, so code holding any of them (objects whose
/// metatable is the module, `local Foo` upvalues in other files) sees
/// the edit, then records the new table as an incarnation. Shallow on
/// purpose: nested tables are replaced. Removing keys is done before
/// copying, because assigning a new key during a `next` traversal is
/// undefined in Lua. Pure Lua: see the loader-via-thunk note in
/// `install_require`.
const KEEP_IDENTITY_WRAPPER: &str = r#"
local loader, old, incarnations = ...
local function merge(into, new)
  for k in next, into do
    if rawget(new, k) == nil then rawset(into, k, nil) end
  end
  for k, v in next, new do
    rawset(into, k, v)
  end
  setmetatable(into, getmetatable(new))
end
return function(...)
  local new = loader(...)
  if type(new) ~= "table" or rawequal(new, old) then
    return new
  end
  merge(old, new)
  for t in next, incarnations do
    merge(t, new)
  end
  incarnations[new] = true
  return old
end
"#;

/// Wraps a module's `loader` so it returns the module's previous table,
/// updated in place, when the module returned a table before (see
/// `KEEP_IDENTITY_WRAPPER`). A module seen for the first time, or one
/// that returned a non-table, gets `loader` back unchanged.
fn keep_identity(lua: &Lua, name: &str, loader: LuaFunction) -> LuaResult<LuaFunction> {
    let previous: Option<LuaTable> = lua.named_registry_value(PREVIOUS_MODULES)?;
    let Some(LuaValue::Table(old)) = previous.map(|p| p.raw_get(name)).transpose()? else {
        return Ok(loader);
    };
    let incarnations = registry_table(lua, MODULE_INCARNATIONS)?;
    let set = match incarnations.raw_get::<Option<LuaTable>>(name)? {
        Some(set) => set,
        None => {
            let set = lua.create_table()?;
            let weak_keys = lua.create_table()?;
            weak_keys.raw_set("__mode", "k")?;
            set.set_metatable(Some(weak_keys))?;
            incarnations.raw_set(name, &set)?;
            set
        }
    };
    lua.load(KEEP_IDENTITY_WRAPPER)
        .set_name("=nekomata module reload")
        .call((loader, old, set))
}

/// The table in the named registry slot `key`, created empty if the
/// slot is unset.
fn registry_table(lua: &Lua, key: &str) -> LuaResult<LuaTable> {
    if let Some(t) = lua.named_registry_value::<Option<LuaTable>>(key)? {
        return Ok(t);
    }
    let t = lua.create_table()?;
    lua.set_named_registry_value(key, &t)?;
    Ok(t)
}

/// Drops every `package.loaded` entry that resolves through the VFS. Built-
/// in libraries (`string`, `math`, `table`, etc.) are left alone because
/// the VFS doesn't claim them. Called on script reload so a saved edit to
/// any `require`d module is picked up the next time `main.lua` runs.
///
/// Each dropped table is remembered (`PREVIOUS_MODULES`) so the next
/// `require` of that module merges into it and keeps its identity.
/// `package.preload` modules never come through the VFS searcher, so
/// they are neither dropped nor merged.
///
/// Uses `module_mtime` rather than `read_module` for the membership test
/// — a stat per loaded module beats a full file read per loaded module
/// when reload fires (which is potentially every saved keystroke).
pub fn clear_user_modules(lua: &Lua, vfs: &dyn VirtualFs) -> LuaResult<()> {
    let package: LuaTable = lua.globals().get("package")?;
    let loaded: LuaTable = package.get("loaded")?;
    let previous = registry_table(lua, PREVIOUS_MODULES)?;
    let incarnations = registry_table(lua, MODULE_INCARNATIONS)?;
    let mut to_remove: Vec<(String, LuaValue)> = Vec::new();
    for pair in loaded.pairs::<String, LuaValue>() {
        let (key, value) = pair?;
        if vfs.module_mtime(&key).is_some() {
            to_remove.push((key, value));
        }
    }
    for (key, value) in to_remove {
        // A non-table result forgets the old table and its incarnations:
        // a module that went from a table to a function and back starts
        // a new identity.
        let keep = matches!(value, LuaValue::Table(_)).then_some(value);
        if keep.is_none() {
            incarnations.raw_set(key.as_str(), LuaValue::Nil)?;
        }
        previous.raw_set(key.as_str(), keep)?;
        loaded.set(key, LuaValue::Nil)?;
    }
    Ok(())
}

/// Conservative cross-platform ceiling for either sprite-sheet
/// dimension. Desktop GPUs usually allow `GL_MAX_TEXTURE_SIZE` = 16384,
/// but WebGL and older/mobile GPUs commonly cap at 8192 (or less). A
/// sheet past the GPU limit uploads clamped, so any sprite sourced
/// beyond it samples black with no error.
///
/// This is a static guess. Replace it with the real
/// `GL_MAX_TEXTURE_SIZE` once sola-raylib exposes a getter, then warn
/// against the actual per-GPU limit.
const MAX_SAFE_SPRITE_DIM: i32 = 8192;

/// Warning for a sprite sheet too large for some GPUs to upload whole,
/// or None when both sides are within [`MAX_SAFE_SPRITE_DIM`].
fn sprite_sheet_size_warning(width: i32, height: i32) -> Option<String> {
    (width > MAX_SAFE_SPRITE_DIM || height > MAX_SAFE_SPRITE_DIM).then(|| {
        format!(
            "sprites.png is {width}x{height}; dimensions over {MAX_SAFE_SPRITE_DIM}px can exceed the GPU \
             texture limit and render as black past that point (worse on web). \
             Reshape a very wide/tall sheet into a grid of rows."
        )
    })
}

/// The **sprite sheet** as images: the sheet composed from the **source
/// image** (`sprites.png`) with the **palette edits** and the **cell
/// edits** (`sprites/edits.lua`, ADR 0033, ADR 0035), and on desktop (for
/// the sheet editor) the source image as decoded.
pub(crate) struct SheetImages {
    pub composed: Image,
    #[cfg(desktop)]
    pub source: Image,
}

impl SheetImages {
    /// Reads and composes the project's sheet, cut into `sprite_size`
    /// cells, with a warning for each problem the sheet or its cell edits
    /// have (not the palette's own, which the active palette's load
    /// logs); the caller logs them, or not. `None` when there's no
    /// `sprites.png` or it doesn't decode.
    pub fn read(vfs: &dyn VirtualFs, sprite_size: i32) -> Option<(Self, Vec<String>)> {
        let SheetFiles { source, cell_edits } = SheetFiles::read(vfs)?;
        let mut warnings: Vec<String> = sprite_sheet_size_warning(source.width, source.height)
            .into_iter()
            .collect();
        let mut composed = source.clone();
        let cells = cell_edits
            .as_deref()
            .map(|text| crate::art::CellEditsText { text, sprite_size });
        warnings.extend(compose_image(
            &read_palettes(vfs),
            "sprites.png",
            &mut composed,
            cells,
        ));
        let sheet = Self {
            composed,
            #[cfg(desktop)]
            source,
        };
        Some((sheet, warnings))
    }
}

/// The sprite sheet's own files: the **source image** (`sprites.png`)
/// decoded to RGBA, and the cell edits file's text (`None` with no
/// file).
pub(crate) struct SheetFiles {
    pub source: Image,
    pub cell_edits: Option<String>,
}

impl SheetFiles {
    /// Reads both; `None` when there's no `sprites.png` or it doesn't
    /// decode (logged).
    pub fn read(vfs: &dyn VirtualFs) -> Option<Self> {
        let bytes = vfs.read_sprites()?;
        let mut source = Image::load_image_from_mem(".png", &bytes)
            .map_err(|e| crate::msg::err!("failed to decode sprites.png: {e}"))
            .ok()?;
        source.set_format(PixelFormat::PIXELFORMAT_UNCOMPRESSED_R8G8B8A8);
        let cell_edits = vfs
            .read_file(crate::cell_edits::FILE)
            .map(|b| String::from_utf8_lossy(&b).into_owned());
        Some(Self { source, cell_edits })
    }
}

/// The project's **source palette**: `palette.png`, or Pico-8's without
/// one (or when it doesn't decode), kept to its first
/// [`MAX_SLOTS`](crate::palette_edits::MAX_SLOTS) colors; with a warning
/// when the file doesn't decode or holds more.
pub(crate) fn read_source_palette(
    vfs: &dyn VirtualFs,
) -> (crate::palette::Palette, Option<String>) {
    use crate::palette::Palette;
    use crate::palette_edits::MAX_SLOTS;
    match vfs
        .read_palette()
        .map(|bytes| Palette::from_image_bytes(&bytes))
    {
        None => (Palette::pico8(), None),
        Some(Ok(palette)) if palette.len() > MAX_SLOTS => {
            let warning = format!(
                "palette.png has {} colors; a palette holds at most {MAX_SLOTS} slots, so the \
                 colors past slot {MAX_SLOTS} are in none and their pixels are off-palette",
                palette.len()
            );
            let colors = palette.colors()[..MAX_SLOTS].to_vec();
            (Palette::from_colors(colors), Some(warning))
        }
        Some(Ok(palette)) => (palette, None),
        Some(Err(e)) => (
            Palette::pico8(),
            Some(format!("palette.png: {e}; using default Pico-8 palette")),
        ),
    }
}

/// The project's palettes, read once for every piece of art a load
/// composes: the **source palette** with the **palette edits**, and the
/// warnings about both files.
pub(crate) fn read_palettes(vfs: &dyn VirtualFs) -> crate::art::Palettes {
    let (source, warning) = read_source_palette(vfs);
    let edits = vfs
        .read_file(crate::palette_edits::FILE)
        .map(|b| String::from_utf8_lossy(&b).into_owned());
    let mut palettes = crate::art::Palettes::new(source, edits.as_deref());
    palettes.warnings.splice(0..0, warning);
    palettes
}

/// Composes the art in `image` (decoded from the file `name`) with the
/// `palettes` and the optional cell edits, in place: only the pixels the
/// compose changes are rewritten, so with neither edits the image is
/// left as decoded. Returns the art's warnings.
pub(crate) fn compose_image(
    palettes: &crate::art::Palettes,
    name: &str,
    image: &mut Image,
    cell_edits: Option<crate::art::CellEditsText<'_>>,
) -> Vec<String> {
    image.set_format(PixelFormat::PIXELFORMAT_UNCOMPRESSED_R8G8B8A8);
    let pixels = image.get_image_data();
    let art = crate::art::compose(
        crate::art::Source {
            name,
            pixels: &pixels,
            width: image.width,
        },
        palettes,
        cell_edits,
    );
    let width = image.width.max(1) as usize;
    for (i, (was, now)) in pixels.iter().zip(&art.pixels).enumerate() {
        if was != now {
            image.draw_pixel((i % width) as i32, (i / width) as i32, *now);
        }
    }
    art.warnings
}

/// The project's **palette**: the source palette with the palette edits
/// applied.
#[cfg(desktop)]
pub(crate) fn project_palette(vfs: &dyn VirtualFs) -> crate::palette::Palette {
    read_palettes(vfs).into_palette()
}

/// What a change to either palette file moves: `palette.png`'s and the
/// palette edits file's mtimes.
pub(crate) fn palette_stamp(vfs: &dyn VirtualFs) -> PaletteStamp {
    PaletteStamp {
        source: vfs.palette_mtime(),
        palette_edits: vfs.file_mtime(crate::palette_edits::FILE),
    }
}

/// The mtimes [`palette_stamp`] compares. Both `None` on a bundle, and
/// with neither file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PaletteStamp {
    source: Option<SystemTime>,
    palette_edits: Option<SystemTime>,
}

impl PaletteStamp {
    /// Whether the project has a `palette.png` or palette edits.
    pub(crate) fn custom(&self) -> bool {
        self.source.is_some() || self.palette_edits.is_some()
    }
}

/// What a change to any of the sheet's files moves: `sprites.png`'s,
/// the cell edits file's and both palette files' mtimes. `None` when
/// there's no `sprites.png`.
pub(crate) fn sheet_stamp(vfs: &dyn VirtualFs) -> Option<SheetStamp> {
    Some(SheetStamp {
        sprites: vfs.sprites_mtime()?,
        cell_edits: vfs.file_mtime(crate::cell_edits::FILE),
        palette: palette_stamp(vfs),
    })
}

/// The mtimes [`sheet_stamp`] compares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SheetStamp {
    sprites: SystemTime,
    cell_edits: Option<SystemTime>,
    palette: PaletteStamp,
}

/// Uploads a sheet `image` as a GPU texture.
pub(crate) fn sheet_texture(
    rl: &mut RaylibHandle,
    thread: &RaylibThread,
    image: &Image,
) -> Option<Texture2D> {
    let texture = rl
        .load_texture_from_image(thread, image)
        .map_err(|e| crate::msg::err!("failed to upload sprite texture: {e}"))
        .ok()?;
    // Pin POINT so the pixel-art intent doesn't ride on a default.
    texture.set_texture_filter(thread, TextureFilter::TEXTURE_FILTER_POINT);
    Some(texture)
}

/// Owns the composed sprite sheet's texture, its CPU-side mirror used by
/// `gfx.get_spr_px`, and the [`SheetStamp`] it was read at.
/// `reload_if_changed` re-reads it from the vfs when `sprites.png`, the
/// cell edits file or a palette file changed (and always no-ops on a
/// bundle-backed vfs, whose mtimes are None).
pub struct SpriteSheet {
    pub texture: Option<Texture2D>,
    pub pixels: Option<crate::pixels::Pixels>,
    stamp: Option<SheetStamp>,
}

impl SpriteSheet {
    pub fn load(
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        vfs: &dyn VirtualFs,
        sprite_size: i32,
    ) -> Self {
        let (texture, pixels) = Self::read(rl, thread, vfs, sprite_size);
        Self {
            texture,
            pixels,
            stamp: sheet_stamp(vfs),
        }
    }

    fn read(
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        vfs: &dyn VirtualFs,
        sprite_size: i32,
    ) -> (Option<Texture2D>, Option<crate::pixels::Pixels>) {
        let Some((sheet, warnings)) = SheetImages::read(vfs, sprite_size) else {
            return (None, None);
        };
        for warning in warnings {
            crate::msg::warn!("{warning}");
        }
        // The CPU mirror for `gfx.get_spr_px` comes from the same image
        // as the texture, so the two always match.
        let pixels = crate::pixels::Pixels::from_image(&sheet.composed);
        match sheet_texture(rl, thread, &sheet.composed) {
            Some(texture) => (Some(texture), Some(pixels)),
            None => (None, None),
        }
    }

    /// Returns true if the sheet was reloaded this call.
    pub fn reload_if_changed(
        &mut self,
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        vfs: &dyn VirtualFs,
        sprite_size: i32,
    ) -> bool {
        let stamp = sheet_stamp(vfs);
        if stamp == self.stamp {
            return false;
        }
        self.stamp = stamp;
        (self.texture, self.pixels) = Self::read(rl, thread, vfs, sprite_size);
        true
    }

    pub fn texture(&self) -> Option<&Texture2D> {
        self.texture.as_ref()
    }

    pub fn pixels(&self) -> Option<&crate::pixels::Pixels> {
        self.pixels.as_ref()
    }
}

/// Decodes `bytes` into a `Wave` and builds a voice pool from it: one
/// loaded sound plus `want - 1` sound aliases. `label` names the sound in
/// error messages.
fn load_pool<'a>(
    audio: &'a RaylibAudio,
    label: &str,
    bytes: &[u8],
    want: usize,
) -> Option<VoicePool<'a>> {
    let wave = audio
        .new_wave_from_memory(".wav", bytes)
        .map_err(|e| crate::msg::err!("failed to decode {label}: {e}"))
        .ok()?;
    let base = audio
        .new_sound_from_wave(&wave)
        .map_err(|e| crate::msg::err!("failed to create {label}: {e}"))
        .ok()?;
    Some(VoicePool::new(label, base, want))
}

/// One playable slot. The pool's first voice owns the decoded samples; the
/// rest are raylib sound aliases, which share those samples and only carry
/// their own playback state.
trait Voice {
    fn is_playing(&self) -> bool;
    fn play(&self);
    fn stop(&self);
    fn set_volume(&self, v: f32);
    fn set_pitch(&self, p: f32);
    fn set_pan(&self, p: f32);
}

macro_rules! impl_voice {
    ($t:ty) => {
        impl Voice for $t {
            fn is_playing(&self) -> bool {
                <$t>::is_playing(self)
            }
            fn play(&self) {
                <$t>::play(self)
            }
            fn stop(&self) {
                <$t>::stop(self)
            }
            fn set_volume(&self, v: f32) {
                <$t>::set_volume(self, v)
            }
            fn set_pitch(&self, p: f32) {
                <$t>::set_pitch(self, p)
            }
            fn set_pan(&self, p: f32) {
                <$t>::set_pan(self, p)
            }
        }
    };
}

impl_voice!(Sound<'_>);
impl_voice!(SoundAlias<'_, '_>);

/// Picks the voice for a new play: the first idle one, or, when every
/// voice is busy, the next one in round-robin order (voice stealing).
fn pick_voice<'v, I>(voices: I, next_steal: &Cell<usize>) -> Option<&'v dyn Voice>
where
    I: Iterator<Item = &'v dyn Voice> + Clone,
{
    if let Some(idle) = voices.clone().find(|v| !v.is_playing()) {
        return Some(idle);
    }
    let len = voices.clone().count();
    if len == 0 {
        return None;
    }
    let idx = next_steal.get() % len;
    next_steal.set(idx + 1);
    voices.into_iter().nth(idx)
}

/// Stops every voice in a pool.
fn stop_voices<'v>(voices: impl Iterator<Item = &'v dyn Voice>) {
    for voice in voices {
        voice.stop();
    }
}

/// True if any voice in a pool is playing.
fn any_voice_playing<'v>(mut voices: impl Iterator<Item = &'v dyn Voice>) -> bool {
    voices.any(|v| v.is_playing())
}

pub struct VoicePool<'a> {
    /// Declared before `base` so the aliases drop first: they point into
    /// `base`'s sample buffer.
    aliases: Vec<SoundAlias<'a, 'a>>,
    base: Box<Sound<'a>>,
    next_steal: Cell<usize>,
}

impl<'a> VoicePool<'a> {
    fn new(label: &str, base: Sound<'a>, want: usize) -> Self {
        let base = Box::new(base);
        let mut aliases = Vec::with_capacity(want.saturating_sub(1));
        for i in 1..want {
            match base.alias() {
                Ok(a) => {
                    // SAFETY: `base` is boxed, so its sample buffer has a
                    // stable address for as long as the pool lives, and the
                    // field order above guarantees the aliases drop first.
                    aliases.push(unsafe {
                        std::mem::transmute::<SoundAlias<'_, 'a>, SoundAlias<'a, 'a>>(a)
                    });
                }
                Err(e) => {
                    crate::msg::err!("{label}: only allocated {i}/{want} voices: {e}");
                    break;
                }
            }
        }
        Self {
            aliases,
            base,
            next_steal: Cell::new(0),
        }
    }

    fn voices(&self) -> impl Iterator<Item = &dyn Voice> + Clone {
        std::iter::once(&*self.base as &dyn Voice)
            .chain(self.aliases.iter().map(|a| a as &dyn Voice))
    }

    fn play(&self, volume: f32, pitch: f32, pan: f32) {
        let Some(voice) = pick_voice(self.voices(), &self.next_steal) else {
            return;
        };
        voice.set_volume(volume);
        voice.set_pitch(pitch);
        voice.set_pan(pan);
        voice.play();
    }

    fn set_volume(&self, v: f32) {
        for voice in self.voices() {
            voice.set_volume(v);
        }
    }

    fn stop(&self) {
        stop_voices(self.voices());
    }

    fn is_playing(&self) -> bool {
        any_voice_playing(self.voices())
    }
}

/// Owns the loaded sounds + a manifest of their mtimes. `reload_if_changed`
/// rebuilds the whole library whenever the vfs's sfx manifest differs
/// from the one we loaded with. The lifetime is tied to `RaylibAudio`.
pub struct SfxLibrary<'a> {
    pools: HashMap<String, VoicePool<'a>>,
    manifest: HashMap<String, SystemTime>,
    /// Per-library output volume in `0.0..=1.0`. Applied to every loaded
    /// sound and re-applied across live reloads so user-selected levels
    /// survive sfx file edits.
    volume: f32,
}

impl<'a> SfxLibrary<'a> {
    pub fn empty() -> Self {
        Self {
            pools: HashMap::new(),
            manifest: HashMap::new(),
            volume: 1.0,
        }
    }

    pub fn load(audio: &'a RaylibAudio, vfs: &dyn VirtualFs) -> Self {
        let mut pools = HashMap::new();
        for stem in vfs.sfx_stems() {
            if let Some(bytes) = vfs.read_sfx(&stem)
                && let Some(pool) = load_pool(
                    audio,
                    &format!("sfx '{stem}'"),
                    &bytes,
                    SFX_VOICES_PER_SOUND,
                )
            {
                pools.insert(stem, pool);
            }
        }
        Self {
            pools,
            manifest: vfs.sfx_manifest(),
            volume: 1.0,
        }
    }

    /// Returns true if the library was reloaded this call. Preserves the
    /// caller-set volume so the user's pause-menu choice survives a
    /// live reload of a changed sfx file.
    pub fn reload_if_changed(&mut self, audio: &'a RaylibAudio, vfs: &dyn VirtualFs) -> bool {
        let new_manifest = vfs.sfx_manifest();
        if new_manifest == self.manifest {
            return false;
        }
        let prior = self.volume;
        *self = Self::load(audio, vfs);
        self.set_volume(prior);
        true
    }

    pub fn play(&self, name: &str) {
        if let Some(pool) = self.pools.get(name) {
            pool.play(self.volume, 1.0, 0.0);
        }
    }

    /// Fire-and-forget play with per-call volume / pitch / pan. Volume
    /// multiplies the library-level volume (pause-menu setting); pitch
    /// is a raw multiplier (`1.0` = identity); pan is `-1..1` with
    /// `-1` left, `0` center, `1` right this is same range raylib uses.
    pub fn play_with(&self, name: &str, volume: f32, pitch: f32, pan: f32) {
        let v = volume.clamp(0.0, 1.0) * self.volume;
        let (pitch, pan) = (pitch.max(0.01), pan.clamp(-1.0, 1.0));
        if let Some(pool) = self.pools.get(name) {
            pool.play(v, pitch, pan);
        }
    }

    /// Stops every voice of `name`. No-op if the sfx isn't loaded or
    /// nothing is currently playing. Only touches the sfx bus; synth and
    /// seq voices live elsewhere.
    pub fn stop(&self, name: &str) {
        if let Some(pool) = self.pools.get(name) {
            pool.stop();
        }
    }

    /// Stops every voice of every loaded sfx.
    pub fn stop_all(&self) {
        for pool in self.pools.values() {
            pool.stop();
        }
    }

    /// True if any voice of `name` is currently playing.
    pub fn is_playing(&self, name: &str) -> bool {
        self.pools.get(name).is_some_and(|pool| pool.is_playing())
    }

    pub fn len(&self) -> usize {
        self.pools.len()
    }

    #[cfg(desktop)]
    pub fn sorted_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.pools.keys().cloned().collect();
        names.sort();
        names
    }

    #[cfg(desktop)]
    pub fn contains(&self, name: &str) -> bool {
        self.pools.contains_key(name)
    }

    /// Sets the output volume for every loaded sfx. Stored on the
    /// library so a fresh `reload_if_changed` can re-apply it.
    pub fn set_volume(&mut self, v: f32) {
        let v = v.clamp(0.0, 1.0);
        self.volume = v;
        for pool in self.pools.values() {
            pool.set_volume(v);
        }
    }
}

/// How often the music feeder thread refills the playing stream. Well
/// under raylib's stream buffer length, like a 60 Hz main loop was.
#[cfg(desktop)]
const MUSIC_FEED_INTERVAL: std::time::Duration = std::time::Duration::from_millis(10);

/// A copy of the playing track's raylib handle, for whoever refills it.
/// `ffi::Music` holds raw pointers, so it isn't `Send` on its own.
struct FedTrack(sola_raylib::ffi::Music);

// SAFETY: a `FedTrack` is only used while holding its `MusicFeed` mutex,
// and `MusicLibrary` clears the slot (under that mutex) before the
// `Music` it copies is stopped by another track or unloaded.
unsafe impl Send for FedTrack {}

/// The track to refill, shared between `MusicLibrary` and the feeder
/// thread. The mutex also serializes every raylib call on a track:
/// raylib's own audio lock doesn't cover `StopMusicStream`, which rewinds
/// the decoder that `UpdateMusicStream` reads.
type MusicFeed = Arc<Mutex<Option<FedTrack>>>;

fn lock_feed(feed: &MusicFeed) -> MutexGuard<'_, Option<FedTrack>> {
    feed.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Refills `feed`'s track, if any. Cheap when nothing is playing or the
/// track is paused (raylib returns early).
fn refill(feed: &MusicFeed) {
    if let Some(track) = lock_feed(feed).as_ref() {
        unsafe { sola_raylib::ffi::UpdateMusicStream(track.0) }
    }
}

/// Starts the thread that refills `feed` every `MUSIC_FEED_INTERVAL`,
/// so music keeps playing when the main loop stalls: a compositor
/// throttles a hidden window's vsync to one frame a second (issue #45),
/// and the stream would run dry between frames. It holds only a weak
/// reference and exits once the library that owns `feed` is dropped.
/// Desktop only. Web has no threads. Android relies on music starving
/// while the app is off screen (`android::background`), so there the
/// main loop refills.
#[cfg(desktop)]
fn spawn_feeder(feed: &MusicFeed) -> Option<std::thread::JoinHandle<()>> {
    let weak = Arc::downgrade(feed);
    let spawned = std::thread::Builder::new()
        .name("nekomata-music".into())
        .spawn(move || {
            while let Some(feed) = weak.upgrade() {
                refill(&feed);
                drop(feed);
                std::thread::sleep(MUSIC_FEED_INTERVAL);
            }
        });
    match spawned {
        Ok(handle) => Some(handle),
        Err(e) => {
            crate::msg::err!("music feeder thread failed to start, refilling per frame: {e}");
            None
        }
    }
}

/// Owns the loaded music streams and tracks which one (if any) is
/// currently playing. raylib's music streams are decoded incrementally
/// and need refilling every few milliseconds. A feeder thread does that
/// off the main loop on desktop (`spawn_feeder`); on web and Android,
/// or if the thread can't start, the session loop calls `update` every
/// frame instead. Lifetime
/// is tied to `RaylibAudio`.
pub struct MusicLibrary<'a> {
    tracks: HashMap<String, Music<'a>>,
    /// The playing track, as the feeder sees it. Every method that calls
    /// into raylib on a track holds this lock.
    feed: MusicFeed,
    /// True when a feeder thread refills `feed`, so `update` has nothing
    /// to do.
    fed_by_thread: bool,
    manifest: HashMap<String, SystemTime>,
    /// Stem of the track that's currently playing, if any. Used by
    /// `update` to know which stream to refill, and by `play` / `loop_`
    /// to know what to stop before starting a new one.
    current: Option<String>,
    /// Per-library output volume in `0.0..=1.0`. Applied to every loaded
    /// track and re-applied across live reloads so user-selected levels
    /// survive music file edits. This is the user-controlled volume
    /// (pause-menu setting).
    volume: f32,
    /// Game-controlled modulators applied on top of the user volume.
    /// Set via `play_with` (resets each call) and `mutate` (modifies
    /// live). Effective raylib values: volume = user * game; pitch and
    /// pan come straight from the game side. Reset to identity when a
    /// plain `play` / `loop_` starts a track.
    game_volume: f32,
    game_pitch: f32,
    game_pan: f32,
}

impl<'a> MusicLibrary<'a> {
    pub fn empty() -> Self {
        Self {
            tracks: HashMap::new(),
            feed: MusicFeed::default(),
            fed_by_thread: false,
            manifest: HashMap::new(),
            current: None,
            volume: 1.0,
            game_volume: 1.0,
            game_pitch: 1.0,
            game_pan: 0.0,
        }
    }

    pub fn load(audio: &'a RaylibAudio, vfs: &dyn VirtualFs) -> Self {
        let mut tracks = HashMap::new();
        for (stem, ext) in vfs.music_entries() {
            let Some(bytes) = vfs.read_music(&stem, &ext) else {
                continue;
            };
            // raylib's `LoadMusicStreamFromMemory` stores a raw pointer
            // to the input buffer (stb_vorbis_open_memory, dr_mp3,
            // dr_flac all do this) and reads from it on every
            // `UpdateMusicStream` call. It does not copy the data
            // up front. Dropping `bytes` here would dangle that
            // pointer, the decoder would return 0 frames forever, and
            // raylib's refill loop would spin holding the audio mutex.
            // Leak to give the bytes program lifetime; the data would
            // have lived this long anyway since music plays for the
            // lifetime of the session.
            let leaked: &'static [u8] = Box::leak(bytes.into_boxed_slice());
            let type_tag = format!(".{ext}");
            match audio.new_music_from_memory(&type_tag, leaked) {
                Ok(music) => {
                    tracks.insert(stem, music);
                }
                Err(e) => crate::msg::err!("failed to load music '{stem}.{ext}': {e}"),
            }
        }
        let feed = MusicFeed::default();
        #[cfg(desktop)]
        let fed_by_thread = !tracks.is_empty() && spawn_feeder(&feed).is_some();
        #[cfg(not(desktop))]
        let fed_by_thread = false;
        Self {
            tracks,
            feed,
            fed_by_thread,
            manifest: vfs.music_manifest(),
            current: None,
            volume: 1.0,
            game_volume: 1.0,
            game_pitch: 1.0,
            game_pan: 0.0,
        }
    }

    /// Returns true if the library was rebuilt this call. Stops any
    /// currently-playing track on rebuild — its `Music` handle is
    /// about to be dropped. Preserves the caller-set volume so the
    /// user's pause-menu choice survives a live reload.
    pub fn reload_if_changed(&mut self, audio: &'a RaylibAudio, vfs: &dyn VirtualFs) -> bool {
        let new_manifest = vfs.music_manifest();
        if new_manifest == self.manifest {
            return false;
        }
        // Drop current first so the underlying Music value unloads
        // cleanly before we replace the library. Dropping the old
        // library clears its feed before its tracks unload.
        self.current = None;
        let prior = self.volume;
        *self = Self::load(audio, vfs);
        self.set_volume(prior);
        true
    }

    /// Plays `name` once. If another track is playing it stops first.
    /// Unknown names silently no-op, matching `sfx.play`. Resets game-
    /// side modulators (`mutate`) to identity so playback starts fresh.
    pub fn play(&mut self, name: &str) {
        self.reset_game_modulators();
        self.start(name, false);
    }

    /// Plays `name` with explicit volume / pitch / pan / loop settings.
    /// volume is `0..1` multiplier on the library (user) volume; pitch
    /// is a raw multiplier (`1.0` = identity); pan is nekomata-space
    /// `-1..1`. These become the game-side modulators applied to the
    /// track and any subsequent `mutate` calls until the next play /
    /// loop / play_with.
    pub fn play_with(&mut self, name: &str, volume: f32, pitch: f32, pan: f32, looping: bool) {
        self.game_volume = volume.clamp(0.0, 1.0);
        self.game_pitch = pitch.max(0.01);
        self.game_pan = pan.clamp(-1.0, 1.0);
        self.start(name, looping);
    }

    /// Modulates the **currently playing** track's volume / pitch / pan
    /// in place. Replaces (does not stack) the prior modulator state.
    /// No-op when nothing is playing — the next play / play_with will
    /// install fresh modulators.
    pub fn mutate(&mut self, volume: f32, pitch: f32, pan: f32) {
        self.game_volume = volume.clamp(0.0, 1.0);
        self.game_pitch = pitch.max(0.01);
        self.game_pan = pan.clamp(-1.0, 1.0);
        let feed = Arc::clone(&self.feed);
        let _fed = lock_feed(&feed);
        self.apply_to_current();
    }

    fn reset_game_modulators(&mut self) {
        self.game_volume = 1.0;
        self.game_pitch = 1.0;
        self.game_pan = 0.0;
    }

    /// Caller holds the feed lock.
    fn apply_to_current(&mut self) {
        let Some(name) = self.current.as_deref() else {
            return;
        };
        let Some(track) = self.tracks.get_mut(name) else {
            return;
        };
        track.set_volume(self.volume * self.game_volume);
        track.set_pitch(self.game_pitch);
        track.set_pan(self.game_pan);
    }

    /// Pauses current track.
    /// No current track and unknown names silently no-op, matching `sfx.play`.
    pub fn pause(&mut self) {
        let _fed = lock_feed(&self.feed);
        let Some(name) = self.current.as_deref() else {
            return;
        };
        let Some(track) = self.tracks.get_mut(name) else {
            return;
        };
        track.pause_stream();
    }
    /// Resumes current track.
    /// No current track and unknown names silently no-op, matching `sfx.play`.
    pub fn resume(&mut self) {
        let _fed = lock_feed(&self.feed);
        let Some(name) = self.current.as_deref() else {
            return;
        };
        let Some(track) = self.tracks.get_mut(name) else {
            return;
        };
        track.resume_stream();
    }

    /// Plays `name` and loops it forever. If another track is playing
    /// it stops first. Resets game-side modulators (`mutate`) to
    /// identity so playback starts fresh.
    pub fn loop_(&mut self, name: &str) {
        self.reset_game_modulators();
        self.start(name, true);
    }

    fn start(&mut self, name: &str, looping: bool) {
        if !self.tracks.contains_key(name) {
            return;
        }
        let feed = Arc::clone(&self.feed);
        let mut fed = lock_feed(&feed);
        // Stop whatever was playing — even if it's the same track
        // the user is asking to (re)start.
        *fed = None;
        if let Some(current) = self.current.take()
            && let Some(track) = self.tracks.get(&current)
        {
            track.stop_stream();
        }
        let Some(track) = self.tracks.get_mut(name) else {
            return;
        };
        // raylib has no `SetMusicLooping` function — the `looping`
        // field on the Music struct is read directly at end-of-stream.
        // sola-raylib's `Music` derefs to `ffi::Music` via `AsMut`.
        track.as_mut().looping = looping;
        track.play_stream();
        // Copied after `looping` is set: raylib reads it from the copy.
        *fed = Some(FedTrack(*track.as_ref()));
        self.current = Some(name.to_string());
        // Apply game modulators to the freshly-started track. For
        // plain play / loop_ these were just reset to identity; for
        // play_with they were set by the caller.
        self.apply_to_current();
    }

    pub fn stop(&mut self) {
        let mut fed = lock_feed(&self.feed);
        *fed = None;
        if let Some(current) = self.current.take()
            && let Some(track) = self.tracks.get(&current)
        {
            track.stop_stream();
        }
    }

    /// Refills the active stream from the main loop, for when no
    /// feeder thread does (web, Android, or the thread failed to
    /// start). raylib needs this every frame there or playback drops
    /// out; a no-op when the thread feeds or nothing's playing.
    pub fn update(&mut self) {
        if !self.fed_by_thread {
            refill(&self.feed);
        }
    }

    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    /// Sorted list of track stems for tools UIs.
    #[cfg(desktop)]
    pub fn track_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.tracks.keys().cloned().collect();
        names.sort();
        names
    }

    /// Stem of the track currently playing, if any.
    #[cfg(desktop)]
    pub fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }

    /// Sets the user-controlled output volume (pause-menu setting).
    /// Stored on the library so a fresh `reload_if_changed` can re-apply
    /// it. Combines with any game-side `mutate` modulator on the
    /// currently playing track: effective volume = user × game.
    pub fn set_volume(&mut self, v: f32) {
        let _fed = lock_feed(&self.feed);
        let v = v.clamp(0.0, 1.0);
        self.volume = v;
        // Apply user volume to all tracks (idle ones get the bare
        // user volume; the current one gets user × game so the
        // ducking modulator is preserved across pause-menu adjustments).
        for (name, track) in self.tracks.iter() {
            let scale = if Some(name.as_str()) == self.current.as_deref() {
                self.game_volume
            } else {
                1.0
            };
            track.set_volume(v * scale);
        }
    }
}

impl Drop for MusicLibrary<'_> {
    /// Clears the feed before `tracks` unload, waiting out any refill
    /// in flight, so the feeder never touches an unloaded stream.
    fn drop(&mut self) {
        *lock_feed(&self.feed) = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vfs::FsBacked;
    use std::fs;
    use tempfile::TempDir;

    /// Stand-in for a raylib sound: records plays and stops so pool logic
    /// can be tested without an audio device.
    #[derive(Default)]
    struct FakeVoice {
        playing: Cell<bool>,
        plays: Cell<u32>,
    }

    impl Voice for FakeVoice {
        fn is_playing(&self) -> bool {
            self.playing.get()
        }
        fn play(&self) {
            self.playing.set(true);
            self.plays.set(self.plays.get() + 1);
        }
        fn stop(&self) {
            self.playing.set(false);
        }
        fn set_volume(&self, _v: f32) {}
        fn set_pitch(&self, _p: f32) {}
        fn set_pan(&self, _p: f32) {}
    }

    fn fakes(n: usize) -> Vec<FakeVoice> {
        (0..n).map(|_| FakeVoice::default()).collect()
    }

    fn as_voices(f: &[FakeVoice]) -> impl Iterator<Item = &dyn Voice> + Clone {
        f.iter().map(|v| v as &dyn Voice)
    }

    /// The feeder holds only a weak reference, so dropping the library
    /// that owns the feed ends the thread instead of leaking one per
    /// music live reload.
    #[cfg(desktop)]
    #[test]
    fn music_feeder_exits_once_its_feed_is_dropped() {
        let feed = MusicFeed::default();
        let handle = spawn_feeder(&feed).expect("feeder thread starts");
        drop(feed);
        handle.join().expect("feeder thread exits cleanly");
    }

    #[test]
    fn overlapping_plays_layer_on_idle_voices_first() {
        let voices = fakes(3);
        let steal = Cell::new(0);
        for _ in 0..3 {
            pick_voice(as_voices(&voices), &steal).unwrap().play();
        }
        assert!(voices.iter().all(|v| v.plays.get() == 1));
    }

    #[test]
    fn full_pool_steals_round_robin() {
        let voices = fakes(2);
        let steal = Cell::new(0);
        for _ in 0..6 {
            pick_voice(as_voices(&voices), &steal).unwrap().play();
        }
        // Two idle picks, then four steals alternating between the voices.
        assert_eq!(voices[0].plays.get(), 3);
        assert_eq!(voices[1].plays.get(), 3);
    }

    #[test]
    fn stop_silences_every_playing_voice() {
        let voices = fakes(3);
        let steal = Cell::new(0);
        for _ in 0..5 {
            pick_voice(as_voices(&voices), &steal).unwrap().play();
        }
        assert!(any_voice_playing(as_voices(&voices)));
        stop_voices(as_voices(&voices));
        assert!(voices.iter().all(|v| !v.is_playing()));
        assert!(!any_voice_playing(as_voices(&voices)));
    }

    #[test]
    fn is_playing_is_true_while_any_one_voice_plays() {
        let voices = fakes(3);
        assert!(!any_voice_playing(as_voices(&voices)));
        voices[2].play();
        assert!(any_voice_playing(as_voices(&voices)));
    }

    #[test]
    fn empty_pool_picks_nothing() {
        let voices = fakes(0);
        assert!(pick_voice(as_voices(&voices), &Cell::new(0)).is_none());
    }

    /// A `w`-pixel-wide PNG of `pixels` (RGBA).
    fn png(w: u32, pixels: &[[u8; 4]]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, w, pixels.len() as u32 / w);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().unwrap();
        writer.write_image_data(pixels.as_flattened()).unwrap();
        writer.finish().unwrap();
        out
    }

    #[test]
    fn a_palette_png_past_256_colors_gives_256_slots_and_one_warning() {
        let colors: Vec<[u8; 4]> = (0..300u32)
            .map(|i| [(i % 256) as u8, (i / 256) as u8, 7, 255])
            .collect();
        let mut bundle = crate::bundle::Bundle::new();
        bundle.insert("palette.png", png(300, &colors));
        let palettes = read_palettes(&crate::vfs::BundleBacked::new(bundle));
        assert_eq!(palettes.palette().len(), crate::palette_edits::MAX_SLOTS);
        assert_eq!(palettes.warnings.len(), 1, "{:?}", palettes.warnings);
        assert!(
            palettes.warnings[0].contains("300 colors"),
            "{:?}",
            palettes.warnings
        );
    }

    #[test]
    fn a_sheet_with_no_palette_edits_warns_of_its_off_palette_pixels_and_draws_them_as_painted() {
        let pixels = [[1, 2, 3, 255], [0, 0, 0, 255]];
        let mut bundle = crate::bundle::Bundle::new();
        bundle.insert("sprites.png", png(2, &pixels));
        let vfs = crate::vfs::BundleBacked::new(bundle);
        let (sheet, warnings) = SheetImages::read(&vfs, 1).expect("the sheet reads");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("1 off-palette pixel"), "{warnings:?}");
        let drawn: Vec<_> = sheet
            .composed
            .get_image_data()
            .iter()
            .map(|c| [c.r, c.g, c.b, c.a])
            .collect();
        assert_eq!(drawn, pixels);
    }

    #[test]
    fn a_bundled_sheet_and_palette_follow_the_palette_edits() {
        // Red (Pico-8 slot 9) recolored and moved to slot 1; black (slot 1)
        // is slot 2. Every other source slot is deleted.
        let mut bundle = crate::bundle::Bundle::new();
        bundle.insert(
            "sprites.png",
            png(
                2,
                &[
                    [255, 0, 77, 255],
                    [0, 0, 0, 255],
                    [255, 0, 77, 255],
                    [0, 0, 0, 0],
                ],
            ),
        );
        bundle.insert(
            crate::palette_edits::FILE,
            br#"return { { from = 9, color = "112233" }, { from = 1 } }"#.to_vec(),
        );
        let vfs = crate::vfs::BundleBacked::new(bundle);
        let (sheet, warnings) = SheetImages::read(&vfs, 2).expect("the sheet reads");
        assert!(warnings.is_empty(), "{warnings:?}");
        let pixels: Vec<_> = sheet
            .composed
            .get_image_data()
            .iter()
            .map(|c| (c.r, c.g, c.b, c.a))
            .collect();
        assert_eq!(
            pixels,
            [
                (0x11, 0x22, 0x33, 255),
                (0, 0, 0, 255),
                (0x11, 0x22, 0x33, 255),
                (0, 0, 0, 0)
            ]
        );
        let palettes = read_palettes(&vfs);
        assert!(palettes.warnings.is_empty(), "{:?}", palettes.warnings);
        let palette = palettes.palette();
        assert_eq!(palette.len(), 2);
        let first = palette.lookup(1);
        assert_eq!((first.r, first.g, first.b), (0x11, 0x22, 0x33));
    }

    #[test]
    fn oversized_sprite_sheet_gets_a_warning() {
        let wide = sprite_sheet_size_warning(16384, 16).expect("too wide");
        assert!(wide.contains("16384x16"), "{wide}");
        assert!(sprite_sheet_size_warning(16, 9000).is_some());
    }

    #[test]
    fn sprite_sheet_within_the_safe_limit_is_silent() {
        assert_eq!(sprite_sheet_size_warning(8192, 8192), None);
        assert_eq!(sprite_sheet_size_warning(256, 256), None);
    }

    #[test]
    fn load_script_executes_and_sets_globals() {
        let lua = Lua::new();
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("t.lua");
        fs::write(&path, "x = 42\nfunction _init() y = 99 end").unwrap();

        let vfs = FsBacked::from_script_path(&path);
        load_script(&lua, &vfs).unwrap();
        let x: i32 = lua.globals().get("x").unwrap();
        assert_eq!(x, 42);
        let init: LuaFunction = lua.globals().get("_init").unwrap();
        init.call::<()>(()).unwrap();
        let y: i32 = lua.globals().get("y").unwrap();
        assert_eq!(y, 99);
    }

    #[test]
    fn load_script_applies_compound_op_preprocessor() {
        // End-to-end check: a script using `+=` parses+runs because the
        // preprocessor rewrites it before `lua.load`.
        let lua = Lua::new();
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("ops.lua");
        fs::write(&path, "x = 0\nx += 1\nx += 2\ny = 10\ny *= 3\n").unwrap();
        let vfs = FsBacked::from_script_path(&path);
        load_script(&lua, &vfs).unwrap();
        assert_eq!(lua.globals().get::<i32>("x").unwrap(), 3);
        assert_eq!(lua.globals().get::<i32>("y").unwrap(), 30);
    }

    #[test]
    fn main_and_required_module_load_with_a_bom_and_a_hash_first_line() {
        let lua = Lua::new();
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        fs::write(
            root.join("main.lua"),
            "\u{feff}#!/usr/bin/env lua\nresult = require('mod').go()\n",
        )
        .unwrap();
        fs::write(
            root.join("mod.lua"),
            "\u{feff}# module\nreturn { go = function() return 7 end }\n",
        )
        .unwrap();
        let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
        install_require(&lua, vfs.clone()).unwrap();
        load_script(&lua, vfs.as_ref()).unwrap();
        assert_eq!(lua.globals().get::<i32>("result").unwrap(), 7);
    }

    #[test]
    fn errors_after_a_hash_first_line_keep_the_file_line_number() {
        let lua = Lua::new();
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("main.lua");
        fs::write(&path, "\u{feff}#!/usr/bin/env lua\nx = 1\nerror('boom')\n").unwrap();
        let vfs = FsBacked::from_script_path(&path);
        let err = load_script(&lua, &vfs).unwrap_err().to_string();
        assert!(err.contains(":3: boom"), "{err}");
    }

    #[test]
    fn errors_in_a_deeply_nested_game_still_name_the_file() {
        // Lua cuts long chunk names to ~60 bytes. A game under a long
        // path (macOS/Windows temp dirs, deep project folders) must still
        // report which file failed, for the main script and for modules.
        let lua = Lua::new();
        let dir = TempDir::new().unwrap();
        let root = dir
            .path()
            .join("a_rather_long_folder_name/another_long_folder_name");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("main.lua"), "x = 1\nerror('boom')\n").unwrap();
        fs::write(root.join("player.lua"), "return { hp = = 5 }").unwrap();
        let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
        install_require(&lua, vfs.clone()).unwrap();

        let err = load_script(&lua, vfs.as_ref()).unwrap_err().to_string();
        assert!(err.contains("main.lua:2: boom"), "{err}");
        let err = lua
            .load("require('player')")
            .exec()
            .unwrap_err()
            .to_string();
        assert!(err.contains("player.lua:1:"), "{err}");
    }

    #[test]
    fn require_loader_applies_compound_op_preprocessor() {
        // Same as above but for `require`d modules: the preprocessor
        // must run before the searcher-side `lua.load` too, otherwise
        // compound ops would only work in main.lua.
        let lua = Lua::new();
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        fs::write(
            root.join("main.lua"),
            "local m = require 'mod'; result = m.go()",
        )
        .unwrap();
        fs::write(
            root.join("mod.lua"),
            "local M = {}\nfunction M.go()\n  local n = 5\n  n += 7\n  return n\nend\nreturn M\n",
        )
        .unwrap();
        let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
        install_require(&lua, vfs.clone()).unwrap();
        load_script(&lua, vfs.as_ref()).unwrap();
        assert_eq!(lua.globals().get::<i32>("result").unwrap(), 12);
    }

    #[test]
    fn require_with_syntax_error_in_module_returns_err_not_panic() {
        // A syntax error in a required file used to crash
        // the dev process on Windows. Root cause was the loader closure: it
        // ran `lua.load(bytes).call(...)` from a Rust callback, so a syntax
        // error returned `Err` which mlua re-raised via `lua_error`. The
        // longjmp had to unwind across Rust frames, which trips MSVC's GS
        // stack-cookie check. Pre-compiling in the searcher and returning a
        // Lua-only loader (or a Lua thunk that calls `error()` for compile
        // failures) keeps the longjmp inside Lua/C frames.
        //
        // This test exercises the API contract on every platform; on Mac/Linux
        // longjmp through Rust frames happened to work, so this test passed
        // pre-fix too. It locks in the behavior so the loader is never put
        // back in Rust-callback form.
        let lua = Lua::new();
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        fs::write(root.join("main.lua"), "require 'broken'").unwrap();
        fs::write(root.join("broken.lua"), "local x = }").unwrap();
        let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
        install_require(&lua, vfs.clone()).unwrap();
        let err = load_script(&lua, vfs.as_ref())
            .expect_err("syntax error in required module must propagate as Err");
        let s = err.to_string();
        assert!(
            s.contains("broken"),
            "expected error to mention the failing module, got: {s}"
        );
    }

    #[test]
    fn load_script_returns_err_on_syntax_error() {
        let lua = Lua::new();
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("broken.lua");
        fs::write(&path, "function _update(dt)").unwrap(); // missing end
        let vfs = FsBacked::from_script_path(&path);
        assert!(load_script(&lua, &vfs).is_err());
    }

    #[test]
    fn load_script_returns_err_on_missing_file() {
        let lua = Lua::new();
        let vfs = FsBacked::from_script_path(std::path::Path::new("/does/not/exist.lua"));
        assert!(load_script(&lua, &vfs).is_err());
    }

    /// Every `.lua` in `examples/` (including `<subdir>/main.lua`) must at
    /// least parse. Catches broken examples before `just example X` does.
    // The examples are `lua55` games and use Lua 5.5 syntax (`//`,
    // bitwise operators) that LuaJIT rejects. `nekomata-jit` only runs
    // games that opt into `luajit` (ADR 0012).
    #[cfg(not(luajit))]
    #[test]
    fn every_example_script_parses() {
        let lua = Lua::new();
        let examples_dir = std::path::Path::new("examples");
        assert!(
            examples_dir.is_dir(),
            "examples/ missing; test must run from repo root"
        );
        for entry in fs::read_dir(examples_dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                let main = path.join("main.lua");
                if main.is_file() {
                    parse_ok(&lua, &main);
                }
            } else if path.extension().and_then(|s| s.to_str()) == Some("lua") {
                parse_ok(&lua, &path);
            }
        }
    }

    // catmark is the benchmark run on both VMs (ADR 0012), so it stays
    // in the syntax LuaJIT and Lua 5.5 share.
    #[test]
    fn catmark_parses_on_this_lua_vm() {
        parse_ok(&Lua::new(), std::path::Path::new("examples/catmark.lua"));
    }

    fn parse_ok(lua: &Lua, path: &std::path::Path) {
        let src = fs::read(path).unwrap_or_else(|e| panic!("read {path:?}: {e}"));
        // Examples may use compound operators; the runtime applies the
        // preprocessor before `lua.load`, so the parse test must too.
        let prepared = preprocess(&src, LuaVm::Lua55).unwrap();
        lua.load(prepared.as_slice())
            .set_name(path.to_str().unwrap())
            .into_function()
            .unwrap_or_else(|e| panic!("parse {path:?}: {e}"));
    }

    #[test]
    fn require_resolves_module_from_vfs() {
        let lua = Lua::new();
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        fs::write(
            root.join("main.lua"),
            "local m = require 'enemies'; result = m.count()",
        )
        .unwrap();
        fs::write(
            root.join("enemies.lua"),
            "local M = {}\nfunction M.count() return 7 end\nreturn M",
        )
        .unwrap();
        let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
        install_require(&lua, vfs.clone()).unwrap();
        load_script(&lua, vfs.as_ref()).unwrap();
        assert_eq!(lua.globals().get::<i32>("result").unwrap(), 7);
    }

    /// A list ending in a `require` holds just the modules, as a speech
    /// part's `words = { require("words.a"), require("words.b") }` needs:
    /// no file name trails the last one.
    #[test]
    fn a_list_of_requires_holds_only_the_modules() {
        let lua = Lua::new();
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        fs::write(
            root.join("main.lua"),
            "result = #{ require 'a', require 'b' }",
        )
        .unwrap();
        fs::write(root.join("a.lua"), "return 'a'").unwrap();
        fs::write(root.join("b.lua"), "return 'b'").unwrap();
        let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
        install_require(&lua, vfs.clone()).unwrap();
        load_script(&lua, vfs.as_ref()).unwrap();
        assert_eq!(lua.globals().get::<i32>("result").unwrap(), 2);
    }

    #[test]
    fn require_caches_module_across_calls() {
        let lua = Lua::new();
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        fs::write(root.join("main.lua"), "").unwrap();
        // Module body bumps a global on each execution; cached require
        // means it should run exactly once even if required twice.
        fs::write(
            root.join("counter.lua"),
            "load_count = (load_count or 0) + 1\nreturn { n = load_count }",
        )
        .unwrap();
        let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
        install_require(&lua, vfs.clone()).unwrap();
        lua.load("local a = require 'counter'; local b = require 'counter'; same = a == b")
            .exec()
            .unwrap();
        assert!(lua.globals().get::<bool>("same").unwrap());
        assert_eq!(lua.globals().get::<i32>("load_count").unwrap(), 1);
    }

    #[test]
    fn clear_user_modules_drops_vfs_entries_only() {
        let lua = Lua::new();
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        fs::write(root.join("main.lua"), "").unwrap();
        fs::write(root.join("data.lua"), "return { v = 1 }").unwrap();
        let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
        install_require(&lua, vfs.clone()).unwrap();
        // Touch both a VFS module and a built-in lib so we can confirm
        // only the VFS one is cleared.
        lua.load("require 'data'; require 'string'").exec().unwrap();
        clear_user_modules(&lua, vfs.as_ref()).unwrap();
        let loaded: LuaTable = lua
            .globals()
            .get::<LuaTable>("package")
            .unwrap()
            .get("loaded")
            .unwrap();
        assert!(loaded.get::<LuaValue>("data").unwrap().is_nil());
        assert!(!loaded.get::<LuaValue>("string").unwrap().is_nil());
    }

    #[test]
    fn install_require_preserves_package_preload_searcher() {
        // package.preload injection is the standard Lua idiom for stubbing
        // a module from outside its file (tests, mocks, dynamic content).
        // Replacing package.searchers must not blow it away.
        let lua = Lua::new();
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("main.lua"), "").unwrap();
        let vfs: Rc<dyn VirtualFs> =
            Rc::new(FsBacked::from_script_path(&dir.path().join("main.lua")));
        install_require(&lua, vfs).unwrap();
        lua.load(
            r#"
            package.preload["injected"] = function() return { tag = "preload" } end
            local m = require "injected"
            tag = m.tag
        "#,
        )
        .exec()
        .unwrap();
        assert_eq!(lua.globals().get::<String>("tag").unwrap(), "preload");
    }

    #[test]
    fn require_unknown_module_errors_with_helpful_message() {
        let lua = Lua::new();
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("main.lua"), "").unwrap();
        let vfs: Rc<dyn VirtualFs> =
            Rc::new(FsBacked::from_script_path(&dir.path().join("main.lua")));
        install_require(&lua, vfs).unwrap();
        let err = lua
            .load("require 'nope'")
            .exec()
            .expect_err("require of missing module must error");
        assert!(
            err.to_string().contains("nope"),
            "expected module name in error, got: {err}"
        );
    }

    #[test]
    fn sfx_library_default_volume_is_unity() {
        let lib = SfxLibrary::empty();
        assert_eq!(lib.volume, 1.0);
    }

    #[test]
    fn sfx_library_set_volume_clamps_and_stores() {
        let mut lib = SfxLibrary::empty();
        lib.set_volume(0.4);
        assert!((lib.volume - 0.4).abs() < 1e-6);
        lib.set_volume(2.0);
        assert_eq!(lib.volume, 1.0);
        lib.set_volume(-0.5);
        assert_eq!(lib.volume, 0.0);
    }

    #[test]
    fn music_library_default_volume_is_unity() {
        let lib = MusicLibrary::empty();
        assert_eq!(lib.volume, 1.0);
    }

    #[test]
    fn music_library_set_volume_clamps_and_stores() {
        let mut lib = MusicLibrary::empty();
        lib.set_volume(0.6);
        assert!((lib.volume - 0.6).abs() < 1e-6);
        lib.set_volume(2.0);
        assert_eq!(lib.volume, 1.0);
        lib.set_volume(-1.0);
        assert_eq!(lib.volume, 0.0);
    }
}
