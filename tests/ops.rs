mod common;
use common::*;
use lua32::Error;

fn i(v: i32) -> O {
    O::I(v)
}
fn f(v: f32) -> O {
    O::F(v)
}

/// load a literal into a register: #n and floats and strings by LOADK, small integers by LOADI
fn lit(r: u8, x: &str) -> String {
    match x {
        "nil" => return format!("LOADNIL {} 0\n", r),
        "true" => return format!("LOADBOOL {} 1 0\n", r),
        "false" => return format!("LOADBOOL {} 0 0\n", r),
        _ => {}
    }
    if x.starts_with('#') || x.starts_with('"') || x.contains('.') || x.contains('e') {
        format!("LOADK {} {}\n", r, x)
    } else {
        format!("LOADI {} {}\n", r, x)
    }
}

fn bin_text(op: &str, a: &str, b: &str) -> String {
    format!("{}{}{} 0 1 2\nRETURN 0 2", lit(1, a), lit(2, b), op)
}

fn bin(op: &str, a: &str, b: &str) -> O {
    ok(&bin_text(op, a, b)).remove(0)
}

fn bin_err(op: &str, a: &str, b: &str) -> Error {
    err(&bin_text(op, a, b))
}

fn cmp(op: &str, a: &str, b: &str) -> bool {
    let t = format!(
        "{}{}{} 1 1 2\nLOADBOOL 0 1 1\nLOADBOOL 0 0 0\nRETURN 0 2",
        lit(1, a),
        lit(2, b),
        op
    );
    ok(&t) == vec![O::B(true)]
}

#[test]
fn value_is_8_bytes() {
    assert_eq!(std::mem::size_of::<lua32::Value>(), 8);
    assert_eq!(lua32::Value::default(), lua32::Value::Nil);
}

#[test]
fn load_and_move() {
    assert_eq!(ok("LOADI 0 5\nRETURN 0 2"), vec![i(5)]);
    assert_eq!(ok("LOADI 0 -7\nMOVE 1 0\nRETURN 1 2"), vec![i(-7)]);
    assert_eq!(ok("LOADK 0 1.5\nRETURN 0 2"), vec![f(1.5)]);
    assert_eq!(ok("LOADK 0 #100000\nRETURN 0 2"), vec![i(100000)]);
    assert_eq!(ok("LOADK 0 \"hi there\"\nRETURN 0 2"), vec![s("hi there")]);
    assert_eq!(ok("RETURN 0 1"), vec![]);
}

#[test]
fn loadnil_and_loadbool() {
    assert_eq!(ok("LOADI 0 1\nLOADI 1 2\nLOADI 2 3\nLOADNIL 0 1\nRETURN 0 4"), vec![O::Nil, O::Nil, i(3)]);
    assert_eq!(ok("LOADBOOL 0 1 0\nLOADBOOL 1 0 0\nRETURN 0 3"), vec![O::B(true), O::B(false)]);
    assert_eq!(ok("LOADBOOL 0 1 1\nLOADI 0 9\nRETURN 0 2"), vec![O::B(true)]);
}

#[test]
fn slots() {
    assert_eq!(ok("LOADI 0 42\nSETSLOT 0 3\nGETSLOT 1 3\nGETSLOT 2 4\nRETURN 1 3"), vec![i(42), O::Nil]);
}

#[test]
fn functions_and_calls() {
    let t = ".func 0 8\nGETFUNC 0 1\nLOADI 1 20\nLOADI 2 22\nCALL 0 3 2\nRETURN 0 2\n.func 2 4\nADD 2 0 1\nRETURN 2 2";
    assert_eq!(ok(t), vec![i(42)]);
    // a missing argument is nil
    let t = ".func 0 8\nGETFUNC 0 1\nLOADI 1 1\nCALL 0 2 3\nRETURN 0 3\n.func 2 4\nMOVE 2 1\nMOVE 3 0\nRETURN 2 3";
    assert_eq!(ok(t), vec![O::Nil, i(1)]);
    // extra arguments are dropped
    let t = ".func 0 8\nGETFUNC 0 1\nLOADI 1 1\nLOADI 2 2\nLOADI 3 3\nCALL 0 4 2\nRETURN 0 2\n.func 1 4\nMOVE 1 0\nRETURN 1 2";
    assert_eq!(ok(t), vec![i(1)]);
    // the registers of the callee start as nil
    let t = ".func 0 8\nLOADI 3 99\nGETFUNC 0 1\nCALL 0 1 2\nRETURN 0 2\n.func 0 6\nRETURN 3 2";
    assert_eq!(ok(t), vec![O::Nil]);
}

