// the Lua side of the graphics (docs/design.md, 13): the live table `gfx`. the calls of one tick
// are recorded into a display list; `flush` draws it stripe by stripe to the board.

use super::Board;
use crate::ctx::Ctx;
use crate::error::Error;
use crate::gfx::{draw_stripe, Full, List, Rot, STRIPES, STRIPE_BYTES, STRIPE_H};
use crate::num::{self, Num};
use crate::value::Value;

/// bytes of the display list (about 600 triangles or 900 lines)
pub const LIST_BYTES: usize = 8192;

pub const F_CLS: u16 = 2;
pub const F_PSET: u16 = 3;
pub const F_LINE: u16 = 4;
pub const F_TRI: u16 = 5;

pub struct Draw {
    list: [u8; LIST_BYTES],
    len: usize,
    /// a gfx call happened since the last frame
    pending: bool,
}

impl Default for Draw {
    fn default() -> Self {
        Draw::new()
    }
}

fn colour(cx: &Ctx, i: usize) -> Result<u8, Error> {
    let c = cx.arg_int(i)?;
    if (0..16).contains(&c) {
        Ok(c as u8)
    } else {
        Err(Error::Args)
    }
}

/// a coordinate: integers as they are, floats floored
fn coord(cx: &Ctx, i: usize) -> Result<i32, Error> {
    match cx.arg_num(i)? {
        Num::Int(v) => Ok(v),
        Num::Float(f) if f.is_nan() => Err(Error::Args),
        Num::Float(f) => Ok(num::floor(f) as i32),
    }
}

fn coords<const N: usize>(cx: &Ctx) -> Result<[i32; N], Error> {
    let mut v = [0i32; N];
    for (i, slot) in v.iter_mut().enumerate() {
        *slot = coord(cx, i)?;
    }
    Ok(v)
}

impl Draw {
    pub const fn new() -> Draw {
        Draw { list: [0; LIST_BYTES], len: 0, pending: false }
    }

    /// forget the recorded commands (a cartridge starts, or a tick failed)
    pub fn clear(&mut self) {
        self.len = 0;
        self.pending = false;
    }

    /// a field of `gfx`
    pub fn get(rot: Rot, name: &[u8]) -> Result<Value, Error> {
        let (w, h) = rot.size();
        Ok(match name {
            b"width" => Value::Int(w),
            b"height" => Value::Int(h),
            b"cls" => Value::Builtin(0x8000 | F_CLS),
            b"pset" => Value::Builtin(0x8000 | F_PSET),
            b"line" => Value::Builtin(0x8000 | F_LINE),
            b"tri" => Value::Builtin(0x8000 | F_TRI),
            _ => return Err(Error::NoField),
        })
    }

    /// record one call (`id` is one of F_CLS .. F_TRI) and charge steps for its area
    pub fn call(&mut self, id: u16, cx: &mut Ctx, rot: Rot) -> Result<(), Error> {
        let mut list = List::resume(&mut self.list, self.len, rot);
        let r = record(&mut list, id, cx);
        self.len = list.len();
        let cost = r?;
        self.pending = true;
        cx.charge(cost)
    }

    /// draw the frame, when something was drawn, to the board; the list is empty after it
    pub fn flush<B: Board>(&mut self, board: &mut B) {
        if !self.pending {
            return;
        }
        let list = self.list.get(..self.len).unwrap_or(&[]);
        let mut buf = [0u8; STRIPE_BYTES];
        for i in 0..STRIPES {
            let y = i * STRIPE_H;
            draw_stripe(list, y, &mut buf);
            board.stripe(y as u16, &buf);
        }
        board.frame_end();
        self.clear();
    }
}

fn record(list: &mut List, id: u16, cx: &Ctx) -> Result<u32, Error> {
    let r: Result<u32, Full> = match id {
        F_CLS => {
            let c = if cx.arg(0).is_nil() { 0 } else { colour(cx, 0)? };
            list.cls(c)
        }
        F_PSET => {
            let [x, y] = coords(cx)?;
            list.pset(x, y, colour(cx, 2)?)
        }
        F_LINE => {
            let [x0, y0, x1, y1] = coords(cx)?;
            list.line(x0, y0, x1, y1, colour(cx, 4)?)
        }
        F_TRI => {
            let [x0, y0, x1, y1, x2, y2] = coords(cx)?;
            list.tri(x0, y0, x1, y1, x2, y2, colour(cx, 6)?)
        }
        _ => return Err(Error::Call),
    };
    r.map_err(|_| Error::GfxFull)
}
