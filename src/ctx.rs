// what a builtin or a host function sees (docs/design.md, 7): the arguments, the results, strings
// and tables, steps, and calling a lua function. a heap value made here must be stored with
// `ret` (or into a table that is alive) before the next allocation, or the collector may take it.

use crate::error::Error;
use crate::num::{self, Num};
use crate::table;
use crate::value::Value;
use crate::vm::{Host, Vm, WANT_ONE};

pub struct Ctx<'a, 'p, 'm> {
    pub(crate) vm: &'a mut Vm<'p, 'm>,
    pub(crate) host: Option<&'a mut dyn Host>,
    pub(crate) base: usize,
    pub(crate) nargs: usize,
    pub(crate) nret: usize,
}

impl<'a, 'p, 'm> Ctx<'a, 'p, 'm> {
    // arguments

    pub fn nargs(&self) -> usize {
        self.nargs
    }

    /// argument i, nil when there is none
    pub fn arg(&self, i: usize) -> Value {
        if i < self.nargs {
            self.vm.get(self.base + i)
        } else {
            Value::Nil
        }
    }

    /// argument i as a number: numbers, and strings that read as numbers (as in lua)
    fn num_at(&self, i: usize) -> Option<Num> {
        match self.arg(i) {
            Value::Int(v) => Some(Num::Int(v)),
            Value::Float(f) => Some(Num::Float(f)),
            s if s.is_str() => self.bytes(s).and_then(num::parse),
            _ => None,
        }
    }

    /// an integer, or a float with an exact integer value (also as a string)
    pub fn arg_int(&self, i: usize) -> Result<i32, Error> {
        match self.num_at(i) {
            Some(Num::Int(v)) => Ok(v),
            Some(Num::Float(f)) => num::float_to_int(f).ok_or(Error::Args),
            None => Err(Error::Args),
        }
    }

    /// like arg_int, but nil or a missing argument gives `default`
    pub fn opt_int(&self, i: usize, default: i32) -> Result<i32, Error> {
        if self.arg(i).is_nil() {
            Ok(default)
        } else {
            self.arg_int(i)
        }
    }

    pub fn arg_float(&self, i: usize) -> Result<f32, Error> {
        match self.num_at(i) {
            Some(Num::Int(v)) => Ok(v as f32),
            Some(Num::Float(f)) => Ok(f),
            None => Err(Error::Args),
        }
    }

    pub fn arg_num(&self, i: usize) -> Result<Num, Error> {
        self.num_at(i).ok_or(Error::Args)
    }

    /// a string argument (the value; read it with `bytes`). a number becomes its text, and the
    /// argument is replaced by the string (as lua does)
    pub fn arg_str(&mut self, i: usize) -> Result<Value, Error> {
        let v = self.arg(i);
        let mut buf = [0u8; num::NUM_BUF];
        let n = match v {
            s if s.is_str() => return Ok(s),
            Value::Int(x) => num::fmt_int(x, &mut buf),
            Value::Float(x) => num::fmt_float(x, &mut buf),
            _ => return Err(Error::Args),
        };
        let s = self.str_from(&buf[..n])?;
        self.vm.stack[self.base + i] = s;
        Ok(s)
    }

    pub fn arg_table(&self, i: usize) -> Result<Value, Error> {
        match self.arg(i) {
            v @ Value::Table(_) => Ok(v),
            _ => Err(Error::Args),
        }
    }

    pub fn bytes(&self, v: Value) -> Option<&[u8]> {
        self.vm.bytes(v)
    }

    // results

    /// add a result
    pub fn ret(&mut self, v: Value) -> Result<(), Error> {
        let i = self.base + self.nargs + self.nret;
        if i >= self.vm.stack.len() {
            return Err(Error::Stack);
        }
        self.vm.stack[i] = v;
        self.nret += 1;
        self.vm.hi = self.vm.hi.max(i + 1);
        Ok(())
    }

    /// the value that `error_value` gives; the builtin then returns Err(Error::User)
    pub fn set_error(&mut self, v: Value) {
        self.vm.set_error_value(v);
    }

    /// charge n steps against the budget
    pub fn charge(&mut self, n: u32) -> Result<(), Error> {
        self.vm.steps = self.vm.steps.checked_sub(n).ok_or(Error::Steps)?;
        Ok(())
    }

