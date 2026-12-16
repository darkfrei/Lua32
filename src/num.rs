// numbers: text <-> number, and the lua rules of arithmetic that need care (docs/design.md, 3).
// no core::fmt: everything is written by hand into byte buffers.
//
// what is exact and what is approximate:
//   exact:  fmt_int, fmt_float, parse (correctly rounded up to 19 significant digits, more digits
//           are cut with a sticky bit), fmt_spec_*, the integer helpers, the exact int/float
//           comparisons, floor, ceil, trunc, fmod, sqrt (correctly rounded), pow with a small
//           positive integer exponent when the result fits 64 bits.
//   approx: sin, cos, tan, exp, ln, pow. they compute in 64 bit fixed point and round once to f32,
//           so the error is far below 1 ulp (measured in tests/num.rs), but not guaranteed to be
//           correctly rounded in every halfway case.
// text of floats: the exact decimal expansion of the binary value is built once (small big
// integer, no tables, no powers of ten), then rounded on its digits. parse needs 10^n for
// n up to 64, made by multiplication.

/// room for any number written by fmt_int or fmt_float
pub const NUM_BUF: usize = 48;
/// room for one string.format conversion (width and precision up to 99)
pub const FMT_BUF: usize = 160;

const SIGN: u32 = 0x8000_0000;
const INF_BITS: u32 = 0x7f80_0000;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Num {
    Int(i32),
    Float(f32),
}

// ---------------------------------------------------------------------------------------------
// small helpers: output writer, digits of an integer

// a writer into a fixed buffer; what does not fit is dropped (it never happens with the sizes
// used here), so nothing can panic
struct W<'a> {
    b: &'a mut [u8],
    n: usize,
}

impl W<'_> {
    fn put(&mut self, c: u8) {
        if let Some(s) = self.b.get_mut(self.n) {
            *s = c;
            self.n += 1;
        }
    }
    fn rep(&mut self, c: u8, k: usize) {
        for _ in 0..k {
            self.put(c);
        }
    }
    fn puts(&mut self, s: &[u8]) {
        for &c in s {
            self.put(c);
        }
    }
}

// digits of u in radix 8, 10 or 16, written at the end of t
fn utoa(mut u: u32, radix: u32, upper: bool, t: &mut [u8; 12]) -> &[u8] {
    let mut p = 12;
    loop {
        let d = (u % radix) as u8;
        u /= radix;
        p -= 1;
        t[p] = match d {
            0..=9 => b'0' + d,
            _ if upper => b'A' + d - 10,
            _ => b'a' + d - 10,
        };
        if u == 0 {
            break;
        }
    }
    &t[p..]
}

/// lua tostring of an integer; returns the number of bytes written
pub fn fmt_int(v: i32, out: &mut [u8; NUM_BUF]) -> usize {
    let mut w = W { b: &mut out[..], n: 0 };
    if v < 0 {
        w.put(b'-');
    }
    let mut t = [0u8; 12];
    w.puts(utoa(v.unsigned_abs(), 10, false, &mut t));
    w.n
}

// ---------------------------------------------------------------------------------------------
// big integers on little endian u32 words (only what is needed)

fn mul_small(a: &mut [u32], k: u32) -> u32 {
    let mut c = 0u64;
    for x in a.iter_mut() {
        let t = *x as u64 * k as u64 + c;
        *x = t as u32;
        c = t >> 32;
    }
    c as u32
}

// a / k in place, returns the remainder; k up to 65536, only 32 bit divisions (no 64 bit one)
fn div_small(a: &mut [u32], k: u32) -> u32 {
    let mut r = 0u32;
    for x in a.iter_mut().rev() {
        let hi = (r << 16) | (*x >> 16);
        let lo = ((hi % k) << 16) | (*x & 0xffff);
        r = lo % k;
        *x = ((hi / k) << 16) | (lo / k);
    }
    r
}

fn is_zero(a: &[u32]) -> bool {
    a.iter().all(|&x| x == 0)
}

fn bitlen(a: &[u32]) -> i32 {
    for i in (0..a.len()).rev() {
        if a[i] != 0 {
            return i as i32 * 32 + 32 - a[i].leading_zeros() as i32;
        }
    }
    0
}

fn shl_big(a: &mut [u32; 8], s: u32) {
    let (ws, bs) = ((s / 32) as usize, s % 32);
    for i in (0..8).rev() {
        let hi = if i >= ws { a[i - ws] } else { 0 };
        let lo = if i > ws { a[i - ws - 1] } else { 0 };
        a[i] = (hi << bs) | lo.checked_shr(32 - bs).unwrap_or(0);
    }
}

fn ge_big(a: &[u32; 8], b: &[u32; 8]) -> bool {
    for i in (0..8).rev() {
        if a[i] != b[i] {
            return a[i] > b[i];
        }
    }
    true
}

fn sub_big(a: &mut [u32; 8], b: &[u32; 8]) {
    let mut borrow = 0u64;
    for i in 0..8 {
        let t = (a[i] as u64).wrapping_sub(b[i] as u64).wrapping_sub(borrow);
        a[i] = t as u32;
        borrow = (t >> 32) & 1;
    }
}

// floor(num / den) as u64 (the quotient must fit) and whether the remainder is not zero
fn div_big(num: &[u32; 8], den: &[u32; 8]) -> (u64, bool) {
    let mut r = [0u32; 8];
    let mut q = 0u64;
    for i in (0..bitlen(num) as usize).rev() {
        shl_big(&mut r, 1);
        r[0] |= (num[i / 32] >> (i % 32)) & 1;
        q <<= 1;
        if ge_big(&r, den) {
            sub_big(&mut r, den);
            q |= 1;
        }
    }
    (q, !is_zero(&r))
}

