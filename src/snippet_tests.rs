//! Checks the **completion snippets** the **editor plug-ins** offer
//! (`editors/snippets/lua.json`) against the engine: inserted into a new
//! **project** with its default values, each one passes `nekomata check`,
//! calls only what the engine has, and survives **live reload**.
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, SystemTime};

use serde::Deserialize;

use crate::game::{EngineLink, Game, ScriptReload};
use crate::lua_vm::LuaVm;
use crate::vfs::{FsBacked, VirtualFs};

const SOURCE: &str = "editors/snippets/lua.json";

/// Every completion snippet, by the word that offers it, and where the developer
/// inserts it.
const COMPLETION_SNIPPETS: [(&str, Place); 15] = [
    ("nekoconfig", Place::TopLevel),
    ("nekoinit", Place::TopLevel),
    ("nekoupdate", Place::TopLevel),
    ("nekodraw", Place::TopLevel),
    ("nekomodule", Place::Module),
    ("nekotimer", Place::Update),
    ("nekocooldown", Place::Update),
    ("nekomachine", Place::TopLevel),
    ("nekostate", Place::Machine),
    ("nekomenu", Place::TopLevel),
    ("nekosave", Place::Update),
    ("nekoload", Place::Init),
    ("nekosfx", Place::Update),
    ("nekomusic", Place::Init),
    ("nekosong", Place::Update),
];

#[derive(Clone, Copy, Debug)]
enum Place {
    /// The main script, outside any function.
    TopLevel,
    /// `_init`, once `State` is set.
    Init,
    /// `_update`.
    Update,
    /// A file of its own.
    Module,
    /// The table of states in what `nekomachine` inserts.
    Machine,
}

/// One entry of the source file, with the keys all three code editors read.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CompletionSnippet {
    /// One string: Zed reads only the first of a list.
    prefix: String,
    body: Vec<String>,
    description: String,
}

fn snippets() -> BTreeMap<String, CompletionSnippet> {
    let source = std::fs::read_to_string(SOURCE).unwrap();
    let by_name: BTreeMap<String, CompletionSnippet> = serde_json::from_str(&source).unwrap();
    by_name
        .into_values()
        .map(|snippet| (snippet.prefix.clone(), snippet))
        .collect()
}

/// The Lua a code editor inserts when the developer keeps every default:
/// `${1:text}` becomes `text`, and `$0`, where the cursor ends, nothing.
fn inserted(snippet: &CompletionSnippet) -> String {
    let body = snippet.body.join("\n");
    let mut defaults = BTreeMap::new();
    let mut lua = String::new();
    let mut rest = body.as_str();
    while let Some((before, blank)) = rest.split_once('$') {
        lua.push_str(before);
        if let Some(after) = blank.strip_prefix('0') {
            rest = after;
            continue;
        }
        let (number, default, after) = blank
            .strip_prefix('{')
            .and_then(|b| b.split_once('}'))
            .and_then(|(b, after)| b.split_once(':').map(|(n, d)| (n, d, after)))
            .unwrap_or_else(|| panic!("{}: a blank is `$0` or `${{1:text}}`", snippet.prefix));
        // Zed fills a repeated blank only where it has its text again.
        assert_eq!(
            *defaults.entry(number).or_insert(default),
            default,
            "{}: blank {number} has one default",
            snippet.prefix
        );
        lua.push_str(default);
        rest = after;
    }
    lua + rest
}

/// `lua` with every line that has text `by` levels in.
fn indented(lua: &str, by: usize) -> String {
    lua.lines()
        .map(|line| match line.trim_end() {
            "" => "\n".to_string(),
            line => format!("{}{line}\n", "  ".repeat(by)),
        })
        .collect()
}

/// Puts `text` after the one place `source` has `after`.
fn insert_after(source: &mut String, after: &str, text: &str) {
    assert_eq!(source.matches(after).count(), 1, "{after:?} in:\n{source}");
    let at = source.find(after).unwrap() + after.len();
    source.insert_str(at, text);
}

