//! Lightweight procedural macro parsing utilities.

#![no_std]

#[doc(hidden)]
pub mod _core {
    pub use core::*;
}

extern crate alloc;

#[doc(hidden)]
pub mod _alloc {
    pub use ::alloc::*;
}

#[doc(hidden)]
pub mod _proc_macro2 {
    pub use ::proc_macro::*;
}

pub mod expr;
pub mod generics;
pub mod tok;

mod macros;
