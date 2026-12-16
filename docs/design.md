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
string patterns, goto, load, require, io, os, utf8. String methods `s:sub(1, 2)` work (SELF).

Locals of the main chunk and globals are module slots (section 5): fixed cells that live as long
as the machine. Functions are defined only at file level; a function reads and writes slots.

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
                 Table(u16), Func(u16), Builtin(u16) }       // 8 bytes, Copy, Default = Nil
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
    Load errors are `Fault` with func and pc of the bad instruction (0 for layout errors).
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

## 7. Builtins

A builtin is `fn(&mut Ctx) -> Result<(), Error>`. `Ctx` gives the arguments (`nargs`, `arg(i)`,
typed getters that give `args` on a wrong type), returns results (`ret(v)`), makes strings and
tables, reads and writes tables, charges steps, and can call a Lua function (for `table.sort`).
Every heap value a builtin holds across an allocation must be in a stack register (its argument
or result registers), so the collector sees it.

The library (names exactly as in Lua):
- base: `type`, `tostring`, `tonumber` (one argument), `assert`, `error`.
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
for_init for_limit for_step for_step_zero`.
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
