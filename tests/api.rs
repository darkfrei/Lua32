mod common;
use common::*;
use lua32::asm::{asm, ins, ins_bx, Builder, FuncSpec};
use lua32::op;
use lua32::*;

fn i(v: i32) -> O {
    O::I(v)
}

/// a host with a few functions
#[derive(Default)]
struct TH {
    led: Vec<i32>,
}

impl Host for TH {
    fn lookup(&self, name: &[u8]) -> Option<u16> {
        match name {
            b"host.add" => Some(0),
            b"host.name" => Some(1),
            b"host.led" => Some(2),
            b"host.fail" => Some(3),
            b"host.tolua" => Some(4),
            b"host.toobig" => Some(0x8000),
            _ => None,
        }
    }
    fn call(&mut self, id: u16, cx: &mut Ctx) -> Result<(), Error> {
        match id {
            0 => {
                let (a, b) = (cx.arg_int(0)?, cx.arg_int(1)?);
                cx.ret(Value::Int(a.wrapping_add(b)))
            }
            1 => {
                let s = cx.str_from(b"lua32")?;
                cx.ret(s)
            }
            2 => {
                let n = cx.arg_int(0)?;
                self.led.push(n);
                Ok(())
            }
            3 => {
                cx.set_error(Value::Int(5));
                Err(Error::User)
            }
            4 => {
                let f = cx.arg(0);
                cx.call(f, &[])?;
                Ok(())
            }
            _ => Err(Error::Call),
        }
    }
}

fn run_host(text: &str, host: &mut TH) -> Result<Vec<O>, Fault> {
    run_with(&asm(text), &mut Rig::std(), LIM, host)
}

#[test]
fn host_functions() {
    let mut h = TH::default();
    let t = "GETNAT 0 @host.add\nLOADI 1 20\nLOADI 2 22\nCALL 0 3 2\nRETURN 0 2";
    assert_eq!(run_host(t, &mut h).unwrap(), vec![i(42)]);
    let t = "GETNAT 0 @host.name\nCALL 0 1 2\nRETURN 0 2";
    assert_eq!(run_host(t, &mut h).unwrap(), vec![s("lua32")]);
    let t = "GETNAT 0 @host.led\nLOADI 1 7\nCALL 0 2 1\nGETNAT 0 @host.led\nLOADI 1 9\nCALL 0 2 1\nRETURN 0 1";
    run_host(t, &mut h).unwrap();
    assert_eq!(h.led, vec![7, 9]);
    // an error of a host function, with a value
    let t = "GETNAT 0 @host.fail\nCALL 0 1 1\nRETURN 0 1";
    let img = asm(t);
    let mut rig = Rig::std();
    let mut vm = Vm::new(&img, rig.mem(), LIM, &h).unwrap();
    let f = vm.start(&mut h).unwrap_err();
    assert_eq!((f.code, f.pc), (Error::User, 1));
    assert_eq!(vm.error_value(), Value::Int(5));
    // args error from a typed getter
    let t = "GETNAT 0 @host.add\nLOADI 1 20\nCALL 0 2 2\nRETURN 0 2";
    assert_eq!(run_host(t, &mut h).unwrap_err().code, Error::Args);
    // a host function can not call lua
    let t = "GETNAT 0 @host.tolua\nGETFUNC 1 0\nCALL 0 2 1\nRETURN 0 1";
    assert_eq!(run_host(t, &mut h).unwrap_err().code, Error::Call);
}

#[test]
fn unknown_imports() {
    let mut h = TH::default();
    assert_eq!(run_host("GETNAT 0 @host.nosuch\nRETURN 0 1", &mut h).unwrap_err().code, Error::UnknownNative);
    assert_eq!(run_host("GETNAT 0 @math.nosuch\nRETURN 0 1", &mut h).unwrap_err().code, Error::UnknownNative);
    // a host id of 0x8000 or more is not allowed
    assert_eq!(run_host("GETNAT 0 @host.toobig\nRETURN 0 1", &mut h).unwrap_err().code, Error::UnknownNative);
    assert_eq!(err("GETNAT 0 @host.add\nRETURN 0 1"), Error::UnknownNative);
}

