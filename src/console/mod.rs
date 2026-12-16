// the console host (docs/design.md, 12): the logic of the reference console, independent of the
// hardware. `Console<B>` is a `Host` for the machine; it gives a cartridge the live tables
// `mode gpio adc pwm btn btnp stick enc time` and `print`, and it drives the tick loop. the board
// (pins, keys, encoder, clock, text output) is the small trait `Board`: the BlackPill implements
// it with registers, the pc model (`pc.rs`, feature std) with memory. no_std, no alloc.

pub mod draw;
pub mod msg;
pub mod pins;
pub mod settings;
pub mod text;

#[cfg(feature = "std")]
pub mod pc;

use crate::builtins::text_of;
use crate::error::{Error, Fault};
use crate::num::NUM_BUF;
use crate::value::Value;
use crate::vm::{Host, Vm};
use crate::Ctx;
use draw::{Draw, F_CLS, F_TRI};
pub use msg::Msg;
use crate::gfx::Rot;
use pins::{is_free, Key, Use, KEYS, NKEYS, NPINS, PINS, STICK_X, STICK_Y};
pub use settings::Settings;

/// what a pin does (`mode.PC13 = "out"`)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PinMode {
    In,
    InPullup,
    InPulldown,
    Out,
    Analog,
    Pwm,
}

const MODES: [(&str, PinMode); 6] = [
    ("in", PinMode::In),
    ("in_pullup", PinMode::InPullup),
    ("in_pulldown", PinMode::InPulldown),
    ("out", PinMode::Out),
    ("analog", PinMode::Analog),
    ("pwm", PinMode::Pwm),
];

impl PinMode {
    pub fn name(self) -> &'static str {
        MODES.iter().find(|m| m.1 == self).map_or("in", |m| m.0)
    }

    pub fn parse(s: &[u8]) -> Option<PinMode> {
        MODES.iter().find(|m| m.0.as_bytes() == s).map(|m| m.1)
    }

    fn is_input(self) -> bool {
        matches!(self, PinMode::In | PinMode::InPullup | PinMode::InPulldown)
    }
}

/// the board under the console. pins are indexes into `pins::PINS`.
pub trait Board {
    /// set the mode of a free pin (the console has checked that the pin may do it)
    fn pin_mode(&mut self, pin: usize, mode: PinMode);
    /// the level of a pin: the input level, or the latch of an output pin
    fn pin_read(&mut self, pin: usize) -> bool;
    fn pin_write(&mut self, pin: usize, high: bool);
    /// one conversion, 0..4095
    fn adc(&mut self, pin: usize) -> u16;
    /// duty 0..1 of a pin in pwm mode
    fn pwm_duty(&mut self, pin: usize, duty: f32);
    /// the pwm frequency in Hz
    fn pwm_freq(&mut self, hz: u32);
    /// a key is down now (the board has done the active low and the debounce)
    fn key(&mut self, key: Key) -> bool;
    /// the position of the encoder in steps; it may wrap around
    fn encoder(&mut self) -> i32;
    /// milliseconds since some start; it may wrap around
    fn millis(&mut self) -> u32;
    /// text of `print`
    fn print(&mut self, text: &[u8]);
    /// one finished stripe of the picture: rows y .. y + 15, 240 pixels per row, 4 bits per
    /// pixel (`gfx::STRIPE_BYTES` bytes). the display shows it (DMA on the chip)
    fn stripe(&mut self, y: u16, pixels: &[u8]);
    /// all stripes of a frame have been sent
    fn frame_end(&mut self) {}
    /// `require`: write the image of module `name` into `out` (the card, step 5)
    fn module(&mut self, _name: &[u8], _out: &mut [u8]) -> Result<usize, Error> {
        Err(Error::ModuleMissing)
    }
}

// the live tables of the global table and the host functions
const L_MODE: u16 = 0;
const L_GPIO: u16 = 1;
const L_ADC: u16 = 2;
const L_PWM: u16 = 3;
const L_BTN: u16 = 4;
const L_BTNP: u16 = 5;
const L_STICK: u16 = 6;
const L_ENC: u16 = 7;
const L_TIME: u16 = 8;
const L_GFX: u16 = 9;
const LIVE: [&str; 10] = ["mode", "gpio", "adc", "pwm", "btn", "btnp", "stick", "enc", "time", "gfx"];

