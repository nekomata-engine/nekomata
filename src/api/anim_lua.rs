//! The `anim` engine table: a thin Lua binding over the pure animation
//! core in [`crate::anim`]. Each call reads the game's animation table
//! afresh, so a re-saved animation file takes effect at once.

use super::{fallible, wrap};
use crate::anim::{Animation, AnimationFrame, Mode};
use mlua::prelude::*;

/// Builds the `anim` table: `anim.frame(a, t)` and
/// `anim.events(a, t0, t1)`. Bad input raises a Lua error through
/// [`fallible`], never a Rust `Err` (see [`wrap`]).
pub(crate) fn anim_table(lua: &Lua) -> LuaResult<LuaTable> {
    let anim = lua.create_table()?;

    let frame = lua.create_function(
        |lua, (a, t): (LuaTable, f64)| -> LuaResult<(LuaValue, Option<String>)> {
            let found = animation_from_lua(&a).and_then(|a| {
                finite(t, "t")?;
                Ok(a.frame_at(t).map(|f| f.spr))
            });
            match found {
                Ok(Some(spr)) => Ok((spr.into_lua(lua)?, None)),
                Ok(None) => Ok((LuaValue::Nil, None)),
                Err(e) => Ok((LuaValue::Nil, Some(format!("anim.frame: {e}")))),
            }
        },
    )?;
    let frame = fallible(lua, frame)?;
    anim.set(
        "frame",
        wrap(lua, frame, "anim.frame", &["table", "number"])?,
    )?;

    let events = lua.create_function(
        |lua, (a, t0, t1): (LuaTable, f64, f64)| -> LuaResult<(LuaValue, Option<String>)> {
            let found = animation_from_lua(&a).and_then(|a| {
                finite(t0, "t0")?;
                finite(t1, "t1")?;
                Ok(a.events_between(t0, t1)
                    .map_err(|e| e.to_string())?
                    .into_iter()
                    .map(str::to_owned)
                    .collect::<Vec<_>>())
            });
            match found {
                Ok(names) => Ok((LuaValue::Table(lua.create_sequence_from(names)?), None)),
                Err(e) => Ok((LuaValue::Nil, Some(format!("anim.events: {e}")))),
            }
        },
    )?;
    let events = fallible(lua, events)?;
    anim.set(
        "events",
        wrap(lua, events, "anim.events", &["table", "number", "number"])?,
    )?;

    Ok(anim)
}

fn finite(t: f64, name: &str) -> Result<(), String> {
    if t.is_finite() {
        Ok(())
    } else {
        Err(format!("{name} must be a finite number, got {t}"))
    }
}

/// Reads an animation table in the ADR 0015 shape, or says what is wrong
/// with it.
fn animation_from_lua(a: &LuaTable) -> Result<Animation, String> {
    let mode = match a.raw_get::<LuaValue>("mode") {
        Ok(LuaValue::String(s)) => Mode::from_name(&s.to_string_lossy()),
        _ => None,
    }
    .ok_or("mode must be \"loop\" or \"once\"")?;
    let Ok(LuaValue::Table(list)) = a.raw_get::<LuaValue>("frames") else {
        return Err("frames must be a list of { spr, ms, event? }".into());
    };
    let mut frames = Vec::with_capacity(list.raw_len());
    for i in 1..=list.raw_len() {
        let Ok(LuaValue::Table(f)) = list.raw_get::<LuaValue>(i) else {
            return Err(format!("frames[{i}] must be a table {{ spr, ms, event? }}"));
        };
        let spr = integer(&f, "spr")
            .ok_or_else(|| format!("frames[{i}].spr must be an integer sprite index"))?;
        let ms = integer(&f, "ms")
            .and_then(|ms| u32::try_from(ms).ok())
            .filter(|&ms| ms >= 1)
            .ok_or_else(|| format!("frames[{i}].ms must be a positive integer"))?;
        let event = match f.raw_get::<LuaValue>("event") {
            Ok(LuaValue::Nil) => None,
            Ok(LuaValue::String(s)) => Some(s.to_string_lossy()),
            _ => return Err(format!("frames[{i}].event must be a string or nil")),
        };
        frames.push(AnimationFrame { spr, ms, event });
    }
    Ok(Animation { mode, frames })
}

/// `t[key]` as an integer, accepting a float with no fractional part
/// (LuaJIT has no integer subtype).
fn integer(t: &LuaTable, key: &str) -> Option<i64> {
    match t.raw_get::<LuaValue>(key).ok()? {
        LuaValue::Integer(i) => Some(i),
        LuaValue::Number(n) if n.fract() == 0.0 && n.abs() < 2f64.powi(53) => Some(n as i64),
        _ => None,
    }
}
