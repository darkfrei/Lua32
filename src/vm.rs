// the machine (docs/design.md, 5 and 6): frames, calls, the interpreter loop.
//
// stack layout: stack[0..nslots] module slots, stack[nslots] the error value of the last fault,
// stack[nslots + 1..] the frame area. a call puts the function at stack[a] and the arguments
// after it; the callee's registers start at a + 1; its results go back to stack[a..].

use crate::builtins;
use crate::ctx::Ctx;
use crate::error::{Error, Fault};
use crate::heap::Heap;
use crate::image::{FuncInfo, Image, MAX_IMPORTS};
use crate::modules::{Mods, MAX_MODULES};
use crate::num;
use crate::op::*;
use crate::table;
use crate::value::Value;

/// the frame wants all results of the callee (the count goes to `top`)
pub const WANT_ALL: u16 = 0xffff;
pub const WANT_ONE: u16 = 1;

/// one call in progress
#[derive(Clone, Copy, Default, Debug)]
pub struct Frame {
    func: u16,
    want: u16,
    pc: u32,
    base: u32,
    end: u32,
}

impl Frame {
    pub const EMPTY: Frame = Frame { func: 0, want: 0, pc: 0, base: 0, end: 0 };
}

/// the memory the host gives the machine
pub struct Mem<'m> {
    pub stack: &'m mut [Value],
    pub frames: &'m mut [Frame],
    pub heap: &'m mut [u8],
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// instructions for one start or call
    pub steps: u32,
    /// deepest call nesting
    pub depth: u16,
    /// longest string in bytes
    pub str_max: u16,
}

pub trait Host {
    /// the id of a host function by import name
    fn lookup(&self, name: &[u8]) -> Option<u16>;
    /// run host function id (below 0x8000)
    fn call(&mut self, id: u16, cx: &mut Ctx<'_, '_, '_>) -> Result<(), Error>;
    /// the name of the global function number `i` that starts in the global table, like
    /// "print" (the machine finds its id with `lookup`); None at the end of the list.
    /// the default: no names
    fn global_name(&self, _i: usize) -> Option<&[u8]> {
        None
    }
    /// `require(name)`: write the image of module `name` into `out` and return its length.
    /// the host may translate Lua text into `out` (feature `source`). the default: not found.
    fn module(&mut self, _name: &[u8], _out: &mut [u8]) -> Result<usize, Error> {
        Err(Error::ModuleMissing)
    }
    /// the live table number `i` that starts in the global table: its name and its id (the
    /// `Value::Live` id). None at the end of the list. the default: no live tables
    fn global_live(&self, _i: usize) -> Option<(&[u8], u16)> {
        None
    }
    /// read field `key` of live table `id`. only numbers, booleans, strings and nil cross; a
    /// string result is made with `cx.str_from` and must be returned at once (docs/design.md, 12)
    fn live_get(&mut self, _id: u16, _key: Value, _cx: &mut Ctx<'_, '_, '_>) -> Result<Value, Error> {
        Err(Error::Index)
    }
    /// write field `key` of live table `id` (read the key and a string value with `cx.bytes`)
    fn live_set(&mut self, _id: u16, _key: Value, _val: Value, _cx: &mut Ctx<'_, '_, '_>) -> Result<(), Error> {
        Err(Error::Index)
    }
}

pub struct Vm<'p, 'm> {
    pub(crate) img: Image<'p>,
    pub(crate) stack: &'m mut [Value],
    frames: &'m mut [Frame],
    pub(crate) heap: Heap<'m>,
    pub(crate) lim: Limits,
    pub(crate) imports: [[u16; MAX_IMPORTS]; MAX_MODULES],
    pub(crate) mods: Mods<'p>,
    fb: usize,
    nf: usize,
    pub(crate) steps: u32,
    top: usize,
    pub(crate) hi: usize,
    nres: usize,
    ffunc: u16,
    fpc: usize,
    faulted: bool,
    fault_at: (u16, u16),
}

/// the registers of the running function
struct Cur<'p> {
    img: Image<'p>,
    m: u16,
    sb: usize,
    fi: FuncInfo,
    pc: usize,
    base: usize,
}

fn to_bits(v: Value) -> Result<i32, Error> {
    match v {
        Value::Int(i) => Ok(i),
        Value::Float(f) => num::float_to_int(f).ok_or(Error::Bitwise),
        _ => Err(Error::Bitwise),
    }
}

