// statements and expressions: the parser, modelled on lparser.c. it calls the code generator as
// it goes (gen.rs), so there is no tree.

use super::gen::{Bin, Exp, Fs, Un, K, NO_JUMP};
use super::lex::T;
use super::scope::{Res, HIDDEN, KIND_REG, KIND_SLOT};
use super::zone::*;
use super::{Code, Cx, N_IPAIRS, N_PAIRS, N_SELF, R};
use crate::op::*;

const MAXLHS: usize = 40;
const FIELDS_PER_FLUSH: i32 = 50;
const UNARY_PRIORITY: i32 = 12;

fn un_op(t: T) -> Option<Un> {
    match t {
        T::Minus => Some(Un::Minus),
        T::Not => Some(Un::Not),
        T::Hash => Some(Un::Len),
        T::Tilde => Some(Un::BNot),
        _ => None,
    }
}

fn bin_op(t: T) -> Option<Bin> {
    Some(match t {
        T::Plus => Bin::Add,
        T::Minus => Bin::Sub,
        T::Star => Bin::Mul,
        T::Percent => Bin::Mod,
        T::Caret => Bin::Pow,
        T::Slash => Bin::Div,
        T::DSlash => Bin::IDiv,
        T::Amp => Bin::BAnd,
        T::Pipe => Bin::BOr,
        T::Tilde => Bin::BXor,
        T::Shl => Bin::Shl,
        T::Shr => Bin::Shr,
        T::Concat => Bin::Concat,
        T::Ne => Bin::Ne,
        T::Eq => Bin::Eq,
        T::Lt => Bin::Lt,
        T::Le => Bin::Le,
        T::Gt => Bin::Gt,
        T::Ge => Bin::Ge,
        T::And => Bin::And,
        T::Or => Bin::Or,
        _ => return None,
    })
}

/// left and right priority of a binary operator
fn priority(op: Bin) -> (i32, i32) {
    match op {
        Bin::Add | Bin::Sub => (10, 10),
        Bin::Mul | Bin::Mod | Bin::Div | Bin::IDiv => (11, 11),
        Bin::Pow => (14, 13),
        Bin::BAnd => (6, 6),
        Bin::BOr => (4, 4),
        Bin::BXor => (5, 5),
        Bin::Shl | Bin::Shr => (7, 7),
        Bin::Concat => (9, 8),
        Bin::Eq | Bin::Lt | Bin::Le | Bin::Ne | Bin::Gt | Bin::Ge => (3, 3),
        Bin::And => (2, 2),
        Bin::Or => (1, 1),
    }
}

fn void() -> Exp {
    Exp::new(K::Void, 0)
}

impl Cx<'_, '_> {
    // tokens

    fn test_next(&mut self, t: T) -> R<bool> {
        if self.tok.t == t {
            self.next()?;
            return Ok(true);
        }
        Ok(false)
    }

    fn check_next(&mut self, t: T) -> R<()> {
        if self.tok.t != t {
            return self.fail(Code::Unexpected);
        }
        self.next()
    }

    fn check_name(&mut self) -> R<u16> {
        if self.tok.t != T::Name {
            return self.fail(Code::Unexpected);
        }
        let id = self.tok.a as u16;
        self.next()?;
        Ok(id)
    }

    fn block_follow(&self) -> bool {
        matches!(self.tok.t, T::Else | T::Elseif | T::End | T::Eof | T::Until)
    }

    // names

    fn is_lib(&self, id: u16) -> R<bool> {
        Ok(id <= super::N_HOST && matches!(self.resolve(id)?, Res::Global))
    }

    fn singlevar(&mut self, id: u16, line: u32) -> R<Exp> {
        Ok(match self.resolve(id)? {
            Res::Reg(r) => Exp::new(K::Local, r),
            Res::Slot(s) => Exp::new(K::Slot, s),
            Res::Global => {
                if id <= super::N_HOST {
                    return self.fail_at(Code::LibraryValue, line);
                }
                let g = self.global(id)?;
                Exp::new(K::Global, g as i32)
            }
        })
    }

