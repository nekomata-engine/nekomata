//! `nekomata migrate`: moves a project from patch files to instrument
//! files (ADR 0021). Each `patches/<name>.lua` becomes
//! `instruments/<name>.lua`, every `require("patches.<name>")` in the
//! project's Lua files links `instruments.<name>` instead, and pattern
//! files name their tracks' sounds `instruments` instead of `patches`.
//! Running it again changes nothing.
//!
//! A patch file's waveform parts become model parts. Each waveform maps
//! to the model and settings whose sound is nearest, measured against the
//! old oscillator (see the tests):
//!
//! | waveform | model | harmonics, timbre, morph | also | level |
//! |---|---|---|---|---|
//! | `SINE` | `FM2` | 0.5, 0, 0.5 (no modulation: a sine) | | × 1.67 |
//! | `SAW` | `VA` | 0.5, 0, 0.48 (the saw alone) | | × 3 |
//! | `SQUARE` | `VA` | 0.5, from the pulse width, 1 (the pulse alone) | | × 4.1 |
//! | `TRIANGLE` | `VA` | 0.5, 0, 0 | `aux = 1` (its triangle) | × 1.76 |
//! | `NOISE` | `PARTICLE` | 0, 1, 0.5 (dense, unfiltered clicks) | `pin` from the softness | × 1.2 to 3 |
//!
//! The models play quieter than the bare waveforms did, so each part's
//! `amp` makes up its level factor (`amp` may go above 1, unlike the
//! volume, which the instrument keeps). A square's
//! `param` (pulse width) sets the timbre the same pulse width needs; a
//! noise's `param` (softness) sets the pitch it is pinned at, as noise
//! never followed the note. The sine, saw and triangle `param` (a phase
//! offset) is dropped, and so is a noise's slide, which never moved it.
//! The envelope becomes a modulator aimed at the level and the slide a
//! modulator aimed at the pitch, as they always played.

use super::patch_doc::{self, PatchDoc};
use super::restricted_loader::{self, Data};
use crate::audio_engine::PatchOpts;
use crate::modulator::{EnvSpec, ModShape, ModSlots};
use crate::plaits::Model;
use std::path::{Path, PathBuf};

/// Where a waveform's sound lands: a model, its controls and output, a
/// pin (noise), and how much louder the instrument plays to match.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Mapped {
    model: Model,
    harmonics: f32,
    timbre: f32,
    morph: f32,
    aux: f32,
    pin: Option<f32>,
    level: f32,
}

/// The model and settings nearest waveform `wave` with shape parameter
/// `param` (see the module doc). An unknown waveform played as a sine.
fn map_waveform(wave: i32, param: f32) -> Mapped {
    let va = |timbre, morph, aux, level| Mapped {
        model: Model::Va,
        harmonics: 0.5,
        timbre,
        morph,
        aux,
        pin: None,
        level,
    };
    match wave {
        // SAW: with timbre 0 the square is silent, and at this morph the
        // saw has no notch.
        1 => va(0.0, 0.48, 0.0, 3.0),
        // SQUARE: at morph 1 the saw is silent; timbre sets the pulse
        // width as `1.3 * timbre - 0.15`, and a duty of d sounds as 1 - d.
        2 => {
            let duty = param.clamp(0.01, 0.99);
            let width = duty.min(1.0 - duty);
            va(round3((width + 0.15) / 1.3), 1.0, 0.0, 4.1)
        }
        // NOISE: white noise low-passed by one pole whose coefficient
        // is `1 - param`. The pin places Particle's filter where the
        // softness put the brightness; the level follows the filter's.
        3 => {
            let c = (1.0 - param).clamp(0.05, 1.0);
            let old_rms = (1.0f32 / 3.0).sqrt() * (c / (2.0 - c)).sqrt();
            Mapped {
                model: Model::Particle,
                harmonics: 0.0,
                timbre: 1.0,
                morph: 0.5,
                aux: 0.0,
                pin: Some((20_000.0 * 2f32.powf(-2.4 * param.clamp(0.0, 1.0))).round()),
                level: old_rms / 0.195,
            }
        }
        // TRIANGLE: VA's aux output, unsynced and unshaped, is a triangle.
        4 => va(0.0, 0.0, 1.0, 1.76),
        // SINE: two-operator FM with no modulation index nor feedback.
        _ => Mapped {
            model: Model::Fm2,
            harmonics: 0.5,
            timbre: 0.0,
            morph: 0.5,
            aux: 0.0,
            pin: None,
            level: 1.67,
        },
    }
}

