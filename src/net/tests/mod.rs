//! **Connections** as a game sees them: each test runs a Lua game against
//! a [`TestServer`] and reads what the game logged.

mod arguments;
mod example;
mod lifecycle;
mod limits;
mod messages;
mod tls;

use std::rc::Rc;
use std::sync::mpsc::{Receiver, channel};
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

/// A URL on `127.0.0.1` that nothing listens on.
fn unreachable_url() -> String {
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    format!("ws://{}", free.local_addr().unwrap())
}

/// A bare server that says when each client hangs up, however it does.
fn silent_server() -> (TestServer, Receiver<()>) {
    let (hung_up, hangups) = channel();
    let server = TestServer::tcp(move |mut stream| {
        let _ = std::io::copy(&mut stream, &mut std::io::sink());
        let _ = hung_up.send(());
    });
    (server, hangups)
}

/// Whether some socket on this machine is still trying to connect to
/// `port`, read from Linux's table of sockets.
#[cfg(target_os = "linux")]
fn someone_is_connecting_to(port: u16) -> bool {
    const SYN_SENT: &str = "02";
    let port = format!(":{port:04X}");
    let sockets = std::fs::read_to_string("/proc/net/tcp").unwrap();
    sockets.lines().any(|line| {
        let mut fields = line.split_whitespace().skip(2);
        fields.next().is_some_and(|remote| remote.ends_with(&port))
            && fields.next() == Some(SYN_SENT)
    })
}

/// A server whose queue of clients is full: connecting to it neither
/// succeeds nor fails. The sockets keep it that way.
#[cfg(target_os = "linux")]
pub(super) fn full_server() -> (u16, [socket2::Socket; 2]) {
    use socket2::{Domain, Socket, Type};
    let any = std::net::SocketAddr::from(([127, 0, 0, 1], 0));
    let listener = Socket::new(Domain::IPV4, Type::STREAM, None).unwrap();
    listener.bind(&any.into()).unwrap();
    listener.listen(0).unwrap();
    let addr = listener.local_addr().unwrap();
    let only_client = Socket::new(Domain::IPV4, Type::STREAM, None).unwrap();
    only_client.connect(&addr).unwrap();
    (addr.as_socket().unwrap().port(), [listener, only_client])
}

#[track_caller]
fn wait_until(done: impl Fn() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < PATIENCE, "waited too long");
        std::thread::sleep(Duration::from_millis(5));
    }
}
