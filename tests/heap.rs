mod common;
use lua32::asm::{ins, Builder, FuncSpec};
use lua32::heap::{Heap, K_TABLE};
use lua32::op::RETURN;
use lua32::table;
use lua32::*;

fn image_bytes() -> Vec<u8> {
    let mut b = Builder::new();
    b.string(b"abc");
    b.string(b"xyz");
    b.func(FuncSpec { nparams: 0, nregs: 2, code: vec![ins(RETURN, 0, 1, 0)], lines: vec![] });
    b.build()
}

fn image(b: &[u8]) -> Image<'_> {
    Image::load(b, &mut |_| None, &mut [0; 64]).unwrap()
}

fn tab(h: &mut Heap, roots: &[Value], narr: usize, nhash: usize) -> (u16, Value) {
    let t = table::new(h, roots, narr, nhash).unwrap();
    (t, Value::Table(t))
}

fn int(i: i32) -> Value {
    Value::Int(i)
}

#[test]
fn array_part_grows_and_len() {
    let ib = image_bytes();
    let im = image(&ib);
    let mut mem = vec![0u8; 65536];
    let mut h = Heap::new(&mut mem).unwrap();
    let (t, tv) = tab(&mut h, &[], 0, 0);
    let roots = [tv];
    for i in 1..=1000 {
        table::set(&mut h, &im, &roots, t, int(i), int(i * 2)).unwrap();
        assert_eq!(table::len(&mut h, &im, t).unwrap(), i);
    }
    for i in 1..=1000 {
        assert_eq!(table::get(&mut h, &im, t, int(i)).unwrap(), int(i * 2));
    }
    assert_eq!(table::get(&mut h, &im, t, int(1001)).unwrap(), Value::Nil);
    assert_eq!(table::get(&mut h, &im, t, int(0)).unwrap(), Value::Nil);
    assert_eq!(table::get(&mut h, &im, t, int(-5)).unwrap(), Value::Nil);
    h.check().unwrap();
}

#[test]
fn keys_that_wait_in_the_hash_part_move_into_the_array() {
    let ib = image_bytes();
    let im = image(&ib);
    let mut mem = vec![0u8; 16384];
    let mut h = Heap::new(&mut mem).unwrap();
    let (t, tv) = tab(&mut h, &[], 0, 0);
    let roots = [tv];
    for k in [3, 2, 4, 1] {
        table::set(&mut h, &im, &roots, t, int(k), int(k * 10)).unwrap();
    }
    for k in 1..=4 {
        assert_eq!(table::get(&mut h, &im, t, int(k)).unwrap(), int(k * 10));
    }
    assert_eq!(table::len(&mut h, &im, t).unwrap(), 4);
    // a gap in the hash part: border continues counting there
    let (t2, t2v) = tab(&mut h, &[tv], 0, 0);
    let roots = [tv, t2v];
    for k in [1, 2, 3, 4, 5] {
        table::set(&mut h, &im, &roots, t2, int(k), int(k)).unwrap();
    }
    table::set(&mut h, &im, &roots, t2, int(9), int(9)).unwrap();
    assert_eq!(table::len(&mut h, &im, t2).unwrap(), 5);
}

#[test]
fn border_with_nils() {
    let ib = image_bytes();
    let im = image(&ib);
    let mut mem = vec![0u8; 16384];
    let mut h = Heap::new(&mut mem).unwrap();
    let (t, tv) = tab(&mut h, &[], 8, 0);
    let roots = [tv];
    for k in 1..=5 {
        table::set(&mut h, &im, &roots, t, int(k), int(k)).unwrap();
    }
    assert_eq!(table::len(&mut h, &im, t).unwrap(), 5);
    table::set(&mut h, &im, &roots, t, int(5), Value::Nil).unwrap();
    assert_eq!(table::len(&mut h, &im, t).unwrap(), 4);
    table::set(&mut h, &im, &roots, t, int(2), Value::Nil).unwrap();
    let n = table::len(&mut h, &im, t).unwrap();
    // any border is allowed: t[n] ~= nil and t[n + 1] == nil
    let at = |h: &mut Heap, k| table::get(h, &im, t, int(k)).unwrap();
    assert!(n == 0 || at(&mut h, n) != Value::Nil);
    assert_eq!(at(&mut h, n + 1), Value::Nil);
    // a full array part with nothing in the hash part
    let (t2, t2v) = tab(&mut h, &[tv], 4, 0);
    for k in 1..=4 {
        table::set(&mut h, &im, &[tv, t2v], t2, int(k), int(k)).unwrap();
    }
    assert_eq!(table::len(&mut h, &im, t2).unwrap(), 4);
    let (t3, _) = tab(&mut h, &[tv, t2v], 0, 0);
    assert_eq!(table::len(&mut h, &im, t3).unwrap(), 0);
}

