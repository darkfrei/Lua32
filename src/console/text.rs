// the text console: what `print` writes, wrapped into lines of a fixed width. the display of
// the reference console is 240x320 and a character cell is 6x10, so 40 columns and 32 rows.
// no alloc: the lines are a ring of fixed arrays.

pub const COLS: usize = 40;
pub const ROWS: usize = 32;

#[derive(Clone, Copy)]
struct Line {
    text: [u8; COLS],
    len: u8,
    err: bool,
}

const EMPTY: Line = Line { text: [0; COLS], len: 0, err: false };

pub struct TextScreen {
    lines: [Line; ROWS],
    /// index of the line that is being written
    cur: usize,
    /// how many lines are in use (at most ROWS)
    used: usize,
    /// new text is marked as an error message
    pub err: bool,
    /// the number of lines ever started (tests and the page can see that something scrolled)
    pub total: u32,
}

impl Default for TextScreen {
    fn default() -> Self {
        TextScreen::new()
    }
}

impl TextScreen {
    pub const fn new() -> TextScreen {
        TextScreen { lines: [EMPTY; ROWS], cur: 0, used: 1, err: false, total: 1 }
    }

    pub fn clear(&mut self) {
        *self = TextScreen::new();
    }

    fn new_line(&mut self) {
        self.cur = (self.cur + 1) % ROWS;
        self.lines[self.cur] = Line { err: self.err, ..EMPTY };
        self.used = (self.used + 1).min(ROWS);
        self.total = self.total.wrapping_add(1);
    }

    fn put(&mut self, b: u8) {
        if b == b'\n' {
            self.new_line();
            return;
        }
        if self.lines[self.cur].len as usize == COLS {
            self.new_line();
        }
        let b = if b == b'\t' {
            b' '
        } else if (32..127).contains(&b) {
            b
        } else {
            b'?'
        };
        let l = &mut self.lines[self.cur];
        if l.len == 0 {
            l.err = self.err;
        }
        l.text[l.len as usize] = b;
        l.len += 1;
    }

    /// write bytes; a newline starts a new line, long lines wrap, other control bytes show as ?
    pub fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.put(b);
        }
    }

    /// the number of lines in use (the last one may be empty: the line being written)
    pub fn rows(&self) -> usize {
        self.used
    }

    /// line i counted from the top of the screen (0 is the oldest line still shown)
    pub fn line(&self, i: usize) -> (&[u8], bool) {
        if i >= self.used {
            return (&[], false);
        }
        let first = (self.cur + ROWS + 1 - self.used) % ROWS;
        let l = &self.lines[(first + i) % ROWS];
        (&l.text[..l.len as usize], l.err)
    }
}
