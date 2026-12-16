// the heap (docs/design.md, 8): a byte slice with a handle table and objects, bump allocation,
// mark and compact collection. all reads and writes are bounds checked (they give 0 or do
// nothing outside the slice), so a bug here gives wrong data or bad_ref, never a panic.
//
// layout: header (16 bytes: nh, free head, top, next unused handle), handle table (u32 per
// handle: object offset, or (next free << 1) | 1), objects (4 aligned, grow upwards).
// object: u16 handle, u8 kind, u8 flags (1 mark, 2 scanned), u32 size (bytes with this header),
// then the body. string body: u16 len, u16 pad, u32 hash (0 = not yet), bytes.
// table body: u16 acap, u16 hcap, u16 hcount, u16 pad, acap values, hcap (key, value) pairs.
// a value inside an object is 8 bytes (Value::encode).

use crate::error::Error;
use crate::image::KStrs;
use crate::value::Value;

const HDR: usize = 16;
const OBJ: usize = 8;
const NONE: u32 = 0xffff;
const MARK: u8 = 1;
const SCANNED: u8 = 2;
pub const K_FREE: u8 = 0;
pub const K_STR: u8 = 1;
pub const K_TABLE: u8 = 2;
/// body offset of the bytes of a string
const STR_DATA: usize = 8;
/// body offset of the first array value of a table
pub const TBL_DATA: usize = 8;
const WORK: usize = 32;

pub struct Heap<'m> {
    m: &'m mut [u8],
}

/// the sizes of a table block: acap, hcap, offset of the array, offset of the hash part
#[derive(Clone, Copy)]
pub struct Dims {
    pub acap: usize,
    pub hcap: usize,
    pub hcount: usize,
    pub abase: usize,
    pub hbase: usize,
}

struct Work {
    buf: [u16; WORK],
    n: usize,
    overflow: bool,
}

fn align4(n: usize) -> usize {
    (n + 3) & !3
}

pub fn fnv1a(b: &[u8]) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for &c in b {
        h = (h ^ c as u32).wrapping_mul(0x0100_0193);
    }
    h
}

