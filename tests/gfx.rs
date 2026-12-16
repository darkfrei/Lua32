// the renderer: exact pixels of every primitive (docs/design.md, 13)
use lua32::gfx::{self, draw_stripe, expand_rgb565, Full, List, Rot, STRIPES, STRIPE_BYTES, STRIPE_H};

const W: usize = 240;
const H: usize = 320;

/// the whole panel as one colour per pixel, drawn stripe by stripe
fn render(list: &[u8]) -> Vec<u8> {
    let mut px = vec![0u8; W * H];
    let mut buf = [0u8; STRIPE_BYTES];
    for i in 0..STRIPES {
        draw_stripe(list, i * STRIPE_H, &mut buf);
        for y in 0..STRIPE_H {
            for x in 0..W {
                let b = buf[y * 120 + x / 2];
                px[(i * STRIPE_H + y) * W + x] = if x % 2 == 0 { b >> 4 } else { b & 15 };
            }
        }
    }
    px
}

fn at(px: &[u8], x: usize, y: usize) -> u8 {
    px[y * W + x]
}

/// a box of the picture as text: '.' is colour 0, else the colour as a hex digit
fn pic(px: &[u8], x0: usize, y0: usize, w: usize, h: usize) -> Vec<String> {
    (y0..y0 + h)
        .map(|y| (x0..x0 + w).map(|x| std::char::from_digit(at(px, x, y) as u32, 16).map_or('?', |c| if c == '0' { '.' } else { c })).collect())
        .collect()
}

fn count(px: &[u8]) -> usize {
    px.iter().filter(|&&c| c != 0).count()
}

fn new_list(buf: &mut [u8]) -> List<'_> {
    List::new(buf, Rot::R0)
}

/// the set of pixels (x, y) that a list draws
fn pixels(px: &[u8]) -> Vec<(i32, i32)> {
    (0..H).flat_map(|y| (0..W).map(move |x| (x, y))).filter(|&(x, y)| at(px, x, y) != 0).map(|(x, y)| (x as i32, y as i32)).collect()
}

struct Rng(u32);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        self.0 >> 8
    }

    fn range(&mut self, lo: i32, hi: i32) -> i32 {
        lo + (self.next() % (hi - lo + 1) as u32) as i32
    }
}

// cls and pset

#[test]
fn cls_fills_every_stripe_and_restarts_the_list() {
    let mut buf = [0u8; 256];
    let mut l = new_list(&mut buf);
    l.pset(1, 1, 3).unwrap();
    l.line(0, 0, 50, 50, 4).unwrap();
    assert!(l.len() > 1);
    l.cls(7).unwrap();
    assert_eq!(l.len(), 1, "cls throws away what came before");
    let px = render(l.bytes());
    assert!(px.iter().all(|&c| c == 7));
    l.cls(0).unwrap();
    assert!(render(l.bytes()).iter().all(|&c| c == 0));
    // an empty list is a black frame; later commands draw over a cls
    let mut l2 = new_list(&mut buf);
    assert!(l2.is_empty());
    assert!(render(l2.bytes()).iter().all(|&c| c == 0));
    l2.cls(15).unwrap();
    l2.pset(2, 2, 1).unwrap();
    let px = render(l2.bytes());
    assert_eq!((at(&px, 2, 2), at(&px, 3, 2), at(&px, 0, 0)), (1, 15, 15));
}

#[test]
fn pset_both_nibbles_corners_and_outside() {
    let mut buf = [0u8; 256];
    let mut l = new_list(&mut buf);
    for (x, y, c) in [(0, 0, 1), (1, 0, 2), (2, 0, 3), (239, 0, 4), (238, 1, 5), (0, 319, 6), (239, 319, 15), (7, 16, 9), (8, 15, 10)] {
        assert_eq!(l.pset(x, y, c), Ok(1));
    }
    let before = l.len();
    for (x, y) in [(-1, 0), (0, -1), (240, 0), (0, 320), (i32::MAX, 5), (i32::MIN, 5), (5, i32::MAX), (100000, 100000)] {
        l.pset(x, y, 3).unwrap();
    }
    assert_eq!(l.len(), before, "outside points are not even recorded");
    let px = render(l.bytes());
    assert_eq!(pic(&px, 0, 0, 4, 1), vec!["123."]);
    assert_eq!((at(&px, 239, 0), at(&px, 238, 1), at(&px, 0, 319), at(&px, 239, 319)), (4, 5, 6, 15));
    assert_eq!((at(&px, 7, 16), at(&px, 8, 15)), (9, 10), "stripe borders");
    assert_eq!(count(&px), 9);
}

