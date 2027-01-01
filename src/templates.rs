//! Runtime templates for `nekomata export`: download or read a release
//! archive, extract it, locate the runtime files inside. A local web build
//! can take a release's place in the cache ([`Source::add_web`]).
//!
//! Archives come from `.github/workflows/release.yml`:
//! - linux / macos: tar.gz with `nekomata` at root
//! - windows: zip with `nekomata.exe`
//! - linux / windows LuaJIT (`*-luajit`): the same, with `nekomata-jit`
//!   (`nekomata-jit.exe`) in place of `nekomata` (ADR 0012)
//! - wasm: tar.gz with `nekomata.js`, `nekomata.wasm`, `shell.html`
//!   (a local web build has no `shell.html`, and needs none)
//! - android: tar.gz with `lib/<abi>/libnekomata.so` and
//!   `framework/android.jar` at root (`scripts/build_android.sh`'s layout)
//!
//! `find_file` walks the extraction tree so the layout doesn't have to
//! be flat.

use crate::lua_vm::LuaVm;
use crate::{Error, Result};
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// Names match the suffix in release artifacts (`nekomata-<ver>-<target>.<ext>`).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Linux,
    LinuxAarch64,
    Macos,
    Windows,
    Wasm,
    /// The Android runtime: one `libnekomata.so` per ABI plus the API 34
    /// framework jar. Not in `ALL`: it becomes an APK, not a fused zip
    /// (`export::export_android`).
    Android,
    /// `nekomata-jit` for Linux x86_64: the runtime a `luajit` game fuses
    /// onto (ADR 0012). Not in `ALL`: it's the `luajit` flavor of `Linux`,
    /// chosen by [`Target::for_lua_vm`].
    LinuxLuajit,
    /// `nekomata-jit.exe` for Windows x86_64, the `luajit` flavor of
    /// `Windows`.
    WindowsLuajit,
}

impl Target {
    pub const ALL: [Target; 5] = [
        Target::Linux,
        Target::LinuxAarch64,
        Target::Macos,
        Target::Windows,
        Target::Wasm,
    ];

    /// Short, user-facing name. Used for `--target` values, output zip
    /// basenames, and the cache key. The LuaJIT flavors aren't `--target`
    /// values; their cache ids (`*-x64-luajit`) differ from their release
    /// asset names (`*-x86_64-luajit`, [`Self::platform_str`]).
    pub fn as_str(self) -> &'static str {
        match self {
            Target::Linux => "linux",
            Target::LinuxAarch64 => "linux-aarch64",
            Target::Macos => "macos",
            Target::Windows => "windows",
            // User-facing label is "web" since that's the familiar term
            // for distribution. Release filename and runtime files keep
            // "wasm" (see `platform_str`).
            Target::Wasm => "web",
            Target::Android => "android",
            // Cache ids (and cache directory names) say `x64`; the release
            // assets follow `platform_str`'s `x86_64` like every other
            // asset. Renaming either would orphan caches or break fetches.
            Target::LinuxLuajit => "linux-x64-luajit",
            Target::WindowsLuajit => "windows-x64-luajit",
        }
    }

    /// The template a game that declares `vm` is exported onto for this
    /// target: the `*-luajit` runtime for a `luajit` game on Linux x64 and
    /// Windows x64, this target otherwise. A `luajit` game on any other
    /// target runs on `lua55` there, and a `lua55` game never gets a
    /// LuaJIT template.
    pub fn for_lua_vm(self, vm: LuaVm) -> Target {
        match (self, vm) {
            (Target::Linux, LuaVm::Luajit) => Target::LinuxLuajit,
            (Target::Windows, LuaVm::Luajit) => Target::WindowsLuajit,
            _ => self,
        }
    }

    /// Whether a `luajit` game runs on LuaJIT on this export target, i.e.
    /// it has a `*-luajit` flavor ([`Self::for_lua_vm`]): the one place
    /// that lists the platforms with LuaJIT (ADR 0012). `self` is a
    /// `lua55` target as `--target` names it.
    pub fn has_luajit(self) -> bool {
        self.for_lua_vm(LuaVm::Luajit) != self
    }

    /// Whether this template's runtime is a Windows executable.
    pub fn is_windows(self) -> bool {
        matches!(self, Target::Windows | Target::WindowsLuajit)
    }

    /// Full platform string used in release-artifact filenames and the
    /// auto-fetch URL (`nekomata-<ver>-<platform>.<ext>`). Carries the
    /// architecture so multi-arch builds for the same OS stay distinct.
    ///
    /// Keyed by release `version` because asset names changed over time:
    /// macOS is a universal binary (arm64 + x86_64, no arch suffix) from
    /// v1.3.0; earlier releases only shipped `macos-aarch64`.
    pub fn platform_str(self, version: &str) -> &'static str {
        match self {
            Target::Linux => "linux-x86_64",
            Target::LinuxAarch64 => "linux-aarch64",
            Target::Macos if version_before(version, FIRST_UNIVERSAL_MACOS) => "macos-aarch64",
            Target::Macos => "macos",
            Target::Windows => "windows-x86_64",
            Target::Wasm => "wasm",
            Target::Android => "android",
            Target::LinuxLuajit => "linux-x86_64-luajit",
            Target::WindowsLuajit => "windows-x86_64-luajit",
        }
    }

    pub fn archive_ext(self) -> &'static str {
        if self.is_windows() { "zip" } else { "tar.gz" }
    }

    /// The target matching the currently-running binary, if it's one of
    /// the platforms shipped as a release template. Used to short-circuit
    /// the auto-fetch path: a host-target export fuses against the
    /// running exe and never touches the network.
    pub fn host() -> Option<Target> {
        if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            Some(Target::Linux)
        } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            Some(Target::LinuxAarch64)
        } else if cfg!(target_os = "macos") {
            // Universal macOS binary covers both arm64 and x86_64, so an
            // Intel host resolves to the same template as Apple Silicon.
            Some(Target::Macos)
        } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            Some(Target::Windows)
        } else {
            None
        }
    }
}

/// First release whose macOS asset is the universal `macos` binary.
const FIRST_UNIVERSAL_MACOS: (u64, u64, u64) = (1, 3, 0);

/// True when `version`'s `MAJOR.MINOR.PATCH` core (pre-release suffix
/// ignored) is older than `cutoff`. Unparseable versions count as current,
/// so they resolve to today's asset names.
fn version_before(version: &str, cutoff: (u64, u64, u64)) -> bool {
    let core = version.split(['-', '+']).next().unwrap_or("");
    let mut parts = core.split('.').map(str::parse::<u64>);
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(Ok(a)), Some(Ok(b)), Some(Ok(c)), None) => (a, b, c) < cutoff,
        _ => false,
    }
}

