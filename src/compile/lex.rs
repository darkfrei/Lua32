// the lexer: reads the source through a small window (a region of the work area) one byte at a
// time, so the text never has to be in memory as a whole. names are interned (ids), strings go
// to the SCRATCH region. modelled on llex.c of Lua 5.4.

use super::zone::{NAMES, SCRATCH};
use super::{Code, Cx, R, WINDOW};
use crate::num::{self, Num};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum T {
    Eof,
    Name,
    Str,
    Int,
    Float,
    And,
    Break,
    Do,
    Else,
    Elseif,
    End,
    False,
    For,
    Function,
    Goto,
    If,
    In,
    Local,
    Nil,
    Not,
    Or,
    Repeat,
    Return,
    Then,
    True,
    Until,
    While,
    Plus,
    Minus,
    Star,
    Slash,
    DSlash,
    Percent,
    Caret,
    Hash,
    Amp,
    Tilde,
    Pipe,
    Shl,
    Shr,
    Eq,
    Ne,
    Le,
    Ge,
    Lt,
    Gt,
    Assign,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    DColon,
    Semi,
    Colon,
    Comma,
    Dot,
    Concat,
    Dots,
}

/// a token: Name has the name id in a, Int and Float the bits in a, Str is in SCRATCH
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tok {
    pub t: T,
    pub a: u32,
        pub line: u32,
}

pub(crate) const LX: usize = 128;

const KEYWORDS: [(&[u8], T); 22] = [
    (b"and", T::And),
    (b"break", T::Break),
    (b"do", T::Do),
    (b"else", T::Else),
    (b"elseif", T::Elseif),
    (b"end", T::End),
    (b"false", T::False),
    (b"for", T::For),
    (b"function", T::Function),
    (b"goto", T::Goto),
    (b"if", T::If),
    (b"in", T::In),
    (b"local", T::Local),
    (b"nil", T::Nil),
    (b"not", T::Not),
    (b"or", T::Or),
    (b"repeat", T::Repeat),
    (b"return", T::Return),
    (b"then", T::Then),
    (b"true", T::True),
    (b"until", T::Until),
    (b"while", T::While),
];

fn is_alpha(c: i32) -> bool {
    (97..=122).contains(&c) || (65..=90).contains(&c) || c == 95
}

fn is_digit(c: i32) -> bool {
    (48..=57).contains(&c)
}

fn is_xdigit(c: i32) -> bool {
    is_digit(c) || (97..=102).contains(&c) || (65..=70).contains(&c)
}

fn hex_val(c: i32) -> u32 {
    match c {
        48..=57 => (c - 48) as u32,
        97..=102 => (c - 87) as u32,
        _ => (c - 55) as u32,
    }
}

impl Cx<'_, '_> {
    fn getc(&mut self) -> i32 {
        if self.wpos >= self.wlen {
            if self.eof {
                return -1;
            }
            let n = self.src.read(self.z.win_mut()).min(WINDOW);
            self.wlen = n;
            self.wpos = 0;
            if n == 0 {
                self.eof = true;
                return -1;
            }
        }
        let b = self.z.win_byte(self.wpos);
        self.wpos += 1;
        b as i32
    }

    pub(crate) fn advance(&mut self) {
        self.cc = self.getc();
    }

    fn newline(&mut self) {
        let old = self.cc;
        self.advance();
        if (self.cc == 10 || self.cc == 13) && self.cc != old {
            self.advance();
        }
        self.line += 1;
    }

    fn mk(&self, t: T, a: u32, line: u32) -> Tok {
        Tok { t, a, line }
    }

    fn lx_push(&mut self, c: i32) -> R<()> {
        match self.lx.get_mut(self.lxn) {
            Some(s) => {
                *s = c as u8;
                self.lxn += 1;
                Ok(())
            }
            None => self.fail_at(Code::TokenTooLong, self.line),
        }
    }

    fn sc_push(&mut self, b: u8) -> R<()> {
        if self.z.len(SCRATCH) >= 65535 {
            return self.fail_at(Code::TokenTooLong, self.line);
        }
        self.z.push_byte(SCRATCH, b)
    }

