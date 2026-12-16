// constants, imports and global names (all in regions of the work area)

use super::zone::*;
use super::{Code, Cx, R};

const T_INT: u8 = 0;
const T_FLOAT: u8 = 1;
const T_STR: u8 = 2;

/// the index of the constant with this tag and data
fn find(z: &Zone, tag: u8, data: &[u8]) -> Option<u16> {
    let mut p = z.start(CONSTS);
    let end = z.end(CONSTS);
    let mut i = 0u16;
    while p < end {
        let t = z.u8_at(p);
        let (off, n) = if t == T_STR { (p + 3, z.u16_at(p + 1) as usize) } else { (p + 1, 4) };
        if t == tag && z.slice(off, n) == data {
            return Some(i);
        }
        p = off + n;
        i = i.wrapping_add(1);
    }
    None
}

impl Cx<'_, '_> {
    fn k_new(&mut self, tag: u8, data: &[u8]) -> R<u16> {
        if self.nk >= 4095 {
            return Err(Code::TooManyConsts);
        }
        if tag == T_STR {
            self.z.push_byte(CONSTS, tag)?;
            self.z.push(CONSTS, &(data.len() as u16).to_le_bytes())?;
        } else {
            self.z.push_byte(CONSTS, tag)?;
        }
        self.z.push(CONSTS, data)?;
        self.nk += 1;
        Ok((self.nk - 1) as u16)
    }

    pub(crate) fn k_int(&mut self, v: i32) -> R<u16> {
        let d = v.to_le_bytes();
        match find(&self.z, T_INT, &d) {
            Some(i) => Ok(i),
            None => self.k_new(T_INT, &d),
        }
    }

    pub(crate) fn k_float(&mut self, bits: u32) -> R<u16> {
        let d = bits.to_le_bytes();
        match find(&self.z, T_FLOAT, &d) {
            Some(i) => Ok(i),
            None => self.k_new(T_FLOAT, &d),
        }
    }

    /// a string constant from bytes that are not in the work area
    pub(crate) fn k_str(&mut self, s: &[u8]) -> R<u16> {
        if s.len() > 65535 {
            return Err(Code::TooManyConsts);
        }
        match find(&self.z, T_STR, s) {
            Some(i) => Ok(i),
            None => self.k_new(T_STR, s),
        }
    }

    /// a string constant from the region `r` of the work area (SCRATCH or TEMP)
    pub(crate) fn k_str_region(&mut self, r: usize) -> R<u16> {
        let (s, n) = (self.z.start(r), self.z.len(r));
        if n > 65535 {
            return Err(Code::TooManyConsts);
        }
        if let Some(i) = find(&self.z, T_STR, self.z.slice(s, n)) {
            return Ok(i);
        }
        if self.nk >= 4095 {
            return Err(Code::TooManyConsts);
        }
        self.z.push_byte(CONSTS, T_STR)?;
        self.z.push(CONSTS, &(n as u16).to_le_bytes())?;
        let s = self.z.start(r);
        self.z.push_from(CONSTS, s, n)?;
        self.nk += 1;
        Ok((self.nk - 1) as u16)
    }

    /// the import index of `parts` joined with a dot ("math", "floor" gives "math.floor")
    pub(crate) fn import(&mut self, prefix: &[u8], name: &[u8]) -> R<u16> {
        let mut buf = [0u8; 100];
        let n = if prefix.is_empty() { 0 } else { prefix.len() + 1 };
        let total = n + name.len();
        if total > buf.len() {
            return Err(Code::TooManyImports);
        }
        buf[..prefix.len()].copy_from_slice(prefix);
        if n > 0 {
            buf[prefix.len()] = b'.';
        }
        buf[n..total].copy_from_slice(name);
        let want = &buf[..total];
        let mut p = self.z.start(IMPORTS);
        let end = self.z.end(IMPORTS);
        let mut i = 0u16;
        while p < end {
            let l = self.z.u8_at(p) as usize;
            if self.z.slice(p + 1, l) == want {
                return Ok(i);
            }
            p += 1 + l;
            i += 1;
        }
        if self.ni >= 64 {
            return Err(Code::TooManyImports);
        }
        self.z.push_byte(IMPORTS, total as u8)?;
        self.z.push(IMPORTS, want)?;
        self.ni += 1;
        Ok(i)
    }

    /// the bytes of name id (copied: the work area may move)
    pub(crate) fn name_copy(&self, id: u16, buf: &mut [u8; 128]) -> usize {
        let mut p = self.z.start(NAMES);
        let end = self.z.end(NAMES);
        let mut i = 0u16;
        while p < end {
            let l = self.z.u8_at(p) as usize;
            if i == id {
                let s = self.z.slice(p + 1, l);
                let n = s.len().min(128);
                buf[..n].copy_from_slice(&s[..n]);
                return n;
            }
            p += 1 + l;
            i += 1;
        }
        0
    }

    /// the constant of a global name (name id), copied out of the name region
    pub(crate) fn global(&mut self, name: u16) -> R<u16> {
        let mut nb = [0u8; 128];
        let n = self.name_copy(name, &mut nb);
        self.k_str(&nb[..n])
    }
}