const F_PRINT: u16 = 0;
const F_TIME_MS: u16 = 1;

/// the names of the keys in Lua (`key0` is the same key as `start`: KEY0 of the module)
const KEY_NAMES: [(&str, Key); 11] = [
    ("up", Key::Up),
    ("down", Key::Down),
    ("left", Key::Left),
    ("right", Key::Right),
    ("a", Key::A),
    ("b", Key::B),
    ("start", Key::Start),
    ("key0", Key::Start),
    ("select", Key::Select),
    ("stick", Key::Stick),
    ("enc", Key::Enc),
];

const ADC_MAX: i32 = 4095;

pub struct Console<B: Board> {
    pub board: B,
    pub settings: Settings,
    modes: [PinMode; NPINS],
    duty: [f32; NPINS],
    pwm_hz: u32,
    now: [bool; NKEYS],
    prev: [bool; NKEYS],
    centre: [u16; 2],
    stick: [f32; 2],
    enc_prev: i32,
    enc_count: i32,
    enc_delta: i32,
    time0: u32,
    draw: Draw,
}

impl<B: Board> Console<B> {
    pub fn new(board: B, settings: Settings) -> Console<B> {
        Console {
            board,
            settings,
            modes: [PinMode::In; NPINS],
            duty: [0.0; NPINS],
            pwm_hz: 1000,
            now: [false; NKEYS],
            prev: [false; NKEYS],
            centre: [2048; 2],
            stick: [0.0; 2],
            enc_prev: 0,
            enc_count: 0,
            enc_delta: 0,
            time0: 0,
            draw: Draw::new(),
        }
    }

    /// back to the state after `new` with other settings (a cartridge starts again)
    pub fn reset(&mut self, settings: Settings) {
        self.settings = settings;
        self.modes = [PinMode::In; NPINS];
        self.duty = [0.0; NPINS];
        self.pwm_hz = 1000;
        self.now = [false; NKEYS];
        self.prev = [false; NKEYS];
        self.stick = [0.0; 2];
        self.enc_count = 0;
        self.enc_delta = 0;
        self.draw.clear();
    }

    /// the mode of a pin as the cartridge set it (`In` at the start)
    pub fn mode_of(&self, pin: usize) -> PinMode {
        self.modes.get(pin).copied().unwrap_or(PinMode::In)
    }

    pub fn duty_of(&self, pin: usize) -> f32 {
        self.duty.get(pin).copied().unwrap_or(0.0)
    }

    pub fn pwm_hz(&self) -> u32 {
        self.pwm_hz
    }

    /// may a cartridge use this pin now? (depends on the setting `serial`)
    pub fn is_free(&self, pin: usize) -> bool {
        is_free(pin, self.settings.serial)
    }

    /// the key `k` is down in this tick
    pub fn held(&self, k: Key) -> bool {
        self.now[k.index()]
    }

    /// the key went down in this tick
    pub fn pressed(&self, k: Key) -> bool {
        self.now[k.index()] && !self.prev[k.index()]
    }

    /// the Menu key went down in this tick (the firmware handles it, Lua never sees it)
    pub fn menu_pressed(&self) -> bool {
        self.pressed(Key::Menu)
    }

    /// the joystick as the cartridge sees it, -1..1 on each axis
    pub fn stick(&self) -> (f32, f32) {
        (self.stick[0], self.stick[1])
    }

    /// the encoder: count since the start of the cartridge and the change in the last tick
    pub fn enc(&self) -> (i32, i32) {
        (self.enc_count, self.enc_delta)
    }

    // the tick loop

    /// calibrate the centre of the joystick, read the clock, forget key edges
    fn begin(&mut self) {
        self.centre = [self.board.adc(STICK_X), self.board.adc(STICK_Y)];
        self.enc_prev = self.board.encoder();
        self.time0 = self.board.millis();
        self.sample();
        self.prev = self.now;
        self.enc_delta = 0;
    }

