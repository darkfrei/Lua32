mod common;
use common::*;
use lua32::asm::asm;
use lua32::*;

fn i(v: i32) -> O {
    O::I(v)
}

fn lim(steps: u32, depth: u16, str_max: u16) -> Limits {
    Limits { steps, depth, str_max }
}

#[test]
fn steps_budget() {
    let t = "LOADI 0 1\nRETURN 0 2";
    assert_eq!(run_lim(t, &mut Rig::std(), lim(2, 8, 100)).unwrap(), vec![i(1)]);
    assert_eq!(run_lim(t, &mut Rig::std(), lim(1, 8, 100)).unwrap_err().code, Error::Steps);
    assert_eq!(run_lim(t, &mut Rig::std(), lim(0, 8, 100)).unwrap_err().code, Error::Steps);
    let f = run_lim("loop:\nJMP :loop", &mut Rig::std(), lim(1000, 8, 100)).unwrap_err();
    assert_eq!((f.code, f.func, f.pc), (Error::Steps, 0, 0));
}

#[test]
fn steps_are_per_call() {
    let img = asm("LOADI 0 1\nRETURN 0 2");
    let mut rig = Rig::std();
    let mut vm = Vm::new(&img, rig.mem(), lim(2, 8, 100), &NoHost).unwrap();
    for _ in 0..5 {
        assert_eq!(vm.start(&mut NoHost).unwrap(), 1);
    }
}

#[test]
fn builtins_charge_steps() {
    let t = "GETNAT 0 @test.charge\nLOADI 1 100\nCALL 0 2 1\nRETURN 0 1";
    assert_eq!(run_lim(t, &mut Rig::std(), lim(50, 8, 100)).unwrap_err().code, Error::Steps);
    assert!(run_lim(t, &mut Rig::std(), lim(150, 8, 100)).is_ok());
    // string.rep like work is charged by size: 16 bytes per step
    let t = "GETNAT 0 @test.rep\nLOADK 1 \"0123456789abcdef\"\nLOADI 2 50\nCALL 0 3 2\nRETURN 0 1";
    assert_eq!(run_lim(t, &mut Rig::std(), lim(40, 8, 2000)).unwrap_err().code, Error::Steps);
    assert!(run_lim(t, &mut Rig::std(), lim(100, 8, 2000)).is_ok());
}

const COUNT_DOWN: &str = ".func 0 4\nGETFUNC 0 1\nLOADI 1 %N%\nCALL 0 2 2\nRETURN 0 2\n\
.func 1 4\nLOADI 1 0\nEQ 0 0 1\nJMP :rec\nRETURN 0 2\nrec:\nGETFUNC 1 1\nLOADI 2 1\nSUB 2 0 2\nCALL 1 2 2\nRETURN 1 2";

#[test]
fn depth_limit() {
    // f(3): main + f(3) f(2) f(1) f(0) = 5 frames
    let t = COUNT_DOWN.replace("%N%", "3");
    assert_eq!(run_lim(&t, &mut Rig::std(), lim(1000, 5, 100)).unwrap(), vec![i(0)]);
    let f = run_lim(&t, &mut Rig::std(), lim(1000, 4, 100)).unwrap_err();
    assert_eq!(f.code, Error::Depth);
    // the frame array is a limit too
    let mut rig = Rig::new(256, 3, 1024);
    assert_eq!(run_lim(&t, &mut rig, lim(1000, 50, 100)).unwrap_err().code, Error::Depth);
    let mut rig = Rig::new(256, 5, 1024);
    assert!(run_lim(&t, &mut rig, lim(1000, 50, 100)).is_ok());
    // endless recursion
    let t = ".func 0 4\nGETFUNC 0 1\nCALL 0 1 1\nRETURN 0 1\n.func 0 4\nGETFUNC 0 1\nCALL 0 1 1\nRETURN 0 1";
    assert_eq!(run_lim(t, &mut Rig::std(), lim(100_000, 10, 100)).unwrap_err().code, Error::Depth);
}