#[test]
fn key_kinds() {
    let ib = image_bytes();
    let im = image(&ib);
    let mut mem = vec![0u8; 16384];
    let mut h = Heap::new(&mut mem).unwrap();
    let (t, tv) = tab(&mut h, &[], 0, 0);
    let mut roots = vec![tv];
    let set = |h: &mut Heap, roots: &[Value], k, v| table::set(h, &im, roots, t, k, v);
    set(&mut h, &roots, Value::Float(2.0), int(20)).unwrap();
    set(&mut h, &roots, Value::Float(1.5), int(15)).unwrap();
    set(&mut h, &roots, Value::Bool(true), int(1)).unwrap();
    set(&mut h, &roots, Value::Bool(false), int(0)).unwrap();
    set(&mut h, &roots, Value::KStr(0), int(100)).unwrap();
    set(&mut h, &roots, Value::Func(3), int(7)).unwrap();
    set(&mut h, &roots, Value::Builtin(3), int(8)).unwrap();
    set(&mut h, &roots, tv, int(9)).unwrap();
    let get = |h: &mut Heap, k| table::get(h, &im, t, k).unwrap();
    assert_eq!(get(&mut h, int(2)), int(20));
    assert_eq!(get(&mut h, Value::Float(2.0)), int(20));
    assert_eq!(get(&mut h, Value::Float(1.5)), int(15));
    assert_eq!(get(&mut h, int(1)), Value::Nil);
    assert_eq!(get(&mut h, Value::Bool(true)), int(1));
    assert_eq!(get(&mut h, Value::Bool(false)), int(0));
    assert_eq!(get(&mut h, Value::Func(3)), int(7));
    assert_eq!(get(&mut h, Value::Builtin(3)), int(8));
    assert_eq!(get(&mut h, tv), int(9));
    assert_eq!(get(&mut h, Value::KStr(1)), Value::Nil);
    // a string of the heap with the same bytes as a constant is the same key
    let s = h.new_str(3, &roots).unwrap();
    h.str_write(s, 0, b"abc");
    roots.push(Value::HStr(s));
    assert_eq!(get(&mut h, Value::HStr(s)), int(100));
    let s2 = h.new_str(3, &roots).unwrap();
    h.str_write(s2, 0, b"abd");
    assert_eq!(get(&mut h, Value::HStr(s2)), Value::Nil);
    // and the other way round
    let (t2, t2v) = tab(&mut h, &roots, 0, 0);
    roots.push(t2v);
    table::set(&mut h, &im, &roots, t2, Value::HStr(s), int(5)).unwrap();
    assert_eq!(table::get(&mut h, &im, t2, Value::KStr(0)).unwrap(), int(5));
    // errors
    assert_eq!(table::set(&mut h, &im, &roots, t, Value::Nil, int(1)), Err(Error::TableIndexNil));
    assert_eq!(table::set(&mut h, &im, &roots, t, Value::Float(f32::NAN), int(1)), Err(Error::TableIndexNan));
    assert_eq!(table::get(&mut h, &im, t, Value::Float(f32::NAN)).unwrap(), Value::Nil);
    assert_eq!(table::get(&mut h, &im, t, Value::Nil).unwrap(), Value::Nil);
    // writing nil to a missing key does nothing, also with nil key errors first
    table::set(&mut h, &im, &roots, t, int(77), Value::Nil).unwrap();
    assert_eq!(table::set(&mut h, &im, &roots, t, Value::Nil, Value::Nil), Err(Error::TableIndexNil));
}

