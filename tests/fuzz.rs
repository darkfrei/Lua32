mod common;
use common::*;
use lua32::asm::asm;
use lua32::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

struct Rng(u32);
impl Rng {
    fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() as usize) % n.max(1)
    }
}

fn seeds() -> Vec<Vec<u8>> {
    let texts = [
        "LOADI 0 5\nRETURN 0 2",
        ".func 0 4\nGETFUNC 0 1\nLOADI 1 12\nCALL 0 2 2\nRETURN 0 2\n\
         .func 1 6\nLOADI 1 2\nLT 0 0 1\nJMP :rec\nRETURN 0 2\nrec:\nGETFUNC 2 1\nLOADI 3 1\nSUB 3 0 3\nCALL 2 2 2\n\
         GETFUNC 3 1\nLOADI 4 2\nSUB 4 0 4\nCALL 3 2 2\nADD 2 2 3\nRETURN 2 2",
        "NEWTABLE 0 0 0\nLOADI 1 1\nLOADI 2 40\nLOADI 3 1\nFORPREP 1 :d\nb:\nMUL 5 4 4\nSETTABLE 0 4 5\nFORLOOP 1 :b\nd:\nLEN 6 0\nRETURN 6 2",
        "NEWTABLE 0 0 2\nLOADI 1 1\nSETFIELD 0 \"x\" 1\nSETFIELD 0 \"y\" 1\nLOADI 2 3\nSETLIST 0 2 0\nMOVE 5 0\nLOADI 6 0\nloop:\nPAIRS 5 :done\nJMP :loop\ndone:\nRETURN 0 2",
        "LOADK 0 \"\"\nLOADK 1 \"xy\"\nLOADI 2 1\nLOADI 3 50\nLOADI 4 1\nFORPREP 2 :d\nb:\nCONCAT 0 0 1\nFORLOOP 2 :b\nd:\nSELF 7 0 \"test_len\"\nCALL 7 2 2\nRETURN 7 2",
        "GETNAT 0 @test.apply\nGETFUNC 1 1\nLOADI 2 20\nCALL 0 3 2\nGETNAT 1 @tostring\nMOVE 2 0\nCALL 1 2 2\nRETURN 1 2\n.func 1 4\nADD 1 0 0\nRETURN 1 2",
        "NEWTABLE 0 3 0\nLOADI 1 1\nLOADI 2 2\nSETLIST 0 2 0\nMOVE 5 0\nLOADI 6 0\nl:\nIPAIRS 5 :e\nJMP :l\ne:\nGETNAT 1 @test.table\nLOADI 2 9\nCALL 1 2 2\nRETURN 1 2",
        "GETNAT 0 @assert\nLOADBOOL 1 0 0\nLOADK 2 \"boom\"\nCALL 0 3 1\nRETURN 0 1",
        "GETNAT 0 @string.format\nLOADK 1 \"%5.2f|%-3d|%s|%x\"\nLOADK 2 1.5\nLOADI 3 7\nLOADK 4 \"x\"\nLOADI 5 255\nCALL 0 6 2\nGETNAT 1 @string.rep\nMOVE 2 0\nLOADI 3 3\nLOADK 4 \",\"\nCALL 1 4 2\nGETNAT 2 @string.sub\nMOVE 3 1\nLOADI 4 -5\nCALL 2 3 2\nGETNAT 3 @string.find\nMOVE 4 1\nLOADK 5 \"x\"\nLOADI 6 1\nLOADBOOL 7 1 0\nCALL 3 5 3\nRETURN 0 5",
        "NEWTABLE 0 0 0\nLOADI 1 5\nLOADI 2 3\nLOADI 3 8\nLOADI 4 1\nSETLIST 0 4 0\nGETNAT 5 @table.insert\nMOVE 6 0\nLOADI 7 2\nLOADI 8 9\nCALL 5 4 1\nGETNAT 5 @table.remove\nMOVE 6 0\nLOADI 7 1\nCALL 5 3 2\nGETNAT 6 @table.concat\nMOVE 7 0\nLOADK 8 \"-\"\nCALL 6 3 2\nGETNAT 7 @table.unpack\nMOVE 8 0\nCALL 7 2 0\nGETNAT 3 @table.sort\nMOVE 4 0\nCALL 3 2 1\nGETNAT 3 @string.byte\nLOADK 4 \"abc\"\nLOADI 5 1\nLOADI 6 3\nCALL 3 4 0\nGETNAT 3 @math.floor\nLOADK 4 2.5\nCALL 3 2 2\nGETNAT 3 @math.log\nLOADI 4 8\nLOADI 5 2\nCALL 3 3 2\nRETURN 5 1",
        "LOADK 0 1.5\nLOADI 1 0\nIDIV 2 0 1\nMOD 3 0 0\nPOW 4 0 0\nBNOT 5 0\nRETURN 2 4",
    ];
    texts.iter().map(|t| asm(t)).collect()
}

