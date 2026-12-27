//! What raises a Lua error, always at the game's own line.

use super::*;

/// Runs `call` in a game whose `_config` holds `config`, and returns the
/// error it raises, which must name the line it is on.
#[track_caller]
fn error_of(config: &str, call: &str) -> String {
    let mut game = Online::run(&format!(
        "function _config() return {{ {config} }} end\nfunction _init() end"
    ));
    let lua = game.game.frame().lua;
    let error: Option<String> = lua
        .load(format!(
            "local ok, err = pcall(function()\n{call}\nend)\nreturn not ok and err or nil"
        ))
        .set_name("=game.lua")
        .eval()
        .unwrap();
    let error = error.unwrap_or_else(|| panic!("`{call}` raised nothing"));
    assert!(error.starts_with("game.lua:2: "), "{error}");
    error
}

#[track_caller]
fn assert_raises(call: &str, expected: &str) {
    let error = error_of("network = true", call);
    assert!(error.contains(expected), "`{call}`: {error}");
}

#[test]
fn the_urls_scheme_may_be_in_any_case() {
    use super::super::test_server::{Identity, echo};
    let secure = TestServer::tls(Identity::trusted("127.0.0.1"), echo);
    for (server, scheme) in [(TestServer::echo(), "WS"), (secure, "Wss")] {
        let url = server.url();
        let (_, rest) = url.split_once(':').unwrap();
        let mut game = Online::log(&format!("{scheme}:{rest}"), "");
        game.step_until("#Log > 0");
        assert_eq!(game.events(), ["open"]);
    }
}

/// A connection for a call that fails its argument checks: it needs no
/// server.
const CONN: &str = "local conn = net.connect('ws://127.0.0.1:1');";

#[test]
fn a_bad_url_raises() {
    for (url, why) in [
        ("", "must start with ws:// or wss://"),
        ("example.com", "must start with ws:// or wss://"),
        ("http://example.com", "must start with ws:// or wss://"),
        ("htp://example.com", "must start with ws:// or wss://"),
        ("ws:/example.com", "must start with ws:// or wss://"),
        ("ws://", "bad URL"),
        ("ws:///path", "bad URL"),
        ("ws://:80", "bad URL"),
        ("ws://example.com/a b", "percent-encode"),
        ("ws://example.com/caf\u{e9}", "percent-encode"),
        ("ws://example.com/#top", "fragment"),
        ("ws://me:secret@example.com", "user name"),
        ("ws://example.com:http", "bad URL"),
        ("ws://example.com:", "port"),
        ("ws://example.com:0", "port"),
        ("ws://example.com:70000", "port"),
    ] {
        assert_raises(&format!("net.connect('{url}')"), "net.connect: bad URL");
        assert_raises(&format!("net.connect('{url}')"), why);
    }
}

#[test]
fn a_bad_urls_error_keeps_its_secrets() {
    for url in [
        "ws://me:hunter2@example.com",
        "ws://example.com/?token=hunter2#top",
        "ws://example.com:0/?token=hunter2",
        "http://example.com/?token=hunter2",
    ] {
        let error = error_of("network = true", &format!("net.connect('{url}')"));
        assert!(!error.contains("hunter2"), "{error}");
    }
}

#[test]
fn a_url_and_subprotocols_over_8_kib_raise() {
    let url = "ws://127.0.0.1:1/";
    for (path, protocol) in [(8193 - url.len(), 0), (8092 - url.len(), 101)] {
        let protocols = if protocol == 0 {
            String::new()
        } else {
            format!("('p'):rep({protocol})")
        };
        assert_raises(
            &format!(
                "net.connect('{url}' .. ('x'):rep({path}), {{ protocols = {{ {protocols} }} }})"
            ),
            "net.connect: the URL and protocols are 8193 bytes long together, and 8192 is the most",
        );
    }
}

#[test]
fn the_longest_url_connects() {
    use super::super::test_server::{Identity, echo};
    let secure = TestServer::tls(Identity::trusted("127.0.0.1"), echo);
    for server in [TestServer::echo(), secure] {
        let start = format!("{}/?token=", server.url());
        let url = format!("{start}{}", "x".repeat(8192 - start.len()));
        let mut game = Online::log(&url, "");
        game.step_until("#Log > 0");
        assert_eq!(game.events(), ["open"]);
    }
}