#[test]
fn start_call_result_slots() {
    let mut b = Builder::new();
    b.nslots = 3;
    // main: slot 0 = 5; return 1 2 3. function 1: returns arg * 2 and slot 0
    let c = b.int(5);
    b.func(FuncSpec {
        nparams: 0,
        nregs: 4,
        code: vec![
            ins_bx(op::LOADK, 0, c),
            ins_bx(op::SETSLOT, 0, 0),
            ins_bx(op::LOADI, 1, 2),
            ins_bx(op::LOADI, 2, 3),
            ins(op::RETURN, 0, 4, 0),
        ],
        lines: vec![],
    });
    b.func(FuncSpec {
        nparams: 1,
        nregs: 4,
        code: vec![
            ins(op::ADD, 1, 0, 0),
            ins_bx(op::GETSLOT, 2, 0),
            ins(op::RETURN, 1, 3, 0),
        ],
        lines: vec![],
    });
    let img = b.build();
    let mut rig = Rig::std();
    let mut vm = Vm::new(&img, rig.mem(), LIM, &NoHost).unwrap();
    assert_eq!(vm.slot(0), Value::Nil);
    assert_eq!(vm.start(&mut NoHost).unwrap(), 3);
    assert_eq!(results(&vm, 3), vec![i(5), i(2), i(3)]);
    assert_eq!(vm.result(3), Value::Nil);
    assert_eq!(vm.slot(0), Value::Int(5));
    assert_eq!(vm.slot(2), Value::Nil);
    assert_eq!(vm.slot(99), Value::Nil);
    // start again gives the same
    assert_eq!(vm.start(&mut NoHost).unwrap(), 3);
    // call a function of the image
    assert_eq!(vm.call(&mut NoHost, Value::Func(1), &[Value::Int(21)]).unwrap(), 2);
    assert_eq!(results(&vm, 2), vec![i(42), i(5)]);
    vm.set_slot(0, Value::Int(8));
    vm.set_slot(50, Value::Int(8));
    assert_eq!(vm.call(&mut NoHost, Value::Func(1), &[Value::Int(1)]).unwrap(), 2);
    assert_eq!(results(&vm, 2), vec![i(2), i(8)]);
    // a builtin value
    let ty = builtins_id("type");
    assert_eq!(vm.call(&mut NoHost, Value::Builtin(ty), &[Value::Nil]).unwrap(), 1);
    assert_eq!(out(&vm, vm.result(0)), s("nil"));
    // things that are not functions
    assert_eq!(vm.call(&mut NoHost, Value::Int(1), &[]).unwrap_err().code, Error::Call);
    assert_eq!(vm.call(&mut NoHost, Value::Func(99), &[]).unwrap_err().code, Error::Call);
    assert_eq!(vm.call(&mut NoHost, Value::Builtin(0x7000), &[]).unwrap_err().code, Error::Call);
    // too many arguments for the stack
    let many = vec![Value::Nil; 1000];
    assert_eq!(vm.call(&mut NoHost, Value::Func(1), &many).unwrap_err().code, Error::Stack);
}

fn builtins_id(name: &str) -> u16 {
    lua32::builtins::lookup(name.as_bytes()).unwrap()
}

#[test]
fn bytes_of_strings() {
    let img = asm("LOADK 0 \"const\"\nLOADK 1 \"x\"\nCONCAT 2 0 1\nRETURN 0 4");
    let mut rig = Rig::std();
    let mut vm = Vm::new(&img, rig.mem(), LIM, &NoHost).unwrap();
    vm.start(&mut NoHost).unwrap();
    assert_eq!(vm.bytes(vm.result(0)), Some(&b"const"[..]));
    assert_eq!(vm.bytes(vm.result(2)), Some(&b"constx"[..]));
    assert_eq!(vm.bytes(Value::Int(1)), None);
    assert_eq!(vm.bytes(Value::HStr(500)), None);
    assert_eq!(vm.bytes(Value::KStr(500)), None);
}