#[test]
fn many_string_keys_and_rehash_drops_nils() {
    let ib = image_bytes();
    let im = image(&ib);
    let mut mem = vec![0u8; 131072];
    let mut h = Heap::new(&mut mem).unwrap();
    let (t, tv) = tab(&mut h, &[], 0, 0);
    let mut roots = vec![tv, Value::Nil];
    let mk = |h: &mut Heap, roots: &mut Vec<Value>, n: u32| {
        let s = h.new_str(8, roots).unwrap();
        h.str_write(s, 0, format!("k{:07}", n).as_bytes());
        roots[1] = Value::HStr(s);
        Value::HStr(s)
    };
    for n in 0..1500 {
        let k = mk(&mut h, &mut roots, n);
        table::set(&mut h, &im, &roots, t, k, int(n as i32)).unwrap();
    }
    for n in 0..1500 {
        let k = mk(&mut h, &mut roots, n);
        assert_eq!(table::get(&mut h, &im, t, k).unwrap(), int(n as i32));
    }
    // delete all, then add others: the table must not fill up with dead keys
    for n in 0..1500 {
        let k = mk(&mut h, &mut roots, n);
        table::set(&mut h, &im, &roots, t, k, Value::Nil).unwrap();
    }
    assert_eq!(table::next(&h, t, 0).unwrap(), None);
    for round in 0..10 {
        for n in 0..1500 {
            let k = mk(&mut h, &mut roots, 10_000 * (round + 1) + n);
            table::set(&mut h, &im, &roots, t, k, int(1)).unwrap();
        }
        for n in 0..1500 {
            let k = mk(&mut h, &mut roots, 10_000 * (round + 1) + n);
            table::set(&mut h, &im, &roots, t, k, Value::Nil).unwrap();
        }
    }
    h.check().unwrap();
    let before = h.used();
    h.collect(&[tv]).unwrap();
    assert!(h.used() < before);
    assert_eq!(table::next(&h, t, 0).unwrap(), None);
}

#[test]
fn next_order_is_array_then_hash() {
    let ib = image_bytes();
    let im = image(&ib);
    let mut mem = vec![0u8; 16384];
    let mut h = Heap::new(&mut mem).unwrap();
    let (t, tv) = tab(&mut h, &[], 0, 0);
    let roots = [tv];
    for k in 1..=5 {
        table::set(&mut h, &im, &roots, t, int(k), int(k * 10)).unwrap();
    }
    table::set(&mut h, &im, &roots, t, Value::KStr(0), int(1)).unwrap();
    table::set(&mut h, &im, &roots, t, Value::KStr(1), int(2)).unwrap();
    table::set(&mut h, &im, &roots, t, int(100), int(3)).unwrap();
    let mut keys = vec![];
    let mut pos = 0;
    while let Some((p, k, v)) = table::next(&h, t, pos).unwrap() {
        assert_ne!(v, Value::Nil);
        keys.push(k);
        pos = p;
    }
    assert_eq!(&keys[..5], &[int(1), int(2), int(3), int(4), int(5)]);
    assert_eq!(keys.len(), 8);
    assert!(keys.contains(&Value::KStr(0)) && keys.contains(&Value::KStr(1)) && keys.contains(&int(100)));
    // setting existing fields to nil during the traversal is allowed
    let mut count = 0;
    let mut pos = 0;
    while let Some((p, k, _)) = table::next(&h, t, pos).unwrap() {
        table::set(&mut h, &im, &roots, t, k, Value::Nil).unwrap();
        count += 1;
        pos = p;
    }
    assert_eq!(count, 8);
    assert_eq!(table::next(&h, t, 0).unwrap(), None);
}

