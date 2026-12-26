//! `wss://`: connecting over TLS.

use super::super::test_server::{Identity, echo};
use super::*;

#[test]
fn an_untrusted_certificate_gives_an_error_then_a_close() {
    let server = TestServer::tls(Identity::self_signed("127.0.0.1"), echo);
    let mut game = Online::log(&server.url(), "");
    assert_eq!(
        game.events_until_close(),
        [
            "error the server's certificate isn't trusted: its issuer is unknown",
            "close nil '' unclean"
        ]
    );
}

#[test]
fn a_certificate_for_another_host_gives_an_error_naming_it() {
    let server = TestServer::tls(Identity::trusted("other.example"), echo);
    let mut game = Online::log(&server.url(), "");
    let events = game.events_until_close();
    assert_eq!(events.len(), 2, "{events:?}");
    assert!(
        events[0].starts_with("error the server's certificate isn't trusted: "),
        "{events:?}"
    );
    assert!(events[0].contains("other.example"), "{events:?}");
}

#[test]
fn messages_and_a_close_make_the_round_trip() {
    let server = TestServer::tls(Identity::trusted("127.0.0.1"), echo);
    let mut game = Online::log(
        &server.url(),
        "function On_event(e)\n\
         \x20 if e.type == 'open' then Conn:send('hi'); Conn:send_binary('\\0\\1') end\n\
         \x20 if e.binary then Conn:close(4001, 'bye') end\n\
         end",
    );
    assert_eq!(
        game.events_until_close(),
        [
            "open",
            "text hi",
            "binary \0\u{1}",
            "close 4001 'bye' clean"
        ]
    );
}

#[test]
fn big_messages_cross_in_both_directions_at_once() {
    // Sends its own message before reading the game's, so neither side can
    // finish writing until the other reads.
    const SIZE: usize = 15_000_000;
    let server = TestServer::tls(Identity::trusted("127.0.0.1"), |client| {
        let _ = client.send("s".repeat(SIZE).into());
        if let Ok(message) = client.read() {
            let _ = client.send(format!("got {}", message.len()).into());
        }
        while client.read().is_ok() {}
    });
    let mut game = Online::log(
        &server.url(),
        &format!(
            "Sizes = {{}}\n\
             function On_event(e)\n\
             \x20 if e.type == 'open' then Conn:send(('g'):rep({SIZE})) end\n\
             \x20 if e.type == 'message' then Sizes[#Sizes + 1] = #e.data; Last = e.data end\n\
             end"
        ),
    );
    game.step_until("#Sizes == 2");
    assert_eq!(game.eval::<usize>("Sizes[1]"), SIZE);
    assert_eq!(game.eval::<String>("Last"), format!("got {SIZE}"));
}

#[test]
fn a_connection_lost_without_a_tls_goodbye_reads_like_any_lost_one() {
    let server = TestServer::tls(Identity::trusted("127.0.0.1"), |_client| {});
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
fn a_server_without_tls_gives_an_error_then_a_close() {
    let server = TestServer::tcp(|mut stream| {
        use std::io::{Read, Write};
        let _ = stream.read(&mut [0; 4096]);
        let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n");
        let _ = std::io::copy(&mut stream, &mut std::io::sink());
    });
    let mut game = Online::log(&server.url().replace("ws://", "wss://"), "");
    let events = game.events_until_close();
    assert_eq!(events.len(), 2, "{events:?}");
    assert!(
        events[0].starts_with("error the secure connection failed: "),
        "{events:?}"
    );
    assert_eq!(events[1], "close nil '' unclean");
}

#[test]
fn sending_too_much_closes_at_the_cap() {
    let server = TestServer::tls(Identity::trusted("127.0.0.1"), |_client| {
        std::thread::sleep(PATIENCE * 2);
    });
    let mut game = Online::log(
        &server.url(),
        "function On_event(e)\n\
         \x20 if e.type ~= 'open' then return end\n\
         \x20 local chunk, sent = ('x'):rep(1024 * 1024), 0\n\
         \x20 while sent < 64 and Conn:send(chunk) do sent = sent + 1 end\n\
         end",
    );
    assert_eq!(
        game.events_until_close(),
        [
            "open",
            "error more than 16 MiB of sent messages were waiting for the network; \
             send less, or less often",
            "close nil '' unclean"
        ]
    );
}

#[test]
fn quitting_sends_what_is_queued_and_both_goodbyes() {
    let (quit, quits) = channel::<()>();
    let quits = std::sync::Mutex::new(quits);
    let (seen, heard) = channel();
    let server = TestServer::tls(Identity::trusted("127.0.0.1"), move |client| {
        quits.lock().unwrap().recv().unwrap();
        for _ in 0..2 {
            seen.send(format!("{:?}", client.read())).unwrap();
        }
        // An end without TLS's goodbye is an error.
        let end = std::io::Read::read(client.get_mut(), &mut [0; 16]);
        seen.send(format!("{end:?}")).unwrap();
    });
    let mut game = Online::log(&server.url(), "");
    game.step_until("Log[1] == 'open'");
    game.eval::<bool>("Conn:send('leaving')");
    game.game.link().net.quit();
    quit.send(()).unwrap();

    let next = || heard.recv_timeout(PATIENCE).unwrap();
    assert_eq!(next(), "Ok(Text(Utf8Bytes(b\"leaving\")))");
    let close = next();
    assert!(close.starts_with("Ok(Close(Some("), "{close}");
    assert_eq!(next(), "Ok(0)");
}