/// GitHub Releases page for the canonical project. Override at runtime
/// with `NEKOMATA_TEMPLATE_BASE` for forks, mirrors, or air-gapped registries.
pub const DEFAULT_TEMPLATE_BASE: &str =
    "https://github.com/nekomata-engine/nekomata/releases/download";

pub fn template_base() -> String {
    std::env::var("NEKOMATA_TEMPLATE_BASE").unwrap_or_else(|_| DEFAULT_TEMPLATE_BASE.to_string())
}

pub fn template_url(base_url: &str, version: &str, target: Target) -> String {
    let base = base_url.trim_end_matches('/');
    format!(
        "{base}/v{version}/nekomata-{version}-{}.{}",
        target.platform_str(version),
        target.archive_ext()
    )
}

/// Per-OS cache root: `<XDG_CACHE_HOME>/nekomata/` on linux,
/// `~/Library/Caches/com.nekomata.nekomata/` on macOS,
/// `%LOCALAPPDATA%\nekomata\nekomata\cache\` on windows.
pub fn cache_dir() -> Result<PathBuf> {
    directories::ProjectDirs::from("com", "nekomata", "nekomata")
        .map(|d| d.cache_dir().to_path_buf())
        .ok_or_else(|| Error::Cli("could not resolve OS cache directory".into()))
}

/// Root of cached template extractions: `<cache_dir()>/templates/`.
pub fn cache_templates_root() -> Result<PathBuf> {
    Ok(cache_dir()?.join("templates"))
}

/// Where a template is kept: `<cache_root>/templates/<version>/<target>/`.
fn template_dir(cache_root: &Path, version: &str, target: Target) -> PathBuf {
    cache_root
        .join("templates")
        .join(version)
        .join(target.as_str())
}

/// One extracted template in the cache: `templates/<version>/<target>/`.
#[derive(Debug)]
pub struct CachedTemplate {
    pub version: String,
    pub target: String,
    pub bytes: u64,
}

/// Every cached template under `root`, sorted by version then target.
/// A missing `root` is an empty cache.
pub fn cached_templates(root: &Path) -> Result<Vec<CachedTemplate>> {
    let mut out = Vec::new();
    if !root.exists() {
        return Ok(out);
    }
    for ver_entry in read_subdirs(root)? {
        for tgt_entry in read_subdirs(&ver_entry.path())? {
            out.push(CachedTemplate {
                version: ver_entry.file_name().to_string_lossy().into_owned(),
                target: tgt_entry.file_name().to_string_lossy().into_owned(),
                bytes: dir_size(&tgt_entry.path())?,
            });
        }
    }
    Ok(out)
}

/// Prints `<version> <target> <bytes>` for every cached template entry.
/// Used by `nekomata templates list`.
pub fn list_cache(root: &Path) -> Result<()> {
    if !root.exists() {
        crate::msg::info!("no templates cached at {}", root.display());
        return Ok(());
    }
    let entries = cached_templates(root)?;
    for t in &entries {
        // Wide enough for the longest target, `windows-x64-luajit`.
        println!("{:<20} {:<18} {:>10} bytes", t.version, t.target, t.bytes);
    }
    let total: u64 = entries.iter().map(|t| t.bytes).sum();
    crate::msg::info!(
        "{} cached, {total} bytes total at {}",
        entries.len(),
        root.display()
    );
    Ok(())
}

/// Wipes every cached template at `root`. Used by `nekomata templates clear`.
pub fn clear_cache(root: &Path) -> Result<()> {
    if !root.exists() {
        crate::msg::info!("nothing to clear at {}", root.display());
        return Ok(());
    }
    std::fs::remove_dir_all(root)
        .map_err(|e| Error::Cli(format!("clearing {}: {e}", root.display())))?;
    crate::msg::info!("cleared {}", root.display());
    Ok(())
}

fn read_subdirs(dir: &Path) -> Result<Vec<std::fs::DirEntry>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir)
        .map_err(|e| Error::Cli(format!("read_dir {}: {e}", dir.display())))?
    {
        let entry = entry.map_err(|e| Error::Cli(format!("read_dir entry: {e}")))?;
        if entry.path().is_dir() {
            out.push(entry);
        }
    }
    out.sort_by_key(|e| e.file_name());
    Ok(out)
}

fn dir_size(dir: &Path) -> Result<u64> {
    let mut total = 0;
    for entry in std::fs::read_dir(dir)
        .map_err(|e| Error::Cli(format!("read_dir {}: {e}", dir.display())))?
    {
        let entry = entry.map_err(|e| Error::Cli(format!("read_dir entry: {e}")))?;
        let path = entry.path();
        if path.is_dir() {
            total += dir_size(&path)?;
        } else {
            total += std::fs::metadata(&path)
                .map(|m| m.len())
                .map_err(|e| Error::Cli(format!("stat {}: {e}", path.display())))?;
        }
    }
    Ok(total)
}

/// Where auto-fetched templates come from and are kept: the cache root
/// (`templates/` is created under it), the release base URL and the
/// engine version to fetch.
#[derive(Debug, Clone)]
pub struct Source {
    pub cache_root: PathBuf,
    pub base_url: String,
    pub version: String,
}

