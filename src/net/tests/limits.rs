//! The fixed limits: how long connecting takes, how many connections are
//! open, and how much waits to be read or sent.

use std::sync::Arc;

use super::*;

/// Connects to `url` with half a second to open, and expects the time to run
/// out.
#[track_caller]
fn assert_times_out(url: &str) -> Online {
    let mut game = Online::with(
        &bundled(&logger(url, "")),
        Connections::with_connect_timeout(Duration::from_millis(500)),
    );
    assert_eq!(game.eval::<String>("Conn.status"), "connecting");
    assert_eq!(
        game.events_until_close(),
        [
            "error the connection didn't open within 0.5 seconds",
            "close nil '' unclean"
        ]
    );
    assert_eq!(game.eval::<String>("Conn.status"), "closed");
    game
}

#[test]
fn a_connection_that_doesnt_open_in_time_gives_an_error_then_a_close() {
    let (server, hangups) = silent_server();
    let _game = assert_times_out(&server.url());
    hangups.recv_timeout(PATIENCE).expect("the client hangs up");
}

#[test]
fn a_connection_has_30_seconds_to_open() {
    let (server, _hangups) = silent_server();
    let mut game = Online::log(&server.url(), "");
    game.game.link().net.pretend_later(Duration::from_secs(25));
    assert_eq!(game.eval::<String>("Conn.status"), "connecting");
    game.game.link().net.pretend_later(Duration::from_secs(5));
    assert_eq!(
        game.events_until_close(),
        [
            "error the connection didn't open within 30 seconds",
            "close nil '' unclean"
        ]
    );
}

#[test]
fn the_connect_timeout_covers_the_tls_handshake() {
    let (server, hangups) = silent_server();
    let _game = assert_times_out(&server.url().replace("ws://", "wss://"));
    hangups.recv_timeout(PATIENCE).expect("the client hangs up");
}

#[cfg(target_os = "linux")]
#[test]
fn the_connect_timeout_covers_reaching_the_server() {
    let (port, _full) = full_server();
    let _game = assert_times_out(&format!("ws://127.0.0.1:{port}"));
    wait_until(|| !someone_is_connecting_to(port));
}

#[test]
fn a_server_that_answers_too_late_finds_the_connection_closed() {
    let timeout = Duration::from_millis(200);
    let (heard, server_heard) = channel();
    let server = TestServer::tcp(move |stream| {
        std::thread::sleep(timeout * 2);
        let mut client = tungstenite::accept(stream).unwrap();
        let _ = heard.send(client.read());
    });
    let mut game = Online::with(
        &bundled(&logger(&server.url(), "")),
        Connections::with_connect_timeout(timeout),
    );
    // The game reads nothing until the server has answered.
    let last = server_heard.recv_timeout(PATIENCE).unwrap();
    assert!(
        matches!(last, Ok(tungstenite::Message::Close(_))),
        "{last:?}"
    );
    assert_eq!(
        game.events_until_close(),
        [
            "error the connection didn't open within 0.2 seconds",
            "close nil '' unclean"
        ]
    );
}

#[test]
fn an_open_connection_outlives_the_connect_timeout() {
    let server = TestServer::echo();
    let timeout = Duration::from_secs(1);
    let mut game = Online::with(
        &bundled(&logger(&server.url(), "")),
        Connections::with_connect_timeout(timeout),
    );
    game.step_until("#Log == 1");
    std::thread::sleep(timeout);
    game.eval::<()>("Conn:send('still here')");
    game.step_until("#Log == 2");
    assert_eq!(game.events(), ["open", "text still here"]);
}

#[test]
fn a_ninth_connection_raises_until_another_closes() {
    let server = TestServer::echo();
    let mut game = Online::run(&format!(
        "function _config() return {{ network = true }} end\n\
         function _init() Conns = {{}} end\n\
         function _update() end\n\
         function Connect()\n\
         \x20 local ok, conn = pcall(net.connect, {:?})\n\
         \x20 if ok then Conns[#Conns + 1] = conn end\n\
         \x20 return ok or conn\n\
         end",
        server.url()
    ));
    for _ in 0..8 {
        assert!(game.eval::<bool>("Connect() == true"));
    }
    let error: String = game.eval("Connect()");
    assert!(
        error.contains("net.connect: 8 connections are already open"),
        "{error}"
    );

    game.step_until("Conns[3].status == 'open'");
    game.eval::<()>("Conns[3]:close()");
    game.step_until("Conns[3].status == 'closed'");
    assert!(game.eval::<bool>("Connect() == true"));
    assert!(game.eval::<bool>("Connect() ~= true"), "one place was free");
}

