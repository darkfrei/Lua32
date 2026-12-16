// the image (bytecode file) of docs/design.md, 5: loader, verifier and accessors.
// everything works on the byte slice in place; every read is bounds checked and gives 0 or None
// outside the slice, so a damaged image can not make a read panic.

use crate::error::{Error, Fault};
use crate::op::*;
use crate::value::Value;

pub const HEADER: usize = 24;
pub const MAX_IMPORTS: usize = 64;
pub const MAX_REGS: usize = 250;
/// at most 4096 functions and 4096 constants per image: a Func or KStr value holds the module
/// number in its top 4 bits (docs/design.md, 6)
pub const MAX_PER_MODULE: u16 = 4096;

/// where string constants of all loaded modules are found (an id has the module in bits 12..16)
pub trait KStrs {
    fn string(&self, id: u16) -> Option<&[u8]>;
}

impl KStrs for Image<'_> {
    fn string(&self, id: u16) -> Option<&[u8]> {
        if id >= MAX_PER_MODULE {
            return None;
        }
        self.kstr(id)
    }
}

fn sl(b: &[u8], o: usize, n: usize) -> Option<&[u8]> {
    b.get(o..o.checked_add(n)?)
}

fn u16at(b: &[u8], o: usize) -> u16 {
    match sl(b, o, 2) {
        Some(s) => u16::from_le_bytes([s[0], s[1]]),
        None => 0,
    }
}

fn u32at(b: &[u8], o: usize) -> u32 {
    match sl(b, o, 4) {
        Some(s) => u32::from_le_bytes([s[0], s[1], s[2], s[3]]),
        None => 0,
    }
}

/// a constant of the image
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Const<'p> {
    Int(i32),
    Float(f32),
    Str(&'p [u8]),
}

/// one entry of the function table
#[derive(Clone, Copy, Debug)]
pub struct FuncInfo {
    pub nparams: u8,
    pub nregs: u8,
    pub code: usize,
    pub ncode: usize,
    pub lines: usize,
}

#[derive(Clone, Copy)]
pub struct Image<'p> {
    pub b: &'p [u8],
    pub nfuncs: u16,
    pub nconsts: u16,
    pub nimports: u16,
    pub nslots: u16,
    pub name: u16,
}

impl<'p> Image<'p> {
    fn raw(b: &'p [u8]) -> Image<'p> {
        Image {
            b,
            nfuncs: u16at(b, 6),
            nconsts: u16at(b, 8),
            nimports: u16at(b, 10),
            nslots: u16at(b, 12),
            name: u16at(b, 14),
        }
    }

    /// an image for reading only (accessors, `import_use`); nothing is verified
    pub fn view(b: &'p [u8]) -> Image<'p> {
        Image::raw(b)
    }

    /// the first GETNAT of import `idx`: (function, pc); for messages about unknown imports
    pub fn import_use(&self, idx: u16) -> Option<(u16, u16)> {
        for f in 0..self.nfuncs {
            let fi = self.func(f)?;
            for pc in 0..fi.ncode.min(0xffff) {
                let w = self.instr(&fi, pc).unwrap_or(0);
                if opc(w) == GETNAT && fbx(w) == idx as usize {
                    return Some((f, pc as u16));
                }
            }
        }
        None
    }

    fn import_index(&self) -> usize {
        HEADER + 4 * self.nconsts as usize
    }

    fn func_table(&self) -> usize {
        self.import_index() + 4 * self.nimports as usize
    }

    /// the first byte after the fixed tables
    fn data_start(&self) -> usize {
        self.func_table() + 16 * self.nfuncs as usize
    }

    /// constant i, None when it does not exist or is damaged
    pub fn konst(&self, i: u16) -> Option<Const<'p>> {
        if i >= self.nconsts {
            return None;
        }
        let o = u32at(self.b, HEADER + 4 * i as usize) as usize;
        let tag = *self.b.get(o)?;
        let p = o + 1;
        match tag {
            0 => Some(Const::Int(u32at(self.b, p) as i32)),
            1 => Some(Const::Float(f32::from_bits(u32at(self.b, p)))),
            2 => {
                let n = u16at(self.b, p) as usize;
                Some(Const::Str(sl(self.b, p + 2, n)?))
            }
            _ => None,
        }
    }

    /// the bytes of string constant i
    pub fn kstr(&self, i: u16) -> Option<&'p [u8]> {
        match self.konst(i) {
            Some(Const::Str(s)) => Some(s),
            _ => None,
        }
    }