// the top 64 bits of a, a flag for nonzero bits below them, and their exponent
fn top64(a: &[u32; 8]) -> (u64, bool, i32) {
    let off = (bitlen(a) - 64).max(0) as usize;
    let (w, b) = (off / 32, off % 32);
    let g = |i: usize| a.get(i).copied().unwrap_or(0) as u128;
    let v = g(w) | (g(w + 1) << 32) | (g(w + 2) << 64);
    let low = a.iter().take(w).any(|&x| x != 0) || (b > 0 && (a[w] & ((1u32 << b) - 1)) != 0);
    ((v >> b) as u64, low, off as i32)
}

// ---------------------------------------------------------------------------------------------
// rounding of a binary number to f32, used by parse, sqrt and all the math functions

// (m + a bit more than 0 and less than 1 when sticky) * 2^e as an f32, rounded to nearest even,
// also for denormals and overflow
fn round_pack(m: u64, sticky: bool, e: i32) -> f32 {
    if m == 0 {
        return 0.0;
    }
    let bl = 64 - m.leading_zeros() as i32;
    let u = (e + bl - 24).max(-149); // exponent of the last bit that is kept
    let sh = u - e;
    let mant = if sh <= 0 {
        m << (-sh) as u32
    } else if sh > 64 {
        0
    } else {
        let (q, rem) = if sh == 64 { (0, m) } else { (m >> sh, m & ((1u64 << sh) - 1)) };
        let half = 1u64 << (sh - 1);
        q + (rem > half || (rem == half && (sticky || q & 1 == 1))) as u64
    };
    if u > 104 {
        return f32::INFINITY;
    }
    f32::from_bits((((u + 149) as u32) << 23).wrapping_add(mant as u32).min(INF_BITS))
}

// x = m * 2^e with m below 2^24
fn unpack(b: u32) -> (u32, i32) {
    let ex = ((b >> 23) & 0xff) as i32;
    let fr = b & 0x7f_ffff;
    if ex == 0 {
        (fr, -149)
    } else {
        (fr | 0x80_0000, ex - 150)
    }
}

// the same with m in [2^23, 2^24), for a nonzero x
fn unpack_norm(b: u32) -> (u32, i32) {
    let (m, e) = unpack(b);
    let lz = m.leading_zeros() as i32 - 8;
    (m << lz, e - lz)
}

// ---------------------------------------------------------------------------------------------
// exact decimal digits of an f32

const DN: usize = 128;

// the value is 0.d0 d1 d2 ... * 10^dp, digits are 0..9, d0 is not 0, no trailing zeros; n == 0 is zero
struct Dig {
    d: [u8; DN],
    n: usize,
    dp: i32,
}

impl Dig {
    fn push(&mut self, d: u8) {
        if self.n < DN {
            self.d[self.n] = d;
            self.n += 1;
        }
    }

    // the exact expansion of |v| (bits without the sign, finite) into a new Dig
    fn fill(&mut self, bits: u32) {
        let g = self;
        let (m, e) = unpack(bits);
        // integer part
        let mut big = [0u32; 4];
        if e >= 0 {
            let v = (m as u64) << (e % 32);
            big[(e / 32) as usize] = v as u32;
            if let Some(x) = big.get_mut((e / 32) as usize + 1) {
                *x = (v >> 32) as u32;
            }
        } else {
            big[0] = (m as u64).checked_shr((-e) as u32).unwrap_or(0) as u32;
        }
        let mut t = [0u8; 40];
        let mut p = 40;
        while !is_zero(&big) {
            let mut r = div_small(&mut big, 10_000);
            let last = is_zero(&big);
            let mut c = 0;
            while c < 4 && (!last || r != 0) {
                p -= 1;
                t[p] = (r % 10) as u8;
                r /= 10;
                c += 1;
            }
        }
        for &d in &t[p..] {
            g.push(d);
        }
        g.dp = (40 - p) as i32;
        // fraction: the bits below the point, as a 160 bit fraction, times 10 again and again
        if e < 0 {
            let k = -e;
            let fr = if k >= 32 { m } else { m & ((1u32 << k) - 1) };
            let sh = (160 - k) as u32;
            let (w, b) = ((sh / 32) as usize, sh % 32);
            let v = (fr as u64) << b;
            let mut f = [0u32; 5];
            f[w] = v as u32;
            if let Some(x) = f.get_mut(w + 1) {
                *x = (v >> 32) as u32;
            }
            while !is_zero(&f) {
                let d = mul_small(&mut f, 10) as u8;
                if g.n == 0 && d == 0 {
                    g.dp -= 1;
                } else {
                    g.push(d);
                }
            }
        }
        g.trim();
    }

    fn trim(&mut self) {
        while self.n > 0 && self.d[self.n - 1] == 0 {
            self.n -= 1;
        }
        if self.n == 0 {
            self.dp = 0;
        }
    }

    // round (half to even, exact) so that k digits are kept
    fn round_to(&mut self, k: i32) {
        if k >= self.n as i32 {
            return;
        }
        if k < 0 {
            self.n = 0;
            self.trim();
            return;
        }
        let k = k as usize;
        let c = self.d[k];
        let up = if c != 5 {
            c > 5
        } else if self.n > k + 1 {
            true
        } else {
            k > 0 && self.d[k - 1] & 1 == 1
        };
        self.n = k;
        if up {
            let mut i = k;
            loop {
                if i == 0 {
                    self.d[0] = 1;
                    self.n = 1;
                    self.dp += 1;
                    break;
                }
                i -= 1;
                if self.d[i] == 9 {
                    continue;
                }
                self.d[i] += 1;
                self.n = i + 1;
                break;
            }
        }
        self.trim();
    }

