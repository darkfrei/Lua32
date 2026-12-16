# Lua32 design (the contract of step 1)

Lua32 runs a subset of Lua on a microcontroller. Programs are compiled to bytecode on a PC; only
the bytecode goes to the chip. This file is the contract between the machine (this crate), the
compiler (step 2) and the host (the program that runs Lua32, step 3). If something here does not
fit while you build it, stop and ask N; do not invent another design.

Target: STM32F411 (Cortex-M4F, single precision FPU, 512 KB flash, 128 KB RAM, 100 MHz),
`thumbv7em-none-eabihf`. Budget: the code of the machine with its library is at most 32 KB,
built with the profile `size` (opt-level "z", lto, one codegen unit, panic abort).

## 1. Hard rules

- `#![no_std]`, no `alloc`, no dependencies, `#![forbid(unsafe_code)]`.
- All memory comes from the host as slices (`Mem`, section 6). Every limit gives an error code,
  never a panic. No input image, no program and no host call may make the machine panic: a
  fuzz test feeds broken images and checks this.
- No `core::fmt` in code that runs on the chip: no `format!`, `write!`, `{}` formatting, no
  `unwrap`/`expect`/`panic!`/`unreachable!` in `src` (tests may use them). Numbers become text
  through `num.rs` only. `#[derive(Debug)]` is allowed (unused code is removed by the linker).
- No 64 bit division or modulo in the machine (it pulls `__aeabi_uldivmod`, about 0.9 KB); use
  u32 / i32. 64 bit add, subtract and compare are fine.
- Small functions. Comments in English, lowercase, plain ASCII, no long dashes.
- Every Lua32 program is a valid Lua 5.4 program with the same result when Lua 5.4 is built in
  its 32 bit mode (`LUA_32BITS`), except: math functions may differ in the last digits, the order
  of `pairs` over the hash part, `tostring` of tables and functions, tail calls (Lua32 grows the
  stack), and correctly rounded text-to-number for inputs with more than 19 significant digits.
  Lua32 may refuse what Lua accepts (an error code), never the other way round.

## 2. The language subset (what the machine must support)

Values: nil, boolean, integer (i32), float (f32), string (immutable bytes), table, function
(a function of the image, no captured variables), builtin (a native function: the library of
this crate or a function of the host).

Not in the subset: metatables, closures (functions inside functions), coroutines, `...`, pcall,
string patterns, goto, load, io, os, utf8. `require` is in (section 6, modules). String methods `s:sub(1, 2)` work (SELF).

Locals of the main chunk are module slots (section 5): fixed cells that live as long as the
machine. Globals are one table of the whole program (section 6, globals): every file
sees the same variables, like Lua's `_G`. Functions are defined only at file level.

## 3. Numbers (Lua 5.4 rules with 32 bit numbers)

- `+ - *` and unary minus on two integers give an integer, wrapping around on overflow. With a
  float operand the result is a float. `/` and `^` always give a float.
- `//` on integers: floor division, divisor 0 gives the error `div_zero`, `i32::MIN // -1` wraps
  to `i32::MIN`. On floats: `floor(a / b)` (no error, may be inf or nan).
- `%` on integers: the sign of the result follows the divisor (`-5 % 3 == 1`), divisor 0 gives
  `mod_zero`, `x % -1 == 0`. On floats: `r = fmod(a, b)`; if `r != 0` and `r` and `b` have
  different signs then `r += b`.
- Bitwise ops `& | ~ << >>` and unary `~` take integers, or floats with an exact integer value in
  range (else error `bitwise`); shifts are logical, a shift by 32 or more gives 0, a negative
  shift shifts the other way.
- No string to number coercion in arithmetic (error `arith`). Concatenation turns numbers into
  text: integers in decimal, floats as `tostring` does.
- `tostring(float)`: C `%.7g`; if the result has only digits and a sign, append `.0`
  (`1.0`, `1e+20`, `0.1`, `-0.0`, `1.677722e+07`). Infinity is `inf` / `-inf`, nan is `nan`
  (real Lua on x86 prints `-nan` for `0/0`: tests never print nan).
- `tonumber(s)` (one argument): leading and trailing spaces allowed; decimal integers (one that
  does not fit in i32 becomes a float, as in Lua); hex integers `0x...` wrap around; decimal
  floats with exponent; hex floats `0x1.8p3`; anything else gives nil. `inf` and `nan` are not
  numbers.
- Equality between an integer and a float is exact: `16777217 == 16777216.0` is false. Order
  `< <=` between an integer and a float is exact too (no rounding of the integer).
- A float key with an exact integer value in range becomes an integer key (`t[1.0]` is `t[1]`).
  nil as a key gives `table_index_nil`, nan as a key gives `table_index_nan` (on write; reading
  `t[nil]` gives nil).
- Order `< <=` works on two numbers or two strings (bytewise); anything else gives `compare`.
  `==` never fails; values of different types are different.

## 4. Strings and tables

- A string constant of the image stays in flash (`Value::KStr`). A string made at run time lives
  in the heap (`Value::HStr`). Both kinds compare by content and hash the same (FNV-1a 32 over
  the bytes). The longest string is `Limits::str_max` bytes (error `str_too_long`).
- A table has an array part (keys `1..=acap`) and a hash part (open addressing, linear probing,
  power of two capacity, load at most 3/4 counting entries whose value was set to nil; a rehash
  drops them). Writing key `acap + 1` grows the array part (double, at least 4) and moves the
  following integer keys from the hash part into it.
- `#t`: if the last cell of the array part is nil, binary search for a border inside the array
  part; else if the hash part is empty, `acap`; else continue counting `acap + 1, acap + 2, ...`
  in the hash part. For tables without holes this is the same number as in Lua.
- `pairs` order: the array part from 1 up, then the hash part in slot order. Setting an existing
  field to nil during a traversal is allowed; adding new keys makes the order undefined but never
  breaks the machine.
- Lengths and counts are u16 where it saves memory; a table holds at most 65535 entries.
- Step 1: a heap string remembers its hash after the first use (a hash of 0 is stored as 1);
  the hash of a `KStr` is computed each time. The array part is at most 65535 cells, the hash part
  at most 32768 slots. `NEWTABLE B C`: B array cells, hash capacity for C entries.

## 5. The image (bytecode file)

Little endian. Offsets are from the start of the image. The machine reads the image in place
(it may be in flash); it never copies it into RAM.

```
header (24 bytes)
  0  magic      b"L32B"
  4  version    u8 = 1
  5  flags      u8 = 0
  6  nfuncs     u16   (at least 1; function 0 is the main chunk, 0 parameters)
  8  nconsts    u16
  10 nimports   u16   (at most 64)
  12 nslots     u16
  14 name       u16   (constant index of the source file name, 0xffff when none)
  16 size       u32   (the size of the whole image)
  20 reserved   u32 = 0
const index     nconsts x u32: offset of each constant
import index    nimports x u32: offset of each import name
func table      nfuncs x 16 bytes:
                  u8 nparams, u8 nregs, u16 reserved,
                  u32 code (offset, 4 aligned), u32 ncode (instructions), u32 lines (offset or 0)
constants       tag u8: 0 int (i32), 1 float (f32 bits), 2 string (u16 len, bytes)
import names    u8 len, bytes  (for example "math.floor", "string.sub", "host.led")
code            u32 instructions, 4 aligned
lines           per function: u16 count, then count x (u16 pc, u16 line): the line of every
                instruction from that pc on. Only tools and error reports read it.
```