    /// the next token
    pub(crate) fn next(&mut self) -> R<()> {
        self.lastline = self.tok.line;
        self.tok = match self.ahead.take() {
            Some(t) => t,
            None => self.scan()?,
        };
        Ok(())
    }

    /// the kind of the token after the current one
    pub(crate) fn lookahead(&mut self) -> R<T> {
        if let Some(t) = self.ahead {
            return Ok(t.t);
        }
        let t = self.scan()?;
        self.ahead = Some(t);
        Ok(t.t)
    }

    fn sep_count(&mut self) -> usize {
        let mut n = 0;
        while self.cc == 61 {
            self.advance();
            n += 1;
        }
        n
    }

    fn comment(&mut self) -> R<()> {
        let line = self.line;
        if self.cc == 91 {
            self.advance();
            let lvl = self.sep_count();
            if self.cc == 91 {
                self.advance();
                return self.long_string(lvl, false, line);
            }
        }
        while self.cc != -1 && self.cc != 10 && self.cc != 13 {
            self.advance();
        }
        Ok(())
    }

    /// after the opening `[==[`: read up to the closing bracket of the same level
    fn long_string(&mut self, level: usize, keep: bool, line: u32) -> R<()> {
        if self.cc == 10 || self.cc == 13 {
            self.newline();
        }
        loop {
            match self.cc {
                -1 => return self.fail_at(Code::UnfinishedString, line),
                93 => {
                    self.advance();
                    let n = self.sep_count();
                    if n == level && self.cc == 93 {
                        self.advance();
                        return Ok(());
                    }
                    if keep {
                        self.sc_push(93)?;
                        for _ in 0..n {
                            self.sc_push(61)?;
                        }
                    }
                }
                10 | 13 => {
                    if keep {
                        self.sc_push(10)?;
                    }
                    self.newline();
                }
                c => {
                    if keep {
                        self.sc_push(c as u8)?;
                    }
                    self.advance();
                }
            }
        }
    }

    fn short_string(&mut self, delim: i32, line: u32) -> R<()> {
        self.advance();
        while self.cc != delim {
            match self.cc {
                -1 | 10 | 13 => return self.fail_at(Code::UnfinishedString, line),
                92 => self.escape()?,
                c => {
                    self.sc_push(c as u8)?;
                    self.advance();
                }
            }
        }
        self.advance();
        Ok(())
    }

    fn escape(&mut self) -> R<()> {
        self.advance();
        let c = self.cc;
        let simple = match c {
            97 => Some(7),
            98 => Some(8),
            102 => Some(12),
            110 => Some(10),
            114 => Some(13),
            116 => Some(9),
            118 => Some(11),
            92 | 34 | 39 => Some(c as u8),
            _ => None,
        };
        if let Some(b) = simple {
            self.advance();
            return self.sc_push(b);
        }
        match c {
            10 | 13 => {
                self.newline();
                self.sc_push(10)
            }
            120 => {
                let mut v = 0;
                for _ in 0..2 {
                    self.advance();
                    if !is_xdigit(self.cc) {
                        return self.fail_at(Code::BadEscape, self.line);
                    }
                    v = v * 16 + hex_val(self.cc);
                }
                self.advance();
                self.sc_push(v as u8)
            }
            122 => {
                self.advance();
                while matches!(self.cc, 32 | 9 | 10 | 11 | 12 | 13) {
                    if self.cc == 10 || self.cc == 13 {
                        self.newline();
                    } else {
                        self.advance();
                    }
                }
                Ok(())
            }
            117 => self.escape_utf8(),
            48..=57 => {
                let mut v = 0u32;
                let mut n = 0;
                while n < 3 && is_digit(self.cc) {
                    v = v * 10 + (self.cc - 48) as u32;
                    self.advance();
                    n += 1;
                }
                if v > 255 {
                    return self.fail_at(Code::BadEscape, self.line);
                }
                self.sc_push(v as u8)
            }
            _ => self.fail_at(Code::BadEscape, self.line),
        }
    }

