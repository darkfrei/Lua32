// the console on the pc model: cartridges are driven tick by tick (docs/design.md, 12)
use lua32::console::pc::{free_pin_names, Bufs, Cart, ModelBoard};
use lua32::console::pins::{self, Key, KEYS, NPINS, PINS};
use lua32::console::settings::Settings;
use lua32::console::text::{TextScreen, COLS, ROWS};
use lua32::console::{Console, PinMode, Ticker};

type Con = Console<ModelBoard>;

fn with_settings<R>(s: Settings, src: &str, f: impl FnOnce(&mut Con, &mut Cart) -> R) -> R {
    let mut con = Console::new(ModelBoard::new(), s);
    let mut bufs = Bufs::new(48);
    match Cart::start(&mut bufs, &mut con, src.as_bytes(), "main.lua") {
        Ok(mut cart) => f(&mut con, &mut cart),
        Err(e) => panic!("start failed: {}", e),
    }
}

fn with_cart<R>(src: &str, f: impl FnOnce(&mut Con, &mut Cart) -> R) -> R {
    with_settings(Settings::DEFAULT, src, f)
}

/// 20 ms pass, one tick
fn step(con: &mut Con, cart: &mut Cart) -> Result<(), String> {
    con.board.now_ms += 20;
    cart.tick(con, 0.02)
}

fn printed(con: &Con) -> String {
    String::from_utf8_lossy(&con.board.printed).to_string()
}

fn start_error(s: Settings, src: &str) -> String {
    let mut con = Console::new(ModelBoard::new(), s);
    let mut bufs = Bufs::new(48);
    match Cart::start(&mut bufs, &mut con, src.as_bytes(), "main.lua") {
        Ok(_) => panic!("expected an error"),
        Err(e) => e,
    }
}

fn tick_error(s: Settings, src: &str) -> String {
    with_settings(s, src, |con, cart| match step(con, cart) {
        Ok(()) => panic!("expected an error"),
        Err(e) => e,
    })
}

fn no_serial() -> Settings {
    Settings { serial: false, ..Settings::DEFAULT }
}

// pins and the text screen

#[test]
fn pin_table_is_consistent() {
    assert_eq!(PINS.len(), NPINS);
    assert_eq!(PINS[pins::LED].name, "PC13");
    assert_eq!(PINS[pins::STICK_X].name, "PA1");
    assert_eq!(PINS[pins::STICK_Y].name, "PA2");
    for (i, p) in PINS.iter().enumerate() {
        assert_eq!(pins::find(p.name.as_bytes()), Some(i), "{}", p.name);
    }
    for k in KEYS {
        assert_eq!(KEYS[k.index()], k);
        assert_eq!(PINS[pins::key_pin(k)].usage, pins::Use::Key(k));
    }
}

#[test]
fn free_pins_follow_the_serial_setting() {
    let mut con = Console::model();
    assert_eq!(free_pin_names(&con), vec!["PC13"]);
    con.reset(no_serial());
    assert_eq!(free_pin_names(&con), vec!["PA9", "PA10", "PC13"]);
}

fn shown(t: &TextScreen) -> Vec<String> {
    (0..t.rows()).map(|i| String::from_utf8_lossy(t.line(i).0).to_string()).collect()
}

#[test]
fn text_screen_lines_wrap_and_scroll() {
    let mut t = TextScreen::new();
    t.write(b"hello\nworld");
    assert_eq!(shown(&t), vec!["hello", "world"]);
    let mut t = TextScreen::new();
    t.write(&[b'x'; COLS + 3]);
    assert_eq!(shown(&t), vec!["x".repeat(COLS), "xxx".to_string()]);
    let mut t = TextScreen::new();
    for i in 0..100 {
        t.write(format!("line {}\n", i).as_bytes());
    }
    assert_eq!(t.rows(), ROWS);
    assert_eq!(shown(&t)[0], "line 69");
    assert_eq!(shown(&t)[ROWS - 2], "line 99");
    let mut t = TextScreen::new();
    t.write(b"a\x01b\tc\xffd\n");
    t.err = true;
    t.write(b"bad\n");
    t.err = false;
    t.write(b"ok");
    assert_eq!(shown(&t), vec!["a?b c?d", "bad", "ok"]);
    assert!(t.line(1).1 && !t.line(2).1 && !t.line(0).1);
}