#[test]
fn stack_limit() {
    // a function with more registers than the stack has room for
    let t = ".func 0 4\nGETFUNC 0 1\nCALL 0 1 1\nRETURN 0 1\n.func 0 100\nRETURN 0 1";
    let mut rig = Rig::new(30, 8, 1024);
    assert_eq!(run_lim(t, &mut rig, lim(1000, 8, 100)).unwrap_err().code, Error::Stack);
    // endless recursion with a small stack and many frames: the stack ends first
    let t = ".func 0 4\nGETFUNC 0 1\nCALL 0 1 1\nRETURN 0 1\n.func 0 10\nGETFUNC 0 1\nCALL 0 1 1\nRETURN 0 1";
    let mut rig = Rig::new(64, 1000, 1024);
    assert_eq!(run_lim(t, &mut rig, lim(100_000, 1000, 100)).unwrap_err().code, Error::Stack);
    // the stack must hold the slots
    let mut rig = Rig::new(20, 8, 1024);
    let img = asm(".slots 100\nRETURN 0 1");
    assert_eq!(Vm::new(&img, rig.mem(), LIM, &NoHost).err().unwrap().code, Error::Stack);
    // and at least one function slot
    let mut rig = Rig::new(1, 8, 1024);
    let img = asm(".slots 0\nRETURN 0 1");
    assert_eq!(Vm::new(&img, rig.mem(), LIM, &NoHost).err().unwrap().code, Error::Stack);
}

#[test]
fn heap_limit() {
    // a chain of tables that all stay alive
    let t = "NEWTABLE 0 0 0\nloop:\nNEWTABLE 1 0 0\nLOADI 2 1\nSETTABLE 1 2 0\nMOVE 0 1\nJMP :loop";
    let mut rig = Rig::new(64, 8, 4096);
    let f = run_lim(t, &mut rig, lim(1_000_000, 8, 100)).unwrap_err();
    assert_eq!(f.code, Error::HeapFull);
    // the heap is still consistent after the failure
    // one string that is bigger than the heap
    let t = "LOADK 0 \"0123456789\"\nGETNAT 1 @test.rep\nMOVE 2 0\nLOADI 3 100\nCALL 1 3 2\nRETURN 1 2";
    let mut rig = Rig::new(64, 8, 600);
    assert_eq!(run_lim(t, &mut rig, lim(1000, 8, 2000)).unwrap_err().code, Error::HeapFull);
    // a heap that is too small to start
    let mut rig = Rig::new(64, 8, 100);
    let img = asm("RETURN 0 1");
    assert_eq!(Vm::new(&img, rig.mem(), LIM, &NoHost).err().unwrap().code, Error::HeapFull);
    // garbage does not fill the heap: 20000 dead tables in a heap of 2 KB
    let t = "LOADI 0 0\nLOADI 1 1\nLOADI 2 20000\nLOADI 3 1\nFORPREP 1 :done\nb:\nNEWTABLE 5 2 2\nFORLOOP 1 :b\ndone:\nRETURN 0 1";
    let mut rig = Rig::new(64, 8, 2048);
    assert!(run_lim(t, &mut rig, lim(1_000_000, 8, 100)).is_ok());
}

#[test]
fn string_limit() {
    let cat = "LOADK 1 \"abcdef\"\nLOADK 2 \"abcdef\"\nCONCAT 0 1 2\nLEN 3 0\nRETURN 3 2";
    assert_eq!(run_lim(cat, &mut Rig::std(), lim(100, 8, 12)).unwrap(), vec![i(12)]);
    assert_eq!(run_lim(cat, &mut Rig::std(), lim(100, 8, 11)).unwrap_err().code, Error::StrTooLong);
    let t = "GETNAT 0 @test.rep\nLOADK 1 \"abcdef\"\nLOADI 2 3\nCALL 0 3 2\nRETURN 0 2";
    assert_eq!(run_lim(t, &mut Rig::std(), lim(100, 8, 17)).unwrap_err().code, Error::StrTooLong);
    assert!(run_lim(t, &mut Rig::std(), lim(100, 8, 18)).is_ok());
}