#[test]
fn collect_between_ticks() {
    // main makes a string and a table; the host keeps one in a slot
    let img = asm("LOADK 0 \"a\"\nLOADK 1 \"b\"\nCONCAT 2 0 1\nNEWTABLE 3 0 0\nRETURN 2 3");
    let mut rig = Rig::std();
    let mut vm = Vm::new(&img, rig.mem(), LIM, &NoHost).unwrap();
    vm.start(&mut NoHost).unwrap();
    let before = vm.heap_used();
    assert!(before > 0);
    vm.set_slot(0, vm.result(0));
    // another call erases the results; the slot holds the string
    vm.call(&mut NoHost, Value::Builtin(builtins_id("type")), &[Value::Nil]).unwrap();
    let full = vm.heap_used();
    vm.collect().unwrap();
    assert!(vm.heap_used() < full);
    assert_eq!(vm.bytes(vm.slot(0)), Some(&b"ab"[..]));
    vm.set_slot(0, Value::Nil);
    vm.collect().unwrap();
    // the result of the last call (a string "nil") is still alive
    assert!(vm.heap_used() > 0);
    vm.heap().check().unwrap();
}

#[test]
fn lines_and_source_name() {
    let mut b = Builder::new();
    b.nslots = 1;
    b.source("main.lua");
    b.func(FuncSpec {
        nparams: 0,
        nregs: 4,
        code: vec![ins_bx(op::LOADI, 0, 1), ins(op::ADD, 1, 0, 2), ins(op::RETURN, 1, 2, 0)],
        lines: vec![(0, 10), (1, 11), (2, 12)],
    });
    b.func(FuncSpec { nparams: 0, nregs: 2, code: vec![ins(op::RETURN, 0, 1, 0)], lines: vec![] });
    let img = b.build();
    let mut rig = Rig::std();
    let mut vm = Vm::new(&img, rig.mem(), LIM, &NoHost).unwrap();
    // R2 is nil: arith at pc 1
    let f = vm.start(&mut NoHost).unwrap_err();
    assert_eq!((f.code, f.func, f.pc), (Error::Arith, 0, 1));
    assert_eq!(line_of(&img, f.func, f.pc), Some(11));
    assert_eq!(line_of(&img, 0, 0), Some(10));
    assert_eq!(line_of(&img, 0, 2), Some(12));
    assert_eq!(line_of(&img, 0, 100), Some(12));
    assert_eq!(line_of(&img, 1, 0), None);
    assert_eq!(line_of(&img, 9, 0), None);
    assert_eq!(line_of(&[1, 2, 3], 0, 0), None);
    let im = Image::load(&img, &mut |_| None, &mut [0; 64]).unwrap();
    assert_eq!(im.source_name(), Some(&b"main.lua"[..]));
    // lines that start later: instructions before the first entry have no line
    let mut b = Builder::new();
    b.func(FuncSpec { nparams: 0, nregs: 2, code: vec![ins(op::RETURN, 0, 1, 0), ins(op::RETURN, 0, 1, 0)], lines: vec![(1, 5)] });
    let img = b.build();
    assert_eq!(line_of(&img, 0, 0), None);
    assert_eq!(line_of(&img, 0, 1), Some(5));
}

#[test]
fn error_value_is_nil_for_other_faults() {
    let img = asm("LOADNIL 1 0\nADD 0 1 1\nRETURN 0 1");
    let mut rig = Rig::std();
    let mut vm = Vm::new(&img, rig.mem(), LIM, &NoHost).unwrap();
    assert!(vm.start(&mut NoHost).is_err());
    assert_eq!(vm.error_value(), Value::Nil);
}

#[test]
fn error_codes_and_hints() {
    let all = [
        Error::BadImage, Error::BadCode, Error::UnknownNative, Error::Steps, Error::Depth, Error::Stack,
        Error::HeapFull, Error::BadRef, Error::Arith, Error::Compare, Error::Concat, Error::Index,
        Error::Call, Error::TableIndexNil, Error::TableIndexNan, Error::DivZero, Error::ModZero,
        Error::Bitwise, Error::StrTooLong, Error::Args, Error::User, Error::ForInit, Error::ForLimit,
        Error::ForStep, Error::ForStepZero,
    ];
    let names = "bad_image bad_code unknown_native steps depth stack heap_full bad_ref arith compare concat index call table_index_nil table_index_nan div_zero mod_zero bitwise str_too_long args user for_init for_limit for_step for_step_zero";
    let names: Vec<&str> = names.split(' ').collect();
    assert_eq!(all.len(), names.len());
    for (e, n) in all.iter().zip(names) {
        assert_eq!(e.code(), n);
        assert!(!e.hint().is_empty() && !e.hint().contains('\n') && e.hint().is_ascii());
    }
}