fn to_float(v: Value) -> Result<f32, Error> {
    match v {
        Value::Int(i) => Ok(i as f32),
        Value::Float(f) => Ok(f),
        _ => Err(Error::Arith),
    }
}

/// the arithmetic and bitwise instructions ADD..=SHR
fn arith(op: u8, x: Value, y: Value) -> Result<Value, Error> {
    if op >= BAND {
        let (p, q) = (to_bits(x)?, to_bits(y)?);
        return Ok(Value::Int(match op {
            BAND => p & q,
            BOR => p | q,
            BXOR => p ^ q,
            SHL => num::shl(p, q),
            _ => num::shr(p, q),
        }));
    }
    if let (Value::Int(p), Value::Int(q)) = (x, y) {
        match op {
            ADD => return Ok(Value::Int(p.wrapping_add(q))),
            SUB => return Ok(Value::Int(p.wrapping_sub(q))),
            MUL => return Ok(Value::Int(p.wrapping_mul(q))),
            MOD => return num::imod(p, q).map(Value::Int).ok_or(Error::ModZero),
            IDIV => return num::idiv(p, q).map(Value::Int).ok_or(Error::DivZero),
            _ => {}
        }
    }
    let (p, q) = (to_float(x)?, to_float(y)?);
    Ok(Value::Float(match op {
        ADD => p + q,
        SUB => p - q,
        MUL => p * q,
        DIV => p / q,
        MOD => num::fmod_lua(p, q),
        POW => num::pow(p, q),
        _ => num::fdiv_floor(p, q),
    }))
}

/// the integer limit of a loop with an integer start and step; None: the loop does not run
fn int_limit(l: f32, step: i32) -> Option<i32> {
    if l.is_nan() {
        return None;
    }
    if step > 0 {
        let f = num::floor(l);
        if f >= 2147483648.0 {
            Some(i32::MAX)
        } else if f < -2147483648.0 {
            None
        } else {
            Some(f as i32)
        }
    } else {
        let c = num::ceil(l);
        if c < -2147483648.0 {
            Some(i32::MIN)
        } else if c >= 2147483648.0 {
            None
        } else {
            Some(c as i32)
        }
    }
}

impl<'p, 'm> Vm<'p, 'm> {
    /// load and verify an image, set up the memory
    pub fn new(
        image: &'p [u8],
        mem: Mem<'m>,
        limits: Limits,
        host: &dyn Host,
    ) -> Result<Vm<'p, 'm>, Fault> {
        Vm::with_modules(image, mem, limits, host, &mut [], 0)
    }

    /// like `new`, with room for `require`: `arena` holds the images of required modules,
    /// `extra_slots` stack cells are kept for their module slots (docs/design.md, 6)
    pub fn with_modules(
        image: &'p [u8],
        mem: Mem<'m>,
        limits: Limits,
        host: &dyn Host,
        arena: &'p mut [u8],
        extra_slots: usize,
    ) -> Result<Vm<'p, 'm>, Fault> {
        let mut imports = [[0u16; MAX_IMPORTS]; MAX_MODULES];
        let mut resolve = |n: &[u8]| {
            builtins::lookup(n).or_else(|| host.lookup(n).filter(|&i| i < 0x8000).map(|i| 0x8000 | i))
        };
        let img = Image::load(image, &mut resolve, &mut imports[0])?;
        let fault = |code| Fault { code, func: 0, pc: 0 };
        // the slot area, then the cell of the global table, a scratch cell, the error value
        let n0 = img.nslots as usize;
        let fb = n0 + extra_slots + 3;
        let Mem { stack, frames, heap } = mem;
        if stack.len() < fb + 1 {
            return Err(fault(Error::Stack));
        }
        stack[..=fb].fill(Value::Nil);
        let heap = Heap::new(heap).map_err(fault)?;
        Ok(Vm {
            img,
            stack,
            frames,
            heap,
            lim: limits,
            imports,
            mods: Mods::new(arena, n0, n0 + extra_slots),
            fb,
            nf: 0,
            steps: 0,
            top: 0,
            hi: fb + 1,
            nres: 0,
            ffunc: 0,
            fpc: 0,
            faulted: false,
            fault_at: (0, 0),
        })
    }

    fn fbase(&self) -> usize {
        self.fb
    }

