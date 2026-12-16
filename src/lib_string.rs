// the string library (docs/design.md, 7). strings are bytes; no patterns. numbers are accepted
// where a string is wanted (as in lua). work is charged: about 16 bytes per step.

use crate::builtins::text_of;
use crate::ctx::Ctx;
use crate::error::Error;
use crate::num::{self, Spec, F_ALT, F_MINUS, F_PLUS, F_SPACE, F_ZERO};
use crate::value::Value;

type R = Result<(), Error>;

/// byte i of a string value (0 when outside)
fn byte_at(cx: &Ctx, s: Value, i: usize) -> u8 {
    cx.bytes(s).and_then(|b| b.get(i)).copied().unwrap_or(0)
}

/// the first position of a range, 1 based: negative counts from the end, clamped to 1
fn start_pos(pos: i32, l: usize) -> usize {
    if pos > 0 {
        pos as usize
    } else if pos == 0 || pos < -(l as i32) {
        1
    } else {
        (l as i32 + pos + 1) as usize
    }
}

/// the last position of a range: negative counts from the end, clamped to 0..=l
fn end_pos(pos: i32, l: usize) -> usize {
    if pos > l as i32 {
        l
    } else if pos >= 0 {
        pos as usize
    } else if pos < -(l as i32) {
        0
    } else {
        (l as i32 + pos + 1) as usize
    }
}

fn charge_bytes(cx: &mut Ctx, n: usize) -> R {
    cx.charge((n / 16) as u32 + 1)
}

pub fn len(cx: &mut Ctx) -> R {
    let s = cx.arg_str(0)?;
    let n = cx.str_len(s);
    cx.ret(Value::Int(n as i32))
}

pub fn sub(cx: &mut Ctx) -> R {
    let s = cx.arg_str(0)?;
    let l = cx.str_len(s);
    let i = start_pos(cx.arg_int(1)?, l);
    let j = end_pos(cx.opt_int(2, -1)?, l);
    if i > j {
        let e = cx.str_from(b"")?;
        return cx.ret(e);
    }
    charge_bytes(cx, j - i)?;
    let out = cx.str_new(j - i + 1)?;
    cx.str_copy(out, 0, s, i - 1, j - i + 1);
    cx.ret(out)
}

pub fn byte(cx: &mut Ctx) -> R {
    let s = cx.arg_str(0)?;
    let l = cx.str_len(s);
    let pi = cx.opt_int(1, 1)?;
    let i = start_pos(pi, l);
    let j = end_pos(cx.opt_int(2, pi)?, l);
    if i > j {
        return Ok(());
    }
    let n = j - i + 1;
    if n > cx.room() {
        return Err(Error::Stack);
    }
    charge_bytes(cx, n)?;
    for k in i..=j {
        let b = byte_at(cx, s, k - 1);
        cx.ret(Value::Int(b as i32))?;
    }
    Ok(())
}

pub fn char_(cx: &mut Ctx) -> R {
    let n = cx.nargs();
    let out = cx.str_new(n)?;
    for i in 0..n {
        let c = cx.arg_int(i)?;
        if !(0..=255).contains(&c) {
            return Err(Error::Args);
        }
        cx.str_write(out, i, &[c as u8]);
    }
    cx.ret(out)
}

pub fn rep(cx: &mut Ctx) -> R {
    let s = cx.arg_str(0)?;
    let n = cx.arg_int(1)?;
    let sep = if cx.arg(2).is_nil() { None } else { Some(cx.arg_str(2)?) };
    if n <= 0 {
        let e = cx.str_from(b"")?;
        return cx.ret(e);
    }
    let (l, sl) = (cx.str_len(s), sep.map_or(0, |x| cx.str_len(x)));
    let n = n as usize;
    let total = l.checked_mul(n).and_then(|a| sl.checked_mul(n - 1).and_then(|b| a.checked_add(b)));
    let total = total.filter(|&t| t <= cx.str_max()).ok_or(Error::StrTooLong)?;
    if total == 0 {
        let e = cx.str_from(b"")?;
        return cx.ret(e);
    }
    charge_bytes(cx, total)?;
    let out = cx.str_new(total)?;
    let mut off = 0;
    for k in 0..n {
        cx.str_copy(out, off, s, 0, l);
        off += l;
        if let (Some(p), true) = (sep, k + 1 < n) {
            cx.str_copy(out, off, p, 0, sl);
            off += sl;
        }
    }
    cx.ret(out)
}