    // digit j (0 based) as text, zero outside of the stored digits
    fn digit(&self, j: i32) -> u8 {
        if j >= 0 && (j as usize) < self.n {
            b'0' + self.d[j as usize]
        } else {
            b'0'
        }
    }

    fn exp10(&self) -> i32 {
        if self.n == 0 {
            0
        } else {
            self.dp - 1
        }
    }
}

// %f style of rounded digits
fn put_fixed(w: &mut W, g: &Dig, prec: usize, alt: bool) {
    if g.dp <= 0 {
        w.put(b'0');
    }
    for j in 0..g.dp {
        w.put(g.digit(j));
    }
    if prec > 0 || alt {
        w.put(b'.');
    }
    for i in 0..prec as i32 {
        w.put(g.digit(g.dp + i));
    }
}

// %e style of rounded digits
fn put_exp(w: &mut W, g: &Dig, prec: usize, alt: bool, upper: bool) {
    w.put(g.digit(0));
    if prec > 0 || alt {
        w.put(b'.');
    }
    for i in 1..=prec as i32 {
        w.put(g.digit(i));
    }
    w.put(if upper { b'E' } else { b'e' });
    let x = g.exp10();
    w.put(if x < 0 { b'-' } else { b'+' });
    if x.abs() < 10 {
        w.put(b'0');
    }
    let mut t = [0u8; 12];
    w.puts(utoa(x.unsigned_abs(), 10, false, &mut t));
}

// the text of |v| for the conversions f e g (upper case letters for E G), without sign
fn float_text(v: f32, conv: u8, prec: Option<usize>, alt: bool, w: &mut W) {
    let bits = v.to_bits() & !SIGN;
    let upper = conv.is_ascii_uppercase();
    if bits >= INF_BITS {
        let s: &[u8; 3] = if bits == INF_BITS { b"inf" } else { b"nan" };
        for &c in s {
            w.put(if upper { c.to_ascii_uppercase() } else { c });
        }
        return;
    }
    let mut g = Dig { d: [0; DN], n: 0, dp: 0 };
    g.fill(bits);
    match conv | 0x20 {
        b'f' => {
            let p = prec.unwrap_or(6);
            g.round_to(g.dp + p as i32);
            put_fixed(w, &g, p, alt);
        }
        b'e' => {
            let p = prec.unwrap_or(6);
            g.round_to(p as i32 + 1);
            put_exp(w, &g, p, alt, upper);
        }
        _ => {
            let pp = prec.unwrap_or(6).max(1);
            let x0 = g.exp10();
            g.round_to(pp as i32);
            let x = g.exp10();
            if x < -4 || x >= pp as i32 {
                // with # glibc prints no digits after the point when the rounding carry (999.5
                // with %#.3g) moves the number from the f style to the e style: 1.e+03
                let carried = x0 >= -4 && x0 < pp as i32;
                let p = if alt && !carried { pp - 1 } else if alt { 0 } else { g.n.saturating_sub(1) };
                put_exp(w, &g, p, alt, upper);
            } else {
                let p = if alt { (pp as i32 - 1 - x) as usize } else { (g.n as i32 - g.dp).max(0) as usize };
                put_fixed(w, &g, p, alt);
            }
        }
    }
}

/// lua tostring of a float: %.7g, ".0" added when the text looks like an integer; inf, -inf, nan
pub fn fmt_float(v: f32, out: &mut [u8; NUM_BUF]) -> usize {
    let mut w = W { b: &mut out[..], n: 0 };
    if v.is_nan() {
        w.puts(b"nan");
        return w.n;
    }
    if v.to_bits() & SIGN != 0 {
        w.put(b'-');
    }
    float_text(v, b'g', Some(7), false, &mut w);
    if w.b[..w.n].iter().all(|&c| c == b'-' || c.is_ascii_digit()) {
        w.puts(b".0");
    }
    w.n
}

// ---------------------------------------------------------------------------------------------
// parse: lua tonumber(s)

fn is_space(c: u8) -> bool {
    c == b' ' || (9..=13).contains(&c)
}

fn digit_of(c: u8, radix: u32) -> Option<u32> {
    (c as char).to_digit(radix)
}

// the optional sign of a number text
fn split_sign(s: &[u8]) -> (bool, &[u8]) {
    match s.first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    }
}

fn is_hex_prefix(t: &[u8]) -> bool {
    t.len() >= 2 && t[0] == b'0' && t[1] | 0x20 == b'x'
}

// lua l_str2int: decimal (must fit) or hex (wraps around)
fn parse_int(s: &[u8]) -> Option<i32> {
    let (neg, t) = split_sign(s);
    if is_hex_prefix(t) && t.len() > 2 {
        let mut v = 0u32;
        for &c in &t[2..] {
            v = v.wrapping_mul(16).wrapping_add(digit_of(c, 16)?);
        }
        return Some((if neg { v.wrapping_neg() } else { v }) as i32);
    }
    if t.is_empty() {
        return None;
    }
    let mut v = 0u64;
    for &c in t {
        v = v * 10 + digit_of(c, 10)? as u64;
        if v > 2_147_483_648 {
            return None;
        }
    }
    if !neg && v == 2_147_483_648 {
        return None;
    }
    Some(if neg { (v as u32).wrapping_neg() } else { v as u32 } as i32)
}

