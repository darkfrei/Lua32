# Lua32

A small machine for a subset of Lua on microcontrollers: `no_std`, no `alloc`, no dependencies,
no `unsafe`. Programs are compiled to bytecode on a PC; only the bytecode goes to the chip.
The goal is at most 32 KB of code on a Cortex-M4F (STM32F411 BlackPill).

Status: steps 1, 2 and 3 of 5 (the machine, the translator of Lua text, the console host with live pins and the emulator) are done. Measured for thumbv7em-none-eabihf (opt-level z, lto) in a minimal firmware: .text 38322 + .rodata 1412 bytes, of which about 2.3 KB are memcpy/memmove that any Rust firmware has. Not yet run on the board.

- `compile.bat` and `run.bat` (Windows, needs Rust): drop a `.lua` file on one of them to translate it (`file.l32`) or to run it; `require("a.b")` reads `a/b.lua` next to the file.
- `emu.bat` (Windows, needs Rust): drop a cartridge folder (for example `card\demo`) on it to run the console in your browser: display, keys, joystick, encoder, LED, pins; `settings.lua` is read from the folder's parent.
- Graphics: `gfx.cls`, `gfx.pset`, `gfx.line`, `gfx.tri` (16 colours, one renderer for PC and chip, shown in the emulator; try `emu.bat card\shapes`).
- `docs/design.md`: the contract (subset, bytecode, instructions, api).
- `docs/plan.md`: the plan, the goal (open cartridges on microSD) and the decisions so far.

License: MIT or Apache-2.0, at your choice.