#[test]
fn multiple_results_and_top() {
    let callee = ".func 0 3\nLOADI 0 1\nLOADI 1 2\nLOADI 2 3\nRETURN 0 4";
    let t = |call: &str, ret: &str| format!(".func 0 10\nGETFUNC 0 1\n{}\n{}\n{}", call, ret, callee);
    // fixed count smaller, equal, larger (padded with nil)
    assert_eq!(ok(&t("CALL 0 1 3", "RETURN 0 3")), vec![i(1), i(2)]);
    assert_eq!(ok(&t("CALL 0 1 4", "RETURN 0 4")), vec![i(1), i(2), i(3)]);
    assert_eq!(ok(&t("CALL 0 1 6", "RETURN 0 6")), vec![i(1), i(2), i(3), O::Nil, O::Nil]);
    // no result wanted
    assert_eq!(ok(&t("CALL 0 1 1", "LOADI 0 7\nRETURN 0 2")), vec![i(7)]);
    // all results (C = 0) returned with B = 0
    assert_eq!(ok(&t("CALL 0 1 0", "RETURN 0 0")), vec![i(1), i(2), i(3)]);
    // all results as arguments of another call (B = 0): sum3(f())
    let t = ".func 0 10\nGETFUNC 0 2\nGETFUNC 1 1\nCALL 1 1 0\nCALL 0 0 2\nRETURN 0 2\n\
             .func 0 3\nLOADI 0 1\nLOADI 1 2\nLOADI 2 3\nRETURN 0 4\n\
             .func 3 4\nADD 3 0 1\nADD 3 3 2\nRETURN 3 2";
    assert_eq!(ok(t), vec![i(6)]);
}

#[test]
fn return_forms() {
    assert_eq!(ok("RETURN 0 1"), vec![]);
    assert_eq!(ok("LOADI 0 1\nLOADI 1 2\nRETURN 0 3"), vec![i(1), i(2)]);
    // results of main taken with top
    assert_eq!(ok("LOADI 0 1\nLOADI 1 2\nRETURN 1 2"), vec![i(2)]);
}

#[test]
fn tables_fields_and_indices() {
    let t = "NEWTABLE 0 0 0\nLOADI 1 5\nSETFIELD 0 \"x\" 1\nGETFIELD 2 0 \"x\"\nGETFIELD 3 0 \"y\"\nRETURN 2 3";
    assert_eq!(ok(t), vec![i(5), O::Nil]);
    let t = "NEWTABLE 0 0 0\nLOADI 1 3\nLOADI 2 30\nSETTABLE 0 1 2\nGETTABLE 3 0 1\nLOADI 4 4\nGETTABLE 5 0 4\nRETURN 3 4";
    assert_eq!(ok(t), vec![i(30), i(4), O::Nil]);
    // a float key with an integer value is the integer key
    let t = "NEWTABLE 0 0 0\nLOADK 1 2.0\nLOADI 2 8\nSETTABLE 0 1 2\nLOADI 3 2\nGETTABLE 4 0 3\nRETURN 4 2";
    assert_eq!(ok(t), vec![i(8)]);
    // string keys: a constant and a made string are the same key
    let t = "NEWTABLE 0 0 0\nLOADI 1 8\nSETFIELD 0 \"ab\" 1\nLOADK 2 \"a\"\nLOADK 3 \"b\"\nCONCAT 4 2 3\nGETTABLE 5 0 4\nRETURN 5 2";
    assert_eq!(ok(t), vec![i(8)]);
    // reading t[nil] gives nil
    assert_eq!(ok("NEWTABLE 0 0 0\nLOADNIL 1 0\nGETTABLE 2 0 1\nRETURN 2 2"), vec![O::Nil]);
}

