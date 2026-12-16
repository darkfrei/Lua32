// the tiny HTTP side of the emulator: parse a request, route it, build the response. no sockets
// here, so tests call `handle` with a request and read the response.
//
// routes: GET /      the page
//         GET /state the state of the console as lines of text (`state_text`)
//         GET /frame the picture: 240 x 320 pixels, 4 bits per pixel, 38400 bytes (binary,
//                    120 bytes per row, even x in the high nibble)
//         POST /input input lines, one per line (`apply_input`)
//
// state lines (first word, then the rest):
//   status running|stopped      msg <text> (stopped; one line per line of the message)
//   cart <name>                 tick <n>               card in|out
//   led on|off                  keys <names of the keys that are down>
//   stick <x> <y>               what Lua sees, with the dead zone
//   enc <count> <delta>         rate <ticks per second>
//   frame <n>                   counts frames that changed the picture; fetch GET /frame then
//   draws 0|1                   the cartridge has drawn (show the picture, not the text)
//   rot <degrees>               rotation of settings.lua; pal <16 colours as RRGGBB>
//   adc <PIN> <raw>             one line per readable ADC pin
//   pin <PIN> <mode> <level> <duty> <note>    one line per free pin
//   t <text> | e <text>         the rows of the text console, e marks an error
// input lines:
//   key <name> <0|1>   stick <x> <y>   enc <delta>   adc <PIN> <raw>   pin <PIN> <0|1>
//   card <0|1>         restart

use super::page::PAGE;
use super::App;
use crate::console::pc::ModelBoard;
use crate::console::pins::{self, Key, Use, PINS};
use crate::console::PinMode;
use std::fmt::Write;

pub struct Request {
    pub method: String,
    pub path: String,
    pub host: Option<String>,
    pub body: Vec<u8>,
}

pub struct Response {
    pub status: u16,
    pub ctype: &'static str,
    pub body: Vec<u8>,
}

pub enum Parsed {
    /// more bytes are needed
    Incomplete,
    Bad,
    Done(Request),
}

const MAX_REQUEST: usize = 64 * 1024;

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// read one request from the bytes received so far
pub fn parse_request(buf: &[u8]) -> Parsed {
    let Some(end) = find(buf, b"\r\n\r\n") else {
        return if buf.len() > MAX_REQUEST { Parsed::Bad } else { Parsed::Incomplete };
    };
    let Ok(head) = std::str::from_utf8(&buf[..end]) else { return Parsed::Bad };
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let (Some(method), Some(target)) = (first.next(), first.next()) else { return Parsed::Bad };
    let mut host = None;
    let mut len = 0usize;
    for l in lines {
        let Some((k, v)) = l.split_once(':') else { return Parsed::Bad };
        match k.trim().to_ascii_lowercase().as_str() {
            "host" => host = Some(v.trim().to_string()),
            "content-length" => match v.trim().parse() {
                Ok(n) => len = n,
                Err(_) => return Parsed::Bad,
            },
            _ => {}
        }
    }
    if len > MAX_REQUEST {
        return Parsed::Bad;
    }
    let body = &buf[end + 4..];
    if body.len() < len {
        return Parsed::Incomplete;
    }
    let path = target.split('?').next().unwrap_or("/").to_string();
    Parsed::Done(Request { method: method.to_string(), path, host, body: body[..len].to_vec() })
}

impl Response {
    fn text(status: u16, ctype: &'static str, body: &str) -> Response {
        Response { status, ctype, body: body.as_bytes().to_vec() }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let reason = match self.status {
            200 => "OK",
            400 => "Bad Request",
            403 => "Forbidden",
            404 => "Not Found",
            405 => "Method Not Allowed",
            _ => "Error",
        };
        let head = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
            self.status,
            reason,
            self.ctype,
            self.body.len()
        );
        let mut v = head.into_bytes();
        v.extend_from_slice(&self.body);
        v
    }
}

/// only this computer may talk to the tool: the Host header must name 127.0.0.1 or localhost
/// (a page from another site, even through the browser, uses another host name)
fn host_ok(h: &Option<String>) -> bool {
    match h {
        None => true,
        Some(h) => {
            let name = h.split(':').next().unwrap_or("");
            name == "127.0.0.1" || name == "localhost"
        }
    }
}

pub fn handle(app: &mut App, req: &Request) -> Response {
    if !host_ok(&req.host) {
        return Response::text(403, "text/plain", "forbidden");
    }
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/") | ("GET", "/index.html") => Response::text(200, "text/html; charset=utf-8", PAGE),
        ("GET", "/frame") => Response { status: 200, ctype: "application/octet-stream", body: app.con.board.fb.clone() },
        ("GET", "/state") => Response::text(200, "text/plain; charset=utf-8", &state_text(app)),
        ("POST", "/input") => {
            let n = apply_input(app, &String::from_utf8_lossy(&req.body));
            Response::text(200, "text/plain", &format!("{}\n", n))
        }
        (_, "/") | (_, "/state") | (_, "/frame") | (_, "/input") => Response::text(405, "text/plain", "method not allowed"),
        _ => Response::text(404, "text/plain", "not found"),
    }
}

// state

/// the name a key has in the input lines
const KEY_NAMES: [(&str, Key); 12] = [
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
    ("menu", Key::Menu),
];