impl Source {
    /// This engine's release: the per-OS cache, `NEKOMATA_TEMPLATE_BASE`
    /// (or GitHub Releases) and the running binary's version.
    pub fn release() -> Result<Self> {
        Ok(Self {
            cache_root: cache_dir()?,
            base_url: template_base(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        })
    }

    /// Keeps the web runtime in the folder `from`, a local web build, as
    /// this version's cached web template in place of any earlier one, so
    /// exports use it with no download. Returns its folder in the cache.
    ///
    /// Only for a `-dev` version: a release's own template is the published
    /// one, which is verified against its checksum.
    pub fn add_web(&self, from: &Path) -> Result<PathBuf> {
        if !self.version.ends_with("-dev") {
            return Err(Error::Cli(format!(
                "nekomata {} is a release, and exports with its published templates. \
                 To export with a local build once, pass --template-path",
                self.version
            )));
        }
        // Only `from`'s own files: a cargo output folder has older builds'
        // in the folders below, which must not fill in for a missing one.
        let required = ["nekomata.js", "nekomata.wasm"];
        if let Some(missing) = required.iter().find(|name| !from.join(name).is_file()) {
            return Err(Error::Cli(format!(
                "{missing} not found in {}",
                from.display()
            )));
        }
        let dir = template_dir(&self.cache_root, &self.version, Target::Wasm);
        let version_dir = dir.parent().expect("a template is in its version's folder");
        let fail =
            |e: io::Error| Error::Cli(format!("adding a template at {}: {e}", dir.display()));
        std::fs::create_dir_all(version_dir).map_err(fail)?;
        // Built beside the cache's templates, then moved into place, so a
        // failed copy leaves the earlier template as it was.
        let scratch = tempfile::tempdir_in(&self.cache_root).map_err(fail)?;
        let fresh = scratch.path().join("fresh");
        std::fs::create_dir(&fresh).map_err(fail)?;
        let shell = Some("shell.html").filter(|name| from.join(name).is_file());
        for name in required.into_iter().chain(shell) {
            std::fs::copy(from.join(name), fresh.join(name)).map_err(fail)?;
        }
        let earlier = scratch.path().join("earlier");
        let had_earlier = dir.exists();
        if had_earlier {
            std::fs::rename(&dir, &earlier).map_err(fail)?;
        }
        if let Err(e) = std::fs::rename(&fresh, &dir) {
            if had_earlier && std::fs::rename(&earlier, &dir).is_err() {
                let kept = scratch.keep().join("earlier");
                return Err(Error::Cli(format!(
                    "{}. The earlier template is now at {}",
                    fail(e),
                    kept.display()
                )));
            }
            return Err(fail(e));
        }
        Ok(dir)
    }

    /// `ensure_cached` for this source.
    pub fn ensure_cached(&self, target: Target, no_cache: bool) -> Result<PathBuf> {
        ensure_cached(
            &self.cache_root,
            &self.base_url,
            &self.version,
            target,
            no_cache,
        )
    }
}

/// Returns a cached, extracted template directory for `(version, target)`,
/// downloading + extracting if needed. `no_cache` forces a re-download.
pub fn ensure_cached(
    cache_root: &Path,
    base_url: &str,
    version: &str,
    target: Target,
    no_cache: bool,
) -> Result<PathBuf> {
    let dir = template_dir(cache_root, version, target);
    if !no_cache && dir.exists() && locate(&dir, target).is_ok() {
        return Ok(dir);
    }
    if dir.exists() {
        std::fs::remove_dir_all(&dir)
            .map_err(|e| Error::Cli(format!("clearing stale cache {}: {e}", dir.display())))?;
    }
    let scratch =
        tempfile::tempdir().map_err(|e| Error::Cli(format!("creating download tmpdir: {e}")))?;
    let archive = scratch.path().join(format!(
        "nekomata-{version}-{}.{}",
        target.platform_str(version),
        target.archive_ext()
    ));
    let url = template_url(base_url, version, target);
    crate::msg::info!("downloading {url}");
    download_with_verify(&url, &archive).map_err(|e| match e {
        Error::Cli(msg) => Error::Cli(format!(
            "{msg}. If this version isn't published, pass --template-path or --template-url."
        )),
        other => other,
    })?;
    extract(&archive, &dir)?;
    Ok(dir)
}

/// The engine's own web shell, for a web template without a `shell.html`.
pub const DEFAULT_WEB_SHELL: &str = include_str!("../web/shell.html");

#[derive(Debug)]
pub enum Runtime {
    /// Native target: one executable to fuse a bundle onto.
    Native { exe: PathBuf },
    /// Web target: separate runtime files written next to the bundle.
    Web {
        js: PathBuf,
        wasm: PathBuf,
        /// `None` when the template has no `shell.html`, as a local web
        /// build doesn't: the export uses [`DEFAULT_WEB_SHELL`].
        html: Option<PathBuf>,
    },
    /// Android target: the template root holds `lib/<abi>/libnekomata.so`
    /// and `framework/android.jar`, which `android_export::Template::locate`
    /// reads in full.
    Android,
}

/// Hard ceiling on a single archive download. Real binaries are a few
/// MB; the cap is just to keep a misconfigured `NEKOMATA_TEMPLATE_BASE` or
/// hostile mirror from streaming gigabytes onto disk.
const MAX_ARCHIVE_BYTES: u64 = 256 * 1024 * 1024;

/// Streams `url` to `dest`. ureq's default `http_status_as_error` means
/// 4xx/5xx surface as `call()` errors with the status in the message.
pub fn download(url: &str, dest: &Path) -> Result<()> {
    let mut response = ureq::get(url)
        .call()
        .map_err(|e| Error::Cli(format!("downloading {url}: {e}")))?;
    let mut out =
        File::create(dest).map_err(|e| Error::Cli(format!("creating {}: {e}", dest.display())))?;
    let mut body = response.body_mut().as_reader().take(MAX_ARCHIVE_BYTES + 1);
    let written = std::io::copy(&mut body, &mut out)
        .map_err(|e| Error::Cli(format!("writing {}: {e}", dest.display())))?;
    if written > MAX_ARCHIVE_BYTES {
        return Err(Error::Cli(format!(
            "response from {url} exceeds {MAX_ARCHIVE_BYTES}-byte cap"
        )));
    }
    Ok(())
}

/// Downloads `archive_url` to `dest` and verifies it against the
/// published `<archive_url>.sha256` sidecar. Used for auto-fetch and
/// `--template-url`. `--template-path` skips verification (the user is
/// supplying the archive directly).
pub fn download_with_verify(archive_url: &str, dest: &Path) -> Result<()> {
    download(archive_url, dest)?;
    let sidecar_url = format!("{archive_url}.sha256");
    let sidecar_text = fetch_text(&sidecar_url).map_err(|e| match e {
        Error::Cli(msg) => Error::Cli(format!("fetching sha256 sidecar: {msg}")),
        other => other,
    })?;
    let expected = parse_sha256_line(&sidecar_text)?;
    verify_sha256(dest, &expected)
}

fn fetch_text(url: &str) -> Result<String> {
    const MAX_TEXT_BYTES: u64 = 64 * 1024;
    let mut response = ureq::get(url)
        .call()
        .map_err(|e| Error::Cli(format!("downloading {url}: {e}")))?;
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX_TEXT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| Error::Cli(format!("reading body of {url}: {e}")))?;
    if bytes.len() as u64 > MAX_TEXT_BYTES {
        return Err(Error::Cli(format!(
            "response from {url} exceeds {MAX_TEXT_BYTES}-byte cap"
        )));
    }
    String::from_utf8(bytes).map_err(|e| Error::Cli(format!("non-utf8 body from {url}: {e}")))
}

/// Parses a `sha256sum`-style sidecar (`<hex>  <filename>`). Tolerates
/// single- or double-space separators and leading whitespace.
pub fn parse_sha256_line(text: &str) -> Result<String> {
    let token = text
        .split_whitespace()
        .next()
        .ok_or_else(|| Error::Cli("empty sha256 sidecar".into()))?;
    if token.len() != 64 || !token.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(Error::Cli(format!("malformed sha256 in sidecar: {token}")));
    }
    Ok(token.to_ascii_lowercase())
}