#[test]
fn setlist_and_len() {
    let t = "NEWTABLE 0 3 0\nLOADI 1 10\nLOADI 2 20\nLOADI 3 30\nSETLIST 0 3 0\nLEN 4 0\nLOADI 5 2\nGETTABLE 6 0 5\nRETURN 4 4";
    assert_eq!(ok(t), vec![i(3), i(2), i(20)]);
    // C = 1 starts at key 51
    let t = "NEWTABLE 0 0 0\nLOADI 1 7\nSETLIST 0 1 1\nLOADI 2 51\nGETTABLE 3 0 2\nLEN 4 0\nRETURN 3 3";
    assert_eq!(ok(t), vec![i(7), i(0)]);
    // B = 0: up to top
    let t = ".func 0 10\nNEWTABLE 0 0 0\nGETFUNC 1 1\nCALL 1 1 0\nSETLIST 0 0 0\nLEN 5 0\nRETURN 5 2\n.func 0 3\nLOADI 0 1\nLOADI 1 2\nLOADI 2 3\nRETURN 0 4";
    assert_eq!(ok(t), vec![i(3)]);
}

#[test]
fn self_on_tables_and_strings() {
    let t = "NEWTABLE 0 0 0\nLOADI 1 7\nSETFIELD 0 \"f\" 1\nSELF 2 0 \"f\"\nRETURN 2 3";
    assert_eq!(ok(t), vec![i(7), O::T]);
    // a string receiver uses the builtin string.<name>
    let t = "LOADK 0 \"hello\"\nSELF 1 0 \"test_len\"\nCALL 1 2 2\nRETURN 1 2";
    assert_eq!(ok(t), vec![i(5)]);
    // a string receiver without such a builtin gives index
    assert_eq!(err("LOADK 0 \"hello\"\nSELF 1 0 \"nosuch\"\nRETURN 1 2"), Error::Index);
    assert_eq!(err("LOADI 0 5\nSELF 1 0 \"len\"\nRETURN 1 2"), Error::Index);
}

#[test]
fn integer_arithmetic() {
    assert_eq!(bin("ADD", "3", "4"), i(7));
    assert_eq!(bin("SUB", "3", "5"), i(-2));
    assert_eq!(bin("MUL", "6", "7"), i(42));
    assert_eq!(bin("ADD", "#2147483647", "1"), i(i32::MIN));
    assert_eq!(bin("SUB", "#-2147483648", "1"), i(i32::MAX));
    assert_eq!(bin("MUL", "#65536", "#65536"), i(0));
    assert_eq!(bin("MOD", "5", "3"), i(2));
    assert_eq!(bin("MOD", "-5", "3"), i(1));
    assert_eq!(bin("MOD", "5", "-3"), i(-1));
    assert_eq!(bin("MOD", "-5", "-3"), i(-2));
    assert_eq!(bin("MOD", "#-2147483648", "-1"), i(0));
    assert_eq!(bin("IDIV", "7", "2"), i(3));
    assert_eq!(bin("IDIV", "-7", "2"), i(-4));
    assert_eq!(bin("IDIV", "7", "-2"), i(-4));
    assert_eq!(bin("IDIV", "-7", "-2"), i(3));
    assert_eq!(bin("IDIV", "#-2147483648", "-1"), i(i32::MIN));
}

#[test]
fn float_arithmetic() {
    assert_eq!(bin("ADD", "1", "1.5"), f(2.5));
    assert_eq!(bin("SUB", "1.5", "1"), f(0.5));
    assert_eq!(bin("MUL", "1.5", "2"), f(3.0));
    assert_eq!(bin("DIV", "7", "2"), f(3.5));
    assert_eq!(bin("DIV", "6", "3"), f(2.0));
    assert_eq!(bin("DIV", "1", "0"), f(f32::INFINITY));
    assert_eq!(bin("POW", "2", "3"), f(8.0));
    assert_eq!(bin("MOD", "5.5", "2"), f(1.5));
    assert_eq!(bin("MOD", "-5.5", "2"), f(0.5));
    assert_eq!(bin("IDIV", "7.5", "2"), f(3.0));
    assert_eq!(bin("IDIV", "-7.5", "2"), f(-4.0));
    assert_eq!(bin("IDIV", "1.0", "0"), f(f32::INFINITY));
}

