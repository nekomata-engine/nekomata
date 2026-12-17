//! A project's **sends** settings (ADR 0027): the reverb's and the delay's,
//! read from the optional `sends.lua` at the project root.

use std::time::SystemTime;

use crate::audio_engine::{AudioEngine, Event};
use crate::plaits::{DelaySettings, ReverbSettings};
use crate::vfs::VirtualFs;

/// The sends' settings file, relative to the project root.
pub(crate) const FILE: &str = "sends.lua";

/// Both sends' settings: what a project's `sends.lua` sets, or the
/// engine's defaults ([`Default`]).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Sends {
    pub(crate) reverb: ReverbSettings,
    pub(crate) delay: DelaySettings,
}

/// The project's `sends.lua` as the mixer last got it: the file's mtime
/// then, so a save, a new file or a removed one gives the mixer the new
/// settings.
pub(crate) struct SendsFile {
    mtime: Option<SystemTime>,
}

impl SendsFile {
    /// Reads the project's sends ([`read_project`]) and gives them to
    /// `mixer`.
    pub(crate) fn load(vfs: &dyn VirtualFs, mixer: &AudioEngine) -> Self {
        let mtime = vfs.file_mtime(FILE);
        mixer.post(Event::SetSends(read_project(vfs)));
        Self { mtime }
    }

    /// **Live reload**: when `sends.lua` changed since the last load,
    /// reads it again and gives `mixer` the new settings, under which
    /// tails already ringing carry on. Returns whether it did. A VFS
    /// without mtimes (a **bundle**) never changes.
    pub(crate) fn reload_if_changed(&mut self, vfs: &dyn VirtualFs, mixer: &AudioEngine) -> bool {
        let mtime = vfs.file_mtime(FILE);
        if mtime == self.mtime {
            return false;
        }
        self.mtime = mtime;
        mixer.post(Event::SetSends(read_project(vfs)));
        true
    }
}

/// The sends' settings of the project behind `vfs`: its `sends.lua`
/// read ([`read`]), each problem logged as a warning, or the defaults
/// when it has none.
pub(crate) fn read_project(vfs: &dyn VirtualFs) -> Sends {
    let Some(bytes) = vfs.read_file(FILE) else {
        return Sends::default();
    };
    let (sends, warnings) = read(&String::from_utf8_lossy(&bytes));
    for warning in warnings {
        crate::msg::warn!("{warning}");
    }
    sends
}

/// A section of the file: the settings of one send.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Section {
    Reverb,
    Delay,
}

impl Section {
    /// Every section, in the file's order.
    pub(crate) const ALL: [Section; 2] = [Section::Reverb, Section::Delay];

    /// The section's key in the file.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Section::Reverb => "reverb",
            Section::Delay => "delay",
        }
    }
}

/// A setting a section of the file may set: its key, its range, and
/// where it goes in [`Sends`].
pub(crate) struct Setting {
    pub(crate) section: Section,
    pub(crate) key: &'static str,
    pub(crate) min: f32,
    pub(crate) max: f32,
    field: fn(&mut Sends) -> &mut f32,
}

impl Setting {
    /// The setting's value in `sends`.
    pub(crate) fn get(&self, sends: &Sends) -> f32 {
        let mut sends = *sends;
        *(self.field)(&mut sends)
    }

    /// Sets the setting in `sends` to `v`, kept inside its range.
    pub(crate) fn set(&self, sends: &mut Sends, v: f32) {
        *(self.field)(sends) = v.clamp(self.min, self.max);
    }
}

/// Every setting, by section, in the file's order.
pub(crate) const SETTINGS: [Setting; 8] = [
    unit(Section::Reverb, "decay", |s| &mut s.reverb.decay),
    unit(Section::Reverb, "tone", |s| &mut s.reverb.tone),
    unit(Section::Reverb, "level", |s| &mut s.reverb.level),
    Setting {
        section: Section::Delay,
        key: "time",
        min: crate::plaits::DELAY_MIN_TIME_MS,
        max: crate::plaits::DELAY_MAX_TIME_MS,
        field: |s| &mut s.delay.time_ms,
    },
    unit(Section::Delay, "feedback", |s| &mut s.delay.feedback),
    unit(Section::Delay, "tone", |s| &mut s.delay.tone),
    unit(Section::Delay, "width", |s| &mut s.delay.width),
    unit(Section::Delay, "level", |s| &mut s.delay.level),
];

