//! Opening a connection, exchanging messages and closing it.

use std::io::{Read, Write};

use super::*;

#[test]
fn a_text_message_comes_back_from_an_echo_server() {
    let server = TestServer::echo();
    let mut game = Online::log(
        &server.url(),
        "function On_event(e) if e.type == 'open' then Conn:send('h\\u{e9}llo') end end",
    );
    game.step_until("#Log == 2");
    assert_eq!(game.events(), ["open", "text h\u{e9}llo"]);
}

/// Lua that runs `on_open` once the connection opens.
fn once_open(on_open: &str) -> String {
    format!("function On_event(e) if e.type == 'open' then {on_open} end end")
}

#[test]
fn a_binary_message_keeps_every_byte() {
    let server = TestServer::echo();
    let mut game = Online::log(
        &server.url(),
        &once_open("Conn:send_binary('\\0\\255\\n\\128')"),
    );
    game.step_until("#Log == 2");
    assert!(game.eval::<bool>("Log[2] == 'binary \\0\\255\\n\\128'"));
}

#[test]
fn messages_arrive_in_the_order_they_were_sent() {
    let server = TestServer::echo();
    let mut game = Online::log(
        &server.url(),
        &once_open("for i = 1, 50 do Conn:send('m' .. i) end"),
    );
    game.step_until("#Log == 51");
    let expected: Vec<String> = (1..=50).map(|i| format!("text m{i}")).collect();
    assert_eq!(game.events()[1..], expected);
}

#[test]
fn a_message_bigger_than_the_socket_takes_at_once_arrives_whole() {
    let server = TestServer::echo();
    let mut game = Online::log(
        &server.url(),
        "function On_event(e)\n\
         \x20 if e.type == 'open' then Big = ('x'):rep(8000000); Conn:send(Big) end\n\
         \x20 if e.type == 'message' then Same = e.data == Big end\n\
         end",
    );
    game.step_until("Same ~= nil");
    assert!(game.eval::<bool>("Same"));
}

#[test]
fn the_game_closing_hears_the_servers_answer() {
    let server = TestServer::echo();
    let mut game = Online::log(&server.url(), &once_open("Conn:close(4001, 'bye')"));
    assert_eq!(
        game.events_until_close(),
        ["open", "close 4001 'bye' clean"]
    );
}

#[test]
fn closing_needs_no_code_or_reason() {
    let server = TestServer::echo();
    let mut game = Online::log(&server.url(), &once_open("Conn:close()"));
    assert_eq!(game.events_until_close(), ["open", "close nil '' clean"]);

    let mut game = Online::log(&server.url(), &once_open("Conn:close(nil, 'done')"));
    assert_eq!(
        game.events_until_close(),
        ["open", "close 1000 'done' clean"]
    );
}

#[test]
fn messages_sent_before_a_close_still_reach_the_server() {
    // The server closes on the text, saying what it got.
    let server = TestServer::websocket(|client| {
        while let Ok(message) = client.read() {
            if let tungstenite::Message::Text(text) = message {
                let _ = client.close(Some(tungstenite::protocol::CloseFrame {
                    code: 4002.into(),
                    reason: format!("got {text}").into(),
                }));
            }
        }
    });
    let mut game = Online::log(&server.url(), &once_open("Conn:send('last'); Conn:close()"));
    assert_eq!(
        game.events_until_close(),
        ["open", "close 4002 'got last' clean"]
    );
}

#[test]
fn the_server_closing_gives_its_code_and_reason() {
    let server = TestServer::websocket(|client| {
        let _ = client.close(Some(tungstenite::protocol::CloseFrame {
            code: 3005.into(),
            reason: "full".into(),
        }));
        while client.read().is_ok() {}
    });
    let mut game = Online::log(&server.url(), "");
    assert_eq!(
        game.events_until_close(),
        ["open", "close 3005 'full' clean"]
    );
}

#[test]
fn a_server_that_never_answers_a_close_still_ends_unclean() {
    let server = TestServer::websocket(|client| {
        // Reads the close off the wire but never replies to it.
        let _ = std::io::copy(client.get_mut(), &mut std::io::sink());
    });
    let mut game = Online::log(&server.url(), &once_open("Conn:close(1000)"));
    assert_eq!(game.events_until_close(), ["open", "close nil '' unclean"]);
}

#[test]
fn closing_goes_on_sending_what_is_queued_to_a_server_that_reads_slowly() {
    // Read over well more than the time a server gets to answer a close.
    const SIZE: usize = 12_000_000;
    const READS: usize = 40;
    // The message's header and, after it, a close without a code: both
    // masked.
    const HEADER: usize = 14;
    const CLOSE: usize = 6;
    let server = TestServer::websocket(|client| {
        let stream = client.get_mut();
        // Leaves most of the message with the game's side.
        let small = socket2::SockRef::from(&*stream).set_recv_buffer_size(256 << 10);
        small.unwrap();
        let mut chunk = vec![0; SIZE / READS];
        for _ in 0..READS {
            std::thread::sleep(Duration::from_millis(100));
            stream.read_exact(&mut chunk).unwrap();
        }
        stream.read_exact(&mut chunk[..HEADER + CLOSE]).unwrap();
        assert_eq!(chunk[HEADER], 0x88, "a close frame");
        let _ = stream.write_all(&[0x88, 0]);
    });
    let mut game = Online::log(
        &server.url(),
        &once_open(&format!("Conn:send(('x'):rep({SIZE})); Conn:close()")),
    );
    assert_eq!(game.events_until_close(), ["open", "close nil '' clean"]);
}