// the cartridges

#[test]
fn led_blinker() {
    let src = "local on = false\nfunction init() mode.PC13 = 'out' end\n\
               function tick(dt) on = not on; gpio.PC13 = on and 0 or 1 end";
    with_cart(src, |con, cart| {
        let mut lit = Vec::new();
        for _ in 0..6 {
            step(con, cart).unwrap();
            lit.push(con.board.led_on());
        }
        assert_eq!(lit, vec![true, false, true, false, true, false]);
        assert_eq!(con.board.modes[pins::LED], PinMode::Out);
    });
}

#[test]
fn counter_with_btnp_counts_one_per_press() {
    let src = "local n = 0\nfunction tick(dt)\n  if btnp.a then n = n + 1 print('n', n) end\n  if btn.b then print('b held') end\nend";
    with_cart(src, |con, cart| {
        step(con, cart).unwrap();
        con.board.set_key(Key::A, true);
        for _ in 0..3 {
            step(con, cart).unwrap();
        }
        con.board.set_key(Key::A, false);
        step(con, cart).unwrap();
        con.board.set_key(Key::A, true);
        step(con, cart).unwrap();
        con.board.set_key(Key::B, true);
        step(con, cart).unwrap();
        assert_eq!(printed(con), "n\t1\nn\t2\nb held\n");
    });
}

#[test]
fn a_key_held_at_the_start_is_not_a_press() {
    let mut con = Console::model();
    con.board.set_key(Key::A, true);
    let mut bufs = Bufs::new(48);
    let src = "function tick() print(btnp.a, btn.a) end";
    let mut cart = Cart::start(&mut bufs, &mut con, src.as_bytes(), "main.lua").unwrap();
    step(&mut con, &mut cart).unwrap();
    assert_eq!(printed(&con), "false\ttrue\n");
}

#[test]
fn key0_is_start_and_menu_is_not_in_lua() {
    with_cart("function tick() print(btn.key0, btn.start, btnp.key0) end", |con, cart| {
        step(con, cart).unwrap();
        con.board.set_key(Key::Start, true);
        step(con, cart).unwrap();
        assert_eq!(printed(con), "false\tfalse\tfalse\ntrue\ttrue\ttrue\n");
    });
    let e = tick_error(Settings::DEFAULT, "function tick() local x = btn.menu end");
    assert!(e.starts_with("main.lua:1: no_field"), "{}", e);
    with_cart("function tick() end", |con, cart| {
        step(con, cart).unwrap();
        assert!(!con.menu_pressed());
        con.board.set_key(Key::Menu, true);
        step(con, cart).unwrap();
        assert!(con.menu_pressed());
        step(con, cart).unwrap();
        assert!(!con.menu_pressed());
    });
}

#[test]
fn joystick_moves_a_dot() {
    let src = "local x = 0\nfunction tick(dt)\n  x = x + stick.x * 10\n  print(stick.x, stick.y, x)\nend";
    with_cart(src, |con, cart| {
        step(con, cart).unwrap();
        con.board.set_stick(1.0, -1.0);
        step(con, cart).unwrap();
        con.board.set_stick(0.0, 0.0);
        step(con, cart).unwrap();
        assert_eq!(printed(con), "0.0\t0.0\t0.0\n1.0\t-1.0\t10.0\n0.0\t0.0\t10.0\n");
    });
}

