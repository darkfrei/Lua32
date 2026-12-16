# Lua32: the plan

One step at a time; one step is one commit. Before a step is done all checks of CLAUDE.md pass.

## Decisions of step 0 (December 2026)

- Full Lua 5.4 does not fit in 32 KB. Measured: Lua 5.4.9 in C, clang 18 `-Os`, Cortex-M4, the
  sum of object files without libc: the machine without the parser and the library 55 KB (32 bit
  numbers), with parser and library 124 KB. Lua 5.1.5: 29.5 KB for the machine alone.
- Own machine in Rust, no dependencies: a register machine (like Lua), own bytecode, the compiler
  runs on a PC.
- The subset (docs/design.md, 2): integers i32 and floats f32 (the FPU of the F411 is single
  precision), immutable strings, tables with an array and a hash part, functions at file level,
  module slots, multiple results, mark and compact collector in a heap given by the host. Not in
  it: metatables, closures, coroutines, `...`, pcall, string patterns.
- Extras only after a measurement shows room, in this order: closures (about 2-3 KB),
  metatables with `__index` only (about 2 KB), pcall (about 1 KB), `...` (about 1 KB). These
  sizes are estimates.

## Steps

| step | what | done when |
|---|---|---|
| 1 | Image format, loader with checks, the machine, heap and collector, tables, numbers, the library, limits, error codes, the assembler | tests for every instruction, error and limit; numbers match the reference data |
| 2 | The compiler of the subset (Rust, std, on a PC) | small programs give the same results as real Lua 5.4 in 32 bit mode |
| 3 | The host interface: properties of records, events, time (only numbers and text) | a test host; Lust can implement it |
| 4 | Measurement: code size for thumbv7em-none-eabihf, RAM of a typical program, speed on a PC and on the BlackPill (own startup code, no cortex-m-rt) | numbers in docs |
| 5 | Documentation and guide: what is in the subset, how to write programs for Lua32 | README.md, README.ru.md, docs in two languages agree |