#[test]
fn a_server_that_never_stops_sending_cant_hold_up_a_close() {
    let server = TestServer::websocket(|client| {
        // Once the close is there, unread: an endless run of small messages.
        client.get_ref().peek(&mut [0]).unwrap();
        let messages = [0x82, 2, 7, 7].repeat(4096);
        while client.get_mut().write_all(&messages).is_ok() {}
    });
    let mut game = Online::log(&server.url(), &once_open("Conn:close()"));
    assert_eq!(game.events_until_close(), ["open", "close nil '' unclean"]);
}

#[test]
fn what_the_server_said_before_it_hung_up_arrives_even_when_sending_fails() {
    const COUNT: usize = 900;
    let server = TestServer::websocket(|client| {
        // The game is in the middle of sending more than it can.
        client.get_ref().peek(&mut [0]).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let mut last_words = [0x81, 2, b'h', b'i'].repeat(COUNT);
        last_words.extend([0x89, 0]); // a ping
        last_words.extend([0x88, 6, 0x0b, 0xbd]); // a close with 3005
        last_words.extend(b"full");
        client.get_mut().write_all(&last_words).unwrap();
        // Hanging up without reading resets the connection, so the game's
        // sending fails with most of this still to read.
    });
    let mut game = Online::log(&server.url(), &once_open("Conn:send(('x'):rep(15000000))"));
    let events = game.events_until_close();
    // On Windows the reset also discards what had arrived and wasn't read
    // yet, so there the game may only learn that the connection was lost.
    if cfg!(windows) && events.last().unwrap() == "close nil '' unclean" {
        let error = &events[events.len() - 2];
        assert!(
            error.starts_with("error the connection was lost"),
            "{error}"
        );
        return;
    }
    assert_eq!(events.last().unwrap(), "close 3005 'full' clean");
    assert_eq!(events.len(), COUNT + 2);
}

#[test]
fn a_lost_connection_gives_an_error_then_an_unclean_close() {
    let server = TestServer::websocket(|_client| {});
    let mut game = Online::log(&server.url(), "");
    assert_eq!(
        game.events_until_close(),
        [
            "open",
            "error the connection was lost",
            "close nil '' unclean"
        ]
    );
}

#[test]
fn an_unreachable_server_gives_an_error_then_a_close() {
    let url = unreachable_url();
    let mut game = Online::log(&url, "");
    let events = game.events_until_close();
    assert_eq!(events.len(), 2, "{events:?}");
    assert!(
        events[0].starts_with(&format!("error can't connect to {url}")),
        "{events:?}"
    );
    assert_eq!(events[1], "close nil '' unclean");
}

#[test]
fn a_failed_connections_error_names_the_server_and_no_more_of_the_url() {
    let server = unreachable_url();
    for server in [server.clone(), server.replace("ws://", "wss://")] {
        let mut game = Online::log(&format!("{server}/room?token=hunter2"), "");
        let error = game.events_until_close().remove(0);
        let expected = format!("error can't connect to {server}: ");
        assert!(error.starts_with(&expected), "{error}");
        assert!(!error.contains("hunter2"), "{error}");
    }
}

#[test]
fn a_server_that_isnt_a_websocket_one_gives_an_error_naming_its_answer() {
    let server = TestServer::tcp(|mut stream| {
        let _ = stream.read(&mut [0; 4096]);
        let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
    });
    let mut game = Online::log(&server.url(), "");
    assert_eq!(
        game.events_until_close(),
        [
            "error the server refused the connection: it answered HTTP 404 Not Found",
            "close nil '' unclean"
        ]
    );
}

#[test]
fn status_follows_the_connections_life() {
    // Answers the close only once the game has read its status.
    let (read, reads) = channel::<()>();
    let reads = std::sync::Mutex::new(reads);
    let server = TestServer::websocket(move |client| {
        reads.lock().unwrap().recv().unwrap();
        super::super::test_server::echo(client);
    });
    let mut game = Online::log(
        &server.url(),
        &once_open("Opened = Conn.status; Conn:close(); Closing = Conn.status"),
    );
    // `_init` connected, and nothing has been read since.
    let first: String = game.eval("Conn.status");
    assert!(first == "connecting" || first == "open", "{first}");
    game.step_until("Closing");
    read.send(()).unwrap();
    game.events_until_close();
    assert_eq!(game.eval::<String>("Opened"), "open");
    assert_eq!(game.eval::<String>("Closing"), "closing");
    assert_eq!(game.eval::<String>("Conn.status"), "closed");
}