/// Streams `path` through SHA-256 and compares to `expected_hex`
/// (case-insensitive). Errors loudly on mismatch.
pub fn verify_sha256(path: &Path, expected_hex: &str) -> Result<()> {
    use sha2::{Digest, Sha256};
    let mut f = File::open(path)
        .map_err(|e| Error::Cli(format!("opening {} for verify: {e}", path.display())))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f
            .read(&mut buf)
            .map_err(|e| Error::Cli(format!("reading {} for verify: {e}", path.display())))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let actual: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    if actual != expected_hex.to_ascii_lowercase() {
        return Err(Error::Cli(format!(
            "sha256 mismatch for {}: expected {expected_hex}, got {actual}",
            path.display()
        )));
    }
    Ok(())
}

/// Auto-detects tar.gz vs zip from the file extension.
pub fn extract(archive: &Path, dest: &Path) -> Result<()> {
    std::fs::create_dir_all(dest)
        .map_err(|e| Error::Cli(format!("create extraction dir {}: {e}", dest.display())))?;
    match ArchiveKind::detect(archive)? {
        ArchiveKind::TarGz => extract_tar_gz(archive, dest),
        ArchiveKind::Zip => extract_zip(archive, dest),
    }
}

/// Walks the extracted tree so the archive's layout can be flat or nested.
pub fn locate(dir: &Path, target: Target) -> Result<Runtime> {
    match target {
        Target::Linux | Target::LinuxAarch64 | Target::Macos => Ok(Runtime::Native {
            exe: find_file(dir, "nekomata")?,
        }),
        Target::Windows => Ok(Runtime::Native {
            exe: find_file(dir, "nekomata.exe")?,
        }),
        // Only `nekomata-jit` will do: a `nekomata` binary here would run
        // the game on lua55.
        Target::LinuxLuajit => Ok(Runtime::Native {
            exe: find_file(dir, "nekomata-jit")?,
        }),
        Target::WindowsLuajit => Ok(Runtime::Native {
            exe: find_file(dir, "nekomata-jit.exe")?,
        }),
        Target::Wasm => {
            let js = find_file(dir, "nekomata.js")?;
            let wasm = find_file(dir, "nekomata.wasm")?;
            let html = find_file(dir, "shell.html").ok();
            Ok(Runtime::Web { js, wasm, html })
        }
        Target::Android => locate_android(dir),
    }
}

/// Exact paths, unlike `find_file`: the ABI is the directory name, so a
/// name search can't tell the libraries apart. Only checks the files are
/// there; `android_export::Template::locate` validates their contents.
fn locate_android(dir: &Path) -> Result<Runtime> {
    crate::android_export::Template::find(dir).map(|_| Runtime::Android)
}

enum ArchiveKind {
    TarGz,
    Zip,
}

impl ArchiveKind {
    fn detect(path: &Path) -> Result<Self> {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| Error::Cli(format!("invalid archive path: {}", path.display())))?;
        if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
            Ok(Self::TarGz)
        } else if name.ends_with(".zip") {
            Ok(Self::Zip)
        } else {
            Err(Error::Cli(format!(
                "unsupported archive extension (want .tar.gz, .tgz, or .zip): {}",
                path.display()
            )))
        }
    }
}

fn extract_tar_gz(archive: &Path, dest: &Path) -> Result<()> {
    let f = File::open(archive)
        .map_err(|e| Error::Cli(format!("opening {}: {e}", archive.display())))?;
    let gz = flate2::read::GzDecoder::new(f);
    let mut tar = tar::Archive::new(gz);
    tar.unpack(dest)
        .map_err(|e| Error::Cli(format!("extracting {}: {e}", archive.display())))?;
    Ok(())
}

fn extract_zip(archive: &Path, dest: &Path) -> Result<()> {
    let f = File::open(archive)
        .map_err(|e| Error::Cli(format!("opening {}: {e}", archive.display())))?;
    let mut z = zip::ZipArchive::new(f)
        .map_err(|e| Error::Cli(format!("reading zip {}: {e}", archive.display())))?;
    z.extract(dest)
        .map_err(|e| Error::Cli(format!("extracting {}: {e}", archive.display())))?;
    Ok(())
}