    fn escape_utf8(&mut self) -> R<()> {
        self.advance();
        if self.cc != 123 {
            return self.fail_at(Code::BadEscape, self.line);
        }
        self.advance();
        if !is_xdigit(self.cc) {
            return self.fail_at(Code::BadEscape, self.line);
        }
        let mut v = 0u32;
        while is_xdigit(self.cc) {
            if v > 0x07ff_ffff {
                return self.fail_at(Code::BadEscape, self.line);
            }
            v = v * 16 + hex_val(self.cc);
            self.advance();
        }
        if self.cc != 125 || v > 0x7fff_ffff {
            return self.fail_at(Code::BadEscape, self.line);
        }
        self.advance();
        let mut buf = [0u8; 8];
        let n = utf8(v, &mut buf);
        for &b in &buf[8 - n..] {
            self.sc_push(b)?;
        }
        Ok(())
    }

    fn read_numeral(&mut self, line: u32) -> R<Tok> {
        let first = self.cc;
        self.lx_push(first)?;
        self.advance();
        let mut e1 = 101;
        if first == 48 && (self.cc == 120 || self.cc == 88) {
            e1 = 112;
            self.lx_push(self.cc)?;
            self.advance();
        }
        loop {
            if self.cc | 0x20 == e1 {
                self.lx_push(self.cc)?;
                self.advance();
                if self.cc == 43 || self.cc == 45 {
                    self.lx_push(self.cc)?;
                    self.advance();
                }
            } else if is_xdigit(self.cc) || self.cc == 46 {
                self.lx_push(self.cc)?;
                self.advance();
            } else {
                break;
            }
        }
        if is_alpha(self.cc) {
            return self.fail_at(Code::BadNumber, line);
        }
        match num::parse(&self.lx[..self.lxn]) {
            Some(Num::Int(v)) => Ok(self.mk(T::Int, v as u32, line)),
            Some(Num::Float(f)) => Ok(self.mk(T::Float, f.to_bits(), line)),
            None => self.fail_at(Code::BadNumber, line),
        }
    }

    fn read_name(&mut self, line: u32) -> R<Tok> {
        while is_alpha(self.cc) || is_digit(self.cc) {
            self.lx_push(self.cc)?;
            self.advance();
        }
        let w = &self.lx[..self.lxn];
        if let Some(k) = KEYWORDS.iter().find(|k| k.0 == w) {
            return Ok(self.mk(k.1, 0, line));
        }
        let mut buf = [0u8; LX];
        buf[..self.lxn].copy_from_slice(w);
        let id = self.intern(&buf[..self.lxn])?;
        Ok(self.mk(T::Name, id as u32, line))
    }

    /// two-character operators: if the current char is `second` take it and give `two`
    fn pair(&mut self, second: i32, two: T, one: T, line: u32) -> Tok {
        self.advance();
        if self.cc == second {
            self.advance();
            return self.mk(two, 0, line);
        }
        self.mk(one, 0, line)
    }

