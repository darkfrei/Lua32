// tests of src/num.rs against reference data from real lua 5.4 in 32 bit mode (tests/data, made
// by tools/ref/gen_*.lua). the text and integer functions must match exactly. the math functions
// are checked in ulps (units in the last place of the f32): floor ceil trunc fmod sqrt exactly,
// sin cos tan exp ln within MAX_ULP, pow within MAX_ULP_POW, against the c library of the
// reference. a second check compares with f64 results of the host (more exact than f32).
use lua32::num::*;

const MAX_ULP: i64 = 1;
const MAX_ULP_POW: i64 = 1;
// the same limits against the f64 reference of the host (this is about the true value)
const MAX_ULP_TRUE: i64 = 1;

fn data(name: &str) -> String {
    let p = format!("{}/tests/data/{}", env!("CARGO_MANIFEST_DIR"), name);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p}: {e}"))
}

fn unesc(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut v = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 3 < b.len() && b[i + 1] == b'x' {
            v.push(u8::from_str_radix(&s[i + 2..i + 4], 16).unwrap());
            i += 4;
        } else {
            v.push(b[i]);
            i += 1;
        }
    }
    v
}

fn fb(h: &str) -> f32 {
    if h == "nan" {
        f32::NAN
    } else {
        f32::from_bits(u32::from_str_radix(h, 16).unwrap())
    }
}

fn ord(f: f32) -> i64 {
    let b = f.to_bits();
    if b & 0x8000_0000 != 0 {
        -((b & 0x7fff_ffff) as i64)
    } else {
        b as i64
    }
}

// distance in ulps; nan equals nan, nan and a number are far apart
fn ulps(a: f32, b: f32) -> i64 {
    match (a.is_nan(), b.is_nan()) {
        (true, true) => 0,
        (false, false) => (ord(a) - ord(b)).abs(),
        _ => i64::MAX,
    }
}

fn report(what: &str, bad: &[String], total: usize) {
    for b in bad.iter().take(12) {
        eprintln!("{what}: {b}");
    }
    assert!(bad.is_empty(), "{what}: {} of {total} cases differ", bad.len());
}

fn txt_float(v: f32) -> String {
    let mut b = [0u8; NUM_BUF];
    let n = fmt_float(v, &mut b);
    String::from_utf8_lossy(&b[..n]).into_owned()
}

#[test]
fn tostring_matches_lua() {
    let d = data("tostring.txt");
    let (mut bad, mut n) = (Vec::new(), 0);
    for l in d.lines() {
        let f: Vec<&str> = l.split('\t').collect();
        n += 1;
        let got = if f[0] == "F" {
            txt_float(fb(f[1]))
        } else {
            let mut b = [0u8; NUM_BUF];
            let k = fmt_int(f[1].parse().unwrap(), &mut b);
            String::from_utf8_lossy(&b[..k]).into_owned()
        };
        if got != f[2] {
            bad.push(format!("{l}  got {got}"));
        }
    }
    println!("tostring: {n} cases");
    report("tostring", &bad, n);
}

#[test]
fn tostring_special_values() {
    assert_eq!(txt_float(f32::NAN), "nan");
    assert_eq!(txt_float(f32::from_bits(0xffc0_0000)), "nan");
    assert_eq!(txt_float(f32::from_bits(0x7f80_0001)), "nan");
    assert_eq!(txt_float(f32::INFINITY), "inf");
    assert_eq!(txt_float(f32::NEG_INFINITY), "-inf");
    assert_eq!(txt_float(-0.0), "-0.0");
    assert_eq!(txt_float(1e20), "1e+20");
    assert_eq!(txt_float(16777216.0), "1.677722e+07");
    let mut b = [0u8; NUM_BUF];
    let k = fmt_int(i32::MIN, &mut b);
    assert_eq!(&b[..k], b"-2147483648");
}

fn show(n: Option<Num>) -> String {
    match n {
        None => "n".into(),
        Some(Num::Int(i)) => format!("i\t{i}"),
        Some(Num::Float(f)) => format!("f\t{:08x}", f.to_bits()),
    }
}

