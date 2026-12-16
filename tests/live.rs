// live tables (docs/design.md, 12): field reads and writes call the host at once
use lua32::compile;
use lua32::*;

/// live table 0 is `pin` (named fields in a list), live table 1 is `arr` (arr[i] = i * 10 up to 3)
#[derive(Default)]
struct LH {
    fields: Vec<(String, Value)>,
    log: Vec<String>,
    out: Vec<String>,
}

impl LH {
    fn key(cx: &Ctx, k: Value) -> String {
        match k {
            Value::Int(i) => format!("#{}", i),
            k => String::from_utf8_lossy(cx.bytes(k).unwrap_or(b"?")).to_string(),
        }
    }
}

impl Host for LH {
    fn lookup(&self, name: &[u8]) -> Option<u16> {
        (name == b"print").then_some(0)
    }
    fn global_name(&self, i: usize) -> Option<&[u8]> {
        (i == 0).then_some(&b"print"[..])
    }
    fn global_live(&self, i: usize) -> Option<(&[u8], u16)> {
        match i {
            0 => Some((&b"pin"[..], 0)),
            1 => Some((&b"arr"[..], 1)),
            _ => None,
        }
    }
    fn live_get(&mut self, id: u16, key: Value, cx: &mut Ctx) -> Result<Value, Error> {
        let k = LH::key(cx, key);
        self.log.push(format!("get {} {}", id, k));
        if id == 1 {
            return Ok(match key {
                Value::Int(i) if (1..=3).contains(&i) => Value::Int(i * 10),
                _ => Value::Nil,
            });
        }
        if k == "name" {
            return cx.str_from(b"live-name");
        }
        if k == "bad" {
            return Err(Error::NoField);
        }
        Ok(self.fields.iter().find(|f| f.0 == k).map_or(Value::Nil, |f| f.1))
    }
    fn live_set(&mut self, id: u16, key: Value, val: Value, cx: &mut Ctx) -> Result<(), Error> {
        let k = LH::key(cx, key);
        let shown = match cx.bytes(val) {
            Some(b) => String::from_utf8_lossy(b).to_string(),
            None => format!("{:?}", val),
        };
        self.log.push(format!("set {} {} {}", id, k, shown));
        if k == "bad" {
            return Err(Error::PinMode);
        }
        self.fields.retain(|f| f.0 != k);
        if !val.is_nil() {
            self.fields.push((k, val));
        }
        Ok(())
    }
    fn call(&mut self, _id: u16, cx: &mut Ctx) -> Result<(), Error> {
        let mut line = String::new();
        for i in 0..cx.nargs() {
            let v = cx.arg(i);
            if i > 0 {
                line.push('\t');
            }
            match cx.bytes(v) {
                Some(b) => line.push_str(&String::from_utf8_lossy(b)),
                None => {
                    let mut buf = [0u8; num::NUM_BUF];
                    let n = builtins::text_of(v, &mut buf);
                    line.push_str(&String::from_utf8_lossy(&buf[..n]));
                }
            }
        }
        self.out.push(line);
        Ok(())
    }
}

fn run(src: &str) -> (LH, Result<(), String>) {
    let mut work = vec![0u8; 64 * 1024];
    let mut img = vec![0u8; 64 * 1024];
    let n = compile(src.as_bytes(), b"t.lua", &mut work, &mut img).expect("compile");
    let mut stack = vec![Value::Nil; 512];
    let mut frames = vec![Frame::EMPTY; 32];
    let mut heap = vec![0u8; 16384];
    let mem = Mem { stack: &mut stack, frames: &mut frames, heap: &mut heap };
    let lim = Limits { steps: 100_000, depth: 30, str_max: 1000 };
    let mut h = LH::default();
    let mut vm = Vm::new(&img[..n], mem, lim, &h).expect("load");
    let r = vm.start(&mut h).map(|_| ()).map_err(|f| {
        let line = vm.locate(&f).map_or(0, |l| l.1);
        format!("{}:{}", f.code.code(), line)
    });
    (h, r)
}

#[test]
fn field_reads_and_writes_call_the_host_at_once() {
    let (h, r) = run("pin.x = 5\npin.y = 'hi'\nprint(pin.x, pin.y, pin.z)\npin['x'] = nil\nprint(pin.x)");
    assert_eq!(r, Ok(()));
    assert_eq!(h.out, vec!["5\thi\tnil", "nil"]);
    assert_eq!(h.log[0], "set 0 x Int(5)");
    assert_eq!(h.log[1], "set 0 y hi");
    assert_eq!(h.log[2], "get 0 x");
}

#[test]
fn gettable_settable_with_computed_keys_and_self() {
    let src = "local k = 'a' .. 'b'\npin[k] = 7\nprint(pin[k], pin.ab)\nprint(pin:name())";
    let (h, r) = run(src);
    // pin:name() is SELF: it reads field name (a string) and then calls it, which is not a function
    assert_eq!(r, Err("call:4".to_string()));
    assert_eq!(h.out, vec!["7\t7"]);
    assert!(h.log.contains(&"get 0 name".to_string()));
}

#[test]
fn string_results_and_errors_of_the_host() {
    let (h, r) = run("print(pin.name)");
    assert_eq!(r, Ok(()));
    assert_eq!(h.out, vec!["live-name"]);
    let (_, r) = run("local a = 1\npin.bad = 3");
    assert_eq!(r, Err("pin_mode:2".to_string()));
    let (_, r) = run("local a = pin.bad");
    assert_eq!(r, Err("no_field:1".to_string()));
}

#[test]
fn type_and_tostring_of_a_live_table() {
    let (h, r) = run("print(type(pin), type(arr), tostring(pin), tostring(arr), pin == pin, pin == arr)");
    assert_eq!(r, Ok(()));
    assert_eq!(h.out, vec!["table\ttable\tlive: 0\tlive: 1\ttrue\tfalse"]);
}

#[test]
fn length_pairs_and_ipairs() {
    let src = "print(#pin, #arr)\nlocal n = 0\nfor k, v in pairs(arr) do n = n + 1 end\nprint(n)\n\
               for i, v in ipairs(arr) do print(i, v) end";
    let (h, r) = run(src);
    assert_eq!(r, Ok(()));
    assert_eq!(h.out, vec!["0\t0", "0", "1\t10", "2\t20", "3\t30"]);
}

#[test]
fn live_table_as_a_key_and_in_globals() {
    let (h, r) = run("local t = {}\nt[pin] = 1\nt[arr] = 2\nprint(t[pin], t[arr])\nprint(_G.pin == pin)\npin = 3\nprint(pin)");
    assert_eq!(r, Ok(()));
    assert_eq!(h.out, vec!["1\t2", "true", "3"]);
}

#[test]
fn live_values_cannot_be_called_or_concatenated() {
    assert_eq!(run("pin()").1, Err("call:1".to_string()));
    assert_eq!(run("local s = pin .. 'x'").1, Err("concat:1".to_string()));
    assert_eq!(run("local a = pin + 1").1, Err("arith:1".to_string()));
}
