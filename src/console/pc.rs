// the pc model of the board (feature std): pins, keys, ADC values, the encoder and the clock
// live in memory, so tests and the emulator drive a cartridge tick by tick without hardware.
// also here: `Bufs` and `Cart`, which load a cartridge from text and run its ticks.

use super::pins::{self, Key, NKEYS, NPINS, PINS, STICK_X, STICK_Y};
use super::text::TextScreen;
use super::{fault_msg, Board, Console, PinMode, Settings};
use crate::compile::compile;
use crate::error::Error;
use crate::gfx::{STRIPES, STRIPE_BYTES, STRIPE_H};
use crate::value::Value;
use crate::vm::{Frame, Limits, Mem, Vm};
use std::path::PathBuf;

pub struct ModelBoard {
    /// the clock, set by the driver (tests add 20 per tick)
    pub now_ms: u32,
    pub keys: [bool; NKEYS],
    /// raw ADC value per pin; the joystick axes start at the centre
    pub adc: [u16; NPINS],
    /// the position of the encoder in steps
    pub enc: i32,
    /// the level that the outside world gives a pin (for input modes)
    pub input: [bool; NPINS],
    /// the output latch per pin
    pub latch: [bool; NPINS],
    pub modes: [PinMode; NPINS],
    pub duty: [f32; NPINS],
    pub pwm_hz: u32,
    /// what `print` wrote since the start, as text
    pub printed: Vec<u8>,
    pub screen: TextScreen,
    /// the card: a folder where `require` looks, and whether it is in the slot
    pub dir: Option<PathBuf>,
    pub card: bool,
    /// the last translation error of a required file, ready to show
    pub module_error: Option<String>,
    /// the picture as the display holds it: 240 x 320, 4 bits per pixel (38400 bytes)
    pub fb: Vec<u8>,
    /// counts frames that changed the picture (the first frame always counts)
    pub frame: u32,
    /// a frame was drawn since the start of the cartridge
    pub draws: bool,
    /// stripes received since the start of the board (tests)
    pub stripes_sent: u32,
    fb_changed: bool,
}

impl Default for ModelBoard {
    fn default() -> Self {
        ModelBoard::new()
    }
}

impl ModelBoard {
    pub fn new() -> ModelBoard {
        let mut adc = [0u16; NPINS];
        adc[STICK_X] = 2048;
        adc[STICK_Y] = 2048;
        ModelBoard {
            now_ms: 0,
            keys: [false; NKEYS],
            adc,
            enc: 0,
            input: [false; NPINS],
            latch: [false; NPINS],
            modes: [PinMode::In; NPINS],
            duty: [0.0; NPINS],
            pwm_hz: 1000,
            printed: Vec::new(),
            screen: TextScreen::new(),
            dir: None,
            card: true,
            module_error: None,
            fb: vec![0; STRIPES * STRIPE_BYTES],
            frame: 0,
            draws: false,
            stripes_sent: 0,
            fb_changed: false,
        }
    }

    /// the pins are as after a reset (a cartridge starts again); inputs from outside stay
    pub fn reset_pins(&mut self) {
        self.latch = [false; NPINS];
        self.modes = [PinMode::In; NPINS];
        self.duty = [0.0; NPINS];
        self.pwm_hz = 1000;
        self.module_error = None;
    }

    /// the display is blank again and the cartridge has not drawn (a cartridge starts again);
    /// the frame counter keeps counting up (the first frame of the new run is a new frame)
    pub fn reset_display(&mut self) {
        self.fb.fill(0);
        self.draws = false;
        self.fb_changed = false;
    }

    pub fn set_key(&mut self, k: Key, down: bool) {
        self.keys[k.index()] = down;
    }

    /// move the joystick: x and y from -1 to 1 (right and down are positive)
    pub fn set_stick(&mut self, x: f32, y: f32) {
        let raw = |v: f32| {
            let v = v.clamp(-1.0, 1.0);
            (2048.0 + v * if v < 0.0 { 2048.0 } else { 2047.0 }) as u16
        };
        self.adc[STICK_X] = raw(x);
        self.adc[STICK_Y] = raw(y);
    }

    /// the pin of a name like "PC13"
    pub fn pin(name: &str) -> usize {
        pins::find(name.as_bytes()).unwrap_or(0)
    }

    /// is the LED lit? on the BlackPill it is on when PC13 is low
    pub fn led_on(&self) -> bool {
        let p = pins::LED;
        self.modes[p] == PinMode::Out && !self.latch[p]
    }
}

impl Board for ModelBoard {
    fn pin_mode(&mut self, pin: usize, mode: PinMode) {
        self.modes[pin] = mode;
        if mode != PinMode::Pwm {
            self.duty[pin] = 0.0;
        }
    }

    fn pin_read(&mut self, pin: usize) -> bool {
        if self.modes[pin] == PinMode::Out {
            self.latch[pin]
        } else {
            self.input[pin]
        }
    }

    fn pin_write(&mut self, pin: usize, high: bool) {
        self.latch[pin] = high;
    }

    fn adc(&mut self, pin: usize) -> u16 {
        self.adc[pin].min(4095)
    }

