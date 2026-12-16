// every error code of the translator (docs/design.md, 11) with the line it reports
use lua32::compile;

fn tr(src: &str, work: usize, out: usize) -> Result<usize, (String, u32)> {
    let mut w = vec![0u8; work];
    let mut o = vec![0u8; out];
    compile(src.as_bytes(), b"t.lua", &mut w, &mut o).map_err(|e| (e.code.to_string(), e.line))
}

fn err(src: &str) -> (String, u32) {
    match tr(src, 1 << 20, 1 << 20) {
        Ok(_) => panic!("no error for {:?}", src),
        Err(e) => e,
    }
}

fn is(src: &str, code: &str, line: u32) {
    assert_eq!(err(src), (code.to_string(), line), "{:?}", src);
}

#[test]
fn syntax_and_unexpected() {
    is("local a = 1\nx + 1", "syntax", 2);
    is("local a = 1\n\n1 = 2", "unexpected", 3);
    is("x = = 1", "unexpected", 1);
    is("if x then\nprint(1)\n", "unexpected", 3);
    is("local t = {1, 2\nprint(t)", "unexpected", 2);
    is("for i = 1 do end", "unexpected", 1);
    is("print(1))", "unexpected", 1);
    is("local function () end", "unexpected", 1);
    is("return 1\nprint(2)", "unexpected", 2);
    is("x = 1 end", "unexpected", 1);
    is("f(\n)(\n.", "unexpected", 3);
    is("local x = @", "unexpected", 1);
}

#[test]
fn strings_escapes_numbers() {
    is("local s = 1\nlocal t = \"abc\nprint(t)", "unfinished_string", 2);
    is("\n\nlocal t = [[abc\nprint(t)", "unfinished_string", 3);
    is("--[[ never closed\n\n", "unfinished_string", 1);
    is("local s = 'abc", "unfinished_string", 1);
    is("local s = \"a\\qb\"", "bad_escape", 1);
    is("\nlocal s = \"\\x4g\"", "bad_escape", 2);
    is("local s = \"\\300\"", "bad_escape", 1);
    is("local s = \"\\u{110000000}\"", "bad_escape", 1);
    is("local s = \"\\u{41\"", "bad_escape", 1);
    is("local n = 3x", "bad_number", 1);
    is("\nlocal n = 0x", "bad_number", 2);
    is("local n = 1..2", "bad_number", 1);
    is("local n = 1e", "bad_number", 1);
    is("local n = 0x1p", "bad_number", 1);
    is("local n = [=x", "unexpected", 1);
}

#[test]
fn limits() {
    let mut s = String::from("local function f()\n");
    for i in 0..201 {
        s.push_str(&format!("local v{} = {}\n", i, i));
    }
    s.push_str("end");
    let (c, _) = err(&s);
    assert_eq!(c, "too_many_locals");
    let args = vec!["1"; 260].join(",");
    is(&format!("print({})", args), "too_many_registers", 1);
    let mut s = String::new();
    for i in 0..4200 {
        s.push_str(&format!("local s = \"c{}\"\n", i));
    }
    let (c, _) = err(&s);
    assert_eq!(c, "too_many_consts");
    let names: Vec<String> = (0..70).map(|i| format!("host.f{}", i)).collect();
    let (c, _) = err(&format!("print({})", names.join(",")));
    assert_eq!(c, "too_many_imports");
    let mut s = String::new();
    for _ in 0..16000 {
        s.push_str("a = 1\n");
    }
    let (c, _) = err(&s);
    assert_eq!(c, "too_long");
    is(&format!("x = {}1{}", "(".repeat(300), ")".repeat(300)), "too_deep", 1);
    is(&format!("x = {}{}", "{".repeat(300), "}".repeat(300)), "too_deep", 1);
    is(&format!("{}{}", "do ".repeat(300), "end ".repeat(300)), "too_deep", 1);
    let long = "n".repeat(300);
    is(&format!("\nlocal {} = 1", long), "token_too_long", 2);
    is(&format!("local s = \"{}\"", "x".repeat(70000)), "token_too_long", 1);
}

#[test]
fn refused_forms() {
    is("local function f() local function g() end end", "nested_function", 1);
    is("\nlocal function f()\n  return function() end\nend", "nested_function", 3);
    is("function f() function g() end end", "nested_function", 1);
    is("local function f() local g = function() end end", "nested_function", 1);
    is("local function f(...) end", "varargs", 1);
    is("print(...)", "varargs", 1);
    is("local x = {...}", "varargs", 1);
    is("goto done", "goto", 1);
    is("\n::label::", "goto", 2);
    is("local x <const> = 1", "attrib", 1);
    is("local x <close> = nil", "attrib", 1);
    is("local m = math", "library_value", 1);
    is("\nprint(string)", "library_value", 2);
    is("local t = {table}", "library_value", 1);
    is("local m = math\n", "library_value", 1);
    is("math.floor = 1", "library_value", 1);
    is("math = 1", "library_value", 1);
    is("function math.f() end", "library_value", 1);
    is("local x = host\nprint(x)", "library_value", 1);
    is("break", "break_outside", 1);
    is("if x then\n break end", "break_outside", 2);
    is("local function f() break end", "break_outside", 1);
    is("while true do local function f() break end end", "break_outside", 1);
    is("for k, v in next, {} do end", "for_in", 1);
    is("for k in pairs(a, b) do end", "for_in", 1);
    is("for i in foo(t) do end", "for_in", 1);
    is("local pairs = 1\nfor k in pairs(t) do end", "for_in", 2);
    is("for i = 1, 3 do\nlocal function f() return i end\nend", "capture", 2);
}

#[test]
fn memory_errors() {
    let src = "local t = {} for i = 1, 10 do t[i] = i end print(#t)";
    assert!(tr(src, 20000, 2000).is_ok());
    assert_eq!(tr(src, 20000, 100).unwrap_err().0, "out_full");
    assert_eq!(tr(src, 20000, 0).unwrap_err().0, "out_full");
    assert_eq!(tr(src, 600, 2000).unwrap_err().0, "work_full");
    assert_eq!(tr(src, 0, 2000).unwrap_err().0, "work_full");
    let big = format!("local s = [[{}]]", "x".repeat(8000));
    assert_eq!(tr(&big, 5000, 20000).unwrap_err().0, "work_full");
    assert!(tr(&big, 30000, 20000).is_ok());
}

#[test]
fn good_programs_are_accepted() {
    for src in [
        "",
        "-- only a comment",
        "return",
        "return 1, 2",
        "local a <const_is_a_name_not_attrib> = 1".replace("<const_is_a_name_not_attrib>", "").as_str(),
        "do end",
        ";",
        "local t = {f = function(x) return x end}",
        "x = 1 y = 2",
        "print 'str' print [[long]] print {1}",
        "local a = {} a.b = {} a.b.c = 1 a:m()",
        "for i = 1, 2 do break end",
        "while true do break end",
        "repeat local x = 1 until x == 1",
    ] {
        assert!(tr(src, 1 << 16, 1 << 16).is_ok(), "{:?}", src);
    }
}