// the exponent after e or p, at t[*i] (the letter is already passed); clamped
fn exp_part(t: &[u8], i: &mut usize) -> Option<i32> {
    let neg = t.get(*i) == Some(&b'-');
    if neg || t.get(*i) == Some(&b'+') {
        *i += 1;
    }
    let st = *i;
    let mut v = 0i32;
    while let Some(d) = t.get(*i).and_then(|&c| digit_of(c, 10)) {
        v = (v * 10 + d as i32).min(100_000);
        *i += 1;
    }
    if *i == st {
        return None;
    }
    Some(if neg { -v } else { v })
}

// w * 10^e10 (plus a bit when sticky) rounded to f32, w is not 0
fn dec_to_f32(w: u64, e10: i32, sticky: bool) -> f32 {
    let mut big = [0u32; 8];
    big[0] = w as u32;
    big[1] = (w >> 32) as u32;
    if e10 >= 0 {
        if e10 >= 39 {
            return f32::INFINITY;
        }
        for _ in 0..e10 {
            mul_small(&mut big, 10);
        }
        let (m, low, e) = top64(&big);
        return round_pack(m, low || sticky, e);
    }
    if e10 <= -65 {
        return 0.0;
    }
    let mut den = [0u32; 8];
    den[0] = 1;
    for _ in 0..-e10 {
        mul_small(&mut den, 10);
    }
    let s = (bitlen(&den) + 26 - bitlen(&big)).max(0);
    shl_big(&mut big, s as u32);
    let (q, rem) = div_big(&big, &den);
    round_pack(q, rem || sticky, -s)
}

fn parse_dec(t: &[u8]) -> Option<f32> {
    let (mut w, mut nd, mut e10) = (0u64, 0, 0i32);
    let (mut sticky, mut seen, mut dot) = (false, false, false);
    let mut i = 0;
    while i < t.len() {
        if t[i] == b'.' && !dot {
            dot = true;
        } else if let Some(d) = digit_of(t[i], 10) {
            seen = true;
            if nd < 19 {
                w = w * 10 + d as u64;
                nd += (w != 0) as i32;
                e10 -= dot as i32;
            } else {
                e10 += !dot as i32;
                sticky |= d != 0;
            }
        } else {
            break;
        }
        i += 1;
    }
    if !seen {
        return None;
    }
    if i < t.len() && t[i] | 0x20 == b'e' {
        i += 1;
        e10 += exp_part(t, &mut i)?;
    }
    if i != t.len() {
        return None;
    }
    Some(if w == 0 { 0.0 } else { dec_to_f32(w, e10, sticky) })
}

// the text after 0x
fn parse_hex(t: &[u8]) -> Option<f32> {
    let (mut w, mut e2) = (0u64, 0i32);
    let (mut sticky, mut seen, mut dot) = (false, false, false);
    let mut i = 0;
    while i < t.len() {
        if t[i] == b'.' && !dot {
            dot = true;
        } else if let Some(d) = digit_of(t[i], 16) {
            seen = true;
            if w < 1 << 60 {
                w = w * 16 + d as u64;
                e2 -= 4 * dot as i32;
            } else {
                e2 += 4 * !dot as i32;
                sticky |= d != 0;
            }
        } else {
            break;
        }
        i += 1;
    }
    if !seen {
        return None;
    }
    if i < t.len() && t[i] | 0x20 == b'p' {
        i += 1;
        e2 += exp_part(t, &mut i)?;
    }
    if i != t.len() {
        return None;
    }
    Some(round_pack(w, sticky, e2))
}

// lua l_str2d (strtof), the text has no spaces around
fn parse_float(s: &[u8]) -> Option<f32> {
    if s.iter().any(|&c| c | 0x20 == b'n') {
        return None;
    }
    let (neg, t) = split_sign(s);
    let v = if is_hex_prefix(t) { parse_hex(&t[2..])? } else { parse_dec(t)? };
    Some(if neg { -v } else { v })
}

/// lua tonumber(s) with one argument
pub fn parse(s: &[u8]) -> Option<Num> {
    let mut a = 0;
    let mut z = s.len();
    while a < z && is_space(s[a]) {
        a += 1;
    }
    while z > a && is_space(s[z - 1]) {
        z -= 1;
    }
    let s = &s[a..z];
    if s.is_empty() || s.contains(&0) {
        return None;
    }
    match parse_int(s) {
        Some(i) => Some(Num::Int(i)),
        None => parse_float(s).map(Num::Float),
    }
}

// ---------------------------------------------------------------------------------------------
// exact comparisons and integer arithmetic

/// the exact integer value of a float, when it has one inside the i32 range
pub fn float_to_int(f: f32) -> Option<i32> {
    if (-2147483648.0..2147483648.0).contains(&f) && (f as i32) as f32 == f {
        Some(f as i32)
    } else {
        None
    }
}

// an integer in f32 range [-2^31, 2^31) of a float already made integral, else which side
// (Err(true): too big, Err(false): too small or nan)
fn int_side(f: f32) -> Result<i32, bool> {
    if f >= 2147483648.0 {
        Err(true)
    } else if f >= -2147483648.0 {
        Ok(f as i32)
    } else {
        Err(false)
    }
}

/// i == f, exact
pub fn eq_if(i: i32, f: f32) -> bool {
    float_to_int(f) == Some(i)
}

/// i < f, exact (i < ceil f)
pub fn lt_if(i: i32, f: f32) -> bool {
    int_side(ceil(f)).map_or_else(|big| big, |c| i < c)
}

/// i <= f, exact (i <= floor f)
pub fn le_if(i: i32, f: f32) -> bool {
    int_side(floor(f)).map_or_else(|big| big, |c| i <= c)
}

/// f < i, exact (floor f < i)
pub fn lt_fi(f: f32, i: i32) -> bool {
    if f.is_nan() {
        return false;
    }
    int_side(floor(f)).map_or_else(|big| !big, |c| c < i)
}