/// copy a string through a byte function, 32 bytes at a time
fn map(cx: &mut Ctx, f: fn(u8) -> u8) -> R {
    let s = cx.arg_str(0)?;
    let l = cx.str_len(s);
    charge_bytes(cx, l)?;
    let out = cx.str_new(l)?;
    let mut off = 0;
    while off < l {
        let mut buf = [0u8; 32];
        let n = (l - off).min(32);
        if let Some(src) = cx.bytes(s).and_then(|b| b.get(off..off + n)) {
            buf[..n].copy_from_slice(src);
        }
        for c in &mut buf[..n] {
            *c = f(*c);
        }
        cx.str_write(out, off, &buf[..n]);
        off += n;
    }
    cx.ret(out)
}

pub fn lower(cx: &mut Ctx) -> R {
    map(cx, |c| c.to_ascii_lowercase())
}

pub fn upper(cx: &mut Ctx) -> R {
    map(cx, |c| c.to_ascii_uppercase())
}

/// string.find(s, p [, init], true): plain search only
pub fn find(cx: &mut Ctx) -> R {
    let s = cx.arg_str(0)?;
    let p = cx.arg_str(1)?;
    let ls = cx.str_len(s);
    let init = start_pos(cx.opt_int(2, 1)?, ls) - 1;
    if !cx.arg(3).truthy() {
        return Err(Error::Args);
    }
    charge_bytes(cx, ls)?;
    if init > ls {
        return cx.ret(Value::Nil);
    }
    let found = match (cx.bytes(s), cx.bytes(p)) {
        (Some(h), Some(n)) => search(&h[init..], n).map(|k| (init + k, n.len())),
        _ => None,
    };
    match found {
        Some((at, lp)) => {
            cx.ret(Value::Int(at as i32 + 1))?;
            cx.ret(Value::Int((at + lp) as i32))
        }
        None => cx.ret(Value::Nil),
    }
}

fn search(h: &[u8], n: &[u8]) -> Option<usize> {
    if n.is_empty() {
        return Some(0);
    }
    let last = h.len().checked_sub(n.len())?;
    (0..=last).find(|&k| &h[k..k + n.len()] == n)
}

// string.format

/// where the output goes: nowhere in the first pass (only the length counts)
struct Emit {
    out: Option<Value>,
    off: usize,
}

impl Emit {
    fn bytes(&mut self, cx: &mut Ctx, b: &[u8]) {
        if let Some(o) = self.out {
            cx.str_write(o, self.off, b);
        }
        self.off += b.len();
    }

    fn copy(&mut self, cx: &mut Ctx, src: Value, from: usize, n: usize) {
        if let Some(o) = self.out {
            cx.str_copy(o, self.off, src, from, n);
        }
        self.off += n;
    }

    fn pad(&mut self, cx: &mut Ctx, n: usize) {
        for _ in 0..n {
            self.bytes(cx, b" ");
        }
    }
}

/// the flags that lua allows for a conversion, and whether it takes a precision
fn allowed(conv: u8) -> Option<(&'static [u8], bool)> {
    Some(match conv {
        b'c' => (b"-", false),
        b'd' | b'i' => (b"-+0 ", true),
        b'u' => (b"-0", true),
        b'o' | b'x' | b'X' => (b"-#0", true),
        b'f' | b'e' | b'E' | b'g' | b'G' => (b"-+#0 ", true),
        b's' => (b"-", true),
        _ => return None,
    })
}

fn flag_bit(c: u8) -> u8 {
    match c {
        b'-' => F_MINUS,
        b'+' => F_PLUS,
        b' ' => F_SPACE,
        b'#' => F_ALT,
        _ => F_ZERO,
    }
}

/// up to two digits at p: (value, next position)
fn two_digits(cx: &Ctx, f: Value, mut p: usize, end: usize) -> (u8, usize) {
    let mut v = 0u8;
    for _ in 0..2 {
        let c = byte_at(cx, f, p);
        if p < end && c.is_ascii_digit() {
            v = v * 10 + (c - b'0');
            p += 1;
        }
    }
    (v, p)
}