Step 2 limit: at most 4096 functions and 4096 constants per image (the module number takes the top 4
bits of a `Func` or `KStr` value, section 6).

Checks when an image is loaded (`bad_image` for the layout, `bad_code` for instructions): magic,
version, size equals the slice length, every offset and length inside the image, every constant
well formed, nregs at most 250, nparams at most nregs, every instruction checked below, the last
instruction of every function is RETURN or JMP, every import resolved (`unknown_native`).

### Instructions

32 bits: `op` bits 0..8, `A` 8..16, `B` 16..24, `C` 24..32; `Bx` = bits 16..32 (u16);
`sBx` = Bx as i16. `R[x]` is register x of the current frame, `K[x]` constant x, `S[x]` slot x.
A jump `pc += sBx` is relative to the next instruction. The checks column says what load verifies
(r = register below nregs, k = constant index, ks = string constant, f = function, i = import,
s = slot, j = jump target inside the function).

| op | name | operands | meaning | checks |
|---|---|---|---|---|
| 0 | MOVE | A B | R[A] = R[B] | A r, B r |
| 1 | LOADK | A Bx | R[A] = K[Bx] | A r, Bx k |
| 2 | LOADI | A sBx | R[A] = integer sBx | A r |
| 3 | LOADNIL | A B | R[A..=A+B] = nil | A+B r |
| 4 | LOADBOOL | A B C | R[A] = (B != 0); if C != 0 then pc += 1 | A r, C: next exists |
| 5 | GETSLOT | A Bx | R[A] = S[Bx] | A r, Bx s |
| 6 | SETSLOT | A Bx | S[Bx] = R[A] | A r, Bx s |
| 7 | GETFUNC | A Bx | R[A] = function Bx | A r, Bx f |
| 8 | GETNAT | A Bx | R[A] = builtin of import Bx | A r, Bx i |
| 9 | NEWTABLE | A B C | R[A] = {} with room for B array and C hash entries | A r |
| 10 | GETTABLE | A B C | R[A] = R[B][R[C]] | r r r |
| 11 | SETTABLE | A B C | R[A][R[B]] = R[C] | r r r |
| 12 | GETFIELD | A B C | R[A] = R[B][K[C]] | A r, B r, C ks |
| 13 | SETFIELD | A B C | R[A][K[B]] = R[C] | A r, B ks, C r |
| 14 | SETLIST | A B C | R[A][C*50 + i] = R[A+i] for i in 1..=B; B = 0: up to top | A+B r |
| 15 | SELF | A B C | R[A+1] = R[B]; R[A] = R[B][K[C]]; a string R[B] uses the builtin `string.<K[C]>` | A+1 r, B r, C ks |
| 16..27 | ADD SUB MUL DIV MOD POW IDIV BAND BOR BXOR SHL SHR | A B C | R[A] = R[B] op R[C] | r r r |
| 28 | UNM | A B | R[A] = -R[B] | r r |
| 29 | BNOT | A B | R[A] = ~R[B] | r r |
| 30 | NOT | A B | R[A] = not R[B] | r r |
| 31 | LEN | A B | R[A] = #R[B] (string bytes or table border) | r r |
| 32 | CONCAT | A B C | R[A] = R[B] .. ... .. R[C], B <= C | r r r |
| 33 | JMP | sBx | pc += sBx | j |
| 34 | EQ | A B C | if (R[B] == R[C]) != (A != 0) then pc += 1 | B r, C r |
| 35 | LT | A B C | if (R[B] < R[C]) != (A != 0) then pc += 1 | B r, C r |
| 36 | LE | A B C | if (R[B] <= R[C]) != (A != 0) then pc += 1 | B r, C r |
| 37 | TEST | A C | if truthy(R[A]) != (C != 0) then pc += 1 | A r |
| 38 | TESTSET | A B C | if truthy(R[B]) == (C != 0) then R[A] = R[B] else pc += 1 | r r |
| 39 | CALL | A B C | call R[A] with R[A+1..A+B-1]; results to R[A..A+C-2]; B = 0: args up to top; C = 0: all results, sets top | A r (rest at run time) |
| 40 | RETURN | A B | return R[A..A+B-2]; B = 0: up to top | A+B-2 r when B > 1 |
| 41 | FORPREP | A sBx | numeric for: prepare R[A..A+3], skip the loop with pc += sBx | A+3 r, j |
| 42 | FORLOOP | A sBx | numeric for: next step, jump back with pc += sBx | A+3 r, j |
| 43 | IPAIRS | A sBx | `for i, v in ipairs(R[A])`, state R[A+1]: next i; if R[A][i] is nil then pc += sBx else R[A+2] = i, R[A+3] = value | A+3 r, j |
| 44 | PAIRS | A sBx | `for k, v in pairs(R[A])`, state R[A+1]: next non-nil entry; none: pc += sBx; else R[A+2] = key, R[A+3] = value | A+3 r, j |
| 45 | GETGLOBAL | A Bx | R[A] = G[K[Bx]], G is the global table | A r, Bx ks |
| 46 | SETGLOBAL | A Bx | G[K[Bx]] = R[A] | A r, Bx ks |

`truthy(v)` is false only for nil and false. The compiler puts `0` into the state register before
IPAIRS / PAIRS (LOADI) and ends the loop body with a JMP back to the IPAIRS / PAIRS instruction.
IPAIRS / PAIRS on a non-table give `index`.

Numeric for (Lua 5.4): R[A] init, R[A+1] limit, R[A+2] step, R[A+3] the variable.
- FORPREP: if init and step are integers the loop is an integer loop: step 0 gives
  `for_step_zero`; a float limit becomes floor (step > 0) or ceil (step < 0) and is clipped to the
  integer range (a nan limit, or a limit beyond the range in the direction against the step, skips
  the loop); if the loop does not run, jump; else R[A+1] = the number of remaining iterations
  `(limit - init) / step` computed in u32 (this avoids overflow), R[A+3] = init. Else all three must
  be numbers (`for_init`, `for_limit`, `for_step`), are turned into floats, step 0 gives
  `for_step_zero`, and the loop runs while `step > 0 ? x <= limit : limit <= x`.
- FORLOOP, integer: if R[A+1] > 0 (as u32): decrement it, R[A] += step (wrapping), R[A+3] = R[A],
  jump. Float: R[A] += step; if it is still in range: R[A+3] = R[A], jump.

Calls: the function is in R[A], its arguments follow. The callee's registers start at R[A+1] of
the caller: its parameters are its R[0..nparams]; missing ones are nil, extra ones are dropped;
all its other registers are set to nil on entry (so the collector never sees an old value).
Results are moved to R[A..] of the caller; a fixed count C - 1 is padded with nil. Calling
anything else gives `call`. A builtin gets its arguments and returns results the same way
(section 7).

Step 1 decisions for section 5:
- Loader: `ncode` is at least 1 and the code, constant and import offsets point behind the fixed
  tables (header, indexes, function table); `flags` and `reserved` must be 0. A constant or an
  import name that does not fit gives `bad_image`.
