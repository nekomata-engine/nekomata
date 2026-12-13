//! Equivalence table for the Lua argument validator behind [`wrap`].
//!
//! Each [`Row`] is one call a game could make: the declared types, the
//! Lua argument list, and what the game sees (the arguments that reach
//! the Rust function, or the exact error text). [`check_table`] takes
//! the validator under test as a parameter, so the same rows pin both
//! the generated validator and the shared runtime one it replaced (kept
//! here as the oracle).

use super::*;

/// A validator under test: same contract as [`wrap`]. It may assume
/// [`install_wrap_helper`] has already run on `lua`.
pub(crate) type Validator = fn(&Lua, LuaFunction, &str, &[&str]) -> LuaResult<LuaFunction>;

/// The validator every binding used before the generated one: a single
/// shared Lua helper that re-reads the declared types on every call.
/// Kept as the oracle the generated [`wrap`] must agree with.
const ORACLE_LUA: &str = r##"
return function(raw, name, ...)
  local n = select("#", ...)
  local types = {...}
  return function(...)
    local got_n = select("#", ...)
    for i = 1, n do
      local expected = types[i]
      -- A trailing `?` marks an optional arg: nil or absent is fine.
      local optional = expected:sub(-1) == "?"
      if optional then expected = expected:sub(1, -2) end
      -- Short-arg check before `type()` so the error names the missing
      -- index instead of complaining about `type()`'s own contract.
      if i > got_n then
        if optional then break end
        error(string.format(
          "bad argument #%d to '%s' (%s expected, got nil)",
          i, name, expected
        ), 2)
      end
      if expected ~= "any" then
        local got = type(select(i, ...))
        if got ~= expected and not (optional and got == "nil") then
          error(string.format(
            "bad argument #%d to '%s' (%s expected, got %s)",
            i, name, expected, got
          ), 2)
        end
      end
    end
    return raw(...)
  end
end
"##;

/// [`ORACLE_LUA`] with the same contract as [`wrap`].
pub(crate) fn oracle_wrap(
    lua: &Lua,
    raw: LuaFunction,
    name: &str,
    types: &[&str],
) -> LuaResult<LuaFunction> {
    let helper: LuaFunction = lua.load(ORACLE_LUA).set_name("=oracle").eval()?;
    let mut args: Vec<LuaValue> = Vec::with_capacity(types.len() + 2);
    args.push(LuaValue::Function(raw));
    args.push(LuaValue::String(lua.create_string(name)?));
    for t in types {
        args.push(LuaValue::String(lua.create_string(*t)?));
    }
    helper.call(LuaMultiValue::from_vec(args))
}

/// What a call produces.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// The call reached Rust with these arguments, rendered by
    /// [`render`]. Arguments the caller left out are absent; an
    /// explicit `nil` shows as `"nil"`.
    Reached(Vec<String>),
    /// The call raised this error, read back from `pcall`.
    Raised(String),
}

pub(crate) struct Row {
    /// Declared types, as passed to [`wrap`].
    pub types: &'static [&'static str],
    /// The Lua argument list, spliced into `probe(<args>)`.
    pub args: &'static str,
    /// Calls as `return probe(...)`. A tail call replaces the caller's
    /// frame, so a level-2 error then carries no position.
    pub tail_call: bool,
    pub expect: Expected,
}

pub(crate) enum Expected {
    /// Succeeds; these arguments reach Rust.
    Reached(&'static [&'static str]),
    /// Fails with this full message, including the `caller:1:`
    /// position that a level-2 `error` adds for the calling chunk.
    Raised(&'static str),
}

impl Expected {
    fn outcome(&self) -> Outcome {
        match self {
            Expected::Reached(args) => {
                Outcome::Reached(args.iter().map(|s| s.to_string()).collect())
            }
            Expected::Raised(msg) => Outcome::Raised(msg.to_string()),
        }
    }
}

/// The registered name every row uses; it appears in error text.
pub(crate) const NAME: &str = "gfx.probe";