    /// math.name, string.name, table.name, host.name: a library function or constant
    fn lib_ref(&mut self, id: u16, v: &mut Exp) -> R<()> {
        let line = self.tok.line;
        self.next()?;
        if self.tok.t != T::Dot {
            return self.fail_at(Code::LibraryValue, line);
        }
        self.next()?;
        let fid = self.check_name()?;
        let mut nb = [0u8; 128];
        let n = self.name_copy(fid, &mut nb);
        let name = &nb[..n];
        let prefix: &[u8] = match id {
            super::N_MATH => b"math",
            super::N_STRING => b"string",
            super::N_TABLE => b"table",
            _ => b"host",
        };
        *v = match (id, name) {
            (super::N_MATH, b"pi") => Exp::new(K::Float, core::f32::consts::PI.to_bits() as i32),
            (super::N_MATH, b"huge") => Exp::new(K::Float, f32::INFINITY.to_bits() as i32),
            (super::N_MATH, b"maxinteger") => Exp::new(K::Int, i32::MAX),
            (super::N_MATH, b"mininteger") => Exp::new(K::Int, i32::MIN),
            _ => Exp::new(K::Native, self.import(prefix, name)? as i32),
        };
        Ok(())
    }

    fn str_exp(&mut self, id: u16) -> R<Exp> {
        let mut nb = [0u8; 128];
        let n = self.name_copy(id, &mut nb);
        let k = self.k_str(&nb[..n])?;
        Ok(Exp::new(K::Str, k as i32))
    }

    // expressions

    pub(crate) fn expr(&mut self, v: &mut Exp) -> R<()> {
        self.subexpr(v, 0).map(|_| ())
    }

    fn subexpr(&mut self, v: &mut Exp, limit: i32) -> R<Option<Bin>> {
        self.enter_level()?;
        if let Some(u) = un_op(self.tok.t) {
            let line = self.tok.line;
            self.next()?;
            self.subexpr(v, UNARY_PRIORITY)?;
            self.prefix(u, v, line)?;
        } else {
            self.simple_exp(v)?;
        }
        let mut op = bin_op(self.tok.t);
        while let Some(o) = op {
            let (left, right) = priority(o);
            if left <= limit {
                break;
            }
            let line = self.tok.line;
            self.next()?;
            self.infix(o, v)?;
            let mut v2 = void();
            let next = self.subexpr(&mut v2, right)?;
            self.posfix(o, v, &mut v2, line)?;
            op = next;
        }
        self.leave_level();
        Ok(op)
    }

    fn simple_exp(&mut self, v: &mut Exp) -> R<()> {
        match self.tok.t {
            T::Int => *v = Exp::new(K::Int, self.tok.a as i32),
            T::Float => *v = Exp::new(K::Float, self.tok.a as i32),
            T::Str => {
                let k = self.k_str_region(SCRATCH)?;
                *v = Exp::new(K::Str, k as i32);
            }
            T::Nil => *v = Exp::new(K::Nil, 0),
            T::True => *v = Exp::new(K::True, 0),
            T::False => *v = Exp::new(K::False, 0),
            T::Dots => return self.fail(Code::Varargs),
            T::LBrace => return self.constructor(v),
            T::Function => {
                if self.fs.in_func {
                    return self.fail(Code::NestedFunction);
                }
                let line = self.tok.line;
                self.next()?;
                return self.body(false, line, v);
            }
            _ => return self.suffixed_exp(v),
        }
        self.next()
    }

    fn primary_exp(&mut self, v: &mut Exp) -> R<()> {
        match self.tok.t {
            T::Name => {
                let (id, line) = (self.tok.a as u16, self.tok.line);
                if self.is_lib(id)? {
                    return self.lib_ref(id, v);
                }
                self.next()?;
                *v = self.singlevar(id, line)?;
                Ok(())
            }
            T::LParen => {
                self.next()?;
                self.expr(v)?;
                self.check_next(T::RParen)?;
                self.discharge_vars(v)
            }
            _ => self.fail(Code::Unexpected),
        }
    }

    fn field(&mut self, v: &mut Exp) -> R<()> {
        self.exp2anyreg(v)?;
        self.next()?;
        let id = self.check_name()?;
        let mut key = self.str_exp(id)?;
        self.indexed(v, &mut key)
    }

