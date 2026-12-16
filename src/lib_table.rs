// the table library (docs/design.md, 7). work is charged: about 4 elements per step.

use crate::ctx::Ctx;
use crate::error::Error;
use crate::value::Value;

type R = Result<(), Error>;

fn table_arg(cx: &Ctx, i: usize) -> Result<Value, Error> {
    cx.arg_table(i)
}

fn get(cx: &mut Ctx, t: Value, i: i32) -> Result<Value, Error> {
    cx.table_get(t, Value::Int(i))
}

fn set(cx: &mut Ctx, t: Value, i: i32, v: Value) -> Result<(), Error> {
    cx.table_set(t, Value::Int(i), v)
}

fn charge_elems(cx: &mut Ctx, n: usize) -> R {
    cx.charge((n / 4) as u32 + 1)
}

/// table.insert(t, v) and table.insert(t, pos, v)
pub fn insert(cx: &mut Ctx) -> R {
    let t = table_arg(cx, 0)?;
    let e = cx.table_len(t)?.checked_add(1).ok_or(Error::Args)?;
    match cx.nargs() {
        2 => {
            let v = cx.arg(1);
            set(cx, t, e, v)
        }
        3 => {
            let pos = cx.arg_int(1)?;
            if pos < 1 || pos > e {
                return Err(Error::Args);
            }
            charge_elems(cx, (e - pos) as usize)?;
            let mut i = e;
            while i > pos {
                let v = get(cx, t, i - 1)?;
                set(cx, t, i, v)?;
                i -= 1;
            }
            let v = cx.arg(2);
            set(cx, t, pos, v)
        }
        _ => Err(Error::Args),
    }
}

/// table.remove(t [, pos])
pub fn remove(cx: &mut Ctx) -> R {
    let t = table_arg(cx, 0)?;
    let size = cx.table_len(t)?;
    let mut pos = cx.opt_int(1, size)?;
    if pos != size && (pos < 1 || pos > size.saturating_add(1)) {
        return Err(Error::Args);
    }
    charge_elems(cx, (size.saturating_sub(pos)).max(0) as usize)?;
    let v = get(cx, t, pos)?;
    cx.ret(v)?;
    while pos < size {
        let n = get(cx, t, pos + 1)?;
        set(cx, t, pos, n)?;
        pos += 1;
    }
    set(cx, t, pos, Value::Nil)
}

/// table.concat(t [, sep [, i [, j]]]): strings and numbers only
pub fn concat(cx: &mut Ctx) -> R {
    let t = table_arg(cx, 0)?;
    let sep = if cx.arg(1).is_nil() { None } else { Some(cx.arg_str(1)?) };
    let i = cx.opt_int(2, 1)?;
    let j = if cx.arg(3).is_nil() { cx.table_len(t)? } else { cx.arg_int(3)? };
    let seplen = sep.map_or(0, |s| cx.str_len(s));
    let count = if j >= i { (j as i64 - i as i64 + 1) as usize } else { 0 };
    charge_elems(cx, count)?;
    let mut total = 0usize;
    for k in 0..count {
        let v = get(cx, t, i + k as i32)?;
        total = total.saturating_add(cx.piece_len(v)?);
        if k > 0 {
            total = total.saturating_add(seplen);
        }
    }
    cx.charge((total / 16) as u32)?;
    let out = cx.str_new(total)?;
    cx.ret(out)?;
    let mut off = 0;
    for k in 0..count {
        if k > 0 {
            if let Some(s) = sep {
                cx.str_copy(out, off, s, 0, seplen);
                off += seplen;
            }
        }
        let v = get(cx, t, i + k as i32)?;
        off += cx.put_piece(out, off, v);
    }
    Ok(())
}

/// table.unpack(t [, i [, j]])
pub fn unpack(cx: &mut Ctx) -> R {
    let t = table_arg(cx, 0)?;
    let i = cx.opt_int(1, 1)?;
    let j = if cx.arg(2).is_nil() { cx.table_len(t)? } else { cx.arg_int(2)? };
    if i > j {
        return Ok(());
    }
    let n = (j as i64 - i as i64 + 1) as usize;
    if n > cx.room() {
        return Err(Error::Stack);
    }
    charge_elems(cx, n)?;
    for k in 0..n {
        let v = get(cx, t, i + k as i32)?;
        cx.ret(v)?;
    }
    Ok(())
}

/// a < b with the comparator (argument 1) or the rules of the machine
fn less(cx: &mut Ctx, comp: Value, a: Value, b: Value) -> Result<bool, Error> {
    cx.charge(1)?;
    if comp.is_nil() {
        return cx.lt(a, b);
    }
    Ok(cx.call(comp, &[a, b])?.truthy())
}

fn at(cx: &mut Ctx, t: Value, i: usize) -> Result<Value, Error> {
    get(cx, t, i as i32 + 1)
}

fn swap(cx: &mut Ctx, t: Value, i: usize, j: usize) -> R {
    let (a, b) = (at(cx, t, i)?, at(cx, t, j)?);
    set(cx, t, i as i32 + 1, b)?;
    set(cx, t, j as i32 + 1, a)
}

fn sift(cx: &mut Ctx, t: Value, comp: Value, mut root: usize, end: usize) -> R {
    loop {
        let mut child = 2 * root + 1;
        if child >= end {
            return Ok(());
        }
        if child + 1 < end {
            let (a, b) = (at(cx, t, child)?, at(cx, t, child + 1)?);
            if less(cx, comp, a, b)? {
                child += 1;
            }
        }
        let (a, b) = (at(cx, t, root)?, at(cx, t, child)?);
        if !less(cx, comp, a, b)? {
            return Ok(());
        }
        swap(cx, t, root, child)?;
        root = child;
    }
}

/// table.sort(t [, comp]): heapsort, no recursion
pub fn sort(cx: &mut Ctx) -> R {
    let t = table_arg(cx, 0)?;
    let comp = cx.arg(1);
    if !matches!(comp, Value::Nil | Value::Func(_) | Value::Builtin(_)) {
        return Err(Error::Args);
    }
    let n = cx.table_len(t)?.max(0) as usize;
    let mut start = n / 2;
    while start > 0 {
        start -= 1;
        sift(cx, t, comp, start, n)?;
    }
    let mut end = n;
    while end > 1 {
        end -= 1;
        swap(cx, t, 0, end)?;
        sift(cx, t, comp, 0, end)?;
    }
    Ok(())
}