#[test]
fn a_connection_whose_insides_were_overwritten_raises() {
    for inside in ["1", "'x'", "io.stdout", "{}"] {
        for call in [
            "conn:send('x')",
            "conn:send_binary('x')",
            "conn:close()",
            "conn:events()",
            "local s = conn.status",
        ] {
            assert_raises(
                &format!("{CONN} for k in pairs(conn) do conn[k] = {inside} end {call}"),
                "isn't a connection",
            );
        }
    }
}

#[test]
fn an_argument_of_the_wrong_type_raises() {
    assert_raises("net.connect()", "bad argument #1 to 'net.connect'");
    assert_raises(
        "net.connect('ws://a', 'chat')",
        "bad argument #2 to 'net.connect'",
    );
    for (call, message) in [
        ("conn:send(5)", "bad argument #1 to 'connection:send'"),
        ("conn:send()", "bad argument #1 to 'connection:send'"),
        (
            "conn:send_binary({})",
            "bad argument #1 to 'connection:send_binary'",
        ),
        ("conn:close('bye')", "bad argument #1 to 'connection:close'"),
        (
            "conn:close(1000, 5)",
            "bad argument #2 to 'connection:close'",
        ),
        ("conn.send('hi')", "conn:send(...)"),
        ("conn.events()", "conn:events(...)"),
    ] {
        assert_raises(&format!("{CONN} {call}"), message);
    }
}

#[test]
fn a_malformed_or_repeated_subprotocol_raises() {
    for (protocols, message) in [
        ("'chat'", "protocols must be a list of strings"),
        ("{ 5 }", "protocols[1] must be a string"),
        ("{ 'ok', '' }", "protocols[2]"),
        ("{ 'a b' }", "protocols[1]"),
        ("{ 'a,b' }", "protocols[1]"),
        ("{ 'caf\\u{e9}' }", "protocols[1]"),
        ("{ 'chat', 'v2', 'chat' }", "\"chat\" twice"),
    ] {
        let call = format!("net.connect('ws://127.0.0.1:1', {{ protocols = {protocols} }})");
        assert_raises(&call, message);
    }
}

#[test]
fn a_close_code_or_reason_a_browser_rejects_raises() {
    for code in ["0", "999", "1001", "1006", "2999", "5000", "1000.5", "0/0"] {
        assert_raises(
            &format!("{CONN} conn:close({code})"),
            "connection:close: the code must be 1000 or 3000 to 4999",
        );
    }
    // 62 two-byte characters: 124 bytes, one too many.
    assert_raises(
        &format!("{CONN} conn:close(1000, ('\\u{{e9}}'):rep(62))"),
        "the reason is 124 bytes long, and 123 is the most",
    );
    assert_raises(
        &format!("{CONN} conn:close(1000, '\\255')"),
        "the reason isn't valid UTF-8",
    );
}

#[test]
fn the_longest_close_reason_is_accepted() {
    let server = TestServer::echo();
    let mut game = Online::log(
        &server.url(),
        "function On_event(e) if e.type == 'open' then Conn:close(4999, ('r'):rep(123)) end end",
    );
    let expected = format!("close 4999 '{}' clean", "r".repeat(123));
    assert_eq!(game.events_until_close()[1], expected);
}

#[test]
fn text_that_isnt_utf8_raises_whatever_the_status() {
    assert_raises(
        &format!("{CONN} conn:send('\\255')"),
        "connection:send: the text isn't valid UTF-8",
    );
}

#[test]
fn connecting_without_network_access_raises() {
    let server = TestServer::echo();
    let call = format!("net.connect('{}')", server.url());
    for config in ["", "network = false"] {
        let error = error_of(config, &call);
        assert!(error.contains("network = true"), "{error}");
    }
    assert_eq!(server.clients(), 0);
}

#[test]
fn network_access_declared_after_the_start_needs_a_restart() {
    let _audio = crate::audio_engine::lock_engine_for_test();
    let dir = tempfile::TempDir::new().unwrap();
    let main = dir.path().join("main.lua");
    std::fs::write(&main, "function _init() end").unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(crate::vfs::FsBacked::from_script_path(&main));
    let mut game = Online::on(&vfs).game;
    std::fs::write(&main, "function _config() return { network = true } end").unwrap();
    assert!(game.reset());
    let lua = game.frame().lua;
    let error = lua.load("net.connect('ws://127.0.0.1:1')").exec();
    let error = error.unwrap_err().to_string();
    assert!(error.contains("restart the game"), "{error}");
}