#[test]
fn bitwise() {
    assert_eq!(bin("BAND", "12", "10"), i(8));
    assert_eq!(bin("BOR", "12", "10"), i(14));
    assert_eq!(bin("BXOR", "12", "10"), i(6));
    assert_eq!(bin("SHL", "1", "4"), i(16));
    assert_eq!(bin("SHL", "1", "32"), i(0));
    assert_eq!(bin("SHL", "1", "31"), i(i32::MIN));
    assert_eq!(bin("SHL", "16", "-2"), i(4));
    assert_eq!(bin("SHR", "16", "2"), i(4));
    assert_eq!(bin("SHR", "-1", "1"), i(i32::MAX));
    assert_eq!(bin("SHR", "-1", "40"), i(0));
    assert_eq!(bin("BAND", "3.0", "1"), i(1));
    assert_eq!(ok("LOADI 1 5\nBNOT 0 1\nRETURN 0 2"), vec![i(-6)]);
    assert_eq!(ok("LOADK 1 2.0\nBNOT 0 1\nRETURN 0 2"), vec![i(-3)]);
}

#[test]
fn unary_and_not() {
    assert_eq!(ok("LOADI 1 5\nUNM 0 1\nRETURN 0 2"), vec![i(-5)]);
    assert_eq!(ok("LOADK 1 1.5\nUNM 0 1\nRETURN 0 2"), vec![f(-1.5)]);
    assert_eq!(ok("LOADK 1 #-2147483648\nUNM 0 1\nRETURN 0 2"), vec![i(i32::MIN)]);
    let nots = "LOADNIL 1 0\nNOT 0 1\nLOADBOOL 2 0 0\nNOT 3 2\nLOADI 4 0\nNOT 5 4\nLOADK 6 \"\"\nNOT 7 6\nRETURN 0 9";
    let b = O::B;
    assert_eq!(ok(nots), vec![b(true), O::Nil, b(false), b(true), i(0), b(false), s(""), b(false)]);
}

#[test]
fn arithmetic_errors() {
    assert_eq!(bin_err("ADD", "nil", "1"), Error::Arith);
    assert_eq!(bin_err("MUL", "\"2\"", "3"), Error::Arith);
    assert_eq!(bin_err("DIV", "1", "true"), Error::Arith);
    assert_eq!(bin_err("POW", "nil", "nil"), Error::Arith);
    assert_eq!(bin_err("IDIV", "1", "0"), Error::DivZero);
    assert_eq!(bin_err("MOD", "1", "0"), Error::ModZero);
    assert_eq!(bin_err("BAND", "1.5", "1"), Error::Bitwise);
    assert_eq!(bin_err("SHL", "1", "nil"), Error::Bitwise);
    assert_eq!(bin_err("BXOR", "\"1\"", "1"), Error::Bitwise);
    assert_eq!(err("LOADNIL 1 0\nUNM 0 1\nRETURN 0 2"), Error::Arith);
    assert_eq!(err("LOADK 1 1.5\nBNOT 0 1\nRETURN 0 2"), Error::Bitwise);
}

#[test]
fn comparisons() {
    assert!(cmp("LT", "1", "2"));
    assert!(!cmp("LT", "2", "1"));
    assert!(!cmp("LT", "2", "2"));
    assert!(cmp("LE", "2", "2"));
    assert!(cmp("LT", "1.5", "2.5"));
    assert!(cmp("LT", "1", "1.5"));
    assert!(cmp("LE", "1.5", "2"));
    assert!(!cmp("LT", "2", "1.5"));
    assert!(cmp("LT", "\"a\"", "\"b\""));
    assert!(cmp("LT", "\"abc\"", "\"abd\""));
    assert!(cmp("LT", "\"ab\"", "\"abc\""));
    assert!(!cmp("LT", "\"abc\"", "\"ab\""));
    assert!(cmp("LE", "\"ab\"", "\"ab\""));
    assert!(cmp("EQ", "1", "1"));
    assert!(cmp("EQ", "1", "1.0"));
    assert!(!cmp("EQ", "#16777217", "16777216.0"));
    assert!(cmp("EQ", "\"a\"", "\"a\""));
    assert!(!cmp("EQ", "\"a\"", "\"b\""));
    assert!(!cmp("EQ", "1", "\"1\""));
    assert!(!cmp("EQ", "nil", "false"));
    assert!(cmp("EQ", "nil", "nil"));
    assert!(cmp("EQ", "true", "true"));
    // nan is not equal to itself and is not ordered
    let nan = |op: &str| format!("LOADI 1 0\nDIV 2 1 1\n{} 1 2 2\nLOADBOOL 0 1 1\nLOADBOOL 0 0 0\nRETURN 0 2", op);
    assert_eq!(ok(&nan("EQ")), vec![O::B(false)]);
    assert_eq!(ok(&nan("LE")), vec![O::B(false)]);
}

