// modules (docs/design.md, 6): `require` loads more images into one machine. each module has its
// own image, its own range of slots in the stack, and a result cell (the value of its main
// chunk). function and string values carry the module number in their top 4 bits.

use crate::ctx::Ctx;
use crate::error::{Error, Fault};
use crate::image::{FuncInfo, Image, KStrs, MAX_IMPORTS};
use crate::value::Value;
use crate::vm::Vm;
use crate::builtins;

/// module 0 is the main image; `require` can load 15 more
pub const MAX_MODULES: usize = 16;

/// where string constants of all loaded modules are found
macro_rules! view {
    ($s:expr) => {
        &$crate::modules::View { m0: &$s.img, rest: &$s.mods.imgs }
    };
}

pub(crate) struct View<'x, 'p> {
    pub m0: &'x Image<'p>,
    pub rest: &'x [Option<Image<'p>>],
}

impl KStrs for View<'_, '_> {
    fn string(&self, id: u16) -> Option<&[u8]> {
        let (m, i) = ((id >> 12) as usize, id & 0xfff);
        if m == 0 {
            self.m0.kstr(i)
        } else {
            self.rest.get(m - 1)?.as_ref()?.kstr(i)
        }
    }
}

const NONE: u8 = 0;
const LOADING: u8 = 1;
const DONE: u8 = 2;
const FAILED: u8 = 3;

pub(crate) struct Mods<'p> {
    pub imgs: [Option<Image<'p>>; MAX_MODULES - 1],
    names: [&'p [u8]; MAX_MODULES - 1],
    state: [u8; MAX_MODULES],
    pub sbase: [u16; MAX_MODULES],
    arena: &'p mut [u8],
    n: usize,
    slot_next: usize,
    slot_end: usize,
}

impl<'p> Mods<'p> {
    pub fn new(arena: &'p mut [u8], n0: usize, slot_end: usize) -> Mods<'p> {
        let mut state = [NONE; MAX_MODULES];
        state[0] = DONE;
        Mods {
            imgs: [None; MAX_MODULES - 1],
            names: [&[]; MAX_MODULES - 1],
            state,
            sbase: [0; MAX_MODULES],
            arena,
            n: 1,
            slot_next: n0,
            slot_end,
        }
    }
}

impl<'p> Vm<'p, '_> {
    /// the image of module m
    pub(crate) fn image(&self, m: usize) -> Option<Image<'p>> {
        if m == 0 {
            Some(self.img)
        } else {
            *self.mods.imgs.get(m - 1)?
        }
    }

    /// the function table entry of a function id (module in the top 4 bits)
    pub(crate) fn func_info(&self, f: u16) -> Option<FuncInfo> {
        self.image((f >> 12) as usize)?.func(f & 0xfff)
    }

    /// the bytes of string constant `id` of any module
    pub(crate) fn kstr_global(&self, id: u16) -> Option<&'p [u8]> {
        self.image((id >> 12) as usize)?.kstr(id & 0xfff)
    }

    /// the source file name and line of a fault, when the image has them
    pub fn locate(&self, f: &Fault) -> Option<(&'p [u8], u16)> {
        let img = self.image((f.func >> 12) as usize)?;
        let line = crate::image::line_of(img.b, f.func & 0xfff, f.pc)?;
        Some((img.source_name().unwrap_or(&[]), line))
    }

    /// for a fault `call`: the name of the global that was called, when the callee came from a
    /// global (looks backwards from the CALL for the instruction that loaded the callee)
    pub fn callee_global(&self, f: &Fault) -> Option<&'p [u8]> {
        use crate::op::*;
        let img = self.image((f.func >> 12) as usize)?;
        let fi = img.func(f.func & 0xfff)?;
        let call = img.instr(&fi, f.pc as usize)?;
        if opc(call) != CALL {
            return None;
        }
        let a = fa(call);
        for pc in (0..f.pc as usize).rev() {
            let w = img.instr(&fi, pc)?;
            let writes = !matches!(
                opc(w),
                SETSLOT | SETGLOBAL | SETTABLE | SETFIELD | SETLIST | JMP | EQ | LT | LE | TEST | RETURN | FORPREP | FORLOOP
            );
            if writes && fa(w) == a {
                return if opc(w) == GETGLOBAL { img.kstr(fbx(w) as u16) } else { None };
            }
        }
        None
    }

    fn find_module(&self, name: &[u8]) -> Option<usize> {
        (1..self.mods.n).find(|&m| self.mods.names.get(m - 1).is_some_and(|n| *n == name))
    }

    fn cell(&self, m: usize) -> usize {
        self.mods.sbase[m] as usize + self.image(m).map_or(0, |i| i.nslots as usize)
    }

    /// ask the host for the image of `name`, verify it, give it slots; returns its number
    fn load_module(&mut self, host: &mut dyn crate::vm::Host, name: &[u8]) -> Result<usize, Error> {
        let m = self.mods.n;
        let nl = name.len();
        if m >= MAX_MODULES || self.mods.arena.len() <= nl {
            return Err(Error::ModuleLimit);
        }
        self.mods.arena[..nl].copy_from_slice(name);
        let n = host.module(name, &mut self.mods.arena[nl..])?;
        if n > self.mods.arena.len() - nl {
            return Err(Error::ModuleLoad);
        }
        let (nm, rest) = core::mem::take(&mut self.mods.arena).split_at_mut(nl);
        let (im, rest) = rest.split_at_mut(n);
        self.mods.arena = rest;
        let (nm, im): (&'p [u8], &'p [u8]) = (nm, im);
        let mut resolve = |n: &[u8]| {
            builtins::lookup(n).or_else(|| host.lookup(n).filter(|&i| i < 0x8000).map(|i| 0x8000 | i))
        };
        let mut ids = [0u16; MAX_IMPORTS];
        let img = Image::load(im, &mut resolve, &mut ids).map_err(|_| Error::ModuleLoad)?;
        let need = img.nslots as usize + 1;
        if self.mods.slot_next + need > self.mods.slot_end {
            return Err(Error::ModuleLimit);
        }
        self.imports[m] = ids;
        self.mods.sbase[m] = self.mods.slot_next as u16;
        self.mods.slot_next += need;
        self.mods.imgs[m - 1] = Some(img);
        self.mods.names[m - 1] = nm;
        self.mods.state[m] = LOADING;
        self.mods.n += 1;
        Ok(m)
    }
}