/// Renders one argument the way the table spells it.
fn render(v: &LuaValue) -> String {
    match v {
        LuaValue::Nil => "nil".into(),
        LuaValue::Boolean(b) => b.to_string(),
        LuaValue::Integer(i) => i.to_string(),
        LuaValue::Number(n) => format!("{n:?}"),
        LuaValue::String(s) => format!("{:?}", s.to_string_lossy()),
        other => other.type_name().into(),
    }
}

/// Runs one row through `validator` in a fresh Lua state and reports
/// what the game would see.
pub(crate) fn run(validator: Validator, row: &Row) -> Outcome {
    let lua = Lua::new();
    install_wrap_helper(&lua).unwrap();
    let seen: Rc<RefCell<Option<Vec<String>>>> = Rc::new(RefCell::new(None));
    let sink = seen.clone();
    let raw = lua
        .create_function(move |_, args: LuaMultiValue| {
            *sink.borrow_mut() = Some(args.iter().map(render).collect());
            Ok("returned")
        })
        .unwrap();
    let wrapped = validator(&lua, raw, NAME, row.types).unwrap();
    lua.globals().set("probe", wrapped).unwrap();
    // The call sits on line 1 of a chunk named `caller`, inside a Lua
    // closure, so a level-2 error is prefixed `caller:1:`, unless the
    // row asks for a tail call (see `Row::tail_call`).
    let call = if row.tail_call {
        "return probe"
    } else {
        "local r = probe"
    };
    let ret = if row.tail_call { "" } else { " return r" };
    let src = format!("return pcall(function() {call}({}){ret} end)", row.args);
    let (ok, value): (bool, LuaValue) = lua.load(src).set_name("=caller").eval().unwrap();
    if ok {
        assert_eq!(
            render(&value),
            "\"returned\"",
            "the wrapper must return what the Rust function returns"
        );
        let reached = seen.borrow_mut().take();
        Outcome::Reached(reached.expect("succeeded without reaching Rust"))
    } else {
        assert!(seen.borrow().is_none(), "a rejected call reached Rust");
        Outcome::Raised(value.as_string().unwrap().to_string_lossy())
    }
}

/// Runs every row of [`ROWS`] through `validator`, failing with the
/// row's types and arguments on the first mismatch.
pub(crate) fn check_table(validator: Validator) {
    for row in ROWS {
        assert_eq!(
            run(validator, row),
            row.expect.outcome(),
            "types {:?}, call probe({})",
            row.types,
            row.args
        );
    }
}