/// f <= i, exact (ceil f <= i)
pub fn le_fi(f: f32, i: i32) -> bool {
    if f.is_nan() {
        return false;
    }
    int_side(ceil(f)).map_or_else(|big| !big, |c| c <= i)
}

/// integer floor division; None when b is 0
pub fn idiv(a: i32, b: i32) -> Option<i32> {
    if b == 0 {
        return None;
    }
    if b == -1 {
        return Some(a.wrapping_neg());
    }
    let q = a / b;
    if (a % b != 0) && ((a < 0) != (b < 0)) {
        Some(q - 1)
    } else {
        Some(q)
    }
}

/// integer modulo with the sign of the divisor; None when b is 0
pub fn imod(a: i32, b: i32) -> Option<i32> {
    if b == 0 {
        return None;
    }
    if b == -1 {
        return Some(0);
    }
    let r = a % b;
    if r != 0 && ((r < 0) != (b < 0)) {
        Some(r + b)
    } else {
        Some(r)
    }
}

/// float floor division (lua //)
pub fn fdiv_floor(a: f32, b: f32) -> f32 {
    floor(a / b)
}

/// float modulo (lua %)
pub fn fmod_lua(a: f32, b: f32) -> f32 {
    let r = fmod(a, b);
    if (r > 0.0 && b < 0.0) || (r < 0.0 && b > 0.0) {
        r + b
    } else {
        r
    }
}

/// a << n with lua rules (logical, 32 or more gives 0, negative n shifts right)
pub fn shl(a: i32, n: i32) -> i32 {
    if n <= -32 || n >= 32 {
        0
    } else if n >= 0 {
        ((a as u32) << n) as i32
    } else {
        ((a as u32) >> (-n)) as i32
    }
}

/// a >> n with lua rules
pub fn shr(a: i32, n: i32) -> i32 {
    shl(a, n.wrapping_neg())
}

// ---------------------------------------------------------------------------------------------
// exact float functions: floor, ceil, trunc, fmod, sqrt

/// toward zero
pub fn trunc(x: f32) -> f32 {
    let b = x.to_bits();
    let ex = ((b >> 23) & 0xff) as i32 - 127;
    if ex >= 23 {
        x
    } else if ex < 0 {
        f32::from_bits(b & SIGN)
    } else {
        f32::from_bits(b & !(0x7f_ffff >> ex))
    }
}

/// math.floor on floats (the float result; the builtin turns it into an integer when it fits)
pub fn floor(x: f32) -> f32 {
    let t = trunc(x);
    if t > x {
        t - 1.0
    } else {
        t
    }
}

/// math.ceil on floats
pub fn ceil(x: f32) -> f32 {
    let t = trunc(x);
    if t < x {
        t + 1.0
    } else {
        t
    }
}

/// c fmod (exact)
pub fn fmod(a: f32, b: f32) -> f32 {
    let (ua, ub) = (a.to_bits() & !SIGN, b.to_bits() & !SIGN);
    if ua >= INF_BITS || ub > INF_BITS || ub == 0 {
        return f32::NAN;
    }
    if ua < ub || ub == INF_BITS {
        return a;
    }
    let (ma, ea) = unpack(ua);
    let (mb, eb) = unpack(ub);
    let mut r = ma % mb;
    let mut d = ea - eb;
    while d > 0 && r != 0 {
        let k = d.min(8);
        r = (r << k) % mb;
        d -= k;
    }
    let f = round_pack(r as u64, false, eb);
    if a.to_bits() & SIGN != 0 {
        -f
    } else {
        f
    }
}

// floor of the square root
fn isqrt(mut n: u64) -> u64 {
    let (mut r, mut bit) = (0u64, 1u64 << 62);
    while bit > n {
        bit >>= 2;
    }
    while bit != 0 {
        if n >= r + bit {
            n -= r + bit;
            r = (r >> 1) + bit;
        } else {
            r >>= 1;
        }
        bit >>= 2;
    }
    r
}

/// square root, correctly rounded
pub fn sqrt(x: f32) -> f32 {
    let b = x.to_bits();
    if b == 0 || b == SIGN || b == INF_BITS {
        return x;
    }
    if b > INF_BITS {
        return f32::NAN;
    }
    let (mut m, mut e) = unpack_norm(b);
    if e & 1 != 0 {
        m <<= 1;
        e -= 1;
    }
    let big = (m as u64) << 26;
    let r = isqrt(big);
    round_pack(r, big != r * r, (e - 26) / 2)
}

// ---------------------------------------------------------------------------------------------
// transcendental functions in 64 bit fixed point (coefficients are Taylor series, scaled by a
// power of two, made with exact rational arithmetic)

