//! Reading a **triangle batch**'s arguments, apart from drawing, so it
//! can be tested without a window. [`renderer`] draws what comes out.

pub(crate) mod renderer;

use mlua::prelude::*;

/// The numbers of one triangle: `x, y, distance, u, v` for each of its
/// three corners, then its **palette slot**.
pub(crate) const TRIANGLE: usize = 3 * CORNER + 1;
/// The numbers of one corner.
pub(crate) const CORNER: usize = 5;
/// Where a corner keeps its distance from the viewer.
const DISTANCE: usize = 2;

/// Where a triangle batch takes its texture from.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Source {
    /// None: each triangle is filled with its palette slot's color.
    Flat,
    /// The **sprite sheet**.
    Sheet,
    /// The **image** of this name.
    Image(LuaString),
}

/// Everything a triangle batch shares, from `gfx.tri_batch`'s `options`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Options {
    pub(crate) source: Source,
    /// The part of the source that is the texture; all of it without one.
    pub(crate) rect: Option<Rect>,
    /// The **alpha**, not yet held to `0..1`, like every drawing call's.
    pub(crate) alpha: f32,
    pub(crate) fog: Option<Fog>,
}

/// A rectangle of a picture, in whole pixels, at least one each way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rect {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) w: f32,
    pub(crate) h: f32,
}

impl Rect {
    /// The texture of a batch with `rect` in a picture of this size.
    /// `None` when the rectangle leaves the picture: like a sprite index
    /// past the sheet's end, that draws nothing.
    pub(crate) fn within(rect: Option<Self>, width: f32, height: f32) -> Option<Self> {
        let all = Self {
            x: 0.0,
            y: 0.0,
            w: width,
            h: height,
        };
        let rect = rect.unwrap_or(all);
        let inside =
            rect.x >= 0.0 && rect.y >= 0.0 && rect.x + rect.w <= width && rect.y + rect.h <= height;
        inside.then_some(rect)
    }
}

/// A fog: nothing of it up to the distance `from`, only its **palette
/// slot**'s color at `to` and beyond. `to` is always more than `from`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fog {
    pub(crate) slot: i32,
    pub(crate) from: f32,
    pub(crate) to: f32,
}

/// Reads `gfx.tri_batch`'s `options`. A field it doesn't know is an
/// error, so a misspelled one isn't a flat batch by surprise.
pub(crate) fn read_options(options: Option<&LuaTable>) -> Result<Options, String> {
    let mut sheet = false;
    let mut image = None;
    let mut rect = None;
    let mut alpha = 1.0;
    let mut fog = None;
    if let Some(options) = options {
        for pair in options.pairs::<LuaValue, LuaValue>() {
            let (key, value) = pair.map_err(|e| e.to_string())?;
            match &*option_name(&key) {
                "sheet" => match value {
                    LuaValue::Boolean(on) => sheet = on,
                    other => return Err(bad_type("sheet", "boolean", &other)),
                },
                "image" => match value {
                    LuaValue::String(name) => image = Some(name),
                    other => return Err(bad_type("image", "string", &other)),
                },
                "rect" => rect = Some(read_rect(&value)?),
                "alpha" => alpha = number("alpha", &value)?,
                "fog" => fog = Some(read_fog(&value)?),
                unknown => {
                    return Err(format!(
                        "gfx.tri_batch: unknown option '{unknown}'; expected sheet, image, rect, alpha or fog"
                    ));
                }
            }
        }
    }
    let source = match (sheet, image) {
        (true, Some(_)) => {
            return Err(
                "gfx.tri_batch: options has both sheet and image; expected one of them".to_string(),
            );
        }
        (true, None) => Source::Sheet,
        (false, Some(name)) => Source::Image(name),
        (false, None) => Source::Flat,
    };
    if rect.is_some() && source == Source::Flat {
        return Err("gfx.tri_batch: options has a rect but no sheet or image".to_string());
    }
    Ok(Options {
        source,
        rect,
        alpha,
        fog,
    })
}