#[test]
fn seeds_load_and_mostly_run() {
    let mut ok = 0;
    for s in seeds() {
        let mut rig = Rig::new(256, 16, 8192);
        let r = run_with(&s, &mut rig, LIM, &mut NoHost);
        if r.is_ok() {
            ok += 1;
        }
    }
    // all but the deliberate failures (assert) run
    assert!(ok >= 9, "{}", ok);
}

fn run_case(bytes: &[u8], rig: &mut Rig, r: &mut Rng) {
    let lim = Limits { steps: 3000, depth: 8, str_max: 300 };
    let Ok(mut vm) = Vm::new(bytes, rig.mem(), lim, &NoHost) else { return };
    let _ = vm.start(&mut NoHost);
    vm.collect().ok();
    let f = match r.below(4) {
        0 => Value::Func(r.below(6) as u16),
        1 => Value::Builtin(r.below(20) as u16),
        2 => Value::Table(r.below(40) as u16),
        _ => Value::HStr(r.below(40) as u16),
    };
    let args = [Value::Int(r.next() as i32), Value::Table(r.below(10) as u16), Value::KStr(r.below(5) as u16)];
    let _ = vm.call(&mut NoHost, f, &args[..r.below(4)]);
    let _ = vm.error_value();
    let _ = vm.bytes(vm.result(0));
    vm.collect().ok();
    vm.heap().check().ok();
}

fn guarded(i: usize, bytes: &[u8], rig: &mut Rig, r: &mut Rng) {
    let res = catch_unwind(AssertUnwindSafe(|| run_case(bytes, rig, r)));
    if res.is_err() {
        panic!("panic in case {} with image {:?}", i, bytes);
    }
}

fn word_at(img: &[u8], f: u16, pc: usize) -> Option<usize> {
    let im = Image::load(img, &mut |n| builtins::lookup(n), &mut [0; 64]).ok()?;
    let fi = im.func(f)?;
    if pc < fi.ncode {
        Some(fi.code + 4 * pc)
    } else {
        None
    }
}

#[test]
fn random_bytes_never_panic() {
    let mut r = Rng(0x1234_5678);
    let mut rig = Rig::new(64, 8, 2048);
    for i in 0..20_000 {
        let n = r.below(300);
        let mut b: Vec<u8> = (0..n).map(|_| r.next() as u8).collect();
        if r.below(2) == 0 && b.len() >= 24 {
            b[..4].copy_from_slice(b"L32B");
            b[4] = 1;
            b[5] = 0;
            let n = b.len() as u32;
            b[16..20].copy_from_slice(&n.to_le_bytes());
            b[20..24].copy_from_slice(&[0, 0, 0, 0]);
        }
        guarded(i, &b, &mut rig, &mut r);
    }
}

#[test]
fn byte_flips_of_valid_images_never_panic() {
    let seeds = seeds();
    let mut r = Rng(0x9e37_79b9);
    let mut rig = Rig::new(64, 8, 2048);
    let mut loaded = 0;
    for i in 0..30_000 {
        let mut b = seeds[r.below(seeds.len())].clone();
        for _ in 0..1 + r.below(3) {
            let at = r.below(b.len());
            match r.below(3) {
                0 => b[at] ^= 1 << r.below(8),
                1 => b[at] = r.next() as u8,
                _ => b[at] = b[at].wrapping_add(1),
            }
        }
        let mut rig2 = Rig::new(64, 8, 2048);
        std::mem::swap(&mut rig, &mut rig2);
        guarded(i, &b, &mut rig, &mut r);
        if Vm::new(&b, rig.mem(), LIM, &NoHost).is_ok() {
            loaded += 1;
        }
    }
    // some of the changed images are still valid and run
    assert!(loaded > 100, "only {} images loaded", loaded);
}

#[test]
fn changed_instructions_never_panic() {
    let seeds = seeds();
    let mut r = Rng(0xdead_beef);
    let mut rig = Rig::new(64, 8, 2048);
    let mut loaded = 0;
    for i in 0..40_000 {
        let mut b = seeds[r.below(seeds.len())].clone();
        let nf = u16::from_le_bytes([b[6], b[7]]) as usize;
        for _ in 0..1 + r.below(2) {
            let Some(at) = word_at(&b, r.below(nf) as u16, r.below(40)) else { continue };
            let mut w = u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
            match r.below(4) {
                0 => w = r.next(),
                1 => w ^= 1 << r.below(32),
                2 => w = (w & 0xff) | (r.next() & 0x0f0f_0f00),
                _ => w = (r.below(45) as u32) | (r.next() & 0x0303_0300),
            }
            b[at..at + 4].copy_from_slice(&w.to_le_bytes());
        }
        guarded(i, &b, &mut rig, &mut r);
        if Vm::new(&b, rig.mem(), LIM, &NoHost).is_ok() {
            loaded += 1;
        }
    }
    assert!(loaded > 1000, "only {} images loaded", loaded);
}