// 2/pi as a binary fraction, 256 bits
const T2PI: [u32; 8] = [0xa2f9836e, 0x4e441529, 0xfc2757d1, 0xf534ddc0, 0xdb629599, 0x3c439041, 0xfe5163ab, 0xdebbc561];
// (pi/2 - 1) * 2^64
const PIO2M1: u64 = 0x921fb54442d1846a;
// ln 2 * 2^56
const LN2Q56: i64 = 49946518145322874;
// 1/(2n+1)! * 2^63
const SINC: [u64; 7] = [0x8000000000000000, 0x1555555555555555, 0x0111111111111111, 0x0006806806806807, 0x0000171de3a556c7, 0x00000035cc8acfeb, 0x000000005849184f];
// 1/(2n)! * 2^63
const COSC: [u64; 7] = [0x8000000000000000, 0x4000000000000000, 0x0555555555555555, 0x002d82d82d82d82e, 0x0000d00d00d00d01, 0x0000024fc9f6ef14, 0x000000047bb63bfe];
// 1/n! * 2^62
const EXPC: [u64; 14] = [0x4000000000000000, 0x4000000000000000, 0x2000000000000000, 0x0aaaaaaaaaaaaaab, 0x02aaaaaaaaaaaaab, 0x0088888888888889, 0x0016c16c16c16c17, 0x0003403403403403, 0x0000680680680680, 0x00000b8ef1d2ab64, 0x00000127e4fb778a, 0x0000001ae64567f5, 0x000000023ddb1dff, 0x000000002c248c27];
// 1/(2n+1) * 2^63
const LNC: [u64; 8] = [0x8000000000000000, 0x2aaaaaaaaaaaaaab, 0x199999999999999a, 0x1249249249249249, 0x0e38e38e38e38e39, 0x0ba2e8ba2e8ba2e9, 0x09d89d89d89d89d9, 0x0888888888888889];

// (a * b) >> 64
fn mulhi(a: u64, b: u64) -> u64 {
    let (al, ah, bl, bh) = (a as u32 as u64, a >> 32, b as u32 as u64, b >> 32);
    let (lh, hl) = (al * bh, ah * bl);
    let mid = ((al * bl) >> 32) + (lh as u32 as u64) + (hl as u32 as u64);
    ah * bh + (lh >> 32) + (hl >> 32) + (mid >> 32)
}

// shift left by k (right when negative)
fn shf(x: u64, k: i32) -> u64 {
    if k >= 0 {
        x.checked_shl(k as u32).unwrap_or(0)
    } else {
        x.checked_shr(k.unsigned_abs()).unwrap_or(0)
    }
}

// c0 +- x (c1 +- x (c2 ...)) with x in Q64
fn horner(c: &[u64], x: u64, sub: bool) -> u64 {
    let mut t = 0u64;
    for &k in c.iter().rev() {
        let p = mulhi(x, t);
        t = if sub { k.wrapping_sub(p) } else { k.wrapping_add(p) };
    }
    t
}

// a / b = q * 2^e, q has 63 or 64 bits, a and b not 0
fn div_fx(a: u64, b: u64) -> (u64, i32) {
    let (la, lb) = (a.leading_zeros() as i32, b.leading_zeros() as i32);
    let (mut a, b) = (a << la, b << lb);
    let mut e = lb - la - 64;
    if a >= b {
        a >>= 1;
        e += 1;
    }
    let mut q = 0u64;
    for _ in 0..64 {
        let c = a >> 63;
        a <<= 1;
        q <<= 1;
        if c != 0 || a >= b {
            a = a.wrapping_sub(b);
            q |= 1;
        }
    }
    (q, e)
}

// a / b as f32
fn ratio(a: u64, b: u64) -> f32 {
    if a == 0 || b == 0 {
        return if b == 0 { f32::INFINITY } else { 0.0 };
    }
    let (q, e) = div_fx(a, b);
    round_pack(q, false, e)
}

fn neg_if(f: f32, neg: bool) -> f32 {
    if neg {
        -f
    } else {
        f
    }
}

// x = q * pi/2 + r for |x| (bits ab, at least 2^-12) with |r| <= pi/4: (q mod 4, r is negative, |r| in Q64)
// uses 2/pi to 256 bits, so it is right for every f32 (Payne and Hanek)
fn reduce(ab: u32) -> (u32, bool, u64) {
    let (m, e) = unpack(ab);
    // bits of 2/pi from the weight 2^-(e-1) on, 96 of them; what is above only adds multiples of 4
    let word = |i: i32| T2PI.get(i as usize).copied().unwrap_or(0);
    let bits = |pos: i32| {
        let (w, b) = (pos.div_euclid(32), pos.rem_euclid(32) as u32);
        (word(w) << b) | word(w + 1).checked_shr(32 - b).unwrap_or(0)
    };
    let p = e - 2;
    let m = m as u64;
    let prod = (m * bits(p + 64) as u64) as u128 + (((m * bits(p + 32) as u64) as u128) << 32) + (((m * bits(p) as u64) as u128) << 64);
    // prod * 2^-94 = x * 2/pi up to multiples of 4
    let mut n = ((prod >> 94) & 3) as u32;
    let mut f = prod & ((1u128 << 94) - 1);
    let neg = f >> 93 != 0;
    if neg {
        f = (1u128 << 94) - f;
        n += 1;
    }
    let fq = (f >> 30) as u64;
    (n & 3, neg, fq + mulhi(fq, PIO2M1))
}

// sin r and cos r for 0 <= r <= pi/4 in Q64, as Q63
fn sin_k(r: u64) -> u64 {
    mulhi(r, horner(&SINC, mulhi(r, r), true))
}

fn cos_k(r: u64) -> u64 {
    horner(&COSC, mulhi(r, r), true)
}

fn q63(m: u64) -> f32 {
    round_pack(m, false, -63)
}

/// sine
pub fn sin(x: f32) -> f32 {
    let b = x.to_bits();
    let ab = b & !SIGN;
    if ab >= INF_BITS {
        return f32::NAN;
    }
    if ab < 0x3980_0000 {
        return x; // below 2^-12 sin x rounds to x
    }
    let (n, neg, r) = reduce(ab);
    let odd = n & 1 != 0;
    let v = if odd { cos_k(r) } else { sin_k(r) };
    neg_if(q63(v), (b & SIGN != 0) ^ (n & 2 != 0) ^ (neg && !odd))
}