    pub(crate) fn suffixed_exp(&mut self, v: &mut Exp) -> R<()> {
        self.primary_exp(v)?;
        loop {
            match self.tok.t {
                T::Dot => self.field(v)?,
                T::LBracket => {
                    self.exp2anyreg(v)?;
                    self.next()?;
                    let mut k = void();
                    self.expr(&mut k)?;
                    self.exp2val(&mut k)?;
                    self.check_next(T::RBracket)?;
                    self.indexed(v, &mut k)?;
                }
                T::Colon => {
                    self.next()?;
                    let id = self.check_name()?;
                    let key = self.str_exp(id)?;
                    self.self_(v, &key)?;
                    self.func_args(v)?;
                }
                T::LParen | T::Str | T::LBrace => {
                    self.exp2nextreg(v)?;
                    self.func_args(v)?;
                }
                _ => return Ok(()),
            }
        }
    }

    fn func_args(&mut self, f: &mut Exp) -> R<()> {
        let line = self.tok.line;
        let mut args = void();
        match self.tok.t {
            T::LParen => {
                self.next()?;
                if self.tok.t != T::RParen {
                    self.explist1(&mut args)?;
                    self.set_returns(&args, -1);
                }
                self.check_next(T::RParen)?;
            }
            T::LBrace => self.constructor(&mut args)?,
            T::Str => {
                let k = self.k_str_region(SCRATCH)?;
                args = Exp::new(K::Str, k as i32);
                self.next()?;
            }
            _ => return self.fail(Code::Unexpected),
        }
        let base = f.info;
        let nparams = if args.k == K::Call {
            -1
        } else {
            if args.k != K::Void {
                self.exp2nextreg(&mut args)?;
            }
            self.fs.freereg - (base + 1)
        };
        f.info = self.emit_abc(CALL, base, nparams + 1, 2)?;
        f.k = K::Call;
        self.fix_line(line)?;
        self.fs.freereg = base + 1;
        Ok(())
    }

    fn explist1(&mut self, e: &mut Exp) -> R<i32> {
        self.expr(e)?;
        let mut n = 1;
        while self.test_next(T::Comma)? {
            self.exp2nextreg(e)?;
            self.expr(e)?;
            n += 1;
        }
        Ok(n)
    }

    fn exp1(&mut self) -> R<()> {
        let mut e = void();
        self.expr(&mut e)?;
        self.exp2nextreg(&mut e)
    }

    // table constructors

    fn set_list(&mut self, base: i32, nelems: i32, tostore: i32) -> R<()> {
        let c = (nelems - 1) / FIELDS_PER_FLUSH;
        if c > 255 {
            return Err(Code::TooManyConsts);
        }
        let b = if tostore == -1 { 0 } else { tostore };
        self.emit_abc(SETLIST, base, b, c)?;
        self.fs.freereg = base + 1;
        Ok(())
    }

    fn rec_field(&mut self, treg: i32) -> R<()> {
        let reg = self.fs.freereg;
        let mut key = void();
        if self.tok.t == T::Name {
            let id = self.tok.a as u16;
            self.next()?;
            key = self.str_exp(id)?;
        } else {
            self.next()?;
            self.expr(&mut key)?;
            self.exp2val(&mut key)?;
            self.check_next(T::RBracket)?;
        }
        self.check_next(T::Assign)?;
        let is_field = key.k == K::Str && key.info <= 255 && !key.has_jumps();
        let kreg = if is_field { 0 } else { self.exp2anyreg(&mut key)? };
        let mut val = void();
        self.expr(&mut val)?;
        let vr = self.exp2anyreg(&mut val)?;
        if is_field {
            self.emit_abc(SETFIELD, treg, key.info, vr)?;
        } else {
            self.emit_abc(SETTABLE, treg, kreg, vr)?;
        }
        self.fs.freereg = reg;
        Ok(())
    }