- Extra static checks: CALL needs `A + B - 1` r when B > 0 and `A + C - 2` r when C > 1; RETURN
  needs A r also for B = 0 and 1; every instruction that may skip the next one (LOADBOOL with
  C != 0, EQ, LT, LE, TEST, TESTSET) needs `pc + 2 < ncode`. The field C of GETFIELD / SETFIELD /
  SELF is 8 bits, so the compiler can name only constants 0..255 this way (else GETTABLE).
- IPAIRS: the state register holds the last index (0 at the start); the next key is state + 1.
  PAIRS: the state register holds the position in the traversal (array cells, then hash slots);
  0 at the start. A state that is not an integer, or FORLOOP on registers that FORPREP did not
  prepare, gives `bad_code` at run time.
- Bitwise operations on anything but integers and floats with an integer value give `bitwise`
  (also for nil, strings, tables); the arithmetic ones give `arith`. LEN and indexing of a value
  that is neither give `index`.
- Fixed result counts (C - 1 results) and `top`: a call with C = 0 leaves `top` (the end of the
  results); CALL B = 0, RETURN B = 0 and SETLIST B = 0 read it and clear it.
- A function value that is not a function of the image (`Func(i)`, i >= nfuncs) gives `call`.

## 6. The machine and the host (Rust API)

```rust
pub enum Value { Nil, Bool(bool), Int(i32), Float(f32), KStr(u16), HStr(u16),
                 Table(u16), Func(u16), Builtin(u16), Live(u16) } // 8 bytes (Live: section 12), Copy, Default = Nil
pub struct Frame { .. }                                      // Copy, Frame::EMPTY
pub struct Mem<'m> { pub stack: &'m mut [Value], pub frames: &'m mut [Frame], pub heap: &'m mut [u8] }
pub struct Limits { pub steps: u32, pub depth: u16, pub str_max: u16 }
pub struct Fault { pub code: Error, pub func: u16, pub pc: u16 }
pub trait Host {
    fn lookup(&self, name: &[u8]) -> Option<u16>;            // a host function by import name
    fn call(&mut self, id: u16, cx: &mut Ctx) -> Result<(), Error>;
}
impl<'p, 'm> Vm<'p, 'm> {
    pub fn new(image: &'p [u8], mem: Mem<'m>, limits: Limits, host: &dyn Host) -> Result<Self, Fault>;
    pub fn start(&mut self, host: &mut dyn Host) -> Result<usize, Fault>;  // runs function 0
    pub fn call(&mut self, host: &mut dyn Host, f: Value, args: &[Value]) -> Result<usize, Fault>;
    pub fn result(&self, i: usize) -> Value;      // the results of the last start / call
    pub fn bytes(&self, v: Value) -> Option<&[u8]>; // the bytes of a string value
    pub fn error_value(&self) -> Value;            // the value given to error()
    pub fn slot(&self, i: u16) -> Value; pub fn set_slot(&mut self, i: u16, v: Value);
    pub fn collect(&mut self) -> Result<(), Error>; // a full collection now (between ticks)
    pub fn heap_used(&self) -> usize;
    pub fn heap(&self) -> &Heap;                   // for tests and tools (Heap::check)
}
pub fn line_of(image: &[u8], func: u16, pc: u16) -> Option<u16>;
```

Names may change while you build it if the meaning stays; record the change here.

- `stack[0..nslots]` are the module slots; frames use the stack above them. Results of `start` /
  `call` are left at the bottom of the frame area and stay valid until the next call into the
  machine. A heap value (`HStr`, `Table`) that the host keeps across calls must be put into a slot,
  or it may be collected.
- Limits: `steps` is the budget of instructions for one `start` / `call` (`steps`), builtins
  charge about one step per 16 bytes or 4 elements they touch; `depth` is the deepest call nesting
  (`depth`, also bounded by `frames.len()`); the stack gives `stack` when a frame does not fit; the
  heap gives `heap_full` after a collection did not free enough.
- Step 1 decisions for section 6:
  - `&mut dyn Host` and `&dyn Host`, not `impl Host`: one copy of the interpreter in flash.
  - `collect` returns `Result` (`bad_ref` when a root is damaged).
  - Stack layout: `stack[0..nslots]` slots, `stack[nslots]` the error value (a root of the
    collector), the frame area from `nslots + 1`. A call puts the function at `stack[a]`, the
    arguments after it; results come back to `stack[a..]`. `start` / `call` use `a = nslots + 1`,
    so the results are `stack[nslots + 1..]` (`result(i)`). The stack needs `nslots + 2` cells.
  - The collector marks the stack up to the end of the running frame (the end of the argument and
    result area of a running builtin, or `top` when later), so what lies above is not kept.
  - `Image::load(bytes, resolve, ids)` is the loader (`ids` gets the builtin id of every import).
    Load errors are `Fault` with func and pc of the bad instruction (0 for layout errors); for
    `unknown_native` the `pc` is the import index (`Image::view(b).import_name(i)` gives the name,
    `import_use(i)` the first GETNAT, whose line `line_of` gives).
  - A fault keeps the function and pc where the error was first raised, also when it came out of
    a Lua function called by a builtin.
  - `Ctx` (see section 7) has `call` only for builtins of this crate: a host function gets `call`
    (the host is borrowed by the machine while it runs). A Lua function called from a builtin
    runs on the Rust stack (one level of the interpreter per nesting): `depth` bounds it.
  - The module list: `value op error image heap table num vm ctx builtins asm` (asm: feature std).
    `op` has the opcode constants; `asm::Builder` builds images (`consts`, `imports`, `slots`,
    `funcs` with code and lines, `source`), `asm::asm(text)` assembles text (see its header).
- Import resolution at load: the name is looked up first among the builtins of this crate, then
  with `host.lookup`. `Value::Builtin(id)`: ids below 0x8000 are builtins of this crate, the others
  are `0x8000 | host id`.

Step 2 decisions for section 6 (modules, `require`; asked by N):
- One machine holds up to 16 images (`MAX_MODULES`): module 0 is the main image, the others are
  loaded by `require`. `Value::Func(u16)` and `Value::KStr(u16)` carry the module in bits 12..16
  and the function or constant index in bits 0..12 (module 0 values are unchanged). `Value` is
  still 8 bytes. GETFUNC, LOADK, GETFIELD, SETFIELD, SELF, GETSLOT, SETSLOT, GETNAT use the
  module of the running function; the compiler and the images are not aware of it.
- Slots: `Vm::with_modules(image, mem, limits, host, arena, extra_slots)`; `Vm::new` is the same
  with an empty arena and no extra slots. The slot area is `nslots(module 0) + extra_slots` cells
  at the bottom of the stack; module k gets its `nslots + 1` cells from it when it is loaded
  (the last one is the result cell of the module, a root of the collector). The error value
  and the frame area follow the whole slot area (`fbase = nslots + extra_slots + 3`: the cell of the global table, a scratch cell and the error value come between; the stack needs `fbase + 1` cells).
