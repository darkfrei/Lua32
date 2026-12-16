// the palette: 16 colours of our own (docs/design.md, 13), as 0xRRGGBB and as RGB565 for the
// panel. index 0 is the colour a frame starts with.

pub const PALETTE: [u32; 16] = [
    0x0A0C14, // 0 ink (black)
    0xF4F1E8, // 1 paper (white)
    0x3B3F4C, // 2 slate (dark grey)
    0xA5A9B4, // 3 fog (light grey)
    0xE03C3C, // 4 red
    0xF08A24, // 5 orange
    0xF6D54A, // 6 yellow
    0x7BD24B, // 7 green
    0x1F7A3E, // 8 forest (dark green)
    0x2C4FC8, // 9 blue
    0x5CC8F0, // 10 sky (light blue)
    0x7E3FB8, // 11 purple
    0xF28CB8, // 12 pink
    0x8A5230, // 13 brown
    0xD9B27C, // 14 sand
    0x7A1F2E, // 15 wine (dark red)
];

const fn to565(rgb: u32) -> u16 {
    (((rgb >> 8) & 0xF800) | ((rgb >> 5) & 0x07E0) | ((rgb >> 3) & 0x001F)) as u16
}

/// the palette as RGB565
pub const RGB565: [u16; 16] = {
    let mut t = [0u16; 16];
    let mut i = 0;
    while i < 16 {
        t[i] = to565(PALETTE[i]);
        i += 1;
    }
    t
};

fn colour(nibble: u8) -> [u8; 2] {
    RGB565.get((nibble & 15) as usize).copied().unwrap_or(0).to_be_bytes()
}

/// expand packed 4 bit pixels to RGB565, high byte first (the order the panel takes); `out` needs
/// 4 bytes per input byte, a shorter `out` is filled as far as it goes
pub fn expand_rgb565(pixels: &[u8], out: &mut [u8]) {
    for (b, o) in pixels.iter().zip(out.chunks_exact_mut(4)) {
        let (h, l) = (colour(b >> 4), colour(*b));
        o.copy_from_slice(&[h[0], h[1], l[0], l[1]]);
    }
}
