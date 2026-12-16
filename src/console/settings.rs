// the settings of the console (docs/plan.md, "Settings on the card"): `settings.lua` is an
// ordinary Lua file that returns a table. it is read by the same translator and machine as
// every cartridge. a missing or broken file never kills the console: the defaults stay and a
// message says what was wrong, with the line.

/// a short name (a cartridge folder), at most 31 bytes
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Name {
    buf: [u8; 32],
    len: u8,
}

impl Name {
    pub const NONE: Name = Name { buf: [0; 32], len: 0 };

    pub fn bytes(&self) -> &[u8] {
        &self.buf[..self.len as usize]
    }

    pub fn is_none(&self) -> bool {
        self.len == 0
    }

    /// none when the text is longer than 31 bytes
    pub fn from(s: &[u8]) -> Option<Name> {
        if s.len() > 31 {
            return None;
        }
        let mut n = Name::NONE;
        n.buf[..s.len()].copy_from_slice(s);
        n.len = s.len() as u8;
        Some(n)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Settings {
    /// 0, 90, 180 or 270 (used by the display later)
    pub rotation: u16,
    /// backlight 0..1
    pub brightness: f32,
    pub volume: f32,
    /// a cartridge folder to start without the menu
    pub autostart: Name,
    /// dead zone of the joystick, 0..0.9
    pub stick_dead: f32,
    /// 1 or -1
    pub enc_dir: i32,
    /// the console on USART1 (keeps PA9 and PA10 busy)
    pub serial: bool,
    /// heap of the machine in KB
    pub heap_kb: u16,
    /// instruction budget of one tick (and of the start)
    pub steps: u32,
    /// ticks per second
    pub rate: u16,
}

impl Settings {
    pub const DEFAULT: Settings = Settings {
        rotation: 0,
        brightness: 0.8,
        volume: 0.5,
        autostart: Name::NONE,
        stick_dead: 0.08,
        enc_dir: 1,
        serial: true,
        heap_kb: 48,
        steps: 200_000,
        rate: 50,
    };
}

impl Default for Settings {
    fn default() -> Self {
        Settings::DEFAULT
    }
}

#[cfg(feature = "source")]
pub use load::load;

#[cfg(feature = "source")]
mod load {
    use super::{Name, Settings};
    use crate::compile::compile;
    use crate::console::{fault_msg, Msg};
    use crate::error::Error;
    use crate::value::Value;
    use crate::vm::{Frame, Host, Limits, Mem, Vm};
    use crate::Ctx;

    struct Quiet;
    impl Host for Quiet {
        fn lookup(&self, _: &[u8]) -> Option<u16> {
            None
        }
        fn call(&mut self, _: u16, _: &mut Ctx) -> Result<(), Error> {
            Err(Error::Call)
        }
    }

    /// how a field is applied: an error is the short complaint
    type Apply = fn(&mut Settings, Value, &Vm) -> Result<(), &'static str>;

    /// the known fields; a field that is nil (absent) keeps its default
    const FIELDS: [(&str, Apply); 10] = [
        ("rotation", rotation),
        ("brightness", brightness),
        ("volume", volume),
        ("autostart", autostart),
        ("stick_dead", stick_dead),
        ("enc_dir", enc_dir),
        ("serial", serial),
        ("heap_kb", heap_kb),
        ("steps", steps),
        ("rate", rate),
    ];

    fn num(v: Value) -> Option<f32> {
        match v {
            Value::Int(i) => Some(i as f32),
            Value::Float(f) => Some(f),
            _ => None,
        }
    }

    fn int_in(v: Value, lo: i32, hi: i32) -> Option<i32> {
        match v {
            Value::Int(i) if i >= lo && i <= hi => Some(i),
            _ => None,
        }
    }

    fn unit(v: Value, hi: f32) -> Option<f32> {
        num(v).filter(|&f| (0.0..=hi).contains(&f))
    }

    fn rotation(s: &mut Settings, v: Value, _: &Vm) -> Result<(), &'static str> {
        match v {
            Value::Int(r @ (0 | 90 | 180 | 270)) => s.rotation = r as u16,
            _ => return Err("rotation must be 0, 90, 180 or 270"),
        }
        Ok(())
    }

    fn brightness(s: &mut Settings, v: Value, _: &Vm) -> Result<(), &'static str> {
        s.brightness = unit(v, 1.0).ok_or("brightness must be a number from 0 to 1")?;
        Ok(())
    }