#[test]
fn collector_keeps_live_data_and_frees_dead() {
    let ib = image_bytes();
    let im = image(&ib);
    let mut mem = vec![0u8; 65536];
    let mut h = Heap::new(&mut mem).unwrap();
    let mut roots = vec![Value::Nil; 60];
    for n in 0..20000u32 {
        let t = table::new(&mut h, &roots, 3, 0).unwrap();
        roots[50] = Value::Table(t);
        let s = h.new_str(20, &roots).unwrap();
        h.str_write(s, 0, format!("{:020}", n).as_bytes());
        roots[51] = Value::HStr(s);
        table::set(&mut h, &im, &roots, t, int(1), Value::HStr(s)).unwrap();
        table::set(&mut h, &im, &roots, t, int(2), int(n as i32)).unwrap();
        table::set(&mut h, &im, &roots, t, Value::KStr(0), int(1)).unwrap();
        if n % 7 == 0 {
            roots[(n / 7) as usize % 50] = Value::Table(t);
        }
        if n % 1000 == 0 {
            h.check().unwrap();
        }
    }
    let mut live = 0;
    for r in roots.iter().take(50) {
        let Value::Table(t) = *r else { continue };
        live += 1;
        let n = match table::get(&mut h, &im, t, int(2)).unwrap() {
            Value::Int(n) => n,
            other => panic!("{:?}", other),
        };
        let Value::HStr(s) = table::get(&mut h, &im, t, int(1)).unwrap() else { panic!() };
        assert_eq!(h.str_bytes(s).unwrap(), format!("{:020}", n).as_bytes());
        assert_eq!(table::get(&mut h, &im, t, Value::KStr(0)).unwrap(), int(1));
    }
    assert_eq!(live, 50);
    let before = h.used();
    roots.clear();
    h.collect(&roots).unwrap();
    assert!(h.used() < before);
    assert_eq!(h.used(), 0);
    h.check().unwrap();
}

#[test]
fn collector_overflowing_the_work_list() {
    let ib = image_bytes();
    let im = image(&ib);
    let mut mem = vec![0u8; 131072];
    let mut h = Heap::new(&mut mem).unwrap();
    let (root, rv) = tab(&mut h, &[], 300, 0);
    let mut roots = vec![rv, Value::Nil];
    for k in 1..=300 {
        // garbage between the live tables
        let _ = tab(&mut h, &roots, 2, 0);
        let (c, cv) = tab(&mut h, &roots, 1, 0);
        roots[1] = cv;
        table::set(&mut h, &im, &roots, root, int(k), cv).unwrap();
        let (g, gv) = tab(&mut h, &roots, 0, 1);
        roots[1] = gv;
        table::set(&mut h, &im, &roots, c, int(1), gv).unwrap();
        table::set(&mut h, &im, &roots, g, Value::KStr(1), int(k * 3)).unwrap();
    }
    h.check().unwrap();
    let before = h.used();
    roots.truncate(1);
    h.collect(&roots).unwrap();
    assert!(h.used() < before);
    h.check().unwrap();
    for k in 1..=300 {
        let Value::Table(c) = table::get(&mut h, &im, root, int(k)).unwrap() else { panic!() };
        let Value::Table(g) = table::get(&mut h, &im, c, int(1)).unwrap() else { panic!() };
        assert_eq!(table::get(&mut h, &im, g, Value::KStr(1)).unwrap(), int(k * 3));
    }
    // a second collection changes nothing
    let used = h.used();
    h.collect(&roots).unwrap();
    assert_eq!(h.used(), used);
}

#[test]
fn deep_chain_and_cycles() {
    let ib = image_bytes();
    let im = image(&ib);
    let mut mem = vec![0u8; 131072];
    let mut h = Heap::new(&mut mem).unwrap();
    // a chain of 2000 tables, newest first: no recursion in the collector
    let mut roots = vec![Value::Nil];
    for n in 0..2000 {
        let (t, tv) = tab(&mut h, &roots, 1, 0);
        table::set(&mut h, &im, &[tv, roots[0]], t, int(1), roots[0]).unwrap();
        let _ = n;
        roots[0] = tv;
    }
    h.collect(&roots).unwrap();
    let mut n = 0;
    let mut cur = roots[0];
    while let Value::Table(t) = cur {
        n += 1;
        cur = table::get(&mut h, &im, t, int(1)).unwrap();
    }
    assert_eq!(n, 2000);
    // a cycle: t[1] = t
    let (t, tv) = tab(&mut h, &[], 1, 0);
    table::set(&mut h, &im, &[tv], t, int(1), tv).unwrap();
    h.collect(&[tv]).unwrap();
    assert_eq!(table::get(&mut h, &im, t, int(1)).unwrap(), tv);
    h.collect(&[]).unwrap();
    assert_eq!(table::get(&mut h, &im, t, int(1)), Err(Error::BadRef));
}

