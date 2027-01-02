//! Nekomata: a 2D engine for making pixel-art games in Lua.
//!
//! The engine is this library. `main.rs` is a one-line shell over
//! [`main`], and the Android build loads it as `libnekomata.so` (ADR 0009).
//! Modules stay private to the crate.
//!
//! [`main`] has two modes of operation:
//!
//! 1. **Normal mode** parses the CLI and dispatches to a subcommand
//!    (`run` / `dev` / `tools` / `templates` / `export` / `init`). With
//!    no subcommand it opens a drop window (`launcher.rs`) that runs a
//!    dropped project folder or `.lua` file.
//! 2. **Fused mode** (when a `nekomata export` output has appended a bundle)
//!    detects the bundle at startup and runs the embedded game directly,
//!    skipping the CLI entirely. This is how shipped game binaries work.
//!
//! On the web build (`cfg(web)`) there is no CLI: the JS
//! shell fetches a `.neko` bundle and writes it to `/game.neko` in the
//! wasm virtual FS before `main()` runs, and that bundle is executed.
//!
//! The Android build (`cfg(android)`) has no [`main`] at all: its entry
//! is the C `main` in `android/entry.rs`, which raylib's glue calls.
//!
//! The `luajit` feature builds the same engine on LuaJIT as `nekomata-jit`
//! (ADR 0012); `cfg(luajit)` marks the code that tells the Lua VMs apart.

// These guards check the cargo features as passed, so they name them
// raw: the `luajit` alias from `build.rs` is just `feature = "luajit"`,
// and there's no `lua55` alias (the default flavor is `not(luajit)`),
// so no alias can tell "both features on" or "neither" apart from the
// flavors themselves.
#[cfg(all(feature = "lua55", feature = "luajit"))]
compile_error!(
    "the `lua55` and `luajit` features can't be combined; build nekomata-jit with \
     `--no-default-features --features luajit`"
);
#[cfg(not(any(feature = "lua55", feature = "luajit")))]
compile_error!("pick a Lua VM: the `lua55` (default) or `luajit` feature");
#[cfg(all(luajit, not(desktop)))]
compile_error!("LuaJIT builds are desktop-only; web and Android run on `lua55` (ADR 0012)");

#[cfg(any(android, desktop))]
mod android;
mod anim;
mod api;
mod art;
mod assets;
mod audio_engine;
mod bindings;
mod bundle;
mod camera;
mod cell_edits;
#[cfg(all(test, desktop))]
mod cheatsheet;
#[cfg(not(android))]
mod cli;
mod config;
mod controller;
mod data_file;
mod debug;
mod default_bindings;
mod degrade;
mod diag;
mod effect;
mod error;
mod font;
#[cfg(desktop)]
mod font_bake;
mod fraction;
mod frame_dt;
#[cfg(any(web, test))]
mod frame_pacer;
mod game;
#[cfg(desktop)]
mod gamepad_mappings;
mod icon;
mod images;
mod input;
#[cfg(desktop)]
mod left_out;
mod lua_limit;
mod lua_vm;
#[cfg(all(test, desktop))]
mod manual_tests;
mod modulator;
mod mouse_grab;
mod msg;
mod net;
mod palette;
mod palette_edits;
mod pattern;
mod pattern_player;
mod pause;
mod pixels;
mod plaits;
mod players;
mod portable_stdlib;
mod preprocess;
mod project_name;
mod render;
mod reset_debounce;
mod sample;
mod save;
#[cfg(desktop)]
mod script_error;
mod sends;
mod session;
mod shader;
mod shown_actions;
mod song;
mod song_player;
mod song_registry;
mod spaces;
mod sprite_batch;
mod step_command;
mod synth;
mod touch;
mod touch_overlay;
mod tri_batch;
mod ui_scale;
mod vfs;

// `tools` don't run on web
#[cfg(desktop)]
mod tools;

// In-game capture: GIF recorder (F9 / Cmd+G) + PNG screenshots
// (F8 / Cmd+F). Both write to `<cwd>/captures/`. Native-only:
// emscripten has no real filesystem to write artifacts to.
#[cfg(desktop)]
mod capture;
#[cfg(desktop)]
mod check;

// Per-game settings (volume, future user knobs). Native: persisted to
// `settings.json` next to save.json in the OS data dir. Web: routed
// through localStorage under `neko.settings.<game_id>`, sharing the
// same JS storage shim that powers `neko.save` / `neko.load`.
mod settings;

// Per-game keyboard remapping. Sits next to settings.json in the same
// per-game data dir; the pause menu's Configure Keys flow writes into
// it, and `bindings` lays it over the defaults.
mod keymap;
// Per-game gamepad remapping for every action. Sibling to
// keymap.rs: same data dir, same shim on web, same Pico-8-style
// override-replaces-defaults semantics. The left stick keeps firing
// the directions.
mod pad_map;

// Custom pause-menu items registered from Lua (neko.menu_item).
// Storage + Lua bindings + clear/reset lifecycle live here; the
// pause module renders the labels.
mod menu_items;
mod mixer_handoff;