#[test]
fn comparison_errors() {
    assert_eq!(err("LOADI 1 1\nLOADK 2 \"a\"\nLT 1 1 2\nRETURN 0 1\nRETURN 0 1"), Error::Compare);
    assert_eq!(err("NEWTABLE 1 0 0\nNEWTABLE 2 0 0\nLE 1 1 2\nRETURN 0 1\nRETURN 0 1"), Error::Compare);
    assert_eq!(err("LOADNIL 1 1\nLT 1 1 2\nRETURN 0 1\nRETURN 0 1"), Error::Compare);
}

#[test]
fn tests_and_jumps() {
    let test = |v: &str, c: u8| {
        let t = format!("LOADI 0 1\n{}TEST 1 {}\nLOADI 0 2\nRETURN 0 2", lit(1, v), c);
        ok(&t)[0].clone()
    };
    assert_eq!(test("nil", 0), i(2));
    assert_eq!(test("false", 0), i(2));
    assert_eq!(test("0", 0), i(1));
    assert_eq!(test("\"\"", 0), i(1));
    assert_eq!(test("nil", 1), i(1));
    assert_eq!(test("5", 1), i(2));
    let ts = |v: &str, c: u8| {
        let t = format!("LOADI 0 9\n{}TESTSET 0 1 {}\nRETURN 0 2\nRETURN 0 2", lit(1, v), c);
        ok(&t)[0].clone()
    };
    assert_eq!(ts("5", 1), i(5));
    assert_eq!(ts("nil", 1), i(9));
    assert_eq!(ts("nil", 0), O::Nil);
    assert_eq!(ts("5", 0), i(9));
    assert_eq!(ok("JMP :e\nLOADI 0 1\ne:\nLOADI 0 2\nRETURN 0 2"), vec![i(2)]);
    // backward jump: count to 5
    let t = "LOADI 0 0\nLOADI 1 1\nLOADI 2 5\nloop:\nADD 0 0 1\nLT 1 0 2\nJMP :loop\nRETURN 0 2";
    assert_eq!(ok(t), vec![i(5)]);
}

#[test]
fn concat() {
    assert_eq!(ok("LOADI 1 12\nLOADK 2 \"ab\"\nLOADK 3 \"c\"\nCONCAT 0 1 3\nRETURN 0 2"), vec![s("12abc")]);
    assert_eq!(ok("LOADK 1 \"a b\"\nCONCAT 0 1 1\nRETURN 0 2"), vec![s("a b")]);
    assert_eq!(ok("LOADK 1 \"\"\nLOADK 2 \"\"\nCONCAT 0 1 2\nLEN 3 0\nRETURN 3 2"), vec![i(0)]);
    // joining two strings of the heap
    let t = "LOADK 1 \"x\"\nLOADK 2 \"y\"\nCONCAT 3 1 2\nCONCAT 4 3 3\nCONCAT 0 3 4\nRETURN 0 2";
    assert_eq!(ok(t), vec![s("xyxy")]);
    assert_eq!(err("LOADK 1 \"a\"\nLOADNIL 2 0\nCONCAT 0 1 2\nRETURN 0 2"), Error::Concat);
    assert_eq!(err("NEWTABLE 1 0 0\nCONCAT 0 1 1\nRETURN 0 2"), Error::Concat);
}

#[test]
fn len_op() {
    assert_eq!(ok("LOADK 1 \"hello\"\nLEN 0 1\nRETURN 0 2"), vec![i(5)]);
    assert_eq!(ok("NEWTABLE 1 0 0\nLEN 0 1\nRETURN 0 2"), vec![i(0)]);
    assert_eq!(err("LOADI 1 5\nLEN 0 1\nRETURN 0 2"), Error::Index);
}

fn for_text(init: &str, limit: &str, step: &str) -> String {
    format!(
        "LOADI 0 0\nLOADI 5 0\nLOADI 6 1\n{}{}{}FORPREP 1 :done\nbody:\nADD 0 0 4\nADD 5 5 6\nFORLOOP 1 :body\ndone:\nMOVE 1 5\nRETURN 0 3",
        lit(1, init),
        lit(2, limit),
        lit(3, step)
    )
}

