// the builtins of the library against real lua 5.4 in 32 bit mode (tests/data/lib.txt, made by
// tools/ref/gen_lib.lua). each line: name, arguments, results; see the generator for the tokens.
mod common;
use common::*;
use lua32::asm::{ins, ins_bx, Builder, FuncSpec};
use lua32::op;
use lua32::*;

#[derive(Debug, Clone)]
enum Tok {
    Nil,
    B(bool),
    I(i32),
    F(u32),
    S(Vec<u8>),
    T(Vec<Tok>),
    C(u8),
    Err,
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

fn parse_tok(s: &str) -> Tok {
    match s {
        "n" => Tok::Nil,
        "bt" => Tok::B(true),
        "bf" => Tok::B(false),
        "E" => Tok::Err,
        "Ca" | "Cd" | "Ce" => Tok::C(s.as_bytes()[1]),
        _ if s.starts_with('{') => {
            let inner = &s[1..s.len() - 1];
            Tok::T(if inner.is_empty() { vec![] } else { inner.split(',').map(parse_tok).collect() })
        }
        _ if s.starts_with('i') => Tok::I(s[1..].parse().unwrap()),
        _ if s.starts_with('f') => Tok::F(u32::from_str_radix(&s[1..], 16).unwrap()),
        _ if s.starts_with('s') => Tok::S(unhex(&s[1..])),
        _ => panic!("bad token {}", s),
    }
}

fn parse_list(s: &str) -> Vec<Tok> {
    s.split(' ').filter(|x| !x.is_empty()).map(parse_tok).collect()
}

fn has_holes(t: &[Tok]) -> bool {
    t.iter().any(|x| matches!(x, Tok::Nil))
}

/// the image for a case: main builds the table arguments into slots; functions 1, 2, 3 are the
/// comparators a < b, a > b and one that raises an error
fn build(args: &[Tok]) -> (Vec<u8>, Vec<Option<Value>>) {
    let mut b = Builder::new();
    let err_import = b.import("error");
    let mut code = Vec::new();
    let mut vals = Vec::new();
    let mut slots = 0u16;
    for a in args {
        vals.push(match a {
            Tok::Nil => Some(Value::Nil),
            Tok::B(v) => Some(Value::Bool(*v)),
            Tok::I(v) => Some(Value::Int(*v)),
            Tok::F(v) => Some(Value::Float(f32::from_bits(*v))),
            Tok::S(s) => Some(Value::KStr(b.string(s))),
            Tok::C(c) => Some(Value::Func(match c {
                b'a' => 1,
                b'd' => 2,
                _ => 3,
            })),
            Tok::T(items) => {
                table_code(&mut b, &mut code, items, slots);
                slots += 1;
                None
            }
            Tok::Err => None,
        });
    }
    b.nslots = slots.max(1);
    code.push(ins(op::RETURN, 0, 1, 0));
    b.func(FuncSpec { nparams: 0, nregs: 60, code, lines: vec![] });
    for (k, desc) in [(1u8, 0u8), (2, 1)] {
        let (x, y) = if desc == 0 { (0, 1) } else { (1, 0) };
        let _ = k;
        b.func(FuncSpec {
            nparams: 2,
            nregs: 4,
            code: vec![
                ins(op::LT, 1, x, y),
                ins(op::LOADBOOL, 2, 1, 1),
                ins(op::LOADBOOL, 2, 0, 0),
                ins(op::RETURN, 2, 2, 0),
            ],
            lines: vec![],
        });
    }
    b.func(FuncSpec {
        nparams: 2,
        nregs: 4,
        code: vec![
            ins_bx(op::GETNAT, 2, err_import),
            ins_bx(op::LOADI, 3, 1),
            ins(op::CALL, 2, 2, 1),
            ins(op::RETURN, 0, 1, 0),
        ],
        lines: vec![],
    });
    (b.build(), vals)
}

fn table_code(b: &mut Builder, code: &mut Vec<u32>, items: &[Tok], slot: u16) {
    code.push(ins(op::NEWTABLE, 0, 0, 0));
    for (c, chunk) in items.chunks(50).enumerate() {
        for (j, it) in chunk.iter().enumerate() {
            let r = (1 + j) as u8;
            code.push(match it {
                Tok::Nil => ins(op::LOADNIL, r, 0, 0),
                Tok::B(v) => ins(op::LOADBOOL, r, *v as u8, 0),
                Tok::I(v) => ins_bx(op::LOADK, r, b.int(*v)),
                Tok::F(v) => ins_bx(op::LOADK, r, b.float(f32::from_bits(*v))),
                Tok::S(s) => ins_bx(op::LOADK, r, b.string(s)),
                Tok::T(_) => ins(op::NEWTABLE, r, 0, 0),
                _ => panic!("bad element"),
            });
        }
        code.push(ins(op::SETLIST, 0, chunk.len() as u8, c as u8));
    }
    code.push(ins_bx(op::SETSLOT, 0, slot));
}

fn to_tok(vm: &Vm, v: Value) -> Tok {
    match v {
        Value::Nil => Tok::Nil,
        Value::Bool(x) => Tok::B(x),
        Value::Int(x) => Tok::I(x),
        Value::Float(x) => Tok::F(x.to_bits()),
        Value::KStr(_) | Value::HStr(_) => Tok::S(vm.bytes(v).unwrap().to_vec()),
        _ => panic!("unexpected result {:?}", v),
    }
}

/// run one case; Err(code) when the call failed
fn run_case(name: &str, args: &[Tok]) -> Result<Vec<Tok>, Error> {
    let (img, vals) = build(args);
    let mut rig = Rig::new(600, 16, 65536);
    let lim = Limits { steps: 5_000_000, depth: 16, str_max: 4000 };
    let mut vm = Vm::new(&img, rig.mem(), lim, &NoHost).unwrap();
    vm.start(&mut NoHost).unwrap();
    let mut slot = 0;
    let argv: Vec<Value> = vals
        .iter()
        .map(|v| match v {
            Some(v) => *v,
            None => {
                slot += 1;
                vm.slot(slot - 1)
            }
        })
        .collect();
    let id = lua32::builtins::lookup(name.as_bytes()).unwrap();
    let n = vm.call(&mut NoHost, Value::Builtin(id), &argv).map_err(|f| f.code)?;
    let mut res: Vec<Tok> = (0..n).map(|i| to_tok(&vm, vm.result(i))).collect();
    if let Some(Tok::T(items)) = args.first() {
        if !has_holes(items) {
            let unpack = lua32::builtins::lookup(b"table.unpack").unwrap();
            let n = vm.call(&mut NoHost, Value::Builtin(unpack), &[argv[0]]).map_err(|f| f.code)?;
            res.push(Tok::T((0..n).map(|i| to_tok(&vm, vm.result(i))).collect()));
        }
    }
    Ok(res)
}

fn ulps(a: u32, b: u32) -> u64 {
    let key = |x: u32| if x & 0x8000_0000 != 0 { 0x8000_0000u64 - (x & 0x7fff_ffff) as u64 } else { 0x8000_0000u64 + x as u64 };
    key(a).abs_diff(key(b))
}

fn tok_eq(a: &Tok, b: &Tok, tol: bool) -> bool {
    match (a, b) {
        (Tok::Nil, Tok::Nil) => true,
        (Tok::B(x), Tok::B(y)) => x == y,
        (Tok::I(x), Tok::I(y)) => x == y,
        (Tok::S(x), Tok::S(y)) => x == y,
        (Tok::F(x), Tok::F(y)) => {
            let (fx, fy) = (f32::from_bits(*x), f32::from_bits(*y));
            if fx.is_nan() || fy.is_nan() {
                fx.is_nan() && fy.is_nan()
            } else if tol {
                fx == fy || ulps(*x, *y) <= 1
            } else {
                x == y
            }
        }
        (Tok::T(x), Tok::T(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| tok_eq(p, q, tol)),
        _ => false,
    }
}

const TOLERANT: [&str; 6] = ["math.sin", "math.cos", "math.tan", "math.exp", "math.log", "math.sqrt"];

#[test]
fn library_against_real_lua() {
    let data = std::fs::read_to_string("tests/data/lib.txt").expect("tests/data/lib.txt");
    let (mut n, mut errors) = (0, 0);
    let mut bad: Vec<String> = Vec::new();
    for line in data.lines() {
        let p: Vec<&str> = line.split('\t').collect();
        let (name, args, want) = (p[0], parse_list(p[1]), parse_list(p[2]));
        n += 1;
        let got = run_case(name, &args);
        let ok = match (&got, want.as_slice()) {
            (Err(e), [Tok::Err]) => {
                errors += 1;
                matches!(e, Error::Args | Error::Compare | Error::User)
            }
            (Ok(g), w) => g.len() == w.len() && g.iter().zip(w).all(|(a, b)| tok_eq(a, b, TOLERANT.contains(&name))),
            _ => false,
        };
        if !ok {
            bad.push(format!("{}\n    got  {:?}\n    want {:?}", line, got, want));
        }
    }
    assert!(n > 5000 && errors > 400, "cases {} errors {}", n, errors);
    assert!(bad.is_empty(), "{} of {} cases differ; first ones:\n{}", bad.len(), n, bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
}

fn s(x: &str) -> Tok {
    Tok::S(x.as_bytes().to_vec())
}

fn code_of(name: &str, args: &[Tok]) -> Error {
    run_case(name, args).unwrap_err()
}

#[test]
fn deliberate_differences_from_lua() {
    // find is plain only: the fourth argument must be true
    assert_eq!(code_of("string.find", &[s("abc"), s("b")]), Error::Args);
    assert_eq!(code_of("string.find", &[s("abc"), s("b"), Tok::I(1)]), Error::Args);
    assert_eq!(code_of("string.find", &[s("abc"), s("b"), Tok::I(1), Tok::B(false)]), Error::Args);
    assert!(run_case("string.find", &[s("abc"), s("b"), Tok::I(1), Tok::B(true)]).is_ok());
    // format: no %a %A %q %p
    for f in ["%a", "%A", "%q", "%p", "%F", "%n", "%z"] {
        assert_eq!(code_of("string.format", &[s(f), Tok::I(1)]), Error::Args, "{}", f);
    }
}

#[test]
fn string_limits() {
    // str_max is 4000 in run_case
    assert_eq!(code_of("string.rep", &[s("abcd"), Tok::I(1001)]), Error::StrTooLong);
    assert!(run_case("string.rep", &[s("abcd"), Tok::I(1000)]).is_ok());
    assert_eq!(code_of("string.rep", &[s("abcd"), Tok::I(i32::MAX), s(",")]), Error::StrTooLong);
    assert_eq!(run_case("string.rep", &[s(""), Tok::I(i32::MAX)]).unwrap().len(), 1);
    // a format result that is too long
    let long = s(&"%99s".repeat(41));
    let mut args = vec![long];
    args.extend((0..41).map(|_| s("a")));
    assert_eq!(code_of("string.format", &args), Error::StrTooLong);
    // table.concat too
    let items = Tok::T((0..41).map(|_| s(&"x".repeat(99))).collect());
    assert_eq!(code_of("table.concat", &[items]), Error::StrTooLong);
}

#[test]
fn unpack_and_byte_need_room() {
    let t = Tok::T(vec![Tok::I(1), Tok::I(2)]);
    // 1 .. 1000000 does not fit on the stack
    assert_eq!(code_of("table.unpack", &[t, Tok::I(1), Tok::I(1_000_000)]), Error::Stack);
    assert_eq!(code_of("string.byte", &[s(&"x".repeat(3000)), Tok::I(1), Tok::I(3000)]), Error::Stack);
}

fn run_text(text: &str, heap: usize, steps: u32) -> Result<Vec<O>, Fault> {
    let mut rig = Rig::new(256, 16, heap);
    run_lim(text, &mut rig, Limits { steps, depth: 16, str_max: 1000 })
}

#[test]
fn sort_with_a_comparator_that_allocates() {
    // 150 strings "k<n>" built at run time, sorted with a comparator that makes garbage; the
    // heap is small, so the collector runs inside the comparator while the sort holds the data.
    // the result: the number of neighbours out of order (must be 0) and the first element
    let main = ".func 0 20\nNEWTABLE 0 0 0\nLOADI 3 1\nLOADI 4 150\nLOADI 5 1\nFORPREP 3 :d1\nb1:\nLOADK 8 \"k\"\nLOADI 9 37\nMUL 9 6 9\nLOADI 10 151\nMOD 9 9 10\nCONCAT 2 8 9\nSETTABLE 0 6 2\nFORLOOP 3 :b1\nd1:\n\
GETNAT 3 @table.sort\nMOVE 4 0\nGETFUNC 5 1\nCALL 3 3 1\n\
LOADI 11 0\nLOADI 3 2\nLOADI 4 150\nLOADI 5 1\nFORPREP 3 :d2\nb2:\nLOADI 9 1\nSUB 9 6 9\nGETTABLE 7 0 9\nGETTABLE 8 0 6\nLT 0 8 7\nJMP :ok\nLOADI 9 1\nADD 11 11 9\nok:\nFORLOOP 3 :b2\nd2:\nLOADI 9 1\nGETTABLE 12 0 9\nRETURN 11 3\n\
.func 2 6\nCONCAT 2 0 1\nCONCAT 3 2 2\nCONCAT 4 3 3\nLT 1 0 1\nLOADBOOL 5 1 1\nLOADBOOL 5 0 0\nRETURN 5 2";
    let r = run_text(main, 12000, 2_000_000).unwrap();
    assert_eq!(r[0], O::I(0));
    assert_eq!(r[1], O::S("k1".to_string()));
}

#[test]
fn sort_steps_are_charged() {
    let main = "NEWTABLE 0 0 0\nLOADI 1 5\nLOADI 2 3\nLOADI 3 9\nSETLIST 0 3 0\nGETNAT 3 @table.sort\nMOVE 4 0\nCALL 3 2 1\nRETURN 0 1";
    assert!(run_text(main, 4096, 1000).is_ok());
    assert_eq!(run_text(main, 4096, 10).unwrap_err().code, Error::Steps);
}

#[test]
fn string_method_calls_use_the_library() {
    // ("abc"):upper() and ("a,b"):rep(2) through SELF
    let t2 = "LOADK 0 \"abc\"\nSELF 1 0 \"upper\"\nCALL 1 2 2\nLOADK 3 \"ab\"\nSELF 4 3 \"rep\"\nLOADI 6 2\nCALL 4 3 2\nLOADK 6 \"Hi\"\nSELF 7 6 \"len\"\nCALL 7 2 2\nRETURN 1 8";
    let r = run_text(t2, 4096, 1000).unwrap();
    assert_eq!(r[0], O::S("ABC".to_string()));
    assert_eq!(r[3], O::S("abab".to_string()));
    assert_eq!(r[6], O::I(2));
}