// game_id is universal: same id namespaces save data on every target,
// including web localStorage, the macOS CFBundleIdentifier, and any future
// per-game preference. Runtime save/load resolves through this module too,
// so it's not export-only.
mod game_id;

// Export + templates aren't reachable from the wasm runtime (no CLI on
// web, and an Android game has none either) and their dep chain (ureq ->
// rustls -> ring) doesn't build for emscripten anyway. Desktop-only.
#[cfg(desktop)]
mod android_export;
#[cfg(desktop)]
mod export;
#[cfg(desktop)]
mod export_gate;
#[cfg(desktop)]
mod game_record;
#[cfg(desktop)]
mod init;
#[cfg(desktop)]
mod jit_handoff;
#[cfg(desktop)]
mod launcher;
#[cfg(desktop)]
mod lsp;
#[cfg(desktop)]
mod macos_app;
#[cfg(desktop)]
mod refresh;
#[cfg(desktop)]
mod share;
#[cfg(all(test, desktop))]
mod snippet_tests;
#[cfg(all(test, desktop))]
mod stress_test_tests;
#[cfg(desktop)]
mod templates;
#[cfg(desktop)]
mod update;

use error::{Error, Result};

use bundle::Bundle;
#[cfg(not(android))]
use std::path::Path;
#[cfg(not(android))]
use std::process::ExitCode;
use vfs::BundleBacked;
#[cfg(not(android))]
use vfs::FsBacked;

#[cfg(desktop)]
use clap::{Parser, Subcommand};
#[cfg(desktop)]
use export::ExportTarget;

