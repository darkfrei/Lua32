// require between modules at the machine level (images made with the assembler)
mod common;
use common::*;
use lua32::asm::asm;
use lua32::*;

struct H {
    runs: u32,
}
impl Host for H {
    fn lookup(&self, _: &[u8]) -> Option<u16> {
        None
    }
    fn call(&mut self, _: u16, _: &mut Ctx) -> Result<(), Error> {
        Err(Error::Call)
    }
    fn module(&mut self, name: &[u8], out: &mut [u8]) -> Result<usize, Error> {
        self.runs += 1;
        let img = match name {
            // returns a new table with field x = "hi" and counts runs in its own slot
            b"m" => asm(".slots 2\n.func 0 6\nNEWTABLE 0 0 0\nLOADK 1 \"hi\"\nSETFIELD 0 \"x\" 1\nLOADI 2 7\nSETSLOT 2 1\nGETSLOT 3 1\nRETURN 0 2"),
            b"nilmod" => asm(".func 0 2\nRETURN 0 1"),
            b"cyc" => asm(".func 0 4\nGETNAT 0 @require\nLOADK 1 \"cyc\"\nCALL 0 2 2\nRETURN 0 2"),
            b"bad" => vec![1, 2, 3],
            _ => return Err(Error::ModuleMissing),
        };
        out.get_mut(..img.len()).ok_or(Error::ModuleLimit)?.copy_from_slice(&img);
        Ok(img.len())
    }
}

fn run_main(main: &str, host: &mut H) -> (Result<usize, Fault>, Vec<O>, Vec<u8>) {
    let img = asm(main);
    let mut rig = Rig::new(256, 32, 16384);
    let mut arena = vec![0u8; 4096];
    let mut vm = Vm::with_modules(&img, rig.mem(), LIM, host, &mut arena, 16).unwrap();
    let r = vm.start(host);
    let n = *r.as_ref().unwrap_or(&0);
    let o = results(&vm, n);
    let ev = vm.bytes(vm.error_value()).map(|b| b.to_vec()).unwrap_or_default();
    (r, o, ev)
}

const REQ2: &str = ".func 0 8\nGETNAT 0 @require\nLOADK 1 \"m\"\nCALL 0 2 2\nGETNAT 1 @require\nLOADK 2 \"m\"\nCALL 1 2 2\nEQ 1 0 1\nJMP :same\nLOADI 2 0\nRETURN 2 2\nsame:\nGETFIELD 3 0 \"x\"\nRETURN 3 2";

#[test]
fn require_runs_once_and_returns_the_same_table() {
    let mut h = H { runs: 0 };
    let (r, o, _) = run_main(REQ2, &mut h);
    assert!(r.is_ok(), "{:?}", r);
    assert_eq!(o, vec![s("hi")]);
    assert_eq!(h.runs, 1);
}

#[test]
fn nil_result_becomes_true() {
    let (_, o, _) = run_main(".func 0 4\nGETNAT 0 @require\nLOADK 1 \"nilmod\"\nCALL 0 2 2\nRETURN 0 2", &mut H { runs: 0 });
    assert_eq!(o, vec![O::B(true)]);
}

#[test]
fn missing_cycle_and_bad_modules() {
    let t = |n: &str| format!(".func 0 4\nGETNAT 0 @require\nLOADK 1 \"{}\"\nCALL 0 2 2\nRETURN 0 2", n);
    for (n, e) in [("nope", Error::ModuleMissing), ("cyc", Error::ModuleCycle), ("bad", Error::ModuleLoad)] {
        let (r, _, ev) = run_main(&t(n), &mut H { runs: 0 });
        assert_eq!(r.unwrap_err().code, e, "{}", n);
        assert_eq!(ev, n.as_bytes());
    }
}

#[test]
fn no_arena_means_limit() {
    let img = asm(".func 0 4\nGETNAT 0 @require\nLOADK 1 \"m\"\nCALL 0 2 2\nRETURN 0 2");
    let mut rig = Rig::std();
    let mut h = H { runs: 0 };
    let mut vm = Vm::new(&img, rig.mem(), LIM, &h).unwrap();
    assert_eq!(vm.start(&mut h).unwrap_err().code, Error::ModuleLimit);
}

struct Fuzz(Vec<u8>);
impl Host for Fuzz {
    fn lookup(&self, _: &[u8]) -> Option<u16> {
        None
    }
    fn call(&mut self, _: u16, _: &mut Ctx) -> Result<(), Error> {
        Err(Error::Call)
    }
    fn module(&mut self, _: &[u8], out: &mut [u8]) -> Result<usize, Error> {
        let n = self.0.len().min(out.len());
        out[..n].copy_from_slice(&self.0[..n]);
        Ok(n)
    }
}

#[test]
fn broken_module_images_never_panic() {
    let good = asm(".slots 2\n.func 0 6\nNEWTABLE 0 0 0\nLOADK 1 \"hi\"\nSETFIELD 0 \"x\" 1\nLOADI 2 7\nSETSLOT 2 1\nRETURN 0 2");
    let main = asm(".func 0 8\nGETNAT 0 @require\nLOADK 1 \"m\"\nCALL 0 2 2\nGETNAT 1 @require\nLOADK 2 \"m\"\nCALL 1 2 2\nRETURN 0 3");
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut loaded = 0;
    for i in 0..4000 {
        let mut img = good.clone();
        for _ in 0..1 + i % 3 {
            let at = (next() % img.len() as u64) as usize;
            img[at] = next() as u8;
        }
        if i % 7 == 0 {
            img.truncate((next() % img.len() as u64) as usize);
        }
        let mut host = Fuzz(img);
        let mut rig = Rig::new(256, 32, 16384);
        let mut arena = vec![0u8; 2048];
        let mut vm = Vm::with_modules(&main, rig.mem(), LIM, &host, &mut arena, 8).unwrap();
        if vm.start(&mut host).is_ok() {
            loaded += 1;
        }
    }
    assert!(loaded > 100, "{}", loaded);
}
