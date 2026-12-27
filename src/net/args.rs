//! Checks on what a game passes to `net.connect` and a connection's
//! functions. A browser rejects these with an exception, so every platform
//! raises them as Lua errors. The messages carry no function name; the
//! binding adds it.

use mlua::prelude::*;

/// The most bytes of UTF-8 a close reason holds: a close frame's 125, less
/// the code.
const MAX_REASON: usize = 123;

/// The most bytes a URL and the subprotocols hold together. Servers take
/// little more in a handshake, and the TLS layer keeps only so much while it
/// connects.
const MAX_REQUEST: usize = 8 << 10;

/// The characters HTTP keeps out of a token, which a subprotocol is.
const SEPARATORS: &[u8] = b"()<>@,;:\\\"/[]?={}";

/// Checks a connection's URL. The one returned has its scheme in lowercase:
/// a URL's may be in any case, and the transports compare it. The errors
/// don't quote it, because it can hold a password or a token.
pub(super) fn url(text: &str) -> Result<http::Uri, String> {
    let bad = |why: &str| format!("bad URL: {why}");
    let (scheme, rest) = text.split_once("://").unwrap_or_default();
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "ws" && scheme != "wss" {
        return Err(bad("it must start with ws:// or wss://"));
    }
    if !text.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(bad(
            "percent-encode spaces and characters outside ASCII (%20 is a space)",
        ));
    }
    if text.contains('#') {
        return Err(bad("it can't hold a # fragment"));
    }
    let normal = format!("{scheme}://{rest}");
    let url: http::Uri = normal
        .parse()
        .map_err(|e: http::uri::InvalidUri| bad(&e.to_string()))?;
    let authority = url.authority().map_or("", |a| a.as_str());
    if authority.contains('@') {
        return Err(bad("it can't hold a user name or password"));
    }
    let host = url.host().unwrap_or("");
    if host.is_empty() {
        return Err(bad("it names no host"));
    }
    // `http` reads a port it can't parse as no port at all.
    let port = authority.get(host.len()..).unwrap_or("");
    if !port.is_empty() && url.port_u16().is_none_or(|p| p == 0) {
        return Err(bad("the port must be a number from 1 to 65535"));
    }
    // A query right after the host is on the root path, and the request line
    // has to say so.
    if url
        .path_and_query()
        .is_some_and(|p| p.as_str().starts_with('?'))
    {
        return normal
            .replacen('?', "/?", 1)
            .parse()
            .map_err(|e: http::uri::InvalidUri| bad(&e.to_string()));
    }
    Ok(url)
}

/// Reads and checks `opts.protocols`, the subprotocols to offer.
pub(super) fn protocols(opts: Option<LuaTable>) -> LuaResult<Vec<String>> {
    let fail = |message: String| Err(LuaError::RuntimeError(message));
    let list = match opts.map_or(Ok(LuaValue::Nil), |o| o.get("protocols"))? {
        LuaValue::Nil => return Ok(Vec::new()),
        LuaValue::Table(list) => list,
        other => {
            return fail(format!(
                "protocols must be a list of strings, got {}",
                other.type_name()
            ));
        }
    };
    let mut protocols = Vec::new();
    for (i, entry) in list.sequence_values::<LuaValue>().enumerate() {
        let LuaValue::String(name) = entry? else {
            return fail(format!("protocols[{}] must be a string", i + 1));
        };
        let name = name.to_string_lossy();
        let token = |b: u8| b.is_ascii_graphic() && !SEPARATORS.contains(&b);
        if name.is_empty() || !name.bytes().all(token) {
            return fail(format!(
                "protocols[{}] is {name:?}: a subprotocol is a name with no spaces and none of {}",
                i + 1,
                String::from_utf8_lossy(SEPARATORS)
            ));
        }
        if protocols.contains(&name) {
            return fail(format!("protocols lists {name:?} twice"));
        }
        protocols.push(name);
    }
    Ok(protocols)
}

/// Checks that `url` and `protocols` aren't too long together.
pub(super) fn length(url: &LuaString, protocols: &[String]) -> Result<(), String> {
    let length = url.as_bytes().len() + protocols.iter().map(String::len).sum::<usize>();
    if length > MAX_REQUEST {
        return Err(format!(
            "the URL and protocols are {length} bytes long together, and {MAX_REQUEST} is the most"
        ));
    }
    Ok(())
}

/// Checks a close's code and reason. A reason goes with a code, so one
/// given alone gets 1000, the normal close.
pub(super) fn close(
    code: Option<f64>,
    reason: Option<LuaString>,
) -> Result<(Option<u16>, String), String> {
    let code = match code {
        None => None,
        Some(c) if c.fract() == 0.0 && (c == 1000.0 || (3000.0..=4999.0).contains(&c)) => {
            Some(c as u16)
        }
        Some(c) => return Err(format!("the code must be 1000 or 3000 to 4999, got {c}")),
    };
    let Some(reason) = reason else {
        return Ok((code, String::new()));
    };
    let reason = text(&reason).ok_or("the reason isn't valid UTF-8")?;
    if reason.len() > MAX_REASON {
        return Err(format!(
            "the reason is {} bytes long, and {MAX_REASON} is the most",
            reason.len()
        ));
    }
    Ok((code.or(Some(1000)), reason))
}

/// `s` as text, or `None` when it isn't valid UTF-8.
pub(super) fn text(s: &LuaString) -> Option<String> {
    s.to_str().ok().map(|s| s.to_owned())
}