pub(crate) const ROWS: &[Row] = &[
    // Valid calls: values reach Rust unchanged.
    Row {
        types: &["number", "string"],
        args: "1, 'a'",
        tail_call: false,
        expect: Expected::Reached(&["1", "\"a\""]),
    },
    Row {
        types: &["number", "boolean", "table", "function"],
        args: "1.5, false, {}, print",
        tail_call: false,
        expect: Expected::Reached(&["1.5", "false", "table", "function"]),
    },
    Row {
        types: &[],
        args: "",
        tail_call: false,
        expect: Expected::Reached(&[]),
    },
    // Optional arguments: absent stays absent, `nil` arrives as `nil`.
    Row {
        types: &["number", "number?"],
        args: "1",
        tail_call: false,
        expect: Expected::Reached(&["1"]),
    },
    Row {
        types: &["number", "number?"],
        args: "1, nil",
        tail_call: false,
        expect: Expected::Reached(&["1", "nil"]),
    },
    Row {
        types: &["number", "number?"],
        args: "1, 2",
        tail_call: false,
        expect: Expected::Reached(&["1", "2"]),
    },
    // `any` accepts every value, including an explicit `nil`.
    Row {
        types: &["any"],
        args: "'s'",
        tail_call: false,
        expect: Expected::Reached(&["\"s\""]),
    },
    Row {
        types: &["any"],
        args: "true",
        tail_call: false,
        expect: Expected::Reached(&["true"]),
    },
    Row {
        types: &["any"],
        args: "nil",
        tail_call: false,
        expect: Expected::Reached(&["nil"]),
    },
    Row {
        types: &["any?"],
        args: "",
        tail_call: false,
        expect: Expected::Reached(&[]),
    },
    // Extra trailing arguments pass through unchecked.
    Row {
        types: &["number"],
        args: "1, 'extra', nil, true",
        tail_call: false,
        expect: Expected::Reached(&["1", "\"extra\"", "nil", "true"]),
    },
    Row {
        types: &[],
        args: "{}, 2",
        tail_call: false,
        expect: Expected::Reached(&["table", "2"]),
    },
    // Missing required argument: names the index, reports `got nil`.
    Row {
        types: &["number", "string"],
        args: "1",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #2 to 'gfx.probe' (string expected, got nil)",
        ),
    },
    Row {
        types: &["number"],
        args: "",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #1 to 'gfx.probe' (number expected, got nil)",
        ),
    },
    Row {
        types: &["number"],
        args: "nil",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #1 to 'gfx.probe' (number expected, got nil)",
        ),
    },
    // An absent required `any` is still a missing argument.
    Row {
        types: &["any"],
        args: "",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #1 to 'gfx.probe' (any expected, got nil)",
        ),
    },
    // Wrong type.
    Row {
        types: &["number", "string"],
        args: "1, 2",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #2 to 'gfx.probe' (string expected, got number)",
        ),
    },
    // No coercion: a numeric string is not a number.
    Row {
        types: &["number"],
        args: "'1'",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #1 to 'gfx.probe' (number expected, got string)",
        ),
    },
    Row {
        types: &["nil"],
        args: "0",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #1 to 'gfx.probe' (nil expected, got number)",
        ),
    },
    // The first failing argument in position order is the one reported.
    Row {
        types: &["number", "string"],
        args: "'a', 1",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #1 to 'gfx.probe' (number expected, got string)",
        ),
    },
    // Wrong-type optional: the message drops the `?`.
    Row {
        types: &["number", "number?"],
        args: "1, 'x'",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #2 to 'gfx.probe' (number expected, got string)",
        ),
    },
    // Short argument list ending at an optional argument: the checks
    // stop there, so later required arguments are not checked.
    Row {
        types: &["number", "number?", "string"],
        args: "1",
        tail_call: false,
        expect: Expected::Reached(&["1"]),
    },
    Row {
        types: &["number?", "string"],
        args: "",
        tail_call: false,
        expect: Expected::Reached(&[]),
    },
    // ...but an explicit `nil` makes the list long enough to keep
    // checking, so the later required argument is reported missing.
    Row {
        types: &["number?", "string"],
        args: "nil",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #2 to 'gfx.probe' (string expected, got nil)",
        ),
    },
    Row {
        types: &["number?", "string"],
        args: "nil, 's'",
        tail_call: false,
        expect: Expected::Reached(&["nil", "\"s\""]),
    },
    Row {
        types: &["number?", "string"],
        args: "'x', 's'",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #1 to 'gfx.probe' (number expected, got string)",
        ),
    },
    // The same for an optional `any`: absent ends the checks, an
    // explicit `nil` does not.
    Row {
        types: &["any?", "string"],
        args: "",
        tail_call: false,
        expect: Expected::Reached(&[]),
    },
    Row {
        types: &["any?", "string"],
        args: "nil",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #2 to 'gfx.probe' (string expected, got nil)",
        ),
    },
    // A required `nil` takes an explicit `nil` but not an absent one.
    Row {
        types: &["nil"],
        args: "nil",
        tail_call: false,
        expect: Expected::Reached(&["nil"]),
    },
    Row {
        types: &["nil"],
        args: "",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #1 to 'gfx.probe' (nil expected, got nil)",
        ),
    },
    // A trailing run of optional arguments: an explicit `nil` keeps
    // checking the rest.
    Row {
        types: &["number", "number?", "number?"],
        args: "1, nil, 'x'",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #3 to 'gfx.probe' (number expected, got string)",
        ),
    },
    // Tail calls: `return gfx.x(...)` replaces the caller's frame, so a
    // level-2 error has no frame to name and carries no position.
    Row {
        types: &["number"],
        args: "'a'",
        tail_call: true,
        expect: Expected::Raised("bad argument #1 to 'gfx.probe' (number expected, got string)"),
    },
    Row {
        types: &["number"],
        args: "1",
        tail_call: true,
        expect: Expected::Reached(&["1"]),
    },
];