    fn volume(s: &mut Settings, v: Value, _: &Vm) -> Result<(), &'static str> {
        s.volume = unit(v, 1.0).ok_or("volume must be a number from 0 to 1")?;
        Ok(())
    }

    fn autostart(s: &mut Settings, v: Value, vm: &Vm) -> Result<(), &'static str> {
        s.autostart = match vm.bytes(v) {
            Some(b) => Name::from(b).ok_or("autostart is longer than 31 bytes")?,
            None => return Err("autostart must be a string (a folder name) or nil"),
        };
        Ok(())
    }

    fn stick_dead(s: &mut Settings, v: Value, _: &Vm) -> Result<(), &'static str> {
        s.stick_dead = unit(v, 0.9).ok_or("stick_dead must be a number from 0 to 0.9")?;
        Ok(())
    }

    fn enc_dir(s: &mut Settings, v: Value, _: &Vm) -> Result<(), &'static str> {
        s.enc_dir = match v {
            Value::Int(d @ (1 | -1)) => d,
            _ => return Err("enc_dir must be 1 or -1"),
        };
        Ok(())
    }

    fn serial(s: &mut Settings, v: Value, _: &Vm) -> Result<(), &'static str> {
        match v {
            Value::Bool(b) => s.serial = b,
            _ => return Err("serial must be true or false"),
        }
        Ok(())
    }

    fn heap_kb(s: &mut Settings, v: Value, _: &Vm) -> Result<(), &'static str> {
        s.heap_kb = int_in(v, 4, 96).ok_or("heap_kb must be an integer from 4 to 96")? as u16;
        Ok(())
    }

    fn steps(s: &mut Settings, v: Value, _: &Vm) -> Result<(), &'static str> {
        s.steps = int_in(v, 1000, i32::MAX).ok_or("steps must be an integer from 1000")? as u32;
        Ok(())
    }

    fn rate(s: &mut Settings, v: Value, _: &Vm) -> Result<(), &'static str> {
        s.rate = int_in(v, 1, 200).ok_or("rate must be an integer from 1 to 200")? as u16;
        Ok(())
    }

    fn complaint(m: &mut Msg, text: &str) {
        m.str("settings.lua: ").str(text);
    }

    /// read the text of `settings.lua`. `mem` is scratch memory (at least 8 KB; 16 KB is
    /// plenty). returns the settings and a message: empty when all is well. a broken file gives
    /// the defaults and `settings.lua:LINE: code: hint`; a field with a bad value keeps its
    /// default and the message names it.
    pub fn load(src: &[u8], mem: &mut [u8]) -> (Settings, Msg) {
        let mut msg = Msg::new();
        if mem.len() < 8192 {
            complaint(&mut msg, "no memory to read the file");
            return (Settings::DEFAULT, msg);
        }
        let n = mem.len();
        let (work, rest) = mem.split_at_mut(n / 10 * 6);
        let (image, heap) = rest.split_at_mut(n / 10 * 2);
        let name = b"settings.lua";
        let len = match compile(src, name, work, image) {
            Ok(len) => len,
            Err(e) => {
                msg.text(name).str(":").int(e.line as i32).str(": ").str(e.code).str(": ").str(e.hint);
                return (Settings::DEFAULT, msg);
            }
        };
        run(&image[..len], heap, &mut msg)
    }

    fn run(image: &[u8], heap: &mut [u8], msg: &mut Msg) -> (Settings, Msg) {
        let mut stack = [Value::Nil; 48];
        let mut frames = [Frame::EMPTY; 4];
        let mem = Mem { stack: &mut stack, frames: &mut frames, heap };
        let lim = Limits { steps: 20_000, depth: 4, str_max: 200 };
        let mut host = Quiet;
        let mut vm = match Vm::new(image, mem, lim, &host) {
            Ok(vm) => vm,
            Err(f) => {
                *msg = Msg::new();
                msg.str("settings.lua: ").str(f.code.code()).str(": ").str(f.code.hint());
                return (Settings::DEFAULT, *msg);
            }
        };
        if let Err(f) = vm.start(&mut host) {
            return (Settings::DEFAULT, fault_msg(&vm, &f));
        }
        let t = vm.result(0);
        if !matches!(t, Value::Table(_)) {
            complaint(msg, "the file must return a table");
            return (Settings::DEFAULT, *msg);
        }
        apply(&mut vm, t, msg)
    }

    fn apply(vm: &mut Vm, t: Value, msg: &mut Msg) -> (Settings, Msg) {
        let mut s = Settings::DEFAULT;
        for (name, f) in FIELDS {
            let v = match vm.field(t, name.as_bytes()) {
                Ok(v) => v,
                Err(e) => {
                    complaint(msg, e.code());
                    break;
                }
            };
            if v.is_nil() {
                continue;
            }
            if let Err(why) = f(&mut s, v, vm) {
                if msg.is_empty() {
                    complaint(msg, why);
                }
            }
        }
        (s, *msg)
    }
}