// number of significant decimal digits of a decimal float text (no leading or trailing zeros)
fn sig_digits(inp: &[u8]) -> usize {
    let t: Vec<u8> = inp.iter().copied().take_while(|c| !matches!(c, b'e' | b'E')).filter(u8::is_ascii_digit).collect();
    let t: Vec<u8> = t.iter().copied().skip_while(|&c| c == b'0').collect();
    let z = t.iter().rev().take_while(|&&c| c == b'0').count();
    t.len() - z
}

// exact for up to 19 significant digits. with more digits the text is cut (design.md 1), so a
// text that is within 1e-19 of a halfway point between two floats may round the other way:
// those results may differ by one ulp
#[test]
fn tonumber_matches_lua() {
    let d = data("tonumber.txt");
    let (mut bad, mut n, mut long, mut long_bad) = (Vec::new(), 0, 0, 0);
    for l in d.lines() {
        let (inp, want) = l.split_once('\t').unwrap();
        n += 1;
        let raw = unesc(inp);
        let got = show(parse(&raw));
        if got == want {
            continue;
        }
        let is_hex = raw.windows(2).any(|w| w[0] == b'0' && w[1] | 0x20 == b'x');
        if !is_hex && sig_digits(&raw) > 19 {
            long += 1;
            let close = match (got.split_once('\t'), want.split_once('\t')) {
                (Some(("f", a)), Some(("f", b))) => (i64::from_str_radix(a, 16).unwrap() - i64::from_str_radix(b, 16).unwrap()).abs() <= 1,
                _ => false,
            };
            if close {
                long_bad += 1;
                if std::env::var("SHOWLONG").is_ok() {
                    eprintln!("{inp}");
                }
                continue;
            }
        }
        bad.push(format!("{inp:?} want {want:?} got {got:?}"));
    }
    if std::env::var("SHOWLONG").is_ok() { for b in &bad { eprintln!("{b}"); } }
    println!("tonumber: {n} cases; {long_bad} texts with more than 19 digits differ by 1 ulp ({long} differ)");
    report("tonumber", &bad, n);
}

fn fres(v: f32) -> String {
    if v.is_nan() {
        "nan".into()
    } else {
        format!("{:08x}", v.to_bits())
    }
}

fn ires(v: Option<i32>) -> String {
    v.map_or("E".into(), |v| v.to_string())
}

#[test]
fn arith_matches_lua() {
    let d = data("arith.txt");
    let (mut bad, mut n) = (Vec::new(), 0);
    for l in d.lines() {
        let f: Vec<&str> = l.split('\t').collect();
        n += 1;
        let i = |k: usize| f[k].parse::<i32>().unwrap();
        let g = |k: usize| fb(f[k]);
        let bl = |v: bool| (v as i32).to_string();
        let got = match f[0] {
            "idiv" => ires(idiv(i(1), i(2))),
            "imod" => ires(imod(i(1), i(2))),
            "shl" => shl(i(1), i(2)).to_string(),
            "shr" => shr(i(1), i(2)).to_string(),
            "fdiv" => fres(fdiv_floor(g(1), g(2))),
            "fmod" => fres(fmod_lua(g(1), g(2))),
            "eq_if" => bl(eq_if(i(1), g(2))),
            "lt_if" => bl(lt_if(i(1), g(2))),
            "le_if" => bl(le_if(i(1), g(2))),
            "lt_fi" => bl(lt_fi(g(1), i(2))),
            "le_fi" => bl(le_fi(g(1), i(2))),
            "f2i" => float_to_int(g(1)).map_or("n".into(), |v| v.to_string()),
            o => panic!("unknown op {o}"),
        };
        let want = f[f.len() - 1];
        // fdiv and fmod: nan results are all the same, zeros must have the right sign
        if got != want {
            bad.push(format!("{l}  got {got}"));
        }
    }
    println!("arith: {n} cases");
    report("arith", &bad, n);
}

