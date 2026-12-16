// tables on the heap (docs/design.md, 4): an array part (keys 1..=acap) and a hash part (open
// addressing, linear probing, power of two capacity). the layout is in heap.rs.

use crate::error::Error;
use crate::heap::{fnv1a, Dims, Heap, K_TABLE};
use crate::image::KStrs;
use crate::num;
use crate::value::Value;

const MAX_ARRAY: usize = 0xffff;
const MAX_HASH: usize = 0x8000;

enum Probe {
    Found(usize),
    Empty(usize),
    Full,
}

/// the key a table really uses: a float with an integer value becomes an integer
fn norm(k: Value) -> Value {
    match k {
        Value::Float(f) => match num::float_to_int(f) {
            Some(i) => Value::Int(i),
            None => k,
        },
        _ => k,
    }
}

fn hash_key(h: &mut Heap, img: &dyn KStrs, k: Value) -> u32 {
    match k {
        Value::KStr(i) => img.string(i).map_or(0, fnv1a),
        Value::HStr(s) => h.str_hash(s),
        Value::Int(i) => (i as u32).wrapping_mul(0x9e37_79b1),
        Value::Float(f) => f.to_bits().wrapping_mul(0x9e37_79b1),
        Value::Bool(b) => b as u32 + 1,
        Value::Table(i) | Value::Func(i) | Value::Builtin(i) | Value::Live(i) => (i as u32).wrapping_mul(0x9e37_79b1),
        Value::Nil => 0,
    }
}

fn key_eq(h: &Heap, img: &dyn KStrs, a: Value, b: Value) -> bool {
    if a.is_str() && b.is_str() {
        return h.bytes_of(img, a) == h.bytes_of(img, b);
    }
    a == b
}

fn probe(h: &mut Heap, img: &dyn KStrs, d: Dims, k: Value) -> Probe {
    if d.hcap == 0 {
        return Probe::Full;
    }
    let mask = d.hcap - 1;
    let mut i = hash_key(h, img, k) as usize & mask;
    for _ in 0..d.hcap {
        let sk = h.get_val(d.hbase + 16 * i);
        if sk.is_nil() {
            return Probe::Empty(i);
        }
        if key_eq(h, img, sk, k) {
            return Probe::Found(i);
        }
        i = (i + 1) & mask;
    }
    Probe::Full
}

/// a new table with room for narr array and nhash hash entries
pub fn new(h: &mut Heap, roots: &[Value], narr: usize, nhash: usize) -> Result<u16, Error> {
    let mut hcap = 0;
    if nhash > 0 {
        hcap = 4;
        while nhash * 4 > hcap * 3 && hcap < MAX_HASH {
            hcap *= 2;
        }
    }
    h.new_table(narr.min(MAX_ARRAY), hcap, roots)
}

/// t[k]; nil for a missing key, nil and nan
pub fn get(h: &mut Heap, img: &dyn KStrs, t: u16, k: Value) -> Result<Value, Error> {
    let o = h.obj(t, K_TABLE)?;
    let d = h.dims(o);
    let k = norm(k);
    if let Value::Int(i) = k {
        if i >= 1 && i as usize <= d.acap {
            return Ok(h.get_val(d.abase + 8 * (i as usize - 1)));
        }
    }
    if k.is_nil() || matches!(k, Value::Float(f) if f.is_nan()) {
        return Ok(Value::Nil);
    }
    match probe(h, img, d, k) {
        Probe::Found(i) => Ok(h.get_val(d.hbase + 16 * i + 8)),
        _ => Ok(Value::Nil),
    }
}

/// t[k] = v. the values must be alive (in registers or in tables that are).
pub fn set(
    h: &mut Heap,
    img: &dyn KStrs,
    roots: &[Value],
    t: u16,
    k: Value,
    v: Value,
) -> Result<(), Error> {
    let k = norm(k);
    match k {
        Value::Nil => return Err(Error::TableIndexNil),
        Value::Float(f) if f.is_nan() => return Err(Error::TableIndexNan),
        _ => {}
    }
    let o = h.obj(t, K_TABLE)?;
    let d = h.dims(o);
    if let Value::Int(i) = k {
        let i = i as i64;
        if i >= 1 && i <= d.acap as i64 {
            h.set_val(d.abase + 8 * (i as usize - 1), v);
            return Ok(());
        }
        if i == d.acap as i64 + 1 && !v.is_nil() && d.acap < MAX_ARRAY {
            return grow_array(h, img, roots, t, v);
        }
    }
    set_hash(h, img, roots, t, k, v)
}

fn set_hash(
    h: &mut Heap,
    img: &dyn KStrs,
    roots: &[Value],
    t: u16,
    k: Value,
    v: Value,
) -> Result<(), Error> {
    let o = h.obj(t, K_TABLE)?;
    let d = h.dims(o);
    if let Probe::Found(i) = probe(h, img, d, k) {
        h.set_val(d.hbase + 16 * i + 8, v);
        return Ok(());
    }
    if v.is_nil() {
        return Ok(());
    }
    if d.hcap == 0 || (d.hcount + 1) * 4 > d.hcap * 3 {
        rehash(h, img, roots, t)?;
    }
    let o = h.obj(t, K_TABLE)?;
    let d = h.dims(o);
    if let Probe::Empty(i) = probe(h, img, d, k) {
        h.set_val(d.hbase + 16 * i, k);
        h.set_val(d.hbase + 16 * i + 8, v);
        h.set_hcount(o, d.hcount + 1);
        return Ok(());
    }
    Err(Error::HeapFull)
}

