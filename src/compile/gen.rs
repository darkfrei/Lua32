// code generation: expression descriptors, registers, jump lists. a port of the ideas of lcode.c
// (Lua 5.1 style: an expression is not turned into code until its place is known). the machine
// has no constant operands, so every operand is a register.

use super::zone::*;
use super::{Code, Cx, R};
use crate::num;
use crate::op::*;

pub(crate) const NO_JUMP: i32 = -1;
const NO_REG: i32 = 255;
const MAXREGS: i32 = 250;
pub(crate) const MAXCODE: i32 = 30000;

#[derive(Clone, Copy)]
pub(crate) struct Block {
    pub breaklist: i32,
    pub nscope: usize,
    pub isloop: bool,
}

impl Block {
    pub const NONE: Block = Block { breaklist: NO_JUMP, nscope: 0, isloop: false };
}

/// the state of the function that is being translated
#[derive(Clone, Copy)]
pub(crate) struct Fs {
    pub code: usize,
    pub lines: usize,
    pub freereg: i32,
    pub nactvar: i32,
    pub maxreg: i32,
    pub jpc: i32,
    pub lasttarget: i32,
    pub scope_base: usize,
    pub block_base: usize,
    pub in_func: bool,
    pub nparams: i32,
}

impl Fs {
    pub fn main() -> Fs {
        Fs {
            code: MCODE,
            lines: MLINES,
            freereg: 0,
            nactvar: 0,
            maxreg: 2,
            jpc: NO_JUMP,
            lasttarget: 0,
            scope_base: 0,
            block_base: 0,
            in_func: false,
            nparams: 0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum K {
    Void,
    Nil,
    True,
    False,
    Int,
    Float,
    Str,
    Local,
    Slot,
    Global,
    Native,
    Field,
    Index,
    Jmp,
    Reloc,
    NonReloc,
    Call,
}

/// an expression that has not been turned into code yet (see K for what info and aux mean)
#[derive(Clone, Copy)]
pub(crate) struct Exp {
    pub k: K,
    pub info: i32,
    pub aux: i32,
    pub t: i32,
    pub f: i32,
}

impl Exp {
    pub fn new(k: K, info: i32) -> Exp {
        Exp { k, info, aux: 0, t: NO_JUMP, f: NO_JUMP }
    }
    pub fn has_jumps(&self) -> bool {
        self.t != self.f
    }
    pub fn is_numeral(&self) -> bool {
        matches!(self.k, K::Int | K::Float) && !self.has_jumps()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bin {
    Add,
    Sub,
    Mul,
    Mod,
    Pow,
    Div,
    IDiv,
    BAnd,
    BOr,
    BXor,
    Shl,
    Shr,
    Concat,
    Ne,
    Eq,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Un {
    Minus,
    BNot,
    Not,
    Len,
}

fn ins(op: u8, a: i32, b: i32, c: i32) -> u32 {
    op as u32 | ((a as u32) & 0xff) << 8 | ((b as u32) & 0xff) << 16 | ((c as u32) & 0xff) << 24
}

fn is_test(op: u8) -> bool {
    matches!(op, EQ | LT | LE | TEST | TESTSET)
}

fn sbx_of(w: u32) -> i32 {
    ((w >> 16) as u16 as i16) as i32
}

fn bin_op(op: Bin) -> u8 {
    match op {
        Bin::Add => ADD,
        Bin::Sub => SUB,
        Bin::Mul => MUL,
        Bin::Mod => MOD,
        Bin::Pow => POW,
        Bin::Div => DIV,
        Bin::IDiv => IDIV,
        Bin::BAnd => BAND,
        Bin::BOr => BOR,
        Bin::BXor => BXOR,
        Bin::Shl => SHL,
        Bin::Shr => SHR,
        _ => CONCAT,
    }
}

/// the value of a numeral expression
fn numval(e: &Exp) -> num::Num {
    if e.k == K::Int {
        num::Num::Int(e.info)
    } else {
        num::Num::Float(f32::from_bits(e.info as u32))
    }
}

fn float_of(n: num::Num) -> f32 {
    match n {
        num::Num::Int(i) => i as f32,
        num::Num::Float(f) => f,
    }
}

impl Cx<'_, '_> {
    // code buffer

    pub(crate) fn pc(&self) -> i32 {
        (self.z.len(self.fs.code) / 4) as i32
    }

    pub(crate) fn word(&self, pc: i32) -> u32 {
        self.z.word(self.fs.code, pc.max(0) as usize)
    }

    pub(crate) fn set_word(&mut self, pc: i32, w: u32) {
        self.z.set_word(self.fs.code, pc.max(0) as usize, w);
    }

    fn add_line(&mut self, pc: i32) -> R<()> {
        let line = self.lastline.min(65535) as u16;
        let n = self.z.len(self.fs.lines);
        let last = self.z.start(self.fs.lines) + n;
        if n == 0 || self.z.u16_at(last - 2) != line {
            self.z.push(self.fs.lines, &(pc as u16).to_le_bytes())?;
            self.z.push(self.fs.lines, &line.to_le_bytes())?;
        }
        Ok(())
    }

    /// the line of the last instruction becomes `line`
    pub(crate) fn fix_line(&mut self, line: u32) -> R<()> {
        let pc = self.pc() - 1;
        let line = line.min(65535) as u16;
        let n = self.z.len(self.fs.lines);
        if n < 4 || pc < 0 {
            return Ok(());
        }
        let a = self.z.start(self.fs.lines) + n - 4;
        if self.z.u16_at(a + 2) == line {
            return Ok(());
        }
        if self.z.u16_at(a) as i32 == pc {
            self.z.set16(a + 2, line);
            return Ok(());
        }
        self.z.push(self.fs.lines, &(pc as u16).to_le_bytes())?;
        self.z.push(self.fs.lines, &line.to_le_bytes())
    }

    pub(crate) fn emit(&mut self, w: u32) -> R<i32> {
        self.discharge_jpc();
        let pc = self.pc();
        if pc >= MAXCODE {
            return Err(Code::TooLong);
        }
        self.z.push(self.fs.code, &w.to_le_bytes())?;
        self.add_line(pc)?;
        Ok(pc)
    }

    pub(crate) fn emit_abc(&mut self, op: u8, a: i32, b: i32, c: i32) -> R<i32> {
        self.emit(ins(op, a, b, c))
    }

    pub(crate) fn emit_abx(&mut self, op: u8, a: i32, bx: i32) -> R<i32> {
        self.emit(op as u32 | ((a as u32) & 0xff) << 8 | ((bx as u32) & 0xffff) << 16)
    }

    fn remove_last(&mut self) {
        let pc = self.pc() - 1;
        if pc < 0 {
            return;
        }
        self.z.shrink(self.fs.code, 4);
        let n = self.z.len(self.fs.lines);
        if n >= 4 && self.z.u16_at(self.z.start(self.fs.lines) + n - 4) as i32 == pc {
            self.z.shrink(self.fs.lines, 4);
        }
    }

    // jumps

    fn get_jump(&self, pc: i32) -> i32 {
        let off = sbx_of(self.word(pc));
        if off == NO_JUMP {
            NO_JUMP
        } else {
            pc + 1 + off
        }
    }

    fn fix_jump(&mut self, pc: i32, dest: i32) {
        let off = dest - (pc + 1);
        let w = self.word(pc);
        self.set_word(pc, (w & 0xffff) | ((off as i16 as u16 as u32) << 16));
    }

    pub(crate) fn get_label(&mut self) -> i32 {
        self.fs.lasttarget = self.pc();
        self.pc()
    }

    pub(crate) fn jump(&mut self) -> R<i32> {
        let jpc = self.fs.jpc;
        self.fs.jpc = NO_JUMP;
        let j = self.emit(JMP as u32 | (0xffffu32 << 16))?;
        Ok(self.concat(j, jpc))
    }

    pub(crate) fn concat(&mut self, l1: i32, l2: i32) -> i32 {
        if l2 == NO_JUMP {
            return l1;
        }
        if l1 == NO_JUMP {
            return l2;
        }
        let mut list = l1;
        loop {
            let next = self.get_jump(list);
            if next == NO_JUMP {
                break;
            }
            list = next;
        }
        self.fix_jump(list, l2);
        l1
    }

    fn jump_control(&self, pc: i32) -> i32 {
        if pc >= 1 && is_test(opc(self.word(pc - 1))) {
            pc - 1
        } else {
            pc
        }
    }

    fn patch_test_reg(&mut self, node: i32, reg: i32) -> bool {
        let at = self.jump_control(node);
        let w = self.word(at);
        if opc(w) != TESTSET {
            return false;
        }
        if reg != NO_REG && reg != fb(w) as i32 {
            self.set_word(at, (w & !0xff00) | ((reg as u32) & 0xff) << 8);
        } else {
            self.set_word(at, ins(TEST, fb(w) as i32, 0, fc(w) as i32));
        }
        true
    }

    fn remove_values(&mut self, mut list: i32) {
        while list != NO_JUMP {
            self.patch_test_reg(list, NO_REG);
            list = self.get_jump(list);
        }
    }

    pub(crate) fn patch_list_aux(&mut self, mut list: i32, vtarget: i32, reg: i32, dtarget: i32) {
        while list != NO_JUMP {
            let next = self.get_jump(list);
            if self.patch_test_reg(list, reg) {
                self.fix_jump(list, vtarget);
            } else {
                self.fix_jump(list, dtarget);
            }
            list = next;
        }
    }

    fn discharge_jpc(&mut self) {
        let pc = self.pc();
        let l = self.fs.jpc;
        self.patch_list_aux(l, pc, NO_REG, pc);
        self.fs.jpc = NO_JUMP;
    }

    pub(crate) fn patch_list(&mut self, list: i32, target: i32) {
        if target == self.pc() {
            self.patch_to_here(list);
        } else {
            self.patch_list_aux(list, target, NO_REG, target);
        }
    }

    pub(crate) fn patch_to_here(&mut self, list: i32) {
        self.get_label();
        let j = self.fs.jpc;
        self.fs.jpc = self.concat(j, list);
    }

    // registers

    pub(crate) fn check_stack(&mut self, n: i32) -> R<()> {
        let new = self.fs.freereg + n;
        if new > self.fs.maxreg {
            if new > MAXREGS {
                return Err(Code::TooManyRegisters);
            }
            self.fs.maxreg = new;
        }
        Ok(())
    }

    pub(crate) fn reserve_regs(&mut self, n: i32) -> R<()> {
        self.check_stack(n)?;
        self.fs.freereg += n;
        Ok(())
    }

    fn free_reg(&mut self, reg: i32) {
        if reg >= self.fs.nactvar {
            self.fs.freereg -= 1;
        }
    }

    pub(crate) fn free_exp(&mut self, e: &Exp) {
        if e.k == K::NonReloc {
            self.free_reg(e.info);
        }
    }

    fn free_two(&mut self, a: &Exp, b: &Exp) {
        let (ra, rb) = (if a.k == K::NonReloc { a.info } else { -1 }, if b.k == K::NonReloc { b.info } else { -1 });
        if ra > rb {
            self.free_exp(a);
            self.free_exp(b);
        } else {
            self.free_exp(b);
            self.free_exp(a);
        }
    }

    // loading values

    pub(crate) fn code_nil(&mut self, from: i32, n: i32) -> R<()> {
        let pc = self.pc();
        if pc > self.fs.lasttarget {
            if pc == 0 {
                if from >= self.fs.nactvar {
                    return Ok(());
                }
            } else {
                let w = self.word(pc - 1);
                if opc(w) == LOADNIL {
                    let pf = fa(w) as i32;
                    let pl = pf + fb(w) as i32;
                    if pf <= from && from <= pl + 1 {
                        if from + n - 1 > pl {
                            let nw = (w & !0x00ff_0000) | ((from + n - 1 - pf) as u32) << 16;
                            self.set_word(pc - 1, nw);
                        }
                        return Ok(());
                    }
                }
            }
        }
        self.emit_abc(LOADNIL, from, n - 1, 0).map(|_| ())
    }

    pub(crate) fn load_int(&mut self, reg: i32, v: i32) -> R<()> {
        if (-32768..=32767).contains(&v) {
            self.emit_abx(LOADI, reg, v & 0xffff)?;
        } else {
            let k = self.k_int(v)?;
            self.emit_abx(LOADK, reg, k as i32)?;
        }
        Ok(())
    }

    pub(crate) fn ret(&mut self, first: i32, nret: i32) -> R<()> {
        if first + 1 > self.fs.maxreg {
            self.fs.maxreg = first + 1;
        }
        self.emit_abc(RETURN, first, nret + 1, 0).map(|_| ())
    }

    pub(crate) fn set_returns(&mut self, e: &Exp, n: i32) {
        if e.k == K::Call {
            let w = self.word(e.info);
            self.set_word(e.info, (w & 0x00ff_ffff) | (((n + 1) as u32) & 0xff) << 24);
        }
    }

    pub(crate) fn set_one_ret(&mut self, e: &mut Exp) {
        if e.k == K::Call {
            e.k = K::NonReloc;
            e.info = fa(self.word(e.info)) as i32;
        }
    }

    pub(crate) fn discharge_vars(&mut self, e: &mut Exp) -> R<()> {
        match e.k {
            K::Local => e.k = K::NonReloc,
            K::Slot => {
                e.info = self.emit_abx(GETSLOT, 0, e.info)?;
                e.k = K::Reloc;
            }
            K::Global => {
                e.info = self.emit_abx(GETGLOBAL, 0, e.info)?;
                e.k = K::Reloc;
            }
            K::Native => {
                e.info = self.emit_abx(GETNAT, 0, e.info)?;
                e.k = K::Reloc;
            }
            K::Field => {
                self.free_reg(e.info);
                e.info = self.emit_abc(GETFIELD, 0, e.info, e.aux)?;
                e.k = K::Reloc;
            }
            K::Index => {
                if e.aux > e.info {
                    self.free_reg(e.aux);
                    self.free_reg(e.info);
                } else {
                    self.free_reg(e.info);
                    self.free_reg(e.aux);
                }
                e.info = self.emit_abc(GETTABLE, 0, e.info, e.aux)?;
                e.k = K::Reloc;
            }
            K::Call => self.set_one_ret(e),
            _ => {}
        }
        Ok(())
    }

    fn discharge2reg(&mut self, e: &mut Exp, reg: i32) -> R<()> {
        self.discharge_vars(e)?;
        match e.k {
            K::Nil => self.code_nil(reg, 1)?,
            K::False | K::True => {
                self.emit_abc(LOADBOOL, reg, (e.k == K::True) as i32, 0)?;
            }
            K::Str => {
                self.emit_abx(LOADK, reg, e.info)?;
            }
            K::Float => {
                let k = self.k_float(e.info as u32)?;
                self.emit_abx(LOADK, reg, k as i32)?;
            }
            K::Int => self.load_int(reg, e.info)?,
            K::Reloc => {
                let w = self.word(e.info);
                self.set_word(e.info, (w & !0xff00) | ((reg as u32) & 0xff) << 8);
            }
            K::NonReloc => {
                if reg != e.info {
                    self.emit_abc(MOVE, reg, e.info, 0)?;
                }
            }
            _ => return Ok(()),
        }
        e.info = reg;
        e.k = K::NonReloc;
        Ok(())
    }

    fn discharge2anyreg(&mut self, e: &mut Exp) -> R<()> {
        if e.k != K::NonReloc {
            self.reserve_regs(1)?;
            let r = self.fs.freereg - 1;
            self.discharge2reg(e, r)?;
        }
        Ok(())
    }

    fn code_label(&mut self, a: i32, b: i32, jump: i32) -> R<i32> {
        self.get_label();
        self.emit_abc(LOADBOOL, a, b, jump)
    }

    fn need_value(&self, mut list: i32) -> bool {
        while list != NO_JUMP {
            let at = self.jump_control(list);
            if opc(self.word(at)) != TESTSET {
                return true;
            }
            list = self.get_jump(list);
        }
        false
    }

    fn exp2reg(&mut self, e: &mut Exp, reg: i32) -> R<()> {
        self.discharge2reg(e, reg)?;
        if e.k == K::Jmp {
            e.t = self.concat(e.t, e.info);
        }
        if e.has_jumps() {
            let (mut p_f, mut p_t) = (NO_JUMP, NO_JUMP);
            if self.need_value(e.t) || self.need_value(e.f) {
                let fj = if e.k == K::Jmp { NO_JUMP } else { self.jump()? };
                p_f = self.code_label(reg, 0, 1)?;
                p_t = self.code_label(reg, 1, 0)?;
                self.patch_to_here(fj);
            }
            let fin = self.get_label();
            self.patch_list_aux(e.f, fin, reg, p_f);
            self.patch_list_aux(e.t, fin, reg, p_t);
        }
        e.f = NO_JUMP;
        e.t = NO_JUMP;
        e.info = reg;
        e.k = K::NonReloc;
        Ok(())
    }

    pub(crate) fn exp2nextreg(&mut self, e: &mut Exp) -> R<()> {
        self.discharge_vars(e)?;
        self.free_exp(e);
        self.reserve_regs(1)?;
        let r = self.fs.freereg - 1;
        self.exp2reg(e, r)
    }

    pub(crate) fn exp2anyreg(&mut self, e: &mut Exp) -> R<i32> {
        self.discharge_vars(e)?;
        if e.k == K::NonReloc {
            if !e.has_jumps() {
                return Ok(e.info);
            }
            if e.info >= self.fs.nactvar {
                let r = e.info;
                self.exp2reg(e, r)?;
                return Ok(e.info);
            }
        }
        self.exp2nextreg(e)?;
        Ok(e.info)
    }

    pub(crate) fn exp2val(&mut self, e: &mut Exp) -> R<()> {
        if e.has_jumps() {
            self.exp2anyreg(e)?;
            Ok(())
        } else {
            self.discharge_vars(e)
        }
    }

    pub(crate) fn store_var(&mut self, var: &Exp, ex: &mut Exp) -> R<()> {
        match var.k {
            K::Local => {
                self.free_exp(ex);
                return self.exp2reg(ex, var.info);
            }
            K::Slot => {
                let r = self.exp2anyreg(ex)?;
                self.emit_abx(SETSLOT, r, var.info)?;
            }
            K::Global => {
                let r = self.exp2anyreg(ex)?;
                self.emit_abx(SETGLOBAL, r, var.info)?;
            }
            K::Field => {
                let r = self.exp2anyreg(ex)?;
                self.emit_abc(SETFIELD, var.info, var.aux, r)?;
            }
            K::Index => {
                let r = self.exp2anyreg(ex)?;
                self.emit_abc(SETTABLE, var.info, var.aux, r)?;
            }
            _ => return Err(Code::Syntax),
        }
        self.free_exp(ex);
        Ok(())
    }

    /// t[k]: t is in a register
    pub(crate) fn indexed(&mut self, t: &mut Exp, k: &mut Exp) -> R<()> {
        if k.k == K::Str && k.info <= 255 && !k.has_jumps() {
            t.aux = k.info;
            t.k = K::Field;
        } else {
            t.aux = self.exp2anyreg(k)?;
            t.k = K::Index;
        }
        Ok(())
    }

    pub(crate) fn self_(&mut self, e: &mut Exp, key: &Exp) -> R<()> {
        self.exp2anyreg(e)?;
        let ereg = e.info;
        self.free_exp(e);
        e.info = self.fs.freereg;
        e.k = K::NonReloc;
        self.reserve_regs(2)?;
        if key.info > 255 {
            return Err(Code::TooManyConsts);
        }
        self.emit_abc(SELF, e.info, ereg, key.info).map(|_| ())
    }

    // conditions

    fn invert_jump(&mut self, e: &Exp) {
        let at = self.jump_control(e.info);
        let w = self.word(at);
        let a = fa(w) as u32;
        self.set_word(at, (w & !0xff00) | ((a ^ 1) << 8));
    }

    fn jump_on_cond(&mut self, e: &mut Exp, cond: i32) -> R<i32> {
        if e.k == K::Reloc {
            let w = self.word(e.info);
            if opc(w) == NOT {
                self.remove_last();
                self.emit_abc(TEST, fb(w) as i32, 0, (cond == 0) as i32)?;
                return self.jump();
            }
        }
        self.discharge2anyreg(e)?;
        self.free_exp(e);
        self.emit_abc(TESTSET, NO_REG, e.info, cond)?;
        self.jump()
    }

    pub(crate) fn go_if_true(&mut self, e: &mut Exp) -> R<()> {
        self.discharge_vars(e)?;
        let pc = match e.k {
            K::Jmp => {
                self.invert_jump(e);
                e.info
            }
            K::Str | K::Int | K::Float | K::True => NO_JUMP,
            K::False => self.jump()?,
            _ => self.jump_on_cond(e, 0)?,
        };
        e.f = self.concat(e.f, pc);
        let t = e.t;
        self.patch_to_here(t);
        e.t = NO_JUMP;
        Ok(())
    }

    pub(crate) fn go_if_false(&mut self, e: &mut Exp) -> R<()> {
        self.discharge_vars(e)?;
        let pc = match e.k {
            K::Jmp => e.info,
            K::Nil | K::False => NO_JUMP,
            _ => self.jump_on_cond(e, 1)?,
        };
        e.t = self.concat(e.t, pc);
        let f = e.f;
        self.patch_to_here(f);
        e.f = NO_JUMP;
        Ok(())
    }

    fn code_not(&mut self, e: &mut Exp) -> R<()> {
        self.discharge_vars(e)?;
        match e.k {
            K::Nil | K::False => e.k = K::True,
            K::Str | K::Int | K::Float | K::True => e.k = K::False,
            K::Jmp => self.invert_jump(e),
            K::Reloc | K::NonReloc => {
                self.discharge2anyreg(e)?;
                self.free_exp(e);
                e.info = self.emit_abc(NOT, 0, e.info, 0)?;
                e.k = K::Reloc;
            }
            _ => {}
        }
        core::mem::swap(&mut e.f, &mut e.t);
        let (f, t) = (e.f, e.t);
        self.remove_values(f);
        self.remove_values(t);
        Ok(())
    }

    // operators

    fn fold(&mut self, op: Bin, e1: &mut Exp, e2: &Exp) -> bool {
        if !e1.is_numeral() || !e2.is_numeral() {
            return false;
        }
        use num::Num::{Float, Int};
        let (a, b) = (numval(e1), numval(e2));
        let r = match (op, a, b) {
            (Bin::Add, Int(p), Int(q)) => Int(p.wrapping_add(q)),
            (Bin::Sub, Int(p), Int(q)) => Int(p.wrapping_sub(q)),
            (Bin::Mul, Int(p), Int(q)) => Int(p.wrapping_mul(q)),
            (Bin::Add, _, _) => Float(float_of(a) + float_of(b)),
            (Bin::Sub, _, _) => Float(float_of(a) - float_of(b)),
            (Bin::Mul, _, _) => Float(float_of(a) * float_of(b)),
            (Bin::Div, _, _) if float_of(b) != 0.0 => Float(float_of(a) / float_of(b)),
            (Bin::IDiv, Int(p), Int(q)) => match num::idiv(p, q) {
                Some(v) => Int(v),
                None => return false,
            },
            (Bin::Mod, Int(p), Int(q)) => match num::imod(p, q) {
                Some(v) => Int(v),
                None => return false,
            },
            (Bin::BAnd, Int(p), Int(q)) => Int(p & q),
            (Bin::BOr, Int(p), Int(q)) => Int(p | q),
            (Bin::BXor, Int(p), Int(q)) => Int(p ^ q),
            (Bin::Shl, Int(p), Int(q)) => Int(num::shl(p, q)),
            (Bin::Shr, Int(p), Int(q)) => Int(num::shr(p, q)),
            _ => return false,
        };
        self.set_numeral(e1, r)
    }

    fn set_numeral(&mut self, e: &mut Exp, r: num::Num) -> bool {
        match r {
            num::Num::Int(v) => {
                e.k = K::Int;
                e.info = v;
            }
            num::Num::Float(f) => {
                if f.is_nan() || f == 0.0 {
                    return false;
                }
                e.k = K::Float;
                e.info = f.to_bits() as i32;
            }
        }
        true
    }

    fn code_arith(&mut self, op: Bin, e1: &mut Exp, e2: &mut Exp) -> R<()> {
        if self.fold(op, e1, e2) {
            return Ok(());
        }
        let r2 = self.exp2anyreg(e2)?;
        let r1 = self.exp2anyreg(e1)?;
        self.free_two(e1, e2);
        e1.info = self.emit_abc(bin_op(op), 0, r1, r2)?;
        e1.k = K::Reloc;
        Ok(())
    }

    fn code_unary(&mut self, op: u8, e: &mut Exp) -> R<()> {
        let r = self.exp2anyreg(e)?;
        self.free_exp(e);
        e.info = self.emit_abc(op, 0, r, 0)?;
        e.k = K::Reloc;
        Ok(())
    }

    fn code_comp(&mut self, op: Bin, e1: &mut Exp, e2: &mut Exp) -> R<()> {
        let r2 = self.exp2anyreg(e2)?;
        let r1 = self.exp2anyreg(e1)?;
        self.free_two(e1, e2);
        let (o, a, x, y) = match op {
            Bin::Ne => (EQ, 0, r1, r2),
            Bin::Eq => (EQ, 1, r1, r2),
            Bin::Lt => (LT, 1, r1, r2),
            Bin::Le => (LE, 1, r1, r2),
            Bin::Gt => (LT, 1, r2, r1),
            _ => (LE, 1, r2, r1),
        };
        self.emit_abc(o, a, x, y)?;
        e1.info = self.jump()?;
        e1.k = K::Jmp;
        Ok(())
    }

    pub(crate) fn prefix(&mut self, op: Un, e: &mut Exp, line: u32) -> R<()> {
        match op {
            Un::Minus | Un::BNot => {
                if e.is_numeral() {
                    let folded = match (op, numval(e)) {
                        (Un::Minus, num::Num::Int(v)) => Some(num::Num::Int(v.wrapping_neg())),
                        (Un::Minus, num::Num::Float(f)) => Some(num::Num::Float(-f)),
                        (_, num::Num::Int(v)) => Some(num::Num::Int(!v)),
                        _ => None,
                    };
                    if let Some(r) = folded {
                        if self.set_numeral(e, r) {
                            return Ok(());
                        }
                    }
                }
                self.code_unary(if op == Un::Minus { UNM } else { BNOT }, e)?;
            }
            Un::Not => return self.code_not(e),
            Un::Len => self.code_unary(LEN, e)?,
        }
        self.fix_line(line)
    }

    pub(crate) fn infix(&mut self, op: Bin, v: &mut Exp) -> R<()> {
        match op {
            Bin::And => self.go_if_true(v),
            Bin::Or => self.go_if_false(v),
            Bin::Concat => self.exp2nextreg(v),
            _ => {
                if !v.is_numeral() {
                    self.exp2anyreg(v)?;
                }
                Ok(())
            }
        }
    }

    pub(crate) fn posfix(&mut self, op: Bin, e1: &mut Exp, e2: &mut Exp, line: u32) -> R<()> {
        match op {
            Bin::And => {
                self.discharge_vars(e2)?;
                e2.f = self.concat(e2.f, e1.f);
                *e1 = *e2;
                return Ok(());
            }
            Bin::Or => {
                self.discharge_vars(e2)?;
                e2.t = self.concat(e2.t, e1.t);
                *e1 = *e2;
                return Ok(());
            }
            Bin::Concat => {
                self.exp2val(e2)?;
                if e2.k == K::Reloc && opc(self.word(e2.info)) == CONCAT {
                    self.free_exp(e1);
                    let w = self.word(e2.info);
                    self.set_word(e2.info, (w & !0x00ff_0000) | (e1.info as u32 & 0xff) << 16);
                    e1.k = K::Reloc;
                    e1.info = e2.info;
                } else {
                    self.exp2nextreg(e2)?;
                    let (r1, r2) = (e1.info, e2.info);
                    self.free_two(e1, e2);
                    e1.info = self.emit_abc(CONCAT, 0, r1, r2)?;
                    e1.k = K::Reloc;
                }
            }
            Bin::Ne | Bin::Eq | Bin::Lt | Bin::Le | Bin::Gt | Bin::Ge => self.code_comp(op, e1, e2)?,
            _ => self.code_arith(op, e1, e2)?,
        }
        self.fix_line(line)
    }
}