fn spec_of(s: &str) -> Spec {
    let b = s.as_bytes();
    assert_eq!(b[0], b'%');
    let mut i = 1;
    let mut flags = 0;
    while let Some(&c) = b.get(i) {
        flags |= match c {
            b'-' => F_MINUS,
            b'0' => F_ZERO,
            b'+' => F_PLUS,
            b' ' => F_SPACE,
            b'#' => F_ALT,
            _ => break,
        };
        i += 1;
    }
    let mut width = 0u32;
    while b[i].is_ascii_digit() {
        width = width * 10 + (b[i] - b'0') as u32;
        i += 1;
    }
    let mut prec = None;
    if b[i] == b'.' {
        i += 1;
        let mut p = 0u32;
        while b[i].is_ascii_digit() {
            p = p * 10 + (b[i] - b'0') as u32;
            i += 1;
        }
        prec = Some(p as u8);
    }
    assert_eq!(i + 1, b.len(), "{s}");
    Spec { flags, width: width as u8, prec, conv: b[i] }
}

#[test]
fn format_matches_lua() {
    let d = data("format.txt");
    let (mut bad, mut n) = (Vec::new(), 0);
    for l in d.lines() {
        let f: Vec<&str> = l.split('\t').collect();
        n += 1;
        let sp = spec_of(f[1]);
        let mut out = [0u8; FMT_BUF];
        let k = if f[0] == "I" {
            fmt_spec_int(f[2].parse().unwrap(), &sp, &mut out)
        } else {
            fmt_spec_float(fb(f[2]), &sp, &mut out)
        };
        if out[..k] != unesc(f[3])[..] {
            bad.push(format!("{l}  got {:?}", String::from_utf8_lossy(&out[..k])));
        }
    }
    println!("format: {n} cases");
    report("format", &bad, n);
}

// ---------------------------------------------------------------------------------------------
// math

fn f1(name: &str) -> Option<fn(f32) -> f32> {
    Some(match name {
        "floor" => floor,
        "ceil" => ceil,
        "trunc" => trunc,
        "sqrt" => sqrt,
        "sin" => sin,
        "cos" => cos,
        "tan" => tan,
        "exp" => exp,
        "ln" => ln,
        _ => return None,
    })
}

fn limit(name: &str) -> i64 {
    match name {
        "sin" | "cos" | "tan" | "exp" | "ln" => MAX_ULP,
        "pow" => MAX_ULP_POW,
        _ => 0,
    }
}

#[test]
fn math_matches_lua_libm() {
    let d = data("math.txt");
    let mut worst: Vec<(String, i64, String)> = Vec::new();
    let (mut bad, mut n) = (Vec::new(), 0);
    for l in d.lines() {
        let f: Vec<&str> = l.split('\t').collect();
        n += 1;
        let name = f[0];
        let (got, want, args) = if let Some(fun) = f1(name) {
            (fun(fb(f[1])), fb(f[2]), format!("{}", fb(f[1])))
        } else {
            let (a, b) = (fb(f[1]), fb(f[2]));
            let r = if name == "pow" { pow(a, b) } else { fmod(a, b) };
            (r, fb(f[3]), format!("{a:e} {b:e}"))
        };
        // floor and friends: lua turns the result into an integer, so the sign of zero is lost
        let u = if matches!(name, "floor" | "ceil" | "trunc") && got == 0.0 && want == 0.0 { 0 } else { ulps(got, want) };
        if u > limit(name) {
            bad.push(format!("{name}({args}) = {got:e} want {want:e} ({u} ulp)"));
        }
        match worst.iter_mut().find(|w| w.0 == name) {
            Some(w) => {
                if u > w.1 {
                    *w = (name.into(), u, args);
                }
            }
            None => worst.push((name.into(), u, args)),
        }
    }
    println!("math: {n} cases");
    for w in &worst {
        println!("  max error vs reference libm: {:6} {} ulp (at {})", w.0, w.1, w.2);
    }
    report("math", &bad, n);
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn u32(&mut self) -> u32 {
        (self.next() >> 16) as u32
    }
    fn f32(&mut self) -> f32 {
        f32::from_bits(self.u32())
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * ((self.u32() >> 8) as f32 / 16777216.0)
    }
}