    /// constant i as a machine value
    pub fn kvalue(&self, i: u16) -> Value {
        match self.konst(i) {
            Some(Const::Int(v)) => Value::Int(v),
            Some(Const::Float(v)) => Value::Float(v),
            Some(Const::Str(_)) => Value::KStr(i),
            None => Value::Nil,
        }
    }

    /// constant i as a machine value, a string gets the module number m in its id
    pub fn kvalue_m(&self, i: u16, m: u16) -> Value {
        match self.kvalue(i) {
            Value::KStr(i) => Value::KStr(m << 12 | i),
            v => v,
        }
    }

    pub fn import_name(&self, i: u16) -> Option<&'p [u8]> {
        if i >= self.nimports {
            return None;
        }
        let o = u32at(self.b, self.import_index() + 4 * i as usize) as usize;
        let n = *self.b.get(o)? as usize;
        sl(self.b, o + 1, n)
    }

    pub fn source_name(&self) -> Option<&'p [u8]> {
        self.kstr(self.name)
    }

    pub fn func(&self, f: u16) -> Option<FuncInfo> {
        if f >= self.nfuncs {
            return None;
        }
        let o = self.func_table() + 16 * f as usize;
        Some(FuncInfo {
            nparams: *self.b.get(o)?,
            nregs: *self.b.get(o + 1)?,
            code: u32at(self.b, o + 4) as usize,
            ncode: u32at(self.b, o + 8) as usize,
            lines: u32at(self.b, o + 12) as usize,
        })
    }

    /// instruction pc of a function, None when pc is outside the function
    pub fn instr(&self, fi: &FuncInfo, pc: usize) -> Option<u32> {
        if pc >= fi.ncode {
            return None;
        }
        sl(self.b, fi.code + 4 * pc, 4)?;
        Some(u32at(self.b, fi.code + 4 * pc))
    }

    /// load and verify an image. `resolve` turns an import name into a builtin id; the ids go to
    /// `ids` (one per import).
    pub fn load(
        b: &'p [u8],
        resolve: &mut dyn FnMut(&[u8]) -> Option<u16>,
        ids: &mut [u16; MAX_IMPORTS],
    ) -> Result<Image<'p>, Fault> {
        let fault = |code, func, pc| Fault { code, func, pc };
        let im = Image::raw(b);
        im.check_header().map_err(|e| fault(e, 0, 0))?;
        im.check_consts().map_err(|e| fault(e, 0, 0))?;
        im.check_imports(resolve, ids).map_err(|(e, i)| fault(e, 0, i))?;
        for f in 0..im.nfuncs {
            im.check_func(f)?;
        }
        Ok(im)
    }

    fn check_header(&self) -> Result<(), Error> {
        let b = self.b;
        if b.len() < HEADER || &b[0..4] != b"L32B" || b[4] != 1 || b[5] != 0 {
            return Err(Error::BadImage);
        }
        if u32at(b, 16) as usize != b.len() || u32at(b, 20) != 0 || u16at(b, 6) == 0 {
            return Err(Error::BadImage);
        }
        if self.nfuncs > MAX_PER_MODULE || self.nconsts > MAX_PER_MODULE {
            return Err(Error::BadImage);
        }
        if self.nimports as usize > MAX_IMPORTS || self.data_start() > b.len() {
            return Err(Error::BadImage);
        }
        if self.name != 0xffff && self.kstr(self.name).is_none() {
            return Err(Error::BadImage);
        }
        Ok(())
    }

    fn check_consts(&self) -> Result<(), Error> {
        let ds = self.data_start();
        for i in 0..self.nconsts {
            let o = u32at(self.b, HEADER + 4 * i as usize) as usize;
            if o < ds || self.konst(i).is_none() {
                return Err(Error::BadImage);
            }
        }
        if self.name != 0xffff && self.kstr(self.name).is_none() {
            return Err(Error::BadImage);
        }
        Ok(())
    }

    fn check_imports(
        &self,
        resolve: &mut dyn FnMut(&[u8]) -> Option<u16>,
        ids: &mut [u16; MAX_IMPORTS],
    ) -> Result<(), (Error, u16)> {
        for i in 0..self.nimports {
            let o = u32at(self.b, self.import_index() + 4 * i as usize) as usize;
            if o < self.data_start() {
                return Err((Error::BadImage, 0));
            }
            let name = self.import_name(i).ok_or((Error::BadImage, 0))?;
            ids[i as usize] = resolve(name).ok_or((Error::UnknownNative, i))?;
        }
        Ok(())
    }

    fn check_func(&self, f: u16) -> Result<(), Fault> {
        let bad = |code| Fault { code, func: f, pc: 0 };
        let fi = self.func(f).ok_or(bad(Error::BadImage))?;
        if fi.nregs as usize > MAX_REGS || fi.nparams > fi.nregs {
            return Err(bad(Error::BadImage));
        }
        let end = fi.ncode.checked_mul(4).and_then(|n| fi.code.checked_add(n));
        if fi.ncode == 0 || fi.code % 4 != 0 || fi.code < self.data_start() {
            return Err(bad(Error::BadImage));
        }
        if end.is_none_or(|e| e > self.b.len()) {
            return Err(bad(Error::BadImage));
        }
        if fi.lines != 0 && !self.lines_ok(fi.lines) {
            return Err(bad(Error::BadImage));
        }
        for pc in 0..fi.ncode {
            let w = self.instr(&fi, pc).unwrap_or(0);
            if !self.ins_ok(&fi, pc, w) {
                return Err(Fault { code: Error::BadCode, func: f, pc: pc as u16 });
            }
        }
        let last = self.instr(&fi, fi.ncode - 1).unwrap_or(0);
        if !matches!(opc(last), RETURN | JMP) {
            return Err(Fault { code: Error::BadCode, func: f, pc: (fi.ncode - 1) as u16 });
        }
        Ok(())
    }

    fn lines_ok(&self, o: usize) -> bool {
        if o < self.data_start() {
            return false;
        }
        let n = u16at(self.b, o) as usize;
        sl(self.b, o + 2, 4 * n).is_some()
    }

    /// check one instruction (the table of design.md, 5)
    fn ins_ok(&self, fi: &FuncInfo, pc: usize, w: u32) -> bool {
        let nr = fi.nregs as usize;
        let (a, b, c, bx) = (fa(w), fb(w), fc(w), fbx(w));
        let r = |x: usize| x < nr;
        let ks = |x: usize| x < 0x10000 && self.kstr(x as u16).is_some();
        let jump = |t: i64| t >= 0 && (t as usize) < fi.ncode;
        let target = pc as i64 + 1 + fsbx(w) as i64;
        let skip_ok = pc + 2 < fi.ncode;
        match opc(w) {
            MOVE => r(a) && r(b),
            LOADK => r(a) && bx < self.nconsts as usize,
            LOADI | NEWTABLE => r(a),
            LOADNIL => r(a + b),
            LOADBOOL => r(a) && (c == 0 || skip_ok),
            GETSLOT | SETSLOT => r(a) && bx < self.nslots as usize,
            GETGLOBAL | SETGLOBAL => r(a) && ks(bx),
            GETFUNC => r(a) && bx < self.nfuncs as usize,
            GETNAT => r(a) && bx < self.nimports as usize,
            GETTABLE | SETTABLE => r(a) && r(b) && r(c),
            GETFIELD => r(a) && r(b) && ks(c),
            SETFIELD => r(a) && ks(b) && r(c),
            SETLIST => r(a) && (b == 0 || r(a + b)),
            SELF => r(a + 1) && r(b) && ks(c),
            ADD..=SHR => r(a) && r(b) && r(c),
            UNM..=LEN => r(a) && r(b),
            CONCAT => r(a) && r(b) && r(c) && b <= c,
            JMP => jump(target),
            EQ | LT | LE => r(b) && r(c) && skip_ok,
            TEST => r(a) && skip_ok,
            TESTSET => r(a) && r(b) && skip_ok,
            CALL => r(a) && (b == 0 || r(a + b - 1)) && (c < 2 || r(a + c - 2)),
            RETURN => r(a) && (b < 2 || r(a + b - 2)),
            FORPREP | FORLOOP | IPAIRS | PAIRS => r(a + 3) && jump(target),
            _ => false,
        }
    }
}

/// the source line of instruction pc of function func, when the image has lines
pub fn line_of(image: &[u8], func: u16, pc: u16) -> Option<u16> {
    let im = Image::raw(image);
    let fi = im.func(func)?;
    if fi.lines == 0 {
        return None;
    }
    let n = u16at(image, fi.lines) as usize;
    let mut line = None;
    for i in 0..n {
        let o = fi.lines + 2 + 4 * i;
        if u16at(image, o) > pc {
            break;
        }
        line = Some(u16at(image, o + 2));
    }
    line
}