    /// read keys, joystick and encoder once for a tick
    pub fn sample(&mut self) {
        self.prev = self.now;
        for k in KEYS {
            self.now[k.index()] = self.board.key(k);
        }
        let dead = self.settings.stick_dead;
        self.stick[0] = axis(self.board.adc(STICK_X), self.centre[0], dead);
        self.stick[1] = axis(self.board.adc(STICK_Y), self.centre[1], dead);
        let raw = self.board.encoder();
        let d = raw.wrapping_sub(self.enc_prev).wrapping_mul(self.settings.enc_dir);
        self.enc_prev = raw;
        self.enc_delta = d;
        self.enc_count = self.enc_count.wrapping_add(d);
    }

    /// start a cartridge: the main chunk runs, then `init()` when it exists
    pub fn init(&mut self, vm: &mut Vm) -> Result<(), Fault> {
        self.begin();
        let r = self.run_init(vm);
        self.finish_frame(r)
    }

    fn run_init(&mut self, vm: &mut Vm) -> Result<(), Fault> {
        vm.set_steps(self.settings.steps);
        vm.start(self)?;
        self.call_global(vm, b"init", &[])
    }

    /// draw what the tick recorded; a failed tick draws nothing
    fn finish_frame(&mut self, r: Result<(), Fault>) -> Result<(), Fault> {
        match r {
            Ok(()) => self.draw.flush(&mut self.board),
            Err(_) => self.draw.clear(),
        }
        r
    }

    fn rot(&self) -> Rot {
        Rot::from_degrees(self.settings.rotation)
    }

    /// one tick: sample the input, call `tick(dt)` when it exists, with the step budget of the
    /// settings. a fault ends the cartridge (the caller decides what to show)
    pub fn tick(&mut self, vm: &mut Vm, dt: f32) -> Result<(), Fault> {
        self.sample();
        let r = self.call_global(vm, b"tick", &[Value::Float(dt)]);
        self.finish_frame(r)
    }

    fn call_global(&mut self, vm: &mut Vm, name: &[u8], args: &[Value]) -> Result<(), Fault> {
        vm.set_steps(self.settings.steps);
        let f = vm.global(self, name).map_err(|code| Fault { code, func: 0, pc: 0 })?;
        if matches!(f, Value::Func(_) | Value::Builtin(_)) {
            vm.call(self, f, args)?;
        }
        Ok(())
    }

    // access checks

    fn pin_ix(cx: &Ctx, key: Value) -> Result<usize, Error> {
        let name = cx.bytes(key).ok_or(Error::NoField)?;
        pins::find(name).ok_or(Error::NoField)
    }

    fn need_free(&self, pin: usize) -> Result<(), Error> {
        if self.is_free(pin) {
            Ok(())
        } else {
            Err(Error::PinBusy)
        }
    }

    fn key_of(cx: &Ctx, key: Value) -> Result<Key, Error> {
        let name = cx.bytes(key).ok_or(Error::NoField)?;
        KEY_NAMES.iter().find(|k| k.0.as_bytes() == name).map(|k| k.1).ok_or(Error::NoField)
    }

    fn get_adc(&mut self, pin: usize) -> Result<Value, Error> {
        let info = PINS[pin];
        if info.usage != Use::Axis {
            self.need_free(pin)?;
            if self.modes[pin] != PinMode::Analog {
                return Err(Error::PinMode);
            }
        }
        if !info.adc {
            return Err(Error::PinMode);
        }
        Ok(Value::Int(self.board.adc(pin) as i32))
    }

    fn get_gpio(&mut self, pin: usize) -> Result<Value, Error> {
        self.need_free(pin)?;
        if self.modes[pin] != PinMode::Out && !self.modes[pin].is_input() {
            return Err(Error::PinMode);
        }
        Ok(Value::Int(self.board.pin_read(pin) as i32))
    }

    fn get_pwm(&mut self, cx: &Ctx, key: Value) -> Result<Value, Error> {
        if cx.bytes(key) == Some(b"freq") {
            return Ok(Value::Int(self.pwm_hz as i32));
        }
        let pin = Self::pin_ix(cx, key)?;
        self.need_free(pin)?;
        if self.modes[pin] != PinMode::Pwm {
            return Err(Error::PinMode);
        }
        Ok(Value::Float(self.duty[pin]))
    }

