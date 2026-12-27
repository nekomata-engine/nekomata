//! The echo example (`examples/echo/`) against a [`TestServer`] in place of
//! its own `server.py`.

use std::sync::atomic::{AtomicBool, Ordering};

use super::super::test_server::{TestServer, echo};
use super::Online;

/// The example, connecting to `url`.
fn example(url: &str) -> Online {
    let main = std::fs::read_to_string("examples/echo/main.lua").unwrap();
    let own = "ws://127.0.0.1:8080";
    assert!(main.contains(own), "the example connects to {own}");
    let online = Online::run(&main.replace(own, url));
    assert_eq!(online.game.last_error(), None);
    online
}

/// Steps the game once with BTN1 freshly pressed.
fn press(online: &mut Online) {
    online
        .game
        .frame()
        .lua
        .load("Pressed, input.pressed = input.pressed, function(b) return b == input.BTN1 end")
        .exec()
        .unwrap();
    online.step();
    online
        .game
        .frame()
        .lua
        .load("input.pressed = Pressed")
        .exec()
        .unwrap();
}

/// With no server the example says so and keeps running. A press tries
/// again, and once a server answers, a press sends a message and shows its
/// echo.
#[test]
fn the_echo_example_says_the_server_is_unreachable_and_tries_again() {
    let up = AtomicBool::new(false);
    let server = TestServer::tcp(move |stream| {
        // The first client is hung up on, the next ones are served.
        if up.swap(true, Ordering::SeqCst)
            && let Ok(mut client) = tungstenite::accept(stream)
        {
            echo(&mut client);
        }
    });
    let mut online = example(&server.url());
    online.step_until("State.scene == 'offline'");
    assert_eq!(online.eval::<String>("State.problem"), "Server unreachable");
    online.step();
    assert_eq!(server.clients(), 1, "it waits for the player to try again");

    press(&mut online);
    online.step_until("State.scene == 'online'");
    press(&mut online);
    online.step_until("State.messages[1] and State.messages[1].echo");
    let (sent, echo): (String, String) =
        online.eval("State.messages[1].text, State.messages[1].echo");
    assert_eq!((sent.as_str(), echo.as_str()), ("hello 1", "hello 1"));
}

/// A server that goes away after the connection opened is told apart from
/// one that was never there.
#[test]
fn the_echo_example_says_when_the_connection_is_lost() {
    let server = TestServer::websocket(|client| {
        let _ = client.read();
    });
    let mut online = example(&server.url());
    online.step_until("State.scene == 'online'");
    press(&mut online);
    online.step_until("State.scene == 'offline'");
    assert_eq!(online.eval::<String>("State.problem"), "Connection lost");
}

/// A server may say more than the game asked for.
#[test]
fn the_echo_example_ignores_a_message_it_didnt_wait_for() {
    let server = TestServer::websocket(|client| {
        let _ = client.send("surprise".into());
        let _ = client.close(None);
        while client.read().is_ok() {}
    });
    let mut online = example(&server.url());
    online.step_until("State.scene == 'offline'");
    assert_eq!(
        online.eval::<String>("State.problem"),
        "Closed by the server"
    );
    assert_eq!(online.eval::<usize>("State.echoes"), 0);
}