#[test]
fn later_commands_draw_over_earlier_ones() {
    let mut buf = [0u8; 256];
    let mut l = new_list(&mut buf);
    l.pset(5, 5, 1).unwrap();
    l.pset(5, 5, 2).unwrap();
    l.pset(6, 5, 3).unwrap();
    l.pset(6, 5, 0).unwrap();
    let px = render(l.bytes());
    assert_eq!((at(&px, 5, 5), at(&px, 6, 5)), (2, 0));
}

// lines

#[test]
fn line_hand_checked() {
    let mut buf = [0u8; 256];
    let mut l = new_list(&mut buf);
    l.line(0, 0, 5, 2, 1).unwrap();
    assert_eq!(pic(&render(l.bytes()), 0, 0, 7, 4), vec!["11.....", "..11...", "....11.", "......."]);
    // horizontal, vertical and diagonal; both ends are drawn
    let mut l = new_list(&mut buf);
    l.line(2, 1, 6, 1, 2).unwrap();
    l.line(1, 3, 1, 6, 3).unwrap();
    l.line(3, 3, 6, 6, 4).unwrap();
    assert_eq!(
        pic(&render(l.bytes()), 0, 0, 8, 8),
        vec!["........", "..22222.", "........", ".3.4....", ".3..4...", ".3...4..", ".3....4.", "........"]
    );
    // a steep line
    let mut l = new_list(&mut buf);
    l.line(0, 0, 2, 5, 5).unwrap();
    assert_eq!(pic(&render(l.bytes()), 0, 0, 3, 6), vec!["5..", "5..", ".5.", ".5.", "..5", "..5"]);
    // one point
    let mut l = new_list(&mut buf);
    l.line(9, 9, 9, 9, 6).unwrap();
    assert_eq!(pixels(&render(l.bytes())), vec![(9, 9)]);
}

#[test]
fn line_goes_from_the_first_point_to_the_second() {
    // a tie in the middle goes the same way each time: the same pixels in the same direction
    let mut buf = [0u8; 256];
    let mut l = new_list(&mut buf);
    l.line(10, 10, 20, 15, 1).unwrap();
    let a = pixels(&render(l.bytes()));
    let mut l = new_list(&mut buf);
    l.line(10, 10, 20, 15, 1).unwrap();
    assert_eq!(a, pixels(&render(l.bytes())));
    assert_eq!(a.len(), 11);
    assert_eq!((a[0], *a.last().unwrap()), ((10, 10), (20, 15)));
}

