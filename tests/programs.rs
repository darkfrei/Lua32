mod common;
use common::*;
use lua32::asm::asm;
use lua32::*;

fn i(v: i32) -> O {
    O::I(v)
}

const FIB: &str = ".func 0 4\nGETFUNC 0 1\nLOADI 1 %N%\nCALL 0 2 2\nRETURN 0 2\n\
.func 1 6\nLOADI 1 2\nLT 0 0 1\nJMP :rec\nRETURN 0 2\nrec:\nGETFUNC 2 1\nLOADI 3 1\nSUB 3 0 3\nCALL 2 2 2\n\
GETFUNC 3 1\nLOADI 4 2\nSUB 4 0 4\nCALL 3 2 2\nADD 2 2 3\nRETURN 2 2";

#[test]
fn sum_of_a_loop() {
    let t = "LOADI 0 0\nLOADI 1 1\nLOADK 2 #1000\nLOADI 3 1\nFORPREP 1 :done\nbody:\nADD 0 0 4\nFORLOOP 1 :body\ndone:\nRETURN 0 2";
    assert_eq!(ok(t), vec![i(500500)]);
}

#[test]
fn recursive_fibonacci() {
    let lim = Limits { steps: 2_000_000, depth: 40, str_max: 100 };
    let mut rig = Rig::new(512, 40, 4096);
    let r = run_lim(&FIB.replace("%N%", "20"), &mut rig, lim).unwrap();
    assert_eq!(r, vec![i(6765)]);
    assert_eq!(ok(&FIB.replace("%N%", "10")), vec![i(55)]);
    assert_eq!(ok(&FIB.replace("%N%", "1")), vec![i(1)]);
}

#[test]
fn table_build_and_read() {
    // t[i] = i * i for 1..100, then the sum of t[i], and #t
    let t = "NEWTABLE 0 0 0\nLOADI 1 1\nLOADI 2 100\nLOADI 3 1\nFORPREP 1 :d1\nb1:\nMUL 5 4 4\nSETTABLE 0 4 5\nFORLOOP 1 :b1\nd1:\n\
             LOADI 6 0\nLOADI 1 1\nLOADI 2 100\nLOADI 3 1\nFORPREP 1 :d2\nb2:\nGETTABLE 5 0 4\nADD 6 6 5\nFORLOOP 1 :b2\nd2:\nLEN 7 0\nRETURN 6 3";
    assert_eq!(ok(t), vec![i(338350), i(100)]);
}

#[test]
fn pairs_over_the_array_part() {
    let t = "NEWTABLE 0 0 0\nLOADI 1 5\nLOADI 2 6\nLOADI 3 7\nSETLIST 0 3 0\nMOVE 5 0\nLOADI 6 0\nLOADI 9 0\nLOADI 10 10\n\
             loop:\nPAIRS 5 :done\nMUL 9 9 10\nADD 9 9 8\nJMP :loop\ndone:\nRETURN 9 2";
    assert_eq!(ok(t), vec![i(567)]);
}

#[test]
fn string_concat_in_a_loop_collects_often() {
    // s = s .. "x" 300 times with a heap of 4 KB: about 45 KB of garbage
    let t = "LOADK 0 \"\"\nLOADK 1 \"x\"\nLOADI 2 1\nLOADI 3 300\nLOADI 4 1\nFORPREP 2 :done\nbody:\nCONCAT 0 0 1\nFORLOOP 2 :body\ndone:\nLEN 5 0\nRETURN 5 2";
    let mut rig = Rig::new(256, 16, 4096);
    let lim = Limits { steps: 100_000, depth: 8, str_max: 1000 };
    assert_eq!(run_lim(t, &mut rig, lim).unwrap(), vec![i(300)]);
    assert!(rig.heap.len() == 4096);
}

#[test]
fn nested_calls_with_multiple_results() {
    // g() returns f() results plus one more: f returns 1 2; g returns f(), 3 ; main sums all
    let t = ".func 0 10\nGETFUNC 0 1\nCALL 0 1 0\nRETURN 0 0\n\
             .func 0 6\nGETFUNC 0 2\nCALL 0 1 0\nGETSLOT 5 0\nRETURN 0 0\n\
             .func 0 3\nLOADI 0 1\nLOADI 1 2\nRETURN 0 3";
    assert_eq!(ok(t), vec![i(1), i(2)]);
    // (f()) with one result wanted
    let t = ".func 0 10\nGETFUNC 0 1\nCALL 0 1 2\nRETURN 0 2\n.func 0 3\nLOADI 0 1\nLOADI 1 2\nRETURN 0 3";
    assert_eq!(ok(t), vec![i(1)]);
}

