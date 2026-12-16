// the emulator: the HTTP handler without a browser, the state text, and a headless run of the
// whole tool over a real socket
use lua32::console::pins::{self, Key};
use lua32::emu::http::{apply_input, handle, parse_request, state_text, Parsed, Request};
use lua32::emu::{self, App};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn req(method: &str, path: &str, host: Option<&str>, body: &str) -> Request {
    Request { method: method.to_string(), path: path.to_string(), host: host.map(|h| h.to_string()), body: body.as_bytes().to_vec() }
}

fn get(app: &mut App, path: &str) -> (u16, String) {
    let r = handle(app, &req("GET", path, Some("127.0.0.1:8032"), ""));
    (r.status, String::from_utf8_lossy(&r.body).to_string())
}

fn post(app: &mut App, body: &str) -> (u16, String) {
    let r = handle(app, &req("POST", "/input", Some("127.0.0.1:8032"), body));
    (r.status, String::from_utf8_lossy(&r.body).to_string())
}

fn line_of<'a>(state: &'a str, tag: &str) -> Option<&'a str> {
    state.lines().find_map(|l| l.strip_prefix(tag).and_then(|r| r.strip_prefix(' ').or(if r.is_empty() { Some("") } else { None })))
}

// the handler functions

#[test]
fn request_parsing() {
    let ok = b"GET /state?x=1 HTTP/1.1\r\nHost: 127.0.0.1:8032\r\nAccept: */*\r\n\r\n";
    match parse_request(ok) {
        Parsed::Done(r) => {
            assert_eq!((r.method.as_str(), r.path.as_str()), ("GET", "/state"));
            assert_eq!(r.host.as_deref(), Some("127.0.0.1:8032"));
            assert!(r.body.is_empty());
        }
        _ => panic!("not parsed"),
    }
    assert!(matches!(parse_request(b"GET / HTTP/1.1\r\nHost: x"), Parsed::Incomplete));
    let post = b"POST /input HTTP/1.1\r\nContent-Length: 10\r\n\r\nkey a 1\n";
    assert!(matches!(parse_request(post), Parsed::Incomplete));
    let post = b"POST /input HTTP/1.1\r\nContent-Length: 8\r\n\r\nkey a 1\nextra";
    match parse_request(post) {
        Parsed::Done(r) => assert_eq!(r.body, b"key a 1\n"),
        _ => panic!("not parsed"),
    }
    assert!(matches!(parse_request(b"\xff\xfe\r\n\r\n"), Parsed::Bad));
    assert!(matches!(parse_request(b"GET\r\n\r\n"), Parsed::Bad));
    assert!(matches!(parse_request(b"POST / HTTP/1.1\r\nContent-Length: nine\r\n\r\n"), Parsed::Bad));
    assert!(matches!(parse_request(b"POST / HTTP/1.1\r\nContent-Length: 99999999\r\n\r\n"), Parsed::Bad));
    assert!(matches!(parse_request(&vec![b'a'; 100_000]), Parsed::Bad));
}

#[test]
fn routes_and_status_codes() {
    let mut app = App::new("demo");
    let (s, page) = get(&mut app, "/");
    assert_eq!(s, 200);
    assert!(page.starts_with("<!DOCTYPE html>") && page.contains("<canvas") && page.contains("/state") && page.contains("/input"));
    let r = handle(&mut app, &req("GET", "/", None, ""));
    assert!(r.to_bytes().starts_with(b"HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: "));
    assert_eq!(get(&mut app, "/index.html").0, 200);
    assert_eq!(get(&mut app, "/state").0, 200);
    assert_eq!(get(&mut app, "/nothing").0, 404);
    assert_eq!(handle(&mut app, &req("POST", "/state", None, "")).status, 405);
    assert_eq!(handle(&mut app, &req("GET", "/input", None, "")).status, 405);
    assert_eq!(handle(&mut app, &req("DELETE", "/", None, "")).status, 405);
    // a request that names another host (a page of another site) is refused
    assert_eq!(handle(&mut app, &req("GET", "/state", Some("evil.example.com"), "")).status, 403);
    assert_eq!(handle(&mut app, &req("POST", "/input", Some("evil.example.com:8032"), "key a 1")).status, 403);
    assert!(!app.con.board.keys[Key::A.index()]);
    assert_eq!(handle(&mut app, &req("GET", "/state", Some("localhost:9000"), "")).status, 200);
}

