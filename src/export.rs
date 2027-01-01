//! `nekomata export`: package a game for distribution. Resolves a runtime
//! template (cache, `--template-path`, `--template-url`, or the host
//! binary), fuses the bundle, zips the result.

use crate::bundle::Bundle;
use crate::cli;
use crate::game_id;
use crate::left_out::LeftOut;
use crate::macos_app;
use crate::templates;
use crate::{Error, Result};
use clap::ValueEnum;
use std::path::{Path, PathBuf};

#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
pub enum ExportTarget {
    /// All platform zips plus the portable `.neko` bundle.
    All,
    /// Portable `.neko` bundle file (run with `nekomata run`).
    Bundle,
    /// Linux x86_64 fused exe, packaged as `<name>-linux.zip`. A
    /// `lua_vm = "luajit"` game is fused onto `nekomata-jit` (LuaJIT).
    Linux,
    /// Linux aarch64 (ARM64) fused exe, packaged as `<name>-linux-aarch64.zip`.
    /// For Raspberry Pi, ARM SBCs, ARM Linux handhelds, ARM cloud VMs.
    #[value(name = "linux-aarch64")]
    LinuxAarch64,
    /// macOS universal (Apple Silicon + Intel) fused exe, packaged as
    /// `<name>-macos.zip`.
    Macos,
    /// Windows x86_64 fused exe, packaged as `<name>-windows.zip`. A
    /// `lua_vm = "luajit"` game is fused onto `nekomata-jit.exe` (LuaJIT).
    Windows,
    /// Web export packaged as `<name>-web.zip` (index.html + neko.{js,wasm} + game.neko).
    Web,
    /// Android APK, `<name>-android.apk`, signed with the debug key unless
    /// `--android-keystore` gives a release key. Its
    /// package name is the game id.
    Android,
    /// Fuse against the running binary regardless of host platform.
    /// Lets devs on platforms outside the published-template set
    /// (FreeBSD, Windows on ARM, other unpublished OS/arch pairs)
    /// produce a runnable export for themselves. Output is named
    /// `<name>-<os>-<arch>.zip`.
    Host,
}

/// The environment variable `--android-keystore`'s password comes from.
/// Never an argument: those show up in shell history and `ps`.
pub const KEYSTORE_PASSWORD_ENV: &str = "NEKOMATA_ANDROID_KEYSTORE_PASSWORD";

/// `--android-keystore`: the PKCS#12 keystore an Android export is
/// release-signed with, and its password (from [`KEYSTORE_PASSWORD_ENV`]).
pub struct AndroidKeystore<'a> {
    pub path: &'a str,
    pub password: Option<String>,
}

/// Top-level entry from `Command::Export`. Validates flag combinations,
/// reads `_config()`, builds the bundle, then dispatches to the
/// target-specific path.
#[allow(clippy::too_many_arguments)]
pub fn run(
    path_arg: &str,
    output: Option<&str>,
    target: ExportTarget,
    template_path: Option<&str>,
    template_url: Option<&str>,
    no_cache: bool,
    web_shell: Option<&str>,
    android_keystore: Option<AndroidKeystore>,
) -> Result<()> {
    // The release key is opened first, so a wrong password or an
    // unreadable keystore fails before anything is built or written.
    let android_signer = android_keystore
        .map(|keystore| android_release_signer(target, keystore))
        .transpose()?;
    let script_path = PathBuf::from(cli::resolve_script_path(path_arg)?);
    // Canonicalize so `nekomata export .` from inside the project dir gives
    // the dir's name, not "main" (project_name keys off the script's
    // parent, and "." has no file_name).
    let script_path = script_path.canonicalize().unwrap_or(script_path);
    let path_hint = path_name_hint(&script_path).to_owned();

    let template_target = template_target_for(target);
    if template_target.is_none()
        && target != ExportTarget::Android
        && (template_path.is_some() || template_url.is_some())
    {
        return Err(Error::Cli(
            "--template-path / --template-url only apply to \
             --target {linux,macos,windows,web,android}"
                .into(),
        ));
    }
    if web_shell.is_some() && !target_produces_web(target) {
        return Err(Error::Cli(
            "--web-shell only applies to --target {web,all}".into(),
        ));
    }

    let web_shell_override = resolve_web_shell_override(&script_path, web_shell)?;
    // Read `_config()` once for the whole export (game_id, icon, name,
    // what stays out of the bundle, and any future bundle metadata all
    // consume this struct).
    // Failures fall back to defaults so a broken project file
    // doesn't fail the export, unless the game names `lua_vm`: then the
    // Lua VM (template, gate) can't be known and the export stops.
    let project_config = crate::config::Config::read_for_export_declaring(&script_path)?;
    let mut left_out = LeftOut::new(&project_config.export_exclude, &script_path);
    let bundle = Bundle::from_project(&script_path, &mut left_out).map_err(|e| {
        Error::Cli(format!(
            "building bundle from {}: {e}",
            script_path.display()
        ))
    })?;
    for warning in left_out.warnings(&bundle) {
        crate::msg::warn!("{warning}");
    }
    // A `luajit` game runs on `lua55` on every target without LuaJIT, so
    // it must compile there before anything ships (ADR 0012).
    crate::export_gate::check(&bundle, project_config.lua_vm)?;
    let project_name =
        crate::project_name::ProjectName::resolve(project_config.name.as_deref(), Some(&path_hint));
    // GameId keys off the path hint (or `_config().game_id`), not the
    // display name, so renaming the game doesn't migrate save data.
    let bundle_id = game_id::resolve_for_export(&project_config, &path_hint, &bundle);
    // Slice the configured sprite tile (or use the embedded
    // default) and pack it as a multi-resolution ICNS for the
    // macOS bundle. Errors are logged and the export continues
    // without an icon.
    let app_icns: Option<Vec<u8>> =
        match crate::icon::resolve_icns_for_export(&project_config, &script_path) {
            Ok(bytes) => Some(bytes),
            Err(e) => {
                crate::msg::warn!("icon: {e}; macOS bundle will ship without an icon");
                None
            }
        };
    let template_source = templates::Source::release()?;
    let local_runtimes = local_runtimes();
    let opts = Opts {
        template_source: &template_source,
        local_runtimes: &local_runtimes,
        template_path,
        template_url,
        no_cache,
        web_shell_override: web_shell_override.as_deref(),
        // CFBundleIdentifier and platform package identifiers want a
        // plain string; we hand the inner str off here rather than
        // pass `GameId` through every export-target helper.
        bundle_id: bundle_id.as_str(),
        icns_bytes: app_icns.as_deref(),
        resolution: project_config.resolution,
        android_signer: android_signer.as_ref(),
        config: &project_config,
        script_path: &script_path,
    };
    let out_path = output
        .map(PathBuf::from)
        .unwrap_or_else(|| default_output_path(&project_name, target));

    match target {
        ExportTarget::All => export_all(
            &bundle,
            &project_name,
            &out_path,
            &opts,
            &templates::Target::ALL,
        ),
        ExportTarget::Bundle => write_bundle(&bundle, &out_path),
        ExportTarget::Linux
        | ExportTarget::LinuxAarch64
        | ExportTarget::Macos
        | ExportTarget::Windows
        | ExportTarget::Web => {
            let target_kind = template_target.expect("validated above");
            export_one_target(&bundle, &project_name, target_kind, &opts, &out_path)
        }
        ExportTarget::Android => export_android(&bundle, &project_name, &opts, &out_path),
        ExportTarget::Host => export_from_host_exe(
            &bundle,
            &project_name,
            host_packaging_target(),
            &opts,
            &out_path,
        ),
    }
}

/// Inputs that flow from the CLI into per-target export steps. Grouped
/// to keep call sites readable as the option set grows.
struct Opts<'a> {
    /// Cache, base URL and version for auto-fetched templates.
    template_source: &'a templates::Source,
    /// Executables on this machine that stand in for a template, with no
    /// network: see [`local_runtimes`].
    local_runtimes: &'a [(templates::Target, PathBuf)],
    template_path: Option<&'a str>,
    template_url: Option<&'a str>,
    no_cache: bool,
    web_shell_override: Option<&'a Path>,
    /// Pre-resolved id from `game_id::resolve`. Same string the save layer
    /// keys off, so save data and CFBundleIdentifier stay aligned.
    bundle_id: &'a str,
    /// Pre-encoded ICNS bytes for the macOS bundle. `None` means the
    /// `.app` ships without an icon (Linux/Windows/web targets ignore
    /// this field).
    icns_bytes: Option<&'a [u8]>,
    /// Game render dimensions read from `_config()`. The web export
    /// templates the canvas backing-store from this so non-default
    /// resolutions ship with the right aspect ratio. Other targets
    /// don't read it (the runtime resolves from `_config()` at boot).
    resolution: crate::config::Resolution,
    /// The `--android-keystore` key. `None` signs APKs with the debug key.
    android_signer: Option<&'a apk::Signer>,
    /// The whole `_config()`, for targets that read more of it (Android's
    /// version, orientation and icon).
    config: &'a crate::config::Config,
    /// The project's `main.lua`, for reading `sprites.png` (Android icon).
    script_path: &'a Path,
}

/// Prints the one-line note for a `target` where this game's `luajit`
/// runs on `lua55` instead.
fn note_lua55(target: templates::Target, opts: &Opts) {
    if let Some(note) = crate::export_gate::lua55_note(target, opts.config.lua_vm) {
        crate::msg::info!("{note}");
    }
}

/// Opens `--android-keystore` for `target`, which must be one that
/// writes an APK.
fn android_release_signer(target: ExportTarget, keystore: AndroidKeystore) -> Result<apk::Signer> {
    if !matches!(target, ExportTarget::Android | ExportTarget::All) {
        return Err(Error::Cli(
            "--android-keystore only applies to --target {android,all}".into(),
        ));
    }
    let password = keystore.password.ok_or_else(|| {
        Error::Cli(format!(
            "--android-keystore needs the keystore password in {KEYSTORE_PASSWORD_ENV}"
        ))
    })?;
    crate::android_export::release_signer(Path::new(keystore.path), &password)
}