#[test]
fn joystick_dead_zone_and_centre() {
    let src = "function tick() print(stick.x) end";
    // the centre is read at the start: a stick that rests off centre reads 0
    let mut con = Console::model();
    con.board.adc[pins::STICK_X] = 2300;
    let mut bufs = Bufs::new(48);
    let mut cart = Cart::start(&mut bufs, &mut con, src.as_bytes(), "main.lua").unwrap();
    step(&mut con, &mut cart).unwrap();
    assert_eq!(con.stick().0, 0.0);
    // inside the dead zone (8 percent of 1795 is 143) nothing, outside it grows from 0
    con.board.adc[pins::STICK_X] = 2300 + 100;
    step(&mut con, &mut cart).unwrap();
    assert_eq!(con.stick().0, 0.0);
    con.board.adc[pins::STICK_X] = 2300 + 143 + 825;
    step(&mut con, &mut cart).unwrap();
    let x = con.stick().0;
    assert!((x - 0.5).abs() < 0.01, "{}", x);
    con.board.adc[pins::STICK_X] = 4095;
    step(&mut con, &mut cart).unwrap();
    assert_eq!(con.stick().0, 1.0);
    con.board.adc[pins::STICK_X] = 0;
    step(&mut con, &mut cart).unwrap();
    assert_eq!(con.stick().0, -1.0);
}

#[test]
fn encoder_count_and_delta() {
    let src = "function tick() print(enc.count, enc.delta) end";
    with_cart(src, |con, cart| {
        step(con, cart).unwrap();
        con.board.enc += 3;
        step(con, cart).unwrap();
        con.board.enc -= 1;
        step(con, cart).unwrap();
        step(con, cart).unwrap();
        assert_eq!(printed(con), "0\t0\n3\t3\n2\t-1\n2\t0\n");
    });
    let s = Settings { enc_dir: -1, ..Settings::DEFAULT };
    with_settings(s, src, |con, cart| {
        step(con, cart).unwrap();
        con.board.enc = 4;
        step(con, cart).unwrap();
        assert_eq!(con.enc(), (-4, -4));
    });
}

#[test]
fn encoder_wraps_around_without_a_jump() {
    with_cart("function tick() end", |con, cart| {
        con.board.enc = i32::MAX - 1;
        step(con, cart).unwrap();
        con.board.enc = con.board.enc.wrapping_add(4);
        step(con, cart).unwrap();
        assert_eq!(con.enc().1, 4);
    });
}

#[test]
fn adc_reads_the_joystick_axes_only() {
    let src = "function tick() print(adc.PA1, adc.PA2) end";
    with_cart(src, |con, cart| {
        con.board.adc[pins::STICK_X] = 1234;
        step(con, cart).unwrap();
        assert_eq!(printed(con), "1234\t2048\n");
    });
    // PA0 is the menu key: busy
    let e = tick_error(Settings::DEFAULT, "function tick() local v = adc.PA0 end");
    assert!(e.starts_with("main.lua:1: pin_busy"), "{}", e);
}

#[test]
fn analog_mode_needs_an_adc_pin() {
    let e = start_error(Settings::DEFAULT, "mode.PC13 = 'analog'");
    assert!(e.starts_with("main.lua:1: pin_mode"), "{}", e);
    let e = start_error(Settings::DEFAULT, "local v = adc.PC13");
    assert!(e.starts_with("main.lua:1: pin_mode"), "{}", e);
}