#[test]
fn a_reset_frees_every_place() {
    let _audio = crate::audio_engine::lock_engine_for_test();
    // Never answers a close, so the old connections are still closing.
    let server = deaf();
    let mut game = Online::run(&format!(
        "function _config() return {{ network = true }} end\n\
         function _init()\n\
         \x20 Conns = {{}}\n\
         \x20 for i = 1, 8 do Conns[i] = net.connect({:?}) end\n\
         end\n\
         function _update() end\n\
         function All_open()\n\
         \x20 for _, conn in ipairs(Conns) do\n\
         \x20   if conn.status ~= 'open' then return false end\n\
         \x20 end\n\
         \x20 return #Conns == 8\n\
         end",
        server.url()
    ));
    game.step_until("All_open()");
    assert!(game.game.reset());
    assert_eq!(game.game.last_error(), None);
    game.step_until("All_open()");
}

#[test]
fn connections_that_failed_take_no_place() {
    let url = unreachable_url();
    // As many as may be open, twice. All at once, because Windows takes 2
    // seconds to call an address unreachable.
    let mut game = Online::run(&format!(
        "function _config() return {{ network = true }} end\n\
         function _init() Rounds = 0; Conns = {{}} end\n\
         function _update()\n\
         \x20 for _, conn in ipairs(Conns) do\n\
         \x20   if conn.status ~= 'closed' then return end\n\
         \x20 end\n\
         \x20 for i = 1, 8 do Conns[i] = net.connect({url:?}) end\n\
         \x20 Rounds = Rounds + 1\n\
         end"
    ));
    game.step_until("Rounds == 2");
}

/// A server that sends `count` messages of `size` bytes each time the
/// client asks.
fn sender(count: usize, size: usize) -> TestServer {
    TestServer::websocket(move |client| {
        while let Ok(tungstenite::Message::Text(_)) = client.read() {
            for _ in 0..count {
                if client.send("x".repeat(size).into()).is_err() {
                    return;
                }
            }
        }
    })
}

/// A game that asks the server for messages when it opens, and logs only
/// how many came.
const ASKS_ONCE: &str = "function On_event(e)\n\
    \x20 if e.type == 'open' then Conn:send('go') end\n\
    \x20 if e.type == 'message' then table.remove(Log); Got = (Got or 0) + 1 end\n\
    end";