    fn scan(&mut self) -> R<Tok> {
        self.lxn = 0;
        loop {
            let line = self.line;
            let c = self.cc;
            let single = |t: T| Tok { t, a: 0, line };
            match c {
                -1 => return Ok(single(T::Eof)),
                10 | 13 => self.newline(),
                32 | 9 | 11 | 12 => self.advance(),
                45 => {
                    self.advance();
                    if self.cc != 45 {
                        return Ok(single(T::Minus));
                    }
                    self.advance();
                    self.comment()?;
                }
                91 => {
                    self.advance();
                    let lvl = self.sep_count();
                    if self.cc == 91 {
                        self.advance();
                        self.z.clear(SCRATCH);
                        self.long_string(lvl, true, line)?;
                        return Ok(self.mk(T::Str, 0, line));
                    }
                    if lvl == 0 {
                        return Ok(single(T::LBracket));
                    }
                    return self.fail_at(Code::Unexpected, line);
                }
                61 => return Ok(self.pair(61, T::Eq, T::Assign, line)),
                60 => {
                    self.advance();
                    return Ok(match self.cc {
                        61 => {
                            self.advance();
                            single(T::Le)
                        }
                        60 => {
                            self.advance();
                            single(T::Shl)
                        }
                        _ => single(T::Lt),
                    });
                }
                62 => {
                    self.advance();
                    return Ok(match self.cc {
                        61 => {
                            self.advance();
                            single(T::Ge)
                        }
                        62 => {
                            self.advance();
                            single(T::Shr)
                        }
                        _ => single(T::Gt),
                    });
                }
                47 => return Ok(self.pair(47, T::DSlash, T::Slash, line)),
                126 => return Ok(self.pair(61, T::Ne, T::Tilde, line)),
                58 => return Ok(self.pair(58, T::DColon, T::Colon, line)),
                34 | 39 => {
                    self.z.clear(SCRATCH);
                    self.short_string(c, line)?;
                    return Ok(self.mk(T::Str, 0, line));
                }
                46 => {
                    self.advance();
                    if self.cc == 46 {
                        self.advance();
                        if self.cc == 46 {
                            self.advance();
                            return Ok(single(T::Dots));
                        }
                        return Ok(single(T::Concat));
                    }
                    if !is_digit(self.cc) {
                        return Ok(single(T::Dot));
                    }
                    self.lx_push(46)?;
                    return self.read_numeral_after_dot(line);
                }
                48..=57 => return self.read_numeral(line),
                _ if is_alpha(c) => return self.read_name(line),
                _ => {
                    let t = match c {
                        43 => T::Plus,
                        42 => T::Star,
                        37 => T::Percent,
                        94 => T::Caret,
                        35 => T::Hash,
                        38 => T::Amp,
                        124 => T::Pipe,
                        40 => T::LParen,
                        41 => T::RParen,
                        123 => T::LBrace,
                        125 => T::RBrace,
                        93 => T::RBracket,
                        59 => T::Semi,
                        44 => T::Comma,
                        _ => return self.fail_at(Code::Unexpected, line),
                    };
                    self.advance();
                    return Ok(single(t));
                }
            }
        }
    }

    // a number that started with a dot: the dot is in lx, the current char is a digit
    fn read_numeral_after_dot(&mut self, line: u32) -> R<Tok> {
        loop {
            if self.cc | 0x20 == 101 {
                self.lx_push(self.cc)?;
                self.advance();
                if self.cc == 43 || self.cc == 45 {
                    self.lx_push(self.cc)?;
                    self.advance();
                }
            } else if is_xdigit(self.cc) || self.cc == 46 {
                self.lx_push(self.cc)?;
                self.advance();
            } else {
                break;
            }
        }
        if is_alpha(self.cc) {
            return self.fail_at(Code::BadNumber, line);
        }
        match num::parse(&self.lx[..self.lxn]) {
            Some(Num::Float(f)) => Ok(self.mk(T::Float, f.to_bits(), line)),
            Some(Num::Int(v)) => Ok(self.mk(T::Int, v as u32, line)),
            None => self.fail_at(Code::BadNumber, line),
        }
    }

    /// the name id of `bytes`, added when new
    pub(crate) fn intern(&mut self, bytes: &[u8]) -> R<u16> {
        let mut p = self.z.start(NAMES);
        let end = self.z.end(NAMES);
        let mut id = 0u16;
        while p < end {
            let n = self.z.u8_at(p) as usize;
            if self.z.slice(p + 1, n) == bytes {
                return Ok(id);
            }
            p += 1 + n;
            id += 1;
        }
        if self.nn >= 0x7fff {
            return Err(Code::WorkFull);
        }
        self.z.push_byte(NAMES, bytes.len() as u8)?;
        self.z.push(NAMES, bytes)?;
        self.nn += 1;
        Ok(id)
    }
}

/// UTF-8 of v (up to 6 bytes, as Lua allows); written at the end of buf; returns the length
fn utf8(v: u32, buf: &mut [u8; 8]) -> usize {
    if v < 0x80 {
        buf[7] = v as u8;
        return 1;
    }
    let mut x = v;
    let mut n = 0;
    let mut mfb = 0x3f;
    loop {
        buf[7 - n] = 0x80 | (x & 0x3f) as u8;
        n += 1;
        x >>= 6;
        mfb >>= 1;
        if x <= mfb {
            break;
        }
    }
    buf[7 - n] = (((!mfb << 1) & 0xff) | x) as u8;
    n + 1
}
