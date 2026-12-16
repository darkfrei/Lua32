// a host for the pc (feature std): `print` like Lua's, and `require` that reads `name.lua` from a
// folder and translates it. used by the tool src/bin/lua32.rs and by the tests.

use crate::builtins::text_of;
use crate::compile::compile;
use crate::error::Error;
use crate::num::NUM_BUF;
use crate::value::Value;
use crate::vm::{Frame, Host, Limits, Mem, Vm};
use crate::Ctx;
use std::io::Write;
use std::path::PathBuf;

pub struct StdHost {
    /// what print wrote (when `echo` is off)
    pub out: Vec<u8>,
    pub echo: bool,
    /// the folder `require` looks in
    pub dir: Option<PathBuf>,
    /// the last translation error of a required file, ready to print
    pub module_error: Option<String>,
}

impl StdHost {
    pub fn new(dir: Option<PathBuf>, echo: bool) -> StdHost {
        StdHost { out: Vec::new(), echo, dir, module_error: None }
    }
}

/// text of a value like Lua's tostring
fn show(cx: &Ctx, v: Value, line: &mut Vec<u8>) {
    if let Some(b) = cx.bytes(v) {
        line.extend_from_slice(b);
        return;
    }
    let mut buf = [0u8; NUM_BUF];
    let n = text_of(v, &mut buf);
    line.extend_from_slice(&buf[..n]);
}

impl Host for StdHost {
    fn lookup(&self, name: &[u8]) -> Option<u16> {
        (name == b"print").then_some(0)
    }

    fn global_name(&self, i: usize) -> Option<&[u8]> {
        (i == 0).then_some(&b"print"[..])
    }

    fn call(&mut self, _id: u16, cx: &mut Ctx) -> Result<(), Error> {
        let mut line = Vec::new();
        for i in 0..cx.nargs() {
            if i > 0 {
                line.push(b'\t');
            }
            show(cx, cx.arg(i), &mut line);
        }
        line.push(b'\n');
        if self.echo {
            let _ = std::io::stdout().write_all(&line);
        } else {
            self.out.extend_from_slice(&line);
        }
        Ok(())
    }

    fn module(&mut self, name: &[u8], out: &mut [u8]) -> Result<usize, Error> {
        let dir = self.dir.clone().ok_or(Error::ModuleMissing)?;
        let rel = String::from_utf8_lossy(name).replace('.', "/");
        let path = dir.join(format!("{}.lua", rel));
        let src = std::fs::read(&path).map_err(|_| Error::ModuleMissing)?;
        let mut work = vec![0u8; 64 * 1024];
        let fname = format!("{}.lua", rel);
        match compile(&src, fname.as_bytes(), &mut work, out) {
            Ok(n) => {
                if let Some(i) = missing_import(&out[..n], self) {
                    self.module_error = Some(unknown_text(&out[..n], i, &fname));
                    return Err(Error::ModuleLoad);
                }
                Ok(n)
            }
            Err(e) => {
                self.module_error = Some(format!("{}:{}: {}: {}", fname, e.line, e.code, e.hint));
                Err(Error::ModuleLoad)
            }
        }
    }
}

/// the result of running a program
pub struct Run {
    /// what print wrote (empty when echoed)
    pub output: Vec<u8>,
    /// the error as `file:line: code: hint`, when the program failed
    pub error: Option<String>,
}

/// `file:line: unknown_native: name (hint)` for import `idx` of an image
fn unknown_text(image: &[u8], idx: u16, file: &str) -> String {
    let im = crate::Image::view(image);
    let name = String::from_utf8_lossy(im.import_name(idx).unwrap_or(b"?")).to_string();
    let line = im.import_use(idx).and_then(|(f, pc)| crate::line_of(image, f, pc)).unwrap_or(0);
    let e = Error::UnknownNative;
    format!("{}:{}: {}: {} ({})", file, line, e.code(), name, e.hint())
}

/// the first import of the image that nobody provides (an index), when there is one
fn missing_import(image: &[u8], host: &StdHost) -> Option<u16> {
    let im = crate::Image::view(image);
    (0..im.nimports).find(|&i| {
        let n = im.import_name(i).unwrap_or(&[]);
        crate::builtins::lookup(n).is_none() && host.lookup(n).is_none()
    })
}

fn fault_text(vm: &Vm, f: &crate::Fault, host: &StdHost) -> String {
    let (file, line) = match vm.locate(f) {
        Some((n, l)) => (String::from_utf8_lossy(n).to_string(), l as u32),
        None => (String::new(), 0),
    };
    let mut s = format!("{}:{}: {}: {}", file, line, f.code.code(), f.code.hint());
    if f.code == Error::Call {
        if let Some(n) = vm.callee_global(f) {
            s.push_str(" (global '");
            s.push_str(&String::from_utf8_lossy(n));
            s.push_str("')");
        }
    }
    if let Some(b) = vm.bytes(vm.error_value()) {
        s.push_str(" (");
        s.push_str(&String::from_utf8_lossy(b));
        s.push(')');
    }
    if let Some(m) = &host.module_error {
        s.push_str("\n  ");
        s.push_str(m);
    }
    s
}

/// run an image (the main chunk) with a StdHost; `args` is not used by the machine yet
pub fn run_image(image: &[u8], name: &str, host: &mut StdHost) -> Run {
    let mut stack = vec![Value::Nil; 4096];
    let mut frames = vec![Frame::EMPTY; 200];
    let mut heap = vec![0u8; 256 * 1024];
    let mut arena = vec![0u8; 256 * 1024];
    let mem = Mem { stack: &mut stack, frames: &mut frames, heap: &mut heap };
    let lim = Limits { steps: 400_000_000, depth: 190, str_max: 60000 };
    let mut res = Run { output: Vec::new(), error: None };
    match Vm::with_modules(image, mem, lim, host, &mut arena, 512) {
        Err(f) if f.code == Error::UnknownNative => res.error = Some(unknown_text(image, f.pc, name)),
        Err(f) => res.error = Some(format!("{}: {}", f.code.code(), f.code.hint())),
        Ok(mut vm) => {
            if let Err(f) = vm.start(host) {
                res.error = Some(fault_text(&vm, &f, host));
            }
        }
    }
    res.output = std::mem::take(&mut host.out);
    res
}

/// translate and run Lua text; `dir` is where `require` looks
pub fn run_source(src: &[u8], name: &str, dir: Option<PathBuf>, echo: bool) -> Run {
    let mut work = vec![0u8; 64 * 1024];
    let mut img = vec![0u8; 256 * 1024];
    match compile(src, name.as_bytes(), &mut work, &mut img) {
        Err(e) => Run { output: Vec::new(), error: Some(format!("{}:{}: {}: {}", name, e.line, e.code, e.hint)) },
        Ok(n) => run_image(&img[..n], name, &mut StdHost::new(dir, echo)),
    }
}