/// Waits for the connection to close while the game reads no events.
#[track_caller]
fn close_unread(game: &mut Online) {
    let started = Instant::now();
    while game.eval::<String>("Conn.status") != "closed" {
        assert!(started.elapsed() < PATIENCE, "still open");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn too_many_unread_events_close_the_connection_and_stay_readable() {
    let server = sender(2000, 1);
    let mut game = Online::log(&server.url(), ASKS_ONCE);
    game.step_until("#Log == 1");
    close_unread(&mut game);
    assert_eq!(
        game.events_until_close(),
        [
            "open",
            "error more than 1024 events were waiting to be read; \
             read conn:events() every frame",
            "close nil '' unclean"
        ]
    );
    // The messages up to the cap are still there.
    assert!(game.eval::<bool>("Got <= 1024 and Got >= 1000"));
}

#[test]
fn too_many_unread_bytes_close_the_connection() {
    let server = sender(20, 1 << 20);
    let mut game = Online::log(&server.url(), ASKS_ONCE);
    game.step_until("#Log == 1");
    close_unread(&mut game);
    assert_eq!(
        game.events_until_close(),
        [
            "open",
            "error more than 16 MiB of messages were waiting to be read; \
             read conn:events() every frame",
            "close nil '' unclean"
        ]
    );
    assert_eq!(game.eval::<usize>("Got"), 16);
}

#[test]
fn messages_the_game_read_dont_count_as_unread() {
    // Three rounds: 1800 events and 18 MB in all, a third of it at a time.
    let server = sender(600, 10_000);
    let mut game = Online::log(
        &server.url(),
        "Got = 0\n\
         function On_event(e)\n\
         \x20 if e.type == 'message' then Got = Got + 1 end\n\
         \x20 if e.type ~= 'close' and Got % 600 == 0 and Got < 1800 then Conn:send('go') end\n\
         end",
    );
    game.step_until("Got == 1800");
    assert_eq!(game.eval::<String>("Conn.status"), "open");
}

#[test]
fn a_message_over_the_cap_on_its_own_says_so() {
    let server = sender(1, (16 << 20) + 1);
    let mut game = Online::log(&server.url(), ASKS_ONCE);
    assert_eq!(
        game.events_until_close(),
        [
            "open",
            "error the server sent a message over 16 MiB, the most a game can receive",
            "close nil '' unclean"
        ]
    );
}

/// A server that completes the handshake, then reads nothing.
fn deaf() -> TestServer {
    TestServer::websocket(|_client| std::thread::sleep(PATIENCE * 2))
}

const TOO_MUCH_UNSENT: &str = "error more than 16 MiB of sent messages were waiting for \
    the network, counting 64 bytes more for each; send less, or less often";

/// Sends far more than the cap to a `server` that doesn't read. More than
/// the cap and what the system buffers for a socket together.
#[track_caller]
fn assert_sending_closes_at_the_cap(server: &TestServer) {
    let mut game = Online::log(
        &server.url(),
        "Sent = 0\n\
         function On_event(e)\n\
         \x20 if e.type ~= 'open' then return end\n\
         \x20 local chunk = ('x'):rep(1024 * 1024)\n\
         \x20 while Sent < 64 and Conn:send(chunk) do Sent = Sent + 1 end\n\
         \x20 After = Conn.status\n\
         end",
    );
    let started = Instant::now();
    assert_eq!(
        game.events_until_close(),
        ["open", TOO_MUCH_UNSENT, "close nil '' unclean"]
    );
    assert!(started.elapsed() < PATIENCE, "a send waited for the server");
    assert_eq!(game.eval::<String>("After"), "closed");
    let sent: usize = game.eval("Sent");
    assert!((15..64).contains(&sent), "{sent} messages were queued");
}

#[test]
fn sending_to_a_server_that_stopped_reading_never_blocks_and_closes_at_the_cap() {
    assert_sending_closes_at_the_cap(&deaf());
}

#[test]
fn sending_too_much_over_tls_closes_at_the_cap_too() {
    use super::super::test_server::Identity;
    assert_sending_closes_at_the_cap(&TestServer::tls(
        Identity::trusted("127.0.0.1"),
        |_client| std::thread::sleep(PATIENCE * 2),
    ));
}

#[test]
fn empty_messages_count_towards_the_cap() {
    let server = deaf();
    // The first message fills what the system buffers, so that the empty ones
    // all wait.
    let mut game = Online::log(
        &server.url(),
        "Sent = 0\n\
         function On_event(e)\n\
         \x20 if e.type ~= 'open' then return end\n\
         \x20 Conn:send(('x'):rep(15000000))\n\
         \x20 while Sent < 1000000 and Conn:send('') do Sent = Sent + 1 end\n\
         end",
    );
    assert_eq!(
        game.events_until_close(),
        ["open", TOO_MUCH_UNSENT, "close nil '' unclean"]
    );
}

#[test]
fn nothing_counts_as_unsent_once_every_message_went_out() {
    let server = TestServer::echo();
    let mut game = Online::log(&server.url(), "");
    game.step_until("#Log == 1");
    game.eval::<()>("Conn:send(''), Conn:send('hi'), Conn:send_binary('')");
    game.step_until("#Log == 4");
    let connection = game.game.link().net.held.borrow()[0].upgrade().unwrap();
    wait_until(|| connection.link.borrow().as_ref().unwrap().unsent() == 0);
}

#[test]
fn messages_that_went_out_dont_count_as_unsent() {
    // The server acknowledges each of 40 messages of 1 MiB. The game keeps
    // 4 on their way, so the queue is never empty and never near the cap.
    let server = TestServer::websocket(|client| {
        while client.read().is_ok() {
            if client.send("got".into()).is_err() {
                return;
            }
        }
    });
    let mut game = Online::log(
        &server.url(),
        "Got = 0\n\
         local chunk = ('x'):rep(1024 * 1024)\n\
         function On_event(e)\n\
         \x20 if e.type == 'open' then for _ = 1, 4 do Conn:send(chunk) end end\n\
         \x20 if e.type == 'message' then Got = Got + 1; Conn:send(chunk) end\n\
         end",
    );
    game.step_until("Got >= 40");
    assert_eq!(game.eval::<String>("Conn.status"), "open");
}

#[test]
fn closing_ends_even_with_messages_the_server_wont_read() {
    let server = deaf();
    let mut game = Online::log(
        &server.url(),
        "function On_event(e)\n\
         \x20 if e.type == 'open' then Conn:send(('x'):rep(15000000)); Conn:close() end\n\
         end",
    );
    assert_eq!(game.events_until_close(), ["open", "close nil '' unclean"]);
}

/// Servers, one over `ws://` and one over `wss://`, that send `start` and
/// then `endless` for as long as the client is there, and read nothing. Each
/// says when its client hung up.
fn flooding(start: &'static [u8], endless: &'static [u8]) -> [(TestServer, Receiver<()>); 2] {
    use super::super::test_server::Identity;
    use std::io::Write;
    fn flood(stream: &mut impl Write, start: &[u8], endless: &[u8]) {
        let endless = endless.repeat((64 << 10) / endless.len());
        let _ = stream.write_all(start);
        while stream.write_all(&endless).is_ok() {}
    }
    let (hung_up, hangups) = channel();
    let plain = TestServer::websocket(move |client| {
        flood(client.get_mut(), start, endless);
        let _ = hung_up.send(());
    });
    let (hung_up, tls_hangups) = channel();
    let tls = TestServer::tls(Identity::trusted("127.0.0.1"), move |client| {
        flood(client.get_mut(), start, endless);
        let _ = hung_up.send(());
    });
    [(plain, hangups), (tls, tls_hangups)]
}

/// A ping of the biggest size there is.
const PING: [u8; 127] = {
    let mut ping = [b'x'; 127];
    ping[0] = 0x89;
    ping[1] = 125;
    ping
};

#[test]
fn a_server_that_pings_and_never_reads_the_answers_loses_the_connection() {
    for (server, hangups) in flooding(&[], &PING) {
        let mut game = Online::log(&server.url(), "");
        assert_eq!(
            game.events_until_close(),
            [
                "open",
                "error the connection was lost: the server sends pings \
                 but doesn't read the answers",
                "close nil '' unclean"
            ]
        );
        hangups.recv_timeout(PATIENCE).expect("the client hangs up");
    }
}

#[test]
fn a_server_that_pings_all_the_time_and_reads_keeps_the_connection() {
    // Far more answers than may wait at once.
    const PINGS: usize = 40_000;
    let server = TestServer::websocket(|client| {
        let mut sending = client.get_ref().try_clone().unwrap();
        std::thread::scope(|scope| {
            scope.spawn(move || {
                for _ in 0..PINGS / 100 {
                    std::io::Write::write_all(&mut sending, &PING.repeat(100)).unwrap();
                }
            });
            let mut pongs = 0;
            while pongs < PINGS && client.read().is_ok_and(|m| m.is_pong()) {
                pongs += 1;
            }
            let _ = client.send(format!("{pongs} pongs").into());
        });
        while client.read().is_ok() {}
    });
    let mut game = Online::log(&server.url(), "");
    game.step_until("#Log == 2");
    assert_eq!(game.events(), ["open", "text 40000 pongs"]);
}

/// The start of a text message, then nothing but its empty next frames: a
/// message that never ends and never grows.
fn endless_message() -> [(TestServer, Receiver<()>); 2] {
    flooding(&[0x01, 0], &[0x00, 0])
}

#[test]
fn a_message_that_never_ends_cant_hold_up_a_close() {
    for (server, _hangups) in endless_message() {
        let mut game = Online::log(
            &server.url(),
            "function On_event(e) if e.type == 'open' then Conn:close() end end",
        );
        assert_eq!(game.events_until_close(), ["open", "close nil '' unclean"]);
    }
}

#[test]
fn a_message_that_never_ends_cant_keep_a_dropped_connection() {
    for (server, hangups) in endless_message() {
        let mut game = Online::log(&server.url(), "");
        game.step_until("#Log == 1");
        std::thread::sleep(Duration::from_millis(50));
        drop(game);
        hangups.recv_timeout(PATIENCE).expect("the client hangs up");
    }
}

#[test]
fn closed_connections_still_ending_are_limited_too() {
    let server = TestServer::echo();
    let mut game = Online::log(&server.url(), "");
    let net = Rc::clone(&game.game.link().net);
    // Stands in for closed connections that are still looking up a name.
    let mut ending = vec![Arc::clone(&net.running); 63];
    let connect = format!("select(2, pcall(net.connect, {:?}))", server.url());
    let error: String = game.eval(&connect);
    assert!(
        error.contains("net.connect: 64 connections are still running in the background"),
        "{error}"
    );
    ending.pop();
    assert!(game.eval::<bool>(&format!("type({connect}) == 'table'")));
}

#[test]
fn a_connections_thread_stops_counting_once_it_ends() {
    let server = TestServer::echo();
    let mut game = Online::log(&server.url(), "");
    game.step_until("#Log == 1");
    let net = Rc::clone(&game.game.link().net);
    assert_eq!(Arc::strong_count(&net.running), 2);
    game.eval::<()>("Conn:close()");
    game.events_until_close();
    wait_until(|| Arc::strong_count(&net.running) == 1);
}
