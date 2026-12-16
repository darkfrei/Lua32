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

/// floor(num / den) without a 64 bit division instruction (den > 0)
fn div(num: u64, den: u64) -> u64 {
    let (mut q, mut rem) = (0u64, 0u64);
    for bit in (0..48).rev() {
        rem = (rem << 1) | ((num >> bit) & 1);
        q <<= 1;
        if rem >= den {
            rem -= den;
            q |= 1;
        }
    }
    q
}

/// the line as Bresenham walks it: `major` steps of the longer axis (n = 0 is the first pixel),
/// after n steps the shorter axis has moved k(n) = floor((2 m n + M) / (2 M)) times
struct Walk {
    ax: i64,
    ay: i64,
    sx: i32,
    sy: i32,
    x_major: bool,
    /// longest and shortest side in pixels
    long: i64,
    short: i64,
}

impl Walk {
    fn new(l: [i32; 4]) -> Walk {
        let [x0, y0, x1, y1] = l;
        let (ax, ay) = (((x1 - x0).abs()) as i64, ((y1 - y0).abs()) as i64);
        let x_major = ax >= ay;
        let (long, short) = if x_major { (ax, ay) } else { (ay, ax) };
        Walk { ax, ay, sx: if x0 < x1 { 1 } else { -1 }, sy: if y0 < y1 { 1 } else { -1 }, x_major, long, short }
    }

    /// the smallest n with k(n) >= kk (kk >= 1); short must be > 0
    fn first_with(&self, kk: i64) -> i64 {
        let num = (self.long * (2 * kk - 1)) as u64;
        let den = (2 * self.short) as u64;
        div(num + den - 1, den) as i64
    }

    fn minor_moves(&self, n: i64) -> i64 {
        div((2 * self.short * n + self.long) as u64, (2 * self.long) as u64) as i64
    }
}

/// the steps (first, last) of the line whose pixels are on the screen and in the rows
/// ylo ..= yhi, counted from the first pixel; none when no pixel is. exact: the pixels are
/// those of the whole line, cut to the rectangle
pub(super) fn visible_steps(l: [i32; 4], ylo: i32, yhi: i32) -> Option<(u32, u32)> {
    let [x0, y0, ..] = l;
    let w = Walk::new(l);
    if w.long == 0 {
        let inside = (0..WIDTH).contains(&x0) && (ylo..=yhi).contains(&y0);
        return inside.then_some((0, 0));
    }
    let (p0, ps, plo, phi, q0, qs, qlo, qhi) = if w.x_major {
        (x0, w.sx, 0, WIDTH - 1, y0, w.sy, ylo, yhi)
    } else {
        (y0, w.sy, ylo, yhi, x0, w.sx, 0, WIDTH - 1)
    };
    let (p0, ps, plo, phi) = (p0 as i64, ps as i64, plo as i64, phi as i64);
    let (q0, qs, qlo, qhi) = (q0 as i64, qs as i64, qlo as i64, qhi as i64);
    // the long axis moves one pixel per step
    let (mut lo, mut hi) = if ps > 0 { (plo - p0, phi - p0) } else { (p0 - phi, p0 - plo) };
    lo = lo.max(0);
    hi = hi.min(w.long);
    // the short axis moved k times: kl ..= kh
    let (kl, kh) = if qs > 0 { (qlo - q0, qhi - q0) } else { (q0 - qhi, q0 - qlo) };
    if kh < 0 {
        return None;
    }
    if w.short == 0 {
        if kl > 0 {
            return None;
        }
    } else {
        if kl > 0 {
            lo = lo.max(w.first_with(kl));
        }
        hi = hi.min(w.first_with(kh + 1) - 1);
    }
    (lo <= hi).then_some((lo as u32, hi as u32))
}

fn line(s: &mut Stripe, l: [i32; 4], c: u8) {
    let [x0, y0, x1, y1] = l;
    if y0.max(y1) < s.y0 || y0.min(y1) >= s.y0 + STRIPE_H as i32 || x0.max(x1) < 0 || x0.min(x1) >= WIDTH {
        return;
    }
    let Some((first, last)) = visible_steps(l, s.y0, s.y0 + STRIPE_H as i32 - 1) else { return };
    let w = Walk::new(l);
    // the state of the walk at the first visible step
    let n = first as i64;
    let k = if w.short == 0 { 0 } else { w.minor_moves(n) };
    let (nx, ny) = if w.x_major { (n, k) } else { (k, n) };
    let mut x = x0 + w.sx * nx as i32;
    let mut y = y0 + w.sy * ny as i32;
    let (dx, dy) = (w.ax as i32, -(w.ay as i32));
    let mut err = (w.ax - w.ay - nx * w.ay + ny * w.ax) as i32;
    for _ in first..=last {
        s.set(x, y, c);
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += w.sx;
        }
        if e2 <= dx {
            err += dx;
            y += w.sy;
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
    let (top, bottom) = (ay.min(by).min(cy), ay.max(by).max(cy));
    if bottom < s.y0 || top >= s.y0 + STRIPE_H as i32 {
        return;
    }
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