#[test]
fn state_text_format() {
    let mut app = App::new("demo");
    app.con.board.screen.write(b"hello\n");
    app.con.board.screen.err = true;
    app.con.board.screen.write(b"oops");
    let s = get(&mut app, "/state").1;
    let lines: Vec<&str> = s.lines().collect();
    assert_eq!(lines[0], "status running");
    assert_eq!(line_of(&s, "cart"), Some("demo"));
    assert_eq!(line_of(&s, "tick"), Some("0"));
    assert_eq!(line_of(&s, "card"), Some("in"));
    assert_eq!(line_of(&s, "led"), Some("off"));
    assert_eq!(line_of(&s, "keys"), Some(""));
    assert_eq!(line_of(&s, "stick"), Some("0.00 0.00"));
    assert_eq!(line_of(&s, "enc"), Some("0 0"));
    assert_eq!(line_of(&s, "rate"), Some("50"));
    assert!(s.contains("\nadc PA1 2048\n") && s.contains("\nadc PA2 2048\n"));
    assert!(s.contains("\npin PC13 in 0 0.00 led (on when low)\n"));
    assert_eq!(s.matches("\npin ").count(), 1);
    assert!(s.ends_with("\nt hello\ne oops\n"), "{}", s);
    // every line starts with a known tag
    for l in s.lines() {
        let tag = l.split(' ').next().unwrap_or("");
        assert!(["status", "msg", "cart", "tick", "card", "led", "keys", "stick", "enc", "rate", "frame", "draws", "rot", "pal", "adc", "pin", "t", "e"].contains(&tag), "{}", l);
    }
}

#[test]
fn input_lines_change_the_board() {
    let mut app = App::new("demo");
    let (s, n) = post(&mut app, "key a 1\nkey key0 1\nstick 1 -1\nenc 3\nadc PA1 1000\nbogus line\nkey nothing 1\nkey a 2\nadc PA0 9\npin PC13 1\n");
    assert_eq!(s, 200);
    // key a, key key0, stick, enc, adc PA1, pin PC13 are understood; "adc PA0" is a pin with ADC (busy: accepted, harmless)
    assert_eq!(n.trim(), "7");
    let b = &app.con.board;
    assert!(b.keys[Key::A.index()] && b.keys[Key::Start.index()]);
    assert_eq!(b.enc, 3);
    assert_eq!(b.adc[pins::STICK_X], 1000);
    assert_eq!(b.adc[pins::STICK_Y], 0);
    assert!(b.input[pins::LED]);
    let s = state_text(&app);
    assert_eq!(line_of(&s, "keys"), Some("a start"));
    // a pin that is not free cannot be driven from outside
    assert_eq!(apply_input(&mut app, "pin PA4 1"), 0);
    // the Menu key asks for a restart on its edge, once
    assert!(!app.restart);
    apply_input(&mut app, "key menu 1");
    assert!(app.restart);
    app.restart = false;
    apply_input(&mut app, "key menu 1");
    assert!(!app.restart);
    apply_input(&mut app, "key menu 0\nrestart");
    assert!(app.restart);
}

#[test]
fn pulling_the_card_stops_and_inserting_restarts() {
    let mut app = App::new("demo");
    post(&mut app, "card 0");
    assert!(!app.con.board.card);
    assert!(app.stopped.as_deref().unwrap_or("").starts_with("card removed"));
    let s = state_text(&app);
    assert!(s.starts_with("status stopped\nmsg card removed"), "{}", s);
    assert_eq!(line_of(&s, "card"), Some("out"));
    assert!(s.contains("\ne card removed"), "{}", s);
    assert!(!app.restart);
    post(&mut app, "card 1");
    assert!(app.restart);
}

// the whole tool, headless, over a real socket

struct Dirs(PathBuf);