    fn constructor(&mut self, t: &mut Exp) -> R<()> {
        let pc = self.emit_abc(NEWTABLE, 0, 0, 0)?;
        *t = Exp::new(K::Reloc, pc);
        self.exp2nextreg(t)?;
        let treg = t.info;
        let (mut na, mut nh, mut tostore) = (0i32, 0i32, 0i32);
        let mut v = void();
        self.check_next(T::LBrace)?;
        while self.tok.t != T::RBrace {
            if v.k != K::Void {
                self.exp2nextreg(&mut v)?;
                v.k = K::Void;
                if tostore == FIELDS_PER_FLUSH {
                    self.set_list(treg, na, tostore)?;
                    tostore = 0;
                }
            }
            let rec = match self.tok.t {
                T::Name => self.lookahead()? == T::Assign,
                T::LBracket => true,
                _ => false,
            };
            if rec {
                self.rec_field(treg)?;
                nh += 1;
            } else {
                self.expr(&mut v)?;
                na += 1;
                tostore += 1;
            }
            if !(self.test_next(T::Comma)? || self.test_next(T::Semi)?) {
                break;
            }
        }
        self.check_next(T::RBrace)?;
        if tostore != 0 {
            if v.k == K::Call {
                self.set_returns(&v, -1);
                self.set_list(treg, na, -1)?;
                na -= 1;
            } else {
                if v.k != K::Void {
                    self.exp2nextreg(&mut v)?;
                }
                self.set_list(treg, na, tostore)?;
            }
        }
        let w = self.word(pc);
        self.set_word(pc, (w & 0xffff) | (na.min(255) as u32) << 16 | (nh.min(255) as u32) << 24);
        Ok(())
    }

    // statements

    pub(crate) fn chunk(&mut self) -> R<()> {
        self.enter_level()?;
        while !self.block_follow() {
            let last = self.statement()?;
            self.test_next(T::Semi)?;
            self.fs.freereg = self.fs.nactvar;
            if last {
                break;
            }
        }
        self.leave_level();
        Ok(())
    }

    fn block(&mut self) -> R<()> {
        self.enter_block(false)?;
        self.chunk()?;
        self.leave_block();
        Ok(())
    }

    fn statement(&mut self) -> R<bool> {
        match self.tok.t {
            T::Semi => self.next()?,
            T::If => self.if_stat()?,
            T::While => self.while_stat()?,
            T::Do => {
                self.next()?;
                self.block()?;
                self.check_next(T::End)?;
            }
            T::For => self.for_stat()?,
            T::Repeat => self.repeat_stat()?,
            T::Function => self.func_stat()?,
            T::Local => {
                self.next()?;
                if self.tok.t == T::Function {
                    self.local_func()?;
                } else {
                    self.local_stat()?;
                }
            }
            T::Return => {
                self.ret_stat()?;
                return Ok(true);
            }
            T::Break => {
                self.break_stat()?;
                self.next()?;
            }
            T::Goto | T::DColon => return self.fail(Code::Goto),
            _ => self.expr_stat()?,
        }
        Ok(false)
    }

    fn cond(&mut self) -> R<i32> {
        let mut v = void();
        self.expr(&mut v)?;
        if v.k == K::Nil {
            v.k = K::False;
        }
        self.go_if_true(&mut v)?;
        Ok(v.f)
    }

    fn test_then_block(&mut self) -> R<i32> {
        self.next()?;
        let c = self.cond()?;
        self.check_next(T::Then)?;
        self.block()?;
        Ok(c)
    }

    fn if_stat(&mut self) -> R<()> {
        let mut escape = NO_JUMP;
        let mut flist = self.test_then_block()?;
        while self.tok.t == T::Elseif {
            let j = self.jump()?;
            escape = self.concat(escape, j);
            self.patch_to_here(flist);
            flist = self.test_then_block()?;
        }
        if self.tok.t == T::Else {
            let j = self.jump()?;
            escape = self.concat(escape, j);
            self.patch_to_here(flist);
            self.next()?;
            self.block()?;
        } else {
            escape = self.concat(escape, flist);
        }
        self.patch_to_here(escape);
        self.check_next(T::End)
    }

    fn while_stat(&mut self) -> R<()> {
        self.next()?;
        let init = self.get_label();
        let exit = self.cond()?;
        self.enter_block(true)?;
        self.check_next(T::Do)?;
        self.block()?;
        let j = self.jump()?;
        self.patch_list(j, init);
        self.check_next(T::End)?;
        self.leave_block();
        self.patch_to_here(exit);
        Ok(())
    }