/// cosine
pub fn cos(x: f32) -> f32 {
    let ab = x.to_bits() & !SIGN;
    if ab >= INF_BITS {
        return f32::NAN;
    }
    if ab < 0x3980_0000 {
        return 1.0;
    }
    let (n, neg, r) = reduce(ab);
    let odd = n & 1 != 0;
    let v = if odd { sin_k(r) } else { cos_k(r) };
    neg_if(q63(v), ((n + 1) & 2 != 0) ^ (neg && odd))
}

/// tangent
pub fn tan(x: f32) -> f32 {
    let b = x.to_bits();
    let ab = b & !SIGN;
    if ab >= INF_BITS {
        return f32::NAN;
    }
    if ab < 0x3980_0000 {
        return x;
    }
    let (n, neg, r) = reduce(ab);
    let (s, c) = (sin_k(r), cos_k(r));
    let odd = n & 1 != 0;
    let v = if odd { ratio(c, s) } else { ratio(s, c) };
    neg_if(v, (b & SIGN != 0) ^ (neg != odd))
}

// e^(+-m 2^e)
fn exp_core(neg: bool, m: u64, e: i32) -> f32 {
    let bl = 64 - m.leading_zeros() as i32;
    if m == 0 {
        return 1.0;
    }
    if bl + e > 7 {
        return if neg { 0.0 } else { f32::INFINITY };
    }
    let q = shf(m, e + 56) as i64; // |z| in Q56
    let z = if neg { -q } else { q };
    // z = k ln2 + r with 0 <= r < ln2
    let mut k = ((z >> 32) as i32 as f32 * 8.599_132_5e-8) as i32 - 1;
    let mut r = z.wrapping_sub((k as i64).wrapping_mul(LN2Q56));
    for _ in 0..2 {
        // the estimate is off by at most one
        if r < 0 {
            k -= 1;
            r += LN2Q56;
        }
        if r >= LN2Q56 {
            k += 1;
            r -= LN2Q56;
        }
    }
    round_pack(horner(&EXPC, (r as u64) << 8, false), false, k - 62)
}

/// e to the power x
pub fn exp(x: f32) -> f32 {
    let b = x.to_bits();
    let ab = b & !SIGN;
    if ab > INF_BITS {
        return f32::NAN;
    }
    let neg = b & SIGN != 0;
    if ab == INF_BITS {
        return if neg { 0.0 } else { f32::INFINITY };
    }
    let (m, e) = unpack(ab);
    exp_core(neg, m as u64, e)
}

// ln of a positive finite x as (negative, m, e): |ln x| = m * 2^e, m normalized or 0
fn ln_fx(b: u32) -> (bool, u64, i32) {
    let (mm, e) = unpack_norm(b);
    let mut ex = e + 23; // x = mm/2^23 * 2^ex
    let mq = if mm >= 11_863_284 {
        // above sqrt 2: use mm/2^24 * 2^(ex+1)
        ex += 1;
        (mm as u64) << 38
    } else {
        (mm as u64) << 39
    };
    let one = 1u64 << 62;
    let neg_s = mq < one;
    let a = mq.abs_diff(one);
    let s = if a == 0 {
        0
    } else {
        let (q, e) = div_fx(a, mq + one);
        shf(q, e + 64)
    };
    let t = horner(&LNC, mulhi(s, s), false);
    let u = mulhi(s, t); // |ln m| = u * 2^-62
    if ex == 0 {
        let lz = u.leading_zeros().min(63);
        return (neg_s, u << lz, -62 - lz as i32);
    }
    let big = (ex as i64) * LN2Q56;
    let v = if neg_s { big - (u >> 6) as i64 } else { big + (u >> 6) as i64 };
    let mag = v.unsigned_abs();
    let lz = mag.leading_zeros().min(63);
    (v < 0, mag << lz, -56 - lz as i32)
}

/// natural logarithm
pub fn ln(x: f32) -> f32 {
    let b = x.to_bits();
    if b & !SIGN == 0 {
        return f32::NEG_INFINITY;
    }
    if b > INF_BITS {
        return f32::NAN;
    }
    if b == INF_BITS {
        return x;
    }
    let (neg, m, e) = ln_fx(b);
    neg_if(round_pack(m, false, e), neg)
}

// 0: not an integer, 1: odd integer, 2: even integer
fn int_kind(b: f32) -> u8 {
    let bits = b.to_bits();
    let ex = ((bits >> 23) & 0xff) as i32;
    if ex < 127 {
        return 0;
    }
    if ex > 150 {
        return 2;
    }
    let fb = 150 - ex;
    let m = (bits & 0x7f_ffff) | 0x80_0000;
    if m & ((1 << fb) - 1) != 0 {
        0
    } else if (m >> fb) & 1 == 1 {
        1
    } else {
        2
    }
}

// |a|^n for a positive integer n below 64 when the result is an integer times a power of two
// that fits 64 bits: exact, one rounding (so exact results and halfway cases are right)
fn pow_exact(ab: u32, b: f32) -> Option<f32> {
    if b < 0.0 || int_kind(b) == 0 || b >= 64.0 {
        return None;
    }
    let (mut m, mut e) = unpack(ab);
    let tz = m.trailing_zeros();
    m >>= tz;
    e += tz as i32;
    let n = b as i32;
    let mut acc = 1u64;
    for _ in 0..n {
        acc = acc.checked_mul(m as u64)?;
    }
    Some(round_pack(acc, false, e * n))
}