#[test]
fn builtin_calls_back_into_lua() {
    let t = ".func 0 8\nGETNAT 0 @test.apply\nGETFUNC 1 1\nLOADI 2 20\nCALL 0 3 2\nRETURN 0 2\n.func 1 4\nADD 1 0 0\nRETURN 1 2";
    assert_eq!(ok(t), vec![i(40)]);
    // the Lua function calls apply again: depth 2 inside
    let t = ".func 0 8\nGETNAT 0 @test.apply\nGETFUNC 1 1\nLOADI 2 5\nCALL 0 3 2\nRETURN 0 2\n\
             .func 1 6\nGETNAT 1 @test.apply\nGETFUNC 2 2\nMOVE 3 0\nCALL 1 3 2\nRETURN 1 2\n.func 1 3\nMUL 1 0 0\nRETURN 1 2";
    assert_eq!(ok(t), vec![i(25)]);
    // an error inside the called function reaches the caller with its place
    let t = ".func 0 8\nGETNAT 0 @test.apply\nGETFUNC 1 1\nLOADI 2 5\nCALL 0 3 2\nRETURN 0 2\n.func 1 4\nLOADNIL 1 0\nADD 2 0 1\nRETURN 2 2";
    let f = run(t).unwrap_err();
    assert_eq!((f.code, f.func, f.pc), (Error::Arith, 1, 1));
    // the callback depth is counted
    let t = ".func 0 8\nGETNAT 0 @test.apply\nGETFUNC 1 1\nLOADI 2 5\nCALL 0 3 2\nRETURN 0 2\n\
             .func 1 6\nGETNAT 1 @test.apply\nGETFUNC 2 1\nMOVE 3 0\nCALL 1 3 2\nRETURN 1 2";
    assert_eq!(err(t), Error::Depth);
}

#[test]
fn ctx_strings_and_tables() {
    let t = "GETNAT 0 @test.rep\nLOADK 1 \"ab\"\nLOADI 2 3\nCALL 0 3 2\nRETURN 0 2";
    assert_eq!(ok(t), vec![s("ababab")]);
    let t = "GETNAT 0 @test.table\nLOADI 1 10\nCALL 0 2 2\nGETNAT 1 @test.sum\nMOVE 2 0\nCALL 1 2 2\nRETURN 1 2";
    assert_eq!(ok(t), vec![i(385)]);
    // many results
    let t = "GETNAT 0 @test.many\nLOADI 1 3\nCALL 0 2 0\nRETURN 0 0";
    assert_eq!(ok(t), vec![i(1), i(2), i(3)]);
    // ret into a frame that is too small gives stack
    let mut rig = Rig::new(10, 4, 1024);
    let r = run_lim("GETNAT 0 @test.many\nLOADI 1 50\nCALL 0 2 0\nRETURN 0 0", &mut rig, LIM);
    assert_eq!(r.unwrap_err().code, Error::Stack);
}

#[test]
fn arguments_of_builtins() {
    assert_eq!(ok("GETNAT 0 @test.int\nLOADK 1 3.0\nCALL 0 2 2\nRETURN 0 2"), vec![i(3)]);
    assert_eq!(err("GETNAT 0 @test.int\nLOADK 1 3.5\nCALL 0 2 2\nRETURN 0 2"), Error::Args);
    // numeric strings are numbers, as in lua; other strings are not
    assert_eq!(ok("GETNAT 0 @test.int\nLOADK 1 \"3\"\nCALL 0 2 2\nRETURN 0 2"), vec![i(3)]);
    assert_eq!(err("GETNAT 0 @test.int\nLOADK 1 \"x\"\nCALL 0 2 2\nRETURN 0 2"), Error::Args);
    assert_eq!(err("GETNAT 0 @test.int\nCALL 0 1 2\nRETURN 0 2"), Error::Args);
    // a number given as a string is turned into its text
    assert_eq!(ok("GETNAT 0 @test.str\nLOADI 1 3\nCALL 0 2 2\nRETURN 0 2"), vec![s("3")]);
    assert_eq!(err("GETNAT 0 @test.str\nNEWTABLE 1 0 0\nCALL 0 2 2\nRETURN 0 2"), Error::Args);
    assert_eq!(err("GETNAT 0 @test.sum\nLOADI 1 3\nCALL 0 2 2\nRETURN 0 2"), Error::Args);
    assert_eq!(ok("GETNAT 0 @test.nargs\nCALL 0 1 2\nRETURN 0 2"), vec![i(0)]);
}

