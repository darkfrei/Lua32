// runtime faults report the right file and line; error(); require errors
use lua32::host_std::run_source;
use std::path::{Path, PathBuf};

fn run(src: &str) -> String {
    let r = run_source(src.as_bytes(), "t.lua", Some(modfiles()), false);
    match r.error {
        Some(e) => e,
        None => format!("ok {}", String::from_utf8_lossy(&r.output).trim_end()),
    }
}

fn modfiles() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/modfiles")
}

#[test]
fn faults_have_file_and_line() {
    assert!(run("local a = 1\nlocal b = nil\nprint(a + b)").starts_with("t.lua:3: arith"));
    assert!(run("local t = {}\n\nt.x.y = 1").starts_with("t.lua:3: index"));
    assert!(run("local f\n\nf()").starts_with("t.lua:3: call"));
    assert!(run("local a = 1\nlocal b = 0\nprint(a // b)").starts_with("t.lua:3: div_zero"));
    assert!(run("print(1 < \"x\")").starts_with("t.lua:1: compare"));
    assert!(run("local x = 1 .. {}").starts_with("t.lua:1: concat"));
    assert!(run("local t = {}\nt[nil] = 1").starts_with("t.lua:2: table_index_nil"));
    assert!(run("for i = 1, 10, 0 do end").starts_with("t.lua:1: for_step_zero"));
}

#[test]
fn lines_inside_functions_and_multiline_expressions() {
    let src = "local function f(t)\n  local a = 1\n  return t.x.y\nend\nprint(f({}))";
    assert!(run(src).starts_with("t.lua:3: index"), "{}", run(src));
    let src = "local x = 1\nlocal y = x +\n  nil\nprint(y)";
    assert!(run(src).starts_with("t.lua:2: arith"), "{}", run(src));
    let src = "function g(a)\n  return a()\nend\n\n\ng(5)";
    assert!(run(src).starts_with("t.lua:2: call"), "{}", run(src));
    let src = "local s = 0\nwhile true do\n  s = s + 1\n  if s > 3 then\n    local z = nil .. 'x'\n  end\nend";
    assert!(run(src).starts_with("t.lua:5: concat"), "{}", run(src));
}

#[test]
fn error_function() {
    let e = run("print('before')\nerror('boom')");
    assert!(e.starts_with("t.lua:2: user"), "{}", e);
    assert!(e.contains("(boom)"), "{}", e);
    let e = run("local function f()\n  assert(false, 'nope')\nend\nf()");
    assert!(e.starts_with("t.lua:2: user"), "{}", e);
    assert!(e.contains("(nope)"), "{}", e);
    assert!(run("assert(1 == 1)\nassert(nil)").starts_with("t.lua:2: user"));
}

#[test]
fn require_errors_name_the_module() {
    let e = run("local m = require('does_not_exist')");
    assert!(e.starts_with("t.lua:1: module_missing"), "{}", e);
    assert!(e.contains("(does_not_exist)"), "{}", e);
    let e = run("print('a')\nlocal m = require('cyc_a')");
    assert!(e.contains("module_cycle") && e.contains("(cyc_a)"), "{}", e);
    assert!(e.starts_with("cyc_b.lua:1:"), "{}", e);
    let e = run("require('bad_syntax')");
    assert!(e.contains("module_load") && e.contains("bad_syntax.lua:2:"), "{}", e);
    let e = run("local m = require('faulty')\nprint(m.run({}))");
    assert!(e.starts_with("faulty.lua:3: index"), "{}", e);
    let e = run("require('needs_missing')");
    assert!(e.starts_with("needs_missing.lua:1: module_missing") && e.contains("(does_not_exist)"), "{}", e);
    assert!(run("print(require('cyc_zzz') == nil)").contains("module_missing"));
}

#[test]
fn a_required_file_that_is_never_required_does_not_matter() {
    let e = run("print('ok')");
    assert_eq!(e, "ok ok");
}

#[test]
fn unknown_imports_name_the_function_file_and_line() {
    let e = run("local a = 1\n\nprint(undefined_thing(1))");
    assert_eq!(e, "t.lua:3: call: calling something that is not a function (global 'undefined_thing')");
    let e = run("local t = {}\nt.x = 1\nundefined_thing = nil\nundefined_thing()");
    assert!(e.starts_with("t.lua:4: call:") && e.contains("global 'undefined_thing'"), "{}", e);
    let e = run("local f = math.nothing\nprint(string.nope)");
    assert!(e.starts_with("t.lua:1: unknown_native: math.nothing"), "{}", e);
    let e = run("local m = require('uses_unknown')");
    assert!(e.contains("module_load") && e.contains("uses_unknown.lua:2: unknown_native: math.missing_fn ("), "{}", e);
    let e = run("local m = require('calls_nil')");
    assert!(e.starts_with("calls_nil.lua:2: call:") && e.contains("global 'missing_fn'"), "{}", e);
}