/// a ^ b (lua ^, always a float)
pub fn pow(a: f32, b: f32) -> f32 {
    if b == 2.0 {
        return a * a; // as lua does
    }
    if b == 0.0 || a == 1.0 {
        return 1.0;
    }
    if a.is_nan() || b.is_nan() {
        return f32::NAN;
    }
    let ab = a.to_bits() & !SIGN;
    let neg_a = a.to_bits() & SIGN != 0;
    let kind = int_kind(b);
    let neg_res = neg_a && kind == 1;
    let b_pos = b > 0.0;
    if b.is_infinite() {
        return if ab == 0x3f80_0000 {
            1.0
        } else if (ab < 0x3f80_0000) == b_pos {
            0.0
        } else {
            f32::INFINITY
        };
    }
    if ab == 0 || ab == INF_BITS {
        let zero = (ab == 0) != b_pos; // 0^neg and inf^pos are infinite, others zero
        return neg_if(if zero { f32::INFINITY } else { 0.0 }, neg_res);
    }
    if neg_a && kind == 0 {
        return f32::NAN;
    }
    if let Some(r) = pow_exact(ab, b) {
        return neg_if(r, neg_res);
    }
    // |a|^b = exp(b ln |a|)
    let (neg_v, vm, ve) = ln_fx(ab);
    let (ym, ye) = unpack_norm(b.to_bits() & !SIGN);
    let zm = mulhi(vm, (ym as u64) << 40);
    neg_if(exp_core(neg_v != !b_pos, zm, ve + ye + 24), neg_res)
}

// ---------------------------------------------------------------------------------------------
// string.format pieces

/// flags of a string.format conversion
pub const F_MINUS: u8 = 1;
pub const F_ZERO: u8 = 2;
pub const F_PLUS: u8 = 4;
pub const F_SPACE: u8 = 8;
pub const F_ALT: u8 = 16;

// the flags that lua 5.4 accepts per conversion (lstrlib.c checkformat); the builtin has to
// refuse the others, these functions format whatever they get like C printf does:
//   c            -                    (no precision)
//   d i          - + 0 space          (precision allowed)
//   u            - 0                  (precision allowed)
//   o x X        - # 0                (precision allowed)
//   f e E g G    - + # 0 space        (precision allowed)
// width and precision have at most two digits (up to 99); larger values are cut to 99 here.

/// one parsed string.format conversion, for example %-08.3f
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spec {
    pub flags: u8,
    pub width: u8,
    pub prec: Option<u8>,
    pub conv: u8,
}

// pre (sign or prefix), zeros, body, padded to the width; zfill puts the padding as zeros
fn emit(out: &mut [u8; FMT_BUF], pre: &[u8], zeros: usize, body: &[u8], s: &Spec, zfill: bool) -> usize {
    let len = pre.len() + zeros + body.len();
    let mut pad = (s.width.min(99) as usize).saturating_sub(len);
    let mut zeros = zeros;
    if zfill {
        zeros += pad;
        pad = 0;
    }
    let left = s.flags & F_MINUS != 0;
    let mut w = W { b: &mut out[..], n: 0 };
    if !left {
        w.rep(b' ', pad);
    }
    w.puts(pre);
    w.rep(b'0', zeros);
    w.puts(body);
    if left {
        w.rep(b' ', pad);
    }
    w.n
}

/// %d %i %u %c %o %x %X of an integer; returns the number of bytes written
pub fn fmt_spec_int(v: i32, s: &Spec, out: &mut [u8; FMT_BUF]) -> usize {
    if s.conv == b'c' {
        return emit(out, b"", 0, &[v as u8], s, false);
    }
    let signed = s.conv == b'd' || s.conv == b'i';
    let u = if signed { v.unsigned_abs() } else { v as u32 };
    let radix = match s.conv {
        b'o' => 8,
        b'x' | b'X' => 16,
        _ => 10,
    };
    let mut t = [0u8; 12];
    let mut digits: &[u8] = utoa(u, radix, s.conv == b'X', &mut t);
    if s.prec == Some(0) && u == 0 {
        digits = b"";
    }
    let mut zeros = (s.prec.unwrap_or(0).min(99) as usize).saturating_sub(digits.len());
    let mut pre = [0u8; 2];
    let mut pl = 0;
    if signed {
        let c = if v < 0 {
            b'-'
        } else if s.flags & F_PLUS != 0 {
            b'+'
        } else if s.flags & F_SPACE != 0 {
            b' '
        } else {
            0
        };
        if c != 0 {
            pre[0] = c;
            pl = 1;
        }
    } else if s.flags & F_ALT != 0 {
        if radix == 8 && zeros == 0 && digits.first() != Some(&b'0') {
            zeros = 1;
        } else if radix == 16 && u != 0 {
            pre = [b'0', s.conv];
            pl = 2;
        }
    }
    let zfill = s.flags & F_ZERO != 0 && s.flags & F_MINUS == 0 && s.prec.is_none();
    emit(out, &pre[..pl], zeros, digits, s, zfill)
}

/// %f %e %E %g %G of a float; returns the number of bytes written
pub fn fmt_spec_float(v: f32, s: &Spec, out: &mut [u8; FMT_BUF]) -> usize {
    let mut body = [0u8; FMT_BUF];
    let mut w = W { b: &mut body[..], n: 0 };
    let prec = s.prec.map(|p| p.min(99) as usize);
    float_text(v, s.conv, prec, s.flags & F_ALT != 0, &mut w);
    let len = w.n;
    let sign: &[u8] = if v.to_bits() & SIGN != 0 {
        b"-"
    } else if s.flags & F_PLUS != 0 {
        b"+"
    } else if s.flags & F_SPACE != 0 {
        b" "
    } else {
        b""
    };
    let zfill = s.flags & F_ZERO != 0 && s.flags & F_MINUS == 0 && v.to_bits() & !SIGN < INF_BITS;
    emit(out, sign, 0, &body[..len], s, zfill)
}
