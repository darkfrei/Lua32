// the translator of Lua text into an image (docs/design.md, 11): one pass, no tree, modelled on
// lparser.c / lcode.c of Lua. no_std, no alloc: all memory is the `work` slice (cut into regions
// by zone.rs) and the `out` slice. the text is read through the trait `Source`, a little at a time.

mod gen;
mod konst;
mod lex;
mod out;
mod parse;
mod scope;
mod zone;

use gen::{Block, Fs};
use lex::{Tok, T, LX};
use zone::*;

/// where the text comes from: fill `buf` with the next bytes; 0 means the end
pub trait Source {
    fn read(&mut self, buf: &mut [u8]) -> usize;
}

impl Source for &[u8] {
    fn read(&mut self, buf: &mut [u8]) -> usize {
        let n = self.len().min(buf.len());
        buf[..n].copy_from_slice(&self[..n]);
        *self = &self[n..];
        n
    }
}

/// an error of the translator: a short code, the line, one line of advice
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SyntaxError {
    pub code: &'static str,
    pub line: u32,
    pub hint: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Code {
    Syntax,
    Unexpected,
    UnfinishedString,
    BadEscape,
    BadNumber,
    TooManyLocals,
    TooManyRegisters,
    TooManyConsts,
    TooManyImports,
    NestedFunction,
    Varargs,
    Goto,
    Attrib,
    LibraryValue,
    BreakOutside,
    WorkFull,
    OutFull,
    ForIn,
    Capture,
    TooLong,
    TooDeep,
    TokenTooLong,
}

impl Code {
    fn info(self) -> (&'static str, &'static str) {
        match self {
            Code::Syntax => ("syntax", "this is not valid Lua here"),
            Code::Unexpected => ("unexpected", "an unexpected word or sign here"),
            Code::UnfinishedString => ("unfinished_string", "a string or comment is not closed"),
            Code::BadEscape => ("bad_escape", "unknown or malformed escape in a string"),
            Code::BadNumber => ("bad_number", "the number is not written correctly"),
            Code::TooManyLocals => ("too_many_locals", "at most 200 local variables in a function"),
            Code::TooManyRegisters => ("too_many_registers", "the expression needs more than 250 registers"),
            Code::TooManyConsts => ("too_many_consts", "too many or too long constants in one file"),
            Code::TooManyImports => ("too_many_imports", "at most 64 library and host functions per file"),
            Code::NestedFunction => ("nested_function", "functions are only allowed at file level"),
            Code::Varargs => ("varargs", "... is not supported"),
            Code::Goto => ("goto", "goto and labels are not supported"),
            Code::Attrib => ("attrib", "<const> and <close> are not supported"),
            Code::LibraryValue => ("library_value", "math, string, table and host only work as math.name"),
            Code::BreakOutside => ("break_outside", "break outside of a loop"),
            Code::WorkFull => ("work_full", "the work area is too small for this file"),
            Code::OutFull => ("out_full", "the output buffer is too small for the image"),
            Code::ForIn => ("for_in", "for-in only accepts pairs(e) and ipairs(e)"),
            Code::Capture => ("capture", "a function can not use a loop variable of the main chunk"),
            Code::TooLong => ("too_long", "a function has more than 30000 instructions"),
            Code::TooDeep => ("too_deep", "blocks or expressions are nested too deep"),
            Code::TokenTooLong => ("token_too_long", "a name, number or string is too long"),
        }
    }
}

pub(crate) type R<T> = Result<T, Code>;

/// the size of the window the text is read through
pub const WINDOW: usize = 512;
const MAXBLOCKS: usize = 64;

pub(crate) struct Cx<'s, 'w> {
    src: &'s mut dyn Source,
    z: Zone<'w>,
    wpos: usize,
    wlen: usize,
    eof: bool,
    cc: i32,
    line: u32,
    lx: [u8; LX],
    lxn: usize,
    tok: Tok,
    ahead: Option<Tok>,
    lastline: u32,
    eline: u32,
    fs: Fs,
    depth: u32,
    blocks: [Block; MAXBLOCKS],
    nblocks: usize,
    nk: usize,
    ni: usize,
    nn: usize,
    nf: usize,
    nslots: usize,
}

/// the ids of the names that are known from the start
pub(crate) const N_MATH: u16 = 0;
pub(crate) const N_STRING: u16 = 1;
pub(crate) const N_TABLE: u16 = 2;
pub(crate) const N_HOST: u16 = 3;
pub(crate) const N_PAIRS: u16 = 4;
pub(crate) const N_IPAIRS: u16 = 5;
pub(crate) const N_SELF: u16 = 6;
const PRE: [&[u8]; 7] = [b"math", b"string", b"table", b"host", b"pairs", b"ipairs", b"self"];

impl<'s, 'w> Cx<'s, 'w> {
    fn new(src: &'s mut dyn Source, work: &'w mut [u8]) -> Cx<'s, 'w> {
        Cx {
            src,
            z: Zone::new(work),
            wpos: 0,
            wlen: 0,
            eof: false,
            cc: -1,
            line: 1,
            lx: [0; LX],
            lxn: 0,
            tok: Tok { t: T::Eof, a: 0, line: 1 },
            ahead: None,
            lastline: 1,
            eline: 0,
            fs: Fs::main(),
            depth: 0,
            blocks: [Block::NONE; MAXBLOCKS],
            nblocks: 0,
            nk: 0,
            ni: 0,
            nn: 0,
            nf: 1,
            nslots: 0,
        }
    }

    /// an error at the line of the current token
    pub(crate) fn fail<X>(&mut self, c: Code) -> R<X> {
        Err(c)
    }

    /// an error at a given line
    pub(crate) fn fail_at<X>(&mut self, c: Code, line: u32) -> R<X> {
        self.eline = line;
        Err(c)
    }

    fn start(&mut self) -> R<()> {
        self.z.reserve(WIN, WINDOW)?;
        for n in PRE {
            self.intern(n)?;
        }
        self.z.push(FUNCS, &[0u8; 8])?;
        self.advance();
        self.next()
    }

    fn run(&mut self, name: &[u8], out: &mut [u8]) -> R<usize> {
        self.start()?;
        self.chunk()?;
        if self.tok.t != T::Eof {
            return self.fail(Code::Unexpected);
        }
        self.close_main()?;
        self.write_image(name, out)
    }
}

/// translate Lua text into an image; returns the size of the image in `out`
pub fn compile(src: &[u8], name: &[u8], work: &mut [u8], out: &mut [u8]) -> Result<usize, SyntaxError> {
    let mut s = src;
    compile_from(&mut s, name, work, out)
}

/// like `compile`, with the text read piece by piece from `src`
pub fn compile_from(
    src: &mut dyn Source,
    name: &[u8],
    work: &mut [u8],
    out: &mut [u8],
) -> Result<usize, SyntaxError> {
    let mut cx = Cx::new(src, work);
    match cx.run(name, out) {
        Ok(n) => Ok(n),
        Err(c) => {
            let (code, hint) = c.info();
            let line = if cx.eline != 0 { cx.eline } else { cx.tok.line };
            Err(SyntaxError { code, line, hint })
        }
    }
}