- Globals are one ordinary table, as Lua's `_G` (asked by N): a free name that is not a library
  prefix is a global variable, read or written with GETGLOBAL / SETGLOBAL on the string constant
  of the name, through the normal table code (limits: table size, `heap_full`). The table is a
  heap table whose cell is `stack[fbase - 3]` (a root; `fbase - 2` is a scratch cell, `fbase - 1`
  the error value). It is made at the first global access (so programs that use no global
  cost no heap) and holds every builtin with a plain name (`print` of the host, `type`,
  `tostring`, `tonumber`, `assert`, `error`, `require`, ...) as `Value::Builtin`, the host
  functions listed by `Host::global_name(i)` (default: none; `lookup` gives the id), and `_G`
  itself. So `print = nil` or `print = f` in one file works for every file, a function defined
  in one file by `function name()` is called by name in another, `_G["x"]`, `_G.x = 1` and
  `pairs(_G)` work, and calling a nil global gives `call` with `(global 'name')`
  (`Vm::callee_global(&fault)`). Cost: the keys of the builtins are heap strings made at that
  first access (about 0.5 KB of heap), a read or write hashes the name bytes each time
  (no stored hash): 1,000,000 `counter = counter + 1` with a global take about 34 ms more than
  with a main-chunk local (PC, release; about 75 ms against 41 ms including start-up).
  Known deviations from Lua: `_G.math`, `_G.string`, `_G.table` are nil (the libraries are
  compile-time imports, not tables), and a builtin that is set to nil is not restored.
  Library names (`math.nothing`, `host.nothing`) stay imports: `unknown_native`.
- Images of required modules live in `arena: &'p mut [u8]` (RAM given by the host): first the
  module name, then the image. The main image may stay in flash. Locals of a file are private
  to its module (they are slots of that module); files talk through globals and through what
  they return.
- `Host` got one method with a default (`Err(ModuleMissing)`):
  `fn module(&mut self, name: &[u8], out: &mut [u8]) -> Result<usize, Error>`: write the image
  of module `name` (for `require("a.b")` the name is `a.b`) into `out`, return its length. The
  host reads the file and calls the translator (feature `source`) with its own work area, or
  copies a ready image. The machine verifies it like any image.
- `require(name)` is a builtin (section 7). The first call asks the host, loads, runs function 0
  of the module with no arguments and keeps its first result (nil becomes `true`, like Lua's
  `package.loaded`); later calls return the same value without running anything. Errors:
  `module_missing` (the host has no such module), `module_cycle` (the module is still running),
  `module_load` (the host could not translate it, or the image is bad, or it failed before),
  `module_limit` (16 modules, no room in the arena or in the slot area). For these four errors
  `error_value()` is the module name (an error inside a module keeps its own place).
  A name is at most 63 bytes. Unlike Lua, `require` returns one value (no loader data).
- `Vm::locate(&fault) -> Option<(file name, line)>` gives the file and line of a fault in any
  module (`line_of` works on one image and a local function index).
- Lazy: a file that is never required is never read or translated.

## 7. Builtins

A builtin is `fn(&mut Ctx) -> Result<(), Error>`. `Ctx` gives the arguments (`nargs`, `arg(i)`,
typed getters that give `args` on a wrong type), returns results (`ret(v)`), makes strings and
tables, reads and writes tables, charges steps, and can call a Lua function (for `table.sort`).
Every heap value a builtin holds across an allocation must be in a stack register (its argument
or result registers), so the collector sees it.

The library (names exactly as in Lua):
- base: `type`, `tostring`, `tonumber` (one argument), `assert`, `error`, `require` (section 6).
- math: `floor`, `ceil` (an integer when it fits, else a float), `abs`, `min`, `max`, `sqrt`,
  `sin`, `cos`, `tan`, `exp`, `log` (natural, or with a base), `fmod`, `tointeger`, `type`.
  `math.pi`, `math.huge`, `math.maxinteger`, `math.mininteger` are constants of the compiler.
- string: `len`, `sub`, `byte`, `char`, `rep`, `lower`, `upper`, `find` (only plain: the fourth
  argument must be true, else `args`), `format` (`%d %i %u %c %x %X %o %s %f %e %E %g %G %%`, flags
  `- 0 + space #`, width and precision up to 99).
- table: `insert`, `remove`, `concat`, `sort` (heapsort, no recursion), `unpack`.

Library decisions (step 1b):
- Names are `math.*`, `string.*`, `table.*` exactly as in Lua; code in `lib_math.rs`,
  `lib_string.rs`, `lib_table.rs`; the table is in `builtins.rs`.
- As in Lua, a numeric string is accepted where a number is wanted (`arg_int arg_float arg_num`)
  and a number where a string is wanted (`arg_str` replaces the argument by its text). Only real
  integers take the integer path of `math.abs` and `math.fmod` (a string gives a float, as in
  Lua); `math.min` / `math.max` return the argument itself and compare the raw values (a number
  and a string do not compare: `compare`). `math.tointeger("3")` is 3 (the reference does that);
  `math.type` of a string is nil. `math.log` with base 2 or 10 gives exact results for exact
  powers. `math.fmod(a, 0)` with integers gives `args`.
- `string.find` is plain only: the fourth argument must be true (else `args`), also when the
  pattern has no special characters. `string.format` accepts `c d i u o x X f e E g G s %%`
  with the flags Lua allows per conversion, width and precision up to 99; `%a %A %q %p %F` and
  everything else give `args`; `%s` of a string with a zero byte and a spec gives `args`;
  `%d` needs an integer (a float with an integer value or a numeric string is fine).
  The result is built in two passes (length, then fill): no temporary buffer.
- `table.sort` is a heapsort (not stable; equal elements may come out in another order than in
  Lua, whose sort is not stable either). Decided with N: it stays unstable; a program that needs
  a fixed order adds a second key in its comparator (`if a.age ~= b.age then return a.age <
  b.age end return a.name < b.name`). The guide (step 5) shows this. The comparator is called through `Ctx::call` and may allocate; an error in it comes out
  as the error of `table.sort`. `table.unpack` and `string.byte` give `stack` when the results do
  not fit. `#t` of a table with holes may differ from Lua (any border is allowed).
- Work is charged: 1 step per 16 bytes (strings) or 4 elements (tables), 1 per sort comparison.
- Results that do not fit `Limits::str_max` give `str_too_long` before any work is charged.

Step 1 decisions for section 7: the id of a builtin is its index in the static table
`builtins::TABLE` (names with the library prefix, for example `"math.floor"`); a new function is
one function and one line. Done so far: `type tostring tonumber assert error`. `tostring` of a
table is `table: N` (N the handle), of a function `function: N`, of a builtin
`function: builtin: N`. `assert` returns all its arguments; on failure it gives `user` with the
second argument (or "assertion failed!") as error value; `error(v)` gives `user` with v. With the
feature `std` there are also test builtins (`test.*`, `string.test_len`): not in the chip build.
`Ctx` gives: `nargs arg arg_int arg_float arg_num arg_str arg_table bytes ret set_error charge
str_new str_from str_len str_write str_copy table_new table_get table_set table_len call`.
`arg_int` accepts a float with an integer value. A string made with `str_new` or a table made
with `table_new` must go to `ret` (or into a live table) before the next allocation.

`print` is not a builtin: a host that has a place to print gives `print` itself.

## 8. Memory and the collector

- The heap is the byte slice `Mem::heap` (up to 256 KB). It starts with a table of handles; a
  heap value is a handle (u16), and the handle table holds where the object is now. Objects are
  4 byte aligned and know their handle, kind and size.
- Allocation takes from the free end. When there is no room: a full collection, then try again,
  then `heap_full`.
