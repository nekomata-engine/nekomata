//! `nekomata export --target android`: packs a runtime template's
//! per-ABI `libnekomata.so` files and the game's bundle into an APK,
//! in-process with the `apk` crate (no Java, Gradle or aapt2).

use crate::android::apk_layout::{
    self, ASSETS_DIR, BUNDLE_ASSET, FRAMEWORK_JAR, LIB_NAME, PARTIAL_ABIS_FILE,
};
use crate::bundle::Bundle;
use crate::config::Orientation;
use crate::{Error, Result};
use std::path::{Path, PathBuf};
use zeroize::{Zeroize, Zeroizing};

/// The ABIs an Android template ships and an export packs: phones, then
/// emulators. `scripts/android_env.sh` lists the same.
pub const ABIS: [apk::Target; 2] = [apk::Target::Arm64V8a, apk::Target::X86_64];

/// Prefix for a game id with a single segment, matching `game_id`'s own
/// `com.nekomata.<name>` fallback.
const SINGLE_SEGMENT_PREFIX: &str = "com.nekomata";

/// The Android package name for a **game id**. The package name is the
/// game id whenever the id is already a valid one. Android wants at least
/// two dot-separated segments, each starting with an ASCII letter and
/// holding only ASCII letters, digits and `_`, which a game id need not
/// be (`com.nekomata.my-game`, `brett_snake`, `com.2026.game`). Such ids
/// are mapped, deterministically, because the package name is also the
/// app's update identity and data folder:
///
/// - empty segments are dropped;
/// - any other character becomes `_`;
/// - a segment that doesn't start with a letter gets an `x` prefix;
/// - a segment that is a Java keyword or literal (`new`, `class`, `true`)
///   gets a `_` suffix;
/// - a single remaining segment gets the `com.nekomata.` prefix.
///
/// Fails only when no segment is left. The mapping can join ids: `my-game`
/// and `my_game` both become `my_game`.
pub fn package_name(game_id: &str) -> Result<String> {
    let segments: Vec<String> = game_id
        .split('.')
        .filter(|s| !s.is_empty())
        .map(|seg| {
            let mapped: String = seg
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            if !mapped.starts_with(|c: char| c.is_ascii_alphabetic()) {
                format!("x{mapped}")
            } else if JAVA_RESERVED.contains(&mapped.as_str()) {
                format!("{mapped}_")
            } else {
                mapped
            }
        })
        .collect();
    match segments.len() {
        0 => Err(Error::Cli(format!(
            "game_id '{game_id}' has no usable Android package segment; \
             set _config().game_id to a reverse-DNS id like com.example.game"
        ))),
        1 => Ok(format!("{SINGLE_SEGMENT_PREFIX}.{}", segments[0])),
        _ => Ok(segments.join(".")),
    }
}

/// Java's keywords and literals, which Android rejects as package
/// segments.
const JAVA_RESERVED: &[&str] = &[
    "abstract",
    "assert",
    "boolean",
    "break",
    "byte",
    "case",
    "catch",
    "char",
    "class",
    "const",
    "continue",
    "default",
    "do",
    "double",
    "else",
    "enum",
    "extends",
    "false",
    "final",
    "finally",
    "float",
    "for",
    "goto",
    "if",
    "implements",
    "import",
    "instanceof",
    "int",
    "interface",
    "long",
    "native",
    "new",
    "null",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "short",
    "static",
    "strictfp",
    "super",
    "switch",
    "synchronized",
    "this",
    "throw",
    "throws",
    "transient",
    "true",
    "try",
    "void",
    "volatile",
    "while",
    "_",
];

/// The warning an export prints when `package` (from [`package_name`])
/// differs from the game id, so the developer learns their id was
/// changed. `None` when it wasn't, or when the id is the engine's own
/// fallback rather than one set in `_config().game_id`: nobody chose it,
/// and asking them to fix it would be noise.
pub fn package_warning(game_id: &str, package: &str, set_in_config: bool) -> Option<String> {
    (set_in_config && package != game_id).then(|| {
        format!(
            "game id '{game_id}' isn't a valid Android package name; the APK uses \
             '{package}'. Set _config().game_id to a reverse-DNS id to choose it"
        )
    })
}

/// What goes into the APK's manifest besides the fixed NativeActivity
/// shape.
pub struct ManifestSpec<'a> {
    /// From [`package_name`].
    pub package: &'a str,
    /// The launcher label: the game's display name.
    pub label: &'a str,
    /// `_config().android_version_code`.
    pub version_code: u32,
    /// `_config().android_version_name`.
    pub version_name: &'a str,
    /// `_config().orientation`.
    pub orientation: Orientation,
    /// `_config().network`: whether the APK asks for `INTERNET`.
    pub network: bool,
}

/// The activity's `android:screenOrientation` for a game's orientation.
fn screen_orientation(orientation: Orientation) -> &'static str {
    match orientation {
        // Either landscape direction, so a phone turned over isn't
        // upside down.
        Orientation::Landscape => "sensorLandscape",
        Orientation::Portrait => "portrait",
        // All four directions, but a player's rotation lock wins.
        Orientation::Sensor => "fullUser",
    }
}

/// The lowest Android the engine runs on: Rust's std calls bionic
/// functions that only exist from API 28.
pub const MIN_SDK: u32 = 28;

/// The target API. API 30+ targets must ship an aligned
/// `resources.arsc`, which the `apk` crate only writes along with icon
/// mipmaps; every export has an icon (the engine's at least), so 30.
/// Google Play wants 35, which needs a newer framework jar than the
/// `apk` crate can read.
const TARGET_SDK: u32 = 30;

