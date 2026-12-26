//! **Connections** as a game sees them: each test runs a Lua game against
//! a [`TestServer`] and reads what the game logged.

mod arguments;
mod limits;
mod messages;

use std::rc::Rc;
use std::time::{Duration, Instant};

use super::Connections;
use super::test_server::TestServer;
use crate::game::{EngineLink, Game};
use crate::vfs::VirtualFs;

/// How long a test waits for the game to see something.
const PATIENCE: Duration = Duration::from_secs(10);

/// A game with **network access** that connects in `_init` (to the global
/// `Url`, with the global `Opts`) and logs every event as a string in
/// `Log`. `On_event`, when the test's own Lua defines it, sees each event
/// too.
const LOGGER: &str = r#"
function _config() return { network = true } end

local function describe(e)
  if e.type == "message" then
    return (e.binary and "binary " or "text ") .. e.data
  elseif e.type == "close" then
    return "close " .. tostring(e.code) .. " '" .. e.reason .. "' "
      .. (e.clean and "clean" or "unclean")
  elseif e.type == "error" then
    return "error " .. e.message
  end
  return e.type
end

function _init()
  Log = {}
  Conn = net.connect(Url, Opts)
end

function _update()
  for e in Conn:events() do
    Log[#Log + 1] = describe(e)
    if On_event then On_event(e) end
  end
end
"#;

/// [`LOGGER`] connecting to `url`, after `extra`.
fn logger(url: &str, extra: &str) -> String {
    format!("Url = {url:?}\n{extra}\n{LOGGER}")
}

/// A project that is only a `main.lua`.
fn bundled(main: &str) -> Rc<dyn VirtualFs> {
    let mut bundle = crate::bundle::Bundle::new();
    bundle.insert("main.lua", main.as_bytes().to_vec());
    Rc::new(crate::vfs::BundleBacked::new(bundle))
}

/// A Lua game on an engine link that reaches the network, with no window.
struct Online {
    game: Game,
}

impl Online {
    /// Runs `main` as the game's `main.lua`.
    fn run(main: &str) -> Self {
        Self::on(&bundled(main))
    }

    /// Runs the project in `vfs`: one on disk can be edited for a reset or
    /// a live reload.
    fn on(vfs: &Rc<dyn VirtualFs>) -> Self {
        Self::with(vfs, Connections::new())
    }

    fn with(vfs: &Rc<dyn VirtualFs>, connections: Connections) -> Self {
        let id = crate::game_id::GameId::resolve(Some("com.nekomata.test"), None, None);
        let link = EngineLink {
            net: Rc::new(connections),
            ..EngineLink::headless(id)
        };
        let lua_vm = crate::config::declared_lua_vm(vfs);
        let game = Game::build(vfs, true, lua_vm, move |_| Ok(link)).unwrap();
        Self { game }
    }

    /// Runs [`LOGGER`] connecting to `url`, after `extra`.
    fn log(url: &str, extra: &str) -> Self {
        let online = Self::run(&logger(url, extra));
        assert_eq!(online.game.last_error(), None);
        online
    }

    /// Runs one `_update`.
    fn step(&mut self) {
        let frame = self.game.frame();
        let update = frame.callbacks.update.as_ref().expect("the game updates");
        update.call::<()>(1.0 / 60.0).unwrap();
    }

    /// Steps the game until the Lua expression `done` holds.
    #[track_caller]
    fn step_until(&mut self, done: &str) {
        let started = Instant::now();
        while !self.eval::<bool>(&format!("({done}) and true or false")) {
            assert!(
                started.elapsed() < PATIENCE,
                "never saw `{done}`; the log is {:?}",
                self.eval::<Option<Vec<String>>>("Log")
            );
            self.step();
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Steps the game until its connection has closed, and returns every
    /// event it logged.
    #[track_caller]
    fn events_until_close(&mut self) -> Vec<String> {
        self.step_until("Log[#Log] and Log[#Log]:find('^close')");
        self.events()
    }

    /// The events logged so far.
    fn events(&mut self) -> Vec<String> {
        self.eval("Log")
    }

    fn eval<T: mlua::FromLuaMulti>(&mut self, expression: &str) -> T {
        let lua = self.game.frame().lua;
        lua.load(format!("return {expression}")).eval().unwrap()
    }
}