- Collection is mark and compact. Mark: the roots are the stack up to the highest frame end and
  the slots; tables are scanned with a small fixed work list, and when it overflows a rescan of the
  heap finds the marked objects not yet scanned (no recursion). Compact: walk the objects in
  address order, slide the live ones down and update their handles; free the handles of the dead.
  Because every reference is a handle, nothing inside the objects changes.
- A table grows by moving to a bigger block under the same handle.
- Step 1 decisions for section 8: the handle table has `(heap_len - 16) / 20` entries (at most
  65535: 4 bytes per handle, and an object is at least 16 bytes); a handle that is out of range
  or free also gives `bad_ref`. Free handles form a list inside the table. Growing a table needs
  the old and the new block at the same time (the old one is dead and goes at the next
  collection), so a table of n cells needs room for about 3n cells while it grows. The work list
  has 32 entries. A heap below 144 bytes gives `heap_full` at `Vm::new`.
- If a handle ever points to an object of the wrong kind, give `bad_ref` (it must not happen; a
  test with heavy allocation checks the invariant).

## 9. Errors

`Error` is a small enum; `code()` gives a short name, `hint()` one line of advice. Codes:
`bad_image bad_code unknown_native steps depth stack heap_full bad_ref arith compare concat index
call table_index_nil table_index_nan div_zero mod_zero bitwise str_too_long args user
for_init for_limit for_step for_step_zero module_missing module_cycle module_load module_limit pin_mode pin_busy no_field gfx_full`.
`error(v)` gives `user`; `error_value()` gives v. A fault reports the function and pc where it
happened; `line_of` turns them into a source line when the image has lines.

## 10. Tests (step 1)

- Every instruction, every error code, every limit; images built with the assembler `asm`
  (feature `std`), which step 2 uses too.
- Numbers against reference data in `tests/data/` produced by real Lua 5.4 in 32 bit mode
  (`tools/ref`): tostring of floats, tonumber, arithmetic, string.format; math functions with a
  tolerance.
- A fuzz test: thousands of broken images (random bytes, flipped bits of valid images) never
  panic.

Step 1 tests (all in `tests/`, run with `--features std`): `ops` (every instruction), `programs`
(loops, recursion, tables, strings, builtins calling Lua, base library), `limits` (steps, depth,
stack, heap, string length), `image` (bad_image and bad_code cases, prefixes of an image), `api`
(host, slots, call, lines), `lib` (every library function against real Lua 5.4 in 32 bit mode: 6706 cases of `tests/data/lib.txt` made by `tools/ref/gen_lib.lua`, math functions with 1 ulp, plus limits and the deliberate differences), `heap` (tables and the collector under pressure), `fuzz` (90000
cases of random bytes, byte flips and changed instructions), `num` (the number work).

Size (step 1b, measured): the firmware `/home/claude/measure/fw` (Cortex-M4F, opt-level z, lto,
panic abort, own `memory.x`) gives `.text` 35186 and `.rodata` 1356 bytes with the whole library:
about 3.8 KB above the 32 KB budget. Largest parts: machine (`Vm` with the interpreter) 8.3 KB,
`num` 7.4 KB, `lib_string` 4.2 KB, `compiler_builtins` memcpy / memmove 2.9 KB, `lib_table`
2.5 KB, `heap` 2.3 KB, `Vm::new` (inlined in the start code) 2.0 KB, `lib_math` 1.2 KB.

## 11. The translator of Lua text (step 2, feature `source`)

One Rust translator turns `.lua` text into an image (section 5). The same code runs on the PC and
on the chip: no_std, no alloc, no dependencies, no unsafe; the caller gives a work area and an
output buffer. With the machine it is the interpreter of open cartridges (docs/plan.md).

```rust
pub fn compile(src: &[u8], name: &[u8], work: &mut [u8], out: &mut [u8]) -> Result<usize, SyntaxError>;
pub fn compile_from(src: &mut dyn Source, name: &[u8], work: &mut [u8], out: &mut [u8]) -> Result<usize, SyntaxError>;
pub trait Source { fn read(&mut self, buf: &mut [u8]) -> usize; }   // 0 = end; impl for &[u8]
pub struct SyntaxError { pub code: &'static str, pub line: u32, pub hint: &'static str }
```

Decisions (step 2):
- One pass, like Lua's own (the code generator is a port of the ideas of lcode.c, the parser of
  lparser.c, the lexer of llex.c; own Rust code): text is read once and bytecode written at once,
  no tree. The result is the number of bytes of the image in `out`.
- The text is read through `Source` in pieces: the lexer keeps a window of 512 bytes (`WINDOW`, the
  first region of the work area) and one current byte; nothing else of the text is kept. Names are
  interned (a name id), strings go to a scratch region, so a token is limited, not the file: a name
  or number over 128 bytes, a string over 65535 bytes gives `token_too_long`. Tests translate every
  test program from readers that give 1, 7 and 512 bytes at a time; the images are identical.
- The work area is one slice cut into regions that grow on demand (`zone.rs`; growing a region
  moves the later ones): window, names, constants, imports, function table, finished
  functions, main code and lines, current function code and lines, scope stack, scratch.
  `work_full` / `out_full` when it does not fit. Measured: the largest test program (1.4 KB of text)
  needs 2.3 KB, 20 KB of text (640 dense lines) needs 24.6 KB, so a cartridge of 500 such lines
  needs about 19 KB (the estimate of 16 KB was a little low).
- The syntax: the whole Lua 5.4 syntax of the subset: `local` (with `<const>` and `<close>`
  refused), assignment and multiple assignment (up to 40 targets), `function name()`,
  `local function`, `function t.a.b()`, `function t:m()` (self), `if/elseif/else`, `while`,
  `repeat/until` (the condition sees the locals of the body), numeric `for`,
  `for k, v in pairs(e)` and `for i, v in ipairs(e)` (only these two forms, with one expression
  in the parentheses), `break` (anywhere in a loop), `return` (last statement of a block, also of
  the main chunk), `do ... end`, table constructors (`{1, 2, x = 3, [k] = v}`, a call as the last
  item spreads its results), all operators with Lua's precedence and right associativity of `..`
  and `^`, method calls `a:b(...)`, calls with a string or table argument, string literals with
  every Lua escape (`\n \t \\ \" \' \ddd \xhh \z \u{...}`), long strings and long comments,
  numbers (through `num::parse`), integer division and bitwise operators.
- Functions: only at file level (not inside another function). A function expression
  (`local f = function(dt) ... end`, `t.f = function ...`, `return function ...`) is allowed in the
  main chunk. A function inside a function gives `nested_function`; `...` gives `varargs`; `goto`
  and labels give `goto`; attributes give `attrib`.
- Names: a local of the main chunk is a module slot, also in nested blocks and loops (a slot is
  never reused; `local x` in a loop starts as nil each time); the variables of `for` loops and
  all locals of functions are registers. A function reads main-chunk locals with GETSLOT; it can
  not use a `for` variable of the main chunk (`capture`). Any other free name is a global: GETGLOBAL
  or SETGLOBAL with the constant of the name (section 6, globals are one table); `print` is a
  global that starts as the print function. Nothing is decided at the end of the file.
  `math`, `string`, `table` and `host` are library prefixes: `math.floor`, `string.format`,
  `host.led` become imports with that name (also `local floor = math.floor`); `math.pi`,
  `math.huge`, `math.maxinteger`, `math.mininteger` become constants. A prefix used alone
  (`local m = math`, `math = 1`, `math["floor"]`) gives `library_value`. Unless a local of that
  name shadows it. Globals are shared by all files, as in Lua.
