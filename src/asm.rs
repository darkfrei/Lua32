// the image builder and a tiny text assembler (feature std). the compiler of step 2 reuses the
// Builder. this code runs on a pc only: it may allocate and is not under the chip rules, but it
// follows the same style.
//
// text syntax, one instruction per line, `;` starts a comment:
//   .func NPARAMS NREGS   starts a function (the first one is function 0; without any .func line
//                         function 0 has 0 parameters and 16 registers)
//   .slots N              number of module slots (default 8)
//   .source NAME          the source file name
//   label:                a label (in a line of its own or before an instruction)
//   OP operands           operands: a number, "text" (string constant), 1.5 (float constant),
//                         #7 (integer constant), @math.floor (import), :label (jump target, as
//                         sBx: the distance from the next instruction)
// TEST takes A and C (two operands); JMP takes only sBx (or a label).
// examples: LOADI 0 5 / LOADK 1 "hello" / GETNAT 0 @type / JMP :done

use crate::op::{self, COUNT, NAMES};

#[derive(Clone, PartialEq, Debug)]
enum K {
    Int(i32),
    Float(u32),
    Str(Vec<u8>),
}

/// a function that is being built
#[derive(Clone, Default, Debug)]
pub struct FuncSpec {
    pub nparams: u8,
    pub nregs: u8,
    pub code: Vec<u32>,
    /// (first pc, line) pairs
    pub lines: Vec<(u16, u16)>,
}

#[derive(Default, Debug)]
pub struct Builder {
    consts: Vec<K>,
    imports: Vec<Vec<u8>>,
    pub nslots: u16,
    funcs: Vec<FuncSpec>,
    name: Option<u16>,
}

/// instruction words
pub fn ins(op: u8, a: u8, b: u8, c: u8) -> u32 {
    op as u32 | (a as u32) << 8 | (b as u32) << 16 | (c as u32) << 24
}

pub fn ins_bx(op: u8, a: u8, bx: u16) -> u32 {
    op as u32 | (a as u32) << 8 | (bx as u32) << 16
}

pub fn ins_sbx(op: u8, a: u8, sbx: i16) -> u32 {
    ins_bx(op, a, sbx as u16)
}

impl Builder {
    pub fn new() -> Builder {
        Builder::default()
    }

    fn konst(&mut self, k: K) -> u16 {
        match self.consts.iter().position(|x| *x == k) {
            Some(i) => i as u16,
            None => {
                self.consts.push(k);
                (self.consts.len() - 1) as u16
            }
        }
    }

    /// constant index of an integer (the same integer gives the same index)
    pub fn int(&mut self, v: i32) -> u16 {
        self.konst(K::Int(v))
    }

    pub fn float(&mut self, v: f32) -> u16 {
        self.konst(K::Float(v.to_bits()))
    }

    pub fn string(&mut self, s: &[u8]) -> u16 {
        self.konst(K::Str(s.to_vec()))
    }

    /// import index of a name (the same name gives the same index)
    pub fn import(&mut self, name: &str) -> u16 {
        let n = name.as_bytes().to_vec();
        match self.imports.iter().position(|x| *x == n) {
            Some(i) => i as u16,
            None => {
                self.imports.push(n);
                (self.imports.len() - 1) as u16
            }
        }
    }

    pub fn source(&mut self, name: &str) {
        let i = self.string(name.as_bytes());
        self.name = Some(i);
    }

    /// add a function; returns its index (the first one is the main chunk)
    pub fn func(&mut self, f: FuncSpec) -> u16 {
        self.funcs.push(f);
        (self.funcs.len() - 1) as u16
    }