    /// run function 0; returns the number of results
    pub fn start(&mut self, host: &mut dyn Host) -> Result<usize, Fault> {
        self.enter(host, Value::Func(0), &[])
    }

    /// call a function value; returns the number of results
    pub fn call(&mut self, host: &mut dyn Host, f: Value, args: &[Value]) -> Result<usize, Fault> {
        self.enter(host, f, args)
    }

    fn enter(&mut self, host: &mut dyn Host, f: Value, args: &[Value]) -> Result<usize, Fault> {
        let fb = self.fbase();
        self.nf = 0;
        self.steps = self.lim.steps;
        self.top = 0;
        self.nres = 0;
        self.hi = fb + 1;
        self.faulted = false;
        self.fault_at = (0, 0);
        self.stack[fb - 1] = Value::Nil;
        let r = if fb + 1 + args.len() > self.stack.len() {
            Err(Error::Stack)
        } else {
            self.stack[fb] = f;
            self.stack[fb + 1..fb + 1 + args.len()].copy_from_slice(args);
            self.hi = fb + 1 + args.len();
            self.call_at(host, fb, args.len(), WANT_ALL)
        };
        self.nf = 0;
        self.hi = fb + 1;
        match r {
            Ok(()) => {
                self.nres = self.top.saturating_sub(fb);
                Ok(self.nres)
            }
            Err(code) => {
                self.top = 0;
                let (func, pc) = self.fault_at;
                Err(Fault { code, func, pc })
            }
        }
    }

    /// result i of the last start or call (nil when there is none)
    pub fn result(&self, i: usize) -> Value {
        if i < self.nres {
            self.get(self.fbase() + i)
        } else {
            Value::Nil
        }
    }

    /// the bytes of a string value
    pub fn bytes(&self, v: Value) -> Option<&[u8]> {
        match v {
            Value::KStr(i) => self.kstr_global(i),
            Value::HStr(h) => self.heap.str_bytes(h),
            _ => None,
        }
    }

    /// the value given to error() (nil after a fault of another kind)
    pub fn error_value(&self) -> Value {
        self.get(self.fbase() - 1)
    }

    pub(crate) fn set_error_value(&mut self, v: Value) {
        let i = self.fbase() - 1;
        self.put(i, v);
    }

    pub fn slot(&self, i: u16) -> Value {
        if i < self.img.nslots {
            self.get(i as usize)
        } else {
            Value::Nil
        }
    }

    pub fn set_slot(&mut self, i: u16, v: Value) {
        if i < self.img.nslots {
            self.put(i as usize, v);
        }
    }

    /// a full collection now (between calls)
    pub fn collect(&mut self) -> Result<(), Error> {
        let hi = self.live();
        self.heap.collect(&self.stack[..hi])
    }

    pub fn heap_used(&self) -> usize {
        self.heap.used()
    }