/// Builds a zip for each of `zip_targets` (every published platform in
/// production), the Android APK, and the portable `.neko` bundle. The
/// host target fuses against the running binary (offline); the others
/// come from the cache, downloading on first use.
///
/// Per-target failures are logged and the loop keeps going. The common
/// case for this is a dev checkout exporting at a version that hasn't
/// been published yet (`0.x-dev`): the network template fetch 404s,
/// but the host-fuse zip plus the portable `.neko` bundle should
/// still land. The whole call only fails if every target failed.
fn export_all(
    bundle: &Bundle,
    project_name: &crate::project_name::ProjectName,
    out_dir: &Path,
    opts: &Opts,
    zip_targets: &[templates::Target],
) -> Result<()> {
    std::fs::create_dir_all(out_dir)
        .map_err(|e| Error::Cli(format!("creating export dir {}: {e}", out_dir.display())))?;
    // --target all walks every platform via the cache; per-target archive
    // overrides don't apply.
    let inner = Opts {
        template_source: opts.template_source,
        local_runtimes: opts.local_runtimes,
        template_path: None,
        template_url: None,
        no_cache: opts.no_cache,
        web_shell_override: opts.web_shell_override,
        bundle_id: opts.bundle_id,
        icns_bytes: opts.icns_bytes,
        resolution: opts.resolution,
        android_signer: opts.android_signer,
        config: opts.config,
        script_path: opts.script_path,
    };
    let slug = project_name.slug();
    let mut succeeded = 0;
    let mut last_err: Option<Error> = None;
    for &target in zip_targets {
        let zip = out_dir.join(format!("{slug}-{}.zip", target.as_str()));
        match export_one_target(bundle, project_name, target, &inner, &zip) {
            Ok(()) => succeeded += 1,
            Err(e) => {
                crate::msg::warn!("skipping {target:?}: {e}");
                last_err = Some(e);
            }
        }
    }
    // Android is an APK rather than a fused zip, and has no host
    // shortcut: it always comes from the cached template.
    let apk = out_dir.join(format!("{slug}-android.apk"));
    match export_android(bundle, project_name, &inner, &apk) {
        Ok(()) => succeeded += 1,
        Err(e) => {
            crate::msg::warn!("skipping Android: {e}");
            last_err = Some(e);
        }
    }
    // On hosts outside the published set (FreeBSD, Windows on ARM, ...),
    // also fuse a host-only zip so the dev gets a runnable
    // export for their own machine without having to know about
    // `--target host`.
    if templates::Target::host().is_none() {
        let zip = out_dir.join(format!("{slug}-{}.zip", host_platform_string()));
        match export_from_host_exe(bundle, project_name, host_packaging_target(), &inner, &zip) {
            Ok(()) => succeeded += 1,
            Err(e) => {
                crate::msg::warn!("skipping host: {e}");
                last_err = Some(e);
            }
        }
    }
    // The portable bundle never depends on a runtime template, so it stands
    // on its own as a successful artifact.
    write_bundle(bundle, &out_dir.join(format!("{slug}.neko")))?;
    if succeeded == 0
        && let Some(e) = last_err
    {
        return Err(e);
    }
    crate::msg::info!("export ready at {}/", out_dir.display());
    Ok(())
}

/// Resolves a runtime for `target` from one of: explicit `--template-path`
/// archive, explicit `--template-url` download, a local executable (the
/// running binary or the `nekomata-jit` next to it, when it is the template
/// wanted; no network), or the shared cache (auto-fetched by version).
///
/// The template is `target`'s flavor for the game's Lua VM
/// ([`templates::Target::for_lua_vm`]): a `luajit` game on Linux x64 or
/// Windows x64 fuses onto `nekomata-jit`, so the exported game runs on
/// LuaJIT itself (fused mode never hands off).
fn export_one_target(
    bundle: &Bundle,
    project_name: &crate::project_name::ProjectName,
    target: templates::Target,
    opts: &Opts,
    out_path: &Path,
) -> Result<()> {
    note_lua55(target, opts);
    let target = target.for_lua_vm(opts.config.lua_vm);
    if let Some(p) = opts.template_path {
        let path = Path::new(p);
        // A directory is treated as a pre-extracted template; a file goes
        // through extract first. This is what makes local web iteration
        // ergonomic (`--template-path target/wasm32-.../release`).
        if path.is_dir() {
            return export_from_runtime_dir(bundle, project_name, path, target, opts, out_path);
        }
        return export_from_archive(bundle, project_name, path, target, opts, out_path);
    }
    if let Some(url) = opts.template_url {
        let dl = tempfile::tempdir()
            .map_err(|e| Error::Cli(format!("creating download tmpdir: {e}")))?;
        let archive = dl.path().join(archive_name_from_url(url));
        crate::msg::info!("downloading {url}");
        templates::download_with_verify(url, &archive)?;
        return export_from_archive(bundle, project_name, &archive, target, opts, out_path);
    }
    if let Some((_, exe)) = opts.local_runtimes.iter().find(|(t, _)| *t == target) {
        return export_from_local_exe(bundle, project_name, target, exe, opts, out_path);
    }
    let runtime_dir = opts.template_source.ensure_cached(target, opts.no_cache)?;
    export_from_runtime_dir(bundle, project_name, &runtime_dir, target, opts, out_path)
}

/// Writes an APK, release-signed with `--android-keystore` or else
/// debug-signed. The Android runtime template comes from
/// `--template-path` (a directory as-is, or an archive to extract),
/// `--template-url`, or the cache (fetched and verified on first use,
/// like the other targets).
fn export_android(
    bundle: &Bundle,
    project_name: &crate::project_name::ProjectName,
    opts: &Opts,
    out_path: &Path,
) -> Result<()> {
    // The game runs with defaults for these, but an APK would carry them
    // into its manifest for good (the version code most of all), so the
    // export stops instead.
    if !opts.config.android_field_errors.is_empty() {
        return Err(Error::Cli(format!(
            "can't export for Android until _config() is fixed:\n  {}",
            opts.config.android_field_errors.join("\n  ")
        )));
    }
    note_lua55(templates::Target::Android, opts);
    // Keeps a downloaded or extracted template alive until the APK is
    // written.
    let scratch = tempfile::tempdir()
        .map_err(|e| Error::Cli(format!("creating template scratch dir: {e}")))?;
    let template_dir = match (opts.template_path, opts.template_url) {
        (Some(p), _) if Path::new(p).is_dir() => PathBuf::from(p),
        (Some(p), _) => {
            let archive = Path::new(p);
            if !archive.is_file() {
                return Err(Error::Cli(format!(
                    "template archive not found: {}",
                    archive.display()
                )));
            }
            let dir = scratch.path().join("extracted");
            templates::extract(archive, &dir)?;
            dir
        }
        (None, Some(url)) => {
            let archive = scratch.path().join(archive_name_from_url(url));
            crate::msg::info!("downloading {url}");
            templates::download_with_verify(url, &archive)?;
            let dir = scratch.path().join("extracted");
            templates::extract(&archive, &dir)?;
            dir
        }
        (None, None) => opts
            .template_source
            .ensure_cached(templates::Target::Android, opts.no_cache)?,
    };
    let template = crate::android_export::Template::locate(&template_dir)?;
    let package = crate::android_export::package_name(opts.bundle_id)?;
    if let Some(warning) = crate::android_export::package_warning(
        opts.bundle_id,
        &package,
        opts.config.game_id.is_some(),
    ) {
        crate::msg::warn!("{warning}");
    }
    let config = opts.config;
    let manifest = crate::android_export::manifest(&crate::android_export::ManifestSpec {
        package: &package,
        label: project_name.display(),
        version_code: config.android_version_code,
        version_name: &config.android_version_name,
        orientation: config.orientation,
        network: config.network,
    });
    // The configured sprite tile, else the engine icon. Unlike the macOS
    // icon this isn't optional: an APK without one can't target API 30.
    let icon_png = crate::icon::launcher_png_for_export(config, opts.script_path)
        .map_err(|e| Error::Cli(format!("Android launcher icon: {e}")))?;
    crate::android_export::write_apk(
        bundle,
        &template,
        &manifest,
        &icon_png,
        opts.android_signer.cloned(),
        out_path,
    )?;
    let abis: Vec<&str> = template.libs.iter().map(|(t, _)| t.android_abi()).collect();
    let signing = if opts.android_signer.is_some() {
        "release-signed"
    } else {
        "debug-signed"
    };
    crate::msg::info!(
        "wrote {} (target: android, package: {package}, ABIs: {}, {signing}, {} game file(s), {} bundle bytes)",
        out_path.display(),
        abis.join(", "),
        bundle.file_count(),
        bundle.total_bytes(),
    );
    if opts.android_signer.is_none() {
        crate::msg::warn!(
            "signed with the debug key: fine for sideloading and itch.io, not for \
             app stores. Release-sign with --android-keystore <file.p12> and \
             {KEYSTORE_PASSWORD_ENV}, and keep that one key for every update: \
             Android won't install an update signed with a different key"
        );
    }
    crate::msg::info!("install with: adb install -r {}", out_path.display());
    crate::msg::info!("logs: adb logcat -s nekomata");
    Ok(())
}

/// Fuses against the currently-running binary (`--target host`, and the
/// host-only zip of `--target all` on unpublished platforms).
fn export_from_host_exe(
    bundle: &Bundle,
    project_name: &crate::project_name::ProjectName,
    target: templates::Target,
    opts: &Opts,
    out_path: &Path,
) -> Result<()> {
    let current_exe =
        std::env::current_exe().map_err(|e| Error::Cli(format!("locating current exe: {e}")))?;
    export_from_local_exe(bundle, project_name, target, &current_exe, opts, out_path)
}

/// Executables on this machine that are the runtime template for their
/// target, so exporting to it needs no download: the running binary for
/// its own template, and, from `nekomata` on a platform with LuaJIT, the
/// `nekomata-jit` installed next to it for the LuaJIT template.
fn local_runtimes() -> Vec<(templates::Target, PathBuf)> {
    let Ok(exe) = std::env::current_exe() else {
        return Vec::new();
    };
    let jit = Some(crate::jit_handoff::sibling_nekomata_jit(&exe)).filter(|jit| jit.is_file());
    local_runtimes_for(
        templates::Target::host(),
        crate::lua_vm::LuaVm::RUNNING,
        exe,
        jit,
    )
}

