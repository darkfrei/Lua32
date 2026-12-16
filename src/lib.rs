// lua32: a small machine for a subset of lua on microcontrollers.
// docs/design.md is the contract: the subset, the image format, the instructions, the api.
// no_std, no alloc, no dependencies, no unsafe. the feature std adds the assembler.
#![cfg_attr(not(any(test, feature = "std")), no_std)]
#![forbid(unsafe_code)]

#[macro_use]
pub mod modules;
pub mod builtins;
pub mod console;
pub mod ctx;
pub mod error;
pub mod gfx;
pub mod heap;
pub mod image;
pub mod lib_math;
pub mod lib_string;
pub mod lib_table;
pub mod num;
pub mod op;
pub mod table;
pub mod value;
pub mod vm;

#[cfg(feature = "std")]
pub mod asm;
#[cfg(feature = "source")]
pub mod compile;
#[cfg(feature = "std")]
pub mod emu;
#[cfg(feature = "std")]
pub mod host_std;

#[cfg(feature = "source")]
pub use compile::{compile, compile_from, Source, SyntaxError};
pub use ctx::Ctx;
pub use error::{Error, Fault};
pub use heap::Heap;
pub use image::{line_of, Image};
pub use value::Value;
pub use modules::MAX_MODULES;
pub use vm::{Frame, Host, Limits, Mem, Vm};