impl Drop for Dirs {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn card(name: &str, settings: Option<&str>, main: &str) -> (Dirs, PathBuf) {
    let root = std::env::temp_dir().join(format!("lua32_emu_{}_{}", std::process::id(), name));
    let _ = std::fs::remove_dir_all(&root);
    let cart = root.join("cart");
    std::fs::create_dir_all(&cart).unwrap();
    std::fs::write(cart.join("main.lua"), main).unwrap();
    if let Some(s) = settings {
        std::fs::write(root.join("settings.lua"), s).unwrap();
    }
    (Dirs(root), cart)
}

struct Tool {
    port: u16,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Tool {
    fn start(dir: &Path) -> Tool {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let (s2, d) = (stop.clone(), dir.to_path_buf());
        let thread = std::thread::spawn(move || emu::serve(listener, &d, &s2).unwrap());
        Tool { port, stop, thread: Some(thread) }
    }

    fn request(&self, head: &str, body: &str) -> (String, String) {
        let mut s = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let msg = format!("{}\r\nHost: 127.0.0.1:{}\r\nContent-Length: {}\r\n\r\n{}", head, self.port, body.len(), body);
        s.write_all(msg.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        let (h, b) = out.split_once("\r\n\r\n").unwrap();
        (h.to_string(), b.to_string())
    }

    /// the body of a response as bytes (binary pictures)
    fn bytes(&self, head: &str) -> (String, Vec<u8>) {
        let mut s = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        s.write_all(format!("{}\r\nHost: 127.0.0.1:{}\r\n\r\n", head, self.port).as_bytes()).unwrap();
        let mut out = Vec::new();
        s.read_to_end(&mut out).unwrap();
        let at = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        (String::from_utf8_lossy(&out[..at]).to_string(), out[at + 4..].to_vec())
    }

    fn state(&self) -> String {
        self.request("GET /state HTTP/1.1", "").1
    }

    fn input(&self, body: &str) {
        let (h, _) = self.request("POST /input HTTP/1.1", body);
        assert!(h.starts_with("HTTP/1.1 200"), "{}", h);
    }

    /// poll the state until `ok` is true (at most 3 seconds)
    fn wait(&self, what: &str, ok: impl Fn(&str) -> bool) -> String {
        let t = Instant::now();
        loop {
            let s = self.state();
            if ok(&s) {
                return s;
            }
            assert!(t.elapsed() < Duration::from_secs(3), "waiting for {}; state:\n{}", what, s);
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Tool {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn ticks(s: &str) -> u32 {
    line_of(s, "tick").and_then(|t| t.parse().ok()).unwrap_or(0)
}

const MAIN: &str = "local n = 0\nfunction init() mode.PC13 = 'out' gpio.PC13 = 0 print('ready') end\nfunction tick(dt)\n  if btnp.a then n = n + 1 print('a', n) end\n  if enc.delta ~= 0 then print('enc', enc.count) end\n  if stick.x > 0.5 then print('right') end\nend\n";

#[test]
fn headless_run_page_state_input_card_menu() {
    let (_g, dir) = card("run", Some("return { rate = 100 }"), MAIN);
    let tool = Tool::start(&dir);
    // the page
    let (h, page) = tool.request("GET / HTTP/1.1", "");
    assert!(h.starts_with("HTTP/1.1 200 OK") && h.contains("text/html"), "{}", h);
    assert!(page.contains("<canvas id=\"screen\" width=\"240\" height=\"320\">"));
    // the cartridge runs by itself at the rate of settings.lua of the card (the parent folder)
    let s = tool.wait("ticks", |s| ticks(s) >= 5);
    assert_eq!(line_of(&s, "rate"), Some("100"));
    assert_eq!(line_of(&s, "led"), Some("on"));
    assert!(s.contains("\nt ready\n"), "{}", s);
    // a key press reaches the cartridge: btnp counts once
    tool.input("key a 1");
    tool.wait("a pressed", |s| line_of(s, "keys") == Some("a") && s.contains("\nt a 1\n"));
    std::thread::sleep(Duration::from_millis(100));
    assert!(!tool.state().contains("\nt a 2\n"));
    tool.input("key a 0");
    tool.wait("released", |s| line_of(s, "keys") == Some(""));
    std::thread::sleep(Duration::from_millis(50));
    tool.input("key a 1");
    tool.wait("second press", |s| s.contains("\nt a 2\n"));
    // the encoder and the joystick
    tool.input("enc 4");
    tool.wait("encoder", |s| s.contains("\nt enc 4\n") && line_of(s, "enc") == Some("4 0"));
    tool.input("stick 1 0");
    tool.wait("stick", |s| s.contains("\nt right\n") && line_of(s, "stick") == Some("1.00 0.00"));
    // the Menu key starts the cartridge again: the screen is new
    tool.input("key a 0\nstick 0 0\nkey menu 1\nkey menu 0");
    let s = tool.wait("restart", |s| s.contains("\nt ready\n") && !s.contains("\nt a 2\n") && !s.contains("t right"));
    assert_eq!(line_of(&s, "enc"), Some("0 0"));
    // pull the card: the cartridge stops with a message, no more ticks
    tool.input("card 0");
    let s = tool.wait("stopped", |s| s.starts_with("status stopped"));
    assert!(s.contains("msg card removed"), "{}", s);
    let t = ticks(&s);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(ticks(&tool.state()), t);
    // insert it: it runs again from the start
    tool.input("card 1");
    let s = tool.wait("running again", |s| s.starts_with("status running") && ticks(s) >= 3);
    assert_eq!(line_of(&s, "card"), Some("in"));
    assert!(!s.contains("card removed"), "{}", s);
}

#[test]
fn headless_runtime_error_shows_file_and_line() {
    let (_g, dir) = card("err", None, "local n = 0\nfunction tick()\n  n = n + nil\nend\n");
    let tool = Tool::start(&dir);
    let s = tool.wait("error", |s| s.starts_with("status stopped"));
    assert!(s.contains("msg main.lua:3: arith"), "{}", s);
    assert!(s.contains("\ne main.lua:3: arith"), "{}", s);
    // the menu key tries again (and fails again)
    tool.input("key menu 1");
    tool.wait("failed again", |s| s.starts_with("status stopped"));
}

#[test]
fn headless_broken_settings_and_syntax_errors() {
    let (_g, dir) = card("bad", Some("return {\n  rate = ,\n}"), "function tick() end");
    let tool = Tool::start(&dir);
    let s = tool.wait("running", |s| ticks(s) >= 3);
    assert_eq!(line_of(&s, "rate"), Some("50"));
    assert!(s.contains("\ne settings.lua:2: "), "{}", s);
    drop(tool);
    let (_g, dir) = card("syn", None, "print('a'\n");
    let tool = Tool::start(&dir);
    let s = tool.wait("syntax error", |s| s.starts_with("status stopped"));
    assert!(s.contains("msg main.lua:"), "{}", s);
}

#[test]
fn headless_require_inside_the_cartridge_folder_and_card_pull() {
    let (_g, dir) = card("req", None, "local m = require('lib.util')\nprint(m.hello())\nfunction tick() end\n");
    std::fs::create_dir_all(dir.join("lib")).unwrap();
    std::fs::write(dir.join("lib/util.lua"), "local M = {}\nfunction M.hello() return 'from util' end\nreturn M\n").unwrap();
    let tool = Tool::start(&dir);
    let s = tool.wait("require", |s| ticks(s) >= 2);
    assert!(s.contains("\nt from util\n"), "{}", s);
}

#[test]
fn the_demo_cartridge_of_the_repo_runs() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("card/demo");
    let tool = Tool::start(&dir);
    let s = tool.wait("demo running", |s| ticks(s) >= 3);
    assert!(s.contains("\nt Lua32 demo\n"), "{}", s);
    tool.input("key up 1\nenc -2");
    let s = tool.wait("demo reacts", |s| s.contains("\nt up pressed 1\n") && s.contains("\nt encoder -2 (-2)\n"));
    assert!(s.contains("\nt up pressed 1\n"), "{}", s);
}

// graphics in the emulator

fn num(s: &str, tag: &str) -> u32 {
    line_of(s, tag).and_then(|t| t.parse().ok()).unwrap()
}

#[test]
fn state_and_frame_endpoints_without_a_drawing_cartridge() {
    let mut app = App::new("demo");
    let s = get(&mut app, "/state").1;
    assert_eq!(line_of(&s, "frame"), Some("0"));
    assert_eq!(line_of(&s, "draws"), Some("0"));
    assert_eq!(line_of(&s, "rot"), Some("0"));
    let pal = line_of(&s, "pal").unwrap();
    assert_eq!(pal.split(' ').count(), 16);
    assert!(pal.starts_with("0A0C14 F4F1E8 "), "{}", pal);
    let r = handle(&mut app, &req("GET", "/frame", Some("127.0.0.1:8032"), ""));
    assert_eq!((r.status, r.ctype, r.body.len()), (200, "application/octet-stream", 38400));
    assert!(r.body.iter().all(|&b| b == 0));
    assert_eq!(handle(&mut app, &req("POST", "/frame", None, "")).status, 405);
    assert_eq!(handle(&mut app, &req("GET", "/frame", Some("evil.example.com"), "")).status, 403);
}

#[test]
fn the_page_has_the_picture_code() {
    let mut app = App::new("demo");
    let page = get(&mut app, "/").1;
    for needle in ["fetch('/frame')", "'frame'", "'draws'", "'pal'", "putImageData", "image-rendering: pixelated", "id=\"con\""] {
        assert!(page.contains(needle), "{}", needle);
    }
}

#[test]
fn headless_drawing_cartridge_sends_the_frame_only_when_it_changed() {
    let main = "local x = 10\nfunction init() print('draw') end\nfunction tick(dt)\n  if btnp.a then x = x + 1 end\n  gfx.cls(2)\n  gfx.pset(x, 10, 5)\nend\n";
    let (_g, dir) = card("gfx", Some("return { rate = 100 }"), main);
    let tool = Tool::start(&dir);
    let s = tool.wait("drawing", |s| ticks(s) >= 5 && line_of(s, "draws") == Some("1"));
    assert_eq!(num(&s, "frame"), 1, "{}", s);
    assert!(s.contains("\nt draw\n"), "the text console is still there");
    let (h, body) = tool.bytes("GET /frame HTTP/1.1");
    assert!(h.starts_with("HTTP/1.1 200 OK") && h.contains("Content-Length: 38400"), "{}", h);
    assert_eq!(body.len(), 38400);
    assert_eq!(body[10 * 120 + 5], 0x52, "x = 10 is the high nibble of byte 5");
    assert_eq!(body[0], 0x22);
    assert_eq!(body[10 * 120 + 6], 0x22);
    // the cartridge keeps drawing the same picture: the counter stays
    let t = ticks(&s);
    tool.wait("more ticks", |s| ticks(s) >= t + 10);
    assert_eq!(num(&tool.state(), "frame"), 1);
    // a key press changes the picture: the counter goes up and the pixel moves
    tool.input("key a 1");
    tool.wait("changed", |s| num(s, "frame") == 2);
    let (_, body) = tool.bytes("GET /frame HTTP/1.1");
    assert_eq!(body[10 * 120 + 5], 0x25, "x = 11 is the low nibble of byte 5");
    // the Menu key starts again: the picture and its counter restart, then draw again
    tool.input("key a 0\nkey menu 1\nkey menu 0");
    let s = tool.wait("restarted", |s| num(s, "frame") > 2 && line_of(s, "draws") == Some("1") && ticks(s) >= 1);
    let (_, body) = tool.bytes("GET /frame HTTP/1.1");
    assert_eq!(body[10 * 120 + 5], 0x52, "{}", s);
}

#[test]
fn headless_text_only_cartridge_never_draws_and_rotation_is_reported() {
    let (_g, dir) = card("nogfx", Some("return { rotation = 90 }"), "function tick() end");
    let tool = Tool::start(&dir);
    let s = tool.wait("running", |s| ticks(s) >= 3);
    assert_eq!((line_of(&s, "draws"), line_of(&s, "frame"), line_of(&s, "rot")), (Some("0"), Some("0"), Some("90")));
    drop(tool);
    // the example cartridge of the repo draws
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("card/shapes");
    let tool = Tool::start(&dir);
    let s = tool.wait("shapes", |s| ticks(s) >= 5 && line_of(s, "draws") == Some("1"));
    assert!(num(&s, "frame") >= 2, "the triangle turns");
    let (_, body) = tool.bytes("GET /frame HTTP/1.1");
    assert!(body.iter().any(|&b| b != 0));
}
