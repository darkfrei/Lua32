// builtins: native functions of this crate (docs/design.md, 7). a static table of (name, fn);
// the id of a builtin is its index in the table (below 0x8000). the image imports them by name.
// to add a function (math, string, table): write `fn name(cx: &mut Ctx) -> Result<(), Error>` and
// add one line to TABLE. the names are exactly the ones of lua, with the library prefix.

use crate::ctx::Ctx;
use crate::error::Error;
use crate::num::{self, Num};
use crate::lib_math as m;
use crate::lib_string as st;
use crate::lib_table as t;
use crate::value::Value;

pub type BuiltinFn = fn(&mut Ctx<'_, '_, '_>) -> Result<(), Error>;

static TABLE: &[(&str, BuiltinFn)] = &[
    ("type", b_type),
    ("tostring", b_tostring),
    ("tonumber", b_tonumber),
    ("assert", b_assert),
    ("error", b_error),
    ("require", b_require),
    ("math.floor", m::floor),
    ("math.ceil", m::ceil),
    ("math.abs", m::abs),
    ("math.min", m::min),
    ("math.max", m::max),
    ("math.sqrt", m::sqrt),
    ("math.sin", m::sin),
    ("math.cos", m::cos),
    ("math.tan", m::tan),
    ("math.exp", m::exp),
    ("math.log", m::log),
    ("math.fmod", m::fmod),
    ("math.tointeger", m::tointeger),
    ("math.type", m::type_),
    ("string.len", st::len),
    ("string.sub", st::sub),
    ("string.byte", st::byte),
    ("string.char", st::char_),
    ("string.rep", st::rep),
    ("string.lower", st::lower),
    ("string.upper", st::upper),
    ("string.find", st::find),
    ("string.format", st::format),
    ("table.insert", t::insert),
    ("table.remove", t::remove),
    ("table.concat", t::concat),
    ("table.unpack", t::unpack),
    ("table.sort", t::sort),
    #[cfg(feature = "std")]
    ("string.test_len", t_len),
    #[cfg(feature = "std")]
    ("test.apply", t_apply),
    #[cfg(feature = "std")]
    ("test.rep", t_rep),
    #[cfg(feature = "std")]
    ("test.swap", t_swap),
    #[cfg(feature = "std")]
    ("test.table", t_table),
    #[cfg(feature = "std")]
    ("test.sum", t_sum),
    #[cfg(feature = "std")]
    ("test.charge", t_charge),
    #[cfg(feature = "std")]
    ("test.int", t_int),
    #[cfg(feature = "std")]
    ("test.str", t_str),
    #[cfg(feature = "std")]
    ("test.nargs", t_nargs),
    #[cfg(feature = "std")]
    ("test.many", t_many),
];

/// the id of the builtin with this import name
pub fn lookup(name: &[u8]) -> Option<u16> {
    let i = TABLE.iter().position(|e| e.0.as_bytes() == name)?;
    Some(i as u16)
}

/// the n-th builtin with a plain name (no dot): its name and id; these start in the global table
pub fn plain(n: usize) -> Option<(&'static [u8], u16)> {
    let (i, e) = TABLE.iter().enumerate().filter(|(_, e)| !e.0.contains('.')).nth(n)?;
    Some((e.0.as_bytes(), i as u16))
}

/// the id of the builtin `prefix` + `name` (for SELF on strings: prefix "string.")
pub fn find_method(prefix: &[u8], name: &[u8]) -> Option<u16> {
    let i = TABLE.iter().position(|e| {
        let n = e.0.as_bytes();
        n.len() == prefix.len() + name.len() && n.starts_with(prefix) && n.ends_with(name)
    })?;
    Some(i as u16)
}

/// run builtin id
pub fn call(id: u16, cx: &mut Ctx<'_, '_, '_>) -> Result<(), Error> {
    match TABLE.get(id as usize) {
        Some(e) => (e.1)(cx),
        None => Err(Error::Call),
    }
}

fn b_type(cx: &mut Ctx) -> Result<(), Error> {
    if cx.nargs() == 0 {
        return Err(Error::Args);
    }
    let name = cx.arg(0).type_name();
    let s = cx.str_from(name.as_bytes())?;
    cx.ret(s)
}

/// text of a value that is not a string; returns the length written into buf
pub fn text_of(v: Value, buf: &mut [u8; num::NUM_BUF]) -> usize {
    let (prefix, n): (&[u8], i32) = match v {
        Value::Nil => return copy(b"nil", buf),
        Value::Bool(true) => return copy(b"true", buf),
        Value::Bool(false) => return copy(b"false", buf),
        Value::Int(i) => return num::fmt_int(i, buf),
        Value::Float(f) => return num::fmt_float(f, buf),
        Value::Table(h) => (b"table: ", h as i32),
        Value::Func(i) => (b"function: ", i as i32),
        Value::Builtin(i) => (b"function: builtin: ", i as i32),
        Value::Live(i) => (b"live: ", i as i32),
        Value::KStr(_) | Value::HStr(_) => return 0,
    };
    let mut digits = [0u8; num::NUM_BUF];
    let d = num::fmt_int(n, &mut digits);
    let p = copy(prefix, buf);
    buf[p..p + d].copy_from_slice(&digits[..d]);
    p + d
}

fn copy(s: &[u8], buf: &mut [u8; num::NUM_BUF]) -> usize {
    buf[..s.len()].copy_from_slice(s);
    s.len()
}

fn b_tostring(cx: &mut Ctx) -> Result<(), Error> {
    if cx.nargs() == 0 {
        return Err(Error::Args);
    }
    let v = cx.arg(0);
    if v.is_str() {
        return cx.ret(v);
    }
    let mut buf = [0u8; num::NUM_BUF];
    let n = text_of(v, &mut buf);
    let s = cx.str_from(&buf[..n])?;
    cx.ret(s)
}

fn b_tonumber(cx: &mut Ctx) -> Result<(), Error> {
    if cx.nargs() == 0 {
        return Err(Error::Args);
    }
    let v = cx.arg(0);
    let r = match v {
        Value::Int(_) | Value::Float(_) => v,
        _ if v.is_str() => match cx.bytes(v).and_then(num::parse) {
            Some(Num::Int(i)) => Value::Int(i),
            Some(Num::Float(f)) => Value::Float(f),
            None => Value::Nil,
        },
        _ => Value::Nil,
    };
    cx.ret(r)
}

fn b_assert(cx: &mut Ctx) -> Result<(), Error> {
    if cx.nargs() == 0 {
        return Err(Error::Args);
    }
    if cx.arg(0).truthy() {
        for i in 0..cx.nargs() {
            let v = cx.arg(i);
            cx.ret(v)?;
        }
        return Ok(());
    }
    let msg = if cx.nargs() > 1 { cx.arg(1) } else { cx.str_from(b"assertion failed!")? };
    cx.set_error(msg);
    Err(Error::User)
}

fn b_error(cx: &mut Ctx) -> Result<(), Error> {
    let v = cx.arg(0);
    cx.set_error(v);
    Err(Error::User)
}

// functions for the tests of the Ctx api (feature std only: they are not in the chip build)

#[cfg(feature = "std")]
fn t_len(cx: &mut Ctx) -> Result<(), Error> {
    let s = cx.arg_str(0)?;
    let n = cx.str_len(s);
    cx.ret(Value::Int(n as i32))
}

#[cfg(feature = "std")]
fn t_apply(cx: &mut Ctx) -> Result<(), Error> {
    let (f, x) = (cx.arg(0), cx.arg(1));
    let r = cx.call(f, &[x])?;
    cx.ret(r)
}

#[cfg(feature = "std")]
fn t_rep(cx: &mut Ctx) -> Result<(), Error> {
    let s = cx.arg_str(0)?;
    let n = cx.arg_int(1)?.max(0) as usize;
    let len = cx.str_len(s);
    cx.charge((len * n / 16) as u32)?;
    let out = cx.str_new(len * n)?;
    cx.ret(out)?;
    for i in 0..n {
        cx.str_copy(out, i * len, s, 0, len);
    }
    Ok(())
}

#[cfg(feature = "std")]
fn t_swap(cx: &mut Ctx) -> Result<(), Error> {
    let (a, b) = (cx.arg(0), cx.arg(1));
    cx.ret(b)?;
    cx.ret(a)
}

#[cfg(feature = "std")]
fn t_table(cx: &mut Ctx) -> Result<(), Error> {
    let n = cx.arg_int(0)?;
    let t = cx.table_new(n.max(0) as usize, 0)?;
    cx.ret(t)?;
    for i in 1..=n {
        cx.table_set(t, Value::Int(i), Value::Int(i * i))?;
    }
    Ok(())
}

#[cfg(feature = "std")]
fn t_sum(cx: &mut Ctx) -> Result<(), Error> {
    let t = cx.arg_table(0)?;
    let n = cx.table_len(t)?;
    let mut sum = 0;
    for i in 1..=n {
        if let Value::Int(v) = cx.table_get(t, Value::Int(i))? {
            sum += v;
        }
    }
    cx.ret(Value::Int(sum))
}

#[cfg(feature = "std")]
fn t_charge(cx: &mut Ctx) -> Result<(), Error> {
    let n = cx.arg_int(0)?;
    cx.charge(n as u32)
}

#[cfg(feature = "std")]
fn t_int(cx: &mut Ctx) -> Result<(), Error> {
    let v = cx.arg_int(0)?;
    cx.ret(Value::Int(v))
}

#[cfg(feature = "std")]
fn t_str(cx: &mut Ctx) -> Result<(), Error> {
    let v = cx.arg_str(0)?;
    cx.ret(v)
}

#[cfg(feature = "std")]
fn t_nargs(cx: &mut Ctx) -> Result<(), Error> {
    cx.ret(Value::Int(cx.nargs() as i32))
}

#[cfg(feature = "std")]
fn t_many(cx: &mut Ctx) -> Result<(), Error> {
    for i in 1..=cx.arg_int(0)? {
        cx.ret(Value::Int(i))?;
    }
    Ok(())
}

fn b_require(cx: &mut Ctx) -> Result<(), Error> {
    let mut name = [0u8; 64];
    let n = match cx.bytes(cx.arg(0)) {
        Some(b) if !b.is_empty() && b.len() < name.len() => {
            name[..b.len()].copy_from_slice(b);
            b.len()
        }
        _ => return Err(Error::Args),
    };
    let v = cx.require(&name[..n])?;
    cx.ret(v)
}