/// a bigger hash part; entries whose value is nil are dropped
fn rehash(h: &mut Heap, img: &dyn KStrs, roots: &[Value], t: u16) -> Result<(), Error> {
    let o = h.obj(t, K_TABLE)?;
    let d = h.dims(o);
    let mut live = 0;
    for i in 0..d.hcap {
        if !h.get_val(d.hbase + 16 * i + 8).is_nil() {
            live += 1;
        }
    }
    let mut hcap = 4;
    while (live + 1) * 4 > hcap * 3 {
        hcap *= 2;
    }
    if hcap > MAX_HASH {
        return Err(Error::HeapFull);
    }
    let old = h.resize(t, K_TABLE, Heap::table_body(d.acap, hcap), roots)?;
    let n = h.obj(t, K_TABLE)?;
    h.set_dims(n, d.acap, hcap, live);
    let nd = h.dims(n);
    h.copy_within(old + 16, nd.abase, 8 * d.acap);
    let ohbase = old + 16 + 8 * d.acap;
    for i in 0..d.hcap {
        let v = h.get_val(ohbase + 16 * i + 8);
        if !v.is_nil() {
            let k = h.get_val(ohbase + 16 * i);
            if let Probe::Empty(j) = probe(h, img, nd, k) {
                h.set_val(nd.hbase + 16 * j, k);
                h.set_val(nd.hbase + 16 * j + 8, v);
            }
        }
    }
    Ok(())
}

/// the array part doubles (at least 4); keys that now fit move out of the hash part; then the
/// key acap + 1 gets v
fn grow_array(h: &mut Heap, img: &dyn KStrs, roots: &[Value], t: u16, v: Value) -> Result<(), Error> {
    let o = h.obj(t, K_TABLE)?;
    let d = h.dims(o);
    let ncap = (d.acap * 2).clamp(4, MAX_ARRAY);
    let old = h.resize(t, K_TABLE, Heap::table_body(ncap, d.hcap), roots)?;
    let n = h.obj(t, K_TABLE)?;
    h.set_dims(n, ncap, d.hcap, d.hcount);
    let nd = h.dims(n);
    h.copy_within(old + 16, nd.abase, 8 * d.acap);
    h.copy_within(old + 16 + 8 * d.acap, nd.hbase, 16 * d.hcap);
    if d.hcount > 0 {
        for key in d.acap + 2..=ncap {
            if let Probe::Found(i) = probe(h, img, nd, Value::Int(key as i32)) {
                let hv = h.get_val(nd.hbase + 16 * i + 8);
                h.set_val(nd.abase + 8 * (key - 1), hv);
                h.set_val(nd.hbase + 16 * i + 8, Value::Nil);
            }
        }
        if let Probe::Found(i) = probe(h, img, nd, Value::Int(d.acap as i32 + 1)) {
            h.set_val(nd.hbase + 16 * i + 8, Value::Nil);
        }
    }
    h.set_val(nd.abase + 8 * d.acap, v);
    Ok(())
}

/// #t: a border of the table
pub fn len(h: &mut Heap, img: &dyn KStrs, t: u16) -> Result<i32, Error> {
    let o = h.obj(t, K_TABLE)?;
    let d = h.dims(o);
    let cell = |h: &Heap, i: usize| h.get_val(d.abase + 8 * (i - 1));
    if d.acap > 0 && cell(h, d.acap).is_nil() {
        let (mut lo, mut hi) = (0, d.acap);
        while hi - lo > 1 {
            let m = (lo + hi) / 2;
            if cell(h, m).is_nil() {
                hi = m;
            } else {
                lo = m;
            }
        }
        return Ok(lo as i32);
    }
    let mut n = d.acap;
    if d.hcount > 0 {
        while n < 0x7fff_ffff && !get(h, img, t, Value::Int(n as i32 + 1))?.is_nil() {
            n += 1;
        }
    }
    Ok(n as i32)
}

/// the next entry with a value at or after position pos (array part, then hash slots); returns
/// the position to continue from, the key and the value
pub fn next(h: &Heap, t: u16, pos: usize) -> Result<Option<(usize, Value, Value)>, Error> {
    let o = h.obj(t, K_TABLE)?;
    let d = h.dims(o);
    let mut p = pos;
    while p < d.acap {
        let v = h.get_val(d.abase + 8 * p);
        if !v.is_nil() {
            return Ok(Some((p + 1, Value::Int(p as i32 + 1), v)));
        }
        p += 1;
    }
    while p < d.acap + d.hcap {
        let s = p - d.acap;
        let v = h.get_val(d.hbase + 16 * s + 8);
        if !v.is_nil() {
            return Ok(Some((p + 1, h.get_val(d.hbase + 16 * s), v)));
        }
        p += 1;
    }
    Ok(None)
}