impl<'m> Heap<'m> {
    /// start a heap in the slice (the old content is lost)
    pub fn new(m: &'m mut [u8]) -> Result<Heap<'m>, Error> {
        let len = m.len().min(0x4000_0000) & !3;
        if len < HDR + 128 {
            return Err(Error::HeapFull);
        }
        let nh = ((len - HDR) / 20).min(0xffff);
        let mut h = Heap { m };
        let table_end = HDR + 4 * nh;
        if let Some(t) = h.m.get_mut(HDR..table_end) {
            t.fill(0);
        }
        h.p32(0, nh as u32);
        h.p32(4, NONE);
        h.p32(8, table_end as u32);
        h.p32(12, 0);
        Ok(h)
    }

    // raw access

    fn g8(&self, o: usize) -> u8 {
        self.m.get(o).copied().unwrap_or(0)
    }

    fn p8(&mut self, o: usize, v: u8) {
        if let Some(x) = self.m.get_mut(o) {
            *x = v;
        }
    }

    pub fn g16(&self, o: usize) -> usize {
        match self.m.get(o..o + 2) {
            Some(s) => u16::from_le_bytes([s[0], s[1]]) as usize,
            None => 0,
        }
    }

    pub fn p16(&mut self, o: usize, v: usize) {
        if let Some(s) = self.m.get_mut(o..o + 2) {
            s.copy_from_slice(&(v as u16).to_le_bytes());
        }
    }

    pub fn g32(&self, o: usize) -> u32 {
        match self.m.get(o..o + 4) {
            Some(s) => u32::from_le_bytes([s[0], s[1], s[2], s[3]]),
            None => 0,
        }
    }

    pub fn p32(&mut self, o: usize, v: u32) {
        if let Some(s) = self.m.get_mut(o..o + 4) {
            s.copy_from_slice(&v.to_le_bytes());
        }
    }

    pub fn get_val(&self, o: usize) -> Value {
        match self.m.get(o..o + 8) {
            Some(s) => Value::decode([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]),
            None => Value::Nil,
        }
    }

    pub fn set_val(&mut self, o: usize, v: Value) {
        if let Some(s) = self.m.get_mut(o..o + 8) {
            s.copy_from_slice(&v.encode());
        }
    }

    fn nh(&self) -> usize {
        self.g32(0) as usize
    }

    fn top(&self) -> usize {
        self.g32(8) as usize
    }

    fn table_end(&self) -> usize {
        HDR + 4 * self.nh()
    }

    fn limit(&self) -> usize {
        self.m.len().min(0x4000_0000) & !3
    }

    /// bytes of objects in use (dead objects count until the next collection)
    pub fn used(&self) -> usize {
        self.top() - self.table_end()
    }

    // handles and objects

    fn entry(h: usize) -> usize {
        HDR + 4 * h
    }

    /// the offset of the object of handle h, which must have this kind
    pub fn obj(&self, h: u16, kind: u8) -> Result<usize, Error> {
        if h as usize >= self.nh() {
            return Err(Error::BadRef);
        }
        let e = self.g32(Self::entry(h as usize)) as usize;
        if e & 1 == 1 || e < self.table_end() || self.g8(e + 2) != kind {
            return Err(Error::BadRef);
        }
        Ok(e)
    }

    fn has_handle(&self) -> bool {
        self.g32(4) != NONE || (self.g32(12) as usize) < self.nh()
    }

    fn take_handle(&mut self) -> Option<usize> {
        let head = self.g32(4);
        if head != NONE {
            let next = self.g32(Self::entry(head as usize)) >> 1;
            self.p32(4, next);
            return Some(head as usize);
        }
        let n = self.g32(12);
        if (n as usize) < self.nh() {
            self.p32(12, n + 1);
            return Some(n as usize);
        }
        None
    }

    fn free_handle(&mut self, h: usize) {
        let head = self.g32(4);
        self.p32(Self::entry(h), (head << 1) | 1);
        self.p32(4, h as u32);
    }

    fn fits(&self, size: usize, need_handle: bool) -> bool {
        self.top() + size <= self.limit() && (!need_handle || self.has_handle())
    }

    /// make room for size bytes (and a handle): collect once when needed
    fn reserve(&mut self, size: usize, need_handle: bool, roots: &[Value]) -> Result<(), Error> {
        if !self.fits(size, need_handle) {
            self.collect(roots)?;
            if !self.fits(size, need_handle) {
                return Err(Error::HeapFull);
            }
        }
        Ok(())
    }

    /// a new zeroed object with a body of `body` bytes; returns (handle, offset)
    fn alloc(&mut self, kind: u8, body: usize, roots: &[Value]) -> Result<(u16, usize), Error> {
        let size = align4(OBJ + body);
        self.reserve(size, true, roots)?;
        let h = self.take_handle().ok_or(Error::HeapFull)?;
        let o = self.top();
        self.write_block(o, h, kind, size);
        self.p32(Self::entry(h), o as u32);
        self.p32(8, (o + size) as u32);
        Ok((h as u16, o))
    }

    fn write_block(&mut self, o: usize, h: usize, kind: u8, size: usize) {
        if let Some(s) = self.m.get_mut(o..o + size) {
            s.fill(0);
        }
        self.p16(o, h);
        self.p8(o + 2, kind);
        self.p32(o + 4, size as u32);
    }

    /// move an object to a new block with a body of `body` bytes under the same handle. the new
    /// body is zero. returns the old offset: the old bytes stay readable until the next
    /// allocation. the object must be reachable from `roots`.
    pub fn resize(&mut self, h: u16, kind: u8, body: usize, roots: &[Value]) -> Result<usize, Error> {
        let size = align4(OBJ + body);
        self.reserve(size, false, roots)?;
        let old = self.obj(h, kind)?;
        let o = self.top();
        self.write_block(o, h as usize, kind, size);
        self.p32(Self::entry(h as usize), o as u32);
        self.p32(8, (o + size) as u32);
        self.p8(old + 2, K_FREE);
        Ok(old)
    }

    pub fn dims(&self, o: usize) -> Dims {
        let acap = self.g16(o + OBJ);
        let hcap = self.g16(o + OBJ + 2);
        let abase = o + OBJ + TBL_DATA;
        Dims { acap, hcap, hcount: self.g16(o + OBJ + 4), abase, hbase: abase + 8 * acap }
    }

    pub fn set_dims(&mut self, o: usize, acap: usize, hcap: usize, hcount: usize) {
        self.p16(o + OBJ, acap);
        self.p16(o + OBJ + 2, hcap);
        self.p16(o + OBJ + 4, hcount);
    }

    pub fn set_hcount(&mut self, o: usize, n: usize) {
        self.p16(o + OBJ + 4, n);
    }

    /// body size of a table block
    pub fn table_body(acap: usize, hcap: usize) -> usize {
        TBL_DATA + 8 * acap + 16 * hcap
    }

    /// copy n bytes inside the heap
    pub fn copy_within(&mut self, from: usize, to: usize, n: usize) {
        if from.checked_add(n).is_some_and(|e| e <= self.m.len())
            && to.checked_add(n).is_some_and(|e| e <= self.m.len())
        {
            self.m.copy_within(from..from + n, to);
        }
    }

    pub fn new_table(&mut self, acap: usize, hcap: usize, roots: &[Value]) -> Result<u16, Error> {
        let (h, o) = self.alloc(K_TABLE, Self::table_body(acap, hcap), roots)?;
        self.set_dims(o, acap, hcap, 0);
        Ok(h)
    }

    // strings

    pub fn new_str(&mut self, len: usize, roots: &[Value]) -> Result<u16, Error> {
        if len > 0xffff {
            return Err(Error::StrTooLong);
        }
        let (h, o) = self.alloc(K_STR, STR_DATA + len, roots)?;
        self.p16(o + OBJ, len);
        Ok(h)
    }

    fn str_range(&self, h: u16) -> Option<(usize, usize)> {
        let o = self.obj(h, K_STR).ok()?;
        Some((o + OBJ + STR_DATA, self.g16(o + OBJ)))
    }

    pub fn str_bytes(&self, h: u16) -> Option<&[u8]> {
        let (s, n) = self.str_range(h)?;
        self.m.get(s..s + n)
    }

    pub fn str_len(&self, h: u16) -> usize {
        self.str_range(h).map_or(0, |r| r.1)
    }

    /// write bytes into a string at an offset (what does not fit is dropped)
    pub fn str_write(&mut self, h: u16, off: usize, data: &[u8]) {
        if let Some((s, n)) = self.str_range(h) {
            if off.checked_add(data.len()).is_some_and(|e| e <= n) {
                if let Some(d) = self.m.get_mut(s + off..s + off + data.len()) {
                    d.copy_from_slice(data);
                }
            }
        }
    }

    /// copy len bytes from heap string src to heap string dst
    pub fn str_copy(&mut self, dst: u16, doff: usize, src: u16, soff: usize, len: usize) {
        if let (Some((d, dn)), Some((s, sn))) = (self.str_range(dst), self.str_range(src)) {
            if doff.checked_add(len).is_some_and(|e| e <= dn)
                && soff.checked_add(len).is_some_and(|e| e <= sn)
            {
                self.copy_within(s + soff, d + doff, len);
            }
        }
    }

    /// FNV-1a of a heap string, remembered in the object (a hash of 0 is stored as 1)
    pub fn str_hash(&mut self, h: u16) -> u32 {
        let Ok(o) = self.obj(h, K_STR) else { return 0 };
        let c = self.g32(o + OBJ + 4);
        if c != 0 {
            return c;
        }
        let v = self.str_bytes(h).map_or(0, fnv1a).max(1);
        self.p32(o + OBJ + 4, v);
        v
    }

    /// the bytes of a string value
    pub fn bytes_of<'a>(&'a self, img: &'a dyn KStrs, v: Value) -> Option<&'a [u8]> {
        match v {
            Value::KStr(i) => img.string(i),
            Value::HStr(h) => self.str_bytes(h),
            _ => None,
        }
    }

    // collection

    /// mark and compact. roots: every value that is alive (the stack up to its live end).
    pub fn collect(&mut self, roots: &[Value]) -> Result<(), Error> {
        let mut w = Work { buf: [0; WORK], n: 0, overflow: false };
        for &v in roots {
            self.mark_value(v, &mut w)?;
        }
        self.drain(&mut w)?;
        while w.overflow {
            w.overflow = false;
            self.rescan(&mut w)?;
            self.drain(&mut w)?;
        }
        self.compact();
        Ok(())
    }

    fn mark_value(&mut self, v: Value, w: &mut Work) -> Result<(), Error> {
        let (h, kind) = match v {
            Value::HStr(h) => (h, K_STR),
            Value::Table(h) => (h, K_TABLE),
            _ => return Ok(()),
        };
        let o = self.obj(h, kind)?;
        let f = self.g8(o + 3);
        if f & MARK != 0 {
            return Ok(());
        }
        self.p8(o + 3, f | MARK);
        if kind == K_TABLE {
            if w.n < WORK {
                w.buf[w.n] = h;
                w.n += 1;
            } else {
                w.overflow = true;
            }
        }
        Ok(())
    }

    fn drain(&mut self, w: &mut Work) -> Result<(), Error> {
        while w.n > 0 {
            w.n -= 1;
            let h = w.buf[w.n];
            let o = self.obj(h, K_TABLE)?;
            self.scan_table(o, w)?;
        }
        Ok(())
    }

    fn scan_table(&mut self, o: usize, w: &mut Work) -> Result<(), Error> {
        let f = self.g8(o + 3);
        if f & SCANNED != 0 {
            return Ok(());
        }
        self.p8(o + 3, f | SCANNED);
        let d = self.dims(o);
        for i in 0..d.acap {
            let v = self.get_val(d.abase + 8 * i);
            self.mark_value(v, w)?;
        }
        for i in 0..2 * d.hcap {
            let v = self.get_val(d.hbase + 8 * i);
            self.mark_value(v, w)?;
        }
        Ok(())
    }

    /// find the marked tables that were not scanned (the work list overflowed)
    fn rescan(&mut self, w: &mut Work) -> Result<(), Error> {
        let mut o = self.table_end();
        let top = self.top();
        while o < top {
            let size = self.g32(o + 4) as usize;
            if size < OBJ {
                return Err(Error::BadRef);
            }
            let f = self.g8(o + 3);
            if self.g8(o + 2) == K_TABLE && f & MARK != 0 && f & SCANNED == 0 {
                self.scan_table(o, w)?;
            }
            o += size;
        }
        Ok(())
    }

    fn compact(&mut self) {
        let mut src = self.table_end();
        let mut dst = src;
        let top = self.top();
        while src < top {
            let size = self.g32(src + 4) as usize;
            if size < OBJ {
                break;
            }
            let kind = self.g8(src + 2);
            let h = self.g16(src);
            if kind != K_FREE && self.g8(src + 3) & MARK != 0 {
                self.copy_within(src, dst, size);
                self.p8(dst + 3, 0);
                self.p32(Self::entry(h), dst as u32);
                dst += size;
            } else if kind != K_FREE {
                self.free_handle(h);
            }
            src += size;
        }
        self.p32(8, dst as u32);
    }

    /// check that every handle points to an object of its own: for tests of the invariant
    pub fn check(&self) -> Result<(), Error> {
        let mut o = self.table_end();
        while o < self.top() {
            let size = self.g32(o + 4) as usize;
            if size < OBJ || o + size > self.top() {
                return Err(Error::BadRef);
            }
            let kind = self.g8(o + 2);
            if kind != K_FREE && self.g32(Self::entry(self.g16(o))) as usize != o {
                return Err(Error::BadRef);
            }
            o += size;
        }
        Ok(())
    }
}