    fn repeat_stat(&mut self) -> R<()> {
        let init = self.get_label();
        self.enter_block(true)?;
        self.enter_block(false)?;
        self.next()?;
        self.chunk()?;
        self.check_next(T::Until)?;
        let exit = self.cond()?;
        self.leave_block();
        self.patch_list(exit, init);
        self.leave_block();
        Ok(())
    }

    fn for_stat(&mut self) -> R<()> {
        self.next()?;
        self.enter_block(true)?;
        let name = self.check_name()?;
        match self.tok.t {
            T::Assign => self.for_num(name)?,
            T::Comma | T::In => self.for_list(name)?,
            _ => return self.fail(Code::Unexpected),
        }
        self.check_next(T::End)?;
        self.leave_block();
        Ok(())
    }

    fn for_num(&mut self, var: u16) -> R<()> {
        let base = self.fs.freereg;
        for _ in 0..3 {
            self.new_local(HIDDEN, KIND_REG)?;
        }
        self.new_local(var, KIND_REG)?;
        self.next()?;
        self.exp1()?;
        self.check_next(T::Comma)?;
        self.exp1()?;
        if self.test_next(T::Comma)? {
            self.exp1()?;
        } else {
            let r = self.fs.freereg;
            self.load_int(r, 1)?;
            self.reserve_regs(1)?;
        }
        self.activate(3)?;
        self.check_next(T::Do)?;
        let prep = self.emit_abx(FORPREP, base, 0xffff)?;
        self.enter_block(false)?;
        self.activate(1)?;
        self.reserve_regs(1)?;
        self.get_label();
        self.block()?;
        self.leave_block();
        let lp = self.emit_abx(FORLOOP, base, 0)?;
        self.set_sbx(lp, prep - lp);
        self.set_sbx(prep, lp - prep);
        self.fs.lasttarget = self.pc();
        Ok(())
    }

    fn set_sbx(&mut self, pc: i32, off: i32) {
        let w = self.word(pc);
        self.set_word(pc, (w & 0xffff) | ((off as i16 as u16 as u32) << 16));
    }

    fn for_list(&mut self, k: u16) -> R<()> {
        let base = self.fs.freereg;
        self.new_local(HIDDEN, KIND_REG)?;
        self.new_local(HIDDEN, KIND_REG)?;
        self.new_local(k, KIND_REG)?;
        let v = if self.test_next(T::Comma)? { self.check_name()? } else { HIDDEN };
        if self.tok.t != T::In {
            return self.fail(Code::Unexpected);
        }
        self.new_local(v, KIND_REG)?;
        self.next()?;
        let fname = if self.tok.t == T::Name { self.tok.a as u16 } else { return self.fail(Code::ForIn) };
        if (fname != N_PAIRS && fname != N_IPAIRS) || !matches!(self.resolve(fname)?, Res::Global) {
            return self.fail(Code::ForIn);
        }
        self.next()?;
        self.check_next(T::LParen)?;
        self.exp1()?;
        if self.tok.t != T::RParen {
            return self.fail(Code::ForIn);
        }
        self.next()?;
        let r = self.fs.freereg;
        self.load_int(r, 0)?;
        self.reserve_regs(1)?;
        self.activate(2)?;
        self.check_next(T::Do)?;
        let lp = self.emit_abx(if fname == N_PAIRS { PAIRS } else { IPAIRS }, base, 0)?;
        self.enter_block(false)?;
        self.activate(2)?;
        self.reserve_regs(2)?;
        self.block()?;
        self.leave_block();
        let j = self.jump()?;
        self.patch_list(j, lp);
        let end = self.pc();
        self.set_sbx(lp, end - (lp + 1));
        self.fs.lasttarget = end;
        Ok(())
    }

    fn ret_stat(&mut self) -> R<()> {
        self.next()?;
        let (first, nret);
        if self.block_follow() || self.tok.t == T::Semi {
            first = self.fs.nactvar;
            nret = 0;
        } else {
            let mut e = void();
            let n = self.explist1(&mut e)?;
            if e.k == K::Call {
                self.set_returns(&e, -1);
                first = self.fs.nactvar;
                nret = -1;
            } else if n == 1 {
                first = self.exp2anyreg(&mut e)?;
                nret = 1;
            } else {
                self.exp2nextreg(&mut e)?;
                first = self.fs.nactvar;
                nret = self.fs.freereg - first;
            }
        }
        self.ret(first, nret)
    }