#[cfg(desktop)]
#[derive(Parser)]
#[command(
    name = "nekomata",
    version,
    about = "Make pixel-art games in Lua",
    after_help = "Run with no command to open a drop window: drop a project folder or a .lua file onto it to run it."
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[cfg(desktop)]
#[derive(Subcommand)]
enum Command {
    /// Run a game (no live-reload). Defaults to the current directory.
    Run {
        /// Path to a .lua file or a directory with main.lua. Defaults to ".".
        path: Option<String>,
        /// Launch fullscreen, overriding the player's saved setting for this
        /// run only (the saved setting is not changed).
        #[arg(long)]
        fullscreen: bool,
    },
    /// Run a game with live-reload on save. F5 resets state. Defaults to
    /// the current directory.
    Dev {
        /// Path to a .lua file or a directory with main.lua. Defaults to ".".
        path: Option<String>,
        /// Launch fullscreen, overriding the player's saved setting for this
        /// run only (the saved setting is not changed).
        #[arg(long)]
        fullscreen: bool,
    },
    /// Run a game without a window for a number of frames, and exit
    /// non-zero on its first script error: `_config`, `_init`, then
    /// `_update` and `_draw` each frame, at a fixed 1/60 s. Nothing is
    /// drawn and no button is pressed. Defaults to the current directory.
    Check {
        /// Path to a .lua file, a directory with main.lua, or a .neko
        /// bundle. Defaults to ".".
        path: Option<String>,
        /// How many frames to run.
        #[arg(long, default_value_t = 60)]
        frames: u32,
        /// Also write how the check went to this file, as JSON, for
        /// another program to read: the error's phase, message, file and
        /// line. Replaces the file.
        #[arg(long, value_name = "FILE")]
        report: Option<std::path::PathBuf>,
    },
    /// Bootstrap a new project (main.lua, .luarc.json, .gitignore, LSP
    /// stubs, embedded docs, agent guidance). Defaults to the current
    /// directory. Never overwrites a file that already exists.
    Init {
        /// Directory to initialize. Defaults to ".". Created if missing.
        path: Option<String>,
        /// Also write the files this code editor needs. `zed` adds
        /// `.zed/tasks.json`, nekomata's commands as Zed tasks.
        #[arg(long, value_enum)]
        editor: Option<init::CodeEditor>,
        /// Also write `.github/workflows/check.yml`, which checks the game on
        /// GitHub and releases its new versions, and `.nekomata-version`, the
        /// version of nekomata it is checked on (not from a development
        /// build). Writes neither in a subfolder of a repository, where
        /// GitHub doesn't look for workflows.
        #[arg(long)]
        github: bool,
    },
    /// Open the Nekomata tools window (instrument, song, sheet and other
    /// editors). Defaults to the current directory.
    Tools {
        /// Path to the game project (dir or .lua file). Defaults to ".".
        /// Tools use this to locate sprites.png, sfx/, etc. An instrument,
        /// song or animation file of a project opens in its tab.
        path: Option<String>,
    },
    /// Start the language server, for a code editor to connect to: it
    /// speaks the Language Server Protocol over standard input and output.
    /// It checks a project when you save one of its Lua files, and marks
    /// the script error on its line, and those of a running `nekomata dev`.
    /// It also completes asset names, shows the project's images and colors
    /// and opens instrument, song and animation files in the tools window.
    Lsp,
    /// Inspect, wipe or add to the local template cache.
    Templates {
        #[command(subcommand)]
        cmd: TemplatesCmd,
    },
    /// Export a game as shippable artifacts (zips per platform, an
    /// Android APK, and a `.neko` bundle). Defaults to the current directory.
    Export {
        /// Path to a .lua file or a directory with main.lua. Defaults to ".".
        path: Option<String>,
        /// Output path. Defaults to `export/` for `all`,
        /// `<name>.neko` for `bundle`, `<name>-android.apk` for `android`,
        /// `<name>-<target>.zip` otherwise.
        #[arg(short, long)]
        output: Option<String>,
        /// What to produce. `all` (default) emits every platform zip, the
        /// Android APK and the portable `.neko` bundle, skipping (with a
        /// warning) any platform whose template can't be fetched.
        /// `bundle` writes only the bundle. `linux` / `macos` / `windows`
        /// / `web` write one platform zip. `android` writes an APK,
        /// debug-signed unless `--android-keystore` is given.
        /// Templates auto-fetch by version on first use; override with
        /// `--template-path` or `--template-url`.
        #[arg(long, value_enum, default_value_t = ExportTarget::All)]
        target: ExportTarget,
        /// Local template, either a release archive (`.tar.gz` for
        /// linux/macos/web, `.zip` for windows) or an already-extracted
        /// directory containing the runtime files. Pointing at the local
        /// web build is the easy way to test web exports while
        /// iterating: `--template-path target/web`.
        /// For android, `just build-android` assembles one at
        /// `target/android-template`.
        #[arg(long, conflicts_with = "template_url")]
        template_path: Option<String>,
        /// HTTP(S) URL to fetch a release-archive template from. Useful
        /// for forks, mirrors, and air-gapped registries.
        #[arg(long)]
        template_url: Option<String>,
        /// Bypass the local template cache and re-download.
        #[arg(long)]
        no_cache: bool,
        /// Custom HTML shell for the web export (the page that hosts the
        /// canvas). Defaults to `<project>/shell.html` when present,
        /// otherwise the web template's own shell, or the engine's default
        /// when the template has none. Ignored
        /// for non-web targets.
        #[arg(long)]
        web_shell: Option<String>,
        /// Release-sign the Android APK with this PKCS#12 keystore
        /// (`.p12`, an RSA key) instead of the debug key. The password is
        /// read from `NEKOMATA_ANDROID_KEYSTORE_PASSWORD`. Sign every
        /// update with the same keystore: Android won't install an
        /// update signed with a different key.
        #[arg(long, value_name = "FILE.p12")]
        android_keystore: Option<String>,
    },
    /// Print a link to the form that puts a game on nekomata's website, with
    /// the game's name, repository, folder, tag and nekomata version filled
    /// in. Sends nothing. Defaults to the current directory.
    Share {
        /// Path to a directory with main.lua. Defaults to ".".
        path: Option<String>,
    },
    /// Update the nekomata binary in place to the latest GitHub release.
    Update,
    /// Re-sync engine-managed files (the manual, meta/nekomata.lua,
    /// .luarc.json, NEKOMATA_AGENTS.md) from the running engine version, and
    /// create AGENTS.md / CLAUDE.md when missing. The manual is one question,
    /// and chapters this version doesn't have are removed; files of yours in
    /// manual/ are kept. Interactive by default;
    /// never overwrites AGENTS.md or CLAUDE.md, never touches main.lua or
    /// .gitignore. Also prints what to add to guidance no agent is led to, and
    /// to a workflow that checks the game on GitHub when none releases it.
    Refresh {
        /// Path to the project root. Defaults to ".".
        path: Option<String>,
        /// Skip prompts: overwrite all engine-managed files that differ, and
        /// remove the manual's chapters this version doesn't have.
        #[arg(short, long, conflicts_with = "dry_run")]
        yes: bool,
        /// Report what would change without writing anything.
        #[arg(long, conflicts_with = "yes")]
        dry_run: bool,
    },
    /// Bring a project's files up to date. Patch files become instrument
    /// files: each `patches/<name>.lua` becomes `instruments/<name>.lua`,
    /// its waveform mapped to the nearest model, and every
    /// `require("patches.<name>")` links the instrument file. Step slides
    /// become `PSL` step commands in pattern files, and instrument files
    /// lose the step slide's `slide_ms` beside `parts`. Songs replaced
    /// patterns: each `patterns/<name>.lua` gets a song file,
    /// `songs/<name>.lua`, and the Lua files still calling `pattern.*` are
    /// listed to move to `song`. In instrument files, each part's envelope
    /// and slide become modulators in its `mods` list. Running it again
    /// changes nothing.
    Migrate {
        /// Path to the project root. Defaults to ".".
        path: Option<String>,
    },
    /// Bounce instruments, or a song (`--song`), to WAV files. Each
    /// `instruments/<name>.lua`, played at one note, becomes
    /// `sfx/<name>.wav`: a one-shot rings out, a sustained instrument is
    /// held, then released, and the file ends once the sound dies away (at
    /// most 10 s), mono unless `--wet`. A song becomes a stereo
    /// `bounces/<name>/mix.wav`. A file a bounce didn't write is skipped
    /// unless `--force`.
    Bounce {
        /// Path to the project root. Defaults to ".".
        path: Option<String>,
        /// The one instrument to bounce, by name or file. Defaults to all.
        instrument: Option<String>,
        /// The MIDI note to play every instrument at (60 is middle C).
        /// Defaults to each instrument's own base pitch.
        #[arg(long, value_parser = clap::value_parser!(u8).range(0..=127))]
        note: Option<u8>,
        /// How long a sustained note is held before its release, in ms.
        #[arg(long, default_value_t = tools::bounce::DEFAULT_HOLD_MS)]
        hold: usize,
        /// Bounce the reverb and delay too, as the project's `sends.lua`
        /// sets them: an instrument's file is then stereo.
        #[arg(long)]
        wet: bool,
        /// Overwrite a file that a bounce didn't write.
        #[arg(long)]
        force: bool,
        /// Bounce a song instead, by name or file: `songs/<name>.lua`,
        /// played once through, to `bounces/<name>/mix.wav` in stereo.
        #[arg(long, value_name = "NAME", conflicts_with_all = ["instrument", "note", "hold"])]
        song: Option<String>,
        /// The row the song starts at, from 0, as `song.play` counts it.
        #[arg(long, requires = "song", default_value_t = 0)]
        row: usize,
        /// Picks other dice for the song's `CHA` steps: bounces with the
        /// same seed play the same ones.
        #[arg(long, requires = "song", default_value_t = tools::bounce::song::DEFAULT_SEED)]
        seed: u32,
        /// Bounce the song's loop alone, to `loop.wav` in place of
        /// `mix.wav`: it repeats without a gap.
        #[arg(long = "loop", requires = "song")]
        only_loop: bool,
        /// Bounce each track that sounds too, to `track_1.wav` to
        /// `track_8.wav`, always dry.
        #[arg(long, requires = "song")]
        tracks: bool,
    },
    /// Print a DX7 voice from a `.syx` file (a single voice or a 32-voice
    /// bank) as the `dx7` field of a `synth.SIX_OP` instrument. Without
    /// `--voice`, a bank lists its voices.
    Dx7 {
        /// The `.syx` file.
        syx: String,
        /// Which voice of a bank to print, from 1.
        #[arg(long)]
        voice: Option<usize>,
    },
    /// Encode a mono WAV recording into an LPC-10 word file, a Lua module
    /// a `synth.SPEECH` part lists in its `words`. Prints it unless
    /// `--out` names the file to write.
    Word {
        /// The `.wav` file.
        wav: String,
        /// Where to write the word file, such as `words/hello.lua`.
        #[arg(short, long)]
        out: Option<String>,
    },
    /// Font asset commands.
    Font {
        #[command(subcommand)]
        cmd: FontCmd,
    },
}