- Constants folded where Lua would give the same result (arithmetic, bitwise and unary minus on
  numbers; not for results that are nan or zero floats, not `/` by zero, not `^`); string
  concatenation of constants is not folded. Never fold anything that could fail.
- Every instruction gets its source line (the lines section); calls and operators get the line
  of the operator or the opening parenthesis, as Lua does.
- Limits: 200 locals per function (registers), 250 registers, 4095 constants and functions per
  file (4096 with the module bits), 64 imports, 30000 instructions per function, 100 levels of
  nesting (expressions, blocks, calls), 64 nested blocks, field-name constants 0..255 for
  GETFIELD/SETFIELD/SELF (a larger index uses LOADK + GETTABLE; a method name with a larger index
  gives `too_many_consts`), 12750 positional items in one table constructor.
- Error codes (one line hint each; the line is the line of the token where the problem was seen,
  of the start of an unfinished string, of the name for `library_value`): `syntax` (not valid
  here: expression that is not a call, assigning to a value), `unexpected` (an unexpected word or
  sign, also a missing `end`: the line is the line of the end of the text), `unfinished_string`,
  `bad_escape`, `bad_number`, `too_many_locals`, `too_many_registers`, `too_many_consts`,
  `too_many_imports`, `nested_function`, `varargs`, `goto`, `attrib`, `library_value`,
  `break_outside`, `work_full`, `out_full`; added in step 2: `for_in` (for-in only accepts
  pairs(e) and ipairs(e)), `capture` (a function uses a `for` variable of the main chunk),
  `too_long` (more than 30000 instructions in one function), `too_deep`, `token_too_long`.

Tools on the PC (feature std): `lua32 compile file.lua` writes `file.l32`; `lua32 run file.lua`
translates and runs it with a host that gives `print` (like Lua's: values separated by tabs,
`tostring` rules, a newline) and resolves `require("a.b")` as `a/b.lua` in the folder of the main
file (`host_std.rs`). Errors are printed as `file:line: code: hint`; a runtime fault uses
`line_of`, a fault in a required file names that file; the error value of `error()` or of a failed
`require` follows in parentheses. `compile.bat` and `run.bat` take a file dropped on them.

Tests: `tests/progs/*.lua` (51 programs) and `tests/progs/mNN_*/main.lua` (6 programs of several
files); each runs in Lua32 (print captured) and in real Lua 5.4 in 32 bit mode (`tools/ref`, outputs
in `*.expected`, regenerated by `tools/ref/gen_progs.sh`); the outputs must be equal.
`compile_errors` (every error code with its line, refused forms), `runtime` (file and line of
faults, `error()`, require errors, a never required file with a syntax error does not matter),
`modules` (the machine side of `require`), `compile_fuzz` (26000 cases: random bytes, token soups,
mutated programs, small work areas; an accepted image must load and runs a few steps).

Size (measured: `/home/claude/measure/fw_src`, thumbv7em-none-eabihf, opt-level z, lto, panic
abort): the machine with the library and `require` without the translator `.text` 38050 +
`.rodata` 1384 (step 1 alone: 35186 + 1356; modules and `require` cost about 1.9 KB, the global table
another 1.0 KB); with the translator (`compile` called on a text, 16 KB work area)
`.text` 58844 + `.rodata` 3516: the translator is about 20.8 KB of code and 2.1 KB of constants
(error hints, keywords). The budget of
32 KB is for the machine; the translator on the chip is extra and has to fit in the rest of the
512 KB flash.

## 12. The host interface and the emulator (step 3)

Machine side (always built, no feature):
- Live tables: a value kind `Value::Live(u16)` (Value stays 8 bytes; encode tag 9). `type()` gives
  "table" (as Lua would for a proxy), `tostring` gives `live: N`, `==` compares the ids, a live
  table may be a table key. `Host` got three methods with defaults:
  `global_live(i) -> Option<(name, id)>` (the live tables that start in `_G`, like
  `global_name`), `live_get(id, key, cx) -> Result<Value, Error>` and
  `live_set(id, key, value, cx) -> Result<(), Error>` (default: `index`). `cx` is a `Ctx` with no
  arguments: read keys and string values with `cx.bytes`, make a string result with
  `cx.str_from` and return it at once. `Ctx::call` is not possible there (`call`).
- Where it applies: GETFIELD, GETTABLE, GETGLOBAL (a global that holds a live table), SELF (reads
  the field, then calls it with the live table as first argument) call `live_get`; SETFIELD and
  SETTABLE call `live_set`; `ipairs` calls `live_get(Int(1))`, `live_get(Int(2))` ... until nil;
  `pairs` gives no entries; `#` gives 0. SETLIST, `table.*` and other builtins see a live table
  as a wrong argument (`args`). Reads and writes happen at once, one host call each.
- Added: `Vm::global(host, name)` (a global variable by name), `Vm::field(table, name)` (a field
  of a table value), `Vm::set_steps(n)` (the budget of the next `start` / `call`).
- Errors added to section 9 (`gfx_full` came with graphics, section 13): `pin_mode` (the pin is not in a mode that allows this), `pin_busy`
  (the firmware uses the pin), `no_field` (no such field, or it can not be written).

The console (`src/console`, no_std, no alloc, no unsafe; the same code runs on the chip later):
- `Board` is the small trait under it: `pin_mode pin_read pin_write adc pwm_duty pwm_freq key
  encoder millis print module` (`module` is for `require`, default: missing). Pins are indexes
  into the one pin table `console/pins.rs` (`PINS`, from docs/plan.md: name, use, ADC, timer).
  `Console<B: Board>` is a `Host`: it gives `print` and the live tables below, keeps the pin
  modes, samples keys, joystick and encoder once per tick, and drives the cartridge:
  `init(vm)` (main chunk, then `init()`), `tick(vm, dt)` (`tick(dt)`), `Ticker` (how many ticks
  are due at a rate from a clock in ms, at most 5 at once after a pause), `fault_msg` (a message
  `file:line: code: hint` built without core::fmt in a 200 byte `Msg`). `TextScreen`: what
  `print` writes, 40 columns x 32 rows (6x10 pixel cells of the 240x320 display), long lines wrap.
- Lua API as built (a cartridge defines `function init()` once and `function tick(dt)`, `dt` a
  float in seconds; both optional; each call gets the step budget of the settings):

```lua
mode.PC13 = "out"     -- "in" "in_pullup" "in_pulldown" "out" "analog" "pwm"; mode.PC13 reads it back
gpio.PC13 = 1         -- out mode only: 0/1, true/false; gpio.PA9 reads (in modes and out): 0 or 1
adc.PA1               -- 0..4095; allowed for the joystick axes PA1, PA2 (read only) and for a free pin in mode "analog"
pwm.PA9 = 0.25        -- pwm mode only, duty clamped to 0..1; pwm.PA9 reads it back
pwm.freq = 20000      -- Hz, 1..1000000; pwm.freq reads it
btn.up btn.down btn.left btn.right btn.a btn.b btn.start btn.select btn.stick btn.enc btn.key0
btnp.<same>           -- true only in the tick where the key went down
stick.x stick.y       -- float -1..1, dead zone `stick_dead`, centre read at the start of the cartridge
enc.count enc.delta   -- integers; count since the start, delta in the last tick; `enc_dir` flips the sign
time.ms()             -- milliseconds since the cartridge started (integer, wraps)
print(...)            -- like Lua's, to the text console
```
- Errors: an unknown pin or key name gives `no_field` (a typo is not silently nil); a pin of the
  firmware (display, card, keys, encoder, joystick press, USB, SWD, crystals; PA9 and PA10 while
  `serial` is true) gives `pin_busy`; a wrong mode, a pin without ADC or timer, gpio write when
  not in `out`, adc of a free pin that is not in `analog` give `pin_mode`; a bad value gives
  `args`. Writing to `btn`, `btnp`, `stick`, `enc`, `time`, `adc` gives `no_field`. The Menu key
  (PA0) is not in `btn`: the firmware handles it (`Console::menu_pressed`).