/// parse the spec between % and the conversion letter at `end`, as lua's checkformat does
fn parse_spec(cx: &Ctx, f: Value, start: usize, end: usize) -> Result<Spec, Error> {
    let conv = byte_at(cx, f, end);
    let (flagset, has_prec) = allowed(conv).ok_or(Error::Args)?;
    let mut s = Spec { flags: 0, width: 0, prec: None, conv };
    let mut p = start;
    while p < end && flagset.contains(&byte_at(cx, f, p)) {
        s.flags |= flag_bit(byte_at(cx, f, p));
        p += 1;
    }
    if byte_at(cx, f, p) != b'0' || p >= end {
        (s.width, p) = two_digits(cx, f, p, end);
        if has_prec && p < end && byte_at(cx, f, p) == b'.' {
            let (v, q) = two_digits(cx, f, p + 1, end);
            s.prec = Some(v);
            p = q;
        }
    }
    if p == end {
        Ok(s)
    } else {
        Err(Error::Args)
    }
}

/// %s: the text of the argument, cut to the precision and padded to the width
fn conv_s(cx: &mut Ctx, em: &mut Emit, spec: &Spec, has_spec: bool, v: Value) -> R {
    let mut buf = [0u8; num::NUM_BUF];
    let (src, n) = if v.is_str() {
        (Some(v), cx.str_len(v))
    } else {
        (None, text_of(v, &mut buf))
    };
    if has_spec && src.is_some_and(|s| cx.bytes(s).is_some_and(|b| b.contains(&0))) {
        return Err(Error::Args);
    }
    let take = spec.prec.map_or(n, |p| n.min(p as usize));
    let pad = (spec.width as usize).saturating_sub(take);
    if spec.flags & F_MINUS == 0 {
        em.pad(cx, pad);
    }
    match src {
        Some(s) => em.copy(cx, s, 0, take),
        None => em.bytes(cx, &buf[..take]),
    }
    if spec.flags & F_MINUS != 0 {
        em.pad(cx, pad);
    }
    Ok(())
}

fn conv_one(cx: &mut Ctx, em: &mut Emit, spec: &Spec, has_spec: bool, arg: usize) -> R {
    let mut buf = [0u8; num::FMT_BUF];
    let n = match spec.conv {
        b's' => {
            if arg >= cx.nargs() {
                return Err(Error::Args);
            }
            let v = cx.arg(arg);
            return conv_s(cx, em, spec, has_spec, v);
        }
        b'c' | b'd' | b'i' | b'u' | b'o' | b'x' | b'X' => {
            let v = cx.arg_int(arg)?;
            num::fmt_spec_int(v, spec, &mut buf)
        }
        _ => {
            let v = cx.arg_float(arg)?;
            num::fmt_spec_float(v, spec, &mut buf)
        }
    };
    em.bytes(cx, &buf[..n]);
    Ok(())
}

/// one pass over the format string
fn format_pass(cx: &mut Ctx, f: Value, em: &mut Emit) -> R {
    let flen = cx.str_len(f);
    let (mut i, mut arg) = (0, 1);
    while i < flen {
        if byte_at(cx, f, i) != b'%' {
            let mut j = i;
            while j < flen && byte_at(cx, f, j) != b'%' {
                j += 1;
            }
            em.copy(cx, f, i, j - i);
            i = j;
            continue;
        }
        i += 1;
        if byte_at(cx, f, i) == b'%' && i < flen {
            em.bytes(cx, b"%");
            i += 1;
            continue;
        }
        let start = i;
        while i < flen && b"-+ #0123456789.".contains(&byte_at(cx, f, i)) {
            i += 1;
        }
        if i >= flen {
            return Err(Error::Args);
        }
        let spec = parse_spec(cx, f, start, i)?;
        conv_one(cx, em, &spec, i > start, arg)?;
        arg += 1;
        i += 1;
    }
    Ok(())
}

pub fn format(cx: &mut Ctx) -> R {
    let f = cx.arg_str(0)?;
    let mut em = Emit { out: None, off: 0 };
    format_pass(cx, f, &mut em)?;
    charge_bytes(cx, em.off)?;
    let out = cx.str_new(em.off)?;
    cx.ret(out)?;
    let mut em = Emit { out: Some(out), off: 0 };
    format_pass(cx, f, &mut em)
}
