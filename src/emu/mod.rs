// the emulator (feature std, no dependencies): `lua32 emu <cartridge folder>` serves a page on
// 127.0.0.1 and runs the cartridge in the same loop. the folder holds main.lua (and the files
// it requires); its parent is the card and may hold settings.lua. one thread: the loop accepts
// the few pending connections, then runs the ticks that are due, then sleeps a little.

pub mod http;
pub mod page;

use crate::console::pc::{Bufs, Cart, ModelBoard};
use crate::console::{settings, Console, Settings, Ticker};
use http::{handle, parse_request, Parsed};
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub struct App {
    pub con: Console<ModelBoard>,
    /// why the cartridge does not run (an error, the card pulled)
    pub stopped: Option<String>,
    pub ticks: u32,
    pub restart: bool,
    /// the name of the cartridge folder
    pub name: String,
}

impl App {
    pub fn new(name: &str) -> App {
        App { con: Console::model(), stopped: None, ticks: 0, restart: false, name: name.to_string() }
    }

    /// stop the cartridge and show the message on the display, marked as an error
    pub fn stop(&mut self, msg: &str) {
        let s = &mut self.con.board.screen;
        s.write(b"\n");
        s.err = true;
        s.write(msg.as_bytes());
        s.err = false;
        s.write(b"\n");
        self.stopped = Some(msg.to_string());
    }
}

/// a listener on 127.0.0.1: port 8032 when it is free, else any free port
pub fn bind() -> std::io::Result<TcpListener> {
    TcpListener::bind(("127.0.0.1", 8032)).or_else(|_| TcpListener::bind(("127.0.0.1", 0)))
}

/// open the page in the default browser; failures are ignored (the URL is printed anyway)
pub fn open_browser(url: &str) {
    use std::process::{Command, Stdio};
    let mut c = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/c", "start", "", url]);
        c
    } else if cfg!(target_os = "macos") {
        let mut c = Command::new("open");
        c.arg(url);
        c
    } else {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    let _ = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

/// the tool: bind, print the URL, open the browser, serve until the process is stopped
pub fn run(dir: &Path) -> Result<(), String> {
    if !dir.join("main.lua").is_file() {
        return Err(format!("{}: no main.lua in this folder", dir.display()));
    }
    let listener = bind().map_err(|e| format!("cannot listen on 127.0.0.1: {}", e))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let url = format!("http://127.0.0.1:{}/", port);
    println!("Lua32 console: {}", url);
    println!("cartridge: {} (stop with Ctrl+C)", dir.display());
    open_browser(&url);
    serve(listener, dir, &AtomicBool::new(false))
}

enum Outcome {
    Restart,
    Quit,
}

/// serve until `stop` is set. the cartridge starts again after the Menu key or a card change
pub fn serve(listener: TcpListener, dir: &Path, stop: &AtomicBool) -> Result<(), String> {
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let name = dir.file_name().map_or("?".to_string(), |n| n.to_string_lossy().to_string());
    let mut app = App::new(&name);
    let t0 = Instant::now();
    loop {
        if let Outcome::Quit = session(&mut app, &listener, dir, stop, t0) {
            return Ok(());
        }
    }
}

/// the card is the parent folder of the cartridge
fn card_dir(dir: &Path) -> PathBuf {
    match dir.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

/// settings.lua from the card, with a message when it is broken
fn read_settings(card: &Path) -> (Settings, String) {
    let Ok(src) = std::fs::read(card.join("settings.lua")) else { return (Settings::DEFAULT, String::new()) };
    let mut mem = vec![0u8; 32 * 1024];
    let (s, m) = settings::load(&src, &mut mem);
    (s, String::from_utf8_lossy(m.bytes()).to_string())
}

fn now_ms(t0: Instant) -> u32 {
    t0.elapsed().as_millis() as u32
}

/// one run of the cartridge, from the start until the Menu key, a card change or `stop`
fn session(app: &mut App, listener: &TcpListener, dir: &Path, stop: &AtomicBool, t0: Instant) -> Outcome {
    let card = card_dir(dir);
    let inserted = app.con.board.card;
    let (settings, problem) = if inserted { read_settings(&card) } else { (Settings::DEFAULT, String::new()) };
    app.con.reset(settings);
    app.con.board.reset_pins();
    app.con.board.screen.clear();
    app.con.board.reset_display();
    app.con.board.printed.clear();
    app.con.board.dir = Some(dir.to_path_buf());
    app.stopped = None;
    app.ticks = 0;
    if !problem.is_empty() {
        let s = &mut app.con.board.screen;
        s.err = true;
        s.write(problem.as_bytes());
        s.err = false;
        s.write(b"\n");
    }
    let mut bufs = Bufs::new(settings.heap_kb as usize);
    let mut cart = start_cart(app, &mut bufs, dir, inserted);
    let mut ticker = Ticker::new(settings.rate, now_ms(t0));
    loop {
        if stop.load(Ordering::Relaxed) {
            return Outcome::Quit;
        }
        serve_pending(listener, app);
        if app.restart {
            app.restart = false;
            return Outcome::Restart;
        }
        let now = now_ms(t0);
        app.con.board.now_ms = now;
        let due = ticker.due(now);
        if let Some(c) = cart.as_mut().filter(|_| app.stopped.is_none()) {
            for _ in 0..due {
                match c.tick(&mut app.con, ticker.dt()) {
                    Ok(()) => app.ticks = app.ticks.wrapping_add(1),
                    Err(e) => {
                        app.stop(&e);
                        break;
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn start_cart<'b>(app: &mut App, bufs: &'b mut Bufs, dir: &Path, inserted: bool) -> Option<Cart<'b>> {
    if !inserted {
        app.stop("card removed: insert the card to start the cartridge");
        return None;
    }
    let src = match std::fs::read(dir.join("main.lua")) {
        Ok(s) => s,
        Err(e) => {
            app.stop(&format!("main.lua: cannot read: {}", e));
            return None;
        }
    };
    match Cart::start(bufs, &mut app.con, &src, "main.lua") {
        Ok(c) => Some(c),
        Err(e) => {
            app.stop(&e);
            None
        }
    }
}

/// answer the connections that wait now (at most 16 in one round)
fn serve_pending(listener: &TcpListener, app: &mut App) {
    for _ in 0..16 {
        match listener.accept() {
            Ok((stream, _)) => answer(stream, app),
            Err(e) if e.kind() == ErrorKind::WouldBlock => return,
            Err(_) => return,
        }
    }
}

fn answer(mut stream: TcpStream, app: &mut App) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match parse_request(&buf) {
            Parsed::Done(req) => {
                let _ = stream.write_all(&handle(app, &req).to_bytes());
                return;
            }
            Parsed::Bad => {
                let r = http::Response { status: 400, ctype: "text/plain", body: b"bad request".to_vec() };
                let _ = stream.write_all(&r.to_bytes());
                return;
            }
            Parsed::Incomplete => match stream.read(&mut chunk) {
                Ok(0) | Err(_) => return,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
            },
        }
    }
}