/// the plain Bresenham with no clipping, for lines of any length
fn ref_line(x0: i32, y0: i32, x1: i32, y1: i32) -> Vec<(i32, i32)> {
    let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
    let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
    let (mut x, mut y, mut err) = (x0, y0, dx + dy);
    let mut v = vec![];
    loop {
        v.push((x, y));
        if x == x1 && y == y1 {
            return v;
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

fn check_line(x0: i32, y0: i32, x1: i32, y1: i32) {
    let mut buf = [0u8; 64];
    let mut l = new_list(&mut buf);
    l.line(x0, y0, x1, y1, 9).unwrap();
    let mut want: Vec<(i32, i32)> = ref_line(x0, y0, x1, y1).into_iter().filter(|&(x, y)| (0..W as i32).contains(&x) && (0..H as i32).contains(&y)).collect();
    want.sort_by_key(|&(x, y)| (y, x));
    want.dedup();
    assert_eq!(pixels(&render(l.bytes())), want, "line {} {} {} {}", x0, y0, x1, y1);
}

#[test]
fn clipped_lines_equal_the_unclipped_line_cut_to_the_screen() {
    let mut r = Rng(5);
    for _ in 0..300 {
        check_line(r.range(-300, 540), r.range(-300, 620), r.range(-300, 540), r.range(-300, 620));
    }
    // far outside, through the screen, and beyond the clamp
    for (a, b, c, d) in [(-20000, -20000, 20000, 20000), (-30000, 100, 30000, 140), (120, -29000, 100, 29000), (-30000, -30000, 30000, 29999), (30000, 5, -30000, 7)] {
        check_line(a, b, c, d);
    }
    // lines that miss the screen draw nothing and are not recorded
    let mut buf = [0u8; 64];
    let mut l = new_list(&mut buf);
    for (a, b, c, d) in [(-10, -10, -1, 400), (240, 0, 500, 500), (-100, 330, 400, 321), (0, -5, 239, -1)] {
        l.line(a, b, c, d, 1).unwrap();
    }
    assert!(l.is_empty());
    // a line that crosses the stripe borders
    check_line(5, 0, 230, 319);
    check_line(239, 0, 0, 319);
}

#[test]
fn many_lines_from_far_outside_equal_the_unclipped_line() {
    let mut r = Rng(77);
    // endpoints anywhere in the clamp range
    for _ in 0..600 {
        check_line(r.range(-30000, 30000), r.range(-30000, 30000), r.range(-30000, 30000), r.range(-30000, 30000));
    }
    // lines that pass through the screen from far away, in all directions, steep and flat
    for _ in 0..900 {
        let (cx, cy) = (r.range(0, 239), r.range(0, 319));
        let (dx, dy) = (r.range(-1000, 1000), r.range(-1000, 1000));
        let k = 25000 / dx.abs().max(dy.abs()).max(1);
        check_line(cx - dx * k, cy - dy * k, cx + dx * k + r.range(-3, 3), cy + dy * k + r.range(-3, 3));
    }
    // axis parallel and exact diagonals from far away
    for (a, b, c, d) in [(-29000, 7, 29000, 7), (7, -29000, 7, 29000), (-29000, -29000, 29000, 29000), (29000, -29000, -29000, 29000), (-300, 3, 539, 3), (239, -5, 239, 400), (240, -5, 240, 400), (-1, 0, -1, 319), (0, 0, 239, 319), (-30000, 1, 30000, 2), (1, -30000, 2, 30000)] {
        check_line(a, b, c, d);
    }
    // near the edges of the screen, where the entry point is a tie or a corner
    for _ in 0..1500 {
        check_line(r.range(-40, 40), r.range(-40, 40), r.range(200, 280), r.range(280, 360));
        check_line(r.range(200, 280), r.range(-40, 40), r.range(-40, 40), r.range(280, 360));
    }
}

#[test]
fn lines_are_charged_by_their_visible_length() {
    let mut buf = [0u8; 64];
    let mut l = new_list(&mut buf);
    // 240 visible pixels of a line that is 60000 long
    assert_eq!(l.line(-30000, 7, 30000, 7, 1), Ok(1 + 240 / 4));
    // a corner cut: 51 pixels are visible
    let n = l.len();
    assert_eq!(l.line(-100, 150, 100, -50, 1), Ok(1 + 51 / 4));
    assert!(l.len() > n);
    let n = l.len();
    assert_eq!(l.line(-300, 100, 100, -300, 1), Ok(1));
    assert_eq!(l.len(), n, "a line that misses the corner is not recorded");
}

// triangles

#[test]
fn triangle_hand_checked() {
    let mut buf = [0u8; 256];
    let mut l = new_list(&mut buf);
    l.tri(0, 0, 4, 0, 0, 4, 1).unwrap();
    // the top edge and the left edge are in; the slanted edge x + y = 4 is out
    assert_eq!(pic(&render(l.bytes()), 0, 0, 6, 5), vec!["1111..", "111...", "11....", "1.....", "......"]);
    // the same triangle with the vertices in another order is the same picture
    for order in [[4, 0, 0, 4, 0, 0], [0, 4, 0, 0, 4, 0], [0, 0, 0, 4, 4, 0], [4, 0, 0, 0, 0, 4], [0, 4, 4, 0, 0, 0]] {
        let mut l = new_list(&mut buf);
        l.tri(order[0], order[1], order[2], order[3], order[4], order[5], 1).unwrap();
        assert_eq!(pic(&render(l.bytes()), 0, 0, 6, 5), vec!["1111..", "111...", "11....", "1.....", "......"], "{:?}", order);
    }
    // a triangle with the right angle at the other corner: the bottom and right edges are out
    let mut l = new_list(&mut buf);
    l.tri(4, 0, 4, 4, 0, 4, 2).unwrap();
    assert_eq!(pic(&render(l.bytes()), 0, 0, 6, 5), vec!["......", "...2..", "..22..", ".222..", "......"]);
    // a small one: three pixels, none, one
    let mut l = new_list(&mut buf);
    l.tri(10, 10, 12, 10, 10, 12, 3).unwrap();
    assert_eq!(pic(&render(l.bytes()), 10, 10, 4, 3), vec!["33..", "3...", "...."]);
    let mut l = new_list(&mut buf);
    l.tri(10, 10, 11, 10, 10, 11, 3).unwrap();
    assert_eq!(pixels(&render(l.bytes())), vec![(10, 10)]);
}

#[test]
fn two_triangles_on_a_shared_edge_cover_a_square_exactly_once() {
    let mut buf = [0u8; 256];
    for n in [1, 2, 3, 8, 17, 100, 233] {
        for (x0, y0) in [(0, 0), (5, 7), (3, 11)] {
            let (x1, y1) = (x0 + n, y0 + n);
            let mut l = new_list(&mut buf);
            l.tri(x0, y0, x1, y0, x0, y1, 1).unwrap();
            let a = pixels(&render(l.bytes()));
            let mut l = new_list(&mut buf);
            l.tri(x1, y0, x1, y1, x0, y1, 1).unwrap();
            let b = pixels(&render(l.bytes()));
            let mut all = [a.clone(), b.clone()].concat();
            all.sort();
            let mut want: Vec<(i32, i32)> = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).collect();
            want.sort();
            assert_eq!(all, want, "square {} at {} {}", n, x0, y0);
            assert!(a.iter().all(|p| !b.contains(p)), "no pixel twice");
        }
    }
}

/// the top-left rule written another way: the sample point is moved by (e, e * e) and a pixel
/// is inside when that point is strictly inside (exact numbers, no rule about edges needed)
fn ref_tri(v: [i32; 6]) -> Vec<(i32, i32)> {
    const B: i128 = 1 << 20;
    let p = |i: usize| (v[2 * i] as i128 * B * B, v[2 * i + 1] as i128 * B * B);
    let w = |a: (i128, i128), b: (i128, i128), q: (i128, i128)| (b.0 - a.0) * (q.1 - a.1) - (b.1 - a.1) * (q.0 - a.0);
    let (a, mut b, mut c) = (p(0), p(1), p(2));
    let area = w(a, b, c);
    if area == 0 {
        return vec![];
    }
    if area < 0 {
        std::mem::swap(&mut b, &mut c);
    }
    let (lx, hx) = (v[0].min(v[2]).min(v[4]).max(0), v[0].max(v[2]).max(v[4]).min(239));
    let (ly, hy) = (v[1].min(v[3]).min(v[5]).max(0), v[1].max(v[3]).max(v[5]).min(319));
    let mut out = vec![];
    for y in ly..=hy {
        for x in lx..=hx {
            let q = (x as i128 * B * B + B, y as i128 * B * B + 1);
            if w(a, b, q) > 0 && w(b, c, q) > 0 && w(c, a, q) > 0 {
                out.push((x, y));
            }
        }
    }
    out
}

fn tri_pixels(v: [i32; 6]) -> Vec<(i32, i32)> {
    let mut buf = [0u8; 64];
    let mut l = new_list(&mut buf);
    l.tri(v[0], v[1], v[2], v[3], v[4], v[5], 1).unwrap();
    pixels(&render(l.bytes()))
}

#[test]
fn random_triangles_match_the_reference() {
    let mut r = Rng(11);
    for _ in 0..400 {
        let v = [r.range(-40, 280), r.range(-40, 360), r.range(-40, 280), r.range(-40, 360), r.range(-40, 280), r.range(-40, 360)];
        assert_eq!(tri_pixels(v), ref_tri(v), "{:?}", v);
    }
    // small ones, where edges meet many pixel centres
    for _ in 0..400 {
        let v = [r.range(0, 9), r.range(0, 9), r.range(0, 9), r.range(0, 9), r.range(0, 9), r.range(0, 9)];
        assert_eq!(tri_pixels(v), ref_tri(v), "{:?}", v);
    }
}

#[test]
fn triangles_far_outside_are_clipped_exactly() {
    for v in [
        [-30000, -30000, 30000, -30000, 0, 30000],
        [-20000, 100, 25000, 90, 100, 20000],
        [120, -29000, -29000, 29000, 29000, 29000],
        [-5000, 0, 5000, 0, 0, 10],
        [-30000, 150, 30000, 151, -30000, 152],
    ] {
        assert_eq!(tri_pixels(v), ref_tri(v), "{:?}", v);
    }
    // a triangle that covers the screen is a full frame; outside the screen is nothing
    assert_eq!(tri_pixels([-1000, -1000, 5000, -1000, -1000, 5000]).len(), W * H);
    let mut buf = [0u8; 64];
    let mut l = new_list(&mut buf);
    l.tri(-50, -50, -10, -1, -1, -40, 1).unwrap();
    l.tri(240, 0, 300, 10, 250, 100, 1).unwrap();
    l.tri(0, 320, 100, 330, 50, 500, 1).unwrap();
    assert!(l.is_empty(), "triangles outside are not recorded");
}

#[test]
fn shared_edges_of_random_triangles_never_draw_a_pixel_twice() {
    let mut r = Rng(99);
    for _ in 0..300 {
        let a = (r.range(0, 60), r.range(0, 60));
        let b = (r.range(0, 60), r.range(0, 60));
        let c = (r.range(0, 60), r.range(0, 60));
        let d = (r.range(0, 60), r.range(0, 60));
        let side = |p: (i32, i32)| (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0);
        if side(c) == 0 || side(d) == 0 || (side(c) > 0) == (side(d) > 0) {
            continue;
        }
        let one = tri_pixels([a.0, a.1, b.0, b.1, c.0, c.1]);
        let two = tri_pixels([b.0, b.1, a.0, a.1, d.0, d.1]);
        assert!(one.iter().all(|p| !two.contains(p)), "{:?} {:?} {:?} {:?}", a, b, c, d);
    }
}

#[test]
fn degenerate_triangles_draw_nothing() {
    let mut buf = [0u8; 64];
    let mut l = new_list(&mut buf);
    for v in [[5, 5, 5, 5, 5, 5], [0, 0, 10, 10, 20, 20], [0, 0, 10, 0, 20, 0], [3, 3, 3, 9, 3, 20], [0, 0, 5, 5, 5, 5], [-30000, -30000, 0, 0, 30000, 30000]] {
        assert_eq!(l.tri(v[0], v[1], v[2], v[3], v[4], v[5], 1), Ok(1));
        assert_eq!(tri_pixels(v), vec![]);
    }
    assert!(l.is_empty(), "nothing is recorded");
}

// rotation

#[test]
fn rotation_maps_points_and_sizes() {
    assert_eq!(Rot::R0.size(), (240, 320));
    assert_eq!(Rot::R90.size(), (320, 240));
    assert_eq!(Rot::R180.size(), (240, 320));
    assert_eq!(Rot::R270.size(), (320, 240));
    for (deg, rot) in [(0, Rot::R0), (90, Rot::R90), (180, Rot::R180), (270, Rot::R270), (45, Rot::R0), (360, Rot::R0)] {
        assert_eq!(Rot::from_degrees(deg), rot);
    }
    assert_eq!(Rot::R90.degrees(), 90);
    let mut buf = [0u8; 64];
    // logical (3, 5) and the logical corners
    for (rot, p, want) in [
        (Rot::R0, (3, 5), (3, 5)),
        (Rot::R90, (3, 5), (234, 3)),
        (Rot::R180, (3, 5), (236, 314)),
        (Rot::R270, (3, 5), (5, 316)),
        (Rot::R90, (0, 0), (239, 0)),
        (Rot::R90, (319, 239), (0, 319)),
        (Rot::R270, (0, 0), (0, 319)),
        (Rot::R270, (319, 239), (239, 0)),
        (Rot::R180, (239, 319), (0, 0)),
    ] {
        let mut l = List::new(&mut buf, rot);
        l.pset(p.0, p.1, 5).unwrap();
        assert_eq!(pixels(&render(l.bytes())), vec![want], "{:?} {:?}", rot, p);
    }
    // the whole logical area is visible: 320 x 240 under 90 and 270
    for rot in [Rot::R90, Rot::R270] {
        let mut l = List::new(&mut buf, rot);
        l.cls(0).unwrap();
        l.pset(319, 0, 1).unwrap();
        l.pset(320, 0, 1).unwrap();
        l.pset(0, 239, 1).unwrap();
        l.pset(0, 240, 1).unwrap();
        assert_eq!(count(&render(l.bytes())), 2, "{:?}", rot);
    }
}

#[test]
fn rotated_lines_and_triangles_end_where_they_should() {
    let mut buf = [0u8; 64];
    // a horizontal line of the logical picture is a vertical line on the panel
    let mut l = List::new(&mut buf, Rot::R90);
    l.line(10, 20, 15, 20, 2).unwrap();
    assert_eq!(pixels(&render(l.bytes())), (10..=15).map(|y| (219, y)).collect::<Vec<_>>());
    let mut l = List::new(&mut buf, Rot::R270);
    l.line(10, 20, 15, 20, 2).unwrap();
    assert_eq!(pixels(&render(l.bytes())), (304..=309).map(|y| (20, y)).collect::<Vec<_>>());
    // a triangle: inside points are set, outside points are not, in every rotation
    for rot in [Rot::R0, Rot::R90, Rot::R180, Rot::R270] {
        let mut l = List::new(&mut buf, rot);
        l.tri(10, 10, 60, 10, 10, 60, 6).unwrap();
        let px = render(l.bytes());
        let (w, _) = rot.size();
        for (p, set) in [((20, 20), true), ((11, 11), true), ((55, 55), false), ((9, 9), false), ((200.min(w - 1), 5), false)] {
            let (x, y) = rot.map(p.0, p.1);
            assert_eq!(at(&px, x as usize, y as usize) == 6, set, "{:?} {:?}", rot, p);
        }
    }
}

// the list

#[test]
fn list_full_and_sizes() {
    let mut buf = [0u8; 40];
    let mut l = new_list(&mut buf);
    assert_eq!(l.pset(1, 1, 1), Ok(1));
    assert_eq!(l.len(), 5);
    l.line(0, 0, 9, 9, 1).unwrap();
    assert_eq!(l.len(), 14);
    l.tri(0, 0, 9, 0, 0, 9, 1).unwrap();
    assert_eq!(l.len(), 27);
    // 13 bytes fit in the 13 that are left, one more does not
    l.tri(0, 0, 9, 0, 0, 9, 2).unwrap();
    assert_eq!(l.len(), 40);
    assert_eq!(l.pset(2, 2, 1), Err(Full));
    assert_eq!(l.len(), 40, "a failed command changes nothing");
    // cls makes room again
    assert_eq!(l.cls(3), Ok(4801));
    assert_eq!(l.len(), 1);
    // a list of 3 bytes holds no pset, but a cls
    let mut tiny = [0u8; 3];
    let mut l = new_list(&mut tiny);
    assert_eq!(l.pset(1, 1, 1), Err(Full));
    assert!(l.cls(1).is_ok());
    let mut none: [u8; 0] = [];
    assert_eq!(new_list(&mut none).cls(1), Err(Full));
    // resume keeps the commands that are there
    let mut buf = [0u8; 40];
    let mut l = new_list(&mut buf);
    l.pset(4, 4, 8).unwrap();
    let n = l.len();
    let mut l = List::resume(&mut buf, n, Rot::R0);
    l.pset(5, 4, 9).unwrap();
    assert_eq!(pixels(&render(l.bytes())), vec![(4, 4), (5, 4)]);
    let mut l = List::resume(&mut buf, 1000, Rot::R0);
    assert_eq!(l.len(), 40, "a length beyond the buffer is cut");
    l.clear();
    assert!(l.is_empty());
}

#[test]
fn work_estimates_follow_the_clipped_area() {
    let mut buf = [0u8; 256];
    let mut l = new_list(&mut buf);
    assert_eq!(l.cls(0), Ok(1 + 240 * 320 / 16));
    let full = l.tri(-1000, -1000, 5000, -1000, -1000, 5000, 1).unwrap();
    assert_eq!(full, 1 + 240 * 320 / 16);
    let small = l.tri(0, 0, 15, 0, 0, 15, 1).unwrap();
    assert_eq!(small, 1 + 16 * 16 / 16);
    assert_eq!(l.line(0, 0, 99, 3, 1), Ok(1 + 100 / 4));
    assert_eq!(l.line(-5000, 3, 5000, 3, 1), Ok(1 + 240 / 4));
    assert_eq!(l.tri(1000, 0, 1100, 0, 1000, 10, 1), Ok(1), "outside costs the call only");
}

#[test]
fn damaged_lists_never_panic() {
    let mut r = Rng(3);
    let mut buf = [0u8; STRIPE_BYTES];
    for n in 0..400 {
        let list: Vec<u8> = (0..(n % 61)).map(|_| (r.next() >> 3) as u8).collect();
        for y in [0usize, 16, 304, 5000] {
            draw_stripe(&list, y, &mut buf);
        }
    }
    // a list that stops in the middle of a command
    draw_stripe(&[0x31, 1, 0, 2, 0], 0, &mut buf);
    draw_stripe(&[0x20], 0, &mut buf);
    // an unknown operation ends the list
    draw_stripe(&[0x01, 0xF0, 0x01], 0, &mut buf);
    assert_eq!(buf[0], 0x11, "the cls before the damage was drawn");
}

// the palette

#[test]
fn palette_and_rgb565() {
    assert_eq!(gfx::PALETTE.len(), 16);
    let mut seen = gfx::PALETTE.to_vec();
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), 16, "16 different colours");
    let mut seen = gfx::RGB565.to_vec();
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), 16, "still different in 565");
    assert_eq!(gfx::RGB565[1], 0xF79D);
    // 0xE03C3C -> r 0x1C (5 bits), g 0x0F (6 bits), b 0x07 (5 bits)
    assert_eq!(gfx::RGB565[4], (0x1C << 11) | (0x0F << 5) | 0x07);
    // a stripe expands to 7680 bytes, high byte first
    let mut buf = [0u8; STRIPE_BYTES];
    buf[0] = 0x14;
    buf[1] = 0xF0;
    let mut out = [0u8; gfx::RGB565_BYTES];
    expand_rgb565(&buf, &mut out);
    let w = |i: usize| u16::from_be_bytes([out[2 * i], out[2 * i + 1]]);
    assert_eq!((w(0), w(1), w(2), w(3)), (gfx::RGB565[1], gfx::RGB565[4], gfx::RGB565[15], gfx::RGB565[0]));
    assert_eq!(w(4), gfx::RGB565[0]);
    // a short output is filled as far as it goes
    let mut short = [0u8; 6];
    expand_rgb565(&buf, &mut short);
    assert_eq!(&short[..4], &out[..4]);
    assert_eq!(&short[4..], &[0, 0]);
}