#[cfg(desktop)]
#[derive(Subcommand)]
enum FontCmd {
    /// Bake a TTF/OTF into a single PNG with embedded glyph metadata
    /// for use as a custom font. Drop the output next to your
    /// project's main.lua and the engine loads it automatically. Pass
    /// the font's natural design size for crispest output (e.g., 15
    /// for monogram, 18 for Silver, 8 for Misaki); FreeType-hinted
    /// rendering means most pixel fonts look right at their design
    /// size and slightly fuzzy at other sizes.
    Bake {
        /// Path to the .ttf or .otf file to bake.
        ttf: String,
        /// Pixel size to rasterize at.
        size: u32,
        /// Output PNG path. Defaults to `font.png` in the current
        /// directory so the result is immediately a project drop-in.
        #[arg(short, long, default_value = "font.png")]
        out: String,
        /// Which scripts to include, comma-separated. Use `all`
        /// (default) for every supported script, `none` to start
        /// empty, or any combination of: latin, latin-ext, greek,
        /// cyrillic, punct, arrows, math (alias: math-ops),
        /// box-drawing (alias: box), geometric (alias: shapes),
        /// symbols (alias: misc-symbols), cjk-punct, hiragana,
        /// katakana, hangul (alias: korean), cjk (alias: han),
        /// halfwidth. Prefix a
        /// name with `-` to subtract, e.g. `--scripts all,-cjk` to
        /// drop the Han ideographs. The cmap filter drops codepoints
        /// the font doesn't cover, so unused scripts cost nothing.
        #[arg(long, default_value = "all", conflicts_with = "no_cjk")]
        scripts: String,
        /// Deprecated alias for `--scripts all,-cjk`. Will be removed
        /// in a future major release.
        #[arg(long, hide_short_help = true)]
        no_cjk: bool,
    },
}

#[cfg(desktop)]
#[derive(Subcommand)]
enum TemplatesCmd {
    /// Show what's cached and total disk usage.
    List,
    /// Wipe every cached template.
    Clear,
    /// Keep a local web build as the web template of this nekomata's
    /// version, so `export --target web` uses it with no download. Only
    /// for a `-dev` version, which has no template to download. In the engine's checkout, `just install-web-template`
    /// builds the web runtime and adds it.
    Add {
        /// Folder with `nekomata.js` and `nekomata.wasm`, and a
        /// `shell.html` if it has its own page.
        dir: std::path::PathBuf,
    },
}

