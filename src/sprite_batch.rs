//! Interpreting a **sprite batch**'s positions table, apart from drawing,
//! so it can be tested without a window.

use mlua::prelude::*;

/// Copies the array part of `positions` (indices `1..=#positions`, read
/// raw) into `buf`, replacing what was there. Values are read as they
/// are, so [`points`] can report a non-number instead of a conversion
/// failing inside Rust.
pub fn read_positions(positions: &LuaTable, buf: &mut Vec<LuaValue>) -> LuaResult<()> {
    buf.clear();
    let len = positions.raw_len();
    buf.reserve(len);
    for i in 1..=len {
        buf.push(positions.raw_get::<LuaValue>(i)?);
    }
    Ok(())
}

/// The points of a sprite batch's flat positions table `{x1, y1, x2, y2,
/// ...}`, each rounded to game-space pixels as `gfx.spr` rounds them.
/// An odd count or a non-number value is an `Err` with the message the
/// call `name` raises.
pub fn points<'a>(
    name: &str,
    values: &'a [LuaValue],
) -> Result<impl Iterator<Item = (f32, f32)> + 'a, String> {
    if !values.len().is_multiple_of(2) {
        return Err(format!(
            "{name}: positions has {} values; expected x, y pairs",
            values.len()
        ));
    }
    if let Some((i, v)) = values.iter().enumerate().find(|(_, v)| coord(v).is_none()) {
        return Err(format!(
            "bad positions[{}] to '{name}' (number expected, got {})",
            i + 1,
            v.type_name()
        ));
    }
    Ok(values
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[x, y]| (coord(x).unwrap_or(0.0), coord(y).unwrap_or(0.0))))
}

/// `v` as a game-space pixel coordinate: converted to `f32` like a
/// `gfx.spr` argument, then rounded as `gfx.spr` rounds.
fn coord(v: &LuaValue) -> Option<f32> {
    match v {
        LuaValue::Integer(i) => Some((*i as f32).round()),
        LuaValue::Number(n) => Some((*n as f32).round()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pts(values: &[LuaValue]) -> Result<Vec<(f32, f32)>, String> {
        points("gfx.spr_batch", values).map(Iterator::collect)
    }

    #[test]
    fn an_empty_table_has_no_points() {
        assert_eq!(pts(&[]), Ok(vec![]));
    }

    #[test]
    fn one_pair_is_one_point() {
        assert_eq!(
            pts(&[LuaValue::Integer(3), LuaValue::Integer(4)]),
            Ok(vec![(3.0, 4.0)])
        );
    }

    #[test]
    fn many_pairs_are_points_in_order() {
        let values: Vec<LuaValue> = (0..8).map(LuaValue::Integer).collect();
        assert_eq!(
            pts(&values),
            Ok(vec![(0.0, 1.0), (2.0, 3.0), (4.0, 5.0), (6.0, 7.0)])
        );
    }

    #[test]
    fn whole_number_floats_are_the_same_points_as_integers() {
        let ints: Vec<LuaValue> = [3, -4, 0, 7].map(LuaValue::Integer).into();
        let floats: Vec<LuaValue> = [3.0, -4.0, 0.0, 7.0].map(LuaValue::Number).into();
        assert_eq!(pts(&floats), pts(&ints));
        assert_eq!(pts(&floats), Ok(vec![(3.0, -4.0), (0.0, 7.0)]));
    }

    #[test]
    fn points_round_to_pixels_as_gfx_spr_does() {
        // gfx.spr rounds half away from zero (f32::round in its draw path).
        let values = [
            LuaValue::Number(2.5),
            LuaValue::Number(-0.5),
            LuaValue::Number(1.49),
            LuaValue::Number(-2.51),
        ];
        assert_eq!(pts(&values), Ok(vec![(3.0, -1.0), (1.0, -3.0)]));
    }

    #[test]
    fn an_odd_count_is_an_error_naming_the_call() {
        let values = [
            LuaValue::Integer(1),
            LuaValue::Integer(2),
            LuaValue::Integer(3),
        ];
        assert_eq!(
            pts(&values),
            Err("gfx.spr_batch: positions has 3 values; expected x, y pairs".to_string())
        );
    }

    #[test]
    fn a_non_number_is_an_error_naming_its_position() {
        let values = [
            LuaValue::Integer(1),
            LuaValue::Integer(2),
            LuaValue::Boolean(true),
            LuaValue::Nil,
        ];
        assert_eq!(
            pts(&values),
            Err("bad positions[3] to 'gfx.spr_batch' (number expected, got boolean)".to_string())
        );
    }
}