#[test]
fn wrong_kind_and_stale_handles_give_bad_ref() {
    let ib = image_bytes();
    let im = image(&ib);
    let mut mem = vec![0u8; 8192];
    let mut h = Heap::new(&mut mem).unwrap();
    let s = h.new_str(4, &[]).unwrap();
    assert_eq!(table::get(&mut h, &im, s, int(1)), Err(Error::BadRef));
    assert_eq!(table::set(&mut h, &im, &[], s, int(1), int(1)), Err(Error::BadRef));
    assert_eq!(table::len(&mut h, &im, s), Err(Error::BadRef));
    assert!(table::next(&h, s, 0).is_err());
    assert_eq!(h.obj(60000, K_TABLE), Err(Error::BadRef));
    assert_eq!(h.obj(3, K_TABLE), Err(Error::BadRef));
    // a table value in a root that points at a string
    assert_eq!(h.collect(&[Value::Table(s)]), Err(Error::BadRef));
    assert_eq!(h.collect(&[Value::HStr(999)]), Err(Error::BadRef));
    // a freed handle is reused
    h.collect(&[]).unwrap();
    let (t, _) = tab(&mut h, &[], 0, 0);
    assert_eq!(t, s);
    assert_eq!(h.str_bytes(s), None);
}

#[test]
fn heap_full_and_recovery() {
    let mut mem = vec![0u8; 2048];
    let mut h = Heap::new(&mut mem).unwrap();
    let mut roots = vec![];
    let mut n = 0;
    loop {
        match table::new(&mut h, &roots, 2, 0) {
            Ok(t) => {
                roots.push(Value::Table(t));
                n += 1;
            }
            Err(e) => {
                assert_eq!(e, Error::HeapFull);
                break;
            }
        }
    }
    assert!(n > 10);
    h.check().unwrap();
    // free half of them: allocation works again
    roots.truncate(n / 2);
    assert!(table::new(&mut h, &roots, 2, 0).is_ok());
    // a string longer than 65535 is refused by length
    let mut big = vec![0u8; 200_000];
    let mut h2 = Heap::new(&mut big).unwrap();
    assert_eq!(h2.new_str(70_000, &[]), Err(Error::StrTooLong));
    assert!(h2.new_str(65_535, &[]).is_ok());
}

#[test]
fn handles_run_out_before_bytes() {
    // 4096 bytes give about 200 handles; zero length strings are 16 bytes each
    let mut mem = vec![0u8; 4096];
    let mut h = Heap::new(&mut mem).unwrap();
    let mut roots = vec![];
    while let Ok(s) = h.new_str(0, &roots) {
        roots.push(Value::HStr(s));
        assert!(roots.len() < 1000);
    }
    assert!(roots.len() > 100);
    h.check().unwrap();
}

#[test]
fn array_growth_in_a_tight_heap() {
    let ib = image_bytes();
    let im = image(&ib);
    let mut mem = vec![0u8; 131_072];
    let mut h = Heap::new(&mut mem).unwrap();
    let (t, tv) = tab(&mut h, &[], 0, 0);
    for k in 1..=6000 {
        table::set(&mut h, &im, &[tv], t, int(k), int(k)).unwrap();
    }
    assert_eq!(table::len(&mut h, &im, t).unwrap(), 6000);
    assert_eq!(table::get(&mut h, &im, t, int(5999)).unwrap(), int(5999));
    h.check().unwrap();
}