/// The engine entry point the binary calls: the web bundle on the web,
/// otherwise fused mode, otherwise the CLI. Android has no binary and
/// enters through `android::main` instead.
#[cfg(not(android))]
pub fn main() -> ExitCode {
    // Web build: there is no CLI, no fused-exe trick, no export mode. The
    // JS shell preloads the bundle at `/game.neko` in the wasm virtual FS
    // before calling main(); the runtime then loads and runs it. See
    // `web/shell.html` and `DEVELOPING.md`.
    #[cfg(web)]
    {
        let result = start_session("/game.neko", false, false);
        if let Err(e) = &result {
            show_on_page(&e.to_string());
        }
        return finish(result);
    }

    // Native: if this binary has a fused bundle appended, run that;
    // otherwise dispatch on the CLI.
    #[cfg(desktop)]
    {
        if let Some(bundle) = Bundle::load_from_current_exe() {
            // A fused game has no CLI; `mygame --fullscreen` is the one flag
            // it honors, so launchers can force fullscreen.
            return finish(run_bundled(bundle, fused_fullscreen_flag(std::env::args())));
        }
        let cli = Cli::parse();
        let result = match cli.command {
            // No subcommand (double-click / `.desktop` launch): open the
            // drop-a-project window.
            None => launcher::run(),
            Some(Command::Run { path, fullscreen }) => {
                start_session(path.as_deref().unwrap_or("."), false, fullscreen)
            }
            Some(Command::Dev { path, fullscreen }) => {
                start_session(path.as_deref().unwrap_or("."), true, fullscreen)
            }
            Some(Command::Check {
                path,
                frames,
                report,
            }) => check::run(path.as_deref().unwrap_or("."), frames, report.as_deref()),
            Some(Command::Init {
                path,
                editor,
                github,
            }) => init::run(path.as_deref().unwrap_or("."), editor, github),
            Some(Command::Tools { path }) => tools::run(path.as_deref().unwrap_or(".")),
            Some(Command::Lsp) => lsp::run(),
            Some(Command::Templates { cmd }) => run_templates_cmd(cmd),
            Some(Command::Export {
                path,
                output,
                target,
                template_path,
                template_url,
                no_cache,
                web_shell,
                android_keystore,
            }) => export::run(
                path.as_deref().unwrap_or("."),
                output.as_deref(),
                target,
                template_path.as_deref(),
                template_url.as_deref(),
                no_cache,
                web_shell.as_deref(),
                android_keystore
                    .as_deref()
                    .map(|path| export::AndroidKeystore {
                        path,
                        password: std::env::var(export::KEYSTORE_PASSWORD_ENV).ok(),
                    }),
            ),
            Some(Command::Share { path }) => share::run(path.as_deref().unwrap_or(".")),
            Some(Command::Update) => update::run(),
            Some(Command::Refresh { path, yes, dry_run }) => {
                refresh::run(path.as_deref().unwrap_or("."), yes, dry_run)
            }
            Some(Command::Migrate { path }) => tools::migrate::run(path.as_deref().unwrap_or(".")),
            Some(Command::Bounce {
                path,
                wet,
                force,
                song: Some(song),
                row,
                seed,
                only_loop,
                tracks,
                ..
            }) => tools::bounce::song::run(
                path.as_deref().unwrap_or("."),
                &song,
                &tools::bounce::song::SongOptions {
                    row,
                    seed,
                    only_loop,
                    tracks,
                    wet,
                    force,
                },
            ),
            Some(Command::Bounce {
                path,
                instrument,
                note,
                hold,
                wet,
                force,
                ..
            }) => tools::bounce::run(
                path.as_deref().unwrap_or("."),
                &tools::bounce::Options {
                    only: instrument,
                    note: note.map(f32::from),
                    hold_ms: hold,
                    wet,
                    force,
                },
            ),
            Some(Command::Dx7 { syx, voice }) => run_dx7_cmd(&syx, voice),
            Some(Command::Word { wav, out }) => run_word_cmd(&wav, out.as_deref()),
            Some(Command::Font { cmd }) => run_font_cmd(cmd),
        };
        finish(result)
    }
}

