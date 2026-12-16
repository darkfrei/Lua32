// drawing one stripe from the display list: clearing, points, lines (Bresenham) and filled
// triangles (top-left rule). all integer math.

use super::{decode, Cmd, ROW_BYTES, STRIPE_BYTES, STRIPE_H, WIDTH};

/// the stripe being drawn: rows y0 .. y0 + 15 of the panel
struct Stripe<'a> {
    buf: &'a mut [u8; STRIPE_BYTES],
    y0: i32,
}

impl Stripe<'_> {
    fn has_row(&self, y: i32) -> bool {
        y >= self.y0 && y < self.y0 + STRIPE_H as i32
    }

    fn inside(&self, x: i32, y: i32) -> bool {
        (0..WIDTH).contains(&x) && self.has_row(y)
    }

    fn row(&mut self, y: i32) -> Option<&mut [u8]> {
        let at = (y - self.y0) as usize * ROW_BYTES;
        self.buf.get_mut(at..at + ROW_BYTES)
    }

    fn set(&mut self, x: i32, y: i32, c: u8) {
        if !self.inside(x, y) {
            return;
        }
        if let Some(b) = self.row(y).and_then(|r| r.get_mut(x as usize / 2)) {
            *b = if x & 1 == 0 { (*b & 0x0F) | (c << 4) } else { (*b & 0xF0) | c };
        }
    }

    /// pixels xa ..= xb of row y
    fn span(&mut self, y: i32, xa: i32, xb: i32, c: u8) {
        let (mut a, mut b) = (xa.max(0), xb.min(WIDTH - 1));
        if a > b || !self.has_row(y) {
            return;
        }
        if a & 1 == 1 {
            self.set(a, y, c);
            a += 1;
        }
        if b >= a && b & 1 == 0 {
            self.set(b, y, c);
            b -= 1;
        }
        if a <= b {
            if let Some(bytes) = self.row(y).and_then(|r| r.get_mut(a as usize / 2..=b as usize / 2)) {
                bytes.fill(c * 17);
            }
        }
    }
}

/// draw the commands of `list` into the stripe that starts at row `y0`; the stripe starts as
/// colour 0
pub fn draw_stripe(list: &[u8], y0: usize, out: &mut [u8; STRIPE_BYTES]) {
    out.fill(0);
    let mut s = Stripe { buf: out, y0: y0 as i32 };
    let mut pos = 0;
    while let Some((cmd, next)) = decode(list, pos) {
        match cmd {
            Cmd::Cls(c) => s.buf.fill(c * 17),
            Cmd::Pset(x, y, c) => s.set(x, y, c),
            Cmd::Line(l, c) => line(&mut s, l, c),
            Cmd::Tri(t, c) => tri(&mut s, t, c),
        }
        pos = next;
    }
}

fn line(s: &mut Stripe, l: [i32; 4], c: u8) {
    let [x0, y0, x1, y1] = l;
    if y0.max(y1) < s.y0 || y0.min(y1) >= s.y0 + STRIPE_H as i32 || x0.max(x1) < 0 || x0.min(x1) >= WIDTH {
        return;
    }
    let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
    let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
    let (mut x, mut y, mut err) = (x0, y0, dx + dy);
    let mut seen = false;
    loop {
        if s.inside(x, y) {
            s.set(x, y, c);
            seen = true;
        } else if seen {
            break;
        }
        if x == x1 && y == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

/// twice the signed area: positive when c is on the inner side of a -> b
pub(super) fn orient(ax: i32, ay: i32, bx: i32, by: i32, cx: i32, cy: i32) -> i64 {
    (bx - ax) as i64 * (cy - ay) as i64 - (by - ay) as i64 * (cx - ax) as i64
}

/// one edge a -> b: w(p) = dx * (py - ay) - dy * (px - ax) is positive inside. a pixel on the
/// edge (w = 0) is inside only for a top or left edge
struct Edge {
    ax: i32,
    ay: i32,
    dx: i32,
    dy: i32,
    min: i64,
}

impl Edge {
    fn new(ax: i32, ay: i32, bx: i32, by: i32) -> Edge {
        let (dx, dy) = (bx - ax, by - ay);
        let top_left = (dy == 0 && dx > 0) || dy < 0;
        Edge { ax, ay, dx, dy, min: if top_left { 0 } else { 1 } }
    }

    fn at(&self, px: i32, py: i32) -> i64 {
        self.dx as i64 * (py - self.ay) as i64 - self.dy as i64 * (px - self.ax) as i64
    }
}

fn tri(s: &mut Stripe, t: [i32; 6], c: u8) {
    let [ax, ay, mut bx, mut by, mut cx, mut cy] = t;
    let area = orient(ax, ay, bx, by, cx, cy);
    if area == 0 {
        return;
    }
    if area < 0 {
        core::mem::swap(&mut bx, &mut cx);
        core::mem::swap(&mut by, &mut cy);
    }
    let x_lo = ax.min(bx).min(cx).max(0);
    let x_hi = ax.max(bx).max(cx).min(WIDTH - 1);
    let y_lo = ay.min(by).min(cy).max(s.y0);
    let y_hi = ay.max(by).max(cy).min(s.y0 + STRIPE_H as i32 - 1);
    let e = [Edge::new(ax, ay, bx, by), Edge::new(bx, by, cx, cy), Edge::new(cx, cy, ax, ay)];
    for y in y_lo..=y_hi {
        tri_row(s, &e, y, x_lo, x_hi, c);
    }
}

/// one row of a triangle: the inside is one run of pixels, so stop after its end
fn tri_row(s: &mut Stripe, e: &[Edge; 3], y: i32, x_lo: i32, x_hi: i32, c: u8) {
    let mut w = [e[0].at(x_lo, y), e[1].at(x_lo, y), e[2].at(x_lo, y)];
    let mut start = None;
    let mut x = x_lo;
    while x <= x_hi {
        let inside = w[0] >= e[0].min && w[1] >= e[1].min && w[2] >= e[2].min;
        if inside {
            start.get_or_insert(x);
        } else if start.is_some() {
            break;
        }
        for (wi, ei) in w.iter_mut().zip(e) {
            *wi -= ei.dy as i64;
        }
        x += 1;
    }
    if let Some(a) = start {
        s.span(y, a, x - 1, c);
    }
}