    fn set_mode(&mut self, pin: usize, mode: PinMode) -> Result<(), Error> {
        self.need_free(pin)?;
        let info = PINS[pin];
        if (mode == PinMode::Analog && !info.adc) || (mode == PinMode::Pwm && !info.pwm) {
            return Err(Error::PinMode);
        }
        self.modes[pin] = mode;
        self.duty[pin] = 0.0;
        self.board.pin_mode(pin, mode);
        Ok(())
    }

    fn set_gpio(&mut self, pin: usize, v: Value) -> Result<(), Error> {
        self.need_free(pin)?;
        if self.modes[pin] != PinMode::Out {
            return Err(Error::PinMode);
        }
        let high = match v {
            Value::Bool(b) => b,
            Value::Int(i) => i != 0,
            Value::Float(f) => f != 0.0,
            _ => return Err(Error::Args),
        };
        self.board.pin_write(pin, high);
        Ok(())
    }

    fn set_pwm(&mut self, cx: &Ctx, key: Value, v: Value) -> Result<(), Error> {
        let x = match v {
            Value::Int(i) => i as f32,
            Value::Float(f) => f,
            _ => return Err(Error::Args),
        };
        if cx.bytes(key) == Some(b"freq") {
            if !(1.0..=1_000_000.0).contains(&x) {
                return Err(Error::Args);
            }
            self.pwm_hz = x as u32;
            self.board.pwm_freq(self.pwm_hz);
            return Ok(());
        }
        let pin = Self::pin_ix(cx, key)?;
        self.need_free(pin)?;
        if self.modes[pin] != PinMode::Pwm {
            return Err(Error::PinMode);
        }
        let d = if x.is_nan() { 0.0 } else { x.clamp(0.0, 1.0) };
        self.duty[pin] = d;
        self.board.pwm_duty(pin, d);
        Ok(())
    }

    fn get_stick_enc(&self, id: u16, name: &[u8]) -> Result<Value, Error> {
        Ok(match (id, name) {
            (L_STICK, b"x") => Value::Float(self.stick[0]),
            (L_STICK, b"y") => Value::Float(self.stick[1]),
            (L_ENC, b"count") => Value::Int(self.enc_count),
            (L_ENC, b"delta") => Value::Int(self.enc_delta),
            _ => return Err(Error::NoField),
        })
    }

    fn print(&mut self, cx: &Ctx) {
        for i in 0..cx.nargs() {
            if i > 0 {
                self.board.print(b"\t");
            }
            let v = cx.arg(i);
            match cx.bytes(v) {
                Some(b) => self.board.print(b),
                None => {
                    let mut buf = [0u8; NUM_BUF];
                    let n = text_of(v, &mut buf);
                    self.board.print(&buf[..n]);
                }
            }
        }
        self.board.print(b"\n");
    }
}

/// -1..1 from a raw ADC value, with the centre and a dead zone: inside the zone it is 0 and
/// outside it grows from 0 to 1 again
fn axis(raw: u16, centre: u16, dead: f32) -> f32 {
    let r = raw as i32 - centre as i32;
    let span = if r >= 0 { ADC_MAX - centre as i32 } else { centre as i32 }.max(1);
    let v = (r as f32 / span as f32).clamp(-1.0, 1.0);
    let a = if v < 0.0 { -v } else { v };
    if a <= dead {
        return 0.0;
    }
    let s = ((a - dead) / (1.0 - dead)).min(1.0);
    if v < 0.0 {
        -s
    } else {
        s
    }
}

impl<B: Board> Host for Console<B> {
    fn lookup(&self, name: &[u8]) -> Option<u16> {
        (name == b"print").then_some(F_PRINT)
    }

    fn global_name(&self, i: usize) -> Option<&[u8]> {
        (i == 0).then_some(&b"print"[..])
    }

    fn global_live(&self, i: usize) -> Option<(&[u8], u16)> {
        LIVE.get(i).map(|n| (n.as_bytes(), i as u16))
    }