/// The `nekomata-synth-bench` entry: prints the Plaits per-model
/// benchmark and the voice budget check, and fails when the mixer is over
/// its budget. Headless: no window, no audio device. With no arguments it
/// runs both, in 480-frame buffers; arguments:
///
/// - `--frames N`: the voice budget's buffer size;
/// - `--slow-core`: the voice budget passes or fails on the slow-core
///   budget (ADR 0021) instead;
/// - `--report-only`: the voice budget is reported against the slow-core
///   budget and never fails the run;
/// - `--voices-only`: skip the Plaits benchmark;
/// - `--model NAME`: the voice budget runs only the busiest scenario of
///   the model `NAME` (`synth.NAME`), for profiling one model (#379);
/// - `--headroom`: only measure how many voices stay within the budget the
///   other arguments pick, past the voice limit, and never fail the run.
///   Needs the `voice-headroom` feature.
#[cfg(feature = "synth-bench")]
pub fn synth_bench() -> std::process::ExitCode {
    use audio_engine::voice_budget;
    use std::process::ExitCode;
    let args = match parse_synth_bench_args(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    if args.headroom {
        if !cfg!(feature = "voice-headroom") {
            eprintln!("--headroom needs a build with --features voice-headroom");
            return ExitCode::from(2);
        }
        voice_budget::headroom::report(args.frames, args.gate, args.only);
        return ExitCode::SUCCESS;
    }
    if args.plaits_bench {
        plaits::bench::report();
        println!();
    }
    if voice_budget::report(args.frames, args.gate, args.only) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// What `nekomata-synth-bench`'s arguments ask for ([`synth_bench`]).
#[cfg(any(test, feature = "synth-bench"))]
struct SynthBenchArgs {
    frames: usize,
    gate: audio_engine::voice_budget::Gate,
    plaits_bench: bool,
    headroom: bool,
    only: Option<plaits::Model>,
}

/// Parses `nekomata-synth-bench`'s arguments (without the program name),
/// or says what is wrong with them.
#[cfg(any(test, feature = "synth-bench"))]
fn parse_synth_bench_args(
    mut args: impl Iterator<Item = String>,
) -> std::result::Result<SynthBenchArgs, String> {
    use audio_engine::voice_budget::{self, Gate};
    const USAGE: &str = "usage: nekomata-synth-bench [--frames N] [--slow-core | --report-only] \
                         [--voices-only] [--headroom] [--model NAME]";
    let mut parsed = SynthBenchArgs {
        frames: voice_budget::BUFFER_FRAMES,
        gate: Gate::Budget,
        plaits_bench: true,
        headroom: false,
        only: None,
    };
    let set_gate = |gate: &mut Gate, to: Gate| {
        if *gate != Gate::Budget && *gate != to {
            return Err(format!(
                "--slow-core and --report-only exclude each other; {USAGE}"
            ));
        }
        *gate = to;
        Ok(())
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--frames" => match args.next().and_then(|n| n.parse().ok()) {
                Some(n) if n > 0 => parsed.frames = n,
                _ => return Err("--frames needs a positive number of frames".into()),
            },
            "--slow-core" => set_gate(&mut parsed.gate, Gate::SlowCore)?,
            "--report-only" => set_gate(&mut parsed.gate, Gate::ReportSlowCore)?,
            "--voices-only" => parsed.plaits_bench = false,
            "--headroom" => parsed.headroom = true,
            "--model" => match args
                .next()
                .and_then(|n| plaits::Model::ALL.iter().find(|m| m.lua_name() == n))
            {
                Some(&m) => parsed.only = Some(m),
                None => return Err("--model needs a model's name, such as ADDITIVE".into()),
            },
            other => return Err(format!("unknown argument {other}; {USAGE}")),
        }
    }
    Ok(parsed)
}

/// Whether a fused game was launched with `--fullscreen`. `args` includes
/// the program name, as `std::env::args()` yields it.
#[cfg(desktop)]
fn fused_fullscreen_flag<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter()
        .skip(1)
        .any(|a| a.as_ref() == "--fullscreen")
}

#[cfg(not(android))]
fn finish(result: Result<()>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            crate::msg::err!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// Shows why the game didn't start on the page: there is no window to draw
/// it in. Once the game's loop runs, `start_session` never comes back here.
#[cfg(web)]
fn show_on_page(message: &str) {
    unsafe extern "C" {
        // Defined by `web/neko_message.js` and linked via `--js-library`.
        fn neko_show_message(text: *const std::ffi::c_char);
    }
    let text = std::ffi::CString::new(message.replace('\0', " ")).expect("no NUL is left");
    // SAFETY: a NUL-terminated string that outlives the call, which copies it.
    unsafe { neko_show_message(text.as_ptr()) }
}

#[cfg(not(android))]
fn start_session(path_arg: &str, dev: bool, force_fullscreen: bool) -> Result<()> {
    if dev && is_bundle_path(path_arg) {
        return Err(Error::Cli(
            "live-reload (`nekomata dev`) only works on source projects, not .neko bundles".into(),
        ));
    }
    let vfs = open_project(path_arg, dev)?;
    session::run(vfs, dev, force_fullscreen)
}

/// Whether `path_arg` names a `.neko` bundle.
#[cfg(not(android))]
fn is_bundle_path(path_arg: &str) -> bool {
    Path::new(path_arg)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("neko"))
}

/// [`open_game`], with a `luajit` game handed to `nekomata-jit` where the
/// platform has it (ADR 0012): this returns only when the game runs in
/// this process.
#[cfg(not(android))]
fn open_project(path_arg: &str, case_check: bool) -> Result<std::rc::Rc<dyn vfs::VirtualFs>> {
    let vfs = open_game(path_arg, case_check)?;
    // Bundles and source projects both hand off. Fused mode never
    // does: it runs on the runtime it was fused onto.
    #[cfg(desktop)]
    jit_handoff::maybe_hand_off(&vfs)?;
    Ok(vfs)
}