    /// the image bytes. nothing is checked here: the loader checks.
    pub fn build(&self) -> Vec<u8> {
        let nc = self.consts.len();
        let ni = self.imports.len();
        let nf = self.funcs.len();
        let fixed = 24 + 4 * nc + 4 * ni + 16 * nf;
        let mut data: Vec<u8> = Vec::new();
        let mut coff = Vec::new();
        for k in &self.consts {
            coff.push((fixed + data.len()) as u32);
            match k {
                K::Int(v) => {
                    data.push(0);
                    data.extend_from_slice(&v.to_le_bytes());
                }
                K::Float(b) => {
                    data.push(1);
                    data.extend_from_slice(&b.to_le_bytes());
                }
                K::Str(s) => {
                    data.push(2);
                    data.extend_from_slice(&(s.len() as u16).to_le_bytes());
                    data.extend_from_slice(s);
                }
            }
        }
        let mut ioff = Vec::new();
        for n in &self.imports {
            ioff.push((fixed + data.len()) as u32);
            data.push(n.len() as u8);
            data.extend_from_slice(n);
        }
        while !(fixed + data.len()).is_multiple_of(4) {
            data.push(0);
        }
        let mut ftab = Vec::new();
        for f in &self.funcs {
            let code = fixed + data.len();
            for w in &f.code {
                data.extend_from_slice(&w.to_le_bytes());
            }
            let mut lines = 0;
            if !f.lines.is_empty() {
                lines = fixed + data.len();
                data.extend_from_slice(&(f.lines.len() as u16).to_le_bytes());
                for (pc, line) in &f.lines {
                    data.extend_from_slice(&pc.to_le_bytes());
                    data.extend_from_slice(&line.to_le_bytes());
                }
                while !(fixed + data.len()).is_multiple_of(4) {
                    data.push(0);
                }
            }
            ftab.push((f.nparams, f.nregs, code as u32, f.code.len() as u32, lines as u32));
        }
        let mut out = Vec::new();
        out.extend_from_slice(b"L32B");
        out.push(1);
        out.push(0);
        out.extend_from_slice(&(nf as u16).to_le_bytes());
        out.extend_from_slice(&(nc as u16).to_le_bytes());
        out.extend_from_slice(&(ni as u16).to_le_bytes());
        out.extend_from_slice(&self.nslots.to_le_bytes());
        out.extend_from_slice(&self.name.unwrap_or(0xffff).to_le_bytes());
        out.extend_from_slice(&((fixed + data.len()) as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        for o in coff.iter().chain(ioff.iter()) {
            out.extend_from_slice(&o.to_le_bytes());
        }
        for (np, nr, code, n, lines) in ftab {
            out.push(np);
            out.push(nr);
            out.extend_from_slice(&[0, 0]);
            for v in [code, n, lines] {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        out.extend_from_slice(&data);
        out
    }
}

/// assemble text; a syntax error gives the message
pub fn try_asm(text: &str) -> Result<Vec<u8>, String> {
    let mut b = Builder::new();
    b.nslots = 8;
    let mut cur: Option<Pending> = None;
    for raw in text.lines() {
        let mut parts = tokens(raw);
        if parts.is_empty() {
            continue;
        }
        if parts[0] == ".func" {
            finish(&mut b, cur.take())?;
            let np = num_at(&parts, 1)? as u8;
            let nr = num_at(&parts, 2)? as u8;
            cur = Some((FuncSpec { nparams: np, nregs: nr, ..FuncSpec::default() }, vec![], vec![]));
            continue;
        }
        if parts[0] == ".slots" {
            b.nslots = num_at(&parts, 1)? as u16;
            continue;
        }
        if parts[0] == ".source" {
            b.source(parts.get(1).copied().unwrap_or(""));
            continue;
        }
        let f = cur.get_or_insert_with(|| {
            (FuncSpec { nregs: 16, ..FuncSpec::default() }, vec![], vec![])
        });
        while let Some(l) = parts.first().and_then(|p| p.strip_suffix(':')) {
            f.1.push((l.to_string(), f.0.code.len()));
            parts.remove(0);
        }
        if parts.is_empty() {
            continue;
        }
        let w = one(&mut b, parts[0], &parts[1..], f.0.code.len(), &mut f.2)?;
        f.0.code.push(w);
    }
    finish(&mut b, cur.take())?;
    if b.funcs.is_empty() {
        return Err("no instructions".to_string());
    }
    Ok(b.build())
}

/// split a line into words; a word in double quotes may hold spaces; `;` starts a comment
fn tokens(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let b = line.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b' ' || b[i] == b'\t' {
            i += 1;
        } else if b[i] == b';' {
            break;
        } else {
            let s = i;
            let mut q = false;
            while i < b.len() && (q || (b[i] != b' ' && b[i] != b'\t' && b[i] != b';')) {
                if b[i] == b'"' {
                    q = !q;
                }
                i += 1;
            }
            out.push(&line[s..i]);
        }
    }
    out
}

/// assemble text; panics on a syntax error (for tests)
pub fn asm(text: &str) -> Vec<u8> {
    match try_asm(text) {
        Ok(v) => v,
        Err(e) => std::panic::panic_any(e),
    }
}

type Pending = (FuncSpec, Vec<(String, usize)>, Vec<(usize, String, u32)>);

fn finish(b: &mut Builder, f: Option<Pending>) -> Result<(), String> {
    let Some((mut spec, labels, fixes)) = f else { return Ok(()) };
    for (at, name, word) in fixes {
        let Some(target) = labels.iter().find(|l| l.0 == name) else {
            let mut m = "unknown label ".to_string();
            m.push_str(&name);
            return Err(m);
        };
        let d = target.1 as i64 - (at as i64 + 1);
        spec.code[at] = (word & 0xffff) | ((d as i16 as u16 as u32) << 16);
    }
    b.func(spec);
    Ok(())
}

fn num_at(parts: &[&str], i: usize) -> Result<i64, String> {
    num(parts.get(i).copied().unwrap_or(""))
}

fn num(s: &str) -> Result<i64, String> {
    s.parse::<i64>().map_err(|_| {
        let mut m = "bad number: ".to_string();
        m.push_str(s);
        m
    })
}

/// one instruction line: the operands become A, B, C (or A and Bx / sBx)
fn one(
    b: &mut Builder,
    name: &str,
    args: &[&str],
    at: usize,
    fixes: &mut Vec<(usize, String, u32)>,
) -> Result<u32, String> {
    let Some(opcode) = NAMES.iter().position(|n| *n == name) else {
        let mut m = "unknown instruction ".to_string();
        m.push_str(name);
        return Err(m);
    };
    let mut v = [0i64; 3];
    let mut label = None;
    for (i, a) in args.iter().enumerate().take(3) {
        v[i] = operand(b, a, &mut label)?;
    }
    let opcode = opcode as u8;
    debug_assert!(opcode < COUNT);
    let two_field = args.len() == 2 || label.is_some();
    let w = if label.is_some() || is_bx(opcode) && two_field {
        ins_bx(opcode, v[0] as u8, v[1] as u16)
    } else if opcode == op::JMP {
        ins_bx(opcode, 0, v[0] as u16)
    } else if opcode == op::TEST {
        ins(opcode, v[0] as u8, 0, v[1] as u8)
    } else {
        ins(opcode, v[0] as u8, v[1] as u8, v[2] as u8)
    };
    if let Some(l) = label {
        fixes.push((at, l, w));
    }
    Ok(w)
}

fn is_bx(opcode: u8) -> bool {
    use crate::op::*;
    matches!(opcode, LOADK | LOADI | GETSLOT | SETSLOT | GETFUNC | GETNAT | FORPREP | FORLOOP | IPAIRS | PAIRS | GETGLOBAL | SETGLOBAL)
}

fn operand(b: &mut Builder, a: &str, label: &mut Option<String>) -> Result<i64, String> {
    if let Some(s) = a.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        return Ok(b.string(s.as_bytes()) as i64);
    }
    if let Some(l) = a.strip_prefix(':') {
        *label = Some(l.to_string());
        return Ok(0);
    }
    if let Some(n) = a.strip_prefix('@') {
        return Ok(b.import(n) as i64);
    }
    if let Some(n) = a.strip_prefix('#') {
        return Ok(b.int(num(n)? as i32) as i64);
    }
    if a.contains('.') || a.contains('e') {
        let f: f32 = a.parse().map_err(|_| {
            let mut m = "bad float: ".to_string();
            m.push_str(a);
            m
        })?;
        return Ok(b.float(f) as i64);
    }
    num(a)
}
