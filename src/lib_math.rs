// the math library (docs/design.md, 7). math.pi, huge, maxinteger, mininteger are constants of
// the compiler.

use crate::ctx::Ctx;
use crate::error::Error;
use crate::num::{self, Num};
use crate::value::Value;

type R = Result<(), Error>;

/// an integer when the float has an exact integer value in range, else the float
fn int_or_float(f: f32) -> Value {
    match num::float_to_int(f) {
        Some(i) => Value::Int(i),
        None => Value::Float(f),
    }
}

pub fn floor(cx: &mut Ctx) -> R {
    let v = match cx.arg_num(0)? {
        Num::Int(i) => Value::Int(i),
        Num::Float(f) => int_or_float(num::floor(f)),
    };
    cx.ret(v)
}

pub fn ceil(cx: &mut Ctx) -> R {
    let v = match cx.arg_num(0)? {
        Num::Int(i) => Value::Int(i),
        Num::Float(f) => int_or_float(num::ceil(f)),
    };
    cx.ret(v)
}

pub fn abs(cx: &mut Ctx) -> R {
    // a string is a float here, as in lua (only real integers stay integers)
    let v = match cx.arg(0) {
        Value::Int(i) => Value::Int(i.wrapping_abs()),
        _ => Value::Float(f32::from_bits(cx.arg_float(0)?.to_bits() & 0x7fff_ffff)),
    };
    cx.ret(v)
}

/// min (want_less) or max: the argument itself, so its type stays. numbers are compared with
/// the rules of the machine (a number and a string do not compare, as in lua)
fn pick(cx: &mut Ctx, want_less: bool) -> R {
    cx.arg_num(0)?;
    let mut best = 0;
    for i in 1..cx.nargs() {
        cx.arg_num(i)?;
        let (a, b) = (cx.arg(i), cx.arg(best));
        let better = if want_less { cx.lt(a, b)? } else { cx.lt(b, a)? };
        if better {
            best = i;
        }
    }
    let v = cx.arg(best);
    cx.ret(v)
}

pub fn min(cx: &mut Ctx) -> R {
    pick(cx, true)
}

pub fn max(cx: &mut Ctx) -> R {
    pick(cx, false)
}

fn float1(cx: &mut Ctx, f: fn(f32) -> f32) -> R {
    let x = cx.arg_float(0)?;
    cx.ret(Value::Float(f(x)))
}

pub fn sqrt(cx: &mut Ctx) -> R {
    float1(cx, num::sqrt)
}

pub fn sin(cx: &mut Ctx) -> R {
    float1(cx, num::sin)
}

pub fn cos(cx: &mut Ctx) -> R {
    float1(cx, num::cos)
}

pub fn tan(cx: &mut Ctx) -> R {
    float1(cx, num::tan)
}

pub fn exp(cx: &mut Ctx) -> R {
    float1(cx, num::exp)
}

/// log(x) or log(x, base); bases 2 and 10 give exact results for exact powers
pub fn log(cx: &mut Ctx) -> R {
    let x = cx.arg_float(0)?;
    if cx.arg(1).is_nil() {
        return cx.ret(Value::Float(num::ln(x)));
    }
    let b = cx.arg_float(1)?;
    let mut r = num::ln(x) / num::ln(b);
    if b == 2.0 || b == 10.0 {
        let k = num::floor(r + 0.5);
        if num::pow(b, k) == x {
            r = k;
        }
    }
    cx.ret(Value::Float(r))
}

pub fn fmod(cx: &mut Ctx) -> R {
    let v = match (cx.arg(0), cx.arg(1)) {
        (Value::Int(a), Value::Int(b)) => match b {
            0 => return Err(Error::Args),
            -1 => Value::Int(0),
            _ => Value::Int(a % b),
        },
        _ => Value::Float(num::fmod(cx.arg_float(0)?, cx.arg_float(1)?)),
    };
    cx.ret(v)
}

pub fn tointeger(cx: &mut Ctx) -> R {
    if cx.nargs() == 0 {
        return Err(Error::Args);
    }
    let v = match cx.arg_num(0) {
        Ok(Num::Int(i)) => Value::Int(i),
        Ok(Num::Float(f)) => num::float_to_int(f).map_or(Value::Nil, Value::Int),
        Err(_) => Value::Nil,
    };
    cx.ret(v)
}

/// math.type: "integer", "float", or nil for anything that is not a number
pub fn type_(cx: &mut Ctx) -> R {
    if cx.nargs() == 0 {
        return Err(Error::Args);
    }
    let name: &[u8] = match cx.arg(0) {
        Value::Int(_) => b"integer",
        Value::Float(_) => b"float",
        _ => return cx.ret(Value::Nil),
    };
    let s = cx.str_from(name)?;
    cx.ret(s)
}