/// The game `path_arg` names, as `run`, `dev` and `check` take it: a
/// `.neko` bundle, a `.lua` file or a directory with `main.lua`.
/// `case_check` warns when a source project's `require` differs from a
/// file's name only in case.
#[cfg(not(android))]
fn open_game(path_arg: &str, case_check: bool) -> Result<std::rc::Rc<dyn vfs::VirtualFs>> {
    Ok(if is_bundle_path(path_arg) {
        let bundle = Bundle::load_from_path(Path::new(path_arg))
            .map_err(|e| Error::Cli(format!("loading bundle from {path_arg}: {e}")))?;
        std::rc::Rc::new(BundleBacked::new(bundle))
    } else {
        let script_path = cli::resolve_script_path(path_arg)?;
        let mut game = FsBacked::from_script_path(Path::new(&script_path));
        if case_check {
            game = game.with_case_check();
        }
        std::rc::Rc::new(game)
    })
}

/// Runs a game from a bundle: fused mode and the bundle in an Android APK.
#[cfg(any(desktop, android))]
fn run_bundled(bundle: Bundle, force_fullscreen: bool) -> Result<()> {
    let vfs = std::rc::Rc::new(BundleBacked::new(bundle));
    session::run(vfs, false, force_fullscreen)
}

#[cfg(desktop)]
fn run_dx7_cmd(syx: &str, voice: Option<usize>) -> Result<()> {
    let data = std::fs::read(syx).map_err(|e| Error::Cli(format!("{syx}: {e}")))?;
    let text =
        plaits::dx7::syx_to_lua(&data, voice).map_err(|e| Error::Cli(format!("{syx}: {e}")))?;
    print!("{text}");
    Ok(())
}

#[cfg(desktop)]
fn run_word_cmd(wav: &str, out: Option<&str>) -> Result<()> {
    let data = std::fs::read(wav).map_err(|e| Error::Cli(format!("{wav}: {e}")))?;
    let source = std::path::Path::new(wav)
        .file_name()
        .map_or(wav.into(), |n| n.to_string_lossy());
    let text = plaits::lpc_encoder::wav_to_word_file(&data, &source)
        .map_err(|e| Error::Cli(format!("{wav}: {e}")))?;
    match out {
        None => print!("{text}"),
        Some(path) => {
            std::fs::write(path, text).map_err(|e| Error::Cli(format!("{path}: {e}")))?;
        }
    }
    Ok(())
}

#[cfg(desktop)]
fn run_font_cmd(cmd: FontCmd) -> Result<()> {
    match cmd {
        FontCmd::Bake {
            ttf,
            size,
            out,
            scripts,
            no_cjk,
        } => {
            let spec = if no_cjk {
                eprintln!("warning: --no-cjk is deprecated; use --scripts all,-cjk instead");
                "all,-cjk".to_string()
            } else {
                scripts
            };
            let selected = font_bake::parse_scripts(&spec).map_err(crate::Error::Cli)?;
            font_bake::run(
                std::path::Path::new(&ttf),
                size,
                std::path::Path::new(&out),
                &selected,
            )
            .map_err(crate::Error::Cli)
        }
    }
}

#[cfg(desktop)]
fn run_templates_cmd(cmd: TemplatesCmd) -> Result<()> {
    let root = templates::cache_templates_root()?;
    match cmd {
        TemplatesCmd::List => templates::list_cache(&root),
        TemplatesCmd::Clear => templates::clear_cache(&root),
        TemplatesCmd::Add { dir } => {
            let source = templates::Source::release()?;
            let added = source.add_web(&dir)?;
            msg::info!(
                "web exports with nekomata {} now use {}",
                source.version,
                added.display()
            );
            Ok(())
        }
    }
}

#[cfg(all(test, desktop))]
mod tests {
    use super::*;