#[test]
fn pwm_write_and_frequency() {
    let src = "function init()\n  mode.PA9 = 'pwm'\n  pwm.freq = 20000\nend\nfunction tick()\n  pwm.PA9 = 0.25\n  print(pwm.PA9, pwm.freq, mode.PA9)\nend";
    with_settings(no_serial(), src, |con, cart| {
        step(con, cart).unwrap();
        let pin = ModelBoard::pin("PA9");
        assert_eq!(con.board.duty[pin], 0.25);
        assert_eq!(con.board.pwm_hz, 20000);
        assert_eq!(con.board.modes[pin], PinMode::Pwm);
        assert_eq!(printed(con), "0.25\t20000\tpwm\n");
    });
    // the duty is clamped to 0..1
    let src = "mode.PA9 = 'pwm'\npwm.PA9 = 7";
    with_settings(no_serial(), src, |con, _| assert_eq!(con.board.duty[ModelBoard::pin("PA9")], 1.0));
    // not in pwm mode, or no timer on the pin
    let e = start_error(no_serial(), "pwm.PA9 = 0.5");
    assert!(e.starts_with("main.lua:1: pin_mode"), "{}", e);
    let e = start_error(Settings::DEFAULT, "mode.PC13 = 'pwm'");
    assert!(e.starts_with("main.lua:1: pin_mode"), "{}", e);
    let e = start_error(no_serial(), "pwm.freq = 0");
    assert!(e.starts_with("main.lua:1: args"), "{}", e);
}

#[test]
fn busy_pins_and_wrong_modes() {
    for src in [
        "gpio.PA4 = 1",
        "local x = gpio.PA5",
        "mode.PA5 = 'out'",
        "mode.PB13 = 'in'",
        "local m = mode.PA8",
        "pwm.PA7 = 1",
        "gpio.PA13 = 1",
        "mode.PA9 = 'out'",
    ] {
        let e = start_error(Settings::DEFAULT, src);
        assert!(e.starts_with("main.lua:1: pin_busy"), "{} -> {}", src, e);
    }
    let e = start_error(Settings::DEFAULT, "gpio.PC13 = 1");
    assert!(e.starts_with("main.lua:1: pin_mode"), "{}", e);
    let e = start_error(Settings::DEFAULT, "mode.PC13 = 'sideways'");
    assert!(e.starts_with("main.lua:1: args"), "{}", e);
    let e = start_error(Settings::DEFAULT, "local x = gpio.PZ9");
    assert!(e.starts_with("main.lua:1: no_field"), "{}", e);
    let e = start_error(Settings::DEFAULT, "btn.a = 1");
    assert!(e.starts_with("main.lua:1: no_field"), "{}", e);
    // with the serial console off PA9 is free
    with_settings(no_serial(), "mode.PA9 = 'out'\ngpio.PA9 = 1", |con, _| assert!(con.board.latch[ModelBoard::pin("PA9")]));
}

#[test]
fn gpio_reads_inputs_and_the_latch() {
    let src = "mode.PC13 = 'in_pullup'\nprint(gpio.PC13, mode.PC13)\nmode.PC13 = 'out'\ngpio.PC13 = true\nprint(gpio.PC13)\ngpio.PC13 = 0\nprint(gpio.PC13)";
    with_cart(src, |con, _| assert_eq!(printed(con), "0\tin_pullup\n1\n0\n"));
    let mut con = Console::model();
    con.board.input[pins::LED] = true;
    let mut bufs = Bufs::new(48);
    let src = "mode.PC13 = 'in'\nprint(gpio.PC13)";
    Cart::start(&mut bufs, &mut con, src.as_bytes(), "main.lua").unwrap();
    assert_eq!(printed(&con), "1\n");
}

#[test]
fn time_and_print() {
    let src = "local t0 = time.ms()\nfunction tick() print(time.ms() - t0, type(time), tostring(btn)) end";
    with_cart(src, |con, cart| {
        con.board.now_ms = 1000;
        step(con, cart).unwrap();
        step(con, cart).unwrap();
        assert_eq!(printed(con), "1020\ttable\tlive: 4\n1040\ttable\tlive: 4\n");
    });
    with_cart("print(1, 'a', nil, true, 2.5, {} == nil)\nprint()\nprint(('x'):rep(3))", |con, _| {
        assert_eq!(printed(con), "1\ta\tnil\ttrue\t2.5\tfalse\n\nxxx\n");
        assert_eq!(con.board.screen.line(0).0, b"1\ta\tnil\ttrue\t2.5\tfalse".iter().map(|&b| if b == b'\t' { b' ' } else { b }).collect::<Vec<u8>>());
    });
}

