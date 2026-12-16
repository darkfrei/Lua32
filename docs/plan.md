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
- Unloading code is not planned. If a cartridge ever needs more than the free flash, it will be split into scenes (menu, levels) that are replaced as a whole in flash; decided later.
- The card: an own FAT32 reader (read only first, no dependencies, about 3-5 KB, estimate).
- Later modules: graphics, sound, pictures and audio files from the card. A full 320x240 frame
  in 16 bit colour needs 150 KB and the F411 has 128 KB of RAM: graphics will need a small
  palette resolution or drawing in stripes. Decided with N: the display is on SPI with DMA, so
  drawing goes in stripes: a Lua frame records its drawing commands into a list; the firmware
  draws the list into a stripe buffer (for example 320x16 pixels, 10 KB) and DMA sends it to the
  display while the next stripe is drawn into a second buffer (20 KB for both). The display
  keeps the picture itself. SPI1 of the F411 runs at up to 50 MHz: a full 320x240 frame in 16
  bit colour is 1.2 Mbit, so about 25-35 frames per second at most for a full redraw, about 50
  for 240x240 (estimates, not measured). Which controller (ST7789, ILI9341 or another) is open.

## Pins from Lua (decided with N, December 2026)

Pins are live tables: reading or writing a field calls the firmware at once (a special kind of
table in the machine; `pairs` over it gives nothing, a known exception).

```lua
mode.PC13 = "out"         -- "in", "in_pullup", "in_pulldown", "out", "analog", "pwm"
gpio.PC13 = 1             -- digital out, now
local b = gpio.PA0        -- digital in, now: 0 or 1
local raw = adc.PA1       -- one ADC conversion now: 0..4095 (PA0-PA7, PB0, PB1; 0..3.3 V)
pwm.PA8 = 0.25            -- duty 0..1 (the F411 has no DAC: analog out is PWM + RC filter)
pwm.freq = 20000          -- Hz, per timer; pins on one timer share it
```

- A wrong mode gives `pin_mode`; a pin the firmware uses (display, card, USB, SWD, crystal)
  gives `pin_busy`. The list of free pins is in the firmware.
- Register access needs `unsafe`: it lives in the firmware crate, never in the machine.
- On the PC the same tables are a model in memory, so tests and the emulator need no hardware.

## Steps

| step | what | done when |
|---|---|---|
| 1 | Image format, loader with checks, the machine, heap and collector, tables, numbers, the library, limits, error codes, the assembler: **done** | tests for every instruction, error and limit; numbers match the reference data |
| 2 | The translator of `.lua` text into bytecode, one Rust code for PC and chip (feature `source`), reading the text in pieces, `require` between files, a `.bat` for the PC: **done** | small programs give the same results as real Lua 5.4 in 32 bit mode; errors name file and line |
| 3 | The host interface: live tables (mode, gpio, adc, pwm), buttons, time, text output, events; the PC model of the pins | tests on the PC model; Lust can implement it |
| 4 | On the BlackPill: own startup code (no cortex-m-rt), real pins (LED PC13, a button, a potentiometer on ADC, PWM), running from flash and from RAM; measurement of code size, RAM and speed | numbers in docs; the LED blinks from Lua |
| 5 | Cartridges: microSD over SPI, own FAT32 reader, the menu, hot removal | a card with two cartridges; pulling it does not hang the board |
| 6 | Documentation and guide: what is in the subset, how to write cartridges | README.md, README.ru.md, docs in two languages agree |
| later | Graphics (SPI display with DMA, stripes), sound, pictures and audio files from the card | a cartridge draws and plays from the card |