/// The binary manifest's source: one NativeActivity (no DEX) that loads
/// `libnekomata.so` and is the launcher entry.
pub fn manifest(spec: &ManifestSpec) -> apk::AndroidManifest {
    use apk::manifest::{Activity, Feature, IntentFilter, MetaData, Permission, Sdk};
    let mut m = apk::AndroidManifest::default();
    m.package = Some(spec.package.to_owned());
    m.version_code = Some(spec.version_code);
    m.version_name = Some(spec.version_name.to_owned());
    m.sdk = Sdk {
        min_sdk_version: Some(MIN_SDK),
        target_sdk_version: Some(TARGET_SDK),
        max_sdk_version: None,
    };
    // What the engine draws with. App stores don't offer the game to a
    // device without it; Android itself installs it all the same.
    m.uses_feature = vec![Feature {
        opengles_version: Some((3, 0)),
        required: Some(true),
        ..Default::default()
    }];
    if spec.network {
        m.uses_permission = vec![Permission {
            name: "android.permission.INTERNET".into(),
            max_sdk_version: None,
        }];
    }
    m.application.label = Some(spec.label.to_owned());
    m.application.has_code = Some(false);
    m.application.activities = vec![Activity {
        name: Some("android.app.NativeActivity".into()),
        // Launcher activities must say so explicitly from API 31.
        exported: Some(true),
        // Handle these in-process instead of restarting the activity,
        // which would tear the session down. A gamepad that connects can
        // change `navigation`, and `keyboard` on some devices.
        config_changes: Some(
            "orientation|screenSize|screenLayout|keyboard|keyboardHidden|navigation|density|uiMode"
                .into(),
        ),
        orientation: Some(screen_orientation(spec.orientation).into()),
        // One instance per task: a launch whose intent differs from the
        // one that started the task (a store's "Open", a shortcut) brings
        // the running game forward instead of stacking a second activity,
        // which would start a second session in the same process.
        launch_mode: Some("singleTask".into()),
        meta_data: vec![MetaData {
            name: "android.app.lib_name".into(),
            value: LIB_NAME.into(),
        }],
        intent_filters: vec![IntentFilter {
            actions: vec!["android.intent.action.MAIN".into()],
            categories: vec!["android.intent.category.LAUNCHER".into()],
            data: vec![],
        }],
        ..Default::default()
    }];
    m
}

/// An Android **runtime template**, unpacked:
///
/// ```text
/// lib/arm64-v8a/libnekomata.so
/// lib/x86_64/libnekomata.so
/// framework/android.jar        (API 34)
/// ```
pub struct Template {
    /// Each ABI's library, in [`ABIS`] order. At least one.
    pub libs: Vec<(apk::Target, PathBuf)>,
    pub framework_jar: PathBuf,
}

impl Template {
    /// Checks the template in `dir` before anything is written: the
    /// files [`Template::find`] wants, each library an ELF file, and a
    /// framework jar the `apk` crate can read.
    pub fn locate(dir: &Path) -> Result<Self> {
        let template = Self::find(dir)?;
        for (target, path) in &template.libs {
            let rel = lib_rel_path(*target);
            let mut magic = [0u8; 4];
            std::fs::File::open(path)
                .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut magic))
                .map_err(|e| Error::Cli(format!("reading template {rel}: {e}")))?;
            if magic != *b"\x7fELF" {
                return Err(Error::Cli(format!(
                    "template {rel} is not an ELF shared library"
                )));
            }
        }
        check_framework_jar(&template.framework_jar)?;
        Ok(template)
    }

    /// Finds the template's files in `dir` without reading them, which
    /// is all the template cache checks. Paths are exact, not searched
    /// for, because every ABI's library has the same file name.
    ///
    /// Every ABI in [`ABIS`] must be there, so a broken template can't
    /// quietly ship an APK that won't install on some devices. A local
    /// build of fewer ABIs says which in [`PARTIAL_ABIS_FILE`].
    pub fn find(dir: &Path) -> Result<Self> {
        let wanted = wanted_abis(dir)?;
        let mut libs = Vec::new();
        let mut missing = Vec::new();
        for target in wanted {
            let path = dir.join(lib_rel_path(target));
            if path.is_file() {
                libs.push((target, path));
            } else {
                missing.push(lib_rel_path(target));
            }
        }
        if !missing.is_empty() {
            return Err(Error::Cli(format!(
                "Android template at {} is missing {}; a template holds a library \
                 for every ABI ({}). Build one with `just build-android`",
                dir.display(),
                missing.join(" and "),
                ABIS.map(|t| t.android_abi()).join(", "),
            )));
        }
        let framework_jar = dir.join(FRAMEWORK_JAR);
        if !framework_jar.is_file() {
            return Err(Error::Cli(format!(
                "template {FRAMEWORK_JAR} is missing from the Android template at {}; \
                 it must be the API 34 android.jar (SDK platforms/android-34/android.jar)",
                dir.display()
            )));
        }
        Ok(Self {
            libs,
            framework_jar,
        })
    }
}

/// The ABIs the template in `dir` must hold: every one, unless its
/// [`PARTIAL_ABIS_FILE`] names fewer.
fn wanted_abis(dir: &Path) -> Result<Vec<apk::Target>> {
    let note = match std::fs::read_to_string(dir.join(PARTIAL_ABIS_FILE)) {
        Ok(note) => note,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(ABIS.to_vec()),
        Err(e) => {
            return Err(Error::Cli(format!(
                "reading template {PARTIAL_ABIS_FILE}: {e}"
            )));
        }
    };
    let mut wanted = Vec::new();
    for name in note.split_whitespace() {
        let target = ABIS
            .into_iter()
            .find(|t| t.android_abi() == name)
            .ok_or_else(|| {
                Error::Cli(format!(
                    "template {PARTIAL_ABIS_FILE} names '{name}', which isn't an ABI \
                     nekomata builds ({})",
                    ABIS.map(|t| t.android_abi()).join(", ")
                ))
            })?;
        if !wanted.contains(&target) {
            wanted.push(target);
        }
    }
    if wanted.is_empty() {
        return Err(Error::Cli(format!(
            "template {PARTIAL_ABIS_FILE} names no ABI"
        )));
    }
    Ok(wanted)
}