/// A setting ranging `0..=1`.
const fn unit(section: Section, key: &'static str, field: fn(&mut Sends) -> &mut f32) -> Setting {
    Setting {
        section,
        key,
        min: 0.0,
        max: 1.0,
        field,
    }
}

/// Lua instructions the file may run before it counts as stuck, in
/// steps of [`HOOK_STEP`].
const HOOK_STEP: u32 = 10_000;
const MAX_HOOK_STEPS: u32 = 100;

/// Reads a `sends.lua`'s `text`: the settings it sets, and a warning for
/// each problem found.
///
/// The file runs in an empty Lua state (no standard library, a bound on
/// its work) and must return a table. A file that fails to run or returns
/// something else sets nothing: the defaults apply. Otherwise each setting
/// it gives as a number in range applies; a missing one keeps its default,
/// and one out of range or no number keeps its default with a warning, as
/// does an unknown key.
pub(crate) fn read(text: &str) -> (Sends, Vec<String>) {
    let mut sends = Sends::default();
    let mut warnings = Vec::new();
    if let Err(e) = read_into(text, &mut sends, &mut warnings) {
        warnings.push(format!("{FILE}: {e}; using the default sends"));
        return (Sends::default(), warnings);
    }
    (sends, warnings)
}

/// Runs `text` and reads the table it returns into `sends`, pushing a
/// warning for each setting that doesn't apply. An error means the file
/// as a whole doesn't read.
fn read_into(text: &str, sends: &mut Sends, warnings: &mut Vec<String>) -> Result<(), String> {
    let lua = mlua::Lua::new_with(mlua::StdLib::NONE, mlua::LuaOptions::new())
        .map_err(|e| e.to_string())?;
    let steps = std::cell::Cell::new(0u32);
    lua.set_hook(
        mlua::HookTriggers::new().every_nth_instruction(HOOK_STEP),
        move |_, _| {
            steps.set(steps.get() + 1);
            if steps.get() > MAX_HOOK_STEPS {
                Err(mlua::Error::runtime("it runs too long"))
            } else {
                Ok(mlua::VmState::Continue)
            }
        },
    )
    .map_err(|e| e.to_string())?;
    let value: mlua::Value = lua
        .load(text)
        .set_name(format!("={FILE}"))
        .eval()
        .map_err(|e| e.to_string())?;
    let mlua::Value::Table(root) = value else {
        return Err("it doesn't return a table".into());
    };
    for pair in root.pairs::<mlua::Value, mlua::Value>() {
        let (key, value) = pair.map_err(|e| e.to_string())?;
        let name = key_name(&key);
        let Some(&section) = Section::ALL.iter().find(|s| s.key() == name) else {
            warnings.push(format!("{FILE}: unknown key `{name}`, ignored"));
            continue;
        };
        let mlua::Value::Table(table) = value else {
            warnings.push(format!(
                "{FILE}: `{name}` isn't a table; using its defaults"
            ));
            continue;
        };
        read_section(section, &table, sends, warnings)?;
    }
    Ok(())
}

/// Reads one section's `table` into `sends`.
fn read_section(
    section: Section,
    table: &mlua::Table,
    sends: &mut Sends,
    warnings: &mut Vec<String>,
) -> Result<(), String> {
    let section_key = section.key();
    for pair in table.pairs::<mlua::Value, mlua::Value>() {
        let (key, value) = pair.map_err(|e| e.to_string())?;
        let name = key_name(&key);
        let setting = SETTINGS
            .iter()
            .find(|s| s.section == section && s.key == name);
        let Some(setting) = setting else {
            warnings.push(format!(
                "{FILE}: unknown key `{section_key}.{name}`, ignored"
            ));
            continue;
        };
        let (min, max) = (setting.min, setting.max);
        let number = match value {
            mlua::Value::Integer(i) => Some(i as f32),
            mlua::Value::Number(n) => Some(n as f32),
            _ => None,
        };
        let kept = setting.get(sends);
        match number {
            Some(v) if (min..=max).contains(&v) => setting.set(sends, v),
            Some(v) => warnings.push(format!(
                "{FILE}: `{section_key}.{name}` is {v}, outside {min}-{max}; using {kept}"
            )),
            None => warnings.push(format!(
                "{FILE}: `{section_key}.{name}` is no number; using {kept}"
            )),
        }
    }
    Ok(())
}