    fn synth_bench_args(args: &[&str]) -> Result<SynthBenchArgs, String> {
        parse_synth_bench_args(args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn synth_bench_takes_one_gate() {
        use audio_engine::voice_budget::Gate;
        assert!(synth_bench_args(&[]).is_ok_and(|a| a.gate == Gate::Budget));
        assert!(synth_bench_args(&["--slow-core"]).is_ok_and(|a| a.gate == Gate::SlowCore));
        assert!(
            synth_bench_args(&["--report-only", "--frames", "192"])
                .is_ok_and(|a| a.gate == Gate::ReportSlowCore && a.frames == 192)
        );
    }

    #[test]
    fn synth_bench_measures_the_headroom_only_when_asked() {
        use audio_engine::voice_budget::Gate;
        assert!(synth_bench_args(&[]).is_ok_and(|a| !a.headroom));
        assert!(
            synth_bench_args(&["--headroom", "--slow-core"])
                .is_ok_and(|a| a.headroom && a.gate == Gate::SlowCore)
        );
    }

    #[test]
    fn synth_bench_refuses_slow_core_with_report_only() {
        for args in [
            ["--slow-core", "--report-only"],
            ["--report-only", "--slow-core"],
        ] {
            let err = synth_bench_args(&args).err();
            assert!(
                err.as_deref()
                    .is_some_and(|e| e.contains("--slow-core | --report-only")),
                "{args:?}: {err:?}"
            );
        }
    }

    #[test]
    fn no_arguments_parses_to_no_command() {
        let cli = Cli::try_parse_from(["nekomata"]).unwrap();
        assert!(cli.command.is_none());
    }

    #[test]
    fn subcommands_still_parse() {
        let cli = Cli::try_parse_from(["nekomata", "run", "game"]).unwrap();
        assert!(
            matches!(cli.command, Some(Command::Run { path: Some(p), fullscreen: false }) if p == "game")
        );
    }

    #[test]
    fn run_and_dev_take_a_fullscreen_flag() {
        let cli = Cli::try_parse_from(["nekomata", "run", "game", "--fullscreen"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Run {
                fullscreen: true,
                ..
            })
        ));
        let cli = Cli::try_parse_from(["nekomata", "dev", "--fullscreen"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Dev {
                path: None,
                fullscreen: true
            })
        ));
    }

    #[test]
    fn check_takes_a_project_and_a_frame_count() {
        let cli = Cli::try_parse_from(["nekomata", "check"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Check {
                path: None,
                frames: 60,
                report: None,
            })
        ));
        let cli = Cli::try_parse_from(["nekomata", "check", "game", "--frames", "5"]).unwrap();
        assert!(
            matches!(cli.command, Some(Command::Check { path: Some(p), frames: 5, .. }) if p == "game")
        );
    }

    #[test]
    fn init_takes_a_code_editor_it_knows_and_github() {
        let cli = Cli::try_parse_from(["nekomata", "init"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Init {
                path: None,
                editor: None,
                github: false,
            })
        ));
        let cli = Cli::try_parse_from(["nekomata", "init", "game", "--editor", "zed", "--github"])
            .unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Init {
                path: Some(p),
                editor: Some(init::CodeEditor::Zed),
                github: true,
            }) if p == "game"
        ));
        assert!(Cli::try_parse_from(["nekomata", "init", "--editor", "nano"]).is_err());
    }

    #[test]
    fn bounce_takes_a_project_an_instrument_and_its_flags() {
        let cli = Cli::try_parse_from(["nekomata", "bounce"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Bounce {
                path: None,
                instrument: None,
                note: None,
                hold: 500,
                wet: false,
                force: false,
                song: None,
                ..
            })
        ));
        let cli = Cli::try_parse_from([
            "nekomata", "bounce", "game", "laser", "--note", "60", "--hold", "1200", "--wet",
            "--force",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Bounce {
                path: Some(p),
                instrument: Some(i),
                note: Some(60),
                hold: 1200,
                wet: true,
                force: true,
                song: None,
                ..
            }) if p == "game" && i == "laser"
        ));
        assert!(Cli::try_parse_from(["nekomata", "bounce", "--note", "128"]).is_err());
    }

    #[test]
    fn bounce_takes_a_song_and_refuses_the_flags_that_arent_its_own() {
        let parse = |args: &str| {
            Cli::try_parse_from(["nekomata", "bounce"].into_iter().chain(args.split(' ')))
        };
        let cli =
            parse("game --song theme --row 2 --seed 7 --loop --tracks --wet --force").unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Bounce {
                path: Some(p),
                instrument: None,
                wet: true,
                force: true,
                song: Some(s),
                row: 2,
                seed: 7,
                only_loop: true,
                tracks: true,
                ..
            }) if p == "game" && s == "theme"
        ));
        for refused in [
            "game laser --song theme",
            "--song theme --note 60",
            "--song theme --hold 500",
            "--row 2",
            "--seed 7",
            "--loop",
            "--tracks",
        ] {
            assert!(parse(refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn loveify_is_an_unknown_command() {
        let err = match Cli::try_parse_from(["nekomata", "loveify", "game", "out"]) {
            Err(e) => e,
            Ok(_) => panic!("loveify should no longer parse"),
        };
        assert_eq!(err.kind(), clap::error::ErrorKind::InvalidSubcommand);
    }

    #[test]
    fn fused_game_reads_fullscreen_from_its_arguments() {
        assert!(fused_fullscreen_flag(["my_game", "--fullscreen"]));
        assert!(!fused_fullscreen_flag(["my_game"]));
        // The program name is never a flag, even if it looks like one.
        assert!(!fused_fullscreen_flag(["--fullscreen"]));
    }

    #[test]
    fn help_still_prints_usage_and_mentions_drop_window() {
        let err = match Cli::try_parse_from(["nekomata", "--help"]) {
            Err(e) => e,
            Ok(_) => panic!("--help should exit with usage"),
        };
        assert_eq!(err.kind(), clap::error::ErrorKind::DisplayHelp);
        let help = err.to_string();
        assert!(help.contains("Usage: nekomata"), "got: {help}");
        assert!(help.contains("drop window"), "got: {help}");
    }
}