/// [`local_runtimes`] for a binary at `exe` linking `running`, on `host`,
/// with `jit` the `nekomata-jit` next to it if there is one.
fn local_runtimes_for(
    host: Option<templates::Target>,
    running: crate::lua_vm::LuaVm,
    exe: PathBuf,
    jit: Option<PathBuf>,
) -> Vec<(templates::Target, PathBuf)> {
    use crate::lua_vm::LuaVm;
    let Some(host) = host else {
        return Vec::new();
    };
    let jit_target = host.for_lua_vm(LuaVm::Luajit);
    let has_luajit = host.has_luajit();
    match running {
        LuaVm::Lua55 => {
            let mut out = vec![(host, exe)];
            if let Some(jit) = jit.filter(|_| has_luajit) {
                out.push((jit_target, jit));
            }
            out
        }
        // `nekomata-jit` is only the LuaJIT template: a lua55 game fused
        // onto it wouldn't run.
        LuaVm::Luajit if has_luajit => vec![(jit_target, exe)],
        LuaVm::Luajit => Vec::new(),
    }
}

/// Fuses onto `exe`, a runtime already on this machine: no network, no
/// cache lookup.
fn export_from_local_exe(
    bundle: &Bundle,
    project_name: &crate::project_name::ProjectName,
    target: templates::Target,
    exe: &Path,
    opts: &Opts,
    out_path: &Path,
) -> Result<()> {
    let stage =
        tempfile::tempdir().map_err(|e| Error::Cli(format!("creating zip stage dir: {e}")))?;
    let staged_exe = staged_binary_path(
        stage.path(),
        project_name,
        target,
        opts.bundle_id,
        opts.icns_bytes,
    )?;
    fuse_exe(bundle, exe, &staged_exe, target)?;
    package_stage(stage.path(), out_path)?;
    crate::msg::info!(
        "wrote {} (target: {target:?}, fused onto {}, {} game file(s), {} bundle bytes)",
        out_path.display(),
        exe.display(),
        bundle.file_count(),
        bundle.total_bytes(),
    );
    Ok(())
}

/// Extracts `archive` to a tempdir, then delegates to `export_from_runtime_dir`.
fn export_from_archive(
    bundle: &Bundle,
    project_name: &crate::project_name::ProjectName,
    archive: &Path,
    target: templates::Target,
    opts: &Opts,
    out_path: &Path,
) -> Result<()> {
    if !archive.is_file() {
        return Err(Error::Cli(format!(
            "template archive not found: {}",
            archive.display()
        )));
    }
    let scratch = tempfile::tempdir()
        .map_err(|e| Error::Cli(format!("creating template scratch dir: {e}")))?;
    let extract_dir = scratch.path().join("extracted");
    templates::extract(archive, &extract_dir)?;
    export_from_runtime_dir(bundle, project_name, &extract_dir, target, opts, out_path)
}

/// Fuses a bundle onto the runtime in `runtime_dir` and zips the result.
/// `runtime_dir` is either a tempdir (from `--template-path`/`url`) or
/// the shared cache dir (from auto-fetch). `web_shell_override` only
/// applies to the web target.
fn export_from_runtime_dir(
    bundle: &Bundle,
    project_name: &crate::project_name::ProjectName,
    runtime_dir: &Path,
    target: templates::Target,
    opts: &Opts,
    out_path: &Path,
) -> Result<()> {
    let runtime = templates::locate(runtime_dir, target)?;
    let stage =
        tempfile::tempdir().map_err(|e| Error::Cli(format!("creating zip stage dir: {e}")))?;
    match runtime {
        templates::Runtime::Native { exe } => {
            let staged_exe = staged_binary_path(
                stage.path(),
                project_name,
                target,
                opts.bundle_id,
                opts.icns_bytes,
            )?;
            fuse_exe(bundle, &exe, &staged_exe, target)?;
        }
        templates::Runtime::Web { js, wasm, html } => {
            let page = match opts.web_shell_override.or(html.as_deref()) {
                Some(path) => std::fs::read_to_string(path)
                    .map_err(|e| Error::Cli(format!("reading {}: {e}", path.display())))?,
                None => templates::DEFAULT_WEB_SHELL.to_owned(),
            };
            stage_web_shell(
                &page,
                &stage.path().join("index.html"),
                opts.resolution,
                project_name.display(),
            )?;
            stage_file(&js, &stage.path().join("nekomata.js"))?;
            stage_file(&wasm, &stage.path().join("nekomata.wasm"))?;
            bundle
                .write_to_path(&stage.path().join("game.neko"))
                .map_err(|e| Error::Cli(format!("staging game.neko: {e}")))?;
        }
        templates::Runtime::Android => {
            return Err(Error::Cli(
                "an Android template builds an APK, not a zip (use --target android)".into(),
            ));
        }
    }
    package_stage(stage.path(), out_path)?;
    crate::msg::info!(
        "wrote {} (target: {target:?}, {} game file(s), {} bundle bytes)",
        out_path.display(),
        bundle.file_count(),
        bundle.total_bytes(),
    );
    Ok(())
}

fn fuse_exe(
    bundle: &Bundle,
    base_exe: &Path,
    out_path: &Path,
    target: templates::Target,
) -> Result<()> {
    bundle
        .fuse(base_exe, out_path)
        .map_err(|e| Error::Cli(format!("fusing bundle onto {}: {e}", base_exe.display())))?;
    if target.is_windows() {
        // The shipped CLI runtime is console-subsystem so `nekomata run`
        // / `nekomata dev` and friends print to the terminal. Exported
        // games shouldn't pop up a black console window, so flip the
        // PE subsystem byte from CONSOLE (3) to WINDOWS_GUI (2)
        // here, after the bundle has been fused.
        patch_windows_subsystem_to_gui(out_path)?;
    }
    crate::msg::info!(
        "fused {} ({} file(s), {} bytes bundled)",
        out_path.display(),
        bundle.file_count(),
        bundle.total_bytes(),
    );
    Ok(())
}

/// Rewrites the PE optional header's `Subsystem` field from
/// `IMAGE_SUBSYSTEM_WINDOWS_CUI` (3, console) to
/// `IMAGE_SUBSYSTEM_WINDOWS_GUI` (2, windowed). Used during the
/// Windows export fuse step so end users running an exported game
/// don't get a console pop-up, while the engine's CLI binary stays
/// console-subsystem at the source level (so `nekomata run` etc. print
/// to the terminal on Windows).
///
/// PE layout cribbed from the Microsoft "PE Format" spec:
/// `e_lfanew` at DOS offset 0x3C points at the PE signature; after
/// the 4-byte signature and the 20-byte COFF File Header comes the
/// Optional Header, whose Subsystem field sits at offset 0x44 for
/// both PE32 and PE32+ images.
fn patch_windows_subsystem_to_gui(path: &Path) -> Result<()> {
    let mut bytes = std::fs::read(path)
        .map_err(|e| Error::Cli(format!("reading {} for PE patch: {e}", path.display())))?;
    if bytes.len() < 0x40 || &bytes[0..2] != b"MZ" {
        return Err(Error::Cli(format!(
            "{} is not a PE file (missing MZ header)",
            path.display()
        )));
    }
    let pe_offset = u32::from_le_bytes(
        bytes[0x3C..0x40]
            .try_into()
            .expect("4-byte slice at 0x3C is always convertible"),
    ) as usize;
    if bytes.len() < pe_offset + 4 || &bytes[pe_offset..pe_offset + 4] != b"PE\0\0" {
        return Err(Error::Cli(format!(
            "{} missing PE signature at offset {pe_offset:#x}",
            path.display()
        )));
    }
    let subsystem_offset = pe_offset + 4 + 20 + 0x44;
    if bytes.len() < subsystem_offset + 2 {
        return Err(Error::Cli(format!(
            "{} truncated before PE Optional Header subsystem field",
            path.display()
        )));
    }
    bytes[subsystem_offset] = 0x02;
    bytes[subsystem_offset + 1] = 0x00;
    std::fs::write(path, &bytes)
        .map_err(|e| Error::Cli(format!("writing {} after PE patch: {e}", path.display())))?;
    Ok(())
}

fn write_bundle(bundle: &Bundle, out_path: &Path) -> Result<()> {
    bundle
        .write_to_path(out_path)
        .map_err(|e| Error::Cli(format!("writing bundle to {}: {e}", out_path.display())))?;
    crate::msg::info!(
        "wrote {} ({} file(s), {} bytes)",
        out_path.display(),
        bundle.file_count(),
        bundle.total_bytes(),
    );
    Ok(())
}

fn stage_file(src: &Path, dst: &Path) -> Result<()> {
    std::fs::copy(src, dst).map_err(|e| {
        Error::Cli(format!(
            "staging {}: {e}",
            dst.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("<unknown>")
        ))
    })?;
    Ok(())
}

/// Takes the web shell's HTML, substitutes the canvas backing-store
/// dims to match `_config().game_width / game_height`, puts the
/// game's display name in `<title>`, and writes the result to `dst`.
/// The attrs are only the starting backing store: at runtime the engine
/// resizes it to the canvas's CSS box and letterboxes inside it, so a
/// single replacement of `width="640" height="360"` (the engine
/// default's 2x backing store) is enough. Custom shells that don't include the
/// default attrs or `<title>Nekomata</title>` pass through unchanged;
/// users running their own HTML are expected to manage their own
/// markup.
fn stage_web_shell(
    html: &str,
    dst: &Path,
    res: crate::config::Resolution,
    display_name: &str,
) -> Result<()> {
    let (cw, ch) = web_canvas_dims(res);
    let rendered = html
        .replace(
            r#"width="640" height="360""#,
            &format!(r#"width="{cw}" height="{ch}""#),
        )
        .replace(
            "<title>Nekomata</title>",
            &format!("<title>{}</title>", escape_html_text(display_name)),
        );
    std::fs::write(dst, rendered)
        .map_err(|e| Error::Cli(format!("writing {}: {e}", dst.display())))?;
    Ok(())
}

/// Escapes `&`, `<` and `>` so a game name is safe as HTML text.
fn escape_html_text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Canvas backing-store dimensions for a given game resolution. Mirrors
/// the native window-scale rule: 2x for default-and-smaller games (so
/// a 320x180 game ships a 640x360 canvas, the size we've been
/// shipping), 1x for anything bigger so the shell doesn't push past
/// reasonable embed sizes.
fn web_canvas_dims(res: crate::config::Resolution) -> (i32, i32) {
    let scale = if res.w.max(res.h) > crate::config::Resolution::DEFAULT.w * 2.0 {
        1.0
    } else {
        2.0
    };
    ((res.w * scale) as i32, (res.h * scale) as i32)
}

fn ensure_parent(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| Error::Cli(format!("creating output dir {}: {e}", parent.display())))?;
    }
    Ok(())
}