/// The library's path inside the template, and inside the APK.
fn lib_rel_path(target: apk::Target) -> String {
    apk_layout::lib_path(target.android_abi())
}

/// Fails unless `jar` is a zip whose `resources.arsc` the `apk` crate
/// parses. The crate can't read the API 35+ jars, so this turns that into
/// a clear message instead of an error halfway through writing the APK.
fn check_framework_jar(jar: &Path) -> Result<()> {
    let unusable = |why: String| {
        Error::Cli(format!(
            "template {FRAMEWORK_JAR} is unusable ({why}); it must be the \
             API 34 android.jar (SDK platforms/android-34/android.jar)"
        ))
    };
    let f = std::fs::File::open(jar).map_err(|e| unusable(e.to_string()))?;
    let mut zip = apk::zip::ZipArchive::new(f).map_err(|e| unusable(e.to_string()))?;
    let mut arsc = Vec::new();
    std::io::Read::read_to_end(
        &mut zip
            .by_name("resources.arsc")
            .map_err(|e| unusable(format!("resources.arsc: {e}")))?,
        &mut arsc,
    )
    .map_err(|e| unusable(format!("resources.arsc: {e}")))?;
    apk::res::Chunk::parse(&mut std::io::Cursor::new(arsc.as_slice()))
        .map_err(|e| unusable(format!("resources.arsc: {e}")))?;
    Ok(())
}

/// Writes `out_path`: the compiled `manifest`, the launcher icon
/// `icon_png` (a square PNG of at least 512 px) scaled to each density
/// under `res/icon/`, each of the template's libraries at
/// `lib/<abi>/libnekomata.so`, and `bundle` at `assets/game.neko`,
/// v2-signed. `signer` `None` signs with the debug key the `apk` crate
/// ships, which is the same on every export, so a re-export installs
/// over the last one; a release key (#86) passes its own.
pub fn write_apk(
    bundle: &Bundle,
    template: &Template,
    manifest: &apk::AndroidManifest,
    icon_png: &[u8],
    signer: Option<apk::Signer>,
    out_path: &Path,
) -> Result<()> {
    // `{:#}` prints the `apk` crate's (anyhow) error with its causes.
    let fail = |step: &str, e: &dyn std::fmt::Display| {
        Error::Cli(format!("writing APK {}: {step}: {e:#}", out_path.display()))
    };
    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| Error::Cli(format!("creating output dir {}: {e}", parent.display())))?;
    }
    // `add_directory` is the only way in for a file under `assets/`, so
    // the bundle is staged on disk first. The license notices every
    // export carries go beside it, in `assets/LICENSES/`.
    let stage =
        tempfile::tempdir().map_err(|e| Error::Cli(format!("creating APK stage dir: {e}")))?;
    bundle
        .write_to_path(&stage.path().join(BUNDLE_ASSET))
        .map_err(|e| Error::Cli(format!("staging {BUNDLE_ASSET}: {e}")))?;
    crate::export::write_license_notices(stage.path())?;
    // `add_res` reads the icon from a path, outside the assets stage.
    let icon_dir =
        tempfile::tempdir().map_err(|e| Error::Cli(format!("creating icon stage dir: {e}")))?;
    let icon_path = icon_dir.path().join("icon.png");
    std::fs::write(&icon_path, icon_png)
        .map_err(|e| Error::Cli(format!("staging the launcher icon: {e}")))?;

    let mut apk = apk::Apk::new(out_path.to_path_buf(), manifest.clone(), true)
        .map_err(|e| fail("creating", &e))?;
    apk.add_res(Some(&icon_path), &template.framework_jar)
        .map_err(|e| {
            fail(
                &format!(
                    "adding the launcher icon and compiling the manifest against {FRAMEWORK_JAR}"
                ),
                &e,
            )
        })?;
    for (target, lib) in &template.libs {
        apk.add_lib(*target, lib)
            .map_err(|e| fail(&format!("adding {}", lib_rel_path(*target)), &e))?;
    }
    apk.add_directory(stage.path(), Path::new(ASSETS_DIR))
        .map_err(|e| fail(&format!("adding {ASSETS_DIR}/{BUNDLE_ASSET}"), &e))?;
    apk.finish(signer).map_err(|e| fail("signing", &e))?;
    Ok(())
}

/// PKCS#8 algorithm id of an RSA key (`rsaEncryption`).
const RSA_ENCRYPTION_OID: &str = "1.2.840.113549.1.1.1";