/// Everything `lua` names in an engine table, such as `gfx.clear`, reached
/// when it runs or not.
fn engine_names(lua: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut locals = Vec::new();
    for line in lua.lines() {
        // Outside the strings and the comment.
        let code: Vec<&str> = line.split('"').step_by(2).collect();
        let code = code.join(" ");
        let code = code.split("--").next().unwrap();
        if let Some(local) = code.trim_start().strip_prefix("local ") {
            locals.extend(local.split_whitespace().next().map(str::to_string));
        }
        names.extend(
            code.split(|c: char| !c.is_ascii_alphanumeric() && !"_.".contains(c))
                .filter(|word| word.starts_with(|c: char| c.is_ascii_lowercase()))
                .filter(|word| word.contains('.'))
                .filter(|word| !locals.iter().any(|l| word.split('.').next() == Some(l)))
                .map(str::to_string),
        );
    }
    names
}

/// A new project in `dir` with the ones of `snippets` that `prefixes`
/// names inserted, and the code a developer adds to use them.
fn project(dir: &Path, snippets: &BTreeMap<String, CompletionSnippet>, prefixes: &[&str]) {
    crate::init::run(dir.to_str().unwrap(), None, false).unwrap();
    let main_lua = dir.join("main.lua");
    let mut main = std::fs::read_to_string(&main_lua).unwrap();
    let (mut top, mut init, mut update) = (String::new(), String::new(), String::new());
    // Nothing is pressed in a check: hold every button, so the code behind
    // one runs too.
    init.push_str("  input.held = function() return true end\n");
    init.push_str("  input.pressed = input.held\n");
    let mut callbacks = String::new();
    let mut engine = String::new();
    for &(prefix, place) in &COMPLETION_SNIPPETS {
        // A state goes in a machine, so it brings one.
        let needed = prefix == "nekomachine" && prefixes.contains(&"nekostate");
        if !prefixes.contains(&prefix) && !needed {
            continue;
        }
        let lua = inserted(&snippets[prefix]);
        for name in engine_names(&lua) {
            engine.push_str(&format!(
                "  assert({name} ~= nil, \"the engine has no {name}\")\n"
            ));
        }
        match place {
            Place::TopLevel if lua.starts_with("function _") => {
                // It takes the place of the callback the new project has.
                let start = lua.lines().next().unwrap();
                let from = main.find(&format!("{start}\n")).unwrap();
                let to = from + main[from..].find("\nend\n").unwrap() + "\nend\n".len();
                main.replace_range(from..to, &format!("{lua}\n"));
            }
            Place::TopLevel => top.push_str(&format!("{lua}\n\n")),
            Place::Init => init.push_str(&indented(&lua, 1)),
            Place::Update => update.push_str(&indented(&lua, 1)),
            Place::Module => {
                std::fs::write(dir.join("enemy.lua"), format!("{lua}\n")).unwrap();
                top.push_str("local Enemy = require(\"enemy\")\n\n");
                init.push_str("  State.enemy = Enemy.new(10, 20)\n");
                update.push_str("  State.enemy:update(dt)\n");
            }
            Place::Machine => {
                insert_after(&mut top, "util.state_machine({\n", &indented(&lua, 1));
                callbacks.push_str("  machine:change(State.walker, \"walk\")\n");
            }
        }
        if prefix == "nekomachine" {
            init.push_str("  State.walker = {}\n  machine:change(State.walker, \"idle\")\n");
            callbacks.push_str("  machine:update(State.walker, dt)\n");
        }
    }
    main.insert_str(0, &top);
    // After the callbacks are in, whichever way they came.
    let end_of = |main: &str, start: &str| {
        let from = main.find(start).unwrap();
        from + main[from..].find("\nend\n").unwrap() + 1
    };
    let at = end_of(&main, "function _init()");
    main.insert_str(at, &init);
    let at = end_of(&main, "function _update(dt)");
    main.insert_str(at, &format!("{update}{callbacks}"));
    // In `_draw`, the one place every engine function exists.
    let at = end_of(&main, "function _draw(dt)");
    main.insert_str(at, &engine);
    std::fs::write(main_lua, main).unwrap();
}

/// Runs `nekomata check` on `dir`, long enough for a timer to run out.
/// `None` when it passes, or the error and the main script it is in.
fn check(dir: &Path) -> Option<String> {
    let report = dir.join("report.json");
    let result = crate::check::run(dir.to_str().unwrap(), 180, Some(&report));
    result.err().map(|_| {
        let report = std::fs::read_to_string(&report).unwrap();
        let main = std::fs::read_to_string(dir.join("main.lua")).unwrap();
        format!("{report}\n{main}")
    })
}

