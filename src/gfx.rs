// the renderer (docs/design.md, 13): a display list in a buffer given by the caller, and the
// drawing of one stripe (240 x 16 pixels, 4 bits per pixel) from that list. no_std, no alloc,
// no unsafe, no float: every edge is integer math, so the pc and the chip draw the same pixels.
// a pixel (x, y) has its centre at the integer point (x, y); the vertices of lines and
// triangles are integer points too.
//
// the list: one command is a byte (the operation in the high nibble, the colour in the low
// nibble) and the coordinates as little endian i16, already rotated and clamped:
//   cls 1 byte, pset 5, line 9, tri 13 bytes.
// a stripe: 120 bytes per row, 16 rows; pixel x of a row is in byte x / 2, the even x in the
// high nibble (so a hex dump reads left to right).

mod palette;
mod raster;

pub use palette::{expand_rgb565, PALETTE, RGB565};
pub use raster::draw_stripe;

/// the panel: 240 x 320 pixels
pub const WIDTH: i32 = 240;
pub const HEIGHT: i32 = 320;
pub const STRIPE_H: usize = 16;
pub const STRIPES: usize = 20;
pub const ROW_BYTES: usize = 120;
/// bytes of one stripe, 4 bits per pixel
pub const STRIPE_BYTES: usize = ROW_BYTES * STRIPE_H;
pub const STRIPE_PIXELS: usize = 240 * STRIPE_H;
/// bytes of one stripe as RGB565 (two bytes per pixel, high byte first)
pub const RGB565_BYTES: usize = STRIPE_PIXELS * 2;

const OP_CLS: u8 = 0;
const OP_PSET: u8 = 1;
const OP_LINE: u8 = 2;
const OP_TRI: u8 = 3;

/// logical coordinates are clamped to this before they are rotated
const LIMIT: i32 = 30000;
/// the work estimate of a command is 1 + clipped area / 2^AREA_SHIFT
const AREA_SHIFT: u32 = 4;

/// how the logical picture sits on the panel (settings.lua `rotation`)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rot {
    R0,
    R90,
    R180,
    R270,
}

impl Rot {
    /// 90, 180, 270; anything else is 0
    pub fn from_degrees(d: u16) -> Rot {
        match d {
            90 => Rot::R90,
            180 => Rot::R180,
            270 => Rot::R270,
            _ => Rot::R0,
        }
    }

    pub fn degrees(self) -> u16 {
        match self {
            Rot::R0 => 0,
            Rot::R90 => 90,
            Rot::R180 => 180,
            Rot::R270 => 270,
        }
    }

    /// (width, height) of the logical picture: `gfx.width`, `gfx.height`
    pub fn size(self) -> (i32, i32) {
        match self {
            Rot::R0 | Rot::R180 => (WIDTH, HEIGHT),
            Rot::R90 | Rot::R270 => (HEIGHT, WIDTH),
        }
    }

    /// a logical point on the panel (clockwise turn for 90)
    pub fn map(self, x: i32, y: i32) -> (i32, i32) {
        match self {
            Rot::R0 => (x, y),
            Rot::R90 => (WIDTH - 1 - y, x),
            Rot::R180 => (WIDTH - 1 - x, HEIGHT - 1 - y),
            Rot::R270 => (y, HEIGHT - 1 - x),
        }
    }
}

/// the list has no room for the command
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Full;

/// a display list in a buffer of the caller. every command returns its work estimate (at least
/// 1) for the step budget, or `Full`.
pub struct List<'a> {
    buf: &'a mut [u8],
    len: usize,
    rot: Rot,
}

fn clamp(v: i32) -> i32 {
    v.clamp(-LIMIT, LIMIT)
}

fn area_cost(w: i32, h: i32) -> u32 {
    1 + ((w as u32).saturating_mul(h as u32) >> AREA_SHIFT)
}

/// the part of a box that is on the panel: (x0, y0, x1, y1), none when it is outside
fn clip_box(x0: i32, y0: i32, x1: i32, y1: i32) -> Option<(i32, i32, i32, i32)> {
    let (a, b, c, d) = (x0.max(0), y0.max(0), x1.min(WIDTH - 1), y1.min(HEIGHT - 1));
    (a <= c && b <= d).then_some((a, b, c, d))
}

