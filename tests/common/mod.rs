#![allow(dead_code)]
// helpers shared by the tests: memory rigs, a test host, results as plain data.
use lua32::asm::asm;
use lua32::*;

pub struct Rig {
    pub stack: Vec<Value>,
    pub frames: Vec<Frame>,
    pub heap: Vec<u8>,
}

impl Rig {
    pub fn new(stack: usize, frames: usize, heap: usize) -> Rig {
        Rig { stack: vec![Value::Nil; stack], frames: vec![Frame::EMPTY; frames], heap: vec![0; heap] }
    }
    pub fn std() -> Rig {
        Rig::new(256, 32, 16384)
    }
    pub fn mem(&mut self) -> Mem<'_> {
        Mem { stack: &mut self.stack, frames: &mut self.frames, heap: &mut self.heap }
    }
}

pub const LIM: Limits = Limits { steps: 200_000, depth: 32, str_max: 1000 };

pub struct NoHost;
impl Host for NoHost {
    fn lookup(&self, _: &[u8]) -> Option<u16> {
        None
    }
    fn call(&mut self, _: u16, _: &mut Ctx) -> Result<(), Error> {
        Err(Error::Call)
    }
}

/// a result as plain data
#[derive(Debug, PartialEq, Clone)]
pub enum O {
    Nil,
    B(bool),
    I(i32),
    F(f32),
    S(String),
    T,
    Fn,
    Nat,
}

pub fn s(x: &str) -> O {
    O::S(x.to_string())
}

pub fn out(vm: &Vm, v: Value) -> O {
    match v {
        Value::Nil => O::Nil,
        Value::Bool(b) => O::B(b),
        Value::Int(i) => O::I(i),
        Value::Float(f) => O::F(f),
        Value::KStr(_) | Value::HStr(_) => {
            O::S(String::from_utf8_lossy(vm.bytes(v).unwrap_or(b"?")).to_string())
        }
        Value::Table(_) | Value::Live(_) => O::T,
        Value::Func(_) => O::Fn,
        Value::Builtin(_) => O::Nat,
    }
}

pub fn results(vm: &Vm, n: usize) -> Vec<O> {
    (0..n).map(|i| out(vm, vm.result(i))).collect()
}

/// run an image with a rig, limits and host; the results as plain data
pub fn run_with(img: &[u8], rig: &mut Rig, lim: Limits, host: &mut dyn Host) -> Result<Vec<O>, Fault> {
    let mut vm = Vm::new(img, rig.mem(), lim, host)?;
    let n = vm.start(host)?;
    Ok(results(&vm, n))
}

pub fn run_img(img: &[u8]) -> Result<Vec<O>, Fault> {
    run_with(img, &mut Rig::std(), LIM, &mut NoHost)
}

/// assemble and run
pub fn run(text: &str) -> Result<Vec<O>, Fault> {
    run_img(&asm(text))
}

/// run and expect results
pub fn ok(text: &str) -> Vec<O> {
    match run(text) {
        Ok(v) => v,
        Err(f) => panic!("fault {:?} in {}", f, text),
    }
}

/// run and expect an error code
pub fn err(text: &str) -> Error {
    match run(text) {
        Ok(v) => panic!("expected an error, got {:?} for {}", v, text),
        Err(f) => f.code,
    }
}

/// run with other limits
pub fn run_lim(text: &str, rig: &mut Rig, lim: Limits) -> Result<Vec<O>, Fault> {
    run_with(&asm(text), rig, lim, &mut NoHost)
}