fn read_rect(value: &LuaValue) -> Result<Rect, String> {
    let names = ["x", "y", "w", "h"];
    let values = read_fields("rect", value, names, "x, y, w or h")?;
    for (name, v) in names.iter().zip(values) {
        if v.fract() != 0.0 {
            return Err(bad_value(&format!("rect.{name}"), "whole number", v));
        }
    }
    let [x, y, w, h] = values;
    for (name, size) in [("rect.w", w), ("rect.h", h)] {
        if size < 1.0 {
            return Err(bad_value(name, "1 or more", size));
        }
    }
    Ok(Rect { x, y, w, h })
}

fn read_fog(value: &LuaValue) -> Result<Fog, String> {
    let names = ["color", "from", "to"];
    let [slot, from, to] = read_fields("fog", value, names, "color, from or to")?;
    if from < 0.0 {
        return Err(bad_value("fog.from", "0 or more", from));
    }
    if to <= from {
        return Err(bad_value("fog.to", "more than from", to));
    }
    Ok(Fog {
        slot: slot as i32,
        from,
        to,
    })
}

/// The numbers of the table that is option `name`, in the order of
/// `fields`. All of them must be there, and nothing else; `expected`
/// lists them for the error.
fn read_fields<const N: usize>(
    name: &str,
    value: &LuaValue,
    fields: [&str; N],
    expected: &str,
) -> Result<[f32; N], String> {
    let LuaValue::Table(table) = value else {
        return Err(bad_type(name, "table", value));
    };
    for pair in table.pairs::<LuaValue, LuaValue>() {
        let (key, _) = pair.map_err(|e| e.to_string())?;
        let key = option_name(&key);
        if !fields.contains(&&*key) {
            return Err(format!(
                "gfx.tri_batch: unknown option '{name}.{key}'; expected {expected}"
            ));
        }
    }
    let mut values = [0.0; N];
    for (into, field) in values.iter_mut().zip(fields) {
        let value: LuaValue = table.raw_get(field).map_err(|e| e.to_string())?;
        *into = number(&format!("{name}.{field}"), &value)?;
    }
    Ok(values)
}

/// `value` as the graphics card gets it: a number that isn't NaN or
/// infinite.
fn number(name: &str, value: &LuaValue) -> Result<f32, String> {
    let n = match value {
        LuaValue::Integer(i) => *i as f32,
        LuaValue::Number(n) => *n as f32,
        other => return Err(bad_type(name, "number", other)),
    };
    if n.is_finite() {
        Ok(n)
    } else {
        Err(bad_value(name, "finite number", n))
    }
}

/// `key` as an error shows it.
fn option_name(key: &LuaValue) -> String {
    match key {
        LuaValue::String(name) => name.to_string_lossy(),
        LuaValue::Integer(i) => i.to_string(),
        other => other.type_name().to_string(),
    }
}

fn bad_type(name: &str, expected: &str, got: &LuaValue) -> String {
    // Lua's `type` calls an integer a number too.
    let got = if got.is_number() || got.is_integer() {
        "number"
    } else {
        got.type_name()
    };
    bad_value(name, expected, got)
}

fn bad_value(name: &str, expected: &str, got: impl std::fmt::Display) -> String {
    format!("bad options.{name} to 'gfx.tri_batch' ({expected} expected, got {got})")
}