fn key_name(k: Key) -> &'static str {
    KEY_NAMES.iter().find(|e| e.1 == k).map_or("?", |e| e.0)
}

pub fn state_text(app: &App) -> String {
    let con = &app.con;
    let b = &con.board;
    let mut s = String::new();
    let _ = writeln!(s, "status {}", if app.stopped.is_some() { "stopped" } else { "running" });
    if let Some(m) = &app.stopped {
        for l in m.lines() {
            let _ = writeln!(s, "msg {}", l);
        }
    }
    let _ = writeln!(s, "cart {}", app.name);
    let _ = writeln!(s, "tick {}", app.ticks);
    let _ = writeln!(s, "card {}", if b.card { "in" } else { "out" });
    let _ = writeln!(s, "led {}", if b.led_on() { "on" } else { "off" });
    let down: Vec<&str> = pins::KEYS.iter().filter(|k| b.keys[k.index()]).map(|&k| key_name(k)).collect();
    let _ = writeln!(s, "keys {}", down.join(" "));
    let (x, y) = con.stick();
    let _ = writeln!(s, "stick {:.2} {:.2}", x, y);
    let (count, delta) = con.enc();
    let _ = writeln!(s, "enc {} {}", count, delta);
    let _ = writeln!(s, "rate {}", con.settings.rate);
    let _ = writeln!(s, "frame {}", b.frame);
    let _ = writeln!(s, "draws {}", b.draws as u8);
    let _ = writeln!(s, "rot {}", con.settings.rotation);
    let pal: Vec<String> = crate::gfx::PALETTE.iter().map(|c| format!("{:06X}", c)).collect();
    let _ = writeln!(s, "pal {}", pal.join(" "));
    for (i, p) in PINS.iter().enumerate() {
        if p.adc && (p.usage == Use::Axis || con.is_free(i)) {
            let _ = writeln!(s, "adc {} {}", p.name, b.adc[i]);
        }
    }
    for (i, p) in PINS.iter().enumerate() {
        if con.is_free(i) {
            let mode = con.mode_of(i);
            let level = if mode == PinMode::Out { b.latch[i] } else { b.input[i] };
            let _ = writeln!(s, "pin {} {} {} {:.2} {}", p.name, mode.name(), level as u8, con.duty_of(i), pins::NOTES[i]);
        }
    }
    for i in 0..b.screen.rows() {
        let (text, err) = b.screen.line(i);
        let _ = writeln!(s, "{} {}", if err { 'e' } else { 't' }, String::from_utf8_lossy(text));
    }
    s
}

// input

fn key_of(name: &str) -> Option<Key> {
    KEY_NAMES.iter().find(|e| e.0 == name).map(|e| e.1)
}

fn pin_of(name: &str) -> Option<usize> {
    pins::find(name.as_bytes())
}

/// apply the input lines; returns how many were understood (the others are ignored)
pub fn apply_input(app: &mut App, body: &str) -> usize {
    body.lines().filter(|l| apply_line(app, l)).count()
}

fn apply_line(app: &mut App, line: &str) -> bool {
    let w: Vec<&str> = line.split_whitespace().collect();
    match w.as_slice() {
        ["key", name, v] => match (key_of(name), flag(v)) {
            (Some(k), Some(down)) => {
                key_event(app, k, down);
                true
            }
            _ => false,
        },
        ["stick", x, y] => match (x.parse::<f32>(), y.parse::<f32>()) {
            (Ok(x), Ok(y)) if x.is_finite() && y.is_finite() => {
                app.con.board.set_stick(x, y);
                true
            }
            _ => false,
        },
        ["enc", d] => match d.parse::<i32>() {
            Ok(d) => {
                let b = &mut app.con.board;
                b.enc = b.enc.wrapping_add(d.clamp(-1000, 1000));
                true
            }
            Err(_) => false,
        },
        ["adc", pin, raw] => match (pin_of(pin), raw.parse::<u16>()) {
            (Some(p), Ok(raw)) if PINS[p].adc => {
                app.con.board.adc[p] = raw.min(4095);
                true
            }
            _ => false,
        },
        ["pin", pin, v] => match (pin_of(pin), flag(v)) {
            (Some(p), Some(high)) if app.con.is_free(p) => {
                app.con.board.input[p] = high;
                true
            }
            _ => false,
        },
        ["card", v] => match flag(v) {
            Some(inserted) => {
                card_event(app, inserted);
                true
            }
            None => false,
        },
        ["restart"] => {
            app.restart = true;
            true
        }
        _ => false,
    }
}

fn flag(v: &str) -> Option<bool> {
    match v {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    }
}

/// the Menu key goes back: the cartridge starts again (there is no menu program yet)
fn key_event(app: &mut App, k: Key, down: bool) {
    let was = app.con.board.keys[k.index()];
    app.con.board.set_key(k, down);
    if k == Key::Menu && down && !was {
        app.restart = true;
    }
}

/// pulling the card stops the cartridge with a message; inserting it starts it again
fn card_event(app: &mut App, inserted: bool) {
    let b: &mut ModelBoard = &mut app.con.board;
    if b.card == inserted {
        return;
    }
    b.card = inserted;
    if inserted {
        app.restart = true;
    } else {
        app.stop("card removed: the cartridge stopped. insert the card to start it again");
    }
}