impl<'a> List<'a> {
    /// an empty list; the logical coordinates of the commands are rotated by `rot`
    pub fn new(buf: &'a mut [u8], rot: Rot) -> List<'a> {
        List { buf, len: 0, rot }
    }

    /// a list that already holds `len` bytes of commands
    pub fn resume(buf: &'a mut [u8], len: usize, rot: Rot) -> List<'a> {
        let len = len.min(buf.len());
        List { buf, len, rot }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }

    /// the commands recorded so far
    pub fn bytes(&self) -> &[u8] {
        self.buf.get(..self.len).unwrap_or(&[])
    }

    fn push(&mut self, op: u8, colour: u8, pts: &[i32]) -> Result<(), Full> {
        let end = self.len + 1 + 2 * pts.len();
        let dst = self.buf.get_mut(self.len..end).ok_or(Full)?;
        let (head, rest) = dst.split_first_mut().ok_or(Full)?;
        *head = (op << 4) | (colour & 15);
        for (chunk, v) in rest.chunks_exact_mut(2).zip(pts) {
            chunk.copy_from_slice(&(*v as i16).to_le_bytes());
        }
        self.len = end;
        Ok(())
    }

    fn point(&self, x: i32, y: i32) -> (i32, i32) {
        self.rot.map(clamp(x), clamp(y))
    }

    /// clear the picture: everything recorded before is invisible now, so the list restarts
    pub fn cls(&mut self, colour: u8) -> Result<u32, Full> {
        self.len = 0;
        self.push(OP_CLS, colour, &[])?;
        Ok(area_cost(WIDTH, HEIGHT))
    }

    pub fn pset(&mut self, x: i32, y: i32, colour: u8) -> Result<u32, Full> {
        let (px, py) = self.point(x, y);
        if clip_box(px, py, px, py).is_some() {
            self.push(OP_PSET, colour, &[px, py])?;
        }
        Ok(1)
    }

    /// Bresenham from the first point to the second, both ends drawn
    pub fn line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, colour: u8) -> Result<u32, Full> {
        let (ax, ay) = self.point(x0, y0);
        let (bx, by) = self.point(x1, y1);
        // both ends beyond the same side, or a line that passes the screen by: not recorded
        if clip_box(ax.min(bx), ay.min(by), ax.max(bx), ay.max(by)).is_none() {
            return Ok(1);
        }
        let Some((first, last)) = raster::visible_steps([ax, ay, bx, by], 0, HEIGHT - 1) else { return Ok(1) };
        self.push(OP_LINE, colour, &[ax, ay, bx, by])?;
        Ok(1 + ((last - first + 1) >> 2))
    }

    /// the pixels whose centre is inside, top-left rule; a degenerate triangle draws nothing
    #[allow(clippy::too_many_arguments)]
    pub fn tri(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, x2: i32, y2: i32, colour: u8) -> Result<u32, Full> {
        let (ax, ay) = self.point(x0, y0);
        let (bx, by) = self.point(x1, y1);
        let (cx, cy) = self.point(x2, y2);
        if raster::orient(ax, ay, bx, by, cx, cy) == 0 {
            return Ok(1);
        }
        let (lx, ly) = (ax.min(bx).min(cx), ay.min(by).min(cy));
        let (hx, hy) = (ax.max(bx).max(cx), ay.max(by).max(cy));
        let Some((cx0, cy0, cx1, cy1)) = clip_box(lx, ly, hx, hy) else { return Ok(1) };
        self.push(OP_TRI, colour, &[ax, ay, bx, by, cx, cy])?;
        Ok(area_cost(cx1 - cx0 + 1, cy1 - cy0 + 1))
    }
}

/// one decoded command
#[derive(Clone, Copy)]
enum Cmd {
    Cls(u8),
    Pset(i32, i32, u8),
    Line([i32; 4], u8),
    Tri([i32; 6], u8),
}

/// the command at `pos` and the position after it; none at the end or at damaged bytes
fn decode(list: &[u8], pos: usize) -> Option<(Cmd, usize)> {
    let head = *list.get(pos)?;
    let c = head & 15;
    let n = match head >> 4 {
        OP_CLS => 0,
        OP_PSET => 2,
        OP_LINE => 4,
        OP_TRI => 6,
        _ => return None,
    };
    let mut v = [0i32; 6];
    for (i, slot) in v.iter_mut().take(n).enumerate() {
        let at = pos + 1 + 2 * i;
        *slot = i16::from_le_bytes([*list.get(at)?, *list.get(at + 1)?]) as i32;
    }
    let cmd = match n {
        0 => Cmd::Cls(c),
        2 => Cmd::Pset(v[0], v[1], c),
        4 => Cmd::Line([v[0], v[1], v[2], v[3]], c),
        _ => Cmd::Tri(v, c),
    };
    Some((cmd, pos + 1 + 2 * n))
}