/// Search for a file by exact name: in `dir` itself first, then in its
/// folders. Cargo's output folder has older builds' files in folders beside
/// the newest ones.
fn find_file(dir: &Path, name: &str) -> Result<PathBuf> {
    fn walk(dir: &Path, name: &str) -> io::Result<Option<PathBuf>> {
        let here = dir.join(name);
        if here.is_file() {
            return Ok(Some(here));
        }
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            if entry.file_type()?.is_dir()
                && let Some(found) = walk(&entry.path(), name)?
            {
                return Ok(Some(found));
            }
        }
        Ok(None)
    }
    walk(dir, name)
        .map_err(|e| Error::Cli(format!("scanning {} for {name}: {e}", dir.display())))?
        .ok_or_else(|| {
            Error::Cli(format!(
                "{name} not found in the template at {}",
                dir.display()
            ))
        })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use tempfile::tempdir;

    /// Spins up an HTTP/1.1 server on 127.0.0.1 that handles each
    /// request with the next response in `responses`. Returns the
    /// `http://...` base URL.
    pub(crate) fn canned_server(responses: Vec<(&'static str, Vec<u8>)>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for resp in responses {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let mut buf = [0u8; 4096];
                let _ = stream.read(&mut buf);
                let header = format!(
                    "HTTP/1.1 {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    resp.0,
                    resp.1.len(),
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(&resp.1);
            }
        });
        format!("http://127.0.0.1:{port}/")
    }

    pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// Spins up a one-shot HTTP/1.1 server on 127.0.0.1, accepts a single
    /// connection, returns the canned response, then exits. Returns the
    /// `http://...` URL the caller should hit.
    fn one_shot_server(status_line: &'static str, body: Vec<u8>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut buf = [0u8; 4096];
            // Drain the request preamble; not parsed.
            let _ = stream.read(&mut buf);
            let header = format!(
                "HTTP/1.1 {status_line}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len(),
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(&body);
            let _ = stream.flush();
            // Graceful close: half-close our write side, then read until
            // the client closes. Without this, dropping the stream while
            // the client is still draining the body triggers an abortive
            // close on Windows (WSAECONNRESET / os error 10054) and the
            // download surfaces "connection forcibly closed" mid-stream.
            let _ = stream.shutdown(std::net::Shutdown::Write);
            let _ = stream.read(&mut buf);
        });
        format!("http://127.0.0.1:{port}/")
    }

    /// Build a tar.gz in-memory from `(name, contents)` pairs.
    pub(crate) fn make_tar_gz(files: &[(&str, &[u8])]) -> Vec<u8> {
        let buf = Vec::new();
        let gz = flate2::write::GzEncoder::new(buf, flate2::Compression::fast());
        let mut tar = tar::Builder::new(gz);
        for (name, contents) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(contents.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            tar.append_data(&mut header, name, *contents).unwrap();
        }
        let gz = tar.into_inner().unwrap();
        gz.finish().unwrap()
    }

    fn make_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let cursor = std::io::Cursor::new(&mut buf);
            let mut z = zip::ZipWriter::new(cursor);
            let opts: zip::write::SimpleFileOptions =
                zip::write::SimpleFileOptions::default().unix_permissions(0o755);
            for (name, contents) in files {
                z.start_file(*name, opts).unwrap();
                z.write_all(contents).unwrap();
            }
            z.finish().unwrap();
        }
        buf
    }

    fn write_archive(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }

    #[test]
    fn extracts_linux_tarball_and_locates_nekomata() {
        let archive_dir = tempdir().unwrap();
        let archive = write_archive(
            archive_dir.path(),
            "nekomata-x-linux.tar.gz",
            &make_tar_gz(&[("nekomata", b"#!/bin/sh\nexit 0\n")]),
        );
        let extract_dir = tempdir().unwrap();
        extract(&archive, extract_dir.path()).unwrap();
        let rt = locate(extract_dir.path(), Target::Linux).unwrap();
        match rt {
            Runtime::Native { exe } => {
                assert!(exe.is_file());
                assert_eq!(exe.file_name().unwrap(), "nekomata");
            }
            _ => panic!("expected Native runtime"),
        }
    }

    #[test]
    fn extracts_macos_tarball_with_same_layout_as_linux() {
        let archive_dir = tempdir().unwrap();
        let archive = write_archive(
            archive_dir.path(),
            "nekomata-x-macos.tar.gz",
            &make_tar_gz(&[("nekomata", b"\xCF\xFA\xED\xFEmacho-stub")]),
        );
        let extract_dir = tempdir().unwrap();
        extract(&archive, extract_dir.path()).unwrap();
        let rt = locate(extract_dir.path(), Target::Macos).unwrap();
        match rt {
            Runtime::Native { exe } => assert!(exe.is_file()),
            _ => panic!("expected Native runtime"),
        }
    }

    #[test]
    fn extracts_windows_zip_and_locates_nekomata_exe() {
        let archive_dir = tempdir().unwrap();
        let archive = write_archive(
            archive_dir.path(),
            "nekomata-x-windows.zip",
            &make_zip(&[("nekomata.exe", b"MZpe-stub")]),
        );
        let extract_dir = tempdir().unwrap();
        extract(&archive, extract_dir.path()).unwrap();
        let rt = locate(extract_dir.path(), Target::Windows).unwrap();
        match rt {
            Runtime::Native { exe } => {
                assert!(exe.is_file());
                assert_eq!(exe.file_name().unwrap(), "nekomata.exe");
            }
            _ => panic!("expected Native runtime"),
        }
    }

    #[test]
    fn extracts_wasm_tarball_and_locates_all_three_files() {
        let archive_dir = tempdir().unwrap();
        let archive = write_archive(
            archive_dir.path(),
            "nekomata-x-wasm.tar.gz",
            &make_tar_gz(&[
                ("nekomata.js", b"// js"),
                ("nekomata.wasm", b"\x00asm"),
                ("shell.html", b"<!doctype html>"),
            ]),
        );
        let extract_dir = tempdir().unwrap();
        extract(&archive, extract_dir.path()).unwrap();
        let rt = locate(extract_dir.path(), Target::Wasm).unwrap();
        match rt {
            Runtime::Web { js, wasm, html } => {
                assert!(js.is_file());
                assert!(wasm.is_file());
                assert!(html.is_some_and(|html| html.is_file()));
            }
            _ => panic!("expected Web runtime"),
        }
    }

    #[test]
    fn locate_finds_nested_runtime_files() {
        // Some archivers (7-zip with absolute paths, in particular) preserve
        // a directory prefix. The locator must walk to find the file.
        let archive_dir = tempdir().unwrap();
        let archive = write_archive(
            archive_dir.path(),
            "nested.tar.gz",
            &make_tar_gz(&[("target/release/nekomata", b"stub")]),
        );
        let extract_dir = tempdir().unwrap();
        extract(&archive, extract_dir.path()).unwrap();
        let rt = locate(extract_dir.path(), Target::Linux).unwrap();
        match rt {
            Runtime::Native { exe } => {
                // Found nested at target/release/neko.
                assert!(exe.is_file());
                assert!(exe.ends_with("target/release/nekomata"));
            }
            _ => panic!("expected Native runtime"),
        }
    }

    #[test]
    fn a_cargo_build_folder_gives_its_newest_runtime_not_an_older_builds() {
        // Cargo leaves the files of earlier builds under `build/`. Folders
        // on both sides of the file, as the listing order is the OS's.
        let dir = tempdir().unwrap();
        let old_build = |name: &str| {
            let out = dir.path().join(name).join("out");
            std::fs::create_dir_all(&out).unwrap();
            for f in ["nekomata.js", "nekomata.wasm"] {
                std::fs::write(out.join(f), b"old").unwrap();
            }
        };
        for n in 0..8 {
            old_build(&format!("a{n}"));
        }
        for f in ["nekomata.js", "nekomata.wasm"] {
            std::fs::write(dir.path().join(f), b"new").unwrap();
        }
        for n in 0..8 {
            old_build(&format!("z{n}"));
        }
        let Runtime::Web { js, wasm, .. } = locate(dir.path(), Target::Wasm).unwrap() else {
            panic!("expected Web runtime");
        };
        assert_eq!(std::fs::read(js).unwrap(), b"new");
        assert_eq!(std::fs::read(wasm).unwrap(), b"new");
    }

    #[test]
    fn locate_errors_when_runtime_missing() {
        let archive_dir = tempdir().unwrap();
        let archive = write_archive(
            archive_dir.path(),
            "empty.tar.gz",
            &make_tar_gz(&[("README", b"unrelated")]),
        );
        let extract_dir = tempdir().unwrap();
        extract(&archive, extract_dir.path()).unwrap();
        let err = locate(extract_dir.path(), Target::Linux).unwrap_err();
        match err {
            Error::Cli(msg) => assert!(msg.contains("nekomata"), "got: {msg}"),
            _ => panic!("expected Cli error"),
        }
    }

    #[test]
    fn detect_rejects_unknown_extension() {
        let dir = tempdir().unwrap();
        let bogus = dir.path().join("template.7z");
        std::fs::write(&bogus, b"").unwrap();
        let dest = tempdir().unwrap();
        let err = extract(&bogus, dest.path()).unwrap_err();
        match err {
            Error::Cli(msg) => assert!(msg.contains("unsupported"), "got: {msg}"),
            _ => panic!("expected Cli error"),
        }
    }

    #[test]
    fn download_writes_response_body_to_dest() {
        let payload = make_tar_gz(&[("nekomata", b"stub")]);
        let url = one_shot_server("200 OK", payload.clone());
        let dir = tempdir().unwrap();
        let dest = dir.path().join("template.tar.gz");
        download(&url, &dest).unwrap();
        let got = std::fs::read(&dest).unwrap();
        assert_eq!(got, payload);
    }

    #[test]
    fn download_then_extract_then_locate_round_trip() {
        let payload = make_tar_gz(&[("nekomata", b"stub")]);
        let url = one_shot_server("200 OK", payload);
        let dir = tempdir().unwrap();
        let archive = dir.path().join("template.tar.gz");
        download(&url, &archive).unwrap();
        let extract_dir = dir.path().join("extracted");
        extract(&archive, &extract_dir).unwrap();
        let rt = locate(&extract_dir, Target::Linux).unwrap();
        assert!(matches!(rt, Runtime::Native { .. }));
    }

    #[test]
    fn download_errors_on_404_with_status_and_url() {
        let url = one_shot_server("404 Not Found", b"missing".to_vec());
        let dir = tempdir().unwrap();
        let dest = dir.path().join("template.tar.gz");
        let err = download(&url, &dest).unwrap_err();
        match err {
            Error::Cli(msg) => {
                assert!(msg.contains("404"), "got: {msg}");
                assert!(msg.contains(&url), "got: {msg}");
            }
            _ => panic!("expected Cli error"),
        }
    }

    #[test]
    fn host_matches_export_target() {
        let host = Target::host();
        if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            assert_eq!(host, Some(Target::Linux));
        } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            assert_eq!(host, Some(Target::LinuxAarch64));
        } else if cfg!(target_os = "macos") {
            assert_eq!(host, Some(Target::Macos));
        } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            assert_eq!(host, Some(Target::Windows));
        } else {
            assert_eq!(host, None);
        }
    }

    #[test]
    fn template_url_includes_architecture_in_filename() {
        let url = template_url("https://example.com/dl", "0.1.0", Target::Linux);
        assert_eq!(
            url,
            "https://example.com/dl/v0.1.0/nekomata-0.1.0-linux-x86_64.tar.gz"
        );
    }

    #[test]
    fn template_url_strips_trailing_slash() {
        let url = template_url("https://example.com/dl/", "0.1.0", Target::Windows);
        assert_eq!(
            url,
            "https://example.com/dl/v0.1.0/nekomata-0.1.0-windows-x86_64.zip"
        );
    }

    #[test]
    fn wasm_template_url_has_no_arch_suffix() {
        let url = template_url("https://example.com", "0.1.0", Target::Wasm);
        assert_eq!(url, "https://example.com/v0.1.0/nekomata-0.1.0-wasm.tar.gz");
    }

    #[test]
    fn android_template_url_names_the_android_tarball() {
        let url = template_url("https://example.com", "1.4.0", Target::Android);
        assert_eq!(
            url,
            "https://example.com/v1.4.0/nekomata-1.4.0-android.tar.gz"
        );
    }

    #[test]
    fn macos_template_url_is_universal_from_1_3_0() {
        let url = template_url("https://example.com", "1.3.0", Target::Macos);
        assert_eq!(
            url,
            "https://example.com/v1.3.0/nekomata-1.3.0-macos.tar.gz"
        );
        let url = template_url("https://example.com", "2.0.1", Target::Macos);
        assert_eq!(
            url,
            "https://example.com/v2.0.1/nekomata-2.0.1-macos.tar.gz"
        );
    }

    #[test]
    fn macos_template_url_keeps_arch_suffix_before_1_3_0() {
        // Releases up to v1.2.x only shipped an Apple Silicon asset.
        let url = template_url("https://example.com", "1.2.0", Target::Macos);
        assert_eq!(
            url,
            "https://example.com/v1.2.0/nekomata-1.2.0-macos-aarch64.tar.gz"
        );
        let url = template_url("https://example.com", "0.8.0", Target::Macos);
        assert_eq!(
            url,
            "https://example.com/v0.8.0/nekomata-0.8.0-macos-aarch64.tar.gz"
        );
    }

    #[test]
    fn macos_template_url_for_prerelease_uses_its_core_version() {
        let url = template_url("https://example.com", "1.3.0-dev", Target::Macos);
        assert_eq!(
            url,
            "https://example.com/v1.3.0-dev/nekomata-1.3.0-dev-macos.tar.gz"
        );
        let url = template_url("https://example.com", "1.2.1-rc.1", Target::Macos);
        assert_eq!(
            url,
            "https://example.com/v1.2.1-rc.1/nekomata-1.2.1-rc.1-macos-aarch64.tar.gz"
        );
    }

    #[test]
    fn ensure_cached_fetches_extracts_on_cold_cache() {
        let payload = make_tar_gz(&[("nekomata", b"stub")]);
        let hash = sha256_hex(&payload);
        let sidecar = format!("{hash}  archive.tar.gz\n").into_bytes();
        let base_url = canned_server(vec![("200 OK", payload), ("200 OK", sidecar)]);
        let base = base_url.trim_end_matches('/');
        let cache = tempdir().unwrap();
        let dir = ensure_cached(cache.path(), base, "0.1.0", Target::Linux, false).unwrap();
        assert!(dir.join("nekomata").is_file());
        assert_eq!(dir, cache.path().join("templates/0.1.0/linux"));
    }

    #[test]
    fn ensure_cached_skips_network_on_warm_cache() {
        // Pre-populate cache with a synthetic runtime; point base at a
        // closed port. If ensure_cached tries to fetch, the test fails.
        let cache = tempdir().unwrap();
        let dir = cache.path().join("templates/0.1.0/linux");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("nekomata"), b"prefilled").unwrap();
        let dead_base = "http://127.0.0.1:1";
        let got = ensure_cached(cache.path(), dead_base, "0.1.0", Target::Linux, false).unwrap();
        assert_eq!(got, dir);
        assert_eq!(std::fs::read(dir.join("nekomata")).unwrap(), b"prefilled");
    }

    #[test]
    fn ensure_cached_forces_redownload_when_no_cache() {
        let cache = tempdir().unwrap();
        let dir = cache.path().join("templates/0.1.0/linux");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("nekomata"), b"old").unwrap();
        let payload = make_tar_gz(&[("nekomata", b"fresh")]);
        let hash = sha256_hex(&payload);
        let sidecar = format!("{hash}  archive.tar.gz\n").into_bytes();
        let base_url = canned_server(vec![("200 OK", payload), ("200 OK", sidecar)]);
        let base = base_url.trim_end_matches('/');
        let got = ensure_cached(cache.path(), base, "0.1.0", Target::Linux, true).unwrap();
        assert_eq!(std::fs::read(got.join("nekomata")).unwrap(), b"fresh");
    }

    #[test]
    fn ensure_cached_surfaces_404_with_helpful_hint() {
        let url = one_shot_server("404 Not Found", b"missing".to_vec());
        let base = url.trim_end_matches('/');
        let cache = tempdir().unwrap();
        let err = ensure_cached(cache.path(), base, "0.1.0", Target::Linux, false).unwrap_err();
        match err {
            Error::Cli(msg) => {
                assert!(msg.contains("404"), "got: {msg}");
                assert!(msg.contains("--template-path"), "got: {msg}");
            }
            _ => panic!("expected Cli error"),
        }
    }

    fn android_template_tarball() -> Vec<u8> {
        make_tar_gz(&[
            ("lib/arm64-v8a/libnekomata.so", b"\x7fELF arm64"),
            ("lib/x86_64/libnekomata.so", b"\x7fELF x86_64"),
            ("framework/android.jar", b"PK jar"),
        ])
    }

    #[test]
    fn ensure_cached_fetches_verifies_and_caches_the_android_template() {
        let payload = android_template_tarball();
        let sidecar = format!("{}  nekomata-1.4.0-android.tar.gz\n", sha256_hex(&payload));
        let base_url = canned_server(vec![("200 OK", payload), ("200 OK", sidecar.into_bytes())]);
        let cache = tempdir().unwrap();
        let dir = ensure_cached(
            cache.path(),
            base_url.trim_end_matches('/'),
            "1.4.0",
            Target::Android,
            false,
        )
        .unwrap();
        assert_eq!(dir, cache.path().join("templates/1.4.0/android"));
        assert!(dir.join("lib/arm64-v8a/libnekomata.so").is_file());
        assert!(dir.join("framework/android.jar").is_file());
        assert!(matches!(
            locate(&dir, Target::Android).unwrap(),
            Runtime::Android
        ));
        // Warm: a dead base proves the second call stays offline.
        let again = ensure_cached(
            cache.path(),
            "http://127.0.0.1:1",
            "1.4.0",
            Target::Android,
            false,
        )
        .unwrap();
        assert_eq!(again, dir);
    }

    #[test]
    fn ensure_cached_rejects_an_android_template_that_fails_its_sha256() {
        let payload = android_template_tarball();
        let sidecar = format!("{}  x\n", "0".repeat(64));
        let base_url = canned_server(vec![("200 OK", payload), ("200 OK", sidecar.into_bytes())]);
        let cache = tempdir().unwrap();
        let err = ensure_cached(
            cache.path(),
            base_url.trim_end_matches('/'),
            "1.4.0",
            Target::Android,
            false,
        )
        .unwrap_err();
        assert!(err.to_string().contains("mismatch"), "got: {err}");
        assert!(!cache.path().join("templates/1.4.0/android").exists());
    }

    #[test]
    fn templates_list_and_clear_cover_a_cached_android_template() {
        let payload = android_template_tarball();
        let sidecar = format!("{}  x\n", sha256_hex(&payload));
        let base_url = canned_server(vec![("200 OK", payload), ("200 OK", sidecar.into_bytes())]);
        let cache = tempdir().unwrap();
        ensure_cached(
            cache.path(),
            base_url.trim_end_matches('/'),
            "1.4.0",
            Target::Android,
            false,
        )
        .unwrap();
        let root = cache.path().join("templates");
        let listed = cached_templates(&root).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].version, "1.4.0");
        assert_eq!(listed[0].target, "android");
        // 10 + 11 bytes of libraries and a 6-byte jar.
        assert_eq!(listed[0].bytes, 27);
        clear_cache(&root).unwrap();
        assert!(cached_templates(&root).unwrap().is_empty());
    }

    #[test]
    fn locate_android_needs_a_library_and_the_framework_jar() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("framework")).unwrap();
        std::fs::write(dir.path().join("framework/android.jar"), b"PK").unwrap();
        let err = locate(dir.path(), Target::Android).unwrap_err();
        assert!(err.to_string().contains("libnekomata.so"), "got: {err}");

        let dir = tempdir().unwrap();
        for abi in ["arm64-v8a", "x86_64"] {
            std::fs::create_dir_all(dir.path().join("lib").join(abi)).unwrap();
            std::fs::write(
                dir.path().join("lib").join(abi).join("libnekomata.so"),
                b"\x7fELF",
            )
            .unwrap();
        }
        let err = locate(dir.path(), Target::Android).unwrap_err();
        assert!(err.to_string().contains("android.jar"), "got: {err}");
    }

    #[test]
    fn a_luajit_game_exports_onto_the_luajit_template_for_linux_and_windows_x64() {
        use crate::lua_vm::LuaVm;
        assert_eq!(Target::Linux.for_lua_vm(LuaVm::Luajit), Target::LinuxLuajit);
        assert_eq!(
            Target::Windows.for_lua_vm(LuaVm::Luajit),
            Target::WindowsLuajit
        );
    }

    #[test]
    fn a_luajit_game_keeps_the_lua55_template_where_there_is_no_luajit() {
        use crate::lua_vm::LuaVm;
        for t in [
            Target::LinuxAarch64,
            Target::Macos,
            Target::Wasm,
            Target::Android,
        ] {
            assert_eq!(t.for_lua_vm(LuaVm::Luajit), t, "{t:?}");
        }
    }

    #[test]
    fn only_linux_and_windows_x64_have_luajit() {
        let with: Vec<Target> = Target::ALL
            .into_iter()
            .chain([Target::Android])
            .filter(|t| t.has_luajit())
            .collect();
        assert_eq!(with, [Target::Linux, Target::Windows]);
    }

    #[test]
    fn a_lua55_game_never_selects_a_luajit_template() {
        use crate::lua_vm::LuaVm;
        for t in Target::ALL.into_iter().chain([Target::Android]) {
            assert_eq!(t.for_lua_vm(LuaVm::Lua55), t, "{t:?}");
        }
    }

    #[test]
    fn luajit_template_urls_name_the_luajit_archives() {
        assert_eq!(
            template_url("https://example.com", "1.5.0", Target::LinuxLuajit),
            "https://example.com/v1.5.0/nekomata-1.5.0-linux-x86_64-luajit.tar.gz"
        );
        assert_eq!(
            template_url("https://example.com", "1.5.0", Target::WindowsLuajit),
            "https://example.com/v1.5.0/nekomata-1.5.0-windows-x86_64-luajit.zip"
        );
    }

    #[test]
    fn ensure_cached_fetches_verifies_and_caches_the_linux_luajit_template() {
        let payload = make_tar_gz(&[("nekomata-jit", b"jit")]);
        let sidecar = format!(
            "{}  nekomata-1.5.0-linux-x86_64-luajit.tar.gz\n",
            sha256_hex(&payload)
        );
        let base_url = canned_server(vec![("200 OK", payload), ("200 OK", sidecar.into_bytes())]);
        let cache = tempdir().unwrap();
        let dir = ensure_cached(
            cache.path(),
            base_url.trim_end_matches('/'),
            "1.5.0",
            Target::LinuxLuajit,
            false,
        )
        .unwrap();
        assert_eq!(dir, cache.path().join("templates/1.5.0/linux-x64-luajit"));
        match locate(&dir, Target::LinuxLuajit).unwrap() {
            Runtime::Native { exe } => assert_eq!(exe.file_name().unwrap(), "nekomata-jit"),
            other => panic!("expected Native runtime, got {other:?}"),
        }
        // Warm: a dead base proves the second call stays offline.
        let again = ensure_cached(
            cache.path(),
            "http://127.0.0.1:1",
            "1.5.0",
            Target::LinuxLuajit,
            false,
        )
        .unwrap();
        assert_eq!(again, dir);
    }

    #[test]
    fn ensure_cached_fetches_the_windows_luajit_zip() {
        let payload = make_zip(&[("nekomata-jit.exe", b"MZjit")]);
        let sidecar = format!("{}  x\n", sha256_hex(&payload));
        let base_url = canned_server(vec![("200 OK", payload), ("200 OK", sidecar.into_bytes())]);
        let cache = tempdir().unwrap();
        let dir = ensure_cached(
            cache.path(),
            base_url.trim_end_matches('/'),
            "1.5.0",
            Target::WindowsLuajit,
            false,
        )
        .unwrap();
        assert_eq!(dir, cache.path().join("templates/1.5.0/windows-x64-luajit"));
        assert!(dir.join("nekomata-jit.exe").is_file());
    }

    #[test]
    fn ensure_cached_rejects_a_luajit_template_that_fails_its_sha256() {
        let payload = make_tar_gz(&[("nekomata-jit", b"jit")]);
        let sidecar = format!("{}  x\n", "0".repeat(64));
        let base_url = canned_server(vec![("200 OK", payload), ("200 OK", sidecar.into_bytes())]);
        let cache = tempdir().unwrap();
        let err = ensure_cached(
            cache.path(),
            base_url.trim_end_matches('/'),
            "1.5.0",
            Target::LinuxLuajit,
            false,
        )
        .unwrap_err();
        assert!(err.to_string().contains("mismatch"), "got: {err}");
        assert!(
            !cache
                .path()
                .join("templates/1.5.0/linux-x64-luajit")
                .exists()
        );
    }

    #[test]
    fn a_lua55_binary_is_not_a_luajit_template() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("nekomata"), b"lua55").unwrap();
        std::fs::write(dir.path().join("nekomata.exe"), b"MZlua55").unwrap();
        for t in [Target::LinuxLuajit, Target::WindowsLuajit] {
            let err = locate(dir.path(), t).unwrap_err();
            assert!(err.to_string().contains("nekomata-jit"), "{t:?}: {err}");
        }
    }

    #[test]
    fn templates_list_and_clear_cover_the_luajit_templates() {
        let cache = tempdir().unwrap();
        for (target, exe) in [
            ("linux", "nekomata"),
            ("linux-x64-luajit", "nekomata-jit"),
            ("windows-x64-luajit", "nekomata-jit.exe"),
        ] {
            let dir = cache.path().join("templates/1.5.0").join(target);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(exe), b"rt").unwrap();
        }
        let root = cache.path().join("templates");
        let listed: Vec<String> = cached_templates(&root)
            .unwrap()
            .into_iter()
            .map(|t| t.target)
            .collect();
        assert_eq!(listed, ["linux", "linux-x64-luajit", "windows-x64-luajit"]);
        list_cache(&root).unwrap();
        clear_cache(&root).unwrap();
        assert!(cached_templates(&root).unwrap().is_empty());
    }

    #[test]
    fn verify_sha256_matches_expected_hex() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("data");
        std::fs::write(&p, b"hello").unwrap();
        let expected = sha256_hex(b"hello");
        verify_sha256(&p, &expected).unwrap();
    }

    #[test]
    fn verify_sha256_errors_on_mismatch() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("data");
        std::fs::write(&p, b"hello").unwrap();
        let err = verify_sha256(&p, &"0".repeat(64)).unwrap_err();
        match err {
            Error::Cli(msg) => assert!(msg.contains("mismatch"), "got: {msg}"),
            _ => panic!("expected Cli error"),
        }
    }

    #[test]
    fn parse_sha256_line_accepts_double_space_format() {
        let hex = "a".repeat(64);
        let line = format!("{hex}  some-file.tar.gz\n");
        assert_eq!(parse_sha256_line(&line).unwrap(), hex);
    }

    #[test]
    fn parse_sha256_line_rejects_non_hex() {
        let line = "zzz  bogus";
        assert!(parse_sha256_line(line).is_err());
    }

    #[test]
    fn download_with_verify_passes_when_sidecar_matches() {
        let payload = b"archive-bytes".to_vec();
        let hash = sha256_hex(&payload);
        let sidecar = format!("{hash}  archive.tar.gz\n").into_bytes();
        let base = canned_server(vec![("200 OK", payload.clone()), ("200 OK", sidecar)]);
        let archive_url = format!("{}{}", base, "archive.tar.gz");
        let dir = tempdir().unwrap();
        let dest = dir.path().join("archive.tar.gz");
        download_with_verify(&archive_url, &dest).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), payload);
    }

    #[test]
    fn download_with_verify_errors_on_hash_mismatch() {
        let payload = b"actual bytes".to_vec();
        let bad_sidecar = format!("{}  archive.tar.gz\n", "0".repeat(64)).into_bytes();
        let base = canned_server(vec![("200 OK", payload), ("200 OK", bad_sidecar)]);
        let archive_url = format!("{}{}", base, "archive.tar.gz");
        let dir = tempdir().unwrap();
        let dest = dir.path().join("archive.tar.gz");
        let err = download_with_verify(&archive_url, &dest).unwrap_err();
        match err {
            Error::Cli(msg) => assert!(msg.contains("mismatch"), "got: {msg}"),
            _ => panic!("expected Cli error"),
        }
    }

    #[test]
    fn download_with_verify_errors_when_sidecar_missing() {
        let payload = b"archive".to_vec();
        let base = canned_server(vec![("200 OK", payload), ("404 Not Found", b"".to_vec())]);
        let archive_url = format!("{}{}", base, "archive.tar.gz");
        let dir = tempdir().unwrap();
        let dest = dir.path().join("archive.tar.gz");
        let err = download_with_verify(&archive_url, &dest).unwrap_err();
        match err {
            Error::Cli(msg) => assert!(msg.contains("sha256 sidecar"), "got: {msg}"),
            _ => panic!("expected Cli error"),
        }
    }

    #[test]
    fn detect_accepts_tgz_short_form() {
        let dir = tempdir().unwrap();
        let archive = write_archive(
            dir.path(),
            "template.tgz",
            &make_tar_gz(&[("nekomata", b"stub")]),
        );
        let dest = tempdir().unwrap();
        extract(&archive, dest.path()).unwrap();
        let rt = locate(dest.path(), Target::Linux).unwrap();
        assert!(matches!(rt, Runtime::Native { .. }));
    }
}