/// Copies the values of `triangles` (indices `1..=#triangles`, read raw)
/// into `buf`, replacing what was there. The error is a wrong length, the
/// first value that isn't a number, or the first distance that isn't
/// above zero; the message is the one the game sees.
pub(crate) fn read_triangles(
    lua: &Lua,
    triangles: &LuaTable,
    buf: &mut Vec<f32>,
) -> Result<(), String> {
    let len = triangles.raw_len();
    if !len.is_multiple_of(TRIANGLE) {
        return Err(format!(
            "gfx.tri_batch: triangles has {len} values; expected {TRIANGLE} for each triangle"
        ));
    }
    if let Some((i, got)) = read_numbers(lua, triangles, len, buf).map_err(|e| e.to_string())? {
        return Err(format!(
            "bad triangles[{i}] to 'gfx.tri_batch' (number expected, got {got})"
        ));
    }
    for (t, triangle) in buf.as_chunks::<TRIANGLE>().0.iter().enumerate() {
        for corner in 0..3 {
            let at = corner * CORNER + DISTANCE;
            let distance = triangle[at];
            // A NaN is not above zero either.
            if distance.is_nan() || distance <= 0.0 {
                return Err(format!(
                    "bad triangles[{}] to 'gfx.tri_batch' (distance above 0 expected, got {distance})",
                    t * TRIANGLE + at + 1
                ));
            }
        }
    }
    Ok(())
}