    fn adjust_assign(&mut self, nvars: i32, nexps: i32, e: &mut Exp) -> R<()> {
        let mut extra = nvars - nexps;
        if e.k == K::Call {
            extra += 1;
            if extra < 0 {
                extra = 0;
            }
            self.set_returns(e, extra);
            if extra > 1 {
                self.reserve_regs(extra - 1)?;
            }
        } else {
            if e.k != K::Void {
                self.exp2nextreg(e)?;
            }
            if extra > 0 {
                let reg = self.fs.freereg;
                self.reserve_regs(extra)?;
                self.code_nil(reg, extra)?;
            }
        }
        Ok(())
    }

    fn local_stat(&mut self) -> R<()> {
        let kind = if self.fs.in_func { KIND_REG } else { KIND_SLOT };
        let mut n = 0i32;
        loop {
            let name = self.check_name()?;
            if self.tok.t == T::Lt {
                return self.fail(Code::Attrib);
            }
            self.new_local(name, kind)?;
            n += 1;
            if !self.test_next(T::Comma)? {
                break;
            }
        }
        let base = self.fs.freereg;
        let mut e = void();
        let nexps = if self.test_next(T::Assign)? { self.explist1(&mut e)? } else { 0 };
        self.adjust_assign(n, nexps, &mut e)?;
        if nexps > n {
            self.fs.freereg -= nexps - n;
        }
        if kind == KIND_SLOT {
            let first = self.nscope() - n as usize;
            for i in 0..n {
                let slot = self.pending_val(first + i as usize);
                self.emit_abx(SETSLOT, base + i, slot)?;
            }
            self.fs.freereg = base;
        }
        self.activate(n as usize)
    }

    fn local_func(&mut self) -> R<()> {
        if self.fs.in_func {
            return self.fail(Code::NestedFunction);
        }
        let line = self.tok.line;
        self.next()?;
        let name = self.check_name()?;
        self.new_local(name, KIND_SLOT)?;
        let slot = self.pending_val(self.nscope() - 1);
        self.activate(1)?;
        let mut b = void();
        self.body(false, line, &mut b)?;
        self.store_var(&Exp::new(K::Slot, slot), &mut b)
    }

    fn func_stat(&mut self) -> R<()> {
        if self.fs.in_func {
            return self.fail(Code::NestedFunction);
        }
        let line = self.tok.line;
        self.next()?;
        let (id, nline) = (self.tok.a as u16, self.tok.line);
        self.check_name()?;
        let mut v = self.singlevar(id, nline)?;
        let mut needself = false;
        while self.tok.t == T::Dot {
            self.field(&mut v)?;
        }
        if self.tok.t == T::Colon {
            needself = true;
            self.field(&mut v)?;
        }
        let mut b = void();
        self.body(needself, line, &mut b)?;
        self.store_var(&v, &mut b)?;
        self.fix_line(line)
    }

    fn expr_stat(&mut self) -> R<()> {
        let mut v = void();
        self.suffixed_exp(&mut v)?;
        if self.tok.t == T::Assign || self.tok.t == T::Comma {
            return self.assignment(v);
        }
        if v.k != K::Call {
            return self.fail(Code::Syntax);
        }
        self.set_returns(&v, 0);
        Ok(())
    }

    fn check_assignable(&mut self, v: &Exp) -> R<()> {
        match v.k {
            K::Local | K::Slot | K::Global | K::Field | K::Index => Ok(()),
            K::Native => self.fail(Code::LibraryValue),
            _ => self.fail(Code::Syntax),
        }
    }

    fn check_conflict(&mut self, targets: &mut [Exp], v: &Exp) -> R<()> {
        let extra = self.fs.freereg;
        let mut conflict = false;
        for t in targets.iter_mut() {
            if matches!(t.k, K::Field | K::Index) && t.info == v.info {
                conflict = true;
                t.info = extra;
            }
            if t.k == K::Index && t.aux == v.info {
                conflict = true;
                t.aux = extra;
            }
        }
        if conflict {
            self.emit_abc(MOVE, extra, v.info, 0)?;
            self.reserve_regs(1)?;
        }
        Ok(())
    }