    /// the heap, for tests and tools
    pub fn heap(&self) -> &Heap<'m> {
        &self.heap
    }

    // small helpers

    pub(crate) fn get(&self, i: usize) -> Value {
        self.stack.get(i).copied().unwrap_or_default()
    }

    fn put(&mut self, i: usize, v: Value) {
        if let Some(x) = self.stack.get_mut(i) {
            *x = v;
        }
    }

    /// the end of the stack that the collector must see
    pub(crate) fn live(&self) -> usize {
        self.hi.max(self.top).min(self.stack.len())
    }

    pub(crate) fn new_str(&mut self, len: usize) -> Result<u16, Error> {
        if len > self.lim.str_max as usize {
            return Err(Error::StrTooLong);
        }
        let hi = self.live();
        self.heap.new_str(len, &self.stack[..hi])
    }

    pub(crate) fn tset(&mut self, t: u16, k: Value, v: Value) -> Result<(), Error> {
        let hi = self.live();
        table::set(&mut self.heap, view!(self), &self.stack[..hi], t, k, v)
    }

    fn eq(&self, x: Value, y: Value) -> bool {
        if x.is_str() && y.is_str() {
            self.bytes(x) == self.bytes(y)
        } else {
            x.raw_eq(y)
        }
    }

    /// x < y, or x <= y when `or_eq`
    pub(crate) fn less(&self, x: Value, y: Value, or_eq: bool) -> Result<bool, Error> {
        Ok(match (x, y) {
            (Value::Int(p), Value::Int(q)) => if or_eq { p <= q } else { p < q },
            (Value::Float(p), Value::Float(q)) => if or_eq { p <= q } else { p < q },
            (Value::Int(p), Value::Float(q)) => {
                if or_eq { num::le_if(p, q) } else { num::lt_if(p, q) }
            }
            (Value::Float(p), Value::Int(q)) => {
                if or_eq { num::le_fi(p, q) } else { num::lt_fi(p, q) }
            }
            _ if x.is_str() && y.is_str() => {
                let (p, q) = (self.bytes(x), self.bytes(y));
                if or_eq { p <= q } else { p < q }
            }
            _ => return Err(Error::Compare),
        })
    }

    // calls

    /// call the value at stack[a] with nargs arguments after it; `want` results go to stack[a..]
    pub(crate) fn call_at(
        &mut self,
        host: &mut dyn Host,
        a: usize,
        nargs: usize,
        want: u16,
    ) -> Result<(), Error> {
        match self.get(a) {
            Value::Func(i) => {
                self.push_frame(a, nargs, i, want)?;
                let stop = self.nf - 1;
                self.run(host, stop)
            }
            Value::Builtin(id) => self.call_builtin(host, id, a, nargs, want),
            _ => Err(Error::Call),
        }
    }

    fn push_frame(&mut self, a: usize, nargs: usize, f: u16, want: u16) -> Result<(), Error> {
        let fi = self.func_info(f).ok_or(Error::Call)?;
        if self.nf >= self.frames.len() || self.nf >= self.lim.depth as usize {
            return Err(Error::Depth);
        }
        let base = a + 1;
        let end = base + fi.nregs as usize;
        if end > self.stack.len() {
            return Err(Error::Stack);
        }
        let keep = nargs.min(fi.nparams as usize);
        for (i, v) in self.stack[base..end].iter_mut().enumerate() {
            if i >= keep {
                *v = Value::Nil;
            }
        }
        self.frames[self.nf] =
            Frame { func: f, want, pc: 0, base: base as u32, end: end as u32 };
        self.nf += 1;
        self.hi = end;
        Ok(())
    }

    /// move n results from stack[from..] to the caller of the top frame and drop the frame
    fn pop_frame(&mut self, from: usize, n: usize) {
        let f = self.frames[self.nf - 1];
        self.nf -= 1;
        self.deliver(f.base as usize - 1, from, n, f.want);
        self.hi = if self.nf > 0 { self.frames[self.nf - 1].end as usize } else { self.fbase() + 1 };
    }

    fn deliver(&mut self, dst: usize, from: usize, n: usize, want: u16) {
        if want == WANT_ALL {
            for i in 0..n {
                let v = self.get(from + i);
                self.put(dst + i, v);
            }
            self.top = dst + n;
        } else {
            for i in 0..want as usize {
                let v = if i < n { self.get(from + i) } else { Value::Nil };
                self.put(dst + i, v);
            }
            self.top = 0;
        }
    }

    fn call_builtin(
        &mut self,
        host: &mut dyn Host,
        id: u16,
        a: usize,
        nargs: usize,
        want: u16,
    ) -> Result<(), Error> {
        let saved = self.hi;
        let base = a + 1;
        self.top = 0;
        self.hi = self.hi.max(base + nargs);
        let mut cx = Ctx { vm: &mut *self, host: None, base, nargs, nret: 0 };
        let r = if id & 0x8000 == 0 {
            cx.host = Some(&mut *host);
            builtins::call(id, &mut cx)
        } else {
            host.call(id & 0x7fff, &mut cx)
        };
        let nret = cx.nret;
        r?;
        self.deliver(a, base + nargs, nret, want);
        self.hi = saved;
        Ok(())
    }

    // the interpreter

    fn load(&mut self) -> Result<Cur<'p>, Error> {
        let f = *self.frames.get(self.nf.wrapping_sub(1)).ok_or(Error::BadCode)?;
        let m = f.func >> 12;
        let img = self.image(m as usize).ok_or(Error::BadCode)?;
        let fi = img.func(f.func & 0xfff).ok_or(Error::BadCode)?;
        self.ffunc = f.func;
        let sb = self.mods.sbase[m as usize] as usize;
        Ok(Cur { img, m, sb, fi, pc: f.pc as usize, base: f.base as usize })
    }

    /// run until the frame count is back to `stop`
    fn run(&mut self, host: &mut dyn Host, stop: usize) -> Result<(), Error> {
        let r = self.run_loop(host, stop);
        if r.is_err() && !self.faulted {
            self.faulted = true;
            self.fault_at = (self.ffunc, self.fpc as u16);
        }
        r
    }

    fn run_loop(&mut self, host: &mut dyn Host, stop: usize) -> Result<(), Error> {
        let mut cur = self.load()?;
        loop {
            if self.steps == 0 {
                return Err(Error::Steps);
            }
            self.steps -= 1;
            let img = cur.img;
            let w = img.instr(&cur.fi, cur.pc).ok_or(Error::BadCode)?;
            self.fpc = cur.pc;
            cur.pc += 1;
            let base = cur.base;
            let (a, b, c) = (fa(w), fb(w), fc(w));
            macro_rules! r {
                ($i:expr) => {
                    self.stack[base + $i]
                };
            }
            match opc(w) {
                MOVE => r!(a) = r!(b),
                LOADK => r!(a) = img.kvalue_m(fbx(w) as u16, cur.m),
                LOADI => r!(a) = Value::Int(fsbx(w)),
                LOADNIL => {
                    for i in a..=a + b {
                        r!(i) = Value::Nil;
                    }
                }
                LOADBOOL => {
                    r!(a) = Value::Bool(b != 0);
                    if c != 0 {
                        cur.pc += 1;
                    }
                }
                GETSLOT => r!(a) = self.stack[cur.sb + fbx(w)],
                SETSLOT => self.stack[cur.sb + fbx(w)] = r!(a),
                GETGLOBAL => {
                    let t = self.globals(host)?;
                    r!(a) = self.index(host, t, Value::KStr(cur.m << 12 | fbx(w) as u16))?;
                }
                SETGLOBAL => {
                    let t = self.globals(host)?;
                    self.set_index(host, t, Value::KStr(cur.m << 12 | fbx(w) as u16), r!(a))?;
                }
                GETFUNC => r!(a) = Value::Func(cur.m << 12 | fbx(w) as u16),
                GETNAT => r!(a) = Value::Builtin(self.imports[cur.m as usize][fbx(w)]),
                NEWTABLE => {
                    let hi = self.live();
                    let t = table::new(&mut self.heap, &self.stack[..hi], b, c)?;
                    r!(a) = Value::Table(t);
                }
                GETTABLE => r!(a) = self.index(host, r!(b), r!(c))?,
                SETTABLE => self.set_index(host, r!(a), r!(b), r!(c))?,
                GETFIELD => r!(a) = self.index(host, r!(b), Value::KStr(cur.m << 12 | c as u16))?,
                SETFIELD => self.set_index(host, r!(a), Value::KStr(cur.m << 12 | b as u16), r!(c))?,
                SETLIST => self.setlist(base, a, b, c)?,
                SELF => {
                    let obj = r!(b);
                    r!(a + 1) = obj;
                    r!(a) = self.method(host, obj, cur.m << 12 | c as u16)?;
                }
                ADD..=SHR => r!(a) = arith(opc(w), r!(b), r!(c))?,
                UNM => {
                    r!(a) = match r!(b) {
                        Value::Int(i) => Value::Int(i.wrapping_neg()),
                        Value::Float(f) => Value::Float(-f),
                        _ => return Err(Error::Arith),
                    }
                }
                BNOT => r!(a) = Value::Int(!to_bits(r!(b))?),
                NOT => r!(a) = Value::Bool(!r!(b).truthy()),
                LEN => r!(a) = self.length(r!(b))?,
                CONCAT => self.concat(base, a, b, c)?,
                JMP => cur.pc = (cur.pc as i64 + fsbx(w) as i64) as usize,
                EQ => {
                    if self.eq(r!(b), r!(c)) != (a != 0) {
                        cur.pc += 1;
                    }
                }
                LT | LE => {
                    if self.less(r!(b), r!(c), opc(w) == LE)? != (a != 0) {
                        cur.pc += 1;
                    }
                }
                TEST => {
                    if r!(a).truthy() != (c != 0) {
                        cur.pc += 1;
                    }
                }
                TESTSET => {
                    if r!(b).truthy() == (c != 0) {
                        r!(a) = r!(b);
                    } else {
                        cur.pc += 1;
                    }
                }
                CALL => {
                    let ai = base + a;
                    let nargs = if b == 0 {
                        let t = self.top;
                        self.top = 0;
                        t.saturating_sub(ai + 1)
                    } else {
                        b - 1
                    };
                    let want = if c == 0 { WANT_ALL } else { (c - 1) as u16 };
                    self.frames[self.nf - 1].pc = cur.pc as u32;
                    match self.stack[ai] {
                        Value::Func(f) => {
                            self.push_frame(ai, nargs, f, want)?;
                            cur = self.load()?;
                        }
                        Value::Builtin(id) => self.call_builtin(host, id, ai, nargs, want)?,
                        _ => return Err(Error::Call),
                    }
                }
                RETURN => {
                    let from = base + a;
                    let n = if b == 0 { self.top.saturating_sub(from) } else { b - 1 };
                    self.pop_frame(from, n);
                    if self.nf <= stop {
                        return Ok(());
                    }
                    cur = self.load()?;
                }
                FORPREP => {
                    if self.forprep(base + a)? {
                        cur.pc = (cur.pc as i64 + fsbx(w) as i64) as usize;
                    }
                }
                FORLOOP => {
                    if self.forloop(base + a)? {
                        cur.pc = (cur.pc as i64 + fsbx(w) as i64) as usize;
                    }
                }
                IPAIRS => {
                    if !self.ipairs(host, base + a)? {
                        cur.pc = (cur.pc as i64 + fsbx(w) as i64) as usize;
                    }
                }
                PAIRS => {
                    if !self.pairs(base + a)? {
                        cur.pc = (cur.pc as i64 + fsbx(w) as i64) as usize;
                    }
                }
                _ => return Err(Error::BadCode),
            }
        }
    }

    // table access

    fn index(&mut self, host: &mut dyn Host, obj: Value, k: Value) -> Result<Value, Error> {
        match obj {
            Value::Table(t) => table::get(&mut self.heap, view!(self), t, k),
            Value::Live(id) => self.live_get(host, id, k),
            _ => Err(Error::Index),
        }
    }

    fn set_index(&mut self, host: &mut dyn Host, obj: Value, k: Value, v: Value) -> Result<(), Error> {
        match obj {
            Value::Table(t) => self.tset(t, k, v),
            Value::Live(id) => {
                let base = self.hi;
                let mut cx = Ctx { vm: &mut *self, host: None, base, nargs: 0, nret: 0 };
                host.live_set(id, k, v, &mut cx)
            }
            _ => Err(Error::Index),
        }
    }

    /// a read of a live table: the host gets a context whose first free cell is `hi`
    fn live_get(&mut self, host: &mut dyn Host, id: u16, k: Value) -> Result<Value, Error> {
        let base = self.hi;
        let mut cx = Ctx { vm: &mut *self, host: None, base, nargs: 0, nret: 0 };
        host.live_get(id, k, &mut cx)
    }

    fn setlist(&mut self, base: usize, a: usize, b: usize, c: usize) -> Result<(), Error> {
        let Value::Table(t) = self.stack[base + a] else { return Err(Error::Index) };
        let n = if b == 0 {
            let t = self.top;
            self.top = 0;
            t.saturating_sub(base + a + 1)
        } else {
            b
        };
        for i in 1..=n {
            let v = self.get(base + a + i);
            self.tset(t, Value::Int((c * 50 + i) as i32), v)?;
        }
        Ok(())
    }

    /// R[B][K[C]] for SELF: a table field, or the builtin string.<name> for a string
    fn method(&mut self, host: &mut dyn Host, obj: Value, k: u16) -> Result<Value, Error> {
        match obj {
            Value::Table(t) => table::get(&mut self.heap, view!(self), t, Value::KStr(k)),
            Value::Live(id) => self.live_get(host, id, Value::KStr(k)),
            v if v.is_str() => {
                let name = self.kstr_global(k).ok_or(Error::BadCode)?;
                let id = builtins::find_method(b"string.", name).ok_or(Error::Index)?;
                Ok(Value::Builtin(id))
            }
            _ => Err(Error::Index),
        }
    }

    fn length(&mut self, v: Value) -> Result<Value, Error> {
        match v {
            Value::Table(t) => Ok(Value::Int(table::len(&mut self.heap, view!(self), t)?)),
            s if s.is_str() => Ok(Value::Int(self.bytes(s).map_or(0, |b| b.len()) as i32)),
            Value::Live(_) => Ok(Value::Int(0)),
            _ => Err(Error::Index),
        }
    }

    // concatenation

    pub(crate) fn piece_len(&self, v: Value) -> Result<usize, Error> {
        let mut buf = [0u8; num::NUM_BUF];
        match v {
            Value::KStr(_) | Value::HStr(_) => Ok(self.bytes(v).map_or(0, |b| b.len())),
            Value::Int(i) => Ok(num::fmt_int(i, &mut buf)),
            Value::Float(f) => Ok(num::fmt_float(f, &mut buf)),
            _ => Err(Error::Concat),
        }
    }

    pub(crate) fn put_piece(&mut self, h: u16, off: usize, v: Value) -> usize {
        let mut buf = [0u8; num::NUM_BUF];
        let n = match v {
            Value::KStr(i) => {
                let s = self.kstr_global(i).unwrap_or(&[]);
                self.heap.str_write(h, off, s);
                return s.len();
            }
            Value::HStr(s) => {
                let n = self.heap.str_len(s);
                self.heap.str_copy(h, off, s, 0, n);
                return n;
            }
            Value::Int(i) => num::fmt_int(i, &mut buf),
            Value::Float(f) => num::fmt_float(f, &mut buf),
            _ => 0,
        };
        self.heap.str_write(h, off, &buf[..n]);
        n
    }

    fn concat(&mut self, base: usize, a: usize, b: usize, c: usize) -> Result<(), Error> {
        let mut total = 0;
        for i in b..=c {
            total += self.piece_len(self.stack[base + i])?;
        }
        let h = self.new_str(total)?;
        let mut off = 0;
        for i in b..=c {
            off += self.put_piece(h, off, self.stack[base + i]);
        }
        self.stack[base + a] = Value::HStr(h);
        Ok(())
    }

    // loops

    /// numeric for: true when the loop does not run
    fn forprep(&mut self, a: usize) -> Result<bool, Error> {
        let (init, limit, step) = (self.stack[a], self.stack[a + 1], self.stack[a + 2]);
        if let (Value::Int(i), Value::Int(s)) = (init, step) {
            if s == 0 {
                return Err(Error::ForStepZero);
            }
            let lim = match limit {
                Value::Int(l) => Some(l),
                Value::Float(f) => int_limit(f, s),
                _ => return Err(Error::ForLimit),
            };
            let Some(l) = lim else { return Ok(true) };
            if (s > 0 && i > l) || (s < 0 && i < l) {
                return Ok(true);
            }
            // the span fits u32 because i <= l (step > 0) or l <= i (step < 0)
            let span = if s > 0 { (l as u32).wrapping_sub(i as u32) } else { (i as u32).wrapping_sub(l as u32) };
            let count = span / s.unsigned_abs();
            self.stack[a + 1] = Value::Int(count as i32);
            self.stack[a + 3] = Value::Int(i);
            return Ok(false);
        }
        let l = to_float(limit).map_err(|_| Error::ForLimit)?;
        let s = to_float(step).map_err(|_| Error::ForStep)?;
        let i = to_float(init).map_err(|_| Error::ForInit)?;
        if s == 0.0 {
            return Err(Error::ForStepZero);
        }
        if if s > 0.0 { l < i } else { i < l } {
            return Ok(true);
        }
        self.stack[a] = Value::Float(i);
        self.stack[a + 1] = Value::Float(l);
        self.stack[a + 2] = Value::Float(s);
        self.stack[a + 3] = Value::Float(i);
        Ok(false)
    }

    /// numeric for: true when the loop goes on
    fn forloop(&mut self, a: usize) -> Result<bool, Error> {
        match (self.stack[a], self.stack[a + 1], self.stack[a + 2]) {
            (Value::Int(i), Value::Int(n), Value::Int(s)) => {
                if n as u32 == 0 {
                    return Ok(false);
                }
                let v = i.wrapping_add(s);
                self.stack[a + 1] = Value::Int(n.wrapping_sub(1));
                self.stack[a] = Value::Int(v);
                self.stack[a + 3] = Value::Int(v);
                Ok(true)
            }
            (Value::Float(x), Value::Float(l), Value::Float(s)) => {
                let v = x + s;
                if if s > 0.0 { v <= l } else { l <= v } {
                    self.stack[a] = Value::Float(v);
                    self.stack[a + 3] = Value::Float(v);
                    return Ok(true);
                }
                Ok(false)
            }
            _ => Err(Error::BadCode),
        }
    }

    /// ipairs step: true when there is an element
    fn ipairs(&mut self, host: &mut dyn Host, a: usize) -> Result<bool, Error> {
        let obj = self.stack[a];
        let Value::Int(s) = self.stack[a + 1] else { return Err(Error::BadCode) };
        let i = s.checked_add(1).ok_or(Error::BadCode)?;
        let v = match obj {
            Value::Table(t) => table::get(&mut self.heap, view!(self), t, Value::Int(i))?,
            Value::Live(id) => self.live_get(host, id, Value::Int(i))?,
            _ => return Err(Error::Index),
        };
        if v.is_nil() {
            return Ok(false);
        }
        self.stack[a + 1] = Value::Int(i);
        self.stack[a + 2] = Value::Int(i);
        self.stack[a + 3] = v;
        Ok(true)
    }

    /// pairs step: true when there is an entry
    fn pairs(&mut self, a: usize) -> Result<bool, Error> {
        let t = match self.stack[a] {
            Value::Table(t) => t,
            Value::Live(_) => return Ok(false),
            _ => return Err(Error::Index),
        };
        let Value::Int(s) = self.stack[a + 1] else { return Err(Error::BadCode) };
        let Some((p, k, v)) = table::next(&self.heap, t, s.max(0) as usize)? else {
            return Ok(false);
        };
        self.stack[a + 1] = Value::Int(p as i32);
        self.stack[a + 2] = k;
        self.stack[a + 3] = v;
        Ok(true)
    }
}