// a square of two triangles

/// how many triangles draw each pixel, each triangle drawn in its own pass
fn coverage(tris: &[[i32; 6]]) -> Vec<u8> {
    let mut count = vec![0u8; W * H];
    for t in tris {
        for (x, y) in tri_pixels(*t) {
            count[y as usize * W + x as usize] += 1;
        }
    }
    count
}

fn corner(cx: f32, cy: f32, r: f32, a: f32, k: i32) -> (i32, i32) {
    let t = a + k as f32 * std::f32::consts::FRAC_PI_2;
    ((cx + r * t.cos()).floor() as i32, (cy + r * t.sin()).floor() as i32)
}

#[test]
fn a_turning_square_of_two_triangles_has_no_gap_and_no_double_pixel() {
    let mut checked = 0;
    for (cx, cy, r) in [(120.0, 100.0, 40.0), (50.5, 20.25, 17.0), (120.0, 16.0, 30.0), (200.3, 300.7, 60.0), (10.0, 10.0, 5.0)] {
        for deg in 0..360 {
            let a = deg as f32 * std::f32::consts::PI / 180.0;
            let c: Vec<(i32, i32)> = (0..4).map(|k| corner(cx, cy, r, a, k)).collect();
            // the two triangles share the diagonal c0 - c2
            let t1 = [c[0].0, c[0].1, c[1].0, c[1].1, c[2].0, c[2].1];
            let t2 = [c[0].0, c[0].1, c[2].0, c[2].1, c[3].0, c[3].1];
            let n = coverage(&[t1, t2]);
            assert!(n.iter().all(|&v| v <= 1), "double pixel: centre {} {} r {} angle {}", cx, cy, r, deg);
            // every pixel on the diagonal that the square covers is drawn exactly once
            let drawn: Vec<(i32, i32)> = (0..H * W).filter(|&i| n[i] == 1).map(|i| ((i % W) as i32, (i / W) as i32)).collect();
            // the square as one convex polygon, sampled with the same exact rule
            let want = ref_quad([c[0], c[1], c[2], c[3]]);
            let Some(want) = want else { continue };
            assert_eq!(drawn, want, "gap or extra pixel: centre {} {} r {} angle {}", cx, cy, r, deg);
            checked += 1;
        }
    }
    assert!(checked > 1500, "{}", checked);
}

