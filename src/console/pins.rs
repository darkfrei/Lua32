// the pins of the reference console, in one place (docs/plan.md, "Pins of the BlackPill").
// the board (hardware or the pc model) and the console logic both read this table; a cartridge
// can only touch the pins whose use is `Free`.

/// the keys of the console; `Menu` is never seen by Lua
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    Start,
    Select,
    /// the press of the joystick
    Stick,
    /// the press of the encoder
    Enc,
    Menu,
}

pub const NKEYS: usize = 11;

pub const KEYS: [Key; NKEYS] = [
    Key::Up,
    Key::Down,
    Key::Left,
    Key::Right,
    Key::A,
    Key::B,
    Key::Start,
    Key::Select,
    Key::Stick,
    Key::Enc,
    Key::Menu,
];

impl Key {
    pub fn index(self) -> usize {
        self as usize
    }
}

/// what the firmware uses a pin for
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Use {
    /// free for cartridges
    Free,
    /// the serial console (USART1): free when the setting `serial` is false
    Serial,
    Display,
    Card,
    Encoder,
    Key(Key),
    /// an axis of the joystick: `adc` may read it, nothing else
    Axis,
    /// usb, swd, crystals
    Fixed,
}

#[derive(Clone, Copy, Debug)]
pub struct PinInfo {
    pub name: &'static str,
    pub usage: Use,
    /// a channel of ADC1 (PA0..PA7, PB0, PB1)
    pub adc: bool,
    /// a timer channel (pwm)
    pub pwm: bool,
}

const fn p(name: &'static str, usage: Use, adc: bool, pwm: bool) -> PinInfo {
    PinInfo { name, usage, adc, pwm }
}

pub const NPINS: usize = 36;

/// the draft pin map of docs/plan.md
pub const PINS: [PinInfo; NPINS] = [
    p("PA0", Use::Key(Key::Menu), true, true),
    p("PA1", Use::Axis, true, true),
    p("PA2", Use::Axis, true, true),
    p("PA3", Use::Key(Key::Stick), true, true),
    p("PA4", Use::Display, true, false),
    p("PA5", Use::Display, true, true),
    p("PA6", Use::Display, true, true),
    p("PA7", Use::Display, true, true),
    p("PA8", Use::Key(Key::Up), false, true),
    p("PA9", Use::Serial, false, true),
    p("PA10", Use::Serial, false, true),
    p("PA11", Use::Fixed, false, false),
    p("PA12", Use::Fixed, false, false),
    p("PA13", Use::Fixed, false, false),
    p("PA14", Use::Fixed, false, false),
    p("PA15", Use::Key(Key::Down), false, true),
    p("PB0", Use::Display, true, true),
    p("PB1", Use::Display, true, true),
    p("PB2", Use::Key(Key::Select), false, false),
    p("PB3", Use::Key(Key::Left), false, true),
    p("PB4", Use::Key(Key::Right), false, true),
    p("PB5", Use::Key(Key::A), false, true),
    p("PB6", Use::Encoder, false, true),
    p("PB7", Use::Encoder, false, true),
    p("PB8", Use::Key(Key::Enc), false, true),
    p("PB9", Use::Key(Key::Start), false, true),
    p("PB10", Use::Key(Key::B), false, true),
    p("PB12", Use::Card, false, false),
    p("PB13", Use::Card, false, false),
    p("PB14", Use::Card, false, false),
    p("PB15", Use::Card, false, false),
    p("PC13", Use::Free, false, false),
    p("PC14", Use::Fixed, false, false),
    p("PC15", Use::Fixed, false, false),
    p("PH0", Use::Fixed, false, false),
    p("PH1", Use::Fixed, false, false),
];

/// index in `PINS` of the pin with this name
pub fn find(name: &[u8]) -> Option<usize> {
    PINS.iter().position(|p| p.name.as_bytes() == name)
}

/// the LED of the BlackPill
pub const LED: usize = 31;
/// the pins of the joystick axes (ADC)
pub const STICK_X: usize = 1;
pub const STICK_Y: usize = 2;

/// the index of the pin of a key
pub fn key_pin(k: Key) -> usize {
    PINS.iter().position(|p| p.usage == Use::Key(k)).unwrap_or(0)
}

/// may a cartridge use pin `ix` as a normal pin? (`serial` is the setting of the same name)
pub fn is_free(ix: usize, serial: bool) -> bool {
    match PINS.get(ix).map(|p| p.usage) {
        Some(Use::Free) => true,
        Some(Use::Serial) => !serial,
        _ => false,
    }
}

/// a note per pin for the panel of the emulator (not in the chip build)
#[cfg(feature = "std")]
pub const NOTES: [&str; NPINS] = [
    "menu key",
    "joystick x",
    "joystick y",
    "joystick press",
    "display cs",
    "display sck",
    "display dc",
    "display mosi",
    "up",
    "serial tx",
    "serial rx",
    "usb",
    "usb",
    "swd",
    "swd",
    "down",
    "display reset",
    "display backlight",
    "select",
    "left",
    "right",
    "a",
    "encoder a",
    "encoder b",
    "encoder press",
    "start (KEY0 of the module)",
    "b",
    "card cs",
    "card sck",
    "card miso",
    "card mosi",
    "led (on when low)",
    "crystal",
    "crystal",
    "crystal",
    "crystal",
];
