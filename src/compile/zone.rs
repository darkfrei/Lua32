// the work area of the translator: one byte slice cut into regions that grow on demand.
// region i lies after region i-1; growing a region moves the later ones up (copy_within), so
// the regions that grow most often come last. everything is bounds checked; no panic.

use super::Code;

pub const WIN: usize = 0;
pub const NAMES: usize = 1;
pub const CONSTS: usize = 2;
pub const IMPORTS: usize = 3;
pub const FUNCS: usize = 4;
pub const POOL: usize = 5;
pub const MCODE: usize = 6;
pub const MLINES: usize = 7;
pub const FCODE: usize = 8;
pub const FLINES: usize = 9;
pub const SCOPE: usize = 10;
pub const SCRATCH: usize = 11;
pub const NREG: usize = 12;

pub struct Zone<'w> {
    mem: &'w mut [u8],
    ends: [usize; NREG],
}

impl<'w> Zone<'w> {
    pub fn new(mem: &'w mut [u8]) -> Zone<'w> {
        Zone { mem, ends: [0; NREG] }
    }

    pub fn start(&self, r: usize) -> usize {
        match r.checked_sub(1) {
            Some(p) => self.ends.get(p).copied().unwrap_or(0),
            None => 0,
        }
    }

    pub fn end(&self, r: usize) -> usize {
        self.ends.get(r).copied().unwrap_or(0)
    }

    pub fn len(&self, r: usize) -> usize {
        self.end(r).saturating_sub(self.start(r))
    }

    /// make room for k bytes at the end of region r; returns where they start
    fn open(&mut self, r: usize, k: usize) -> Result<usize, Code> {
        let total = self.end(NREG - 1);
        let at = self.end(r);
        if r >= NREG || at > total || total.checked_add(k).is_none_or(|t| t > self.mem.len()) {
            return Err(Code::WorkFull);
        }
        self.mem.copy_within(at..total, at + k);
        for e in self.ends.iter_mut().skip(r) {
            *e += k;
        }
        Ok(at)
    }

    /// give region r k more bytes (contents unspecified)
    pub fn reserve(&mut self, r: usize, k: usize) -> Result<(), Code> {
        self.open(r, k).map(|_| ())
    }

    pub fn push(&mut self, r: usize, data: &[u8]) -> Result<(), Code> {
        let at = self.open(r, data.len())?;
        let dst = self.mem.get_mut(at..at + data.len()).ok_or(Code::WorkFull)?;
        dst.copy_from_slice(data);
        Ok(())
    }

    pub fn push_byte(&mut self, r: usize, b: u8) -> Result<(), Code> {
        self.push(r, &[b])
    }

    /// append n bytes copied from absolute offset src
    pub fn push_from(&mut self, r: usize, src: usize, n: usize) -> Result<(), Code> {
        let at = self.open(r, n)?;
        let s = if src >= at { src + n } else { src };
        if s.checked_add(n).is_none_or(|e| e > self.mem.len()) {
            return Err(Code::WorkFull);
        }
        self.mem.copy_within(s..s + n, at);
        Ok(())
    }

    /// drop the last k bytes of region r
    pub fn shrink(&mut self, r: usize, k: usize) {
        let k = k.min(self.len(r));
        let total = self.end(NREG - 1);
        let e = self.end(r);
        if k == 0 || e > total {
            return;
        }
        self.mem.copy_within(e..total, e - k);
        for x in self.ends.iter_mut().skip(r) {
            *x -= k;
        }
    }

    pub fn clear(&mut self, r: usize) {
        self.shrink(r, self.len(r));
    }

    /// move all bytes of region src to the end of region dst (dst before src)
    pub fn move_all(&mut self, dst: usize, src: usize) -> Result<(), Code> {
        let n = self.len(src);
        let at = self.open(dst, n)?;
        let s = self.start(src);
        if s.checked_add(n).is_none_or(|e| e > self.mem.len()) {
            return Err(Code::WorkFull);
        }
        self.mem.copy_within(s..s + n, at);
        self.shrink(src, n);
        Ok(())
    }

    pub fn slice(&self, abs: usize, n: usize) -> &[u8] {
        abs.checked_add(n).and_then(|e| self.mem.get(abs..e)).unwrap_or(&[])
    }

    pub fn win_mut(&mut self) -> &mut [u8] {
        let (s, e) = (self.start(WIN), self.end(WIN));
        self.mem.get_mut(s..e).unwrap_or(&mut [])
    }

    pub fn win_byte(&self, i: usize) -> u8 {
        self.mem.get(self.start(WIN) + i).copied().unwrap_or(0)
    }

    pub fn u8_at(&self, abs: usize) -> u8 {
        self.mem.get(abs).copied().unwrap_or(0)
    }

    pub fn u16_at(&self, abs: usize) -> u16 {
        u16::from_le_bytes([self.u8_at(abs), self.u8_at(abs + 1)])
    }

    pub fn u32_at(&self, abs: usize) -> u32 {
        (self.u16_at(abs) as u32) | (self.u16_at(abs + 2) as u32) << 16
    }

    pub fn set8(&mut self, abs: usize, v: u8) {
        if let Some(b) = self.mem.get_mut(abs) {
            *b = v;
        }
    }

    pub fn set16(&mut self, abs: usize, v: u16) {
        self.set8(abs, v as u8);
        self.set8(abs + 1, (v >> 8) as u8);
    }

    pub fn set32(&mut self, abs: usize, v: u32) {
        self.set16(abs, v as u16);
        self.set16(abs + 2, (v >> 16) as u16);
    }

    /// word idx of a code region
    pub fn word(&self, r: usize, idx: usize) -> u32 {
        self.u32_at(self.start(r) + 4 * idx)
    }

    pub fn set_word(&mut self, r: usize, idx: usize, w: u32) {
        let a = self.start(r) + 4 * idx;
        self.set32(a, w);
    }
}
