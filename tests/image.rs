mod common;
use common::*;
use lua32::asm::{ins, ins_bx, ins_sbx, Builder, FuncSpec};
use lua32::op::*;
use lua32::*;

const RET: u32 = RETURN as u32; // only for readability below

/// a valid image: nslots 2, consts: 0 int, 1 string "s", 2 float; import 0 "type"; two functions
fn base_with(code: Vec<u32>, nregs: u8) -> Vec<u8> {
    let mut b = Builder::new();
    b.nslots = 2;
    b.int(5);
    b.string(b"s");
    b.float(1.5);
    b.import("type");
    b.func(FuncSpec { nparams: 0, nregs, code, lines: vec![(0, 1)] });
    b.func(FuncSpec { nparams: 1, nregs: 4, code: vec![ins(RETURN, 0, 1, 0)], lines: vec![] });
    b.build()
}

fn base() -> Vec<u8> {
    base_with(vec![ins_bx(LOADI, 0, 1), ins(RETURN, 0, 2, 0)], 4)
}

fn load_err(img: &[u8]) -> Fault {
    let mut rig = Rig::std();
    match Vm::new(img, rig.mem(), LIM, &NoHost) {
        Ok(_) => panic!("image was accepted"),
        Err(f) => f,
    }
}

fn load_ok(img: &[u8]) {
    let mut rig = Rig::std();
    if let Err(f) = Vm::new(img, rig.mem(), LIM, &NoHost) {
        panic!("image was refused: {:?}", f);
    }
}

fn set16(img: &mut [u8], at: usize, v: u16) {
    img[at..at + 2].copy_from_slice(&v.to_le_bytes());
}