#[test]
fn a_connection_that_hasnt_opened_is_connecting_and_closes_at_once() {
    // Accepts, then never answers the handshake.
    let server = TestServer::tcp(|mut stream| {
        let _ = std::io::copy(&mut stream, &mut std::io::sink());
    });
    let mut game = Online::log(&server.url(), "");
    assert_eq!(game.eval::<String>("Conn.status"), "connecting");
    game.eval::<()>("Conn:close(1000, 'never mind')");
    assert_eq!(game.eval::<String>("Conn.status"), "closed");
    assert_eq!(game.events_until_close(), ["close nil '' unclean"]);
}

#[test]
fn send_returns_whether_the_message_was_queued() {
    let server = TestServer::echo();
    let mut game = Online::log(
        &server.url(),
        &once_open(
            "Sent = { Conn:send('a'), Conn:send_binary('b') }\n\
             Conn:close()\n\
             Unsent = { Conn:send('c'), Conn:send_binary('d') }",
        ),
    );
    game.events_until_close();
    assert_eq!(game.eval::<Vec<bool>>("Sent"), [true, true]);
    assert_eq!(game.eval::<Vec<bool>>("Unsent"), [false, false]);
    assert_eq!(
        game.eval::<Vec<bool>>("{ Conn:send('e'), Conn:send_binary('f') }"),
        [false, false],
        "after the close"
    );
    let silent = TestServer::tcp(|mut stream| {
        let _ = std::io::copy(&mut stream, &mut std::io::sink());
    });
    let mut game = Online::log(&silent.url(), "");
    assert!(!game.eval::<bool>("Conn:send('early')"));
}

#[test]
#[allow(clippy::result_large_err, reason = "tungstenite's callback type")]
fn the_server_picks_one_of_the_subprotocols_offered() {
    use tungstenite::handshake::server::{ErrorResponse, Request, Response};
    // Picks the last one offered and says what the offer was.
    let server = TestServer::tcp(|stream| {
        let mut offer = String::new();
        let pick = |request: &Request, mut response: Response| -> Result<_, ErrorResponse> {
            let header = &request.headers()["Sec-WebSocket-Protocol"];
            offer = header.to_str().unwrap().to_owned();
            let last = offer.rsplit(", ").next().unwrap();
            response
                .headers_mut()
                .insert("Sec-WebSocket-Protocol", last.parse().unwrap());
            Ok(response)
        };
        let mut client = tungstenite::accept_hdr(stream, pick).unwrap();
        let _ = client.send(offer.into());
        while client.read().is_ok() {}
    });
    let mut game = Online::log(
        &server.url(),
        "Opts = { protocols = { 'chat.v2', 'chat.v1' } }",
    );
    game.step_until("#Log == 2");
    assert_eq!(game.events(), ["open", "text chat.v2, chat.v1"]);
}

#[test]
fn a_server_ping_is_answered_without_the_game_seeing_it() {
    let server = TestServer::websocket(|client| {
        client
            .send(tungstenite::Message::Ping("are you there".into()))
            .unwrap();
        while let Ok(message) = client.read() {
            if let tungstenite::Message::Pong(data) = message {
                let text = String::from_utf8(data.to_vec()).unwrap();
                let _ = client.send(format!("pong: {text}").into());
            }
        }
    });
    let mut game = Online::log(&server.url(), "");
    game.step_until("#Log == 2");
    assert_eq!(game.events(), ["open", "text pong: are you there"]);
}

#[test]
fn events_left_unread_by_a_broken_loop_are_there_next_time() {
    let server = TestServer::websocket(|client| {
        for text in ["one", "two", "three"] {
            client.send(text.into()).unwrap();
        }
        while client.read().is_ok() {}
    });
    let mut game = Online::run(&format!(
        "function _config() return {{ network = true }} end\n\
         function _init() Log = {{}}; Conn = net.connect({:?}) end\n\
         function _update()\n\
         \x20 for e in Conn:events() do Log[#Log + 1] = e.data or e.type; break end\n\
         end",
        server.url()
    ));
    game.step_until("#Log == 4");
    assert_eq!(game.events(), ["open", "one", "two", "three"]);
}

#[test]
fn the_path_and_query_reach_the_server() {
    use std::io::{BufRead, BufReader};
    let (seen, lines) = std::sync::mpsc::channel();
    let server = TestServer::tcp(move |stream| {
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).unwrap();
        seen.send(line).unwrap();
    });
    for (suffix, target) in [
        ("", "/"),
        ("/room?token=a%20b", "/room?token=a%20b"),
        ("?x=1", "/?x=1"),
    ] {
        let _game = Online::log(&format!("{}{suffix}", server.url()), "");
        let line = lines.recv_timeout(PATIENCE).unwrap();
        assert_eq!(line, format!("GET {target} HTTP/1.1\r\n"));
    }
}