- Decisions where the plan was open: `btn` and `btnp` give booleans, not 0 and 1 (in Lua 0 is
  true, so `if btn.a then` would always run); `key0` is the same key as `start` (KEY0 of the
  module is on PB9, which the pin table gives to Start); with the draft pin map no ADC pin is
  free (PA0-PA7, PB0, PB1 are all used), so `adc` is allowed on the two joystick axes, read only;
  the LED PC13 is on when the pin is low (as on the board; the emulator draws it like that);
  `time.ms` is a live field that returns a host function (`time.ms()` works, `time.ms` alone is a
  value too).
- Settings (`console/settings.rs`): `settings::load(text, scratch)` translates and runs
  `settings.lua` with the machine (a little memory on the stack, 20000 steps, no host functions),
  takes the fields from the table it returns: `rotation brightness volume autostart stick_dead
  enc_dir serial heap_kb steps rate` (a table of known fields, each with a check and a default;
  `rate`, ticks per second, default 50, was added). Needs the feature `source`. Result: the
  settings and a message (empty when fine). Syntax or run error: all defaults and
  `settings.lua:LINE: code: hint`; a field with a wrong value: its default and
  `settings.lua: <field> must be ...` (the first one). Unknown fields are ignored.
- Size (measured, thumbv7em-none-eabihf, opt-level z, lto, panic abort, minimal firmware
  `/home/claude/measure/fw_con`): the machine with live tables `.text` 38322 + `.rodata` 1412
  (before step 3: 38050 + 1384); with the console (Console, Board, Ticker, fault_msg, all error
  hints) `.text` 42578 + `.rodata` 4472, so the console is about 4.3 KB of code and 3.1 KB of
  constants (1.7 KB of them are the hint lines of the errors, which `fault_msg` makes
  reachable); with the translator and the settings loader on top `.text` 64900 + `.rodata` 7292
  (translator alone: 58980 + 3544). The 32 KB budget is for the machine; the console is a host
  module like the translator.

The PC model (`console/pc.rs`, feature std): `ModelBoard` is the board in memory (keys, ADC per
pin, encoder position, input levels and output latches, pwm duty, the clock `now_ms` set by the
driver, the text screen, the card folder and a card-in flag). `Bufs` + `Cart` load main.lua from
text and run it: `Cart::start(bufs, console, src, name)`, `cart.tick(console, dt)`; errors are
messages ready to show. Tests (`tests/console.rs`) drive cartridges tick by tick: an LED blinker,
a counter with `btnp`, a joystick dot, the encoder, adc, pwm, `pin_busy`, settings.

The emulator (`src/emu`, feature std, no dependencies): `lua32 emu <cartridge folder>`:
- The folder holds main.lua (`require` resolves inside it); its parent is the card and may hold
  settings.lua (read at every start). One thread: the loop accepts the pending connections,
  answers them, runs the ticks that are due (settings `rate`), sleeps 2 ms. Port 8032, or any free
  port; `std::net::TcpListener` on 127.0.0.1 only; a request whose Host header is not 127.0.0.1 or
  localhost gets 403 (a page of another site can not press keys). Opens the browser (Windows
  `cmd /c start "" URL`, macOS `open`, else `xdg-open`; failures are ignored, the URL is printed).
- Routes: `GET /` the page (`emu/page.rs`, one HTML file with inline CSS and JS), `GET /state`
  state as lines of text (format in `emu/http.rs`: `status`, `msg`, `cart`, `tick`, `card`, `led`,
  `keys`, `stick`, `enc`, `rate`, `adc`, `pin`, `t` / `e` rows of the display), `POST /input`
  input lines (`key <name> <0|1>`, `stick x y`, `enc d`, `adc PIN raw`, `pin PIN 0|1`, `card 0|1`,
  `restart`). `emu::http::handle(app, request)` is a plain function, tested without a socket.
- The page: the display as a canvas 240x320 drawn 2x (the text console; drawing comes with the
  graphics step), drawn keys (mouse) and the keyboard (arrows, Z = A, X = B, Enter = Start,
  Shift = Select, Escape = Menu, `,` and `.` turn the encoder), the joystick (a circle dragged
  with the mouse; it sets the ADC values of PA1 and PA2), the encoder (mouse wheel, click =
  press), the LED PC13, the free pins with mode, level (click an input pin to flip it) and
  duty, sliders for the ADC pins, a button to pull and insert the card. It polls `/state`
  every 30 ms and posts input.
- Menu (Escape, or the button) starts the cartridge again (there is no menu program yet). A
  runtime error stops the cartridge and shows `file:line: code: hint` in red on the display (and
  in `msg`). Pulling the card stops the cartridge with a message (a simplification of the plan:
  real hot removal, where a running program survives and only file reads fail, comes with the card
  in step 5); inserting it starts the cartridge again, `settings.lua` is read again.
- `emu.bat` takes a folder dropped on it. `card/demo/main.lua` and `card/settings.lua` are the
  example card (`emu.bat card\demo`).

## 13. Graphics (decided with N: points, lines, filled triangles)

- Lua: `gfx.cls(c)`, `gfx.pset(x, y, c)`, `gfx.line(x0, y0, x1, y1, c)`,
  `gfx.tri(x0, y0, x1, y1, x2, y2, c)` (filled), `gfx.width`, `gfx.height` (240, 320; rotation
  from settings.lua swaps them). Coordinates are numbers (floats are floored), colours are
  0..15 of a palette (an own palette of 16 colours, not copied from another console). Drawing
  outside the screen is clipped, never an error. A wrong colour gives `args`.
- Model: the calls of one tick are recorded in a display list (a fixed buffer given by the
  host; too many commands give `gfx_full`). At the end of the tick the list is drawn in stripes
  (240 x 16 pixels, 4 bits per pixel) and each stripe goes to the display (DMA on the chip,
  the page in the emulator). Without any gfx call in a tick the screen keeps its picture.
  One renderer (no_std, no alloc, no float trouble: integer edges, the same pixels on PC and
  chip) is shared by the emulator and the firmware.
- Rules of the pixels (so tests can compare exact pictures): `line` is Bresenham with both ends
  drawn; `tri` fills the pixels whose centre lies inside the triangle (top-left fill rule, no
  pixel drawn twice between two triangles that share an edge), degenerate triangles draw
  nothing; then later commands draw over earlier ones.
- `print` keeps going to the text console; the emulator shows the console under the display
  once a cartridge draws.

### As built (graphics step)