#[test]
fn live_tables_are_in_g_and_do_not_iterate() {
    let src = "local n = 0\nfor k, v in pairs(gpio) do n = n + 1 end\nprint(n, #btn, _G.gpio == gpio, _G.print == print)";
    with_cart(src, |con, _| assert_eq!(printed(con), "0\t0\ttrue\ttrue\n"));
}

#[test]
fn missing_init_and_tick_are_fine() {
    with_cart("local x = 1", |con, cart| {
        step(con, cart).unwrap();
        step(con, cart).unwrap();
    });
}

#[test]
fn errors_name_file_and_line() {
    let e = tick_error(Settings::DEFAULT, "local n = 0\nfunction tick()\n  n = n + nil\nend");
    assert!(e.starts_with("main.lua:3: arith"), "{}", e);
    let e = tick_error(Settings::DEFAULT, "function tick()\n  undefined_function()\nend");
    assert!(e.starts_with("main.lua:2: call"), "{}", e);
    assert!(e.contains("(global 'undefined_function')"), "{}", e);
    let e = start_error(Settings::DEFAULT, "print('a'\n");
    assert!(e.starts_with("main.lua:"), "{}", e);
    let e = start_error(Settings::DEFAULT, "function init()\n  error('boom')\nend");
    assert!(e.starts_with("main.lua:2: user") && e.contains("(boom)"), "{}", e);
}

#[test]
fn the_step_budget_is_per_tick() {
    let s = Settings { steps: 5000, ..Settings::DEFAULT };
    let src = "local n = 0\nfunction tick()\n  if n < 5 then n = n + 1 else while true do end end\nend";
    with_settings(s, src, |con, cart| {
        for _ in 0..5 {
            step(con, cart).unwrap();
        }
        let e = step(con, cart).unwrap_err();
        assert!(e.starts_with("main.lua:3: steps"), "{}", e);
    });
}

#[test]
fn many_ticks_do_not_leak_heap() {
    let src = "local t = {}\nfunction tick(dt)\n  t = {}\n  for i = 1, 20 do t[i] = 'v' .. i .. tostring(btn.a) end\nend";
    with_cart(src, |con, cart| {
        for _ in 0..3000 {
            step(con, cart).unwrap();
        }
        cart.vm.collect().unwrap();
        assert!(cart.vm.heap_used() < 2_000, "{}", cart.vm.heap_used());
    });
}

#[test]
fn dt_is_a_float_and_ticker_runs_at_the_rate() {
    with_cart("function tick(dt) print(dt, math.type(dt)) end", |con, cart| {
        cart.tick(con, 0.02).unwrap();
        assert_eq!(printed(con), "0.02\tfloat\n");
    });
    let mut t = Ticker::new(50, 1000);
    assert_eq!(t.dt(), 0.02);
    let mut total = 0;
    for ms in 1..=1000 {
        total += t.due(1000 + ms);
    }
    assert_eq!(total, 50);
    // a long pause: at most 5 ticks at once, then back to normal
    assert_eq!(t.due(60_000), 5);
    assert_eq!(t.due(60_020), 1);
    assert_eq!(t.due(60_020), 0);
    let mut t = Ticker::new(30, 0);
    let n: u32 = (1..=1000).map(|ms| t.due(ms)).sum();
    assert_eq!(n, 30);
}

#[test]
fn reset_forgets_the_cartridge_state() {
    let mut con = Console::model();
    let mut bufs = Bufs::new(48);
    let src = "mode.PC13 = 'out'\ngpio.PC13 = 0";
    Cart::start(&mut bufs, &mut con, src.as_bytes(), "main.lua").unwrap();
    assert_eq!(con.mode_of(pins::LED), PinMode::Out);
    con.reset(Settings::DEFAULT);
    con.board.reset_pins();
    assert_eq!(con.mode_of(pins::LED), PinMode::In);
    assert!(!con.board.led_on());
}