    fn call(&mut self, id: u16, cx: &mut Ctx) -> Result<(), Error> {
        match id {
            F_PRINT => {
                self.print(cx);
                Ok(())
            }
            F_TIME_MS => {
                let ms = self.board.millis().wrapping_sub(self.time0);
                cx.ret(Value::Int(ms as i32))
            }
            F_CLS..=F_TRI => {
                let rot = self.rot();
                self.draw.call(id, cx, rot)
            }
            _ => Err(Error::Call),
        }
    }

    fn module(&mut self, name: &[u8], out: &mut [u8]) -> Result<usize, Error> {
        self.board.module(name, out)
    }

    fn live_get(&mut self, id: u16, key: Value, cx: &mut Ctx) -> Result<Value, Error> {
        match id {
            L_MODE => {
                let pin = Self::pin_ix(cx, key)?;
                self.need_free(pin)?;
                cx.str_from(self.modes[pin].name().as_bytes())
            }
            L_GPIO => self.get_gpio(Self::pin_ix(cx, key)?),
            L_ADC => self.get_adc(Self::pin_ix(cx, key)?),
            L_PWM => self.get_pwm(cx, key),
            L_BTN | L_BTNP => {
                let k = Self::key_of(cx, key)?;
                Ok(Value::Bool(if id == L_BTN { self.held(k) } else { self.pressed(k) }))
            }
            L_STICK | L_ENC => self.get_stick_enc(id, cx.bytes(key).ok_or(Error::NoField)?),
            L_TIME if cx.bytes(key) == Some(b"ms") => Ok(Value::Builtin(0x8000 | F_TIME_MS)),
            L_GFX => Draw::get(self.rot(), cx.bytes(key).ok_or(Error::NoField)?),
            _ => Err(Error::NoField),
        }
    }

    fn live_set(&mut self, id: u16, key: Value, val: Value, cx: &mut Ctx) -> Result<(), Error> {
        match id {
            L_MODE => {
                let pin = Self::pin_ix(cx, key)?;
                let mode = cx.bytes(val).and_then(PinMode::parse).ok_or(Error::Args)?;
                self.set_mode(pin, mode)
            }
            L_GPIO => self.set_gpio(Self::pin_ix(cx, key)?, val),
            L_PWM => self.set_pwm(cx, key, val),
            _ => Err(Error::NoField),
        }
    }
}

/// the message of a fault: `file:line: code: hint`, with the global that was called when the
/// code is `call`, and the value of `error()` in parentheses when it is a string
pub fn fault_msg(vm: &Vm, f: &Fault) -> Msg {
    let mut m = Msg::new();
    if let Some((file, line)) = vm.locate(f) {
        m.text(file).str(":").int(line as i32).str(": ");
    }
    m.str(f.code.code()).str(": ").str(f.code.hint());
    if f.code == Error::Call {
        if let Some(n) = vm.callee_global(f) {
            m.str(" (global '").text(n).str("')");
        }
    }
    if let Some(b) = vm.bytes(vm.error_value()) {
        m.str(" (").text(b).str(")");
    }
    m
}

/// decides when ticks are due: `rate` ticks per second from a clock in milliseconds. after a
/// long pause at most `MAX_CATCHUP` ticks run at once (the rest of the time is dropped)
pub struct Ticker {
    rate: u32,
    last: u32,
    /// milliseconds times rate, below 1000
    acc: u32,
}

pub const MAX_CATCHUP: u32 = 5;

impl Ticker {
    pub fn new(rate: u16, now_ms: u32) -> Ticker {
        Ticker { rate: (rate as u32).max(1), last: now_ms, acc: 0 }
    }

    /// seconds per tick, the `dt` of `tick(dt)`
    pub fn dt(&self) -> f32 {
        1.0 / self.rate as f32
    }

    /// how many ticks to run now
    pub fn due(&mut self, now_ms: u32) -> u32 {
        let elapsed = now_ms.wrapping_sub(self.last).min(1000);
        self.last = now_ms;
        self.acc += elapsed * self.rate;
        let n = self.acc / 1000;
        self.acc %= 1000;
        if n > MAX_CATCHUP {
            self.acc = 0;
        }
        n.min(MAX_CATCHUP)
    }
}
