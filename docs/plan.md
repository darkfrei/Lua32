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

## The goal: open cartridges (decided with N, December 2026)

Lua32 grows into a small console with cartridges on a microSD card. A cartridge is a folder:
`main.lua`, other `.lua` files, pictures, sounds and a small description file (name, author,
icon). Cartridges are always open: the chip runs the Lua source text itself, so everything on
a card can be read and changed; closed (bytecode only) cartridges are not the goal.

- The source runs on the chip: the translator of `.lua` text into bytecode (step 2) is the same
  Rust code on the PC and on the chip (no_std, no alloc, no dependencies, a work area given by
  the host); on the chip it is the cargo feature `source`. Text and the machine together are the
  interpreter.
- A menu (itself a Lua program inside the firmware) lists the cartridges on the card and lets the
  person choose what runs. Before a screen exists the menu works over the serial port or with a
  few buttons.
- Hot removal: a program is translated as a whole into RAM or internal flash before it runs, so
  pulling the card does not stop it. Files read while running (pictures, sounds) give a clear
  error when the card is gone, and the firmware goes back to the menu. A new card is read again.
- The card: an own FAT32 reader (read only first, no dependencies, about 3-5 KB, estimate).
- Later modules: graphics, sound, pictures and audio files from the card. A full 320x240 frame
  in 16 bit colour needs 150 KB and the F411 has 128 KB of RAM: graphics will need a small
  palette resolution (for example 128x128 in 16 colours, 8 KB) or drawing in stripes straight
  to an SPI display. To decide when the display is chosen.

## Steps

| step | what | done when |
|---|---|---|
| 1 | Image format, loader with checks, the machine, heap and collector, tables, numbers, the library, limits, error codes, the assembler: **done** | tests for every instruction, error and limit; numbers match the reference data |
| 2 | The translator of `.lua` text into bytecode, one Rust code for PC and chip (feature `source`), a `.bat` for the PC | small programs give the same results as real Lua 5.4 in 32 bit mode; errors name file and line |
| 3 | The host interface: buttons, time, text output, events (only numbers and text) | a test host; Lust can implement it |
| 4 | On the BlackPill: own startup code (no cortex-m-rt), running from flash and from RAM; measurement of code size, RAM and speed | numbers in docs |
| 5 | Cartridges: microSD over SPI, own FAT32 reader, the menu, hot removal | a card with two cartridges; pulling it does not hang the board |
| 6 | Documentation and guide: what is in the subset, how to write cartridges | README.md, README.ru.md, docs in two languages agree |
| later | Graphics, sound, pictures and audio files from the card | after the display is chosen |