    /// how many more results fit on the stack
    pub fn room(&self) -> usize {
        self.vm.stack.len().saturating_sub(self.base + self.nargs + self.nret)
    }

    /// a < b by the rules of the machine (numbers, strings; else `compare`)
    pub fn lt(&self, a: Value, b: Value) -> Result<bool, Error> {
        self.vm.less(a, b, false)
    }

    /// bytes of a string or a number joined into text (lua table.concat); else `args`
    pub fn piece_len(&self, v: Value) -> Result<usize, Error> {
        self.vm.piece_len(v).map_err(|_| Error::Args)
    }

    /// write that text into heap string `out` at off; returns the length
    pub fn put_piece(&mut self, out: Value, off: usize, v: Value) -> usize {
        match out {
            Value::HStr(h) => self.vm.put_piece(h, off, v),
            _ => 0,
        }
    }

    // strings

    /// the longest string the machine makes
    pub fn str_max(&self) -> usize {
        self.vm.lim.str_max as usize
    }

    /// a new string of len bytes (zero filled; fill it with str_write or str_copy)
    pub fn str_new(&mut self, len: usize) -> Result<Value, Error> {
        self.vm.new_str(len).map(Value::HStr)
    }

    /// a new string with these bytes
    pub fn str_from(&mut self, data: &[u8]) -> Result<Value, Error> {
        let s = self.str_new(data.len())?;
        self.str_write(s, 0, data);
        Ok(s)
    }

    pub fn str_len(&self, s: Value) -> usize {
        self.vm.bytes(s).map_or(0, |b| b.len())
    }

    /// write bytes into a heap string made by str_new
    pub fn str_write(&mut self, s: Value, off: usize, data: &[u8]) {
        if let Value::HStr(h) = s {
            self.vm.heap.str_write(h, off, data);
        }
    }

    /// copy len bytes of string src (from offset soff) into heap string dst at offset doff
    pub fn str_copy(&mut self, dst: Value, doff: usize, src: Value, soff: usize, len: usize) {
        let Value::HStr(d) = dst else { return };
        match src {
            Value::HStr(s) => self.vm.heap.str_copy(d, doff, s, soff, len),
            Value::KStr(i) => {
                let img = self.vm.img;
                let part = img.kstr(i).and_then(|b| b.get(soff..soff.checked_add(len)?));
                if let Some(p) = part {
                    self.vm.heap.str_write(d, doff, p);
                }
            }
            _ => {}
        }
    }

    // tables

    pub fn table_new(&mut self, narr: usize, nhash: usize) -> Result<Value, Error> {
        let hi = self.vm.live();
        let r = &self.vm.stack[..hi];
        table::new(&mut self.vm.heap, r, narr, nhash).map(Value::Table)
    }

    pub fn table_get(&mut self, t: Value, k: Value) -> Result<Value, Error> {
        match t {
            Value::Table(h) => table::get(&mut self.vm.heap, &self.vm.img, h, k),
            _ => Err(Error::Args),
        }
    }

    pub fn table_set(&mut self, t: Value, k: Value, v: Value) -> Result<(), Error> {
        match t {
            Value::Table(h) => self.vm.tset(h, k, v),
            _ => Err(Error::Args),
        }
    }

    pub fn table_len(&mut self, t: Value) -> Result<i32, Error> {
        match t {
            Value::Table(h) => table::len(&mut self.vm.heap, &self.vm.img, h),
            _ => Err(Error::Args),
        }
    }

    // calling lua

    /// call a function value with arguments and get its first result. the machine is entered
    /// again (the depth is counted). not possible from a host function (the host is borrowed):
    /// that gives `call`.
    pub fn call(&mut self, f: Value, args: &[Value]) -> Result<Value, Error> {
        let a = self.vm.hi.max(self.base + self.nargs + self.nret);
        if a + 1 + args.len() > self.vm.stack.len() {
            return Err(Error::Stack);
        }
        let host = self.host.as_deref_mut().ok_or(Error::Call)?;
        let saved = self.vm.hi;
        self.vm.stack[a] = f;
        for (i, v) in args.iter().enumerate() {
            self.vm.stack[a + 1 + i] = *v;
        }
        self.vm.hi = a + 1 + args.len();
        let r = self.vm.call_at(host, a, args.len(), WANT_ONE);
        self.vm.hi = saved;
        r?;
        Ok(self.vm.get(a))
    }
}
