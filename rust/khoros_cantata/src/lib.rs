//! Clean-room Rust port of the public khoros-cantata-python reconstruction.
//! Copyright 2026 Roy Woods. Apache-2.0.

pub mod cms;
pub mod error;
pub mod ir;
pub mod kdbm_compat;
pub mod kdms_object;
pub mod kernel;
pub mod kforms_compat;
pub mod operators;
pub mod phase21_numeric;
pub mod value;
pub mod viff;
pub mod workspace_runtime;
pub mod examples;

#[cfg(feature = "ai")]
pub mod ai;

pub use error::{CantataError, Result};
pub use kernel::*;
pub use phase21_numeric::*;
pub use workspace_runtime::*;
