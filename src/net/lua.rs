//! The `net` engine table and the connection handles it returns.

use std::rc::Rc;

use mlua::prelude::*;

use super::inbox::Event;
use super::{Connection, Connections, Message, Request, args};
use crate::api::{caught, fallible_at_caller, wrap};

/// Lua source of a connection handle's builder. A handle is a table that
/// holds the Rust connection under a private key, so collecting it on
/// either Lua VM drops the connection. The functions pass that connection
/// last, so `wrap` numbers the arguments as the game counts them.
const HANDLE_LUA: &str = r##"
local error, rawget, setmetatable, type = error, rawget, setmetatable, type
return function(raw)
  local HELD = {}

  local function held_by(conn, name)
    local held = type(conn) == "table" and rawget(conn, HELD)
    if not held then
      error("call it on a connection, with a colon: conn:" .. name .. "(...)", 3)
    end
    return held
  end

  local methods = {}

  -- Reads what is queued now, not what arrives meanwhile, so a busy server
  -- can't keep the loop going.
  function methods.events(conn)
    local held = held_by(conn, "events")
    local err, left = raw.unread(held)
    if err then error(err, 2) end
    return function()
      if left > 0 then
        left = left - 1
        return raw.next_event(held)
      end
    end
  end

  function methods.send(conn, s)
    return raw.send(s, held_by(conn, "send"))
  end

  function methods.send_binary(conn, s)
    return raw.send_binary(s, held_by(conn, "send_binary"))
  end

  function methods.close(conn, code, reason)
    return raw.close(code, reason, held_by(conn, "close"))
  end

  local meta = {
    __index = function(conn, key)
      if key == "status" then
        return raw.status(held_by(conn, "status"))
      end
      return methods[key]
    end,
  }

  return function(held)
    return setmetatable({ [HELD] = held }, meta)
  end
end
"##;

/// The Rust side of a handle.
struct Held(Rc<Connection>);

impl LuaUserData for Held {}

/// Installs the `net` table: `net.connect` and the handles it returns.
pub(crate) fn register_api(lua: &Lua, connections: &Rc<Connections>) -> LuaResult<()> {
    let new_handle = handle_builder(lua)?;
    let connections = Rc::clone(connections);
    let connect = lua.create_function(move |lua, (url, opts): (LuaString, Option<LuaTable>)| {
        let handle = request(&connections, &url, opts)
            .and_then(|request| connections.connect(request).map_err(LuaError::RuntimeError))
            .map_err(|e| named("net.connect", e))
            .and_then(|connection| {
                let held = lua.create_userdata(Held(connection))?;
                new_handle.call::<LuaTable>(held)
            });
        caught(handle)
    })?;
    let connect = fallible_at_caller(lua, connect)?;
    let net = lua.create_table()?;
    net.set(
        "connect",
        wrap(lua, connect, "net.connect", &["string", "table?"])?,
    )?;
    lua.globals().set("net", net)
}

/// Checks `net.connect`'s arguments, then the game's **network access**.
fn request(
    connections: &Connections,
    url: &LuaString,
    opts: Option<LuaTable>,
) -> LuaResult<Request> {
    let uri = args::url(&url.to_string_lossy()).map_err(LuaError::RuntimeError)?;
    let protocols = args::protocols(opts)?;
    args::length(url, &protocols).map_err(LuaError::RuntimeError)?;
    if !connections.has_access() {
        return Err(LuaError::RuntimeError(
            "the game has no network access: return network = true from _config, \
             then restart the game"
                .into(),
        ));
    }
    Ok(Request {
        url: uri,
        protocols,
    })
}