/// Loads the release key from a PKCS#12 keystore (`.p12`/`.pfx`, what
/// `keytool -storetype PKCS12` and `openssl pkcs12 -export` write).
///
/// The `apk` crate only signs from PEM text holding an unencrypted
/// PKCS#8 RSA key, so the keystore is decrypted here and the key and its
/// certificate are handed over as PEM in memory; the key never touches
/// the disk.
pub fn release_signer(keystore: &Path, password: &str) -> Result<apk::Signer> {
    let fail = |why: String| Error::Cli(format!("android keystore {}: {why}", keystore.display()));
    let bytes = std::fs::read(keystore).map_err(|e| fail(format!("can't read it: {e}")))?;
    let store =
        p12_keystore::KeyStore::from_pkcs12(&bytes, password, Default::default()).map_err(|e| {
            match e {
                p12_keystore::error::Error::MacError(_) => fail("wrong password".into()),
                e => fail(format!("isn't a PKCS#12 keystore nekomata can read ({e})")),
            }
        })?;
    let (_, chain) = store
        .private_key_chain()
        .ok_or_else(|| fail("holds no private key with a certificate".into()))?;
    if chain.key().oid().to_string() != RSA_ENCRYPTION_OID {
        return Err(fail(
            "its key isn't RSA, which Android signing needs here; make one with \
             `keytool -genkeypair -keyalg RSA -keysize 4096 -validity 10000 \
             -storetype PKCS12 -alias release -keystore release.p12`"
                .into(),
        ));
    }
    let cert = chain
        .certs()
        .first()
        .ok_or_else(|| fail("its key has no certificate".into()))?;
    // The decrypted key is wiped from these buffers once the signer has
    // parsed it, rather than left in freed memory.
    let mut pems = [
        pem::Pem {
            tag: "PRIVATE KEY".into(),
            contents: chain.key().as_der().to_vec(),
        },
        pem::Pem {
            tag: "CERTIFICATE".into(),
            contents: cert.as_der().to_vec(),
        },
    ];
    let pem = Zeroizing::new(pem::encode_many(&pems));
    pems[0].contents.zeroize();
    apk::Signer::new(&pem).map_err(|e| fail(format!("can't sign with its key: {e:#}")))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tempfile::tempdir;

    /// The API 34 framework jar from the local SDK, which the tests that
    /// compile a manifest need. `None` (and those tests skip) without one.
    pub(crate) fn sdk_android_jar() -> Option<PathBuf> {
        ["ANDROID_HOME", "ANDROID_SDK_ROOT"]
            .iter()
            .filter_map(std::env::var_os)
            .map(PathBuf::from)
            .chain(std::env::var_os("HOME").map(|h| Path::new(&h).join("Android/Sdk")))
            .map(|sdk| sdk.join("platforms/android-34/android.jar"))
            .find(|jar| jar.is_file())
    }

    macro_rules! require_sdk_jar {
        () => {
            match sdk_android_jar() {
                Some(jar) => jar,
                None => {
                    eprintln!("skipped: no API 34 android.jar (set ANDROID_HOME)");
                    return;
                }
            }
        };
    }

    /// A fake ELF: `add_lib` copies bytes, so only the magic matters.
    const FAKE_ELF: &[u8] = b"\x7fELF fake libnekomata";

    /// Lays out a template in `dir` with libraries for `abis` and the
    /// framework jar copied from `jar` (if any). Fewer than every ABI
    /// get the partial-ABI note, as `scripts/build_android.sh` writes it.
    fn write_template(dir: &Path, abis: &[&str], jar: Option<&Path>) {
        std::fs::create_dir_all(dir).unwrap();
        for abi in abis {
            let lib_dir = dir.join("lib").join(abi);
            std::fs::create_dir_all(&lib_dir).unwrap();
            std::fs::write(lib_dir.join("libnekomata.so"), FAKE_ELF).unwrap();
        }
        if !abis.is_empty() && abis.len() < ABIS.len() {
            std::fs::write(dir.join(PARTIAL_ABIS_FILE), abis.join("\n") + "\n").unwrap();
        }
        if let Some(jar) = jar {
            std::fs::create_dir_all(dir.join("framework")).unwrap();
            std::fs::copy(jar, dir.join("framework/android.jar")).unwrap();
        }
    }

    fn locate_err(dir: &Path) -> String {
        match Template::locate(dir) {
            Ok(_) => panic!("expected locate to fail"),
            Err(e) => e.to_string(),
        }
    }

    fn hello_bundle() -> Bundle {
        let mut bundle = Bundle::new();
        bundle.insert("main.lua", b"function _draw() end".to_vec());
        bundle
    }

    /// Writes an APK for `hello_bundle` from a template with `abis`.
    fn write_hello_apk(dir: &Path, abis: &[&str], jar: &Path) -> PathBuf {
        let tpl = dir.join("template");
        write_template(&tpl, abis, Some(jar));
        let template = Template::locate(&tpl).unwrap();
        let out = dir.join("out/hello.apk");
        let spec = ManifestSpec {
            label: "Hello",
            ..hello_spec()
        };
        write_apk(
            &hello_bundle(),
            &template,
            &manifest(&spec),
            &hello_icon(),
            None,
            &out,
        )
        .unwrap();
        out
    }

    /// A 512 px solid-red PNG, the launcher icon the hello APK carries.
    fn hello_icon() -> Vec<u8> {
        let mut png = Vec::new();
        let mut enc = png::Encoder::new(&mut png, 512, 512);
        enc.set_color(png::ColorType::Rgba);
        let mut w = enc.write_header().unwrap();
        w.write_image_data(&[255, 0, 0, 255].repeat(512 * 512))
            .unwrap();
        drop(w);
        png
    }

    #[test]
    fn apk_carries_the_icon_at_every_launcher_density() {
        let jar = require_sdk_jar!();
        let dir = tempdir().unwrap();
        let apk = write_hello_apk(dir.path(), &["x86_64"], &jar);
        for size in [48u32, 72, 96, 144, 192] {
            let bytes = apk_entry_bytes(&apk, &format!("res/icon/icon{size}.png"));
            let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
            let info = decoder.read_info().unwrap().info().clone();
            assert_eq!((info.width, info.height), (size, size));
        }
    }

    #[test]
    fn write_apk_refuses_an_icon_that_isnt_a_square_of_512_or_more() {
        let jar = require_sdk_jar!();
        let dir = tempdir().unwrap();
        let tpl = dir.path().join("template");
        write_template(&tpl, &["x86_64"], Some(&jar));
        let template = Template::locate(&tpl).unwrap();
        let err = write_apk(
            &hello_bundle(),
            &template,
            &manifest(&hello_spec()),
            b"not a png",
            None,
            &dir.path().join("out.apk"),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("icon"), "{err}");
    }

    fn apk_entries(apk: &Path) -> Vec<String> {
        let zip = zip::ZipArchive::new(std::fs::File::open(apk).unwrap()).unwrap();
        zip.file_names().map(|n| n.unwrap().into_owned()).collect()
    }

    pub(crate) fn apk_entry_bytes(apk: &Path, name: &str) -> Vec<u8> {
        let mut zip = zip::ZipArchive::new(std::fs::File::open(apk).unwrap()).unwrap();
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut zip.by_name(name).unwrap(), &mut bytes).unwrap();
        bytes
    }

    #[test]
    fn apk_holds_the_manifest_every_abi_library_and_the_bundle() {
        let jar = require_sdk_jar!();
        let dir = tempdir().unwrap();
        let apk = write_hello_apk(dir.path(), &["arm64-v8a", "x86_64"], &jar);
        let mut entries = apk_entries(&apk);
        entries.sort();
        assert_eq!(
            entries,
            [
                "AndroidManifest.xml",
                "assets/LICENSES/LICENSE-APACHE",
                "assets/LICENSES/LICENSE-MIT",
                "assets/LICENSES/THIRD_PARTY_LICENSES.md",
                "assets/game.neko",
                "lib/arm64-v8a/libnekomata.so",
                "lib/x86_64/libnekomata.so",
                "res/icon/icon144.png",
                "res/icon/icon192.png",
                "res/icon/icon48.png",
                "res/icon/icon72.png",
                "res/icon/icon96.png",
                "resources.arsc",
            ]
        );
        assert_eq!(apk_entry_bytes(&apk, "lib/x86_64/libnekomata.so"), FAKE_ELF);
    }

    #[test]
    fn apk_bundle_is_the_games_bundle_where_the_runtime_reads_it() {
        let jar = require_sdk_jar!();
        let dir = tempdir().unwrap();
        let apk = write_hello_apk(dir.path(), &["x86_64"], &jar);
        let bytes = apk_entry_bytes(&apk, "assets/game.neko");
        let bundle = Bundle::deserialize(&mut std::io::Cursor::new(bytes)).unwrap();
        assert_eq!(bundle.get("main.lua"), Some(&b"function _draw() end"[..]));
    }

    #[test]
    fn apk_launches_nativeactivity_in_the_game_package() {
        let jar = require_sdk_jar!();
        let dir = tempdir().unwrap();
        let apk = write_hello_apk(dir.path(), &["x86_64"], &jar);
        let entry = apk::Apk::entry_point(&apk).unwrap();
        assert_eq!(entry.package, "com.example.hello");
        assert_eq!(entry.activity, "android.app.NativeActivity");
    }

    #[test]
    fn apk_says_that_the_game_needs_opengl_es_3() {
        let jar = require_sdk_jar!();
        let dir = tempdir().unwrap();
        let apk = write_hello_apk(dir.path(), &["x86_64"], &jar);
        let xml = apk_entry_bytes(&apk, "AndroidManifest.xml");
        let holds = |bytes: &[u8]| xml.windows(bytes.len()).any(|w| w == bytes);
        // The resource id of `android:glEsVersion`, and a hexadecimal value
        // of 0x00030000, as Android's binary XML writes them.
        assert!(holds(&0x0101_0281_u32.to_le_bytes()));
        assert!(holds(&[8, 0, 0, 0x11, 0, 0, 3, 0]));
    }

    #[test]
    fn apk_is_v2_signed_with_the_same_debug_key_every_export() {
        // The same key every time is what lets a re-exported game
        // install over the previous one.
        let jar = require_sdk_jar!();
        let first = tempdir().unwrap();
        let second = tempdir().unwrap();
        let a = apk::Apk::verify(&write_hello_apk(first.path(), &["x86_64"], &jar)).unwrap();
        let b = apk::Apk::verify(&write_hello_apk(second.path(), &["x86_64"], &jar)).unwrap();
        assert_eq!(a.len(), 1);
        assert_eq!(a, b);
    }

    #[test]
    fn template_finds_every_abi_and_the_framework_jar() {
        let jar = require_sdk_jar!();
        let dir = tempdir().unwrap();
        write_template(dir.path(), &["arm64-v8a", "x86_64"], Some(&jar));
        let t = Template::locate(dir.path()).unwrap();
        let abis: Vec<_> = t.libs.iter().map(|(t, _)| t.android_abi()).collect();
        assert_eq!(abis, ["arm64-v8a", "x86_64"]);
        assert_eq!(t.framework_jar, dir.path().join("framework/android.jar"));
    }

    #[test]
    fn a_local_single_abi_template_packs_just_that_one() {
        // `just build-android x86_64` notes the ABIs it built.
        let jar = require_sdk_jar!();
        let dir = tempdir().unwrap();
        write_template(dir.path(), &["x86_64"], Some(&jar));
        let t = Template::locate(dir.path()).unwrap();
        assert_eq!(t.libs.len(), 1);
        assert_eq!(t.libs[0].0.android_abi(), "x86_64");
    }

    #[test]
    fn template_missing_an_abi_fails_naming_its_library() {
        // A release-shaped template (no partial-ABI note) with one
        // library gone must not quietly ship an APK without that ABI.
        let dir = tempdir().unwrap();
        write_template(dir.path(), &["arm64-v8a", "x86_64"], None);
        std::fs::remove_file(dir.path().join("lib/arm64-v8a/libnekomata.so")).unwrap();
        let err = locate_err(dir.path());
        assert!(err.contains("lib/arm64-v8a/libnekomata.so"), "{err}");
        assert!(!err.contains("lib/x86_64"), "{err}");
    }

    #[test]
    fn template_with_an_abi_library_that_isnt_a_file_fails_naming_it() {
        let dir = tempdir().unwrap();
        write_template(dir.path(), &["arm64-v8a", "x86_64"], None);
        let lib = dir.path().join("lib/x86_64/libnekomata.so");
        std::fs::remove_file(&lib).unwrap();
        std::fs::create_dir(&lib).unwrap();
        let err = locate_err(dir.path());
        assert!(err.contains("lib/x86_64/libnekomata.so"), "{err}");
    }

    #[test]
    fn a_partial_abi_note_still_needs_the_abis_it_names() {
        let dir = tempdir().unwrap();
        write_template(dir.path(), &["x86_64"], None);
        std::fs::remove_file(dir.path().join("lib/x86_64/libnekomata.so")).unwrap();
        let err = locate_err(dir.path());
        assert!(err.contains("lib/x86_64/libnekomata.so"), "{err}");
    }

    #[test]
    fn a_partial_abi_note_naming_an_unknown_abi_fails() {
        let dir = tempdir().unwrap();
        write_template(dir.path(), &["x86_64"], None);
        std::fs::write(dir.path().join(PARTIAL_ABIS_FILE), "mips\n").unwrap();
        let err = locate_err(dir.path());
        assert!(err.contains("mips"), "{err}");
        assert!(err.contains(PARTIAL_ABIS_FILE), "{err}");
    }

    #[test]
    fn export_packs_phone_and_emulator_abis() {
        let abis: Vec<&str> = ABIS.iter().map(|t| t.android_abi()).collect();
        assert_eq!(abis, ["arm64-v8a", "x86_64"]);
    }

    #[test]
    fn template_without_libraries_fails_clearly() {
        let dir = tempdir().unwrap();
        write_template(dir.path(), &[], None);
        let err = locate_err(dir.path());
        assert!(err.contains("lib/arm64-v8a/libnekomata.so"), "{err}");
        assert!(err.contains("lib/x86_64/libnekomata.so"), "{err}");
    }

    #[test]
    fn template_with_a_non_elf_library_fails_clearly() {
        let dir = tempdir().unwrap();
        write_template(dir.path(), &["x86_64"], None);
        std::fs::write(dir.path().join("lib/x86_64/libnekomata.so"), b"not a lib").unwrap();
        std::fs::create_dir_all(dir.path().join("framework")).unwrap();
        std::fs::write(dir.path().join("framework/android.jar"), b"not a jar").unwrap();
        let err = locate_err(dir.path());
        assert!(err.contains("lib/x86_64/libnekomata.so"), "{err}");
        assert!(err.contains("not an ELF"), "{err}");
    }

    #[test]
    fn template_without_the_framework_jar_fails_clearly() {
        let dir = tempdir().unwrap();
        write_template(dir.path(), &["x86_64"], None);
        let err = locate_err(dir.path());
        assert!(err.contains("framework/android.jar"), "{err}");
        assert!(err.contains("API 34"), "{err}");
    }

    #[test]
    fn template_with_an_unreadable_framework_jar_fails_clearly() {
        let dir = tempdir().unwrap();
        write_template(dir.path(), &["x86_64"], None);
        std::fs::create_dir_all(dir.path().join("framework")).unwrap();
        std::fs::write(dir.path().join("framework/android.jar"), b"not a jar").unwrap();
        let err = locate_err(dir.path());
        assert!(err.contains("framework/android.jar"), "{err}");
        assert!(err.contains("API 34"), "{err}");
    }

    #[test]
    fn template_with_a_jar_whose_resources_dont_parse_fails_clearly() {
        // A zip with a garbage `resources.arsc`, like the API 35+ jars
        // look to the `apk` crate.
        let dir = tempdir().unwrap();
        write_template(dir.path(), &["x86_64"], None);
        std::fs::create_dir_all(dir.path().join("framework")).unwrap();
        let f = std::fs::File::create(dir.path().join("framework/android.jar")).unwrap();
        let mut w = zip::ZipWriter::new(f);
        w.start_file("resources.arsc", zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut w, b"\x02\x00\x0c\x00garbage").unwrap();
        w.finish().unwrap();
        let err = locate_err(dir.path());
        assert!(err.contains("framework/android.jar"), "{err}");
        assert!(err.contains("API 34"), "{err}");
    }

    fn hello_spec() -> ManifestSpec<'static> {
        ManifestSpec {
            package: "com.example.hello",
            label: "Hello & Co",
            version_code: 1,
            version_name: "1.0",
            orientation: Orientation::Landscape,
            network: false,
        }
    }

    fn hello_manifest() -> String {
        manifest(&hello_spec()).to_string()
    }

    #[test]
    fn manifest_carries_the_version() {
        let xml = manifest(&ManifestSpec {
            version_code: 42,
            version_name: "2.1.0 beta",
            ..hello_spec()
        })
        .to_string();
        assert!(xml.contains(r#"android:versionCode="42""#), "{xml}");
        assert!(xml.contains(r#"android:versionName="2.1.0 beta""#), "{xml}");
    }

    #[test]
    fn manifest_keeps_one_game_instance_per_task() {
        let xml = manifest(&hello_spec()).to_string();
        assert!(xml.contains(r#"android:launchMode="singleTask""#), "{xml}");
    }

    #[test]
    fn manifest_keeps_the_game_running_when_a_gamepad_connects() {
        let xml = manifest(&hello_spec()).to_string();
        let key = r#"android:configChanges=""#;
        let start = xml.find(key).expect("configChanges") + key.len();
        let handled: Vec<&str> = xml[start..].split('"').next().unwrap().split('|').collect();
        for change in ["keyboard", "keyboardHidden", "navigation"] {
            assert!(handled.contains(&change), "{change} missing: {handled:?}");
        }
    }

    fn orientation_attr(orientation: Orientation) -> Option<String> {
        let xml = manifest(&ManifestSpec {
            orientation,
            ..hello_spec()
        })
        .to_string();
        let key = r#"android:screenOrientation=""#;
        let start = xml.find(key)? + key.len();
        Some(xml[start..start + xml[start..].find('"').unwrap()].to_owned())
    }

    #[test]
    fn manifest_locks_landscape_to_either_landscape_direction() {
        assert_eq!(
            orientation_attr(Orientation::Landscape).as_deref(),
            Some("sensorLandscape")
        );
    }

    #[test]
    fn manifest_locks_portrait_upright() {
        assert_eq!(
            orientation_attr(Orientation::Portrait).as_deref(),
            Some("portrait")
        );
    }

    #[test]
    fn manifest_lets_sensor_turn_any_way_the_player_allows() {
        // All four directions, unless the player has locked rotation.
        assert_eq!(
            orientation_attr(Orientation::Sensor).as_deref(),
            Some("fullUser")
        );
    }

    #[test]
    fn manifest_asks_for_internet_only_with_network_access() {
        let xml = |network| {
            manifest(&ManifestSpec {
                network,
                ..hello_spec()
            })
            .to_string()
        };
        let online = xml(true);
        assert!(
            online.contains(r#"<uses-permission android:name="android.permission.INTERNET"/>"#),
            "{online}"
        );
        let offline = xml(false);
        assert!(!offline.contains("uses-permission"), "{offline}");
    }

    #[test]
    fn manifest_names_the_package_and_label() {
        let xml = hello_manifest();
        assert!(xml.contains(r#"package="com.example.hello""#), "{xml}");
        assert!(xml.contains(r#"android:label="Hello &amp; Co""#), "{xml}");
    }

    #[test]
    fn manifest_launches_nativeactivity_on_libnekomata() {
        let xml = hello_manifest();
        assert!(
            xml.contains(r#"android:name="android.app.NativeActivity""#),
            "{xml}"
        );
        assert!(xml.contains(r#"android:hasCode="false""#), "{xml}");
        // Launcher activities must be exported from API 31.
        assert!(xml.contains(r#"android:exported="true""#), "{xml}");
        assert!(
            xml.contains(r#"android:name="android.app.lib_name" android:value="nekomata""#),
            "{xml}"
        );
        assert!(
            xml.contains(r#"android:name="android.intent.action.MAIN""#),
            "{xml}"
        );
        assert!(
            xml.contains(r#"android:name="android.intent.category.LAUNCHER""#),
            "{xml}"
        );
    }

    #[test]
    fn manifest_targets_api_28_up() {
        let xml = hello_manifest();
        assert!(xml.contains(r#"android:minSdkVersion="28""#), "{xml}");
        // API 30 needs the aligned resources.arsc the launcher icon
        // brings; Play's API 35 needs more than the `apk` crate can do.
        assert!(xml.contains(r#"android:targetSdkVersion="30""#), "{xml}");
    }

    #[test]
    fn package_name_keeps_a_valid_game_id() {
        assert_eq!(
            package_name("com.example.snake").unwrap(),
            "com.example.snake"
        );
        assert_eq!(
            package_name("com.Example.Snake_2").unwrap(),
            "com.Example.Snake_2"
        );
    }

    #[test]
    fn package_name_maps_the_name_fallback_with_hyphens() {
        // game_id's fallback keeps `-` from the project name.
        assert_eq!(
            package_name("com.nekomata.hello-nekomata").unwrap(),
            "com.nekomata.hello_nekomata"
        );
    }

    #[test]
    fn package_name_gives_a_single_segment_id_the_nekomata_prefix() {
        assert_eq!(
            package_name("brett_snake").unwrap(),
            "com.nekomata.brett_snake"
        );
    }

    #[test]
    fn package_name_makes_every_segment_start_with_a_letter() {
        assert_eq!(package_name("com.2026.game").unwrap(), "com.x2026.game");
        assert_eq!(package_name("com._game").unwrap(), "com.x_game");
        assert_eq!(
            package_name("Snake-2026").unwrap(),
            "com.nekomata.Snake_2026"
        );
    }

    #[test]
    fn package_name_suffixes_a_java_keyword_segment() {
        // Android rejects a package with a Java keyword segment.
        assert_eq!(package_name("com.example.new").unwrap(), "com.example.new_");
        assert_eq!(
            package_name("class.games.snake").unwrap(),
            "class_.games.snake"
        );
        assert_eq!(package_name("com.true.null").unwrap(), "com.true_.null_");
        assert_eq!(package_name("int").unwrap(), "com.nekomata.int_");
        // Only whole segments: these are fine as they are.
        assert_eq!(
            package_name("com.newco.classic").unwrap(),
            "com.newco.classic"
        );
    }

    #[test]
    fn no_package_warning_for_the_engines_own_fallback_id() {
        // A game without _config().game_id gets `com.nekomata.<name>`,
        // which keeps the `-` of a name like hello-nekomata.
        assert_eq!(
            package_warning(
                "com.nekomata.hello-nekomata",
                "com.nekomata.hello_nekomata",
                false
            ),
            None
        );
    }

    #[test]
    fn a_configured_game_id_that_needed_mapping_is_warned_about() {
        let warning =
            package_warning("com.example.my-game", "com.example.my_game", true).expect("a warning");
        assert!(warning.contains("com.example.my-game"), "{warning}");
        assert!(warning.contains("com.example.my_game"), "{warning}");
        assert_eq!(
            package_warning("com.example.snake", "com.example.snake", true),
            None
        );
    }

    #[test]
    fn package_name_drops_empty_segments() {
        assert_eq!(package_name(".com.example.").unwrap(), "com.example");
    }

    #[test]
    fn package_name_rejects_an_id_with_nothing_usable() {
        let err = package_name("...").unwrap_err().to_string();
        assert!(err.contains("game_id"), "got: {err}");
    }

    /// Runs `openssl` with whitespace-separated `args` in `dir`.
    fn openssl(dir: &Path, args: &str) -> bool {
        std::process::Command::new("openssl")
            .args(args.split_whitespace())
            .current_dir(dir)
            .output()
            .is_ok_and(|o| o.status.success())
    }

    /// Makes a self-signed key (`-newkey` value `key`) with `openssl` and
    /// packs it into a PKCS#12 keystore at `dir/release.p12` with
    /// `password` and the `extra` `pkcs12 -export` args. Returns the
    /// keystore and the key + certificate as PEM, or `None` (and the test
    /// skips) without openssl.
    fn openssl_keystore(
        dir: &Path,
        key: &str,
        password: &str,
        extra: &str,
    ) -> Option<(PathBuf, String)> {
        let made = openssl(
            dir,
            &format!(
                "req -x509 -newkey {key} -nodes -keyout key.pem -out cert.pem \
                 -days 1 -subj /CN=nekomata-test"
            ),
        ) && openssl(
            dir,
            &format!(
                "pkcs12 -export -inkey key.pem -in cert.pem -out release.p12 \
                 -passout pass:{password} {extra}"
            ),
        );
        if !made {
            return None;
        }
        let pem = std::fs::read_to_string(dir.join("key.pem")).unwrap()
            + &std::fs::read_to_string(dir.join("cert.pem")).unwrap();
        Some((dir.join("release.p12"), pem))
    }

    const RSA: &str = "rsa:2048";

    macro_rules! require_openssl_keystore {
        ($dir:expr, $key:expr, $password:expr, $extra:expr) => {
            match openssl_keystore($dir, $key, $password, $extra) {
                Some(ks) => ks,
                None => {
                    eprintln!("skipped: openssl couldn't make a test keystore");
                    return;
                }
            }
        };
    }

    #[test]
    fn release_signer_reads_the_key_and_certificate_from_a_pkcs12_keystore() {
        let dir = tempdir().unwrap();
        let (keystore, pem) = require_openssl_keystore!(dir.path(), RSA, "s3cret", "");
        let signer = release_signer(&keystore, "s3cret").unwrap();
        let expected = apk::Signer::new(&pem).unwrap();
        assert_eq!(signer.cert(), expected.cert());
        assert_eq!(signer.pubkey(), expected.pubkey());
    }

    fn release_signer_err(keystore: &Path, password: &str) -> String {
        match release_signer(keystore, password) {
            Ok(_) => panic!("expected release_signer to fail"),
            Err(e) => e.to_string(),
        }
    }

    #[test]
    fn release_signed_apk_verifies_against_the_keystore_certificate() {
        let jar = require_sdk_jar!();
        let dir = tempdir().unwrap();
        let (keystore, pem) = require_openssl_keystore!(dir.path(), RSA, "s3cret", "");
        let tpl = dir.path().join("template");
        write_template(&tpl, &["x86_64"], Some(&jar));
        let template = Template::locate(&tpl).unwrap();
        let spec = ManifestSpec {
            label: "Hello",
            ..hello_spec()
        };
        let out = dir.path().join("release.apk");
        let signer = release_signer(&keystore, "s3cret").unwrap();
        write_apk(
            &hello_bundle(),
            &template,
            &manifest(&spec),
            &hello_icon(),
            Some(signer),
            &out,
        )
        .unwrap();
        let expected = apk::Signer::new(&pem).unwrap();
        assert_eq!(apk::Apk::verify(&out).unwrap(), [expected.cert().clone()]);
    }

    #[test]
    fn release_signer_reads_a_legacy_3des_keystore() {
        // OpenSSL 1.x and older keytools wrote 3DES/RC2-encrypted stores.
        let dir = tempdir().unwrap();
        let (keystore, pem) = require_openssl_keystore!(dir.path(), RSA, "s3cret", "-legacy");
        let signer = release_signer(&keystore, "s3cret").unwrap();
        assert_eq!(signer.cert(), apk::Signer::new(&pem).unwrap().cert());
    }

    #[test]
    fn release_signer_reads_a_keytool_keystore() {
        let dir = tempdir().unwrap();
        let keystore = dir.path().join("release.p12");
        let made = std::process::Command::new("keytool")
            .args([
                "-genkeypair",
                "-keyalg",
                "RSA",
                "-keysize",
                "2048",
                "-validity",
                "1",
            ])
            .args([
                "-storetype",
                "PKCS12",
                "-alias",
                "release",
                "-dname",
                "CN=nekomata test",
            ])
            .args(["-storepass", "s3cret!", "-keystore"])
            .arg(&keystore)
            .output()
            .is_ok_and(|o| o.status.success());
        if !made {
            eprintln!("skipped: no keytool");
            return;
        }
        assert!(release_signer(&keystore, "s3cret!").is_ok());
    }

    #[test]
    fn release_signer_with_a_wrong_password_says_so() {
        let dir = tempdir().unwrap();
        let (keystore, _) = require_openssl_keystore!(dir.path(), RSA, "s3cret", "");
        let err = release_signer_err(&keystore, "wrong");
        assert!(err.contains("release.p12"), "{err}");
        assert!(err.contains("wrong password"), "{err}");
    }

    #[test]
    fn release_signer_with_a_missing_keystore_names_it() {
        let dir = tempdir().unwrap();
        let err = release_signer_err(&dir.path().join("nope.p12"), "s3cret");
        assert!(
            err.contains("nope.p12") && err.contains("can't read"),
            "{err}"
        );
    }

    #[test]
    fn release_signer_with_a_file_that_isnt_a_keystore_says_so() {
        let dir = tempdir().unwrap();
        let not_p12 = dir.path().join("key.pem");
        std::fs::write(&not_p12, "-----BEGIN PRIVATE KEY-----\n").unwrap();
        let err = release_signer_err(&not_p12, "s3cret");
        assert!(err.contains("PKCS#12"), "{err}");
    }

    #[test]
    fn release_signer_rejects_a_non_rsa_key_with_the_keytool_fix() {
        let dir = tempdir().unwrap();
        let ec = "ec -pkeyopt ec_paramgen_curve:P-256";
        let (keystore, _) = require_openssl_keystore!(dir.path(), ec, "s3cret", "");
        let err = release_signer_err(&keystore, "s3cret");
        assert!(err.contains("RSA"), "{err}");
        assert!(err.contains("keytool -genkeypair -keyalg RSA"), "{err}");
    }
}
