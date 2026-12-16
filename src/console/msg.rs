// a short message in a fixed buffer, built without core::fmt (the chip has no formatting code).

use crate::num;

pub const MSG_MAX: usize = 200;

#[derive(Clone, Copy)]
pub struct Msg {
    buf: [u8; MSG_MAX],
    len: usize,
}

impl Default for Msg {
    fn default() -> Self {
        Msg::new()
    }
}

impl Msg {
    pub const fn new() -> Msg {
        Msg { buf: [0; MSG_MAX], len: 0 }
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }

    /// append text; what does not fit is cut
    pub fn text(&mut self, s: &[u8]) -> &mut Msg {
        let n = s.len().min(MSG_MAX - self.len);
        self.buf[self.len..self.len + n].copy_from_slice(&s[..n]);
        self.len += n;
        self
    }

    pub fn str(&mut self, s: &str) -> &mut Msg {
        self.text(s.as_bytes())
    }

    pub fn int(&mut self, v: i32) -> &mut Msg {
        let mut b = [0u8; num::NUM_BUF];
        let n = num::fmt_int(v, &mut b);
        self.text(&b[..n])
    }
}