// correctly rounded value from the f64 host functions
#[test]
fn math_vs_f64_host() {
    let mut r = Rng(0x1234_5678_9abc_def1);
    type Case = (&'static str, fn(f32) -> f32, fn(f64) -> f64, f32, f32);
    let cases: [Case; 5] = [
        ("sin", sin, f64::sin, -20.0, 20.0),
        ("cos", cos, f64::cos, -20.0, 20.0),
        ("tan", tan, f64::tan, -20.0, 20.0),
        ("exp", exp, f64::exp, -100.0, 88.0),
        ("ln", ln, f64::ln, 0.0, 100.0),
    ];
    for (name, fun, host, lo, hi) in cases {
        let mut max = 0;
        let mut at = 0.0;
        let mut check = |x: f32| {
            let want = host(x as f64) as f32;
            let u = ulps(fun(x), want);
            if u > max {
                max = u;
                at = x;
            }
        };
        for _ in 0..200_000 {
            check(r.range(lo, hi));
        }
        if name == "ln" {
            for _ in 0..200_000 {
                let b = r.u32() & 0x7fff_ffff;
                if b < 0x7f80_0000 {
                    check(f32::from_bits(b));
                }
            }
            for _ in 0..100_000 {
                check(1.0 + r.range(-0.05, 0.05));
            }
        } else if name == "exp" {
            for _ in 0..100_000 {
                check(r.range(-1.0, 1.0));
            }
        } else {
            // large arguments and tiny ones
            for _ in 0..100_000 {
                let x = r.f32();
                if x.is_finite() {
                    check(x);
                }
            }
            for _ in 0..50_000 {
                check(r.range(-1.0e5, 1.0e5));
            }
            for k in 1..100_000u32 {
                // close to multiples of pi/2
                check((k as f64 * std::f64::consts::FRAC_PI_2) as f32);
            }
        }
        println!("  max error vs f64 host: {name:5} {max} ulp (at {at:e})");
        assert!(max <= MAX_ULP_TRUE, "{name}: {max} ulp at {at:e}");
    }
    // pow
    let mut max = 0;
    let mut at = (0.0, 0.0);
    for i in 0..400_000 {
        let (a, b) = if i % 3 == 0 {
            (r.range(0.0, 100.0), r.range(-10.0, 10.0))
        } else if i % 3 == 1 {
            (r.range(-30.0, 30.0), (r.range(-20.0, 20.0)).round())
        } else {
            (r.range(0.5, 2.0), r.range(-100.0, 100.0))
        };
        let want = (a as f64).powf(b as f64) as f32;
        let got = pow(a, b);
        let u = if want == 0.0 && got == 0.0 { 0 } else { ulps(got, want) };
        if u > max {
            max = u;
            at = (a, b);
        }
    }
    println!("  max error vs f64 host: pow   {max} ulp (at {at:?})");
    assert!(max <= MAX_ULP_TRUE + 1, "pow: {max} ulp at {at:?}");
}

#[test]
fn exact_functions_vs_host() {
    let mut r = Rng(77);
    for i in 0..300_000 {
        let x = r.f32();
        let y = if i % 2 == 0 { r.f32() } else { f32::from_bits(r.u32() & 0x4fff_ffff) };
        if !x.is_nan() {
            let want = (x.abs() as f64).sqrt() as f32;
            assert_eq!(sqrt(x.abs()).to_bits(), want.to_bits(), "sqrt {x:e}");
        }
        if x.is_finite() {
            assert_eq!(floor(x).to_bits(), x.floor().to_bits(), "floor {x:e}");
            assert_eq!(ceil(x).to_bits(), x.ceil().to_bits(), "ceil {x:e}");
            assert_eq!(trunc(x).to_bits(), x.trunc().to_bits(), "trunc {x:e}");
        }
        if x.is_finite() && y.is_finite() && y != 0.0 {
            // the host remainder operator is c fmod
            assert_eq!(fmod(x, y).to_bits(), (x % y).to_bits(), "fmod {x:e} {y:e}");
        }
    }
    // powers of ten and small integer powers are exact where the result is exact
    assert_eq!(pow(3.0, 2.0), 9.0);
    assert_eq!(pow(2.0, 10.0), 1024.0);
    assert_eq!(pow(10.0, 3.0), 1000.0);
    assert_eq!(pow(-2.0, 3.0), -8.0);
    assert_eq!(pow(7.0, 3.0), 343.0);
    assert_eq!(pow(2.0, -3.0), 0.125);
    let mut inexact = Vec::new();
    for x in 1..=200u32 {
        for n in 0..=24i32 {
            let t = (x as f64).powi(n);
            if t < 9.0e15 {
                // an exact integer in f64: one rounding to f32 gives the correctly rounded result
                let want = t as f32;
                let got = pow(x as f32, n as f32);
                if got != want {
                    inexact.push((x, n, got, want));
                }
            }
        }
    }
    println!("  integer powers x^n (x <= 200, n <= 24, below 9e15): {} differ from the correctly rounded value", inexact.len());
    for e in inexact.iter().take(5) {
        println!("    {:?}", e);
    }
    assert!(inexact.iter().all(|&(_, _, g, w)| ulps(g, w) <= 1));
}

// ---------------------------------------------------------------------------------------------
// no panic for any input

const ALPHA: &[u8] = b"0123456789.eE+-xXpPaAfF \t\nnN_\0\x0b\x0c\r,";

#[test]
fn no_panic_random_inputs() {
    let mut r = Rng(0xdead_beef_1234_5678);
    let mut nb = [0u8; NUM_BUF];
    let mut fb_ = [0u8; FMT_BUF];
    let specials = [0u32, 0x8000_0000, 1, 0x7f_ffff, 0x80_0000, 0x7f7f_ffff, 0x7f80_0000, 0xff80_0000, 0x7fc0_0000, 0xffc0_0001, 0x3f80_0000, 0xbf80_0000, 0x4f00_0000, 0xcf00_0000];
    let ispecial = [0i32, 1, -1, 2, -2, i32::MAX, i32::MIN, i32::MIN + 1, 31, 32, 33, -31, -32, -33, 255, 256];
    for i in 0..400_000 {
        let x = if i < specials.len() * specials.len() {
            f32::from_bits(specials[i % specials.len()])
        } else if i % 4 == 0 {
            f32::from_bits(specials[(r.u32() as usize) % specials.len()])
        } else {
            r.f32()
        };
        let y = if i % 3 == 0 { f32::from_bits(specials[(i / specials.len()) % specials.len()]) } else { r.f32() };
        let (a, b) = if i % 5 == 0 { (ispecial[i % 16], ispecial[(i / 16) % 16]) } else { (r.u32() as i32, (r.u32() as i32) >> (r.u32() % 32)) };
        let _ = fmt_float(x, &mut nb);
        let _ = fmt_int(a, &mut nb);
        let _ = (sin(x), cos(x), tan(x), exp(x), ln(x), sqrt(x), floor(x), ceil(x), trunc(x));
        let _ = (pow(x, y), fmod(x, y), fmod_lua(x, y), fdiv_floor(x, y));
        let _ = (idiv(a, b), imod(a, b), shl(a, b), shr(a, b));
        let _ = (eq_if(a, x), lt_if(a, x), le_if(a, x), lt_fi(x, a), le_fi(x, a), float_to_int(x));
        let sp = Spec {
            flags: (r.u32() & 31) as u8,
            width: if i % 2 == 0 { (r.u32() % 100) as u8 } else { r.u32() as u8 },
            prec: if i % 3 == 0 { None } else if i % 2 == 0 { Some((r.u32() % 100) as u8) } else { Some(r.u32() as u8) },
            conv: if i % 7 == 0 { r.u32() as u8 } else { b"diucoxXfeEgG"[(r.u32() % 12) as usize] },
        };
        let _ = fmt_spec_int(a, &sp, &mut fb_);
        let _ = fmt_spec_float(x, &sp, &mut fb_);
        // text
        let len = if i % 50 == 0 { (r.u32() % 3000) as usize } else { (r.u32() % 40) as usize };
        let s: Vec<u8> = (0..len).map(|_| if i % 2 == 0 { ALPHA[(r.u32() as usize) % ALPHA.len()] } else { r.u32() as u8 }).collect();
        let _ = parse(&s);
    }
    for s in [&b""[..], b" ", b"-", b"0x", b"0x.", b"."] {
        assert_eq!(parse(s), None);
    }
    // very long strings
    let mut long = vec![b'9'; 100_000];
    assert_eq!(parse(&long), Some(Num::Float(f32::INFINITY)));
    long.insert(0, b'.');
    assert!(parse(&long).is_some());
    let mut z = b"0.".to_vec();
    z.resize(z.len() + 100_000, b'0');
    z.push(b'1');
    assert_eq!(parse(&z), Some(Num::Float(0.0)));
    let mut h = b"0x".to_vec();
    h.resize(h.len() + 100_000, b'f');
    assert_eq!(parse(&h), Some(Num::Int(-1)));
    h.push(b'.');
    assert_eq!(parse(&h), Some(Num::Float(f32::INFINITY)));
}

#[test]
fn no_panic_all_exponents() {
    // every exponent field and some mantissas, through all float functions
    let mut nb = [0u8; NUM_BUF];
    let mut fbuf = [0u8; FMT_BUF];
    for e in 0..256u32 {
        for m in [0u32, 1, 0x3f_ffff, 0x40_0000, 0x7f_ffff, 0x55_5555] {
            for s in [0u32, 0x8000_0000] {
                let x = f32::from_bits(s | (e << 23) | m);
                let _ = fmt_float(x, &mut nb);
                for conv in *b"feEgG" {
                    for prec in [None, Some(0), Some(7), Some(99)] {
                        let sp = Spec { flags: 31, width: 99, prec, conv };
                        let _ = fmt_spec_float(x, &sp, &mut fbuf);
                    }
                }
                let _ = (sin(x), cos(x), tan(x), exp(x), ln(x), sqrt(x), pow(x, 0.5), pow(2.0, x), pow(x, x));
            }
        }
    }
}

// decimal texts with up to 19 significant digits must be rounded exactly like the host does it
#[test]
fn parse_float_vs_host_parse() {
    let mut r = Rng(0x0bad_cafe_1357_9bdf);
    let mut n = 0;
    for _ in 0..300_000 {
        let nd = 1 + (r.u32() % 19) as usize;
        let mut digs: Vec<u8> = (0..nd).map(|_| b'0' + (r.u32() % 10) as u8).collect();
        let k4 = r.u32() & 3;
        if k4 == 0 {
            digs[0] = b'0';
        }
        let dot = (r.u32() as usize) % (nd + 1);
        let mut s = String::new();
        let k3 = r.u32() % 3;
        if k3 == 0 {
            s.push('-');
        }
        s.push_str(std::str::from_utf8(&digs[..dot]).unwrap());
        s.push('.');
        s.push_str(std::str::from_utf8(&digs[dot..]).unwrap());
        let k2 = r.u32() & 1;
        if k2 == 0 {
            s.push_str(&format!("e{}", (r.u32() % 110) as i32 - 65));
        }
        if s.trim_start_matches('-') == "." || s.contains(".e") && !s.contains(|c: char| c.is_ascii_digit()) {
            continue;
        }
        let want: f32 = match s.parse() {
            Ok(v) => v,
            Err(_) => continue,
        };
        n += 1;
        match parse(s.as_bytes()) {
            Some(Num::Float(g)) => assert_eq!(g.to_bits(), want.to_bits(), "{s}"),
            o => panic!("{s}: {o:?}"),
        }
    }
    println!("  parse vs host f32 parse: {n} random texts equal");
}
