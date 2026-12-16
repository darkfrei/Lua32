// the translator must never panic, and what it accepts must load: random bytes, random token
// soups, mutated test programs, small work areas. an accepted image goes through the loader
// (every import resolves here) and runs a few steps.
mod common;
use common::*;
use lua32::{compile, Ctx, Error, Host, Limits, Value, Vm};
use std::path::Path;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

struct AnyHost;
impl Host for AnyHost {
    fn lookup(&self, _: &[u8]) -> Option<u16> {
        Some(0)
    }
    fn call(&mut self, _: u16, cx: &mut Ctx) -> Result<(), Error> {
        cx.ret(Value::Int(1))
    }
}

/// translate; when it works the image must load and run without a panic
fn check(src: &[u8], work: usize) -> bool {
    let mut w = vec![0u8; work];
    let mut out = vec![0u8; 32 * 1024];
    let Ok(n) = compile(src, b"f.lua", &mut w, &mut out) else { return false };
    let mut rig = Rig::new(512, 40, 8192);
    let lim = Limits { steps: 3000, depth: 30, str_max: 500 };
    let mut host = AnyHost;
    match Vm::new(&out[..n], rig.mem(), lim, &host) {
        Ok(mut vm) => {
            let _ = vm.start(&mut host);
        }
        Err(f) => panic!("accepted image does not load: {:?} for {:?}", f, String::from_utf8_lossy(src)),
    }
    true
}

const WORDS: &[&str] = &[
    "local", "function", "end", "if", "then", "else", "elseif", "while", "do", "for", "in", "repeat", "until",
    "return", "break", "and", "or", "not", "nil", "true", "false", "x", "y", "t", "f", "pairs", "ipairs", "math",
    "math.floor", "string.format", "print", "(", ")", "{", "}", "[", "]", ",", ";", ":", ".", "..", "...", "=", "==",
    "~=", "<", "<=", ">", ">=", "+", "-", "*", "/", "//", "%", "^", "#", "&", "|", "~", "<<", ">>", "1", "2.5",
    "0x10", "\"s\"", "'q'", "[[l]]", "goto", "::", "<const>", "\n", "-- c\n", "10", "3e2",
];

fn programs() -> Vec<Vec<u8>> {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/progs");
    let mut v: Vec<Vec<u8>> = std::fs::read_dir(d)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|x| x == "lua"))
        .map(|e| std::fs::read(e.path()).unwrap())
        .collect();
    v.sort();
    v
}

#[test]
fn random_bytes() {
    let mut r = Rng(0x1234_5678_9abc_def1);
    for _ in 0..6000 {
        let n = r.below(120);
        let src: Vec<u8> = (0..n).map(|_| r.next() as u8).collect();
        check(&src, 4096);
    }
}

#[test]
fn random_token_soup() {
    let mut r = Rng(0x0bad_cafe_f00d_1234);
    let mut accepted = 0;
    for _ in 0..8000 {
        let n = 1 + r.below(40);
        let mut s = String::new();
        for _ in 0..n {
            s.push_str(WORDS[r.below(WORDS.len())]);
            s.push(' ');
        }
        accepted += check(s.as_bytes(), 1 << 14) as usize;
    }
    assert!(accepted > 0);
}

#[test]
fn mutated_programs() {
    let progs = programs();
    let mut r = Rng(0xfeed_beef_0123_4567);
    let mut accepted = 0;
    for i in 0..8000 {
        let mut src = progs[i % progs.len()].clone();
        for _ in 0..1 + r.below(4) {
            if src.is_empty() {
                break;
            }
            let at = r.below(src.len());
            match r.below(5) {
                0 => src[at] = r.next() as u8,
                1 => {
                    src.remove(at);
                }
                2 => {
                    let set = b" \n(){}[]=,.;\"'+-*/";
                    src.insert(at, set[r.below(set.len())])
                },
                3 => src.truncate(at),
                _ => {
                    let w = WORDS[r.below(WORDS.len())];
                    src.splice(at..at, w.bytes());
                }
            }
        }
        accepted += check(&src, 1 << 15) as usize;
    }
    assert!(accepted > 100, "{}", accepted);
}

#[test]
fn small_work_areas_never_panic() {
    let progs = programs();
    let mut r = Rng(0x5555_aaaa_1111_2222);
    for i in 0..1200 {
        let p = &progs[i % progs.len()];
        let work = 500 + r.below(6000);
        check(p, work);
    }
    // the exact smallest area that works for a small program is found by growing it
    let src = b"local a = 1 print(a + 2)";
    let mut ok = 0;
    for w in 0..3000 {
        ok += check(src, w) as usize;
    }
    assert!(ok > 2000);
}