impl Ctx<'_, '_, '_> {
    /// `require(name)`: the result of the module's main chunk, run once (nil becomes true)
    pub fn require(&mut self, name: &[u8]) -> Result<Value, Error> {
        let m = match self.prepare(name) {
            Ok(Ok(v)) => return Ok(v),
            Ok(Err(m)) => m,
            Err(e) => {
                // the error value names the module (an error inside the module keeps its own)
                if let Ok(s) = self.str_from(name) {
                    self.set_error(s);
                }
                return Err(e);
            }
        };
        let r = self.call(Value::Func((m as u16) << 12), &[]);
        let v = match r {
            Ok(Value::Nil) => Value::Bool(true),
            Ok(v) => v,
            Err(e) => {
                self.vm.mods.state[m] = FAILED;
                return Err(e);
            }
        };
        let c = self.vm.cell(m);
        self.vm.set_cell(c, v);
        self.vm.mods.state[m] = DONE;
        Ok(v)
    }

    /// Ok(Ok(value)): already loaded; Ok(Err(m)): module m is loaded and has to run
    fn prepare(&mut self, name: &[u8]) -> Result<Result<Value, usize>, Error> {
        if let Some(m) = self.vm.find_module(name) {
            return match self.vm.mods.state[m] {
                DONE => Ok(Ok(self.vm.get(self.vm.cell(m)))),
                LOADING => Err(Error::ModuleCycle),
                _ => Err(Error::ModuleLoad),
            };
        }
        let host = self.host.as_deref_mut().ok_or(Error::Call)?;
        Ok(Err(self.vm.load_module(host, name)?))
    }
}