fn set32(img: &mut [u8], at: usize, v: u32) {
    img[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

// the layout of base(): header 24, const index 24..36, import index 36..40, function table 40
const F0: usize = 40;

#[test]
fn the_base_image_loads() {
    load_ok(&base());
    assert_eq!(RET, RETURN as u32);
}

#[test]
fn every_prefix_is_refused() {
    let img = base();
    for n in 0..img.len() {
        assert_eq!(load_err(&img[..n]).code, Error::BadImage, "prefix {}", n);
    }
    let mut longer = img.clone();
    longer.push(0);
    assert_eq!(load_err(&longer).code, Error::BadImage);
}

type Patch = Box<dyn Fn(&mut Vec<u8>)>;

#[test]
fn bad_image_cases() {
    let cases: Vec<(&str, Patch)> = vec![
        ("magic", Box::new(|b| b[0] = b'X')),
        ("version", Box::new(|b| b[4] = 2)),
        ("flags", Box::new(|b| b[5] = 1)),
        ("size smaller", Box::new(|b| { let n = b.len() as u32 - 1; set32(b, 16, n) })),
        ("size bigger", Box::new(|b| { let n = b.len() as u32 + 1; set32(b, 16, n) })),
        ("reserved", Box::new(|b| set32(b, 20, 1))),
        ("no functions", Box::new(|b| set16(b, 6, 0))),
        ("too many functions", Box::new(|b| set16(b, 6, 60000))),
        ("too many consts", Box::new(|b| set16(b, 8, 60000))),
        ("too many imports", Box::new(|b| set16(b, 10, 65))),
        ("name out of range", Box::new(|b| set16(b, 14, 3))),
        ("name not a string", Box::new(|b| set16(b, 14, 0))),
        ("const offset huge", Box::new(|b| set32(b, 24, 0xffff_fff0))),
        ("const offset in header", Box::new(|b| set32(b, 24, 4))),
        ("const offset past end", Box::new(|b| { let n = b.len() as u32; set32(b, 24, n) })),
        ("import offset in header", Box::new(|b| set32(b, 36, 8))),
        ("import offset huge", Box::new(|b| set32(b, 36, 0xffff_ffff))),
        ("func nregs", Box::new(|b| b[F0 + 1] = 251)),
        ("func nparams", Box::new(|b| b[F0] = 5)),
        ("code unaligned", Box::new(|b| { let c = u32::from_le_bytes([b[F0 + 4], b[F0 + 5], b[F0 + 6], b[F0 + 7]]); set32(b, F0 + 4, c + 2) })),
        ("code out of range", Box::new(|b| { let n = b.len() as u32; set32(b, F0 + 4, n) })),
        ("code too long", Box::new(|b| set32(b, F0 + 8, 1000))),
        ("code huge", Box::new(|b| set32(b, F0 + 8, 0xffff_ffff))),
        ("no code", Box::new(|b| set32(b, F0 + 8, 0))),
        ("code in the tables", Box::new(|b| set32(b, F0 + 4, 24))),
        ("lines out of range", Box::new(|b| { let n = b.len() as u32; set32(b, F0 + 12, n - 2) })),
        ("lines count huge", Box::new(|b| { let l = u32::from_le_bytes([b[F0 + 12], b[F0 + 13], b[F0 + 14], b[F0 + 15]]) as usize; set16(b, l, 60000) })),
        ("lines in the header", Box::new(|b| set32(b, F0 + 12, 8))),
    ];
    for (name, f) in cases {
        let mut img = base();
        f(&mut img);
        let e = load_err(&img);
        assert_eq!(e.code, Error::BadImage, "{}", name);
    }
}

#[test]
fn bad_constants() {
    // find the string constant "s": tag 2, len 1, byte 's'
    let img = base();
    let pos = img.windows(4).position(|w| w == [2, 1, 0, b's']).unwrap();
    let mut a = img.clone();
    a[pos] = 9;
    assert_eq!(load_err(&a).code, Error::BadImage);
    let mut a = img.clone();
    set16(&mut a, pos + 1, 5000);
    assert_eq!(load_err(&a).code, Error::BadImage);
    // an import name that runs past the end
    let ipos = img.windows(5).position(|w| w == [4, b't', b'y', b'p', b'e']).unwrap();
    let mut a = img.clone();
    a[ipos] = 250;
    assert_eq!(load_err(&a).code, Error::BadImage);
}

fn code_err(words: Vec<u32>) -> Fault {
    load_err(&base_with(words, 4))
}

fn bad(w: u32) {
    // the word first, then two returns: skips and jumps have somewhere to go
    let f = code_err(vec![w, ins(RETURN, 0, 1, 0), ins(RETURN, 0, 1, 0)]);
    assert_eq!((f.code, f.func, f.pc), (Error::BadCode, 0, 0), "word {:08x}", w);
}

fn good(w: u32) {
    load_ok(&base_with(vec![w, ins(RETURN, 0, 1, 0), ins(RETURN, 0, 1, 0)], 4));
}

#[test]
fn bad_code_cases() {
    // unknown opcodes
    for o in [45u8, 46, 100, 255] {
        bad(ins(o, 0, 0, 0));
    }
    // registers
    bad(ins(MOVE, 4, 0, 0));
    bad(ins(MOVE, 0, 4, 0));
    bad(ins_bx(LOADK, 4, 0));
    bad(ins_bx(LOADI, 4, 0));
    bad(ins(LOADNIL, 3, 1, 0));
    bad(ins(LOADBOOL, 4, 0, 0));
    bad(ins_bx(GETSLOT, 4, 0));
    bad(ins_bx(SETSLOT, 4, 0));
    bad(ins_bx(GETFUNC, 4, 0));
    bad(ins_bx(GETNAT, 4, 0));
    bad(ins(NEWTABLE, 4, 0, 0));
    for (a, b, c) in [(4, 0, 0), (0, 4, 0), (0, 0, 4)] {
        bad(ins(GETTABLE, a, b, c));
        bad(ins(SETTABLE, a, b, c));
        bad(ins(ADD, a, b, c));
        bad(ins(IDIV, a, b, c));
        bad(ins(SHR, a, b, c));
    }
    bad(ins(UNM, 4, 0, 0));
    bad(ins(BNOT, 0, 4, 0));
    bad(ins(NOT, 0, 4, 0));
    bad(ins(LEN, 4, 0, 0));
    bad(ins(CONCAT, 0, 0, 4));
    bad(ins(CONCAT, 4, 0, 0));
    bad(ins(CONCAT, 0, 2, 1));
    bad(ins(EQ, 0, 4, 0));
    bad(ins(LT, 0, 0, 4));
    bad(ins(LE, 0, 0, 4));
    bad(ins(TEST, 4, 0, 0));
    bad(ins(TESTSET, 4, 0, 0));
    bad(ins(TESTSET, 0, 4, 0));
    bad(ins(SETLIST, 3, 2, 0));
    bad(ins(SETLIST, 4, 0, 0));
    bad(ins(SELF, 3, 0, 1));
    bad(ins(CALL, 4, 1, 1));
    bad(ins(CALL, 2, 4, 1));
    bad(ins(CALL, 2, 1, 5));
    bad(ins(RETURN, 4, 1, 0));
    bad(ins(RETURN, 3, 3, 0));
    bad(ins(RETURN, 4, 0, 0));
    for o in [FORPREP, FORLOOP, IPAIRS, PAIRS] {
        bad(ins_bx(o, 1, 0));
    }
    // constants, slots, functions, imports
    bad(ins_bx(LOADK, 0, 3));
    bad(ins_bx(GETSLOT, 0, 2));
    bad(ins_bx(SETSLOT, 0, 2));
    bad(ins_bx(GETFUNC, 0, 2));
    bad(ins_bx(GETNAT, 0, 1));
    bad(ins(GETFIELD, 0, 0, 0)); // constant 0 is an integer
    bad(ins(GETFIELD, 0, 0, 3));
    bad(ins(SETFIELD, 0, 0, 0));
    bad(ins(SETFIELD, 0, 7, 0));
    bad(ins(SELF, 0, 0, 0));
    bad(ins(SELF, 0, 0, 2));
    // jumps
    bad(ins_sbx(JMP, 0, 5));
    bad(ins_sbx(JMP, 0, -2));
    bad(ins_sbx(JMP, 0, 2)); // exactly the end
    bad(ins_sbx(JMP, 0, i16::MIN));
    bad(ins_sbx(JMP, 0, i16::MAX));
    for o in [FORPREP, FORLOOP, IPAIRS, PAIRS] {
        bad(ins_sbx(o, 0, 9));
        bad(ins_sbx(o, 0, -9));
    }
    // the sanity of good words
    good(ins(MOVE, 3, 3, 0));
    good(ins(LOADNIL, 2, 1, 0));
    good(ins(GETFIELD, 0, 0, 1));
    good(ins(SETFIELD, 0, 1, 0));
    good(ins(SELF, 2, 0, 1));
    good(ins(CALL, 0, 4, 0));
    good(ins(CALL, 1, 3, 3));
    good(ins(RETURN, 2, 3, 0));
    good(ins_sbx(JMP, 0, 1));
    good(ins_sbx(JMP, 0, -1));
    good(ins_sbx(FORLOOP, 0, 1));
    good(ins_bx(IPAIRS, 0, 1));
    good(ins(LOADBOOL, 0, 1, 1));
    good(ins(EQ, 1, 0, 1));
}

#[test]
fn bad_code_shapes() {
    // the last instruction must be RETURN or JMP
    let f = code_err(vec![ins_bx(LOADI, 0, 1)]);
    assert_eq!((f.code, f.pc), (Error::BadCode, 0));
    let f = code_err(vec![ins(RETURN, 0, 1, 0), ins_bx(LOADI, 0, 1)]);
    assert_eq!((f.code, f.pc), (Error::BadCode, 1));
    load_ok(&base_with(vec![ins_sbx(JMP, 0, -1)], 4));
    // a skip must have a place to land
    let f = code_err(vec![ins(LOADBOOL, 0, 1, 1), ins(RETURN, 0, 1, 0)]);
    assert_eq!(f.code, Error::BadCode);
    let f = code_err(vec![ins(EQ, 0, 0, 0), ins(RETURN, 0, 1, 0)]);
    assert_eq!(f.code, Error::BadCode);
    let f = code_err(vec![ins(TEST, 0, 0, 0), ins(RETURN, 0, 1, 0)]);
    assert_eq!(f.code, Error::BadCode);
    // the second function is checked too
    let mut b = Builder::new();
    b.func(FuncSpec { nparams: 0, nregs: 2, code: vec![ins(RETURN, 0, 1, 0)], lines: vec![] });
    b.func(FuncSpec { nparams: 0, nregs: 2, code: vec![ins(MOVE, 2, 0, 0), ins(RETURN, 0, 1, 0)], lines: vec![] });
    let f = load_err(&b.build());
    assert_eq!((f.code, f.func, f.pc), (Error::BadCode, 1, 0));
}

#[test]
fn unknown_native_at_load() {
    let mut b = Builder::new();
    let i = b.import("no.such.thing");
    b.func(FuncSpec { nparams: 0, nregs: 2, code: vec![ins_bx(GETNAT, 0, i), ins(RETURN, 0, 1, 0)], lines: vec![] });
    assert_eq!(load_err(&b.build()).code, Error::UnknownNative);
}

#[test]
fn builder_dedups_and_loads_edge_images() {
    let mut b = Builder::new();
    assert_eq!(b.string(b"a"), b.string(b"a"));
    assert_ne!(b.string(b"a"), b.string(b"b"));
    assert_eq!(b.int(7), b.int(7));
    assert_eq!(b.float(1.5), b.float(1.5));
    assert_eq!(b.import("x.y"), b.import("x.y"));
    assert_ne!(b.int(1), b.float(1.0));
    // 250 registers, 64 imports, an empty string, a long string
    for n in 0..64 {
        b.import(&format!("lib.f{}", n));
    }
    b.string(b"");
    b.string(&vec![b'z'; 3000]);
    b.func(FuncSpec { nparams: 0, nregs: 250, code: vec![ins(RETURN, 0, 1, 0)], lines: vec![] });
    let img = b.build();
    // 65 imports: too many, and none of them resolves; the count check comes first
    assert_eq!(load_err(&img).code, Error::BadImage);
    let mut b = Builder::new();
    b.string(b"");
    b.string(&vec![b'z'; 3000]);
    b.func(FuncSpec { nparams: 0, nregs: 250, code: vec![ins(RETURN, 0, 1, 0)], lines: vec![] });
    let mut rig = Rig::new(400, 8, 1024);
    assert!(Vm::new(&b.build(), rig.mem(), LIM, &NoHost).is_ok());
}
