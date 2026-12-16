// the end of the translation: the image of
// docs/design.md section 5 is written into `out`.

use super::zone::*;
use super::{Code, Cx, R};

fn put(out: &mut [u8], pos: usize, data: &[u8]) -> R<()> {
    let end = pos.checked_add(data.len()).ok_or(Code::OutFull)?;
    out.get_mut(pos..end).ok_or(Code::OutFull)?.copy_from_slice(data);
    Ok(())
}

fn put32(out: &mut [u8], pos: usize, v: u32) -> R<()> {
    put(out, pos, &v.to_le_bytes())
}

fn pad4(out: &mut [u8], pos: &mut usize) -> R<()> {
    while !(*pos).is_multiple_of(4) {
        put(out, *pos, &[0])?;
        *pos += 1;
    }
    Ok(())
}

impl Cx<'_, '_> {
    fn func_entry(&self, f: usize) -> (u8, u8, usize, usize) {
        let a = self.z.start(FUNCS) + 8 * f;
        (self.z.u8_at(a), self.z.u8_at(a + 1), self.z.u16_at(a + 2) as usize, self.z.u32_at(a + 4) as usize)
    }

    /// (start of code, ncode, start of lines, nlines) of every function, function 0 first
    fn func_where(&self, f: usize, pool_pos: &mut usize) -> (usize, usize, usize, usize) {
        let (_, _, nl, nc) = self.func_entry(f);
        if f == 0 {
            return (self.z.start(MCODE), nc, self.z.start(MLINES), nl);
        }
        let c = *pool_pos;
        let l = c + 4 * nc;
        *pool_pos = l + 4 * nl;
        (c, nc, l, nl)
    }

    pub(crate) fn write_image(&mut self, name: &[u8], out: &mut [u8]) -> R<usize> {
        let nslots = self.nslots;
        let name_k = if name.is_empty() { 0xffff } else { self.k_str(name)? };
        let (nk, ni, nf) = (self.nk, self.ni, self.nf);
        let fixed = 24 + 4 * nk + 4 * ni + 16 * nf;
        let mut pos = fixed;
        // constants and imports are stored in the image format already: copy, record offsets
        pos = self.copy_table(out, 24, pos, CONSTS, nk, true)?;
        pos = self.copy_table(out, 24 + 4 * nk, pos, IMPORTS, ni, false)?;
        pad4(out, &mut pos)?;
        let ftab = 24 + 4 * nk + 4 * ni;
        let mut pool = self.z.start(POOL);
        for f in 0..nf {
            let (np, nr, _, _) = self.func_entry(f);
            let (c, n, l, nl) = self.func_where(f, &mut pool);
            let at = ftab + 16 * f;
            put(out, at, &[np, nr, 0, 0])?;
            put32(out, at + 4, pos as u32)?;
            put32(out, at + 8, n as u32)?;
            put(out, pos, self.z.slice(c, 4 * n))?;
            pos += 4 * n;
            if nl == 0 {
                put32(out, at + 12, 0)?;
                continue;
            }
            put32(out, at + 12, pos as u32)?;
            put(out, pos, &(nl as u16).to_le_bytes())?;
            put(out, pos + 2, self.z.slice(l, 4 * nl))?;
            pos += 2 + 4 * nl;
            pad4(out, &mut pos)?;
        }
        put(out, 0, b"L32B")?;
        put(out, 4, &[1, 0])?;
        put(out, 6, &(nf as u16).to_le_bytes())?;
        put(out, 8, &(nk as u16).to_le_bytes())?;
        put(out, 10, &(ni as u16).to_le_bytes())?;
        put(out, 12, &(nslots as u16).to_le_bytes())?;
        put(out, 14, &name_k.to_le_bytes())?;
        put32(out, 16, pos as u32)?;
        put32(out, 20, 0)?;
        Ok(pos)
    }

    /// copy the entries of region r (n of them) to out at pos; their offsets go to the index at
    /// `index`. consts: tag 2 has a u16 length, others 4 bytes; imports: a u8 length.
    fn copy_table(&self, out: &mut [u8], index: usize, mut pos: usize, r: usize, n: usize, consts: bool) -> R<usize> {
        let mut p = self.z.start(r);
        for i in 0..n {
            let len = if !consts {
                1 + self.z.u8_at(p) as usize
            } else if self.z.u8_at(p) == 2 {
                3 + self.z.u16_at(p + 1) as usize
            } else {
                5
            };
            put32(out, index + 4 * i, pos as u32)?;
            put(out, pos, self.z.slice(p, len))?;
            pos += len;
            p += len;
        }
        Ok(pos)
    }
}