/// Reads the first `len` values of `table` into `buf`, all in one
/// protected call: a batch of 2,000 triangles is 32,000 values a frame,
/// and `raw_get` would protect each of them. Returns the place and type
/// of the first value that isn't a number, where it stops.
fn read_numbers(
    lua: &Lua,
    table: &LuaTable,
    len: usize,
    buf: &mut Vec<f32>,
) -> LuaResult<Option<(usize, String)>> {
    buf.clear();
    buf.reserve(len);
    let mut bad = None;
    // SAFETY: `exec_raw` puts the table at index 1 and leaves room for the
    // one value that is on top of it at a time. Nothing in the closure
    // raises a Lua error or runs Lua code: `lua_rawgeti` ignores
    // metatables, and `lua_tonumber` only sees numbers. `lua_typename`
    // returns a static string. The stack is empty again at the end, so
    // there are no results to read.
    unsafe {
        lua.exec_raw::<()>(table, |state| {
            for i in 1..=len {
                mlua::ffi::lua_rawgeti(state, 1, i as _);
                let kind = mlua::ffi::lua_type(state, -1);
                if kind != mlua::ffi::LUA_TNUMBER {
                    let name = std::ffi::CStr::from_ptr(mlua::ffi::lua_typename(state, kind));
                    bad = Some((i, name.to_string_lossy().into_owned()));
                    break;
                }
                buf.push(mlua::ffi::lua_tonumber(state, -1) as f32);
                mlua::ffi::lua_pop(state, 1);
            }
            mlua::ffi::lua_settop(state, 0);
        })?;
    }
    Ok(bad)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `gfx.tri_batch` reads from the Lua table `source` builds.
    fn triangles(source: &str) -> Result<Vec<f32>, String> {
        let lua = Lua::new();
        let table: LuaTable = lua.load(source).eval().unwrap();
        // A frame's second batch reads into the first one's buffer.
        let mut buf = vec![7.0; 40];
        read_triangles(&lua, &table, &mut buf)?;
        Ok(buf)
    }

    fn options(lua: &Lua, source: &str) -> Result<Options, String> {
        let table: Option<LuaTable> = lua.load(source).eval().unwrap();
        read_options(table.as_ref())
    }

    fn plain(source: Source) -> Options {
        Options {
            source,
            rect: None,
            alpha: 1.0,
            fog: None,
        }
    }

    #[test]
    fn an_empty_table_has_no_triangles() {
        assert_eq!(triangles("return {}"), Ok(vec![]));
    }

    #[test]
    fn values_come_out_in_order_integers_and_fractions_alike() {
        assert_eq!(
            triangles("return { 1, 2.5, 3, 0, 0, -4, 5, 6.5, 8, 0, 7, 8, 9, 8, 8, 12 }"),
            Ok(vec![
                1.0, 2.5, 3.0, 0.0, 0.0, -4.0, 5.0, 6.5, 8.0, 0.0, 7.0, 8.0, 9.0, 8.0, 8.0, 12.0
            ])
        );
    }

    #[test]
    fn a_length_that_is_no_whole_number_of_triangles_is_an_error() {
        assert_eq!(
            triangles("local t = {} for i = 1, 17 do t[i] = 1 end return t"),
            Err(
                "gfx.tri_batch: triangles has 17 values; expected 16 for each triangle".to_string()
            )
        );
    }

    #[test]
    fn the_first_value_that_is_no_number_is_an_error_naming_its_place() {
        let with = |change: &str| {
            triangles(&format!(
                "local t = {{}} for i = 1, 32 do t[i] = 1 end {change} return t"
            ))
        };
        assert_eq!(
            with("t[20] = '5' t[31] = {}"),
            Err("bad triangles[20] to 'gfx.tri_batch' (number expected, got string)".to_string())
        );
        assert_eq!(
            with("t[16] = false"),
            Err("bad triangles[16] to 'gfx.tri_batch' (number expected, got boolean)".to_string())
        );
    }

    #[test]
    fn a_distance_that_is_not_above_zero_is_an_error_naming_its_place() {
        for (place, value, shown) in [
            (3, "0", "0"),
            (8, "-2.5", "-2.5"),
            (13, "0/0", "NaN"),
            // Above zero in Lua, but not once the graphics card has it.
            (29, "1e-60", "0"),
        ] {
            let source = format!(
                "local t = {{}} for i = 1, 32 do t[i] = 1 end t[{place}] = {value} return t"
            );
            assert_eq!(
                triangles(&source),
                Err(format!(
                    "bad triangles[{place}] to 'gfx.tri_batch' (distance above 0 expected, got {shown})"
                ))
            );
        }
    }

    #[test]
    fn only_a_distance_has_to_be_above_zero() {
        assert!(
            triangles("return { -1, 0, 1, -1, 0,  0, -1, 1, 0, -1,  0, 0, 1, 0, 0,  0 }").is_ok()
        );
    }

    #[test]
    fn a_batch_is_flat_unless_its_options_name_a_source() {
        let lua = Lua::new();
        for flat in ["return nil", "return {}", "return { sheet = false }"] {
            assert_eq!(options(&lua, flat), Ok(plain(Source::Flat)), "{flat}");
        }
        assert_eq!(
            options(&lua, "return { sheet = true }"),
            Ok(plain(Source::Sheet))
        );
        let name = lua.create_string("track").unwrap();
        assert_eq!(
            options(&lua, "return { image = 'track' }"),
            Ok(plain(Source::Image(name)))
        );
    }

    #[test]
    fn a_batch_takes_a_rectangle_an_alpha_and_a_fog() {
        let lua = Lua::new();
        assert_eq!(
            options(
                &lua,
                "return {
                   sheet = true, rect = { x = 16, y = 32.0, w = 16, h = 8 }, alpha = 0.25,
                   fog = { color = 13, from = 0, to = 40.5 },
                 }"
            ),
            Ok(Options {
                source: Source::Sheet,
                rect: Some(Rect {
                    x: 16.0,
                    y: 32.0,
                    w: 16.0,
                    h: 8.0
                }),
                alpha: 0.25,
                fog: Some(Fog {
                    slot: 13,
                    from: 0.0,
                    to: 40.5
                }),
            })
        );
    }

    #[test]
    fn a_rectangle_that_leaves_the_picture_is_no_texture() {
        let within = |x, y, w, h| Rect::within(Some(Rect { x, y, w, h }), 64.0, 32.0);
        assert!(within(48.0, 16.0, 16.0, 16.0).is_some(), "the last cell");
        assert!(within(0.0, 0.0, 64.0, 32.0).is_some(), "all of it");
        for (x, y, w, h) in [
            (49.0, 16.0, 16.0, 16.0),
            (48.0, 17.0, 16.0, 16.0),
            (-1.0, 0.0, 16.0, 16.0),
            (0.0, -1.0, 16.0, 16.0),
            (64.0, 0.0, 1.0, 1.0),
        ] {
            assert_eq!(within(x, y, w, h), None, "{x}, {y}, {w}, {h}");
        }
    }

    #[test]
    fn without_a_rectangle_the_texture_is_the_whole_picture() {
        let all = Rect {
            x: 0.0,
            y: 0.0,
            w: 24.0,
            h: 20.0,
        };
        assert_eq!(Rect::within(None, 24.0, 20.0), Some(all));
    }

    #[test]
    fn options_a_batch_cannot_follow_are_errors() {
        let lua = Lua::new();
        for (source, error) in [
            (
                "return { sheet = true, image = 'track' }",
                "gfx.tri_batch: options has both sheet and image; expected one of them",
            ),
            (
                "return { imge = 'track' }",
                "gfx.tri_batch: unknown option 'imge'; expected sheet, image, rect, alpha or fog",
            ),
            (
                "return { 'track' }",
                "gfx.tri_batch: unknown option '1'; expected sheet, image, rect, alpha or fog",
            ),
            (
                "return { image = 3 }",
                "bad options.image to 'gfx.tri_batch' (string expected, got number)",
            ),
            (
                "return { sheet = 'yes' }",
                "bad options.sheet to 'gfx.tri_batch' (boolean expected, got string)",
            ),
            (
                "return { rect = { x = 0, y = 0, w = 16, h = 16 } }",
                "gfx.tri_batch: options has a rect but no sheet or image",
            ),
            (
                "return { sheet = true, rect = 3 }",
                "bad options.rect to 'gfx.tri_batch' (table expected, got number)",
            ),
            (
                "return { sheet = true, rect = { 0, y = 0, w = 16, h = 16 } }",
                "gfx.tri_batch: unknown option 'rect.1'; expected x, y, w or h",
            ),
            (
                "return { sheet = true, rect = { x = 0, w = 16, h = 16 } }",
                "bad options.rect.y to 'gfx.tri_batch' (number expected, got nil)",
            ),
            (
                "return { sheet = true, rect = { x = 0, y = 0, w = 0, h = 16 } }",
                "bad options.rect.w to 'gfx.tri_batch' (1 or more expected, got 0)",
            ),
            (
                "return { sheet = true, rect = { x = 0, y = 0, w = 16, h = -16 } }",
                "bad options.rect.h to 'gfx.tri_batch' (1 or more expected, got -16)",
            ),
            (
                "return { sheet = true, rect = { x = 0.5, y = 0, w = 16, h = 16 } }",
                "bad options.rect.x to 'gfx.tri_batch' (whole number expected, got 0.5)",
            ),
            (
                "return { alpha = 0/0 }",
                "bad options.alpha to 'gfx.tri_batch' (finite number expected, got NaN)",
            ),
            (
                "return { fog = 13 }",
                "bad options.fog to 'gfx.tri_batch' (table expected, got number)",
            ),
            (
                "return { fog = { color = 13, start = 10, to = 40 } }",
                "gfx.tri_batch: unknown option 'fog.start'; expected color, from or to",
            ),
            (
                "return { fog = { from = 10, to = 40 } }",
                "bad options.fog.color to 'gfx.tri_batch' (number expected, got nil)",
            ),
            (
                "return { fog = { color = 13, from = -1, to = 40 } }",
                "bad options.fog.from to 'gfx.tri_batch' (0 or more expected, got -1)",
            ),
            (
                "return { fog = { color = 13, from = 40, to = 40 } }",
                "bad options.fog.to to 'gfx.tri_batch' (more than from expected, got 40)",
            ),
            (
                "return { fog = { color = 13, from = 1, to = math.huge } }",
                "bad options.fog.to to 'gfx.tri_batch' (finite number expected, got inf)",
            ),
        ] {
            assert_eq!(options(&lua, source), Err(error.to_string()), "{source}");
        }
    }
}