fn target_produces_web(target: ExportTarget) -> bool {
    matches!(target, ExportTarget::All | ExportTarget::Web)
}

/// Maps the CLI export-target enum to the template-module enum. Returns
/// `None` for targets that don't use templates (`all`, `bundle`).
fn template_target_for(target: ExportTarget) -> Option<templates::Target> {
    match target {
        ExportTarget::Linux => Some(templates::Target::Linux),
        ExportTarget::LinuxAarch64 => Some(templates::Target::LinuxAarch64),
        ExportTarget::Macos => Some(templates::Target::Macos),
        ExportTarget::Windows => Some(templates::Target::Windows),
        ExportTarget::Web => Some(templates::Target::Wasm),
        _ => None,
    }
}

/// Picks the web export's shell.html source: the explicit `--web-shell`
/// flag wins, then a sibling `shell.html` next to the script, otherwise
/// None (the template's shell is used, or the engine's own when it has none).
fn resolve_web_shell_override(script_path: &Path, flag: Option<&str>) -> Result<Option<PathBuf>> {
    if let Some(p) = flag {
        let path = PathBuf::from(p);
        if !path.is_file() {
            return Err(Error::Cli(format!(
                "--web-shell file not found: {}",
                path.display()
            )));
        }
        return Ok(Some(path));
    }
    let auto = script_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("shell.html");
    Ok(auto.is_file().then_some(auto))
}