fn round3(v: f32) -> f32 {
    (v * 1000.0).round() / 1000.0
}

/// A patch file's text as an instrument file's, or `None` when it already
/// is one (no part plays a waveform), or why it can't be migrated.
pub(crate) fn instrument_text(patch_text: &str) -> Result<Option<String>, String> {
    let data = restricted_loader::read_patch_file(patch_text)?;
    let lua = mlua::Lua::new();
    let lua_err = |e: mlua::Error| e.to_string();
    let mlua::Value::Table(table) = to_lua(&lua, &data)? else {
        return Err("it doesn't return a table".into());
    };
    let parts: Vec<mlua::Table> = match table.raw_get::<Option<mlua::Table>>("parts") {
        Ok(Some(list)) => list
            .sequence_values::<mlua::Table>()
            .collect::<mlua::Result<_>>()
            .map_err(|_| "`parts` must be a list of tables".to_string())?,
        Ok(None) => vec![table.clone()],
        Err(_) => return Err("`parts` must be a list of tables".into()),
    };
    // Each waveform part (one without a model played a sine): its
    // mapping and the flat envelope and slide it played.
    let mut migrated = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        if part.contains_key("model").map_err(lua_err)? {
            continue;
        }
        let num = |key: &str| part.raw_get::<Option<f32>>(key).map_err(lua_err);
        let wave = part.raw_get::<Option<i32>>("wave").map_err(lua_err)?;
        let mapped = map_waveform(wave.unwrap_or(0), num("param")?.unwrap_or(0.5));
        let d = EnvSpec::default_ahd();
        let env = EnvSpec {
            attack_ms: num("attack")?.unwrap_or(d.attack_ms),
            hold_ms: num("hold")?.unwrap_or(d.hold_ms),
            decay_ms: num("decay")?.unwrap_or(d.decay_ms),
            sustain: num("sustain")?.unwrap_or(d.sustain),
            release_ms: num("release")?.unwrap_or(d.release_ms),
        };
        let shape = ModShape::from_i32(
            part.raw_get::<Option<i32>>("shape")
                .map_err(lua_err)?
                .unwrap_or(0),
        );
        let slide = if mapped.pin.is_some() {
            0.0
        } else {
            num("slide")?.unwrap_or(0.0)
        };
        let slide_ms = num("slide_ms")?.unwrap_or(env.decay_ms);
        for key in [
            "wave", "param", "shape", "attack", "hold", "decay", "sustain", "release", "slide",
            "slide_ms",
        ] {
            part.raw_set(key, mlua::Value::Nil).map_err(lua_err)?;
        }
        part.raw_set("model", mapped.model as i32)
            .map_err(lua_err)?;
        part.raw_set("harmonics", mapped.harmonics)
            .map_err(lua_err)?;
        part.raw_set("timbre", mapped.timbre).map_err(lua_err)?;
        part.raw_set("morph", mapped.morph).map_err(lua_err)?;
        part.raw_set("aux", mapped.aux).map_err(lua_err)?;
        if let Some(hz) = mapped.pin {
            part.raw_set("pin", hz).map_err(lua_err)?;
        }
        migrated.push((
            i,
            mapped,
            ModSlots::flat(shape, env, slide, slide_ms),
            slide_ms,
        ));
    }
    if migrated.is_empty() {
        return Ok(None);
    }
    // Each part makes up its model's level with its amp, which (unlike
    // the volume) may go above 1, so the instrument keeps its volume.
    for (i, mapped, ..) in &migrated {
        parts[*i]
            .raw_set("amp", round3(mapped.level))
            .map_err(lua_err)?;
    }
    let mut opts = PatchOpts::from_lua_table(&table).map_err(|e| match e {
        mlua::Error::RuntimeError(reason) => reason,
        other => other.to_string(),
    })?;
    for (i, _, mods, slide_ms) in migrated {
        let part = opts.parts[i].as_mut().expect("a part the table lists");
        part.mods = Some(mods);
        part.slide_ms = Some(slide_ms);
    }
    Ok(Some(patch_doc::save(&PatchDoc::from_opts(opts))))
}

