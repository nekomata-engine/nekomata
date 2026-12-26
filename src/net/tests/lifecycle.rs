//! How long a connection lives: resets, live reload, pauses, garbage
//! collection and quitting.

use std::sync::mpsc::{Receiver, channel};

use super::*;
use crate::game::ScriptReload;

/// A game that connects to `Url` in `_init`, keeps the handle in `State`
/// and logs each event's type or data. It never sends.
const LISTENER: &str = r#"
function _config() return { network = true } end
function _init()
  Log = {}
  State = { conn = net.connect(Url) }
end
function _update()
  for e in State.conn:events() do Log[#Log + 1] = e.data or e.type end
end
"#;

/// A project on disk whose `main.lua` a test saves again, for a reset or a
/// live reload to read.
struct Project {
    dir: tempfile::TempDir,
    saves: std::cell::Cell<u64>,
}

impl Project {
    fn new(main: &str) -> Self {
        let project = Self {
            dir: tempfile::TempDir::new().unwrap(),
            saves: Default::default(),
        };
        project.save(main);
        project
    }

    fn save(&self, main: &str) {
        let path = self.dir.path().join("main.lua");
        std::fs::write(&path, main).unwrap();
        self.saves.set(self.saves.get() + 1);
        let saved = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(self.saves.get());
        crate::vfs::touch(&path, saved);
    }

    fn run(&self) -> Online {
        let main = self.dir.path().join("main.lua");
        let vfs: Rc<dyn VirtualFs> = Rc::new(crate::vfs::FsBacked::from_script_path(&main));
        let online = Online::on(&vfs);
        assert_eq!(online.game.last_error(), None);
        online
    }
}

/// A server that echoes, and says how each client's connection ended:
/// `"close 1000"` for a close with a code, else what it saw instead.
fn server_hearing_endings() -> (TestServer, Receiver<String>) {
    let (ended, endings) = channel();
    let server = TestServer::websocket(move |client| {
        let ending = loop {
            match client.read() {
                Ok(tungstenite::Message::Close(Some(frame))) => {
                    break format!("close {}", u16::from(frame.code));
                }
                Ok(message @ tungstenite::Message::Text(_)) => client.send(message).unwrap(),
                Ok(other) => break format!("{other:?}"),
                Err(e) => break format!("lost: {e}"),
            }
        };
        let _ = client.flush();
        let _ = ended.send(ending);
    });
    (server, endings)
}

#[track_caller]
fn assert_ends(endings: &Receiver<String>, expected: &str) {
    let ending = endings
        .recv_timeout(PATIENCE)
        .expect("the server saw no end");
    assert_eq!(ending, expected);
}

#[test]
fn a_reset_closes_every_connection_and_init_opens_new_ones() {
    let _audio = crate::audio_engine::lock_engine_for_test();
    let (server, endings) = server_hearing_endings();
    let mut game = Online::log(&server.url(), "Second = nil");
    game.eval::<()>("(function() Second = net.connect(Url) end)()");
    game.step_until("Log[1] == 'open' and Second.status == 'open'");

    assert!(game.game.reset());
    assert_ends(&endings, "close 1000");
    assert_ends(&endings, "close 1000");

    game.step_until("Log[1] == 'open'");
    game.eval::<bool>("Conn:send('fresh')");
    game.step_until("Log[2] == 'text fresh'");
    assert!(endings.try_recv().is_err(), "the new connection stays open");
}

#[test]
fn a_reset_that_fails_to_build_closes_every_connection_too() {
    let _audio = crate::audio_engine::lock_engine_for_test();
    let (server, endings) = server_hearing_endings();
    let project = Project::new(&format!("Url = {:?}\n{LOGGER}", server.url()));
    let mut game = project.run();
    game.step_until("Log[1] == 'open'");

    project.save("input = nil");
    assert!(!game.game.reset(), "the reset reports it didn't run");

    assert_ends(&endings, "close 1000");
    // The old game keeps running, and hears about it.
    assert_eq!(game.events_until_close(), ["open", "close 1000 '' clean"]);
}

#[test]
fn a_live_reload_keeps_a_connection_and_its_handle() {
    // A reload stops every song, other tests' too.
    let _audio = crate::audio_engine::lock_engine_for_test();
    let (server, endings) = server_hearing_endings();
    let main = format!("Url = {:?}\n{LISTENER}", server.url());
    let project = Project::new(&main);
    let mut game = project.run();
    game.step_until("Log[1] == 'open'");

    project.save(&format!("{main}\nReloaded = true"));
    assert_eq!(game.game.poll_reload(), ScriptReload::Reloaded);
    assert!(game.eval::<bool>("Reloaded"));

    assert_eq!(game.eval::<String>("State.conn.status"), "open");
    assert!(game.eval::<bool>("State.conn:send('still here')"));
    game.step_until("Log[2] == 'still here'");
    assert_eq!(server.clients(), 1);
    assert!(endings.try_recv().is_err(), "the connection stays open");
}

#[test]
fn collecting_a_dropped_handle_closes_its_connection() {
    let (server, endings) = server_hearing_endings();
    let mut game = Online::log(&server.url(), "");
    game.step_until("Log[1] == 'open'");
    game.eval::<()>("(function() Conn = nil; collectgarbage(); collectgarbage() end)()");
    assert_ends(&endings, "close 1000");
}

#[test]
fn messages_received_while_the_game_is_paused_wait_for_its_next_update() {
    let (sent, all_sent) = channel();
    let (pause, paused) = channel::<()>();
    let paused = std::sync::Mutex::new(paused);
    let server = TestServer::websocket(move |client| {
        paused.lock().unwrap().recv().unwrap();
        for text in ["one", "two", "three"] {
            client.send(text.into()).unwrap();
        }
        // The pong says the messages before the ping were taken in.
        client.send(tungstenite::Message::Ping("".into())).unwrap();
        while !matches!(client.read(), Ok(tungstenite::Message::Pong(_)) | Err(_)) {}
        sent.send(()).unwrap();
        while client.read().is_ok() {}
    });
    let mut game = Online::log(&server.url(), "");
    game.step_until("Log[1] == 'open'");

    // A pause of either kind is `_update` not being called.
    pause.send(()).unwrap();
    all_sent.recv_timeout(PATIENCE).unwrap();
    assert_eq!(game.events(), ["open"]);
    assert_eq!(game.eval::<String>("Conn.status"), "open");

    game.step();
    assert_eq!(
        game.events(),
        ["open", "text one", "text two", "text three"]
    );
}

/// How long dropping or quitting a game may take, whatever its servers do.
const PROMPT: Duration = Duration::from_millis(500);

#[track_caller]
fn assert_drops_promptly(game: Online) {
    let started = Instant::now();
    drop(game);
    let took = started.elapsed();
    assert!(took < PROMPT, "dropping the game took {took:?}");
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
fn full_server() -> (u16, [socket2::Socket; 2]) {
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

#[cfg(target_os = "linux")]
#[test]
fn dropping_a_game_ends_a_connection_stuck_reaching_its_server() {
    let (port, _full) = full_server();
    let game = Online::log(&format!("ws://127.0.0.1:{port}"), "");
    wait_until(|| someone_is_connecting_to(port));

    assert_drops_promptly(game);
    wait_until(|| !someone_is_connecting_to(port));
}

#[test]
fn dropping_a_game_ends_a_connection_waiting_for_the_handshake() {
    let (server, hangups) = silent_server();
    let game = Online::log(&server.url(), "");
    wait_until(|| server.clients() == 1);

    assert_drops_promptly(game);
    hangups.recv_timeout(PATIENCE).expect("the client hangs up");
}

#[test]
fn dropping_a_game_never_waits_for_the_server_to_answer_the_close() {
    // Reads everything and answers nothing.
    let (seen, bytes) = channel();
    let server = TestServer::websocket(move |client| {
        let mut read = Vec::new();
        let _ = std::io::Read::read_to_end(client.get_mut(), &mut read);
        let _ = seen.send(read);
    });
    let mut game = Online::log(&server.url(), "");
    game.step_until("Log[1] == 'open'");

    let started = Instant::now();
    assert_drops_promptly(game);
    let read = bytes.recv_timeout(PATIENCE).expect("the client hangs up");
    let took = started.elapsed();
    assert!(took < PROMPT, "the client held on for {took:?}");
    assert_eq!(read[0], 0x88, "a close frame: {read:?}");
}

#[test]
fn dropping_a_game_ends_a_connection_the_server_closed_without_reading() {
    // More than the sockets' buffers hold, so it can't all be sent unless
    // the server reads.
    const SENT: usize = 15_000_000;
    let (step, steps) = channel::<()>();
    let steps = std::sync::Mutex::new(steps);
    let (closing, closes) = channel();
    let (seen, bytes) = channel();
    let server = TestServer::websocket(move |client| {
        let steps = steps.lock().unwrap();
        steps.recv().unwrap();
        client.close(None).unwrap();
        closing.send(()).unwrap();
        steps.recv().unwrap();
        let read = std::io::copy(client.get_mut(), &mut std::io::sink());
        let _ = seen.send(read.unwrap_or(0));
    });
    let mut game = Online::log(&server.url(), "");
    game.step_until("Log[1] == 'open'");
    game.eval::<bool>(&format!("Conn:send(('x'):rep({SENT}))"));
    step.send(()).unwrap();
    closes.recv_timeout(PATIENCE).unwrap();
    std::thread::sleep(Duration::from_millis(100));

    assert_drops_promptly(game);
    std::thread::sleep(Duration::from_millis(100));
    step.send(()).unwrap();
    let read = bytes.recv_timeout(PATIENCE).unwrap();
    assert!(read < SENT as u64, "the client went on sending");
}

#[test]
fn a_server_in_the_middle_of_sending_still_hears_the_close() {
    let (dropped, drops) = channel::<()>();
    let drops = std::sync::Mutex::new(drops);
    let (seen, heard) = channel();
    let server = TestServer::websocket(move |client| {
        let mut sending = client.get_ref().try_clone().unwrap();
        std::thread::scope(|scope| {
            scope.spawn(move || {
                // An endless run of small binary messages.
                let messages = [0x82, 2, 7, 7].repeat(4096);
                while std::io::Write::write_all(&mut sending, &messages).is_ok() {}
            });
            drops.lock().unwrap().recv().unwrap();
            let _ = seen.send(client.read());
            let _ = client.get_ref().shutdown(std::net::Shutdown::Both);
        });
    });
    let mut game = Online::log(&server.url(), "");
    game.step_until("#Log > 100");
    assert_drops_promptly(game);
    std::thread::sleep(Duration::from_millis(100));
    dropped.send(()).unwrap();
    let first = heard.recv_timeout(PATIENCE).unwrap();
    assert!(
        matches!(first, Ok(tungstenite::Message::Close(Some(_)))),
        "{first:?}"
    );
}

/// Quitting ends the process, so what the server is to hear has to be on
/// its way by the time `quit` returns.
#[test]
fn quitting_sends_what_is_queued_and_a_close_before_the_process_ends() {
    let (quit, quits) = channel::<()>();
    let quits = std::sync::Mutex::new(quits);
    let (seen, heard) = channel();
    let server = TestServer::websocket(move |client| {
        quits.lock().unwrap().recv().unwrap();
        // Reads only what has already arrived.
        client.get_mut().set_nonblocking(true).unwrap();
        while let Ok(message) = client.read() {
            seen.send(message).unwrap();
        }
    });
    let mut game = Online::log(&server.url(), "");
    game.step_until("Log[1] == 'open'");

    game.eval::<bool>("Conn:send('leaving')");
    game.game.link().net.quit();
    quit.send(()).unwrap();

    assert_eq!(heard.recv_timeout(PATIENCE), Ok("leaving".into()));
    let close = heard.recv_timeout(PATIENCE);
    let Ok(tungstenite::Message::Close(Some(frame))) = close else {
        panic!("expected a close, got {close:?}");
    };
    assert_eq!(u16::from(frame.code), 1000);
}

#[test]
fn quitting_never_waits_for_a_server() {
    let (silent, _hangups) = silent_server();
    let connecting = Online::log(&silent.url(), "");
    let unread = TestServer::websocket(|client| {
        // Holds the socket open without reading it.
        let _ = client.get_mut().set_nonblocking(true);
        std::thread::sleep(PATIENCE);
    });
    let mut stuck = Online::log(&unread.url(), "");
    stuck.step_until("Log[1] == 'open'");
    stuck.eval::<bool>("Conn:send(('x'):rep(15000000))");

    for game in [connecting, stuck] {
        let started = Instant::now();
        game.game.link().net.quit();
        let took = started.elapsed();
        assert!(took < PROMPT, "quitting took {took:?}");
        assert_drops_promptly(game);
    }
}

#[track_caller]
fn wait_until(done: impl Fn() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < PATIENCE, "waited too long");
        std::thread::sleep(Duration::from_millis(5));
    }
}