/// Path-derived name hint: parent directory when the script is
/// `main.lua` (so `examples/spr/main.lua` -> `spr`), file stem
/// otherwise (`examples/snake.lua` -> `snake`). Used as fallback
/// for `ProjectName` and as input to `GameId` resolution.
fn path_name_hint(script_path: &Path) -> &str {
    let stem = script_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("game");
    if stem == "main" {
        script_path
            .parent()
            .and_then(|parent| parent.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or(stem)
    } else {
        stem
    }
}

fn default_output_path(
    project_name: &crate::project_name::ProjectName,
    target: ExportTarget,
) -> PathBuf {
    let slug = project_name.slug();
    match target {
        // Project-agnostic so one gitignore entry covers any game.
        ExportTarget::All => PathBuf::from("export"),
        ExportTarget::Bundle => PathBuf::from(format!("{slug}.neko")),
        ExportTarget::Linux => PathBuf::from(format!("{slug}-linux.zip")),
        ExportTarget::LinuxAarch64 => PathBuf::from(format!("{slug}-linux-aarch64.zip")),
        ExportTarget::Macos => PathBuf::from(format!("{slug}-macos.zip")),
        ExportTarget::Windows => PathBuf::from(format!("{slug}-windows.zip")),
        ExportTarget::Web => PathBuf::from(format!("{slug}-web.zip")),
        ExportTarget::Android => PathBuf::from(format!("{slug}-android.apk")),
        ExportTarget::Host => PathBuf::from(format!("{slug}-{}.zip", host_platform_string())),
    }
}

fn host_platform_string() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

fn host_packaging_target() -> templates::Target {
    if cfg!(target_os = "macos") {
        templates::Target::Macos
    } else if cfg!(target_os = "windows") {
        templates::Target::Windows
    } else {
        // Flat-binary-in-a-zip layout, also right for FreeBSD etc.
        templates::Target::Linux
    }
}

fn staged_exe_name(slug: &str, target: templates::Target) -> String {
    if target.is_windows() {
        format!("{slug}.exe")
    } else {
        slug.to_owned()
    }
}

/// Where in `stage` the fused binary should land. macOS gets the
/// `<display>.app/Contents/MacOS/<slug>` layout (with Info.plist +
/// PkgInfo + optional `Resources/AppIcon.icns` written as side
/// effects, plus `Resources/LICENSES/`); other native targets stay flat
/// at the stage root.
fn staged_binary_path(
    stage: &Path,
    project_name: &crate::project_name::ProjectName,
    target: templates::Target,
    bundle_id: &str,
    icns_bytes: Option<&[u8]>,
) -> Result<PathBuf> {
    match target {
        templates::Target::Macos => {
            let exe = macos_app::stage_app_layout(
                stage,
                project_name.display(),
                project_name.slug(),
                bundle_id,
                icns_bytes,
            )?;
            // A `.app` is often shipped on its own (dmg, store upload),
            // leaving the zip-root `LICENSES/` behind, so the notices
            // also travel inside the bundle. `Resources/` is the only
            // spot that keeps a later `codesign` happy.
            let contents = exe
                .parent()
                .and_then(Path::parent)
                .expect("stage_app_layout returns <app>/Contents/MacOS/<exe>");
            write_license_notices(&contents.join("Resources"))?;
            Ok(exe)
        }
        _ => Ok(stage.join(staged_exe_name(project_name.slug(), target))),
    }
}

/// Picks a local filename for a downloaded template, preserving the URL's
/// extension so `templates::extract` can dispatch by suffix. Falls back
/// to a generic name when the URL has no usable basename.
fn archive_name_from_url(url: &str) -> String {
    let trimmed = url.split(['?', '#']).next().unwrap_or(url);
    let last = trimmed.rsplit('/').next().unwrap_or("");
    if last.ends_with(".tar.gz") || last.ends_with(".tgz") || last.ends_with(".zip") {
        last.to_owned()
    } else {
        "template.tar.gz".to_owned()
    }
}

/// License notices every export ships, as `(file name, text)`. Embedded
/// at compile time because a fused or templated runtime has no repo
/// checkout next to it. The engine is `MIT OR Apache-2.0` (ADR 0006) and
/// both licenses require their notice to travel with every binary.
/// `THIRD_PARTY_LICENSES.md` is whatever is committed; it is regenerated
/// at release prep (`just licenses`), so release builds ship current notices.
const LICENSE_NOTICES: [(&str, &str); 3] = [
    ("LICENSE-MIT", include_str!("../LICENSE-MIT")),
    ("LICENSE-APACHE", include_str!("../LICENSE-APACHE")),
    (
        "THIRD_PARTY_LICENSES.md",
        include_str!("../THIRD_PARTY_LICENSES.md"),
    ),
];

/// Writes the license notices into `stage/LICENSES/` and zips the
/// stage to `out_path`. Every export target funnels through here, so
/// none can ship without the notices.
fn package_stage(stage: &Path, out_path: &Path) -> Result<()> {
    write_license_notices(stage)?;
    ensure_parent(out_path)?;
    zip_dir(stage, out_path)
}

/// Writes the license notices into `parent/LICENSES/`.
pub(crate) fn write_license_notices(parent: &Path) -> Result<()> {
    let dir = parent.join("LICENSES");
    std::fs::create_dir_all(&dir)
        .map_err(|e| Error::Cli(format!("creating {}: {e}", dir.display())))?;
    for (name, text) in LICENSE_NOTICES {
        let path = dir.join(name);
        std::fs::write(&path, text)
            .map_err(|e| Error::Cli(format!("writing {}: {e}", path.display())))?;
    }
    Ok(())
}

/// Zips every file under `src_dir` into `out_zip`. Preserves the unix
/// executable bit so a fused binary stays runnable after unzip.
fn zip_dir(src_dir: &Path, out_zip: &Path) -> Result<()> {
    let f = std::fs::File::create(out_zip)
        .map_err(|e| Error::Cli(format!("creating {}: {e}", out_zip.display())))?;
    let mut w = zip::ZipWriter::new(f);
    walk_into_zip(src_dir, src_dir, &mut w)?;
    w.finish()
        .map_err(|e| Error::Cli(format!("finalizing {}: {e}", out_zip.display())))?;
    Ok(())
}

fn walk_into_zip(root: &Path, dir: &Path, w: &mut zip::ZipWriter<std::fs::File>) -> Result<()> {
    for entry in std::fs::read_dir(dir)
        .map_err(|e| Error::Cli(format!("read_dir {}: {e}", dir.display())))?
    {
        let entry = entry.map_err(|e| Error::Cli(format!("read_dir entry: {e}")))?;
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .map_err(|e| Error::Cli(format!("strip_prefix: {e}")))?
            .to_string_lossy()
            .replace('\\', "/");
        if path.is_dir() {
            walk_into_zip(root, &path, w)?;
        } else {
            let mode = exec_mode_of(&path);
            let mut opts: zip::write::SimpleFileOptions =
                zip::write::SimpleFileOptions::default().unix_permissions(mode);
            if let Some(dt) = entry_modified_time(&path) {
                opts = opts.last_modified_time(dt);
            }
            w.start_file(&rel, opts)
                .map_err(|e| Error::Cli(format!("zip start_file {rel}: {e}")))?;
            let mut f = std::fs::File::open(&path)
                .map_err(|e| Error::Cli(format!("open {}: {e}", path.display())))?;
            std::io::copy(&mut f, w).map_err(|e| Error::Cli(format!("zip copy {rel}: {e}")))?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn exec_mode_of(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .map(|m| m.permissions().mode() & 0o7777)
        .unwrap_or(0o644)
}

#[cfg(not(unix))]
fn exec_mode_of(_path: &Path) -> u32 {
    0o644
}

/// Source mtime as a zip-format timestamp. Without this, zip entries
/// default to the DOS epoch (1980-01-01) and unzip shows a 40+-year-old
/// timestamp. Best-effort: any failure falls through to that default.
fn entry_modified_time(path: &Path) -> Option<zip::DateTime> {
    let mtime = std::fs::metadata(path).ok()?.modified().ok()?;
    let odt = time::OffsetDateTime::from(mtime);
    let pdt = time::PrimitiveDateTime::new(odt.date(), odt.time());
    zip::DateTime::try_from(pdt).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    /// Builds a minimal byte buffer that's just-enough-PE for
    /// `patch_windows_subsystem_to_gui` to traverse: DOS header with
    /// `e_lfanew` pointing at the PE signature, COFF File Header,
    /// and an Optional Header padded out past the subsystem field.
    fn build_minimal_pe_with_subsystem(value: u16) -> (Vec<u8>, usize) {
        let pe_offset: usize = 0x80;
        let mut bytes = vec![0u8; pe_offset + 4 + 20 + 0x46];
        bytes[0] = b'M';
        bytes[1] = b'Z';
        bytes[0x3C..0x40].copy_from_slice(&(pe_offset as u32).to_le_bytes());
        bytes[pe_offset..pe_offset + 4].copy_from_slice(b"PE\0\0");
        let subsystem_offset = pe_offset + 4 + 20 + 0x44;
        bytes[subsystem_offset..subsystem_offset + 2].copy_from_slice(&value.to_le_bytes());
        (bytes, subsystem_offset)
    }

    #[test]
    fn patch_windows_subsystem_to_gui_flips_subsystem_byte() {
        let dir = tempdir().unwrap();
        let exe = dir.path().join("fake.exe");
        let (bytes, subsystem_offset) = build_minimal_pe_with_subsystem(3);
        std::fs::write(&exe, &bytes).unwrap();
        patch_windows_subsystem_to_gui(&exe).unwrap();
        let patched = std::fs::read(&exe).unwrap();
        assert_eq!(patched[subsystem_offset], 0x02);
        assert_eq!(patched[subsystem_offset + 1], 0x00);
        // No other bytes touched.
        for (i, (a, b)) in bytes.iter().zip(patched.iter()).enumerate() {
            if i == subsystem_offset || i == subsystem_offset + 1 {
                continue;
            }
            assert_eq!(a, b, "byte {i} unexpectedly changed");
        }
    }

    #[test]
    fn patch_windows_subsystem_rejects_non_pe_files() {
        let dir = tempdir().unwrap();
        let f = dir.path().join("not_a_pe");
        std::fs::write(&f, b"this is just text, not a PE binary").unwrap();
        let err = patch_windows_subsystem_to_gui(&f).unwrap_err();
        assert!(format!("{err}").contains("MZ"), "got: {err}");
    }

    #[test]
    fn patch_windows_subsystem_rejects_truncated_pe() {
        let dir = tempdir().unwrap();
        let f = dir.path().join("truncated.exe");
        // Has MZ + e_lfanew but the file ends before the PE signature.
        let mut bytes = vec![0u8; 0x40];
        bytes[0] = b'M';
        bytes[1] = b'Z';
        bytes[0x3C..0x40].copy_from_slice(&0x100u32.to_le_bytes());
        std::fs::write(&f, &bytes).unwrap();
        let err = patch_windows_subsystem_to_gui(&f).unwrap_err();
        assert!(format!("{err}").contains("PE signature"), "got: {err}");
    }

    #[test]
    fn web_shell_override_uses_explicit_flag_when_given() {
        let dir = tempdir().unwrap();
        let custom = dir.path().join("custom.html");
        std::fs::write(&custom, b"<!doctype html>").unwrap();
        let script = dir.path().join("main.lua");
        std::fs::write(&script, b"-- game").unwrap();
        let resolved = resolve_web_shell_override(&script, Some(custom.to_str().unwrap())).unwrap();
        assert_eq!(resolved.as_deref(), Some(custom.as_path()));
    }

    #[test]
    fn web_shell_override_errors_when_explicit_flag_points_at_missing_file() {
        let dir = tempdir().unwrap();
        let script = dir.path().join("main.lua");
        std::fs::write(&script, b"-- game").unwrap();
        let err =
            resolve_web_shell_override(&script, Some("/nope/does-not-exist.html")).unwrap_err();
        match err {
            Error::Cli(msg) => assert!(msg.contains("--web-shell"), "got: {msg}"),
            _ => panic!("expected Cli error"),
        }
    }

    #[test]
    fn web_shell_override_auto_picks_up_sibling_shell_html() {
        let dir = tempdir().unwrap();
        let auto = dir.path().join("shell.html");
        std::fs::write(&auto, b"<!doctype html>").unwrap();
        let script = dir.path().join("main.lua");
        std::fs::write(&script, b"-- game").unwrap();
        let resolved = resolve_web_shell_override(&script, None).unwrap();
        assert_eq!(resolved.as_deref(), Some(auto.as_path()));
    }

    #[test]
    fn web_shell_override_returns_none_when_no_flag_and_no_sibling() {
        let dir = tempdir().unwrap();
        let script = dir.path().join("main.lua");
        std::fs::write(&script, b"-- game").unwrap();
        let resolved = resolve_web_shell_override(&script, None).unwrap();
        assert!(resolved.is_none());
    }

    #[test]
    fn web_canvas_dims_doubles_default_size() {
        let (w, h) = web_canvas_dims(crate::config::Resolution::DEFAULT);
        assert_eq!((w, h), (640, 360));
    }

    #[test]
    fn web_canvas_dims_doubles_at_or_below_threshold() {
        let r = crate::config::Resolution { w: 640.0, h: 360.0 };
        assert_eq!(web_canvas_dims(r), (1280, 720));
        let r = crate::config::Resolution { w: 180.0, h: 320.0 };
        assert_eq!(web_canvas_dims(r), (360, 640));
        let r = crate::config::Resolution { w: 160.0, h: 90.0 };
        assert_eq!(web_canvas_dims(r), (320, 180));
    }

    #[test]
    fn web_canvas_dims_passes_through_above_threshold() {
        let r = crate::config::Resolution { w: 800.0, h: 450.0 };
        assert_eq!(web_canvas_dims(r), (800, 450));
        let r = crate::config::Resolution {
            w: 1280.0,
            h: 720.0,
        };
        assert_eq!(web_canvas_dims(r), (1280, 720));
    }

    #[test]
    fn stage_web_shell_substitutes_canvas_dims() {
        let dir = tempdir().unwrap();
        let dst = dir.path().join("index.html");
        let html = r#"<canvas id="canvas" width="640" height="360"></canvas>"#;
        let r = crate::config::Resolution { w: 480.0, h: 270.0 };
        stage_web_shell(html, &dst, r, "My Game").unwrap();
        let written = std::fs::read_to_string(&dst).unwrap();
        assert!(
            written.contains(r#"width="960" height="540""#),
            "got: {written}"
        );
        assert!(
            !written.contains(r#"width="640" height="360""#),
            "old dims should be gone: {written}"
        );
    }

    #[test]
    fn stage_web_shell_substitutes_title_with_game_name() {
        let dir = tempdir().unwrap();
        let dst = dir.path().join("index.html");
        let html = r#"<!doctype html><html><head><title>Nekomata</title></head></html>"#;
        stage_web_shell(html, &dst, crate::config::Resolution::DEFAULT, "Snake").unwrap();
        let written = std::fs::read_to_string(&dst).unwrap();
        assert!(written.contains("<title>Snake</title>"), "got: {written}");
        assert!(
            !written.contains("<title>Nekomata</title>"),
            "got: {written}"
        );
    }

    #[test]
    fn stage_web_shell_escapes_html_in_game_name() {
        let dir = tempdir().unwrap();
        let dst = dir.path().join("index.html");
        let html = "<title>Nekomata</title>";
        stage_web_shell(
            html,
            &dst,
            crate::config::Resolution::DEFAULT,
            "Cats & Dogs </title><script>",
        )
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(&dst).unwrap(),
            "<title>Cats &amp; Dogs &lt;/title&gt;&lt;script&gt;</title>"
        );
    }

    #[test]
    fn stage_web_shell_passes_through_custom_shell_without_default_dims_or_title() {
        // A user shell that doesn't include the default canvas dims or
        // the default `<title>Nekomata</title>` should be written
        // verbatim. Users running their own HTML are responsible for
        // their markup.
        let dir = tempdir().unwrap();
        let dst = dir.path().join("index.html");
        let original =
            r#"<canvas id="canvas" width="800" height="450"></canvas><title>Custom</title>"#;
        let r = crate::config::Resolution::DEFAULT;
        stage_web_shell(original, &dst, r, "My Game").unwrap();
        assert_eq!(std::fs::read_to_string(&dst).unwrap(), original);
    }

    #[test]
    fn target_produces_web_table() {
        assert!(target_produces_web(ExportTarget::All));
        assert!(target_produces_web(ExportTarget::Web));
        assert!(!target_produces_web(ExportTarget::Bundle));
        assert!(!target_produces_web(ExportTarget::Linux));
        assert!(!target_produces_web(ExportTarget::LinuxAarch64));
        assert!(!target_produces_web(ExportTarget::Macos));
        assert!(!target_produces_web(ExportTarget::Windows));
        assert!(!target_produces_web(ExportTarget::Host));
        assert!(!target_produces_web(ExportTarget::Android));
    }

    #[test]
    fn host_platform_string_matches_env() {
        let s = host_platform_string();
        assert!(s.contains('-'), "expected <os>-<arch>, got {s}");
        assert!(s.starts_with(std::env::consts::OS));
        assert!(s.ends_with(std::env::consts::ARCH));
    }

    #[test]
    fn path_name_hint_uses_parent_for_main_lua() {
        let p = Path::new("examples/snake/main.lua");
        assert_eq!(path_name_hint(p), "snake");
    }

    #[test]
    fn path_name_hint_uses_stem_for_flat_script() {
        let p = Path::new("examples/hello.lua");
        assert_eq!(path_name_hint(p), "hello");
    }

    #[test]
    fn archive_name_from_url_preserves_known_extensions() {
        assert_eq!(
            archive_name_from_url("https://x.test/v1/nekomata-1.0-linux-x86_64.tar.gz"),
            "nekomata-1.0-linux-x86_64.tar.gz"
        );
        assert_eq!(
            archive_name_from_url("https://x.test/v1/nekomata-1.0-windows-x86_64.zip"),
            "nekomata-1.0-windows-x86_64.zip"
        );
    }

    #[test]
    fn archive_name_from_url_falls_back_when_unrecognized() {
        assert_eq!(
            archive_name_from_url("https://x.test/blob"),
            "template.tar.gz"
        );
    }

    fn test_opts(template_source: &templates::Source) -> Opts<'_> {
        Opts {
            template_source,
            local_runtimes: &[],
            template_path: None,
            template_url: None,
            no_cache: false,
            web_shell_override: None,
            bundle_id: "com.example.test",
            icns_bytes: None,
            resolution: crate::config::Resolution::default(),
            android_signer: None,
            config: Box::leak(Box::default()),
            script_path: Path::new("main.lua"),
        }
    }

    fn zip_entry(zip_path: &Path, name: &str) -> Option<String> {
        let f = std::fs::File::open(zip_path).unwrap();
        let mut archive = zip::ZipArchive::new(f).unwrap();
        let mut entry = archive.by_name(name).ok()?;
        let mut s = String::new();
        std::io::Read::read_to_string(&mut entry, &mut s).unwrap();
        Some(s)
    }

    fn assert_licenses_in(zip_path: &Path) {
        assert_licenses_under(zip_path, "LICENSES");
    }

    fn assert_licenses_under(zip_path: &Path, dir: &str) {
        let mit = zip_entry(zip_path, &format!("{dir}/LICENSE-MIT")).expect("LICENSE-MIT in zip");
        assert!(mit.contains("MIT License"), "{mit}");
        let apache =
            zip_entry(zip_path, &format!("{dir}/LICENSE-APACHE")).expect("LICENSE-APACHE in zip");
        assert!(apache.contains("Apache License"), "{apache}");
        let third = zip_entry(zip_path, &format!("{dir}/THIRD_PARTY_LICENSES.md"))
            .expect("THIRD_PARTY_LICENSES.md in zip");
        assert!(
            third.contains("mlua"),
            "third-party notices should list mlua"
        );
    }

    fn export_with_fake_runtime(target: templates::Target, files: &[&str]) -> tempfile::TempDir {
        let dir = tempdir().unwrap();
        let runtime = dir.path().join("runtime");
        std::fs::create_dir_all(&runtime).unwrap();
        for f in files {
            std::fs::write(runtime.join(f), b"fake runtime").unwrap();
        }
        let mut bundle = Bundle::new();
        bundle.insert("main.lua", b"function _draw() end".to_vec());
        let name = crate::project_name::ProjectName::resolve(Some("License Test"), None);
        let out = dir.path().join("out.zip");
        let source = offline_source(&dir.path().join("cache"));
        export_from_runtime_dir(&bundle, &name, &runtime, target, &test_opts(&source), &out)
            .unwrap();
        dir
    }

    #[test]
    fn native_export_zip_ships_license_notices() {
        let dir = export_with_fake_runtime(templates::Target::Linux, &["nekomata"]);
        assert_licenses_in(&dir.path().join("out.zip"));
    }

    #[test]
    fn web_export_zip_ships_license_notices() {
        let dir = export_with_fake_runtime(
            templates::Target::Wasm,
            &["nekomata.js", "nekomata.wasm", "shell.html"],
        );
        assert_licenses_in(&dir.path().join("out.zip"));
    }

    #[test]
    fn macos_export_ships_license_notices_inside_the_app_bundle() {
        let dir = export_with_fake_runtime(templates::Target::Macos, &["nekomata"]);
        let out = dir.path().join("out.zip");
        assert_licenses_in(&out);
        assert_licenses_under(&out, "License Test.app/Contents/Resources/LICENSES");
    }

    /// A one-file project to export, in `dir`.
    fn hello_project(dir: &Path) -> String {
        let script = dir.join("main.lua");
        std::fs::write(&script, "function _draw() end").unwrap();
        script.to_string_lossy().into_owned()
    }

    /// Runs an export with `keystore` from a project whose template is
    /// missing, expecting it to fail.
    fn export_err(target: ExportTarget, out: &Path, keystore: AndroidKeystore) -> String {
        let dir = tempdir().unwrap();
        let script = hello_project(dir.path());
        let missing_template = dir.path().join("no-template");
        match run(
            &script,
            Some(out.to_str().unwrap()),
            target,
            Some(missing_template.to_str().unwrap()),
            None,
            false,
            None,
            Some(keystore),
        ) {
            Ok(()) => panic!("expected the export to fail"),
            Err(e) => e.to_string(),
        }
    }

    /// Templates from an empty cache under `cache` and a base URL that
    /// refuses connections, so any download fails.
    fn offline_source(cache: &Path) -> templates::Source {
        templates::Source {
            cache_root: cache.to_path_buf(),
            base_url: "http://127.0.0.1:1".into(),
            version: "9.9.9".into(),
        }
    }

    fn hello_bundle() -> Bundle {
        let mut bundle = Bundle::new();
        bundle.insert("main.lua", b"function _draw() end".to_vec());
        bundle
    }

    /// A cached Android template for `version`, with the SDK's API 34 jar.
    fn cache_android_template(cache: &Path, version: &str, jar: &Path) {
        let dir = cache.join("templates").join(version).join("android");
        for abi in ["arm64-v8a", "x86_64"] {
            std::fs::create_dir_all(dir.join("lib").join(abi)).unwrap();
            std::fs::write(
                dir.join("lib").join(abi).join("libnekomata.so"),
                b"\x7fELF fake",
            )
            .unwrap();
        }
        std::fs::create_dir_all(dir.join("framework")).unwrap();
        std::fs::copy(jar, dir.join("framework/android.jar")).unwrap();
    }

    fn cache_web_template(cache: &Path, version: &str) {
        let dir = cache.join("templates").join(version).join("web");
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["nekomata.js", "nekomata.wasm", "shell.html"] {
            std::fs::write(dir.join(f), b"fake runtime").unwrap();
        }
    }

    /// Exports a small web game from the template in `runtime` and returns
    /// the page in the zip.
    fn exported_page(runtime: &Path, web_shell: Option<&Path>) -> String {
        let out_dir = tempdir().unwrap();
        let out = out_dir.path().join("out.zip");
        let source = offline_source(&out_dir.path().join("cache"));
        let name = crate::project_name::ProjectName::resolve(Some("Snake"), None);
        let opts = Opts {
            template_path: Some(runtime.to_str().unwrap()),
            web_shell_override: web_shell,
            resolution: crate::config::Resolution { w: 480.0, h: 270.0 },
            ..test_opts(&source)
        };
        export_one_target(&hello_bundle(), &name, templates::Target::Wasm, &opts, &out).unwrap();
        zip_entry(&out, "index.html").expect("index.html in zip")
    }

    /// A folder with the web runtime's files and no `shell.html`, as a
    /// local web build leaves it.
    fn web_build_without_a_shell() -> tempfile::TempDir {
        let dir = tempdir().unwrap();
        for f in ["nekomata.js", "nekomata.wasm"] {
            std::fs::write(dir.path().join(f), b"fake runtime").unwrap();
        }
        dir
    }

    #[test]
    fn a_web_template_without_a_shell_exports_with_the_engines_page() {
        let runtime = web_build_without_a_shell();
        let page = exported_page(runtime.path(), None);
        assert!(page.contains("Click to play"), "got: {page}");
        assert!(page.contains("<title>Snake</title>"), "got: {page}");
        assert!(page.contains(r#"width="960" height="540""#), "got: {page}");
    }

    #[test]
    fn a_web_templates_own_shell_wins_over_the_engines_page() {
        let runtime = web_build_without_a_shell();
        std::fs::write(runtime.path().join("shell.html"), "the template's page").unwrap();
        assert_eq!(exported_page(runtime.path(), None), "the template's page");
    }

    #[test]
    fn a_chosen_web_shell_works_with_a_template_without_one() {
        let runtime = web_build_without_a_shell();
        let custom = runtime.path().join("custom.html");
        std::fs::write(&custom, "my page").unwrap();
        assert_eq!(exported_page(runtime.path(), Some(&custom)), "my page");
    }

    /// An offline source for an engine between releases.
    fn dev_source(cache: &Path) -> templates::Source {
        templates::Source {
            version: "9.9.9-dev".into(),
            ..offline_source(cache)
        }
    }

    /// Exports a small web game from `source`'s cache and returns the
    /// runtime's JS in the zip.
    fn exported_js_from_cache(source: &templates::Source) -> Result<String> {
        let out_dir = tempdir().unwrap();
        let out = out_dir.path().join("out.zip");
        let name = crate::project_name::ProjectName::resolve(Some("Snake"), None);
        export_one_target(
            &hello_bundle(),
            &name,
            templates::Target::Wasm,
            &test_opts(source),
            &out,
        )?;
        Ok(zip_entry(&out, "nekomata.js").expect("nekomata.js in zip"))
    }

    #[test]
    fn an_added_web_template_exports_without_a_download() {
        let cache = tempdir().unwrap();
        let source = dev_source(cache.path());
        assert!(exported_js_from_cache(&source).is_err(), "nothing cached");
        source.add_web(web_build_without_a_shell().path()).unwrap();
        assert_eq!(exported_js_from_cache(&source).unwrap(), "fake runtime");
    }

    #[test]
    fn adding_a_web_template_replaces_the_earlier_one_completely() {
        let cache = tempdir().unwrap();
        let source = dev_source(cache.path());
        let first = web_build_without_a_shell();
        std::fs::write(first.path().join("shell.html"), "first page").unwrap();
        source.add_web(first.path()).unwrap();
        let second = web_build_without_a_shell();
        std::fs::write(second.path().join("nekomata.js"), "second").unwrap();
        let dir = source.add_web(second.path()).unwrap();
        assert_eq!(exported_js_from_cache(&source).unwrap(), "second");
        assert!(!dir.join("shell.html").exists());
    }

    #[test]
    fn adding_a_web_template_copies_only_the_templates_files() {
        let cache = tempdir().unwrap();
        let build = web_build_without_a_shell();
        std::fs::write(build.path().join("shell.html"), "page").unwrap();
        std::fs::write(build.path().join("libnekomata.rlib"), "not for the cache").unwrap();
        std::fs::create_dir(build.path().join("deps")).unwrap();
        let dir = dev_source(cache.path()).add_web(build.path()).unwrap();
        let mut files: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .collect();
        files.sort();
        assert_eq!(files, ["nekomata.js", "nekomata.wasm", "shell.html"]);
    }

    #[test]
    fn adding_an_incomplete_web_template_names_the_file_and_keeps_the_earlier_one() {
        let cache = tempdir().unwrap();
        let source = dev_source(cache.path());
        source.add_web(web_build_without_a_shell().path()).unwrap();
        for missing in ["nekomata.js", "nekomata.wasm"] {
            let broken = web_build_without_a_shell();
            // An older build below doesn't fill in for it.
            let old_build = broken.path().join("build/out");
            std::fs::create_dir_all(&old_build).unwrap();
            std::fs::rename(broken.path().join(missing), old_build.join(missing)).unwrap();
            let err = source.add_web(broken.path()).unwrap_err().to_string();
            assert!(err.contains(missing), "got: {err}");
            assert_eq!(exported_js_from_cache(&source).unwrap(), "fake runtime");
        }
    }

    #[test]
    fn only_a_dev_version_accepts_an_added_web_template() {
        let cache = tempdir().unwrap();
        for version in ["9.9.9", "9.9.9-rc.1"] {
            let source = templates::Source {
                version: version.into(),
                ..offline_source(cache.path())
            };
            let err = source
                .add_web(web_build_without_a_shell().path())
                .unwrap_err()
                .to_string();
            assert!(err.contains(version), "got: {err}");
            assert!(exported_js_from_cache(&source).is_err());
        }
    }

    #[test]
    fn an_added_web_template_is_listed_and_cleared() {
        let cache = tempdir().unwrap();
        let root = cache.path().join("templates");
        dev_source(cache.path())
            .add_web(web_build_without_a_shell().path())
            .unwrap();
        let listed = templates::cached_templates(&root).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].version, "9.9.9-dev");
        assert_eq!(listed[0].target, "web");
        templates::clear_cache(&root).unwrap();
        assert!(templates::cached_templates(&root).unwrap().is_empty());
    }

    #[test]
    fn android_export_with_an_unreadable_keystore_fails_before_anything_else() {
        let dir = tempdir().unwrap();
        let out = dir.path().join("game.apk");
        let keystore = dir.path().join("missing.p12");
        let err = export_err(
            ExportTarget::Android,
            &out,
            AndroidKeystore {
                path: keystore.to_str().unwrap(),
                password: Some("s3cret".into()),
            },
        );
        // The keystore's error, not the (also missing) template's.
        assert!(err.contains("missing.p12"), "{err}");
        assert!(!out.exists());
    }

    #[test]
    fn android_keystore_without_the_password_variable_names_it() {
        let dir = tempdir().unwrap();
        let out = dir.path().join("game.apk");
        let err = export_err(
            ExportTarget::Android,
            &out,
            AndroidKeystore {
                path: "release.p12",
                password: None,
            },
        );
        assert!(err.contains("NEKOMATA_ANDROID_KEYSTORE_PASSWORD"), "{err}");
        assert!(!out.exists());
    }

    #[test]
    fn android_keystore_only_applies_to_android_exports() {
        let dir = tempdir().unwrap();
        let err = export_err(
            ExportTarget::Linux,
            &dir.path().join("game.zip"),
            AndroidKeystore {
                path: "release.p12",
                password: Some("s3cret".into()),
            },
        );
        assert!(
            err.contains("--android-keystore only applies to --target {android,all}"),
            "{err}"
        );
    }

    #[test]
    fn android_export_refuses_a_bad_android_config_field() {
        let lua = mlua::Lua::new();
        lua.load(r#"function _config() return { orientation = "sideways" } end"#)
            .exec()
            .unwrap();
        let config = crate::config::Config::read_from_lua(&lua, None);
        let dir = tempdir().unwrap();
        let source = templates::Source {
            cache_root: dir.path().join("cache"),
            base_url: "http://127.0.0.1:1".into(),
            version: "1.4.0".into(),
        };
        let opts = Opts {
            config: &config,
            ..test_opts(&source)
        };
        let name = crate::project_name::ProjectName::resolve(Some("Hello"), None);
        let out = dir.path().join("hello.apk");
        let err = export_android(&hello_bundle(), &name, &opts, &out)
            .unwrap_err()
            .to_string();
        // The field and what it allows, not the (also missing) template.
        assert!(err.contains("orientation"), "{err}");
        assert!(
            err.contains(r#""landscape", "portrait" or "sensor""#),
            "{err}"
        );
        assert!(!out.exists());
    }

    #[test]
    fn android_export_fetches_verifies_and_caches_its_template() {
        let Some(jar) = crate::android_export::tests::sdk_android_jar() else {
            eprintln!("skipped: no API 34 android.jar (set ANDROID_HOME)");
            return;
        };
        use templates::tests::{canned_server, make_tar_gz, sha256_hex};
        let jar_bytes = std::fs::read(&jar).unwrap();
        let payload = make_tar_gz(&[
            ("lib/arm64-v8a/libnekomata.so", b"\x7fELF fake"),
            ("lib/x86_64/libnekomata.so", b"\x7fELF fake"),
            ("framework/android.jar", &jar_bytes),
        ]);
        let sidecar = format!("{}  nekomata-1.4.0-android.tar.gz\n", sha256_hex(&payload));
        let base_url = canned_server(vec![("200 OK", payload), ("200 OK", sidecar.into_bytes())]);
        let dir = tempdir().unwrap();
        let source = templates::Source {
            cache_root: dir.path().join("cache"),
            base_url: base_url.trim_end_matches('/').into(),
            version: "1.4.0".into(),
        };
        let name = crate::project_name::ProjectName::resolve(Some("Hello"), None);
        let out = dir.path().join("hello.apk");
        export_android(&hello_bundle(), &name, &test_opts(&source), &out).unwrap();
        assert!(out.is_file());
        let cached = dir.path().join("cache/templates/1.4.0/android");
        assert!(cached.join("framework/android.jar").is_file());

        // Warm cache: the server is gone, and the export still works.
        let offline = templates::Source {
            base_url: "http://127.0.0.1:1".into(),
            ..source
        };
        let again = dir.path().join("again.apk");
        export_android(&hello_bundle(), &name, &test_opts(&offline), &again).unwrap();
        assert!(again.is_file());
    }

    #[test]
    fn android_export_asks_for_internet_only_when_the_game_declares_network_access() {
        let Some(jar) = crate::android_export::tests::sdk_android_jar() else {
            eprintln!("skipped: no API 34 android.jar (set ANDROID_HOME)");
            return;
        };
        let dir = tempdir().unwrap();
        let cache = dir.path().join("cache");
        cache_android_template(&cache, "9.9.9", &jar);
        let source = offline_source(&cache);
        let name = crate::project_name::ProjectName::resolve(Some("Hello"), None);
        let asks_for_internet = |network| {
            let config = crate::config::Config {
                network,
                ..Default::default()
            };
            let opts = Opts {
                config: &config,
                ..test_opts(&source)
            };
            let apk = dir.path().join("hello.apk");
            export_android(&hello_bundle(), &name, &opts, &apk).unwrap();
            // The compiled manifest keeps its strings as UTF-8 or UTF-16.
            let manifest =
                crate::android_export::tests::apk_entry_bytes(&apk, "AndroidManifest.xml");
            let text: Vec<u8> = manifest.into_iter().filter(|b| *b != 0).collect();
            String::from_utf8_lossy(&text).contains("android.permission.INTERNET")
        };
        assert!(asks_for_internet(true));
        assert!(!asks_for_internet(false));
    }

    #[test]
    fn plain_export_includes_android_when_its_template_is_cached() {
        let Some(jar) = crate::android_export::tests::sdk_android_jar() else {
            eprintln!("skipped: no API 34 android.jar (set ANDROID_HOME)");
            return;
        };
        let dir = tempdir().unwrap();
        let cache = dir.path().join("cache");
        cache_web_template(&cache, "9.9.9");
        cache_android_template(&cache, "9.9.9", &jar);
        let source = offline_source(&cache);
        let name = crate::project_name::ProjectName::resolve(Some("Hello"), None);
        let out = dir.path().join("export");
        let zips = [templates::Target::Wasm];
        export_all(&hello_bundle(), &name, &out, &test_opts(&source), &zips).unwrap();
        assert!(out.join("hello-web.zip").is_file());
        assert!(out.join("hello-android.apk").is_file());
    }

    #[test]
    fn plain_export_without_an_android_template_still_exports_the_rest() {
        let dir = tempdir().unwrap();
        let cache = dir.path().join("cache");
        cache_web_template(&cache, "9.9.9");
        let source = offline_source(&cache);
        let name = crate::project_name::ProjectName::resolve(Some("Hello"), None);
        let out = dir.path().join("export");
        let zips = [templates::Target::Wasm];
        export_all(&hello_bundle(), &name, &out, &test_opts(&source), &zips).unwrap();
        assert!(out.join("hello-web.zip").is_file());
        assert!(out.join("hello.neko").is_file());
        assert!(!out.join("hello-android.apk").exists());
    }

    /// A minimal PE image (enough for the Windows GUI-subsystem patch)
    /// that starts with `marker` after the MZ header.
    fn pe_stub(marker: &[u8]) -> Vec<u8> {
        let mut b = vec![0u8; 0x100];
        b[0..2].copy_from_slice(b"MZ");
        b[2..2 + marker.len()].copy_from_slice(marker);
        b[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        b[0x80..0x84].copy_from_slice(b"PE\0\0");
        b
    }

    fn cache_native_template(cache: &Path, version: &str, target: &str, exe: &str, bytes: &[u8]) {
        let dir = cache.join("templates").join(version).join(target);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(exe), bytes).unwrap();
    }

    fn zip_bytes(zip_path: &Path, name: &str) -> Vec<u8> {
        let f = std::fs::File::open(zip_path).unwrap();
        let mut archive = zip::ZipArchive::new(f).unwrap();
        let mut entry = archive.by_name(name).unwrap();
        let mut out = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut out).unwrap();
        out
    }

    fn config_for(vm: crate::lua_vm::LuaVm) -> &'static crate::config::Config {
        Box::leak(Box::new(crate::config::Config {
            lua_vm: vm,
            ..Default::default()
        }))
    }

    #[test]
    fn a_luajit_game_exports_to_windows_onto_the_luajit_template() {
        use crate::lua_vm::LuaVm;
        let dir = tempdir().unwrap();
        let cache = dir.path().join("cache");
        cache_native_template(
            &cache,
            "9.9.9",
            "windows",
            "nekomata.exe",
            &pe_stub(b"lua55"),
        );
        // Cached under the target's cache id (`windows-x64-luajit`), not
        // its release asset name (`windows-x86_64-luajit`).
        cache_native_template(
            &cache,
            "9.9.9",
            templates::Target::WindowsLuajit.as_str(),
            "nekomata-jit.exe",
            &pe_stub(b"luajit"),
        );
        let source = offline_source(&cache);
        let opts = Opts {
            config: config_for(LuaVm::Luajit),
            ..test_opts(&source)
        };
        let name = crate::project_name::ProjectName::resolve(Some("Hello"), None);
        let out = dir.path().join("hello-windows.zip");
        export_one_target(
            &hello_bundle(),
            &name,
            templates::Target::Windows,
            &opts,
            &out,
        )
        .unwrap();
        assert!(zip_bytes(&out, "hello.exe")[2..].starts_with(b"luajit"));
    }

    #[test]
    fn a_luajit_game_never_falls_back_to_the_lua55_template() {
        use crate::lua_vm::LuaVm;
        let dir = tempdir().unwrap();
        let cache = dir.path().join("cache");
        cache_native_template(
            &cache,
            "9.9.9",
            "windows",
            "nekomata.exe",
            &pe_stub(b"lua55"),
        );
        let source = offline_source(&cache);
        let opts = Opts {
            config: config_for(LuaVm::Luajit),
            ..test_opts(&source)
        };
        let name = crate::project_name::ProjectName::resolve(Some("Hello"), None);
        let out = dir.path().join("hello-windows.zip");
        let err = export_one_target(
            &hello_bundle(),
            &name,
            templates::Target::Windows,
            &opts,
            &out,
        )
        .unwrap_err()
        .to_string();
        // The error names the release asset it couldn't fetch
        // (`windows-x86_64-luajit`), not the cache id.
        let asset = templates::Target::WindowsLuajit.platform_str("9.9.9");
        assert!(err.contains(asset), "{err}");
        assert!(!out.exists());
    }

    #[test]
    fn a_lua55_game_never_fetches_a_luajit_template() {
        use crate::lua_vm::LuaVm;
        let dir = tempdir().unwrap();
        let cache = dir.path().join("cache");
        cache_native_template(
            &cache,
            "9.9.9",
            "windows",
            "nekomata.exe",
            &pe_stub(b"lua55"),
        );
        let source = offline_source(&cache);
        let opts = Opts {
            config: config_for(LuaVm::Lua55),
            ..test_opts(&source)
        };
        let name = crate::project_name::ProjectName::resolve(Some("Hello"), None);
        let out = dir.path().join("hello-windows.zip");
        export_one_target(
            &hello_bundle(),
            &name,
            templates::Target::Windows,
            &opts,
            &out,
        )
        .unwrap();
        assert!(zip_bytes(&out, "hello.exe")[2..].starts_with(b"lua55"));
        let cached: Vec<String> = templates::cached_templates(&cache.join("templates"))
            .unwrap()
            .into_iter()
            .map(|t| t.target)
            .collect();
        assert_eq!(cached, ["windows"]);
    }

    #[test]
    fn a_luajit_game_on_this_machine_fuses_onto_the_local_nekomata_jit() {
        use crate::lua_vm::LuaVm;
        let dir = tempdir().unwrap();
        let lua55 = dir.path().join("nekomata");
        let jit = dir.path().join("nekomata-jit");
        std::fs::write(&lua55, b"lua55 runtime").unwrap();
        std::fs::write(&jit, b"luajit runtime").unwrap();
        let local = [
            (templates::Target::Linux, lua55),
            (templates::Target::LinuxLuajit, jit),
        ];
        // Empty cache, dead base: only the local runtimes can satisfy it.
        let source = offline_source(&dir.path().join("cache"));
        let name = crate::project_name::ProjectName::resolve(Some("Hello"), None);
        for (vm, want) in [
            (LuaVm::Luajit, &b"luajit runtime"[..]),
            (LuaVm::Lua55, &b"lua55 runtime"[..]),
        ] {
            let opts = Opts {
                config: config_for(vm),
                local_runtimes: &local,
                ..test_opts(&source)
            };
            let out = dir.path().join(format!("{vm:?}.zip"));
            export_one_target(
                &hello_bundle(),
                &name,
                templates::Target::Linux,
                &opts,
                &out,
            )
            .unwrap();
            assert!(zip_bytes(&out, "hello").starts_with(want), "{vm:?}");
        }
    }

    #[test]
    fn nekomata_stands_in_for_its_template_and_nekomata_jit_for_the_luajit_one() {
        use crate::lua_vm::LuaVm;
        use templates::Target;
        let (exe, jit) = (PathBuf::from("nekomata"), PathBuf::from("nekomata-jit"));
        assert_eq!(
            local_runtimes_for(
                Some(Target::Linux),
                LuaVm::Lua55,
                exe.clone(),
                Some(jit.clone())
            ),
            [
                (Target::Linux, exe.clone()),
                (Target::LinuxLuajit, jit.clone())
            ]
        );
        assert_eq!(
            local_runtimes_for(Some(Target::Windows), LuaVm::Lua55, exe.clone(), None),
            [(Target::Windows, exe.clone())]
        );
        // No LuaJIT on macOS: a stray nekomata-jit there is ignored.
        assert_eq!(
            local_runtimes_for(Some(Target::Macos), LuaVm::Lua55, exe.clone(), Some(jit)),
            [(Target::Macos, exe.clone())]
        );
        assert!(local_runtimes_for(None, LuaVm::Lua55, exe, None).is_empty());
    }

    #[test]
    fn nekomata_jit_only_stands_in_for_the_luajit_template() {
        use crate::lua_vm::LuaVm;
        use templates::Target;
        let jit = PathBuf::from("nekomata-jit");
        assert_eq!(
            local_runtimes_for(Some(Target::Linux), LuaVm::Luajit, jit.clone(), None),
            [(Target::LinuxLuajit, jit.clone())]
        );
        assert!(local_runtimes_for(Some(Target::Macos), LuaVm::Luajit, jit, None).is_empty());
    }
}

#[cfg(all(test, not(luajit)))]
mod lua55_gate_tests {
    use super::*;
    use tempfile::tempdir;

    /// Exports, as a `.neko` bundle, a game whose `_config()` returns
    /// `config` and whose `_update` assigns to a `for` loop variable
    /// (line 5).
    fn export_loop_assigning_game(config: &str, out: &Path) -> Result<()> {
        let dir = tempdir().unwrap();
        let script = dir.path().join("main.lua");
        std::fs::write(
            &script,
            format!(
                "function _config() return {config} end\n\
                 function _update()\n  \
                 for i = 1, 3 do\n    \
                 if i == 1 then\n      \
                 i = 2\n    \
                 end\n  \
                 end\n\
                 end\n"
            ),
        )
        .unwrap();
        run(
            script.to_str().unwrap(),
            Some(out.to_str().unwrap()),
            ExportTarget::Bundle,
            None,
            None,
            false,
            None,
            None,
        )
    }

    #[test]
    fn refuses_a_luajit_game_that_assigns_to_a_for_loop_variable() {
        let out_dir = tempdir().unwrap();
        let out = out_dir.path().join("game.neko");
        let err = export_loop_assigning_game(r#"{ lua_vm = "luajit" }"#, &out)
            .expect_err("the export should be refused")
            .to_string();
        assert!(err.contains("main.lua:5:"), "{err}");
        assert!(!out.exists(), "nothing ships from a refused export");
    }

    /// A game that never names `lua_vm` is `lua55`, which the gate
    /// doesn't check.
    #[test]
    fn exports_the_same_game_left_on_lua55() {
        let out_dir = tempdir().unwrap();
        let out = out_dir.path().join("game.neko");
        export_loop_assigning_game("{}", &out).unwrap();
        assert!(out.is_file());
    }

    /// A file that never ships doesn't have to compile on Lua 5.5.
    #[test]
    fn exports_a_luajit_game_whose_only_lua55_error_is_in_an_excluded_file() {
        let dir = tempdir().unwrap();
        let export = |config: &str| {
            let script = dir.path().join("main.lua");
            std::fs::write(&script, format!("function _config() return {config} end")).unwrap();
            std::fs::write(
                dir.path().join("tests.lua"),
                "for i = 1, 3 do\n  i = 2\nend\n",
            )
            .unwrap();
            let out = dir.path().join("game.neko");
            run(
                script.to_str().unwrap(),
                Some(out.to_str().unwrap()),
                ExportTarget::Bundle,
                None,
                None,
                false,
                None,
                None,
            )
            .map(|()| Bundle::load_from_path(&out).unwrap())
        };
        let err = export(r#"{ lua_vm = "luajit" }"#)
            .err()
            .expect("tests.lua is checked while it ships")
            .to_string();
        assert!(err.contains("tests.lua:2:"), "{err}");
        let bundle = export(r#"{ lua_vm = "luajit", export_exclude = { "tests.lua" } }"#).unwrap();
        assert_eq!(bundle.names().collect::<Vec<_>>(), ["main.lua"]);
    }
}