    fn pwm_duty(&mut self, pin: usize, duty: f32) {
        self.duty[pin] = duty;
    }

    fn pwm_freq(&mut self, hz: u32) {
        self.pwm_hz = hz;
    }

    fn key(&mut self, key: Key) -> bool {
        self.keys[key.index()]
    }

    fn encoder(&mut self) -> i32 {
        self.enc
    }

    fn millis(&mut self) -> u32 {
        self.now_ms
    }

    fn print(&mut self, text: &[u8]) {
        self.printed.extend_from_slice(text);
        self.screen.write(text);
    }

    fn stripe(&mut self, y: u16, pixels: &[u8]) {
        self.stripes_sent += 1;
        let at = y as usize / STRIPE_H * STRIPE_BYTES;
        if let Some(dst) = self.fb.get_mut(at..at + STRIPE_BYTES) {
            if dst != pixels && pixels.len() == STRIPE_BYTES {
                dst.copy_from_slice(pixels);
                self.fb_changed = true;
            }
        }
    }

    fn frame_end(&mut self) {
        if self.fb_changed || !self.draws {
            self.frame = self.frame.wrapping_add(1);
        }
        self.fb_changed = false;
        self.draws = true;
    }

    fn module(&mut self, name: &[u8], out: &mut [u8]) -> Result<usize, Error> {
        let dir = self.dir.clone().ok_or(Error::ModuleMissing)?;
        if !self.card {
            return Err(Error::ModuleMissing);
        }
        let rel = String::from_utf8_lossy(name).replace('.', "/");
        let file = format!("{}.lua", rel);
        let src = std::fs::read(dir.join(&file)).map_err(|_| Error::ModuleMissing)?;
        let mut work = vec![0u8; 64 * 1024];
        match compile(&src, file.as_bytes(), &mut work, out) {
            Ok(n) => Ok(n),
            Err(e) => {
                self.module_error = Some(format!("{}:{}: {}: {}", file, e.line, e.code, e.hint));
                Err(Error::ModuleLoad)
            }
        }
    }
}

/// the memory of one run of a cartridge
pub struct Bufs {
    stack: Vec<Value>,
    frames: Vec<Frame>,
    heap: Vec<u8>,
    arena: Vec<u8>,
    image: Vec<u8>,
}

impl Bufs {
    pub fn new(heap_kb: usize) -> Bufs {
        Bufs {
            stack: vec![Value::Nil; 4096],
            frames: vec![Frame::EMPTY; 200],
            heap: vec![0; heap_kb.max(4) * 1024],
            arena: vec![0; 64 * 1024],
            image: vec![0; 64 * 1024],
        }
    }
}

/// a running cartridge
pub struct Cart<'b> {
    pub vm: Vm<'b, 'b>,
}

fn text(m: super::Msg) -> String {
    String::from_utf8_lossy(m.bytes()).to_string()
}

impl<'b> Cart<'b> {
    /// translate `src` (the file `name`), start the machine, run the main chunk and `init()`.
    /// the error is a message ready to show: `file:line: code: hint`
    pub fn start(bufs: &'b mut Bufs, con: &mut Console<ModelBoard>, src: &[u8], name: &str) -> Result<Cart<'b>, String> {
        let mut work = vec![0u8; 64 * 1024];
        let Bufs { stack, frames, heap, arena, image } = bufs;
        let n = match compile(src, name.as_bytes(), &mut work, image) {
            Ok(n) => n,
            Err(e) => return Err(format!("{}:{}: {}: {}", name, e.line, e.code, e.hint)),
        };
        let image: &'b [u8] = &image[..n];
        let mem = Mem { stack, frames, heap };
        let lim = Limits { steps: con.settings.steps, depth: 190, str_max: 4000 };
        con.board.module_error = None;
        let mut vm = match Vm::with_modules(image, mem, lim, &*con, arena, 128) {
            Ok(vm) => vm,
            Err(f) => return Err(format!("{}: {}", f.code.code(), f.code.hint())),
        };
        match con.init(&mut vm) {
            Ok(()) => Ok(Cart { vm }),
            Err(f) => Err(Cart::describe(&vm, con, &f)),
        }
    }

    fn describe(vm: &Vm, con: &Console<ModelBoard>, f: &crate::Fault) -> String {
        let mut s = text(fault_msg(vm, f));
        if let Some(m) = &con.board.module_error {
            s.push_str("\n  ");
            s.push_str(m);
        }
        s
    }

    /// one tick with `dt` seconds; the error is a message ready to show
    pub fn tick(&mut self, con: &mut Console<ModelBoard>, dt: f32) -> Result<(), String> {
        con.tick(&mut self.vm, dt).map_err(|f| Cart::describe(&self.vm, con, &f))
    }
}

impl Console<ModelBoard> {
    /// a console on a fresh model board with the default settings
    pub fn model() -> Console<ModelBoard> {
        Console::new(ModelBoard::new(), Settings::DEFAULT)
    }
}

/// the names of the pins that the page shows in its panel of free pins
pub fn free_pin_names(con: &Console<ModelBoard>) -> Vec<&'static str> {
    (0..PINS.len()).filter(|&i| con.is_free(i)).map(|i| PINS[i].name).collect()
}
