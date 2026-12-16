// lua32: a small machine for a subset of lua on microcontrollers.
// docs/design.md is the contract: the subset, the image format, the instructions, the api.
// no_std, no alloc, no dependencies, no unsafe. the feature std adds the assembler.
#![cfg_attr(not(any(test, feature = "std")), no_std)]
#![forbid(unsafe_code)]

pub mod builtins;
pub mod ctx;
pub mod error;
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

pub use ctx::Ctx;
pub use error::{Error, Fault};
pub use heap::Heap;
pub use image::{line_of, Image};
pub use value::Value;
pub use vm::{Frame, Host, Limits, Mem, Vm};