fn for_run(init: &str, limit: &str, step: &str) -> Vec<O> {
    ok(&for_text(init, limit, step))
}

#[test]
fn numeric_for_integer() {
    assert_eq!(for_run("1", "10", "1"), vec![i(55), i(10)]);
    assert_eq!(for_run("10", "1", "-1"), vec![i(55), i(10)]);
    assert_eq!(for_run("1", "10", "3"), vec![i(22), i(4)]);
    assert_eq!(for_run("1", "0", "1"), vec![i(0), i(0)]);
    assert_eq!(for_run("1", "1", "1"), vec![i(1), i(1)]);
    assert_eq!(for_run("0", "5", "-1"), vec![i(0), i(0)]);
    // a float limit is floored (step > 0) or ceiled (step < 0)
    assert_eq!(for_run("1", "3.5", "1"), vec![i(6), i(3)]);
    assert_eq!(for_run("3", "0.5", "-1"), vec![i(6), i(3)]);
    // no overflow at the end of the range
    assert_eq!(for_run("#2147483646", "#2147483647", "1")[1], i(2));
    assert_eq!(for_run("#2147483647", "#2147483647", "1")[1], i(1));
    assert_eq!(for_run("#-2147483648", "#2147483647", "#2147483647")[1], i(3));
    assert_eq!(for_run("#-2147483647", "#-2147483648", "-1")[1], i(2));
    // limits far outside the range
    assert_eq!(for_run("1", "1e30", "#1000000000")[1], i(3));
    assert_eq!(for_run("1", "-1e30", "1")[1], i(0));
    assert_eq!(for_run("1", "1e30", "-1")[1], i(0));
    assert_eq!(for_run("1", "-1e30", "#-1000000000")[1], i(3));
}

#[test]
fn numeric_for_nan_limit() {
    let t = "LOADI 5 0\nLOADI 6 1\nLOADI 1 1\nLOADI 7 0\nDIV 2 7 7\nLOADI 3 1\nFORPREP 1 :done\nbody:\nADD 5 5 6\nFORLOOP 1 :body\ndone:\nRETURN 5 2";
    assert_eq!(ok(t), vec![i(0)]);
}

#[test]
fn numeric_for_float() {
    assert_eq!(for_run("1.0", "2.0", "0.5"), vec![f(4.5), i(3)]);
    assert_eq!(for_run("1", "2", "0.5"), vec![f(4.5), i(3)]);
    assert_eq!(for_run("1.0", "2", "1"), vec![f(3.0), i(2)]);
    assert_eq!(for_run("2.0", "1.0", "-0.5"), vec![f(4.5), i(3)]);
    assert_eq!(for_run("2.0", "1.0", "0.5"), vec![i(0), i(0)]);
}

#[test]
fn numeric_for_errors() {
    assert_eq!(err(&for_text("nil", "3", "1")), Error::ForInit);
    assert_eq!(err(&for_text("1", "\"x\"", "1")), Error::ForLimit);
    assert_eq!(err(&for_text("1.0", "nil", "1")), Error::ForLimit);
    assert_eq!(err(&for_text("1.0", "3", "\"s\"")), Error::ForStep);
    assert_eq!(err(&for_text("1", "3", "nil")), Error::ForStep);
    assert_eq!(err(&for_text("1", "3", "0")), Error::ForStepZero);
    assert_eq!(err(&for_text("1.0", "3", "0")), Error::ForStepZero);
    assert_eq!(err(&for_text("1", "3", "0.0")), Error::ForStepZero);
}

fn table_loop(op: &str, fill: &str) -> String {
    format!(
        "{}MOVE 5 0\nLOADI 6 0\nLOADI 9 0\nLOADI 10 10\nloop:\n{} 5 :done\nMUL 9 9 10\nADD 9 9 7\nJMP :loop\ndone:\nRETURN 9 2",
        fill, op
    )
}