- Code: `src/gfx.rs` (display list `List`, rotation `Rot`, constants), `src/gfx/raster.rs` (one
  stripe from the list), `src/gfx/palette.rs` (palette, `expand_rgb565`), `src/console/draw.rs`
  (the live table `gfx`, `flush`). The renderer has no `unsafe`, no `alloc`, no `core::fmt`, no
  float, no indexing that can panic (damaged lists are tested with random bytes).
- Lua as built: `gfx.cls([c])` (c defaults to 0), `gfx.pset(x, y, c)`, `gfx.line(x0, y0, x1, y1, c)`,
  `gfx.tri(x0, y0, x1, y1, x2, y2, c)`, read only `gfx.width`, `gfx.height`. They are fields of a
  live table that give a host function (like `time.ms`); `gfx:cls()` is not supported. Numbers
  are integers or floats (floored; nan gives `args`); a colour is an integer 0..15 or a float
  with an integer value; anything else gives `args`. A missing argument gives `args` (only the
  colour of `cls` is optional). Unknown field, or writing a field: `no_field`.
- Pixel rules: a pixel (x, y) has its centre at the integer point (x, y), and the vertices are
  integer points too, so a triangle and the lines between its vertices fit together. `tri`
  takes the pixels whose centre is inside; on an edge a pixel is inside only on a top or a left
  edge (after the winding is made the same; an edge is top when it is horizontal with the
  triangle below it, left when it is on the left of the triangle). So `tri(0,0, 4,0, 0,4)` gives
  4+3+2+1 pixels, and the diagonal belongs to the other triangle of the square. Exact edge
  functions in i64, no division. `line` is Bresenham from the first point to the second, both
  ends drawn; the other direction may take other pixels at ties.
- A frame is drawn from scratch: every tick that makes any gfx call replaces the whole picture
  (the list is rendered into stripes that start as colour 0); start with `gfx.cls`. A tick without
  gfx calls sends nothing. `cls` throws away the commands before it, so a loop of
  `cls` + drawing never fills the list. A tick that fails (a fault, `gfx_full`) draws nothing; a
  frame drawn in `init()` is shown at once.
- Display list: bytes, one command = 1 byte (operation and colour) + i16 coordinates: cls 1,
  pset 5, line 9, tri 13 bytes. Console list: 8192 bytes (`draw::LIST_BYTES`), about 630
  triangles or 910 lines; more gives `gfx_full` ("the display list is full: draw less in one
  tick"). Recording drops what is surely invisible (a point outside, a line or triangle whose
  box misses the screen, a degenerate triangle); the call still counts as a gfx call.
- Coordinates are clamped to -30000..30000 before they are rotated and stored as i16. Beyond that
  a shape is distorted (a line gets another slope); everything inside is exact.
- Culling (nothing off the screen is stored or drawn): at record time a pset outside, a line
  whose box misses the screen (both ends beyond the same side) or that passes a corner without
  a visible pixel, a triangle whose box misses the screen and a degenerate triangle are dropped:
  1 step, no list space. When a stripe is drawn, a command whose rows miss the stripe is skipped
  before any work. A line is cut to the screen and the stripe analytically before its loop: the
  first visible step n and its error term are computed with integers only (the shorter axis has
  moved floor((2 m n + M) / (2 M)) times after n steps of the longer one; the division is a
  shift loop, no 64 bit divide), so only visible pixels are visited and they are exactly the
  pixels of the whole line (tested against the plain Bresenham, also from 30000 pixels away). A
  triangle visits only rows of the stripe and columns of the screen inside its box.
- Steps (the budget of `settings.steps`, one step is about one machine instruction): a call
  costs 1 + the clipped area / 16 for `cls` (4801, a full frame) and `tri` (the clipped box of the
  triangle), 1 + visible pixels / 4 for `line`, 1 for `pset` and for everything outside.
  With the default 200000 steps a tick can fill about 40 screens.
- Rotation is applied when a command is recorded (`Rot::map`, a turn of the integer lattice, no
  mirror): 0 is as it is, 90 turns the picture clockwise (logical (x, y) -> panel (239 - y, x)),
  180 and 270 likewise; with 90 and 270 `gfx.width` is 320 and `gfx.height` 240. The renderer
  and the stripes always see the panel as 240 x 320. The emulator turns the picture back when it
  shows it, so the page shows what a person holding the console would see.
- Stripes: 240 x 16 pixels, 120 bytes per row, 1920 bytes per stripe, 20 stripes per frame; pixel
  x is in byte x / 2, the even x in the high nibble. `Board::stripe(y, pixels)` gets every
  stripe of a frame in order y = 0, 16 ... 304, then `Board::frame_end()` (a default method that
  does nothing). `gfx::expand_rgb565(pixels, out)` makes the bytes for the panel (high byte
  first, 7680 bytes per stripe); the chip calls it in its `stripe`.
- Palette (indexes 0..15, our own values; 0 is the colour of a fresh frame):

| i | name | RGB | | i | name | RGB |
|---|---|---|---|---|---|---|
| 0 | ink (black) | 0A0C14 | | 8 | forest (dark green) | 1F7A3E |
| 1 | paper (white) | F4F1E8 | | 9 | blue | 2C4FC8 |
| 2 | slate (dark grey) | 3B3F4C | | 10 | sky (light blue) | 5CC8F0 |
| 3 | fog (light grey) | A5A9B4 | | 11 | purple | 7E3FB8 |
| 4 | red | E03C3C | | 12 | pink | F28CB8 |
| 5 | orange | F08A24 | | 13 | brown | 8A5230 |
| 6 | yellow | F6D54A | | 14 | sand | D9B27C |
| 7 | green | 7BD24B | | 15 | wine (dark red) | 7A1F2E |

- PC model (`ModelBoard`): keeps the picture in `fb` (38400 bytes), counts `frame` (a frame counts
  only when a stripe differs from what the board held; the first frame of a run always counts),
  `draws` (a frame was drawn since the cartridge started) and `stripes_sent`.
- Emulator: `GET /frame` gives the picture as binary, 240 x 320 at 4 bits per pixel, 38400 bytes
  (not hex or base64: half the size of hex). `/state` has the lines `frame <n>`, `draws 0|1`,
  `rot <degrees>` and `pal <16 x RRGGBB>`. The page fetches `/frame` only when `frame` changed
  (at most 50 times a second, 38 KB each, local), paints it into a canvas (turned back by `rot`,
  scaled 2x, crisp pixels, the colours from `pal`) and shows the text console under it as HTML
  text once `draws` is 1; before that the text console fills the canvas as before.
  `card/shapes` (a turning triangle, lines, points) and `card/square` (a square of two triangles that share the diagonal, one colour and two colours) are the examples.
- Size, measured as in section 12 (minimal firmware `fw_con`, thumbv7em-none-eabihf, opt-level z,
  lto, panic abort): the machine alone does not change (38322 + 1412); the console with graphics
  is `.text` 47148 + `.rodata` 4640 (before graphics 42578 + 4472), so graphics are +4570 bytes of
  code (of them 862 for the analytic line clipping) and +168 of constants, of which `expand_rgb565` and the palette table are about 150. The
  firmware also needs RAM: the display list 8192 bytes inside `Console`, one stripe buffer of 1920
  bytes on the stack during `flush`, and for the panel an RGB565 stripe of 7680 bytes (twice
  for double buffering with DMA, 15360), which the firmware owns, not the console.