// settings.lua through the translator

fn read(src: &str) -> (Settings, String) {
    let mut mem = vec![0u8; 16384];
    let (s, m) = lua32::console::settings::load(src.as_bytes(), &mut mem);
    (s, String::from_utf8_lossy(m.bytes()).to_string())
}

#[test]
fn settings_defaults_for_an_empty_table() {
    let (s, m) = read("return {}");
    assert_eq!((s, m.as_str()), (Settings::DEFAULT, ""));
}

#[test]
fn settings_every_field() {
    let src = "return {\n rotation = 90, brightness = 0.5, volume = 1, autostart = 'demo',\n stick_dead = 0.2, enc_dir = -1, serial = false,\n heap_kb = 32, steps = 50000, rate = 30,\n}";
    let (s, m) = read(src);
    assert_eq!(m, "");
    assert_eq!(s.rotation, 90);
    assert_eq!(s.brightness, 0.5);
    assert_eq!(s.volume, 1.0);
    assert_eq!(s.autostart.bytes(), b"demo");
    assert_eq!(s.stick_dead, 0.2);
    assert_eq!(s.enc_dir, -1);
    assert!(!s.serial);
    assert_eq!((s.heap_kb, s.steps, s.rate), (32, 50000, 30));
}

#[test]
fn settings_may_compute_and_use_comments() {
    let (s, m) = read("-- my card\nlocal d = 0.1\nreturn { stick_dead = d * 2, autostart = nil, steps = 10 * 1000 }");
    assert_eq!(m, "");
    assert_eq!(s.stick_dead, 0.2);
    assert_eq!(s.steps, 10_000);
    assert!(s.autostart.is_none());
}

#[test]
fn settings_broken_file_gives_defaults_and_a_message_with_the_line() {
    let (s, m) = read("return {\n  rotation = 90,\n  brightness = ,\n}");
    assert_eq!(s, Settings::DEFAULT);
    assert!(m.starts_with("settings.lua:3: "), "{}", m);
    let (s, m) = read("local x = 1\nlocal y = nil + 1\nreturn {}");
    assert_eq!(s, Settings::DEFAULT);
    assert!(m.starts_with("settings.lua:2: arith"), "{}", m);
    let (s, m) = read("return 5");
    assert_eq!(s, Settings::DEFAULT);
    assert!(m.contains("must return a table"), "{}", m);
    let (s, m) = read("while true do end");
    assert_eq!(s, Settings::DEFAULT);
    assert!(m.starts_with("settings.lua:1: steps"), "{}", m);
}

#[test]
fn settings_bad_fields_keep_their_defaults() {
    let (s, m) = read("return { rotation = 45, volume = 0.25, enc_dir = 2 }");
    assert_eq!(s.rotation, 0);
    assert_eq!(s.enc_dir, 1);
    assert_eq!(s.volume, 0.25);
    assert!(m.starts_with("settings.lua: rotation must be"), "{}", m);
    for bad in ["brightness = 2", "serial = 1", "heap_kb = 500", "rate = 0", "steps = 5", "autostart = 5", "stick_dead = 1"] {
        let (s, m) = read(&format!("return {{ {} }}", bad));
        assert_eq!(s, Settings::DEFAULT, "{}", bad);
        assert!(m.starts_with("settings.lua: "), "{}: {}", bad, m);
    }
}

#[test]
fn settings_without_memory_or_with_a_big_file() {
    let mut mem = vec![0u8; 100];
    let (s, m) = lua32::console::settings::load(b"return {}", &mut mem);
    assert_eq!(s, Settings::DEFAULT);
    assert!(!m.is_empty());
    let big = format!("return {{ {} }}", "volume = 0.5, ".repeat(2000));
    let (_, m) = read(&big);
    assert!(!m.is_empty());
}