/// A table key as the warnings name it.
fn key_name(key: &mlua::Value) -> String {
    match key {
        mlua::Value::String(s) => s.to_string_lossy(),
        other => format!("[{}]", other.type_name()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_engine::{Bus, InstrumentOpts, PartOpts};
    use crate::bundle::Bundle;
    use crate::vfs::{BundleBacked, FsBacked};
    use std::fs;
    use std::time::{Duration, SystemTime};
    use tempfile::TempDir;

    /// A project folder holding `main.lua` and, given `sends`, a
    /// `sends.lua`.
    fn project(sends: Option<&str>) -> TempDir {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("main.lua"), "function _init() end").unwrap();
        if let Some(text) = sends {
            fs::write(dir.path().join(FILE), text).unwrap();
        }
        dir
    }

    fn fs_vfs(dir: &TempDir) -> FsBacked {
        FsBacked::from_script_path(&dir.path().join("main.lua"))
    }

    /// Writes `text` as the project's `sends.lua`, stamped `secs`
    /// seconds past the epoch so a save always reads as new.
    fn save(dir: &TempDir, text: &str, secs: u64) {
        let path = dir.path().join(FILE);
        fs::write(&path, text).unwrap();
        crate::vfs::touch(&path, SystemTime::UNIX_EPOCH + Duration::from_secs(secs));
    }

    const SLOW_ECHO: &str = "return { delay = { time = 900 } }";

    fn slow_echo() -> Sends {
        Sends {
            delay: DelaySettings {
                time_ms: 900.0,
                ..DelaySettings::default()
            },
            ..Sends::default()
        }
    }

    #[test]
    fn a_project_without_the_file_gets_the_defaults_quietly() {
        let dir = project(None);
        crate::msg::take_warnings();
        assert_eq!(read_project(&fs_vfs(&dir)), Sends::default());
        assert_eq!(crate::msg::take_warnings(), Vec::<String>::new());
    }

    #[test]
    fn a_project_file_is_read_and_its_problems_logged() {
        let dir = project(Some(SLOW_ECHO));
        assert_eq!(read_project(&fs_vfs(&dir)), slow_echo());

        let dir = project(Some("return { delay = { time = -1 } }"));
        crate::msg::take_warnings();
        assert_eq!(read_project(&fs_vfs(&dir)), Sends::default());
        assert_eq!(
            crate::msg::take_warnings(),
            ["sends.lua: `delay.time` is -1, outside 1-2000; using 300"]
        );
    }

    #[test]
    fn an_exported_bundle_carries_the_file_and_a_bundled_game_reads_it() {
        let dir = project(Some(SLOW_ECHO));
        let bundle = Bundle::from_project(&dir.path().join("main.lua")).unwrap();
        assert_eq!(bundle.get(FILE), Some(SLOW_ECHO.as_bytes()));

        let mut bytes = Vec::new();
        bundle.serialize(&mut bytes).unwrap();
        let shipped = Bundle::deserialize(&mut std::io::Cursor::new(bytes)).unwrap();
        assert_eq!(read_project(&BundleBacked::new(shipped)), slow_echo());
    }

    #[test]
    fn saving_the_file_reaches_the_mixer_and_a_ringing_tail_rings_on() {
        let dir = project(None);
        save(&dir, "return {}", 1);
        let vfs = fs_vfs(&dir);
        let mixer = AudioEngine::new_for_test();
        let mut file = SendsFile::load(&vfs, &mixer);
        mixer.render_for_test(1);
        assert_eq!(mixer.sends_for_test(), Sends::default());
        assert!(!file.reload_if_changed(&vfs, &mixer), "nothing changed");

        // A note rings in the reverb, and ends.
        let note = InstrumentOpts {
            reverb: Some(1.0),
            ..InstrumentOpts::from(PartOpts::default())
        };
        mixer.post(Event::NoteOn(note.resolve(1, Bus::Sfx)));
        mixer.render_for_test(2400);
        mixer.post(Event::NoteOff { id: 1 });
        mixer.render_for_test(2400);

        // A save that changes the reverb it rings in.
        save(&dir, "return { reverb = { decay = 0.9, tone = 0.2 } }", 2);
        assert!(file.reload_if_changed(&vfs, &mixer), "a save reloads");
        let tail = mixer.render_for_test(2400);
        let longer_room = Sends {
            reverb: ReverbSettings {
                decay: 0.9,
                tone: 0.2,
                ..ReverbSettings::default()
            },
            ..Sends::default()
        };
        assert_eq!(mixer.sends_for_test(), longer_room);
        assert!(tail.iter().any(|s| *s != 0.0), "the tail rings on");

        // Removing the file brings the defaults back.
        fs::remove_file(dir.path().join(FILE)).unwrap();
        assert!(file.reload_if_changed(&vfs, &mixer));
        mixer.render_for_test(1);
        assert_eq!(mixer.sends_for_test(), Sends::default());
    }

    #[test]
    fn saving_the_file_doesnt_rerun_the_script() {
        let dir = project(Some("return {}"));
        let before = fs_vfs(&dir).freshest_lua_mtime();
        save(&dir, SLOW_ECHO, 4_000_000_000);
        assert_eq!(fs_vfs(&dir).freshest_lua_mtime(), before);
        assert!(
            fs_vfs(&dir)
                .lua_files_changed_since(None)
                .iter()
                .all(|f| !f.chunk_name.ends_with(FILE)),
            "a script reload doesn't compile it either"
        );
    }

    #[test]
    fn a_full_file_sets_every_setting() {
        let (sends, warnings) = read(
            "return {
              reverb = { decay = 0.8, tone = 0.25, level = 0.6 },
              delay = { time = 450, feedback = 0.7, tone = 0.3, width = 0.5, level = 0.4 },
            }",
        );
        assert_eq!(warnings, Vec::<String>::new());
        assert_eq!(
            sends,
            Sends {
                reverb: ReverbSettings {
                    decay: 0.8,
                    tone: 0.25,
                    level: 0.6
                },
                delay: DelaySettings {
                    time_ms: 450.0,
                    feedback: 0.7,
                    tone: 0.3,
                    width: 0.5,
                    level: 0.4
                },
            }
        );
    }

    #[test]
    fn a_partial_file_leaves_the_missing_settings_at_their_defaults() {
        let (sends, warnings) = read("return { delay = { time = 120 } }");
        assert_eq!(warnings, Vec::<String>::new());
        assert_eq!(
            sends,
            Sends {
                delay: DelaySettings {
                    time_ms: 120.0,
                    ..DelaySettings::default()
                },
                ..Sends::default()
            }
        );
        assert_eq!(read("return {}"), (Sends::default(), vec![]));
    }

    #[test]
    fn a_malformed_file_warns_and_sets_nothing() {
        for (text, problem) in [
            ("return { reverb = { decay = 0.9 }", "expected"),
            ("return 3", "doesn't return a table"),
            ("", "doesn't return a table"),
            (
                "return { reverb = { decay = 0.9 }, delay = nope.time }",
                "nope",
            ),
            (
                "return { reverb = { decay = string.rep('x', 2) } }",
                "string",
            ),
            ("while true do end", "runs too long"),
        ] {
            let (sends, warnings) = read(text);
            assert_eq!(sends, Sends::default(), "{text}");
            assert_eq!(warnings.len(), 1, "{text}: {warnings:?}");
            assert!(
                warnings[0].starts_with("sends.lua: ") && warnings[0].contains(problem),
                "{text}: {}",
                warnings[0]
            );
        }
    }

    #[test]
    fn a_value_out_of_range_or_no_number_warns_and_keeps_its_default() {
        let (sends, warnings) = read(
            "return {
              reverb = { decay = 1.5, tone = 0.2 },
              delay = { time = 5000, feedback = 'lots', width = 0 },
            }",
        );
        assert_eq!(
            sends,
            Sends {
                reverb: ReverbSettings {
                    tone: 0.2,
                    ..ReverbSettings::default()
                },
                delay: DelaySettings {
                    width: 0.0,
                    ..DelaySettings::default()
                },
            }
        );
        let mut warnings = warnings;
        warnings.sort();
        assert_eq!(
            warnings,
            [
                "sends.lua: `delay.feedback` is no number; using 0.4",
                "sends.lua: `delay.time` is 5000, outside 1-2000; using 300",
                "sends.lua: `reverb.decay` is 1.5, outside 0-1; using 0.5",
            ]
        );
    }

    #[test]
    fn an_unknown_key_or_a_section_that_isnt_a_table_warns() {
        let (sends, mut warnings) =
            read("return { reverb = 0.5, delay = { level = 0.2, tiem = 100 }, chorus = {} }");
        assert_eq!(
            sends,
            Sends {
                delay: DelaySettings {
                    level: 0.2,
                    ..DelaySettings::default()
                },
                ..Sends::default()
            }
        );
        warnings.sort();
        assert_eq!(
            warnings,
            [
                "sends.lua: `reverb` isn't a table; using its defaults",
                "sends.lua: unknown key `chorus`, ignored",
                "sends.lua: unknown key `delay.tiem`, ignored",
            ]
        );
    }
}