impl Vm<'_, '_> {
    /// the global table (docs/design.md, 6), made at the first use: every builtin and host
    /// function with a plain name, and `_G` itself
    fn globals(&mut self, host: &mut dyn Host) -> Result<Value, Error> {
        let gi = self.fb - 3;
        if let Value::Table(_) = self.stack[gi] {
            return Ok(self.stack[gi]);
        }
        let hi = self.live();
        let t = table::new(&mut self.heap, &self.stack[..hi], 0, 12)?;
        self.stack[gi] = Value::Table(t);
        let mut i = 0;
        while let Some((name, id)) = builtins::plain(i) {
            self.define(t, name, Value::Builtin(id))?;
            i += 1;
        }
        i = 0;
        while let Some(name) = host.global_name(i) {
            if let Some(id) = host.lookup(name).filter(|&id| id < 0x8000) {
                self.define(t, name, Value::Builtin(0x8000 | id))?;
            }
            i += 1;
        }
        i = 0;
        while let Some((name, id)) = host.global_live(i) {
            self.define(t, name, Value::Live(id))?;
            i += 1;
        }
        self.define(t, b"_G", Value::Table(t))?;
        Ok(Value::Table(t))
    }

    fn define(&mut self, t: u16, name: &[u8], v: Value) -> Result<(), Error> {
        let s = self.new_str(name.len())?;
        self.heap.str_write(s, 0, name);
        let ki = self.fb - 2;
        self.stack[ki] = Value::HStr(s);
        let r = self.tset(t, Value::HStr(s), v);
        self.stack[ki] = Value::Nil;
        r
    }

    /// set the step budget of the next `start` / `call` (a tick of the console)
    pub fn set_steps(&mut self, n: u32) {
        self.lim.steps = n;
    }

    /// the global variable `name` (nil when there is none). the string key is made in the heap
    /// for the lookup
    pub fn global(&mut self, host: &mut dyn Host, name: &[u8]) -> Result<Value, Error> {
        let t = self.globals(host)?;
        self.field(t, name)
    }

    /// field `name` of a table value (nil for anything else); a lookup, no side effects
    pub fn field(&mut self, t: Value, name: &[u8]) -> Result<Value, Error> {
        let Value::Table(h) = t else { return Ok(Value::Nil) };
        let s = self.new_str(name.len())?;
        self.heap.str_write(s, 0, name);
        let ki = self.fb - 2;
        self.stack[ki] = Value::HStr(s);
        let r = table::get(&mut self.heap, view!(self), h, Value::HStr(s));
        self.stack[ki] = Value::Nil;
        r
    }

    pub(crate) fn set_cell(&mut self, i: usize, v: Value) {
        self.put(i, v);
    }
}