    fn assignment(&mut self, first: Exp) -> R<()> {
        let mut targets = [void(); MAXLHS];
        targets[0] = first;
        let mut n = 1usize;
        self.check_assignable(&first)?;
        while self.test_next(T::Comma)? {
            let mut nv = void();
            self.suffixed_exp(&mut nv)?;
            self.check_assignable(&nv)?;
            if nv.k == K::Local {
                self.check_conflict(&mut targets[..n], &nv)?;
            }
            if n >= MAXLHS {
                return self.fail(Code::TooManyRegisters);
            }
            targets[n] = nv;
            n += 1;
        }
        self.check_next(T::Assign)?;
        let mut e = void();
        let nexps = self.explist1(&mut e)?;
        let mut rest = n;
        if nexps != n as i32 {
            self.adjust_assign(n as i32, nexps, &mut e)?;
            if nexps > n as i32 {
                self.fs.freereg -= nexps - n as i32;
            }
        } else {
            self.set_one_ret(&mut e);
            self.store_var(&targets[n - 1], &mut e)?;
            rest = n - 1;
        }
        for i in (0..rest).rev() {
            let mut d = Exp::new(K::NonReloc, self.fs.freereg - 1);
            self.store_var(&targets[i], &mut d)?;
        }
        Ok(())
    }

    // functions

    /// a function at file level: parameters, body, `end`; the result is GETFUNC
    fn body(&mut self, needself: bool, _line: u32, e: &mut Exp) -> R<()> {
        if self.nf >= 4095 {
            return Err(Code::TooManyConsts);
        }
        let index = self.nf;
        self.nf += 1;
        self.z.push(FUNCS, &[0u8; 8])?;
        let saved = self.fs;
        self.fs = Fs {
            code: FCODE,
            lines: FLINES,
            in_func: true,
            scope_base: self.nscope(),
            block_base: self.nblocks,
            ..Fs::main()
        };
        if needself {
            self.new_local(N_SELF, KIND_REG)?;
            self.activate(1)?;
        }
        self.check_next(T::LParen)?;
        if self.tok.t != T::RParen {
            loop {
                match self.tok.t {
                    T::Name => {
                        let id = self.tok.a as u16;
                        self.new_local(id, KIND_REG)?;
                        self.activate(1)?;
                        self.next()?;
                    }
                    T::Dots => return self.fail(Code::Varargs),
                    _ => return self.fail(Code::Unexpected),
                }
                if !self.test_next(T::Comma)? {
                    break;
                }
            }
        }
        self.fs.nparams = self.fs.nactvar;
        let np = self.fs.nparams;
        self.reserve_regs(np)?;
        self.check_next(T::RParen)?;
        self.chunk()?;
        self.check_next(T::End)?;
        self.ret(0, 0)?;
        self.remove_to(self.fs.scope_base);
        self.finish_func(index)?;
        self.fs = saved;
        let pc = self.emit_abx(GETFUNC, 0, index as i32)?;
        *e = Exp::new(K::Reloc, pc);
        Ok(())
    }

    /// record the function table entry of function `index`; its code goes to the pool
    fn finish_func(&mut self, index: usize) -> R<()> {
        self.set_func_entry(index);
        self.z.move_all(POOL, FCODE)?;
        self.z.move_all(POOL, FLINES)
    }

    pub(crate) fn close_main(&mut self) -> R<()> {
        self.ret(0, 0)?;
        self.set_func_entry(0);
        Ok(())
    }

    fn set_func_entry(&mut self, index: usize) {
        let a = self.z.start(FUNCS) + 8 * index;
        let nlines = (self.z.len(self.fs.lines) / 4) as u16;
        self.z.set8(a, self.fs.nparams as u8);
        self.z.set8(a + 1, self.fs.maxreg as u8);
        self.z.set16(a + 2, nlines);
        self.z.set32(a + 4, self.pc() as u32);
    }

    /// the value of the i-th scope entry (slot or register)
    fn pending_val(&self, i: usize) -> i32 {
        self.z.u16_at(self.z.start(SCOPE) + 8 * i + 4) as i32
    }
}