/// The Lua function that turns a [`Held`] connection into a handle.
fn handle_builder(lua: &Lua) -> LuaResult<LuaFunction> {
    let raw = lua.create_table()?;
    let status = lua.create_function(|_, held: LuaValue| {
        caught(connection(&held, "connection.status").map(|c| c.status().as_str()))
    })?;
    let status = fallible_at_caller(lua, status)?;
    raw.set("status", wrap(lua, status, "connection.status", &["any"])?)?;

    // The builder raises its error: called from there, `fallible_at_caller`
    // would name the builder's line.
    let unread = lua.create_function(|_, held: LuaValue| {
        caught(connection(&held, "connection:events").map(|c| c.unread()))
    })?;
    raw.set("unread", unread)?;

    let next_event = lua.create_function(|lua, held: LuaValue| {
        caught(
            connection(&held, "connection:events")
                .and_then(|c| c.next_event().map(|e| event_table(lua, e)).transpose()),
        )
    })?;
    let next_event = fallible_at_caller(lua, next_event)?;
    raw.set(
        "next_event",
        wrap(lua, next_event, "connection:events", &["any"])?,
    )?;

    let send = lua.create_function(|_, (s, held): (LuaString, LuaValue)| {
        caught(connection(&held, "connection:send").and_then(|c| {
            args::text(&s)
                .map(|text| c.send(Message::Text(text)))
                .ok_or_else(|| {
                    LuaError::RuntimeError(
                        "connection:send: the text isn't valid UTF-8; send_binary takes any bytes"
                            .into(),
                    )
                })
        }))
    })?;
    let send = fallible_at_caller(lua, send)?;
    raw.set(
        "send",
        wrap(lua, send, "connection:send", &["string", "any"])?,
    )?;

    let send_binary = lua.create_function(|_, (s, held): (LuaString, LuaValue)| {
        caught(
            connection(&held, "connection:send_binary")
                .map(|c| c.send(Message::Binary(s.as_bytes().to_vec()))),
        )
    })?;
    let send_binary = fallible_at_caller(lua, send_binary)?;
    let types = &["string", "any"];
    raw.set(
        "send_binary",
        wrap(lua, send_binary, "connection:send_binary", types)?,
    )?;

    let close = lua.create_function(
        |_, (code, reason, held): (Option<f64>, Option<LuaString>, LuaValue)| {
            caught(connection(&held, "connection:close").and_then(|c| {
                args::close(code, reason)
                    .map(|(code, reason)| c.close(code, reason))
                    .map_err(|e| named("connection:close", LuaError::RuntimeError(e)))
            }))
        },
    )?;
    let close = fallible_at_caller(lua, close)?;
    let types = &["number?", "string?", "any"];
    raw.set("close", wrap(lua, close, "connection:close", types)?)?;

    let builder: LuaFunction = lua.load(HANDLE_LUA).set_name("=nekomata/net.lua").eval()?;
    builder.call(raw)
}

/// The connection in `held`, for the binding `function`. A game can reach a
/// handle's fields with `pairs` and write anything there, so what a handle
/// holds is an argument to check like any other.
fn connection(held: &LuaValue, function: &str) -> LuaResult<Rc<Connection>> {
    held.as_userdata()
        .and_then(|held| held.borrow::<Held>().ok())
        .map(|held| Rc::clone(&held.0))
        .ok_or_else(|| {
            LuaError::RuntimeError(format!(
                "{function}: this isn't a connection any more: the game wrote over its fields"
            ))
        })
}

/// `error` with the function it came from in front.
fn named(function: &str, error: LuaError) -> LuaError {
    LuaError::RuntimeError(match error {
        LuaError::RuntimeError(message) => format!("{function}: {message}"),
        other => format!("{function}: {other}"),
    })
}

/// The table a game reads for `event`.
fn event_table(lua: &Lua, event: Event) -> LuaResult<LuaTable> {
    let table = lua.create_table()?;
    let kind = match event {
        Event::Open => "open",
        Event::Message(message) => {
            let (data, binary) = match message {
                Message::Text(text) => (lua.create_string(text)?, false),
                Message::Binary(bytes) => (lua.create_string(bytes)?, true),
            };
            table.set("data", data)?;
            table.set("binary", binary)?;
            "message"
        }
        Event::Close {
            code,
            reason,
            clean,
        } => {
            table.set("code", code)?;
            table.set("reason", reason)?;
            table.set("clean", clean)?;
            "close"
        }
        Event::Error(message) => {
            table.set("message", message)?;
            "error"
        }
    };
    table.set("type", kind)?;
    Ok(table)
}
