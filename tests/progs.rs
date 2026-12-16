// every program of tests/progs runs in Lua32 and its output is compared with the output of real
// Lua 5.4 in 32 bit mode (the .expected files, made by tools/ref/gen_progs.sh). also: the text is
// translated from readers that give 1, 7 and 512 bytes at a time, and the images must be equal.
use lua32::host_std::{run_source, StdHost};
use lua32::{compile, compile_from, Source};
use std::path::{Path, PathBuf};

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/progs")
}

/// single files and folders with a main.lua: (name, path of the main file, folder)
fn programs() -> Vec<(String, PathBuf, PathBuf)> {
    let mut v = Vec::new();
    for e in std::fs::read_dir(dir()).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_stem().unwrap().to_string_lossy().to_string();
        if p.is_dir() {
            v.push((name, p.join("main.lua"), p.clone()));
        } else if p.extension().is_some_and(|x| x == "lua") {
            v.push((name, p.clone(), p.parent().unwrap().to_path_buf()));
        }
    }
    v.sort();
    v
}

#[test]
fn programs_give_the_output_of_real_lua() {
    let progs = programs();
    assert!(progs.len() >= 44, "{} programs", progs.len());
    let mut bad = Vec::new();
    for (name, main, folder) in &progs {
        let src = std::fs::read(main).unwrap();
        let want = std::fs::read(dir().join(format!("{}.expected", name))).unwrap();
        let r = run_source(&src, "main.lua", Some(folder.clone()), false);
        if let Some(e) = &r.error {
            bad.push(format!("{}: error {}", name, e));
        } else if r.output != want {
            let (g, w) = (String::from_utf8_lossy(&r.output), String::from_utf8_lossy(&want));
            let first = g.lines().zip(w.lines()).position(|(a, b)| a != b);
            bad.push(format!("{}: differs at line {:?}\n got  {:?}\n want {:?}", name, first, g.lines().nth(first.unwrap_or(0)), w.lines().nth(first.unwrap_or(0))));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

struct Chunks<'a> {
    data: &'a [u8],
    n: usize,
}

impl Source for Chunks<'_> {
    fn read(&mut self, buf: &mut [u8]) -> usize {
        let k = self.n.min(self.data.len()).min(buf.len());
        buf[..k].copy_from_slice(&self.data[..k]);
        self.data = &self.data[k..];
        k
    }
}

#[test]
fn reading_in_pieces_gives_the_same_image() {
    for (name, main, _) in programs() {
        let src = std::fs::read(&main).unwrap();
        let mut work = vec![0u8; 64 * 1024];
        let mut whole = vec![0u8; 128 * 1024];
        let n = compile(&src, b"x.lua", &mut work, &mut whole).unwrap();
        for step in [1usize, 7, 512] {
            let mut piece = vec![0u8; 128 * 1024];
            let mut work = vec![0u8; 64 * 1024];
            let m = compile_from(&mut Chunks { data: &src, n: step }, b"x.lua", &mut work, &mut piece).unwrap();
            assert_eq!(&whole[..n], &piece[..m], "{} read {} at a time", name, step);
        }
    }
}

#[test]
fn std_host_is_the_default_print() {
    let r = run_source(b"print(1, 'a', 2.5, nil, true)", "t.lua", None, false);
    assert_eq!(String::from_utf8_lossy(&r.output), "1\ta\t2.5\tnil\ttrue\n");
    let _ = StdHost::new(None, false);
}

/// the smallest work area in which a program translates (found by bisection)
fn min_work(src: &[u8]) -> usize {
    let try_it = |w: usize| {
        let mut work = vec![0u8; w];
        let mut out = vec![0u8; 128 * 1024];
        compile(src, b"x.lua", &mut work, &mut out).is_ok()
    };
    let (mut lo, mut hi) = (0usize, 1 << 20);
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if try_it(mid) {
            hi = mid
        } else {
            lo = mid
        }
    }
    hi
}

#[test]
fn work_area_needed_by_the_programs() {
    let mut worst = (0, String::new());
    for (name, main, _) in programs() {
        let src = std::fs::read(&main).unwrap();
        let w = min_work(&src);
        println!("work area {:6} bytes for {} ({} bytes of text)", w, name, src.len());
        if w > worst.0 {
            worst = (w, name);
        }
    }
    println!("largest: {} bytes ({})", worst.0, worst.1);
    assert!(worst.0 <= 16 * 1024, "{:?}", worst);
}

#[test]
fn work_area_needed_by_a_big_cartridge() {
    // single-file programs in one file, each inside do ... end, about 20000 bytes of text
    let mut all = String::new();
    for (name, main, folder) in programs() {
        if main.parent() == Some(folder.as_path()) && main.file_name().unwrap() == "main.lua" {
            continue;
        }
        let _ = name;
        if all.len() > 20000 {
            break;
        }
        all.push_str("do\n");
        all.push_str(&String::from_utf8(std::fs::read(&main).unwrap()).unwrap());
        all.push_str("\nend\n");
    }
    let lines = all.lines().count();
    let w = min_work(all.as_bytes());
    println!("big cartridge: {} lines, {} bytes of text, work area {} bytes", lines, all.len(), w);
    assert!(w <= 32 * 1024, "{}", w);
}