/// `data` as a Lua value in `lua`.
fn to_lua(lua: &mlua::Lua, data: &Data) -> Result<mlua::Value, String> {
    let lua_err = |e: mlua::Error| e.to_string();
    Ok(match data {
        Data::Bool(b) => mlua::Value::Boolean(*b),
        Data::Int(i) => mlua::Value::Integer(*i),
        Data::Num(n) => mlua::Value::Number(*n),
        Data::Str(s) => mlua::Value::String(lua.create_string(s).map_err(lua_err)?),
        Data::Table(entries) => {
            let t = lua.create_table().map_err(lua_err)?;
            for (k, v) in entries {
                t.raw_set(to_lua(lua, k)?, to_lua(lua, v)?)
                    .map_err(lua_err)?;
            }
            mlua::Value::Table(t)
        }
        Data::InstrumentLink(_) => return Err("it links another instrument".into()),
        Data::WordLink(_) => {
            return Err("it links word files; move it to instruments/ by hand".into());
        }
    })
}

/// What [`migrate_project`] did.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Report {
    /// Patch files rewritten as instrument files, by name.
    pub migrated: Vec<String>,
    /// Files already instrument files, moved as they were.
    pub moved: Vec<String>,
    /// Patch files left where they are, and why.
    pub skipped: Vec<(String, String)>,
    /// Lua files whose links (or pattern files whose `patches` key) were
    /// rewritten, relative to the project.
    pub relinked: Vec<PathBuf>,
}

/// Migrates the project at `dir` (see the module doc).
pub(crate) fn migrate_project(dir: &Path) -> Result<Report, String> {
    let io = |what: &Path, e: std::io::Error| format!("{}: {e}", what.display());
    let mut report = Report::default();
    let patches = dir.join("patches");
    let instruments = dir.join("instruments");
    if patches.is_dir() {
        let mut files: Vec<PathBuf> = std::fs::read_dir(&patches)
            .map_err(|e| io(&patches, e))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "lua"))
            .collect();
        files.sort();
        for from in files {
            let name = from
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let to = instruments.join(format!("{name}.lua"));
            if to.exists() {
                let reason = format!("instruments/{name}.lua already exists");
                report.skipped.push((name, reason));
                continue;
            }
            let text = std::fs::read_to_string(&from).map_err(|e| io(&from, e))?;
            let new_text = match instrument_text(&text) {
                Ok(t) => t,
                Err(reason) => {
                    report.skipped.push((name, reason));
                    continue;
                }
            };
            std::fs::create_dir_all(&instruments).map_err(|e| io(&instruments, e))?;
            match new_text {
                Some(t) => {
                    std::fs::write(&to, t).map_err(|e| io(&to, e))?;
                    std::fs::remove_file(&from).map_err(|e| io(&from, e))?;
                    report.migrated.push(name);
                }
                None => {
                    std::fs::rename(&from, &to).map_err(|e| io(&from, e))?;
                    report.moved.push(name);
                }
            }
        }
        // Only an emptied folder goes.
        let _ = std::fs::remove_dir(&patches);
    }
    let mut lua_files = Vec::new();
    collect_lua_files(dir, &mut lua_files);
    lua_files.sort();
    for path in lua_files {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let rel = path.strip_prefix(dir).unwrap_or(&path).to_path_buf();
        let mut new = relink(&text);
        if rel.starts_with("patterns") {
            new = rename_patches_key(&new);
        }
        if new != text {
            std::fs::write(&path, new).map_err(|e| io(&path, e))?;
            report.relinked.push(rel);
        }
    }
    Ok(report)
}

/// The `.lua` files under `dir`, skipping hidden folders and the folders a
/// project's build writes.
fn collect_lua_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for path in entries.filter_map(|e| e.ok().map(|e| e.path())) {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        let name = name.unwrap_or_default();
        if path.is_dir() {
            if !name.starts_with('.') && name != "export" && name != "target" {
                collect_lua_files(&path, out);
            }
        } else if name.ends_with(".lua") {
            out.push(path);
        }
    }
}

/// `text` with every `require("patches.<name>")` (any quotes, with or
/// without parentheses) linking `instruments.<name>`.
fn relink(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("require") {
        let starts_word = !rest[..at].chars().next_back().is_some_and(is_ident_char);
        let after_at = at + "require".len();
        out.push_str(&rest[..after_at]);
        rest = &rest[after_at..];
        if !starts_word {
            continue;
        }
        let mut i = rest.len() - rest.trim_start().len();
        if rest[i..].starts_with('(') {
            i += 1;
            i += rest[i..].len() - rest[i..].trim_start().len();
        }
        let arg = &rest[i..];
        if let Some(q) = arg.chars().next().filter(|c| *c == '"' || *c == '\'')
            && arg[1..].starts_with("patches.")
        {
            out.push_str(&rest[..i]);
            out.push(q);
            out.push_str("instruments.");
            rest = &arg[1 + "patches.".len()..];
        }
    }
    out.push_str(rest);
    out
}