#[test]
fn every_completion_snippet_passes_the_check_in_a_new_project() {
    // The songs play on the one engine.
    let _audio = crate::audio_engine::lock_engine_for_test();
    let snippets = snippets();
    let mut placed: Vec<&str> = COMPLETION_SNIPPETS
        .iter()
        .map(|(prefix, _)| *prefix)
        .collect();
    placed.sort_unstable();
    assert!(
        snippets.keys().eq(&placed),
        "COMPLETION_SNIPPETS says where each goes"
    );
    for prefix in placed {
        assert!(!snippets[prefix].description.is_empty(), "{prefix}");
        let dir = tempfile::tempdir().unwrap();
        project(dir.path(), &snippets, &[prefix]);
        let failure = check(dir.path());
        assert!(failure.is_none(), "{prefix}: {}", failure.unwrap());
    }
    crate::song_registry::stop_all();
}

#[test]
fn a_completion_snippet_that_names_something_the_engine_lacks_fails_even_in_code_that_never_runs() {
    let _audio = crate::audio_engine::lock_engine_for_test();
    let mut snippets = snippets();
    let menu = snippets.get_mut("nekomenu").unwrap();
    menu.body.insert(1, "  neko.gone()".into());
    let dir = tempfile::tempdir().unwrap();
    project(dir.path(), &snippets, &["nekomenu"]);
    let failure = check(dir.path()).expect("the check fails");
    assert!(failure.contains("the engine has no neko.gone"), "{failure}");
}

/// The game id the live reload test saves under.
fn save_id() -> crate::game_id::GameId {
    crate::game_id::GameId::resolve(Some("com.nekomata.snippet-test"), None, None)
}

/// A game stays as it was across a save: its objects and its timers go on,
/// and its song plays again.
#[test]
fn the_completion_snippets_together_survive_live_reload() {
    let _audio = crate::audio_engine::lock_engine_for_test();
    let dir = tempfile::tempdir().unwrap();
    let prefixes = COMPLETION_SNIPPETS.map(|(prefix, _)| prefix);
    project(dir.path(), &snippets(), &prefixes);
    let main_lua = dir.path().join("main.lua");
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&main_lua));
    let mut game = Game::build(&vfs, true, LuaVm::Lua55, |_| {
        Ok(EngineLink::headless(save_id()))
    })
    .unwrap();
    let update = |game: &mut Game| {
        let frame = game.frame();
        frame.callbacks.update.as_ref().unwrap().call::<()>(0.01)
    };
    update(&mut game).unwrap();
    let run = |game: &mut Game, lua: &str| game.frame().lua.load(lua).exec().unwrap();
    run(
        &mut game,
        "Before = { song = Song, enemy = State.enemy, left = State.spawn.left }",
    );

    crate::vfs::touch(&main_lua, SystemTime::now() + Duration::from_secs(60));
    assert_eq!(game.poll_reload(), ScriptReload::Reloaded);
    update(&mut game).unwrap();

    run(
        &mut game,
        r#"
          assert(Song ~= Before.song and song.row(Song) == 0, "the song plays again")
          assert(State.enemy == Before.enemy, "the object is kept")
          assert(getmetatable(State.enemy) == require("enemy"), "with the module's code")
          assert(State.spawn.left < Before.left, "the timer goes on")
          assert(State.walker.state == "walk", "the state is kept")
        "#,
    );
    crate::save::clear_save(&save_id()).unwrap();
    crate::song_registry::stop_all();
}

/// Each plug-in ships a copy, which `just snippets` makes.
#[test]
fn every_copy_of_the_completion_snippets_is_the_source_file() {
    let source = std::fs::read_to_string(SOURCE).unwrap();
    let copies: Vec<_> = std::fs::read_dir("editors")
        .unwrap()
        .map(|entry| entry.unwrap().path().join("snippets/lua.json"))
        .filter(|copy| copy.is_file())
        .collect();
    assert!(!copies.is_empty());
    for copy in copies {
        let same = std::fs::read_to_string(&copy).unwrap() == source;
        assert!(same, "{} differs: run `just snippets`", copy.display());
    }
}