#[test]
fn base_library() {
    let call1 = |name: &str, arg: &str| {
        let a = if arg.is_empty() { String::new() } else { format!("LOADK 1 {}\n", arg) };
        let b = if arg.is_empty() { 1 } else { 2 };
        ok(&format!("GETNAT 0 @{}\n{}CALL 0 {} 2\nRETURN 0 2", name, a, b)).remove(0)
    };
    assert_eq!(call1("type", "#1"), s("number"));
    assert_eq!(call1("type", "1.5"), s("number"));
    assert_eq!(call1("type", "\"a\""), s("string"));
    assert_eq!(call1("tostring", "#-12"), s("-12"));
    assert_eq!(call1("tostring", "\"abc\""), s("abc"));
    assert_eq!(call1("tonumber", "\"42\""), i(42));
    assert_eq!(call1("tonumber", "\"abc\""), O::Nil);
    assert_eq!(call1("tonumber", "#7"), i(7));
    assert_eq!(call1("tonumber", "1.5"), O::F(1.5));
    let t = |name: &str, setup: &str| ok(&format!("{}GETNAT 0 @{}\nMOVE 1 5\nCALL 0 2 2\nRETURN 0 2", setup, name)).remove(0);
    assert_eq!(t("type", "LOADNIL 5 0\n"), s("nil"));
    assert_eq!(t("type", "LOADBOOL 5 1 0\n"), s("boolean"));
    assert_eq!(t("type", "NEWTABLE 5 0 0\n"), s("table"));
    assert_eq!(t("type", "GETFUNC 5 0\n"), s("function"));
    assert_eq!(t("type", "GETNAT 5 @type\n"), s("function"));
    assert_eq!(t("tostring", "LOADNIL 5 0\n"), s("nil"));
    assert_eq!(t("tostring", "LOADBOOL 5 0 0\n"), s("false"));
    assert_eq!(t("tostring", "LOADBOOL 5 1 0\n"), s("true"));
    assert_eq!(t("tonumber", "NEWTABLE 5 0 0\n"), O::Nil);
    assert_eq!(t("tonumber", "LOADBOOL 5 1 0\n"), O::Nil);
    let O::S(x) = t("tostring", "NEWTABLE 5 0 0\n") else { panic!() };
    assert!(x.starts_with("table: "), "{}", x);
    let O::S(x) = t("tostring", "GETFUNC 5 0\n") else { panic!() };
    assert!(x.starts_with("function: "), "{}", x);
    let O::S(x) = t("tostring", "GETNAT 5 @type\n") else { panic!() };
    assert!(x.starts_with("function: builtin: "), "{}", x);
    assert_eq!(err("GETNAT 0 @type\nCALL 0 1 2\nRETURN 0 2"), Error::Args);
    assert_eq!(err("GETNAT 0 @tostring\nCALL 0 1 2\nRETURN 0 2"), Error::Args);
    assert_eq!(err("GETNAT 0 @tonumber\nCALL 0 1 2\nRETURN 0 2"), Error::Args);
    assert_eq!(err("GETNAT 0 @assert\nCALL 0 1 2\nRETURN 0 2"), Error::Args);
}

#[test]
fn assert_and_error() {
    // assert returns all its arguments
    let t = "GETNAT 0 @assert\nLOADI 1 1\nLOADK 2 \"m\"\nLOADI 3 3\nCALL 0 4 0\nRETURN 0 0";
    assert_eq!(ok(t), vec![i(1), s("m"), i(3)]);
    let img = asm("GETNAT 0 @assert\nLOADBOOL 1 0 0\nCALL 0 2 1\nRETURN 0 1");
    let mut rig = Rig::std();
    let mut vm = Vm::new(&img, rig.mem(), LIM, &NoHost).unwrap();
    assert_eq!(vm.start(&mut NoHost).unwrap_err().code, Error::User);
    assert_eq!(out(&vm, vm.error_value()), s("assertion failed!"));
    let img = asm("GETNAT 0 @assert\nLOADNIL 1 0\nLOADI 2 77\nCALL 0 3 1\nRETURN 0 1");
    let mut rig = Rig::std();
    let mut vm = Vm::new(&img, rig.mem(), LIM, &NoHost).unwrap();
    assert_eq!(vm.start(&mut NoHost).unwrap_err().code, Error::User);
    assert_eq!(vm.error_value(), Value::Int(77));
    let img = asm("GETNAT 0 @error\nNEWTABLE 1 0 0\nCALL 0 2 1\nRETURN 0 1");
    let mut rig = Rig::std();
    let mut vm = Vm::new(&img, rig.mem(), LIM, &NoHost).unwrap();
    let f = vm.start(&mut NoHost).unwrap_err();
    assert_eq!((f.code, f.func, f.pc), (Error::User, 0, 2));
    assert!(matches!(vm.error_value(), Value::Table(_)));
    // the error value survives a collection
    vm.collect().unwrap();
    assert!(matches!(vm.error_value(), Value::Table(_)));
}
