// local variables, blocks and name lookup. a local of a function is a register; a local of the
// main chunk is a module slot (functions of the file read it with GETSLOT); the variables of a
// for loop are registers also in the main chunk.

use super::gen::{Block, NO_JUMP};
use super::zone::SCOPE;
use super::{Code, Cx, MAXBLOCKS, R};

const ENTRY: usize = 8;
pub(crate) const HIDDEN: u16 = 0xffff;
const MAXLOCALS: i32 = 200;

pub(crate) const KIND_REG: u8 = 0;
pub(crate) const KIND_SLOT: u8 = 1;

pub(crate) enum Res {
    Reg(i32),
    Slot(i32),
    Global,
}

impl Cx<'_, '_> {
    pub(crate) fn nscope(&self) -> usize {
        self.z.len(SCOPE) / ENTRY
    }

    fn entry(&self, i: usize) -> usize {
        self.z.start(SCOPE) + ENTRY * i
    }

    /// declare a variable (not active until `activate`)
    pub(crate) fn new_local(&mut self, name: u16, kind: u8) -> R<()> {
        let mut val = 0u16;
        if kind == KIND_SLOT {
            if self.nslots >= 0x7ff0 {
                return Err(Code::TooManyLocals);
            }
            val = self.nslots as u16;
            self.nslots += 1;
        }
        let mut e = [0u8; ENTRY];
        e[..2].copy_from_slice(&name.to_le_bytes());
        e[2] = kind;
        e[4..6].copy_from_slice(&val.to_le_bytes());
        self.z.push(SCOPE, &e)
    }

    /// make the last n declared variables active; registers go to the register ones
    pub(crate) fn activate(&mut self, n: usize) -> R<()> {
        let total = self.nscope();
        for i in total.saturating_sub(n)..total {
            let a = self.entry(i);
            self.z.set8(a + 3, 1);
            if self.z.u8_at(a + 2) == KIND_REG {
                if self.fs.nactvar >= MAXLOCALS {
                    return Err(Code::TooManyLocals);
                }
                self.z.set16(a + 4, self.fs.nactvar as u16);
                self.fs.nactvar += 1;
            }
        }
        Ok(())
    }

    /// drop variables down to `len` entries
    pub(crate) fn remove_to(&mut self, len: usize) {
        while self.nscope() > len {
            let a = self.entry(self.nscope() - 1);
            if self.z.u8_at(a + 3) == 1 && self.z.u8_at(a + 2) == KIND_REG {
                self.fs.nactvar -= 1;
            }
            self.z.shrink(SCOPE, ENTRY);
        }
    }

    pub(crate) fn resolve(&self, name: u16) -> R<Res> {
        for i in (0..self.nscope()).rev() {
            let a = self.entry(i);
            if self.z.u8_at(a + 3) != 1 || self.z.u16_at(a) != name {
                continue;
            }
            let (kind, val) = (self.z.u8_at(a + 2), self.z.u16_at(a + 4) as i32);
            if kind == KIND_SLOT {
                return Ok(Res::Slot(val));
            }
            if i < self.fs.scope_base {
                return Err(Code::Capture);
            }
            return Ok(Res::Reg(val));
        }
        Ok(Res::Global)
    }

    // blocks

    pub(crate) fn enter_block(&mut self, isloop: bool) -> R<()> {
        if self.nblocks >= MAXBLOCKS {
            return Err(Code::TooDeep);
        }
        self.blocks[self.nblocks] = Block { breaklist: NO_JUMP, nscope: self.nscope(), isloop };
        self.nblocks += 1;
        Ok(())
    }

    pub(crate) fn leave_block(&mut self) {
        if self.nblocks == 0 {
            return;
        }
        self.nblocks -= 1;
        let b = self.blocks[self.nblocks];
        self.remove_to(b.nscope);
        self.fs.freereg = self.fs.nactvar;
        self.patch_to_here(b.breaklist);
    }

    pub(crate) fn break_stat(&mut self) -> R<()> {
        let mut i = self.nblocks;
        while i > self.fs.block_base {
            i -= 1;
            if self.blocks[i].isloop {
                let j = self.jump()?;
                let old = self.blocks[i].breaklist;
                self.blocks[i].breaklist = self.concat(old, j);
                return Ok(());
            }
        }
        Err(Code::BreakOutside)
    }

    pub(crate) fn enter_level(&mut self) -> R<()> {
        self.depth += 1;
        if self.depth > 100 {
            return Err(Code::TooDeep);
        }
        Ok(())
    }

    pub(crate) fn leave_level(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }
}