/// `text` with a `patches = ` key named `instruments` instead.
fn rename_patches_key(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("patches") {
        let before_ok = !rest[..at]
            .chars()
            .next_back()
            .is_some_and(|c| is_ident_char(c) || c == '.' || c == '"' || c == '\'');
        let after = &rest[at + "patches".len()..];
        let trimmed = after.trim_start();
        let is_key = before_ok
            && !after.starts_with(is_ident_char)
            && trimmed.starts_with('=')
            && !trimmed.starts_with("==");
        out.push_str(&rest[..at]);
        out.push_str(if is_key { "instruments" } else { "patches" });
        rest = after;
    }
    out.push_str(rest);
    out
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The `nekomata migrate` command: migrates the project at `path` and says
/// what it did.
pub(crate) fn run(path: &str) -> crate::error::Result<()> {
    let dir = Path::new(path);
    let dir = if dir.is_file() {
        dir.parent().unwrap_or(Path::new("."))
    } else {
        dir
    };
    let report = migrate_project(dir).map_err(crate::error::Error::Cli)?;
    for name in &report.migrated {
        println!("patches/{name}.lua -> instruments/{name}.lua");
    }
    for name in &report.moved {
        println!("patches/{name}.lua -> instruments/{name}.lua (already an instrument)");
    }
    for path in &report.relinked {
        println!("relinked {}", path.display());
    }
    for (name, reason) in &report.skipped {
        eprintln!("skipped patches/{name}.lua: {reason}");
    }
    if report == Report::default() {
        println!("nothing to migrate in {}", dir.display());
    }
    println!(
        "Sounds written in game code (synth.sfx and pattern.compile tables) aren't migrated: \
         give each part a `model` and name a pattern's sounds `instruments` (see \
         NEKOMATA_MANUAL.md, \"Migrating from patches\")."
    );
    if report.skipped.is_empty() {
        Ok(())
    } else {
        Err(crate::error::Error::Cli(format!(
            "{} patch file(s) not migrated",
            report.skipped.len()
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_engine::{AudioEngine, Bus};
    use crate::synth::SAMPLE_RATE;

    const WINDOW_MS: usize = 20;
    const WINDOWS: usize = 15;

    /// `opts` played held for 300 ms: each 20 ms window's RMS level and
    /// pitch.
    fn profile(opts: PatchOpts) -> Vec<(f32, f32)> {
        let n = SAMPLE_RATE as usize * WINDOW_MS / 1000;
        let mono = AudioEngine::render_alone_for_test(opts.resolve(1, Bus::Sfx), n * WINDOWS);
        (0..WINDOWS)
            .map(|i| {
                let w = &mono[i * n..(i + 1) * n];
                let rms = (w.iter().map(|s| s * s).sum::<f32>() / w.len() as f32).sqrt();
                // Pitch over the window and its neighbours, so a low,
                // falling note still shows two cycles.
                let around = &mono[i.saturating_sub(1) * n..((i + 2) * n).min(mono.len())];
                (rms, pitch_hz(around))
            })
            .collect()
    }

    /// The pitch of `w` in Hz from its rising zero crossings, placed
    /// between samples; 0 with fewer than two.
    fn pitch_hz(w: &[f32]) -> f32 {
        let rising: Vec<f32> = w
            .windows(2)
            .enumerate()
            .filter(|(_, p)| p[0] < 0.0 && p[1] >= 0.0)
            .map(|(i, p)| i as f32 + p[0] / (p[0] - p[1]))
            .collect();
        match (rising.first(), rising.last()) {
            (Some(a), Some(b)) if b > a => (rising.len() - 1) as f32 * SAMPLE_RATE as f32 / (b - a),
            _ => 0.0,
        }
    }

    const HEADER: &str = "-- Instrument file written by the nekomata instrument editor.\n\
        -- Hand edits that aren't plain data are lost when the editor saves.\n";

    /// The band example's patch files as they were, each with the level
    /// and pitch of its 20 ms windows held for 300 ms, recorded from the
    /// waveform oscillator before it was retired. Noise had no pitch.
    /// A patch file's name, its text, and its windows' level and pitch.
    type Recorded = (&'static str, &'static str, &'static [(f32, f32)]);

    const BAND: [Recorded; 6] = [
        (
            "bass",
            "return {\n  wave = synth.SQUARE,\n  param = 0.25,\n  freq = 110,\n  volume = 0.22,\n  shape = synth.AHD,\n  attack = 2,\n  hold = 60,\n  decay = 90,\n}\n",
            &[
                (0.2092, 110.0),
                (0.2165, 110.0),
                (0.2165, 110.0),
                (0.1980, 110.0),
                (0.1510, 110.0),
                (0.1033, 110.0),
                (0.0556, 117.0),
                (0.0131, 121.0),
            ],
        ),
        (
            "coin",
            "return {\n  wave = synth.SQUARE,\n  param = 0.5,\n  freq = 988,\n  volume = 0.25,\n  shape = synth.AHD,\n  attack = 1,\n  hold = 40,\n  decay = 120,\n  slide = 12,\n  slide_ms = 40,\n}\n",
            &[
                (0.2408, 1429.0),
                (0.2449, 1618.0),
                (0.2274, 1876.0),
                (0.1877, 1976.0),
                (0.1473, 1976.0),
                (0.1065, 1976.0),
                (0.0656, 1976.0),
                (0.0259, 1976.0),
            ],
        ),
        (
            "hat",
            "return {\n  wave = synth.NOISE,\n  param = 0.2,\n  freq = 4000,\n  volume = 0.12,\n  shape = synth.DRUM,\n  attack = 1,\n  hold = 0,\n  decay = 35,\n}\n",
            &[(0.0347, 0.0), (0.0048, 0.0)],
        ),
        (
            "kick",
            "return {\n  wave = synth.SINE,\n  param = 0,\n  freq = 110,\n  volume = 0.6,\n  shape = synth.DRUM,\n  attack = 1,\n  hold = 0,\n  decay = 140,\n  slide = -24,\n  slide_ms = 60,\n}\n",
            &[
                (0.3487, 75.0),
                (0.2660, 61.0),
                (0.1598, 38.0),
                (0.1152, 31.0),
                (0.0642, 28.0),
                (0.0263, 0.0),
                (0.0054, 34.0),
            ],
        ),
        (
            "lead",
            "return {\n  wave = synth.TRIANGLE,\n  param = 0,\n  freq = 440,\n  volume = 0.6,\n  shape = synth.ADSR,\n  attack = 6,\n  decay = 120,\n  sustain = 0.6,\n  release = 80,\n}\n",
            &[
                (0.2846, 440.0),
                (0.3032, 440.0),
                (0.2783, 440.0),
                (0.2634, 440.0),
                (0.2398, 440.0),
                (0.2194, 440.0),
                (0.2052, 440.0),
                (0.2005, 440.0),
                (0.2043, 440.0),
                (0.2020, 440.0),
                (0.2023, 440.0),
                (0.2042, 440.0),
                (0.2005, 440.0),
                (0.2043, 440.0),
                (0.2020, 440.0),
            ],
        ),
        (
            "pad",
            "return {\n  wave = synth.SAW,\n  param = 0,\n  freq = 220,\n  volume = 0.1,\n  shape = synth.ADSR,\n  attack = 120,\n  decay = 200,\n  sustain = 0.8,\n  release = 300,\n}\n",
            &[
                (0.0057, 220.0),
                (0.0141, 220.0),
                (0.0253, 220.0),
                (0.0327, 220.0),
                (0.0437, 220.0),
                (0.0536, 220.0),
                (0.0551, 220.0),
                (0.0583, 220.0),
                (0.0529, 220.0),
                (0.0542, 220.0),
                (0.0531, 220.0),
                (0.0496, 220.0),
                (0.0523, 220.0),
                (0.0474, 220.0),
                (0.0484, 220.0),
            ],
        ),
    ];

    fn old_patch(text: &str) -> String {
        format!("{HEADER}{text}")
    }

    #[test]
    fn each_band_patch_file_migrates_to_an_instrument_that_keeps_its_pitch_and_level() {
        for (name, text, old) in BAND {
            let migrated = instrument_text(&old_patch(text))
                .unwrap()
                .expect("a patch file to migrate");
            let doc = patch_doc::load(&migrated)
                .unwrap_or_else(|e| panic!("{name}: the instrument file opens: {e}\n{migrated}"));
            let new = profile(doc.to_opts());
            let peak = old.iter().map(|(rms, _)| *rms).fold(0.0, f32::max);
            for (i, ((old_rms, old_hz), (rms, hz))) in old.iter().zip(&new).enumerate() {
                if *old_rms < peak * 0.15 {
                    continue;
                }
                let what = format!("{name}, {} ms\n{migrated}", i * WINDOW_MS);
                assert!(
                    (rms / old_rms - 1.0).abs() < 0.25,
                    "{what}: level {rms}, was {old_rms}"
                );
                if *old_hz > 0.0 {
                    assert!(
                        (hz / old_hz - 1.0).abs() < 0.06,
                        "{what}: pitch {hz} Hz, was {old_hz} Hz"
                    );
                }
            }
        }
    }

    /// A patch file's name, its text, and the retired waveform's level as
    /// a function of its phase `0..1`.
    type Loud = (&'static str, &'static str, fn(f32) -> f32);

    /// Loud patch files, beyond the band's quiet ones.
    const LOUD: [Loud; 5] = [
        (
            "square at full volume",
            "return { wave = synth.SQUARE, freq = 220, volume = 1, shape = synth.ADSR, attack = 1, decay = 1, sustain = 1 }",
            |ph| if ph < 0.5 { 1.0 } else { -1.0 },
        ),
        (
            "saw at 0.8",
            "return { wave = synth.SAW, freq = 220, volume = 0.8, shape = synth.ADSR, attack = 1, decay = 1, sustain = 1 }",
            |ph| 2.0 * ph - 1.0,
        ),
        (
            "jumper's jump",
            "return { wave = synth.SQUARE, freq = 220, slide = 18, slide_ms = 90, volume = 0.35, decay = 110 }",
            |ph| if ph < 0.5 { 1.0 } else { -1.0 },
        ),
        (
            "jumper's coin",
            "return { wave = synth.SQUARE, freq = 880, slide = 0, volume = 0.3, decay = 70 }",
            |ph| if ph < 0.5 { 1.0 } else { -1.0 },
        ),
        (
            "jumper's coin, second blip",
            "return { wave = synth.SQUARE, freq = 1320, slide = 7, slide_ms = 60, volume = 0.3, attack = 60, decay = 90 }",
            |ph| if ph < 0.5 { 1.0 } else { -1.0 },
        ),
    ];

    /// Each 20 ms window's RMS level of a retired waveform patch as the
    /// mixer played it: `wave` at the patch's volume under its envelope
    /// (the engine's own [`Envelope`](crate::modulator::Envelope)),
    /// soft-clipped. The level of a square or a saw doesn't depend on its
    /// pitch, so the slide is left out.
    fn old_levels(text: &str, wave: fn(f32) -> f32) -> Vec<f32> {
        let lua = mlua::Lua::new();
        let data = restricted_loader::read_patch_file(text).unwrap();
        let mlua::Value::Table(t) = to_lua(&lua, &data).unwrap() else {
            panic!("a patch file returns a table");
        };
        let num = |k: &str, d: f32| t.get::<Option<f32>>(k).unwrap().unwrap_or(d);
        let d = EnvSpec::default_ahd();
        let mut env = crate::modulator::Envelope::new(
            ModShape::from_i32(t.get::<Option<i32>>("shape").unwrap().unwrap_or(0)),
            num("attack", d.attack_ms),
            num("hold", d.hold_ms),
            num("decay", d.decay_ms),
            num("sustain", d.sustain),
            num("release", d.release_ms),
        );
        let (freq, volume) = (num("freq", 440.0), num("volume", 1.0));
        let n = SAMPLE_RATE as usize * WINDOW_MS / 1000;
        let mono: Vec<f32> = (0..n * WINDOWS)
            .map(|i| {
                let ph = (i as f32 * freq / SAMPLE_RATE as f32).fract();
                (volume * wave(ph) * env.tick(true)).tanh()
            })
            .collect();
        mono.chunks(n)
            .map(|w| (w.iter().map(|s| s * s).sum::<f32>() / w.len() as f32).sqrt())
            .collect()
    }

    #[test]
    fn a_loud_patch_file_migrates_to_an_instrument_as_loud_as_it_was() {
        for (name, text, wave) in LOUD {
            let old = old_levels(text, wave);
            let migrated = instrument_text(text).unwrap().unwrap();
            let new = profile(patch_doc::load(&migrated).unwrap().to_opts());
            let peak = old.iter().copied().fold(0.0, f32::max);
            for (i, (old, (rms, _))) in old.iter().zip(&new).enumerate() {
                if *old < peak * 0.15 {
                    continue;
                }
                assert!(
                    (rms / old - 1.0).abs() < 0.25,
                    "{name}, {} ms: level {rms}, was {old}\n{migrated}",
                    i * WINDOW_MS
                );
            }
        }
    }

    /// The held tone a one-line patch file migrates to, 200 ms of it at
    /// 220 Hz after its attack.
    fn migrated_tone(fields: &str) -> Vec<f32> {
        let text = format!(
            "return {{ {fields}, freq = 220, volume = 0.2, shape = synth.ADSR, \
             attack = 1, decay = 1, sustain = 1 }}"
        );
        let migrated = instrument_text(&text).unwrap().unwrap();
        let opts = patch_doc::load(&migrated).unwrap().to_opts();
        let n = SAMPLE_RATE as usize / 1000;
        AudioEngine::render_alone_for_test(opts.resolve(1, Bus::Sfx), 300 * n)[100 * n..].to_vec()
    }

    /// The power of `mono` at `hz` (Goertzel).
    fn power_at(mono: &[f32], hz: f32) -> f32 {
        let w = std::f32::consts::TAU * hz / SAMPLE_RATE as f32;
        let coeff = 2.0 * w.cos();
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        for &x in mono {
            let s0 = x + coeff * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        s1 * s1 + s2 * s2 - coeff * s1 * s2
    }

    #[test]
    fn each_waveform_migrates_to_a_model_with_the_waveforms_harmonics() {
        // Each waveform's harmonics 2 to 7 in dB against its fundamental,
        // from its Fourier series; `None` where it has none.
        let db = |amp: f32| 20.0 * amp.log10();
        let odd = move |n: usize, amp: f32| (n % 2 == 1).then(|| db(amp));
        let quarter_pulse = move |n: usize| {
            let a = (n as f32 * std::f32::consts::FRAC_PI_4).sin().abs() / n as f32;
            (a > 1e-3).then(|| db(a / std::f32::consts::FRAC_1_SQRT_2))
        };
        type Series<'a> = (&'a str, &'a dyn Fn(usize) -> Option<f32>);
        let series: [Series; 5] = [
            ("wave = synth.SINE", &|_| None),
            ("wave = synth.SAW", &|n| Some(db(1.0 / n as f32))),
            ("wave = synth.SQUARE, param = 0.5", &|n| {
                odd(n, 1.0 / n as f32)
            }),
            ("wave = synth.SQUARE, param = 0.25", &quarter_pulse),
            ("wave = synth.TRIANGLE", &|n| odd(n, 1.0 / (n * n) as f32)),
        ];
        for (fields, want) in series {
            let tone = migrated_tone(fields);
            let fundamental = power_at(&tone, 220.0);
            for n in 2..=7 {
                let got = 10.0 * (power_at(&tone, 220.0 * n as f32) / fundamental).log10();
                match want(n) {
                    Some(want) => assert!(
                        (got - want).abs() < 1.5,
                        "{fields}: harmonic {n} at {got:.1} dB, want {want:.1} dB"
                    ),
                    None => assert!(
                        got < -30.0,
                        "{fields}: harmonic {n} at {got:.1} dB, want none"
                    ),
                }
            }
        }
    }

    #[test]
    fn noise_migrates_to_pinned_noise_as_bright_as_its_softness_left_it() {
        // The old noise's brightness (RMS of the sample-to-sample step over
        // RMS) at each softness, recorded from its oscillator: white noise
        // is √2.
        let rms = |s: &[f32]| (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt();
        for (param, old) in [(0.0, 1.410), (0.2, 1.249), (0.5, 1.010), (0.8, 0.651)] {
            let tone = migrated_tone(&format!("wave = synth.NOISE, param = {param}"));
            let steps: Vec<f32> = tone.windows(2).map(|w| w[1] - w[0]).collect();
            let bright = rms(&steps) / rms(&tone);
            assert!(
                (bright / old - 1.0).abs() < 0.15,
                "softness {param}: brightness {bright}, was {old}"
            );
        }
        let text = "return { wave = synth.NOISE, slide = 12 }";
        let doc = patch_doc::load(&instrument_text(text).unwrap().unwrap()).unwrap();
        let part = doc.to_opts().resolve(1, Bus::Sfx).parts[0].unwrap();
        assert!(part.pin_hz.is_some(), "noise never followed the note");
        assert_eq!(part.mods.count(), 1, "nor slid: only the level modulator");
    }

    #[test]
    fn a_migrated_slide_holds_forever() {
        let text = "return { wave = synth.SQUARE, slide = 12, slide_ms = 40 }";
        let migrated = instrument_text(text).unwrap().unwrap();
        assert!(migrated.contains("hold = synth.FOREVER"), "{migrated}");
    }

    #[test]
    fn a_patch_file_with_no_waveform_part_is_already_an_instrument_file() {
        let text = "return { model = synth.VA, freq = 220 }\n";
        assert_eq!(instrument_text(text), Ok(None));
    }

    #[test]
    fn a_patch_file_that_is_not_plain_data_is_left_with_the_reason() {
        let reason = instrument_text("return { wave = math.pi }").unwrap_err();
        assert!(reason.contains("math"), "{reason}");
    }

    #[test]
    fn a_two_part_patch_file_migrates_each_waveform_part_and_balances_their_levels() {
        let text = "return { volume = 0.2, parts = { { wave = synth.SQUARE }, \
                    { wave = synth.SINE, transpose = 12, delay = 30 } } }";
        let doc = patch_doc::load(&instrument_text(text).unwrap().unwrap()).unwrap();
        let p = doc.to_opts().resolve(1, Bus::Sfx);
        let [a, b] = p.parts.map(Option::unwrap);
        assert_eq!(p.volume, 0.2, "the instrument keeps its volume");
        assert_eq!(a.tone.amp, 4.1, "the square's level factor");
        assert_eq!(b.tone.amp, 1.67, "the sine's own factor");
        assert_eq!((b.transpose, b.delay_ms), (12.0, 30.0), "placement kept");
    }

    /// A project folder holding `files` (path, text).
    fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        dir
    }

    fn read(dir: &tempfile::TempDir, path: &str) -> Option<String> {
        std::fs::read_to_string(dir.path().join(path)).ok()
    }

    #[test]
    fn migrating_a_project_moves_its_patch_files_and_relinks_its_lua_files_once() {
        let pattern = "return {\n  tracks = { bass = { \"A2\" } },\n  opts = {\n    \
                       patches = {\n      bass = require(\"patches.bass\"),\n    },\n  },\n}\n";
        let main = "local coin = require('patches.coin')\nlocal patches = 3\n\
                    local x = require (\"patterns.verse\")\n";
        let bass = old_patch(BAND[0].1);
        let dir = project(&[
            ("patches/bass.lua", &bass),
            ("patches/coin.lua", "return { model = synth.VA }\n"),
            ("patches/odd.lua", "return { wave = 1 + 1 }\n"),
            ("patterns/verse.lua", pattern),
            ("main.lua", main),
        ]);
        let report = migrate_project(dir.path()).unwrap();
        assert_eq!(report.migrated, ["bass"]);
        assert_eq!(report.moved, ["coin"]);
        assert_eq!(report.skipped.len(), 1, "{:?}", report.skipped);
        assert_eq!(report.skipped[0].0, "odd");
        assert_eq!(
            report.relinked,
            [
                PathBuf::from("main.lua"),
                PathBuf::from("patterns/verse.lua")
            ]
        );

        assert_eq!(read(&dir, "patches/bass.lua"), None);
        assert!(
            read(&dir, "instruments/bass.lua")
                .unwrap()
                .contains("synth.VA")
        );
        assert_eq!(
            read(&dir, "instruments/coin.lua").as_deref(),
            Some("return { model = synth.VA }\n"),
            "an instrument file moves unchanged"
        );
        assert!(read(&dir, "patches/odd.lua").is_some(), "left in place");
        assert_eq!(
            read(&dir, "patterns/verse.lua").unwrap(),
            pattern
                .replace("patches = {", "instruments = {")
                .replace("patches.bass", "instruments.bass")
        );
        assert_eq!(
            read(&dir, "main.lua").unwrap(),
            main.replace("'patches.coin'", "'instruments.coin'"),
            "game code keeps its own `patches` names"
        );

        let again = migrate_project(dir.path()).unwrap();
        assert!(again.migrated.is_empty() && again.moved.is_empty());
        assert!(again.relinked.is_empty(), "nothing left to relink");
        assert_eq!(again.skipped.len(), 1, "the file it can't read stays");
    }

    #[test]
    fn a_patch_file_whose_instrument_file_exists_is_left_alone() {
        let bass = old_patch(BAND[0].1);
        let dir = project(&[
            ("patches/bass.lua", &bass),
            ("instruments/bass.lua", "return { model = synth.FM2 }\n"),
        ]);
        let report = migrate_project(dir.path()).unwrap();
        assert_eq!(report.skipped[0].0, "bass");
        assert_eq!(
            read(&dir, "instruments/bass.lua").as_deref(),
            Some("return { model = synth.FM2 }\n")
        );
    }
}