/// Integer argument types ([`INT_TYPES`]). The shared runtime validator
/// predates them, so only the generated [`wrap`] runs these rows.
pub(crate) const INT_ROWS: &[Row] = &[
    // In range: the value reaches Rust as passed, fractions included
    // (mlua truncates those toward zero when converting).
    Row {
        types: &["i32"],
        args: "7",
        tail_call: false,
        expect: Expected::Reached(&["7"]),
    },
    // A whole-number float (every number under LuaJIT) passes like the
    // integer it holds. The probe echoes the argument through `tostring`,
    // which writes a whole-number float as `7` on LuaJIT.
    Row {
        types: &["i32", "u32", "u64"],
        args: "7.0, 7.0, 7.0",
        tail_call: false,
        expect: Expected::Reached(if cfg!(luajit) {
            &["7", "7", "7"]
        } else {
            &["7.0", "7.0", "7.0"]
        }),
    },
    Row {
        types: &["u32"],
        args: "-1.0",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #1 to 'gfx.probe' (u32 expected, got out-of-range number)",
        ),
    },
    Row {
        types: &["i32"],
        args: "-1.5",
        tail_call: false,
        expect: Expected::Reached(&["-1.5"]),
    },
    // Both bounds pass; one step past either fails.
    Row {
        types: &["i32"],
        args: "-2^31, 2^31 - 1",
        tail_call: false,
        // `^` gives a float; LuaJIT writes whole-number floats without `.0`.
        expect: Expected::Reached(if cfg!(luajit) {
            &["-2147483648", "2147483647"]
        } else {
            &["-2147483648.0", "2147483647.0"]
        }),
    },
    Row {
        types: &["i32"],
        args: "2^31",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #1 to 'gfx.probe' (i32 expected, got out-of-range number)",
        ),
    },
    Row {
        types: &["i32"],
        args: "-2^31 - 1",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #1 to 'gfx.probe' (i32 expected, got out-of-range number)",
        ),
    },
    Row {
        types: &["u32"],
        args: "0, 4294967295",
        tail_call: false,
        expect: Expected::Reached(&["0", "4294967295"]),
    },
    Row {
        types: &["u32"],
        args: "-1",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #1 to 'gfx.probe' (u32 expected, got out-of-range number)",
        ),
    },
    Row {
        types: &["u32"],
        args: "4294967296",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #1 to 'gfx.probe' (u32 expected, got out-of-range number)",
        ),
    },
    Row {
        types: &["u64"],
        // LuaJIT has no `math.maxinteger` (numbers are doubles), so it
        // checks the largest whole number a double holds exactly instead.
        args: if cfg!(luajit) {
            "2^53"
        } else {
            "math.maxinteger"
        },
        tail_call: false,
        expect: Expected::Reached(if cfg!(luajit) {
            &["9007199254740992"]
        } else {
            &["9223372036854775807"]
        }),
    },
    Row {
        types: &["u64"],
        args: "2^63",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #1 to 'gfx.probe' (u64 expected, got out-of-range number)",
        ),
    },
    // Non-finite and huge values.
    Row {
        types: &["i32"],
        args: "1e10",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #1 to 'gfx.probe' (i32 expected, got out-of-range number)",
        ),
    },
    Row {
        types: &["i32"],
        args: "-1e10",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #1 to 'gfx.probe' (i32 expected, got out-of-range number)",
        ),
    },
    Row {
        types: &["i32"],
        args: "0/0",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #1 to 'gfx.probe' (i32 expected, got out-of-range number)",
        ),
    },
    Row {
        types: &["i32"],
        args: "math.huge",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #1 to 'gfx.probe' (i32 expected, got out-of-range number)",
        ),
    },
    Row {
        types: &["i32"],
        args: "-math.huge",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #1 to 'gfx.probe' (i32 expected, got out-of-range number)",
        ),
    },
    // Wrong type and missing arguments read as for `number`.
    Row {
        types: &["number", "i32"],
        args: "1, '2'",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #2 to 'gfx.probe' (i32 expected, got string)",
        ),
    },
    Row {
        types: &["i32"],
        args: "",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #1 to 'gfx.probe' (i32 expected, got nil)",
        ),
    },
    // Optional: nil or absent passes, a bad value still fails.
    Row {
        types: &["number", "i32?"],
        args: "1",
        tail_call: false,
        expect: Expected::Reached(&["1"]),
    },
    Row {
        types: &["number", "i32?"],
        args: "1, nil",
        tail_call: false,
        expect: Expected::Reached(&["1", "nil"]),
    },
    Row {
        types: &["number", "i32?"],
        args: "1, 0/0",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #2 to 'gfx.probe' (i32 expected, got out-of-range number)",
        ),
    },
    Row {
        types: &["i32?", "string"],
        args: "math.huge, 's'",
        tail_call: false,
        expect: Expected::Raised(
            "caller:1: bad argument #1 to 'gfx.probe' (i32 expected, got out-of-range number)",
        ),
    },
    Row {
        types: &["i32?", "string"],
        args: "",
        tail_call: false,
        expect: Expected::Reached(&[]),
    },
    // A tail call carries no position, as for every other type.
    Row {
        types: &["i32"],
        args: "1e10",
        tail_call: true,
        expect: Expected::Raised(
            "bad argument #1 to 'gfx.probe' (i32 expected, got out-of-range number)",
        ),
    },
];

