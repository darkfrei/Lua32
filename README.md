# Lua32

A small machine for a subset of Lua on microcontrollers: `no_std`, no `alloc`, no dependencies,
no `unsafe`. Programs are compiled to bytecode on a PC; only the bytecode goes to the chip.
The goal is at most 32 KB of code on a Cortex-M4F (STM32F411 BlackPill).

Status: steps 1 and 2 of 5 (the machine, the translator of Lua text) are done. Measured for thumbv7em-none-eabihf (opt-level z, lto) in a minimal firmware: .text 35186 + .rodata 1356 bytes, of which about 2.3 KB are memcpy/memmove that any Rust firmware has. Not yet run on the board.

- `compile.bat` and `run.bat` (Windows, needs Rust): drop a `.lua` file on one of them to translate it (`file.l32`) or to run it; `require("a.b")` reads `a/b.lua` next to the file.
- `docs/design.md`: the contract (subset, bytecode, instructions, api).
- `docs/plan.md`: the plan, the goal (open cartridges on microSD) and the decisions so far.

License: MIT or Apache-2.0, at your choice.