#[test]
fn ipairs_and_pairs() {
    let fill = "NEWTABLE 0 0 0\nLOADI 1 10\nLOADI 2 20\nLOADI 3 30\nSETLIST 0 3 0\n";
    // the keys in order: 1 2 3
    assert_eq!(ok(&table_loop("IPAIRS", fill)), vec![i(123)]);
    assert_eq!(ok(&table_loop("PAIRS", fill)), vec![i(123)]);
    // the values
    let vals = table_loop("IPAIRS", fill).replace("ADD 9 9 7", "ADD 9 9 8").replace("MUL 9 9 10\n", "");
    assert_eq!(ok(&vals), vec![i(60)]);
    // ipairs stops at the first nil, pairs skips it
    let holes = "NEWTABLE 0 4 0\nLOADI 1 1\nLOADI 2 2\nLOADNIL 3 0\nLOADI 4 4\nSETLIST 0 4 0\n";
    assert_eq!(ok(&table_loop("IPAIRS", holes)), vec![i(12)]);
    assert_eq!(ok(&table_loop("PAIRS", holes)), vec![i(124)]);
    // an empty table
    assert_eq!(ok(&table_loop("PAIRS", "NEWTABLE 0 0 0\n")), vec![i(0)]);
    // hash part: x=1 y=2, sum of the values
    let hash = "NEWTABLE 0 0 2\nLOADI 1 1\nLOADI 2 2\nSETFIELD 0 \"x\" 1\nSETFIELD 0 \"y\" 2\n";
    let sum = table_loop("PAIRS", hash).replace("MUL 9 9 10\n", "");
    assert_eq!(ok(&sum.replace("ADD 9 9 7", "ADD 9 9 8")), vec![i(3)]);
    assert_eq!(err(&table_loop("PAIRS", "LOADI 0 5\n")), Error::Index);
    assert_eq!(err(&table_loop("IPAIRS", "LOADK 0 \"s\"\n")), Error::Index);
}

#[test]
fn builtin_calls() {
    assert_eq!(ok("GETNAT 0 @type\nLOADI 1 5\nCALL 0 2 2\nRETURN 0 2"), vec![s("number")]);
    assert_eq!(ok("GETNAT 0 @test.swap\nLOADI 1 1\nLOADI 2 2\nCALL 0 3 3\nRETURN 0 3"), vec![i(2), i(1)]);
    // a builtin with all its results used as arguments of the next
    let t = "GETNAT 0 @test.nargs\nGETNAT 1 @test.many\nLOADI 2 4\nCALL 1 2 0\nCALL 0 0 2\nRETURN 0 2";
    assert_eq!(ok(t), vec![i(4)]);
}

#[test]
fn calling_a_non_function() {
    assert_eq!(err("LOADI 0 1\nCALL 0 1 1\nRETURN 0 1"), Error::Call);
    assert_eq!(err("LOADNIL 0 0\nCALL 0 1 1\nRETURN 0 1"), Error::Call);
    assert_eq!(err("NEWTABLE 0 0 0\nCALL 0 1 1\nRETURN 0 1"), Error::Call);
}

#[test]
fn index_errors() {
    assert_eq!(err("LOADI 0 1\nLOADI 1 1\nGETTABLE 2 0 1\nRETURN 2 2"), Error::Index);
    assert_eq!(err("LOADK 0 \"s\"\nGETFIELD 2 0 \"x\"\nRETURN 2 2"), Error::Index);
    assert_eq!(err("LOADNIL 0 0\nLOADI 1 1\nSETTABLE 0 1 1\nRETURN 1 2"), Error::Index);
    assert_eq!(err("LOADI 0 1\nSETFIELD 0 \"x\" 0\nRETURN 1 2"), Error::Index);
    assert_eq!(err("LOADI 0 1\nSETLIST 0 1 0\nRETURN 1 2"), Error::Index);
}

#[test]
fn table_key_errors() {
    assert_eq!(err("NEWTABLE 0 0 0\nLOADNIL 1 0\nLOADI 2 1\nSETTABLE 0 1 2\nRETURN 0 1"), Error::TableIndexNil);
    let nan = "NEWTABLE 0 0 0\nLOADI 1 0\nDIV 2 1 1\nLOADI 3 1\nSETTABLE 0 2 3\nRETURN 0 1";
    assert_eq!(err(nan), Error::TableIndexNan);
    // reading with a nan key gives nil
    assert_eq!(ok("NEWTABLE 0 0 0\nLOADI 1 0\nDIV 2 1 1\nGETTABLE 3 0 2\nRETURN 3 2"), vec![O::Nil]);
}