#[test]
fn generated_validator_checks_integer_ranges() {
    for row in INT_ROWS {
        assert_eq!(
            run(wrap, row),
            row.expect.outcome(),
            "types {:?}, call probe({})",
            row.types,
            row.args
        );
    }
}

/// End to end through a Rust `i32` parameter: a fraction truncates
/// toward zero, and a value mlua can't convert never reaches it (the
/// error is the validator's, naming the function).
#[test]
fn integer_arguments_reach_rust_truncated_or_not_at_all() {
    let lua = Lua::new();
    install_wrap_helper(&lua).unwrap();
    let raw = lua.create_function(|_, v: i32| Ok(v)).unwrap();
    let wrapped = wrap(&lua, raw, "gfx.spr", &["i32"]).unwrap();
    lua.globals().set("spr", wrapped).unwrap();
    let (a, b): (i32, i32) = lua.load("return spr(1.5), spr(-1.5)").eval().unwrap();
    assert_eq!((a, b), (1, -1));
    let (int, float): (i32, i32) = lua.load("return spr(3), spr(3.0)").eval().unwrap();
    assert_eq!((int, float), (3, 3));
    for bad in ["1e10", "-1e10", "0/0", "math.huge", "-math.huge"] {
        let msg: String = lua
            .load(format!("local ok, e = pcall(spr, {bad}) return e"))
            .eval()
            .unwrap();
        assert_eq!(
            msg, "bad argument #1 to 'gfx.spr' (i32 expected, got out-of-range number)",
            "spr({bad})"
        );
    }
}

#[test]
fn oracle_matches_the_table() {
    check_table(oracle_wrap);
}

#[test]
fn generated_validator_matches_the_table() {
    check_table(wrap);
}

/// Bindings sharing a signature share one generated builder; each
/// still reports its own name and reaches its own function.
#[test]
fn bindings_with_the_same_types_keep_their_own_name_and_function() {
    let lua = Lua::new();
    install_wrap_helper(&lua).unwrap();
    for name in ["gfx.a", "gfx.b"] {
        let tag = name.to_string();
        let raw = lua
            .create_function(move |_, _: f64| Ok(tag.clone()))
            .unwrap();
        let wrapped = wrap(&lua, raw, name, &["number"]).unwrap();
        lua.globals().set(name.replace('.', "_"), wrapped).unwrap();
    }
    let (a, b): (String, String) = lua.load("return gfx_a(1), gfx_b(1)").eval().unwrap();
    assert_eq!((a.as_str(), b.as_str()), ("gfx.a", "gfx.b"));
    let msg: String = lua
        .load("local ok, e = pcall(gfx_b, 'x') return e")
        .eval()
        .unwrap();
    assert_eq!(
        msg,
        "bad argument #1 to 'gfx.b' (number expected, got string)"
    );
}
