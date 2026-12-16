# Lua32: rules for the model that continues this project

Lua32 is a small machine for a subset of Lua on microcontrollers (first target STM32F411
BlackPill, Cortex-M4F). Programs are compiled to bytecode on a PC; only the bytecode goes to the
chip. Lua32 is its own project; Lust (github.com/darkfrei/Lust) may use it as a host. The owner
is N (darkfrei), on Windows.

Read first: `docs/design.md` (the contract: subset, image format, instructions, api, limits).
Do one step at a time; the steps are in `docs/plan.md`. If the contract does not fit, stop and
ask N.

## Rules

- The machine (`src`, without the feature `std`): `no_std`, no `alloc`, no dependencies,
  `#![forbid(unsafe_code)]`, no `core::fmt`, no `unwrap`/`expect`/`panic!` in `src`. Every limit
  gives an error code. Nothing may make it panic.
- The budget: the machine with its library is at most 32 KB of code for `thumbv7em-none-eabihf`,
  built with `cargo build --profile size`. Never say "fits" without a measurement on that target;
  say what was measured and how.
- No new dependencies, also not for tests or tools, without N's word.
- Comments: English, lowercase, plain ASCII, no long dashes. No Cyrillic in source code.
- Small functions. Errors are short codes with a one line hint (`Error::code`, `Error::hint`).
- Every feature has a test without hardware. Numbers are checked against reference data from
  real Lua 5.4 in 32 bit mode (`tests/data`, made by `tools/ref`).
- Deliver complete files. Keep README.md and README.ru.md, docs/*.md and docs/*.ru.md in step.

## Checks (all must pass before a step is done)

```
cargo test --release --features std
cargo clippy --release --all-targets --features std     # 0 warnings
cargo clippy --release                                   # 0 warnings, the no_std build
cargo build --release                                    # no_std builds
```

## Working with N

- Answer in Russian. Explain every term in simple words. Say the blunt truth, also when it goes
  against his proposal. End with concrete options to choose from.
- Never hand over a result you know is broken. Say what you did not verify.
- No command line for N: he double clicks `.bat` files. Files for him go to `D:\Claude\Lua32`.
  Downloads stay under 50 MB.
- Do not push to GitHub without his word. Show first. One step is one commit.
