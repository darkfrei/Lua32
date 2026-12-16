// the tool for the pc: `lua32 compile file.lua` writes file.l32 next to it;
// `lua32 run file.lua [more args]` translates and runs it; `lua32 emu <folder>` runs a cartridge
// of the console in the browser (src/emu). errors look like `file:line: code: hint`.
use lua32::host_std::run_source;
use lua32::{compile, SyntaxError};
use std::path::Path;
use std::process::exit;

fn fail(msg: &str) -> ! {
    eprintln!("{}", msg);
    exit(1)
}

fn read(path: &str) -> Vec<u8> {
    std::fs::read(path).unwrap_or_else(|e| fail(&format!("{}: cannot read: {}", path, e)))
}

fn show(name: &str, e: &SyntaxError) -> String {
    format!("{}:{}: {}: {}", name, e.line, e.code, e.hint)
}

fn file_name(path: &str) -> String {
    Path::new(path).file_name().map_or(path.to_string(), |n| n.to_string_lossy().to_string())
}

fn do_compile(path: &str) {
    let src = read(path);
    let mut work = vec![0u8; 1 << 20];
    let mut out = vec![0u8; 1 << 20];
    let name = file_name(path);
    match compile(&src, name.as_bytes(), &mut work, &mut out) {
        Err(e) => fail(&show(&name, &e)),
        Ok(n) => {
            let target = Path::new(path).with_extension("l32");
            std::fs::write(&target, &out[..n]).unwrap_or_else(|e| fail(&format!("{}: {}", target.display(), e)));
            println!("{}: {} bytes", target.display(), n);
        }
    }
}

fn do_run(path: &str) {
    let src = read(path);
    let dir = Path::new(path).parent().map(|p| p.to_path_buf()).filter(|p| !p.as_os_str().is_empty());
    let dir = dir.or_else(|| Some(Path::new(".").to_path_buf()));
    let r = run_source(&src, &file_name(path), dir, true);
    if let Some(e) = r.error {
        fail(&e);
    }
}

fn do_emu(path: &str) {
    if let Err(e) = lua32::emu::run(Path::new(path)) {
        fail(&e);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match (args.get(1).map(|s| s.as_str()), args.get(2)) {
        (Some("compile"), Some(f)) => do_compile(f),
        (Some("run"), Some(f)) => do_run(f),
        (Some("emu"), Some(f)) => do_emu(f),
        _ => fail("usage: lua32 compile file.lua | lua32 run file.lua [args] | lua32 emu <cartridge folder>"),
    }
}