/// the pixels of a convex quadrilateral by the sample (e, e * e) rule; none when it is not convex
fn ref_quad(c: [(i32, i32); 4]) -> Option<Vec<(i32, i32)>> {
    const B: i128 = 1 << 20;
    let p = |i: usize| (c[i].0 as i128 * B * B, c[i].1 as i128 * B * B);
    let w = |a: (i128, i128), b: (i128, i128), q: (i128, i128)| (b.0 - a.0) * (q.1 - a.1) - (b.1 - a.1) * (q.0 - a.0);
    let turns: Vec<i128> = (0..4).map(|i| w(p(i), p((i + 1) % 4), p((i + 2) % 4)).signum()).collect();
    if !(turns.iter().all(|&t| t > 0) || turns.iter().all(|&t| t < 0)) {
        return None;
    }
    let s = turns[0];
    let (lx, hx) = (c.iter().map(|q| q.0).min()?.max(0), c.iter().map(|q| q.0).max()?.min(239));
    let (ly, hy) = (c.iter().map(|q| q.1).min()?.max(0), c.iter().map(|q| q.1).max()?.min(319));
    let mut out = vec![];
    for y in ly..=hy {
        for x in lx..=hx {
            let q = (x as i128 * B * B + B, y as i128 * B * B + 1);
            if (0..4).all(|i| w(p(i), p((i + 1) % 4), q) * s > 0) {
                out.push((x, y));
            }
        }
    }
    Some(out)
}
